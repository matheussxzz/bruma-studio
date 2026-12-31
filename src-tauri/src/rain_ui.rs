use super::{ai, AppState};
use audion_engine::{ai_models, catalog, decode, rain_render, rain_score::RainScore, security};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRainProject {
    id: String,
    title: String,
    duration_seconds: f64,
    modified_ms: u64,
}

fn rain_project_path(state: &AppState, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Identificador de projeto inválido.".into());
    }
    Ok(state
        .paths
        .data_dir
        .join("rain-projects")
        .join(format!("{id}.json")))
}

fn saved_rain_project(path: &Path, score: &RainScore) -> Option<SavedRainProject> {
    let time = path
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(SavedRainProject {
        id: path.file_stem()?.to_str()?.into(),
        title: score.project_title.clone(),
        duration_seconds: score.duration_seconds,
        modified_ms: time.as_millis() as u64,
    })
}

#[tauri::command]
pub fn save_rain_workspace(
    state: State<'_, AppState>,
    id: Option<String>,
    json: String,
) -> Result<SavedRainProject, String> {
    let score = RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
    let id = id.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_string()
    });
    let path = rain_project_path(&state, &id)?;
    audion_engine::util::atomic_write(&path, json.as_bytes()).map_err(|err| err.to_string())?;
    saved_rain_project(&path, &score)
        .ok_or_else(|| "Projeto salvo, mas os detalhes estão indisponíveis.".into())
}

#[tauri::command]
pub fn open_rain_workspace(state: State<'_, AppState>, id: String) -> Result<String, String> {
    use std::io::Read;
    let path = rain_project_path(&state, &id)?;
    let mut source = String::new();
    std::fs::File::open(path)
        .map_err(|err| err.to_string())?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut source)
        .map_err(|err| err.to_string())?;
    RainScore::parse(&source).map_err(|err| format!("{err:#}"))?;
    Ok(source)
}

#[tauri::command]
pub async fn list_rain_workspaces(
    state: State<'_, AppState>,
) -> Result<Vec<SavedRainProject>, String> {
    let directory = state.paths.data_dir.join("rain-projects");
    tokio::task::spawn_blocking(move || {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return Vec::new();
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                let path = entry.path();
                (meta.is_file()
                    && meta.len() <= 1024 * 1024
                    && path.extension().is_some_and(|ext| ext == "json"))
                .then_some((meta.modified().ok()?, path))
            })
            .collect();
        files.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        files
            .into_iter()
            .filter_map(|(_, path)| {
                let raw = std::fs::read_to_string(&path).ok()?;
                let score = RainScore::parse(&raw).ok()?;
                saved_rain_project(&path, &score)
            })
            .take(60)
            .collect()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn normalize_rain_project(json: String) -> Result<Value, String> {
    RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
    RainScore::engine_document(&json).map_err(|err| format!("{err:#}"))
}

#[tauri::command]
pub async fn audition_rain_thunder(
    app: AppHandle,
    state: State<'_, AppState>,
    file: String,
    cutoff: f64,
    gain_db: f64,
) -> Result<PathBuf, String> {
    use audion_engine::{dsp::Biquad, render, util::db_to_lin};
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let source = roots
            .iter()
            .find_map(|root| security::resolve_vault_file(root, &file, &roots).ok())
            .filter(|path| path.is_file())
            .ok_or("Trovão indisponível no acervo configurado.")?;
        let mut samples = decode::decode_window_stereo(&source, 0.0, 5.0, 48000)
            .map_err(|err| err.to_string())?;
        let len = samples.len();
        let gain = db_to_lin(gain_db.clamp(-80.0, -3.0));
        let mut filter = Biquad::lowpass(48000.0, cutoff.clamp(100.0, 20000.0), 0.707);
        for (i, frame) in samples.iter_mut().enumerate() {
            let (l, r) = filter.process_stereo(frame[0] as f64, frame[1] as f64);
            let fade = (i.min(len - i - 1) as f64 / 2048.0).min(1.0);
            *frame = [(l * gain * fade) as f32, (r * gain * fade) as f32];
        }
        let directory = std::env::temp_dir().join("AudionStudioV6");
        std::fs::create_dir_all(&directory).map_err(|err| err.to_string())?;
        let output = directory.join(format!("thunder-{}.wav", std::process::id()));
        render::write_standard_wav16(&output, 48000, &samples, 6).map_err(|err| err.to_string())?;
        app.asset_protocol_scope()
            .allow_file(&output)
            .map_err(|err| err.to_string())?;
        Ok(output)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[derive(Serialize)]
pub struct LibraryFile {
    pub(crate) file: String,
    pub(crate) category: String,
}

#[tauri::command]
pub async fn rain_library_files(state: State<'_, AppState>) -> Result<Vec<LibraryFile>, String> {
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || library_files(roots))
        .await
        .map_err(|err| err.to_string())
}

pub(crate) fn library_files(roots: Vec<String>) -> Vec<LibraryFile> {
    let mut result = Vec::new();
    for root in roots {
        let path = PathBuf::from(root);
        collect(&path, &path, 0, &mut result);
    }
    result.sort_by(|a, b| a.file.cmp(&b.file));
    result.dedup_by(|a, b| a.file == b.file);
    result
}

fn collect(root: &Path, dir: &Path, depth: usize, result: &mut Vec<LibraryFile>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if result.len() >= 1800 {
                break;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && depth < 16 {
                collect(root, &path, depth + 1, result);
            } else if kind.is_file() && decode::is_supported_audio(&path) {
                if let Ok(relative) = path.strip_prefix(root) {
                    let value = relative.to_string_lossy().replace('\\', "/");
                    if security::check_relative(&value).is_ok() {
                        let category = value
                            .split_once('/')
                            .map(|(label, _)| label)
                            .unwrap_or("raiz")
                            .to_owned();
                        result.push(LibraryFile {
                            file: value,
                            category,
                        });
                    }
                }
            }
        }
    }
}

#[tauri::command]
pub async fn audition_rain_score(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
    start: f64,
) -> Result<rain_render::RainSample, String> {
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let score = RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
        let directory = std::env::temp_dir()
            .join("AudionStudioV6")
            .join(format!("audition-{}", std::process::id()));
        std::fs::create_dir_all(&directory).map_err(|err| err.to_string())?;
        let mut previous: Vec<_> = std::fs::read_dir(&directory)
            .map_err(|err| err.to_string())?
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("listening-")
            })
            .collect();
        previous.sort_by_key(|entry| entry.file_name());
        let remove = previous.len().saturating_sub(6);
        for entry in previous.into_iter().take(remove) {
            let _ = std::fs::remove_file(entry.path());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|err| err.to_string())?
            .as_nanos();
        let output = directory.join(format!("listening-{now}.flac"));
        let length = 5.0_f64.min(score.duration_seconds);
        let start = start.clamp(0.0, score.duration_seconds - length);
        let sample = rain_render::render_with_library(
            &score,
            &output,
            start,
            length,
            rain_render::AudioFormat::Flac,
            &roots,
        )
        .map_err(|err| format!("{err:#}"))?;
        app.asset_protocol_scope()
            .allow_file(&sample.path)
            .map_err(|err| err.to_string())?;
        Ok(sample)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn save_rain_json(
    state: State<'_, AppState>,
    json: String,
    destination: String,
) -> Result<(), String> {
    RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
    let output = PathBuf::from(destination);
    if output.extension().and_then(|s| s.to_str()) != Some("json") {
        return Err("Use a extensão .json.".into());
    }
    let parent = output
        .parent()
        .and_then(|path| path.canonicalize().ok())
        .ok_or("Pasta de destino inválida.")?;
    security::check_output_dir(&parent, &state.settings.lock().unwrap().vault_roots)
        .map_err(|err| err.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|err| format!("Escolha um novo arquivo JSON. {err}"))?;
    file.write_all(json.as_bytes())
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn direct_rain_controls(
    state: State<'_, AppState>,
    message: String,
    mut controls: Value,
) -> Result<Value, String> {
    if message.len() > 1800 || controls.to_string().len() > 10000 {
        return Err("Pedido longo demais.".into());
    }
    let s = state.settings.lock().unwrap().clone();
    let db = state.paths.catalog_db.clone();
    let models = ai_models::load_models(&state.paths.data_dir);
    let id = ai_models::model_for("chat", s.ai_models.as_ref(), &models);
    let Some(model) = models
        .into_iter()
        .find(|m| m.id == id && ai::runtime_available(m) && m.runtime != "mcp_host")
    else {
        return Ok(Value::Null);
    };
    tokio::task::spawn_blocking(move || {
        if let Some(library) = controls.get_mut("library").and_then(Value::as_object_mut) {
            for candidate in library.values_mut().filter_map(Value::as_array_mut).flatten().take(12) {
                let Some(relative) = candidate["assetId"].as_str() else { continue };
                let name = relative.rsplit('/').next().unwrap_or(relative);
                let entry = catalog::search_library(&db, name, &[], None, None, 12)
                    .unwrap_or_default().into_iter().find(|entry| entry.filename == name);
                if let Some(entry) = entry {
                    let correct = catalog::get_clip_by_id(&db, &entry.clip_id).ok().is_some_and(|record| {
                        record.rel_path.replace('\\', "/") == relative &&
                            security::resolve_vault_file(&record.root_folder, &record.rel_path, &s.vault_roots).is_ok()
                    });
                    if correct {
                        candidate["descriptors"] = json!({
                            "durationSeconds": entry.duration_sec, "lufs": entry.integrated_lufs,
                            "spectralCentroidHz": entry.spectral_centroid_hz,
                            "transientDensity": entry.transient_density,
                        });
                    }
                }
            }
        }
        let request = json!({ "pedido": message, "controles_atuais": controls });
        let prompt = format!("Você é o Diretor de Som do Audion Studio. Responda em JSON puro com response (português, até 140 caracteres) e patch. Campos aceitos no patch: density, intensity, wetness, distance, drops, presence, todos 0 a 1; blend de -1 a 1; thunder inteiro 0 a 16; low_pass_hz de 500 a 20000; high_pass_hz de 20 a 2000. Respeite lockedPaths. Opcionalmente retorne asset como objeto {{slot,assetId}}, apenas IDs fornecidos no campo library, e actStarts como lista estritamente crescente de razões 0 a <1, começando em 0 e mantendo a quantidade de atos. Use valores absolutos. Omita os campos que não quer mudar. Não execute ferramentas, não mude arquivos, não escolha caminhos. Dados do pedido: {request}");
        let raw = ai::run_model(&model, &prompt, None, Duration::from_secs(35))?;
        let first = raw.find('{').ok_or("O Diretor não retornou JSON.")?;
        let last = raw.rfind('}').filter(|&index| index >= first).ok_or("Resposta incompleta do Diretor.")?;
        let response: Value = serde_json::from_str(&raw[first..=last]).map_err(|err| err.to_string())?;
        if !response["response"].is_string() || !response["patch"].is_object() {
            return Err("Resposta inválida do Diretor.".into());
        }
        Ok(response)
    }).await.map_err(|err| err.to_string())?
}
