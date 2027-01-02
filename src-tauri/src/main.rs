#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod connections;
mod ambient_bridge;
mod visual_narrative;
mod video;
mod keys;
mod intelligence;
mod direction;
mod agente;
use audion_engine::memory;
mod rain_ui;

#[cfg(test)]
mod designer_external_qa;

use audion_engine::ai_models::{self, AiModel};
use audion_engine::catalog::{self, CategoryStat, ScanSummary};
use audion_engine::decode;
use audion_engine::edl::{self, Edl};
use audion_engine::mixer::{self, TrackOverview};
use audion_engine::paths::{self, AppPaths, CacheStats, Settings};
use audion_engine::project::{self, ChatMsg, ImageAnalysis, ProjectInfo, ProjectState, ScenePlan};
use audion_engine::realtime::{self, AudioDeviceInfo, NativePlaybackState, NativePlayer};
use audion_engine::render::{self, ExportEstimate, ExportOptions, PreviewResult};
use audion_engine::{security, util};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
mod encoder;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SettingsDto {
    vault_roots: Vec<String>,
    data_dir: String,
    exports_dir: String,
    provider: String,
    cache_max_mb: u64,
    audio_output_device: Option<String>,
    exclusive_preview: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AiStatus {
    provider: String,
    claude_available: bool,
    antigravity_mcp_registered: bool,
    claude_code_mcp_registered: bool,
    codex_mcp_registered: bool,
    mcp_binary_path: String,
    session_running: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AiSessionStart {
    mode: String,
    prompt: String,
}

struct AppState {
    paths: AppPaths,
    settings: Mutex<Settings>,
    active_bundle: Mutex<Option<PathBuf>>,
    variation_target: Arc<Mutex<Option<(PathBuf, String)>>>,
    director_draft: Mutex<Option<audion_engine::director_draft::Draft>>,
    edl_gate: Arc<Mutex<()>>,
    last_edl_bytes: Arc<Mutex<Option<Vec<u8>>>>,
    export_cancel: Arc<AtomicBool>,
    rain_export: Mutex<Option<Arc<AtomicBool>>>,
    library_cancel: Arc<AtomicBool>,
    session_running: Arc<AtomicBool>,
    player: Arc<NativePlayer>,
}

fn find_mcp_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("Bruma-MCP.exe");
            if sibling.exists() {
                return sibling;
            }
        }
    }
    PathBuf::from("Bruma-MCP.exe")
}

fn antigravity_mcp_config_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".gemini").join("antigravity").join("mcp_config.json")
}

fn is_antigravity_mcp_registered() -> bool {
    let p = antigravity_mcp_config_path();
    let Ok(raw) = std::fs::read_to_string(p) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    v.get("mcpServers")
        .and_then(|m| m.get("bruma-studio"))
        .is_some()
}

fn register_antigravity_mcp_impl(paths: &AppPaths, settings: &Settings) -> Result<(), String> {
    let cfg_path = antigravity_mcp_config_path();
    let mut root: Value = match std::fs::read_to_string(&cfg_path) {
        Ok(raw) => serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|_| "Arquivo MCP inválido. O original foi preservado.")?,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e.to_string()),
    };
    if !root.is_object() {return Err("Configuração MCP inválida.".into())}
    if root.get("mcpServers").is_none(){root["mcpServers"]=json!({});}
    if !root["mcpServers"].is_object(){return Err("Revise mcpServers antes de conectar.".into())}

    let entry = mcp_server_entry(paths, settings);

    if let Some(servers) = root.get_mut("mcpServers").and_then(|v| v.as_object_mut()) {
        servers.insert("bruma-studio".into(), entry);
    }

    let bytes = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
    util::atomic_write(&cfg_path, &bytes).map_err(|e| e.to_string())
}

fn mcp_server_entry(paths: &AppPaths, settings: &Settings) -> Value {
    let mcp_bin = find_mcp_binary();
    json!({
        "command": mcp_bin.to_string_lossy(),
        "args": [
            "--data-dir",
            paths.data_dir.to_string_lossy(),
            "--vfx-roots-readonly",
            settings.vault_roots.join(";")
        ],
        "env": {
            "AUDION_SANDBOX_MODE": "strict",
            "AUDION_ALLOW_SHELL": "false"
        }
    })
}

/// Registra o MCP também no Claude Code (escopo do usuário) pelo comando oficial
/// `claude mcp add-json`, sem editar o `~/.claude.json` à mão.
fn register_claude_code_mcp_impl(paths: &AppPaths, settings: &Settings) -> Result<(), String> {
    let exe = ai::find_claude().ok_or_else(|| "Claude Code não encontrado".to_string())?;
    if is_claude_code_mcp_registered() {
        let mut rm = Command::new(&exe);
        rm.args(["mcp", "remove", "--scope", "user", "bruma-studio"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            rm.creation_flags(0x0800_0000);
        }
        let _ = rm.output();
    }
    let mut entry = mcp_server_entry(paths, settings);
    entry["type"] = json!("stdio");
    let mut cmd = Command::new(exe);
    cmd.args(["mcp", "add-json", "--scope", "user", "bruma-studio"])
        .arg(entry.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn is_codex_mcp_registered() -> bool {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return false;
    };
    std::fs::read_to_string(home.join(".codex").join("config.toml"))
        .map(|s| s.contains("[mcp_servers.bruma-studio]") || s.contains("[mcp_servers.\"bruma-studio\"]"))
        .unwrap_or(false)
}

/// Registra o MCP no Codex (app e CLI) pelo comando oficial `codex mcp add`.
fn register_codex_mcp_impl(paths: &AppPaths, settings: &Settings) -> Result<(), String> {
    let exe = ai::find_codex().ok_or_else(|| "Codex CLI não encontrado".to_string())?;
    let mcp_bin = find_mcp_binary();
    let run = |args: Vec<String>| -> Result<std::process::Output, String> {
        let mut cmd = Command::new(&exe);
        cmd.args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output().map_err(|e| e.to_string())
    };
    // Atualiza o caminho caso já exista (ex.: apontando para a v4).
    if is_codex_mcp_registered() {
        let _ = run(vec!["mcp".into(), "remove".into(), "bruma-studio".into()]);
    }
    let out = run(vec![
        "mcp".into(),
        "add".into(),
        "bruma-studio".into(),
        "--env".into(),
        "AUDION_SANDBOX_MODE=strict".into(),
        "--env".into(),
        "AUDION_ALLOW_SHELL=false".into(),
        "--".into(),
        mcp_bin.to_string_lossy().into_owned(),
        "--data-dir".into(),
        paths.data_dir.to_string_lossy().into_owned(),
        "--vfx-roots-readonly".into(),
        settings.vault_roots.join(";"),
    ])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn is_claude_code_mcp_registered() -> bool {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return false;
    };
    std::fs::read_to_string(home.join(".claude.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("mcpServers").and_then(|m| m.get("bruma-studio")).cloned())
        .is_some()
}

fn claude_cli_available() -> bool { ai::find_claude().is_some() }

fn to_settings_dto(paths: &AppPaths, s: &Settings) -> SettingsDto {
    SettingsDto {
        vault_roots: s.vault_roots.clone(),
        data_dir: paths.data_dir.to_string_lossy().into_owned(),
        exports_dir: s.exports_dir.clone(),
        provider: s.provider.clone(),
        cache_max_mb: s.cache_max_mb.unwrap_or(paths::DEFAULT_CACHE_MAX_MB),
        audio_output_device: s.audio_output_device.clone(), exclusive_preview:s.exclusive_preview,
    }
}

fn sync_player_from_bundle_edl(
    bundle: &Path,
    last_edl_bytes: &Mutex<Option<Vec<u8>>>,
    player: &NativePlayer,
) {
    if let Ok(bytes) = std::fs::read(bundle.join("edl.json")) {
        if let Ok(edl) = serde_json::from_slice::<Edl>(&bytes) {
            *last_edl_bytes.lock().unwrap() = Some(bytes);
            player.update_edl(edl);
        }
    }
}

#[tauri::command(async)]
fn get_settings(state: State<AppState>) -> Result<SettingsDto, String> {
    let s = state.settings.lock().unwrap().clone();
    Ok(to_settings_dto(&state.paths, &s))
}

#[tauri::command]
fn update_settings(
    exports_dir: Option<String>,
    cache_max_mb: Option<u64>,
    audio_output_device: Option<String>, exclusive_preview:Option<bool>,
    state: State<AppState>,
) -> Result<SettingsDto, String> {
    let mut s = state.settings.lock().unwrap();
    if let Some(dir) = exports_dir {
        let trimmed = dir.trim().to_string();
        if !trimmed.is_empty() {
            std::fs::create_dir_all(&trimmed)
                .map_err(|e| format!("pasta de exportação inválida: {}", e))?;
            s.exports_dir = trimmed;
        }
    }
    if let Some(mb) = cache_max_mb {
        s.cache_max_mb = Some(mb.clamp(256, 524_288));
    }
    if let Some(enabled)=exclusive_preview {s.exclusive_preview=enabled;}
    if let Some(dev) = audio_output_device {
        let trimmed = dev.trim().to_string();
        s.audio_output_device = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
    }
    s.save(&state.paths).map_err(|e| e.to_string())?;
    let max_bytes = s
        .cache_max_mb
        .unwrap_or(paths::DEFAULT_CACHE_MAX_MB)
        .saturating_mul(1024 * 1024);
    let _ = paths::enforce_cache_lru_limit(&state.paths.cache_dir, max_bytes);
    Ok(to_settings_dto(&state.paths, &s))
}

#[tauri::command(async)]
fn list_irs(state: State<AppState>) -> Vec<(String, String)> {
    audion_engine::convolution::list_irs(&state.paths.irs_dir())
}

#[tauri::command(async)]
fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    Ok(realtime::list_output_devices())
}

#[tauri::command(async)]
fn get_cache_stats(state: State<AppState>) -> Result<CacheStats, String> {
    let max_mb = state
        .settings
        .lock()
        .unwrap()
        .cache_max_mb
        .unwrap_or(paths::DEFAULT_CACHE_MAX_MB);
    Ok(paths::get_cache_stats(&state.paths.cache_dir, max_mb))
}

#[tauri::command]
fn clear_cache(state: State<AppState>) -> Result<CacheStats, String> {
    paths::clear_proxy_cache(&state.paths.cache_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_vault_roots(roots: Vec<String>, state: State<AppState>) -> Result<SettingsDto, String> {
    let mut s = state.settings.lock().unwrap();
    s.vault_roots = roots;
    s.save(&state.paths).map_err(|e| e.to_string())?;
    
    Ok(to_settings_dto(&state.paths, &s))
}

#[tauri::command]
fn set_provider(provider: String, state: State<AppState>) -> Result<SettingsDto, String> {
    let mut s = state.settings.lock().unwrap();
    s.provider = provider;
    s.save(&state.paths).map_err(|e| e.to_string())?;
    Ok(to_settings_dto(&state.paths, &s))
}

#[tauri::command]
async fn scan_vault(app: AppHandle, state: State<'_, AppState>) -> Result<ScanSummary, String> {
    let db = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let result=catalog::index_vault(&db, &roots, |prog| {
            let _ = app.emit("scan-progress", prog);
        });
        if result.is_ok(){
            static LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());
            std::thread::spawn(move||{
                let Ok(_guard)=LOCK.lock() else{return};
                if let Err(err)=catalog::analyze_pending(&db,&roots,|progress|{let _=app.emit("acoustic-progress",progress);}){eprintln!("{err}");}
            });
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn get_categories(state: State<AppState>) -> Result<Vec<CategoryStat>, String> {
    catalog::get_categories(&state.paths.catalog_db).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn create_project(
    director_session: Option<bool>,
    title: String,
    description: Option<String>,
    sensation: Option<String>,
    intensity: Option<String>,
    image_path: Option<String>,
    duration_sec: u64,
    style_preset: Option<String>,
    loop_tail_seconds: Option<u32>,
    designer_plan: Option<project::designer::DesignerPlan>,
    location: Option<String>,
    export_dir: Option<String>,
    state: State<AppState>,
) -> Result<ProjectInfo, String> {
    let export_dir = export_dir.filter(|folder| !folder.trim().is_empty());
    // Antes de criar: uma pasta recusada não pode deixar um projeto vazio para trás.
    if let Some(folder) = &export_dir {
        let folder = Path::new(folder);
        if !folder.is_absolute() || !folder.is_dir() {
            return Err("A pasta do áudio final não existe mais. Escolha outra.".into());
        }
        security::check_output_dir(folder, &state.settings.lock().unwrap().vault_roots).map_err(|e| e.to_string())?;
    }
    if !matches!(loop_tail_seconds, None | Some(180 | 300)) {
        return Err("Escolha 3 ou 5 minutos para o loop.".into());
    }
    if let Some(plan) = &designer_plan {
        plan.validate(duration_sec).map_err(|e| e.to_string())?;
    }
    let mut info = project::create_project(
        &state.paths,
        &title,
        description.as_deref(),
        sensation.as_deref(),
        intensity.as_deref(),
        image_path.as_deref(),
        duration_sec,
        style_preset.as_deref(),
    )
    .map_err(|e| e.to_string())?;
    if let Some(folder) = location.filter(|folder| !folder.trim().is_empty()) {
        if let Err(err) = relocate_bundle(Path::new(&info.bundle_path), Path::new(&folder)) {
            let _ = std::fs::remove_dir_all(&info.bundle_path);
            return Err(err);
        }
    }
    if let Some(plan) = designer_plan {
        plan.save(Path::new(&info.bundle_path)).map_err(|e| e.to_string())?;
    }
    if let Some(folder) = export_dir {
        info = project::save_export_dir(Path::new(&info.bundle_path), &folder).map_err(|e| e.to_string())?;
    }
    if loop_tail_seconds.is_some() {
        info = project::save_loop_preference(Path::new(&info.bundle_path), loop_tail_seconds)
            .map_err(|e| e.to_string())?;
    }
    *state.last_edl_bytes.lock().unwrap() = None;
    memory::selected(&state.paths).and_then(|ch|memory::bind(&state.paths,&info.project_id,&ch)).map_err(|e|e.to_string())?;
    let draft = if director_session == Some(true) {
        audion_engine::composition::prepare(Path::new(&info.bundle_path), &info.project_id).map_err(|e|e.to_string())?;
        Some(audion_engine::director_draft::Draft::capture(&state.paths,&info).map_err(|e|e.to_string())?)
    } else { None };
    *state.director_draft.lock().unwrap()=draft;
    *state.active_bundle.lock().unwrap() = Some(PathBuf::from(&info.bundle_path));
    Ok(info)
}

/// Projeto salvo em outra pasta: os arquivos vão para lá e Dados-v1 fica com uma junção
/// (mklink /J), então abrir, listar e compor continuam pelo caminho de sempre.
fn relocate_bundle(bundle: &Path, folder: &Path) -> Result<(), String> {
    fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() { copy_tree(&entry.path(), &target)?; } else { std::fs::copy(entry.path(), target)?; }
        }
        Ok(())
    }
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Escolha uma pasta que exista para salvar o projeto.".into());
    }
    let name = bundle.file_name().ok_or("Projeto inválido.")?;
    let target = folder.join(name);
    if target.exists() {
        return Err(format!("Já existe {} nessa pasta.", target.display()));
    }
    copy_tree(bundle, &target).map_err(|e| format!("Não foi possível copiar para a pasta escolhida: {e}"))?;
    let old = bundle.with_extension("audionproj-move");
    std::fs::rename(bundle, &old).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let linked = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(bundle).arg(&target)
            .creation_flags(0x0800_0000).output().map(|out| out.status.success()).unwrap_or(false)
    };
    #[cfg(not(windows))]
    let linked = std::os::unix::fs::symlink(&target, bundle).is_ok();
    if !linked {
        let _ = std::fs::rename(&old, bundle);
        let _ = std::fs::remove_dir_all(&target);
        return Err("Não foi possível ligar a pasta escolhida ao Bruma.".into());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

#[tauri::command(async)]
fn list_projects(state: State<AppState>) -> Result<Vec<ProjectInfo>, String> {
    project::list_projects(&state.paths).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct ProjectListing { project_id: String, has_audio: bool, size_bytes: u64, modified_ms: u64 }

#[tauri::command]
async fn project_listing_stats(state: State<'_, AppState>) -> Result<Vec<ProjectListing>, String> {
    let projects = project::list_projects(&state.paths).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || projects.into_iter().map(|info| {
        let (has_audio, size_bytes, modified_ms) = project::listing_stats(std::path::Path::new(&info.bundle_path));
        ProjectListing { project_id: info.project_id, has_audio, size_bytes, modified_ms }
    }).collect()).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_project(slug: String, state: State<'_, AppState>) -> Result<ProjectState, String> {
    if slug.is_empty() || !slug.bytes().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_')) {
        return Err("Projeto inválido.".into());
    }
    let paths = state.paths.clone();
    let (bundle, st, edl_bytes) = tokio::task::spawn_blocking(move || {
        let bundle = paths.projects_dir.join(format!("{slug}.audionproj"));
        let mut st = project::load_project_state(&paths, &bundle)?;
        st.info.bundle_path = bundle.to_string_lossy().into_owned();
        let edl_bytes = std::fs::read(bundle.join("edl.json")).ok();
        Ok::<_, anyhow::Error>((bundle, st, edl_bytes))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    project::set_active_project(&state.paths, &st.info).map_err(|e| e.to_string())?;
    state.player.stop();
    *state.last_edl_bytes.lock().unwrap() = edl_bytes;
    *state.active_bundle.lock().unwrap() = Some(bundle);
    Ok(st)
}

/// A tela chama quando pode trocar de projeto. Entrega o pedido uma vez e traz a janela para a frente.
#[tauri::command]
fn take_open_request(app: AppHandle, state: State<'_, AppState>) -> Option<String> {
    let slug = agente::pedido_de_abertura(&state.paths)?;
    std::fs::remove_file(agente::arquivo_de_abertura(&state.paths)).ok()?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Some(slug)
}

#[tauri::command]
async fn get_project_state(state: State<'_, AppState>) -> Result<Option<ProjectState>, String> {
    let bundle = state.active_bundle.lock().unwrap().clone();
    let Some(bundle) = bundle.filter(|path| path.exists()) else {
        return Ok(None);
    };
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || project::load_project_state(&paths, &bundle))
        .await
        .map_err(|e| e.to_string())?
        .map(Some)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn save_edl(mut edl: Edl, state: State<AppState>) -> Result<ProjectState, String> {
    let _write = state.edl_gate.lock().map_err(|_| "Timeline indisponível".to_string())?;
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let info: ProjectInfo = serde_json::from_slice(&std::fs::read(bundle.join("manifest.json"))
        .map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if info.project_id != edl.project_id {
        return Err("O projeto aberto mudou. Selecione o clipe novamente.".into());
    }
    edl::validate_edl(&mut edl, Some(&state.paths.catalog_db)).map_err(|e| e.to_string())?;
    project::save_edl_versioned(&bundle, &edl).map_err(|e| e.to_string())?;
    *state.last_edl_bytes.lock().unwrap() = std::fs::read(bundle.join("edl.json")).ok();
    state.player.update_edl(edl);
    project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())
}

/// Põe uma gravação do acervo numa camada (ou numa nova) e salva como qualquer edição da timeline.
#[tauri::command]
fn place_library_clip(clip_id: String, track_id: Option<String>, start_sec: f64, state: State<AppState>) -> Result<(ProjectState, String, String), String> {
    let edl = {
        let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "nenhum projeto aberto".to_string())?;
        project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())?
            .edl.ok_or_else(|| "Componha o áudio antes de pôr gravações.".to_string())?
    };
    let (edl, track, seg) = project::place_library_clip(&state.paths, &edl, &clip_id, track_id.as_deref(), start_sec)
        .map_err(|e| e.to_string())?;
    Ok((save_edl(edl, state)?, track, seg))
}

#[derive(serde::Serialize)]
struct LibraryItem { clip_id: String, file: String, filename: String, category: String, duration_sec: f64 }

/// Todas as gravações indexadas do acervo, para a lista da coluna Acervo.
#[tauri::command]
async fn list_library(state: State<'_, AppState>) -> Result<Vec<LibraryItem>, String> {
    let db = state.paths.catalog_db.clone();
    tokio::task::spawn_blocking(move || {
        let mut files: std::collections::HashMap<String, String> = catalog::indexed_files(&db).map_err(|error| error.to_string())?.into_iter().collect();
        catalog::all_entries(&db, None).map_err(|error| error.to_string()).map(|entries| entries.into_iter()
            .map(|e| LibraryItem { file: files.remove(&e.clip_id).unwrap_or_default(), clip_id: e.clip_id, filename: e.filename, category: e.category, duration_sec: e.duration_sec })
            .collect())
    }).await.map_err(|error| error.to_string())?
}

/// Prévia de uma gravação do acervo: até 30 s a partir de `start_sec`, em WAV 16 bits 24 kHz, codificado em base64.
#[tauri::command]
async fn library_preview(clip_id: String, start_sec: f64, state: State<'_, AppState>) -> Result<String, String> {
    let db = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let rec = catalog::get_clip_by_id(&db, &clip_id).map_err(|_| "Gravação não encontrada no acervo.".to_string())?;
        let root = PathBuf::from(&rec.root_folder);
        let inside = roots.iter().any(|r| Path::new(r).to_string_lossy().to_lowercase() == root.to_string_lossy().to_lowercase());
        if !inside { return Err("A gravação está fora das pastas do acervo.".into()); }
        let path = root.join(&rec.rel_path);
        let start = start_sec.clamp(0.0, (rec.entry.duration_sec - 0.5).max(0.0));
        let dur = (rec.entry.duration_sec - start).clamp(0.2, 30.0);
        const SR: u32 = 24_000;
        let frames = decode::decode_window_stereo(&path, start, dur, SR).map_err(|error| error.to_string())?;
        let data_len = (frames.len() * 4) as u32;
        let mut wav = Vec::with_capacity(44 + data_len as usize);
        wav.extend_from_slice(b"RIFF"); wav.extend_from_slice(&(36 + data_len).to_le_bytes()); wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes()); wav.extend_from_slice(&1u16.to_le_bytes()); wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&SR.to_le_bytes()); wav.extend_from_slice(&(SR * 4).to_le_bytes()); wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes()); wav.extend_from_slice(b"data"); wav.extend_from_slice(&data_len.to_le_bytes());
        for [l, r] in frames {
            for v in [l, r] { wav.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
        }
        Ok(base64_encode(&wav))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command(async)]
fn undo_edl(state: State<AppState>) -> Result<ProjectState, String> {
    restore_timeline_history(state, project::undo_edl)
}

#[tauri::command(async)]
fn redo_edl(state: State<AppState>) -> Result<ProjectState, String> {
    restore_timeline_history(state, project::redo_edl)
}

fn restore_timeline_history(
    state: State<AppState>,
    restore: fn(&std::path::Path) -> anyhow::Result<Edl>,
) -> Result<ProjectState, String> {
    let _write = state.edl_gate.lock().map_err(|_| "Timeline indisponível".to_string())?;
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let restored = restore(&bundle).map_err(|e| e.to_string())?;
    *state.last_edl_bytes.lock().unwrap() = std::fs::read(bundle.join("edl.json")).ok();
    state.player.update_edl(restored);
    project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())
}

#[tauri::command]
async fn merge_track_clips(
    track_id: String,
    segment_ids: Vec<String>,
    expected_version: usize,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(ProjectState, String), String> {
    let bundle = state.active_bundle.lock().unwrap().clone()
        .ok_or_else(|| "Nenhum projeto aberto.".to_string())?;
    let original_bundle = bundle.clone();
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let gate = Arc::clone(&state.edl_gate);
    let (updated, selected) = tokio::task::spawn_blocking(move || {
        let (_, merged) = audion_engine::clip_bounce::merge_clips(
            &paths, &roots, &bundle, &track_id, &segment_ids, expected_version, &gate)?;
        Ok::<_, anyhow::Error>((project::load_project_state(&paths, &bundle)?, merged))
    }).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    if state.active_bundle.lock().unwrap().as_ref() == Some(&original_bundle) {
        sync_player_from_bundle_edl(&original_bundle, &state.last_edl_bytes, &state.player);
        let _ = app.emit("project-updated", ());
    }
    Ok((updated, selected))
}

#[tauri::command]
async fn get_track_overviews(
    points: usize,
    state: State<'_, AppState>,
) -> Result<Vec<TrackOverview>, String> {
    let bundle = state.active_bundle.lock().unwrap().clone();
    let Some(bundle) = bundle else {
        return Ok(vec![]);
    };
    tokio::task::spawn_blocking(move || {
        let edl: Option<Edl> = std::fs::read(bundle.join("edl.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        edl.map(|edl| mixer::compute_track_overviews(&edl, points))
            .unwrap_or_default()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_clip_peaks(
    clip_id: String,
    start_sec: f64,
    end_sec: f64,
    buckets: usize,
    state: State<'_, AppState>,
) -> Result<Vec<f32>, String> {
    let db = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let bundle = state.active_bundle.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        if let Some(bundle) = bundle {
            if let Ok(raw) = std::fs::read(bundle.join("edl.json")) {
                if let Ok(edl) = serde_json::from_slice::<Edl>(&raw) {
                    if edl.tracks.iter().flat_map(|t| &t.segments).any(|s|
                        s.source_clip_id == clip_id && s.remix_mode == edl::RemixMode::Direct) {
                        return audion_engine::clip_bounce::open_project_audio(&db, &edl.project_id, &clip_id)?
                            .peaks_in(start_sec, end_sec, buckets);
                    }
                }
            }
        }
        let rec = catalog::get_clip_by_id(&db, &clip_id)?;
        let full = security::resolve_vault_file(&rec.root_folder, &rec.rel_path, &roots)?;
        decode::compute_peaks_lod(&full, buckets, start_sec, end_sec)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn preview_render(
    start_sec: f64,
    duration_sec: f64,
    state: State<'_, AppState>,
) -> Result<PreviewResult, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let db = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let st = project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())?;
    let edl = st.edl.ok_or_else(|| "EDL ainda não gerada".to_string())?;
    let out_wav = bundle.join("diagnostics").join("live_preview.wav");

    tokio::task::spawn_blocking(move || {
        render::render_preview_wav(&edl, &db, &roots, &out_wav, start_sec, duration_sec)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn analyze_image(
    image_path: Option<String>,
    title: Option<String>,
) -> Result<ImageAnalysis, String> {
    tokio::task::spawn_blocking(move || {
        project::analyze_image(image_path.as_deref(), title.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn analyze_scene_brief(
    image_path: Option<String>,
    title: Option<String>,
    description: Option<String>,
    sensation: Option<String>,
    intensity: Option<String>,
) -> Result<ScenePlan, String> {
    tokio::task::spawn_blocking(move || {
        project::analyze_scene_brief(
            image_path.as_deref(),
            title.as_deref(),
            description.as_deref(),
            sensation.as_deref(),
            intensity.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn native_update_edl(edl: Edl, state: State<AppState>) -> Result<(), String> {
    // Validate the faders before preview, without catalog I/O on each drag event.
    for track in &edl.tracks {
        edl::validate_track_gain(track).map_err(|e| e.to_string())?;
    }
    state.player.update_edl(edl);
    Ok(())
}

#[tauri::command]
async fn native_play(start_sec: f64, mini_output: Option<String>, state: State<'_, AppState>) -> Result<PreviewResult, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let db = state.paths.catalog_db.clone();
    let cache_dir = state.paths.cache_dir.clone();
    let mini = mini_output.is_some();
    let (roots, preferred_device,exclusive) = {
        let s = state.settings.lock().unwrap();
        match mini_output.filter(|name| !name.trim().is_empty()) {
            Some(device) => (s.vault_roots.clone(), Some(device), false),
            None => (s.vault_roots.clone(), s.audio_output_device.clone(), s.exclusive_preview),
        }
    };
    let st = project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())?;
    let edl = st.edl.ok_or_else(|| "EDL ainda não gerada".to_string())?;
    let player = Arc::clone(&state.player);

    tokio::task::spawn_blocking(move || {
        player.play(edl, db, roots, cache_dir, start_sec, preferred_device,exclusive,mini)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn native_preview_pause(paused: bool, state: State<AppState>) -> bool {
    state.player.preview_pause(paused)
}

#[tauri::command]
fn native_stop(state: State<AppState>) {
    state.player.stop();
}

#[tauri::command]
fn native_volume(volume: f32, state: State<AppState>) {
    state.player.set_volume(volume);
}

/// Pula sem reiniciar o som. Falso = nada tocando (a interface chama native_play).
#[tauri::command]
fn native_seek(position_sec: f64, state: State<AppState>) -> bool {
    state.player.seek(position_sec)
}

/// Trecho em escuta: com `repeat` volta ao começo; sem ele, para no fim. Sem começo e fim, escuta normal.
#[tauri::command]
fn native_span(start_sec: Option<f64>, end_sec: Option<f64>, repeat: bool, state: State<AppState>) {
    state.player.set_span(start_sec.zip(end_sec).map(|(start, end)| audion_engine::realtime::PlaySpan { start, end, repeat }));
}

/// Prepara o mixer do projeto aberto em segundo plano, para o play sair na hora.
#[tauri::command(async)]
fn native_prepare(start_sec: f64, state: State<AppState>) -> Result<(), String> {
    let Some(bundle) = state.active_bundle.lock().unwrap().clone() else { return Ok(()) };
    // Só a mixagem: as formas de onda não entram no preparo do som.
    let Some(edl) = std::fs::read(bundle.join("edl.json")).ok().and_then(|raw| serde_json::from_slice::<Edl>(&raw).ok()) else { return Ok(()) };
    let (roots, device) = {
        let s = state.settings.lock().unwrap();
        (s.vault_roots.clone(), s.audio_output_device.clone())
    };
    state.player.prepare(edl, state.paths.catalog_db.clone(), roots, state.paths.cache_dir.clone(), start_sec, device);
    Ok(())
}

#[tauri::command]
fn native_position(state: State<AppState>) -> NativePlaybackState {
    state.player.position()
}

/// Pasta de saída: a escolhida na janela de exportação, a do projeto ou a padrão dos Ajustes.
fn export_dir_for(opts: &ExportOptions, bundle: &Path, state: &State<AppState>) -> PathBuf {
    let chosen = opts
        .output_dir
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| project::project_info_at(bundle).ok()?.export_dir.map(PathBuf::from));
    let dir = chosen.unwrap_or_else(|| PathBuf::from(&state.settings.lock().unwrap().exports_dir));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[tauri::command(async)]
fn estimate_export(opts: ExportOptions, state: State<AppState>) -> Result<ExportEstimate, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let edl: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).map_err(|e|e.to_string())?)
        .map_err(|e|e.to_string())?;
    let out_dir = export_dir_for(&opts, &bundle, &state);
    let mut estimate = render::estimate_export(&edl, &opts, &out_dir).map_err(|e| e.to_string())?;
    if opts.copy_sources {
        let roots = state.settings.lock().unwrap().vault_roots.clone();
        (estimate.sources_count, estimate.sources_bytes) = audion_engine::sources::size(&edl, &state.paths.catalog_db, &roots);
        estimate.required_bytes += estimate.sources_bytes;
        estimate.ok &= estimate.free_bytes >= estimate.required_bytes;
    }
    Ok(estimate)
}

#[tauri::command]
async fn check_export_originality(state: State<'_, AppState>) -> Result<audion_engine::creative::OriginalityReport, String> {
    let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "nenhum projeto aberto".to_string())?;
    encoder::originality(&state.paths, &bundle)
}

#[tauri::command]
async fn start_export(
    opts: ExportOptions,
    confirm_repeats: Option<bool>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let out_dir = export_dir_for(&opts, &bundle, &state);
    if confirm_repeats != Some(true) {
        let report = encoder::originality(&state.paths, &bundle)?;
        if report.blocks {
            return Err(format!("Originalidade reprovada. {}", report.notes.join(" ")));
        }
    }
    encoder::enqueue(&state.paths, bundle, opts, roots, out_dir, false).map(|_| ())
}

/// Salvar como → Sessão do Adobe Audition (.sesx), em segundo plano com o mesmo progresso da exportação.
#[tauri::command]
async fn export_audition_session(out_file: String, light: Option<bool>, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let st = project::load_project_state(&state.paths, &bundle).map_err(|e| e.to_string())?;
    let edl = st.edl.ok_or_else(|| "EDL ainda não gerada".to_string())?;
    let db = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let cancel = Arc::clone(&state.export_cancel);
    cancel.store(false, Ordering::Relaxed);
    let title = st.info.title.clone();
    let out = PathBuf::from(out_file);
    std::thread::spawn(move || {
        let show = |p| { let _ = app.emit("sesx-progress", p); };
        let saved = if light == Some(true) { audion_engine::sesx::export_light_sesx(&edl, &db, &roots, &out, &cancel, show) }
            else { audion_engine::sesx::export_sesx(&edl, &title, &db, &roots, &out, &cancel, show) };
        match saved {
            Ok(path) => { let _ = app.emit("sesx-done", path.to_string_lossy().into_owned()); }
            Err(err) => { let _ = app.emit("sesx-progress", render::ExportProgress { stage: "error".into(), percent: 0.0, speed_x: 0.0, eta_sec: 0.0, message: format!("Erro ao salvar a sessão: {err}") }); }
        }
    });
    Ok(())
}

#[tauri::command]
fn cancel_export(state: State<AppState>) {
    state.export_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command(async)]
fn get_ai_status(state: State<AppState>) -> Result<AiStatus, String> {
    let s = state.settings.lock().unwrap().clone();
    Ok(AiStatus {
        provider: s.provider,
        claude_available: claude_cli_available(),
        antigravity_mcp_registered: is_antigravity_mcp_registered(),
        claude_code_mcp_registered: is_claude_code_mcp_registered(),
        codex_mcp_registered: is_codex_mcp_registered(),
        mcp_binary_path: find_mcp_binary().to_string_lossy().into_owned(),
        session_running: state.session_running.load(Ordering::Relaxed),
    })
}

#[tauri::command]
fn register_antigravity_mcp(state: State<AppState>) -> Result<AiStatus, String> {
    let s = state.settings.lock().unwrap().clone();
    register_antigravity_mcp_impl(&state.paths, &s)?;
    // v4: registra também no Claude Code; v5: e no Codex.
    let _ = register_claude_code_mcp_impl(&state.paths, &s);
    let _ = register_codex_mcp_impl(&state.paths, &s);
    get_ai_status(state)
}

/// Cérebro da criação escolhido em Ajustes (Motor interno, IA pelo app ou host MCP).
fn director_model(paths: &AppPaths, settings: &Settings) -> Option<AiModel> {
    if memory::prefs(paths).is_ok_and(|v|v["mode"]=="Local"||v["mode"]=="Automático"||v["mode"]=="Direção local"){return None}
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("diretor", settings.ai_models.as_ref(), &models);
    models.into_iter().find(|m| m.id == id)
}

/// Pede a direção do vídeo para a IA e grava em `ai_brief.json`; o motor usa ao compor.
fn ai_direct(paths: &AppPaths, bundle: &Path, model: &AiModel) -> Result<String, String> {
    let info: ProjectInfo = serde_json::from_str(
        &std::fs::read_to_string(bundle.join("manifest.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let digest = audion_engine::creative::review_history(&paths.catalog_db, Some(&info.project_id), 40)
        .unwrap_or_default();
    let base = audion_engine::creative::choose_brief(info.uniqueness_seed, 0, 5, &digest, 16);
    let scene = info
        .scene_plan
        .as_ref()
        .map(|sp| {
            format!(
                "{} (ambiente {}, incluir: {}, evitar: {})",
                sp.acoustic_summary,
                sp.environment_mode,
                if sp.included_elements.is_empty() { "-".into() } else { sp.included_elements.join(", ") },
                if sp.excluded_elements.is_empty() { "-".into() } else { sp.excluded_elements.join(", ") }
            )
        })
        .unwrap_or_default();
    let mut prompt = audion_engine::creative::build_director_prompt(
        &info.title,
        info.description.as_deref().unwrap_or(""),
        info.sensation.as_deref().unwrap_or(&info.style_preset),
        info.duration_sec as f64 / 3600.0,
        &scene,
        &digest,
        &base,
    );
    if let Some(plan) = project::designer::load(bundle).map_err(|e| e.to_string())? {
        let data = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
        prompt.push_str("\nO Designer já definiu gravações, atos e automações. Complemente a cena \
            respeitando essas escolhas e mantendo as camadas extras adequadas à superfície principal.\n");
        prompt.push_str(&data);
    }
    let reply = ai::run_model(model, &prompt, None, std::time::Duration::from_secs(180))?;
    let mut direction = audion_engine::creative::parse_brief_override(&reply).map_err(|e| format!("{}: {}", model.label, e))?;
    direction.autor = model.label.clone();
    util::atomic_write(
        &bundle.join(audion_engine::creative::AI_BRIEF_FILE),
        &serde_json::to_vec_pretty(&direction).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(direction.notas)
}

/// Compõe em segundo plano: (opcional) direção pela IA -> equipe do estúdio monta o áudio.
fn spawn_composition(
    app: AppHandle,
    state: &State<AppState>,
    bundle: PathBuf,
    brain: Option<AiModel>,
    reseed: bool,
) -> Result<(),String> {
    let job=audion_engine::composition::Worker::enter(&bundle).map_err(|e|e.to_string())?;
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let running = Arc::clone(&state.session_running);
    let player_bg = Arc::clone(&state.player);
    let last_edl_bg = Arc::clone(&state.last_edl_bytes);
    if running.swap(true, Ordering::AcqRel) {
        return Err("Já existe uma criação em andamento.".into());
    }
    std::thread::spawn(move || {
        job.run(|| {
            if audion_engine::composition::check().is_err() { return; }
            if reseed {
                if let Err(e) = project::reseed_project(&bundle) {
                    post_chat(&bundle, "system", "system", "error", format!("Erro ao trocar a seed: {}", e));
                }
            }
            if let Some(m) = brain.as_ref().filter(|m| ai::runtime_available(m)) {
                post_chat(
                    &bundle,
                    "system",
                    &m.provider,
                    "thinking",
                    format!("{} está decidindo a direção deste vídeo...", m.label),
                );
                let _ = app.emit("project-updated", ());
                if let Err(e) = ai_direct(&paths, &bundle, m) {
                    if audion_engine::composition::check().is_err() { return; }
                    let _ = std::fs::remove_file(bundle.join(audion_engine::creative::AI_BRIEF_FILE));
                    post_chat(
                        &bundle,
                        "system",
                        "system",
                        "info",
                        format!("{} Segui com o motor interno.", e),
                    );
                }
            } else if let Some(m) = brain.as_ref().filter(|m| m.runtime != "builtin" && m.runtime != "mcp_host") {
                post_chat(
                    &bundle,
                    "system",
                    "system",
                    "info",
                    format!("{} não está instalado neste PC; usei o motor interno.", m.label),
                );
            }
            let app2 = app.clone();
            let res = project::run_team(&paths, &roots, &bundle, || {
                let _ = app2.emit("project-updated", ());
            });
            if audion_engine::composition::cancelled(&bundle) { return; }
            match res {
                Ok(_) => sync_player_from_bundle_edl(&bundle, &last_edl_bg, &player_bg),
                Err(err) => post_chat(&bundle, "system", "system", "error", format!("Erro na composição: {}", err)),
            }
        });
        running.store(false, Ordering::Release);
        if !audion_engine::composition::cancelled(&bundle) {
            let _ = app.emit("project-updated", ());
        }
    });
    Ok(())
}

#[tauri::command]
async fn cancel_composition(project_id:String, state: State<'_,AppState>) -> Result<Option<String>,String> {
    let bundle=state.active_bundle.lock().unwrap().clone().ok_or("Não há composição ativa.")?;
    let target=bundle.clone();
    let paths=state.paths.clone();
    let draft=state.director_draft.lock().unwrap().clone();
    let warning=tokio::task::spawn_blocking(move || -> anyhow::Result<Option<String>> {
        let info:ProjectInfo=serde_json::from_slice(&std::fs::read(target.join("manifest.json"))?)?;
        anyhow::ensure!(info.project_id==project_id,"O projeto ativo mudou.");
        audion_engine::composition::cancel(&target,&project_id)?;
        let cleanup=draft.ok_or_else(||anyhow::anyhow!("Sessão indisponível"))
            .and_then(|d|d.discard(&paths,&target,&project_id));
        Ok(cleanup.err().map(|e|format!("Criação cancelada. Limpeza incompleta em {}. {e}",target.display())))
    }).await.map_err(|e|e.to_string())?.map_err(|e|e.to_string())?;
    let mut active=state.active_bundle.lock().unwrap();
    if active.as_ref()==Some(&bundle) { *active=None; }
    Ok(warning)
}

fn mcp_brain_prompt(info: &ProjectInfo, host: &str) -> String {
    format!(
        "Você é o cérebro da criação do Bruma Studio. Use só as ferramentas do MCP `bruma-studio`.\n\
         Projeto ativo: \"{}\" ({:.0}h, sensação {}).\nDescrição do criador: {}\n\n\
         1) Leia `project_get_context` (traz o plano de cena e a revisão dos vídeos anteriores em `history_review`).\n\
         2) Decida a direção do vídeo e chame `studio_compose_with_direction` com um objeto `direcao`: notas, volumes das camadas \
         (base_gain_db, heavy_gain_db, nature_gain_db, wind_gain_db, thunder_gain_db), pans, heavy_start_frac, wind_window [início, fim], \
         thunder_density (0 = sem trovões), thunder_side_bias, micro_event_kinds, micro_events_per_hour, drift_depth_db e spatial_paths. \
         O estúdio escolhe as gravações, monta 100% com elas e audita originalidade e QA.\n\
         3) Ouça o resumo com `project_get_mix_summary` e, se quiser ajustar, use `studio_apply_chat_plan`.\n\
         Seja diferente dos vídeos anteriores e respeite o que o criador pediu para evitar.\n\n\
         (Cole este pedido no {}.)",
        info.title,
        info.duration_sec as f64 / 3600.0,
        info.sensation.as_deref().unwrap_or(&info.style_preset),
        info.description.as_deref().unwrap_or("(sem descrição)"),
        host
    )
}

#[tauri::command]
fn start_ai_session(app: AppHandle, state: State<AppState>, wait_ai: bool) -> Result<AiSessionStart, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    let settings = state.settings.lock().unwrap().clone();
    let info: ProjectInfo = serde_json::from_str(
        &std::fs::read_to_string(bundle.join("manifest.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let brain = director_model(&state.paths, &settings);

    // Cérebro via MCP: quem compõe é o Antigravity / Codex app / Claude Code.
    if let Some(m) = brain.as_ref().filter(|m| m.runtime == "mcp_host") {
        let host = match m.id.as_str() {
            "mcp-codex-app" => "Codex",
            "mcp-claude-code" => "Claude Code",
            _ => {
                
                "Antigravity"
            }
        };
        post_chat(
            &bundle,
            "system",
            "system",
            "waiting",
            format!("O cérebro da criação é o {} (via MCP). Cole o pedido mostrado na tela no {} para ele compor este vídeo.", host, host),
        );
        let _ = app.emit("project-updated", ());
        return Ok(AiSessionStart { mode: "manual".into(), prompt: mcp_brain_prompt(&info, host) });
    }

    // A direção pela IA leva de 1 a 2 minutos: sem o pedido da pessoa, o motor começa na hora.
    spawn_composition(app, &state, bundle, brain.filter(|_| wait_ai), false)?;
    Ok(AiSessionStart { mode: "spawned".into(), prompt: String::new() })
}

/// Fallback da janela do MCP: compõe já com o motor interno.
#[tauri::command]
fn compose_internal(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    if state.session_running.load(Ordering::Relaxed) {
        return Err("A equipe ainda está trabalhando neste projeto.".into());
    }
    spawn_composition(app, &state, bundle, None, false)?;
    Ok(())
}

fn post_chat(bundle: &Path, kind: &str, role: &str, stage: &str, message: String) {
    let _ = project::append_chat(
        bundle,
        &ChatMsg {
            ts: util::now_iso(),
            kind: kind.into(),
            agent_role: role.into(),
            stage: stage.into(),
            message,
            progress_pct: None,
            preview_jump_sec: None,
            diff_summary: None,
        },
    );
}

/// Chat pela IA: resumo curto da mistura -> plano de ações em JSON -> o motor aplica.
fn chat_via_model(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    model: &AiModel,
    text: &str,
) -> Result<(), String> {
    let raw = std::fs::read(bundle.join("edl.json")).map_err(|_| "o áudio ainda não foi montado".to_string())?;
    let edl: Edl = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let prompt = project::build_chat_prompt(&project::mix_summary(&edl), text);
    let reply = ai::run_model(model, &prompt, None, std::time::Duration::from_secs(150))?;
    let plan = project::parse_chat_plan(&reply).map_err(|e| format!("{}: {}", model.label, e))?;
    let out = project::apply_chat_plan(paths, roots, bundle, &plan, &model.provider).map_err(|e| e.to_string())?;
    for role in out.agents_to_run {
        project::run_studio_agent(paths, roots, bundle, &role).map_err(|e| e.to_string())?;
    }
    if out.wants_new_variation {
        project::new_variation(paths, roots, bundle, || {}).map_err(|e| e.to_string())?;
    }
    Ok(())
}

const LOCAL_HELP: &str = "Exemplos que funcionam sem IA: \"aumentar lareira\", \"diminuir vento\", \"adicionar trovões de 2h a 6h\", \"remover vento\", \"adicionar riacho de 0h a 3h\". Para pedidos livres, escolha um modelo em Ajustes → Modelos de IA.";

/// Aplica um pedido em texto à mistura: a IA do chat tenta primeiro, o motor local cobre a falha.
fn ajustar_mistura(paths: &AppPaths, settings: &Settings, bundle: &Path, text: &str, avisar: impl Fn()) -> Result<(), String> {
    let edl_path = bundle.join("edl.json");
    let before = std::fs::read(&edl_path).map_err(|e| format!("Não consegui ler o projeto: {e}"))?;
    let norm = util::normalize_text(text);
    let variation = ["nova combinacao", "novo sorteio", "re-sortear", "nova variacao", "outra variacao"]
        .iter().any(|phrase| norm.contains(phrase));
    let models = ai_models::load_models(&paths.data_dir);
    let chat_model_id = ai_models::model_for("chat", settings.ai_models.as_ref(), &models);
    let model = models.iter().find(|m| m.id == chat_model_id && ai::runtime_available(m));
    let roots = &settings.vault_roots;

    post_chat(bundle, "user", "user", "chat", text.to_owned());
    let (role, activity) = match (variation, model) {
        (true, _) => ("system", "Criando uma variação da montagem…".into()),
        (false, Some(m)) => (m.provider.as_str(), format!("{} está lendo a mistura e preparando o ajuste…", m.label)),
        (false, None) => ("system", "O motor local está aplicando o pedido…".into()),
    };
    post_chat(bundle, "system", role, "thinking", activity);
    avisar();

    if variation {
        project::new_variation(paths, roots, bundle, &avisar)
            .map_err(|e| format!("Não consegui criar a variação: {e}"))?;
    } else {
        let model_issue = if let Some(m) = model {
            match chat_via_model(paths, roots, bundle, m, text) {
                Ok(()) if std::fs::read(&edl_path).is_ok_and(|after| after != before) => return Ok(()),
                Ok(()) => Some("O modelo não aplicou um ajuste de áudio.".to_string()),
                Err(e) if std::fs::read(&edl_path).is_ok_and(|after| after != before) => {
                    return Err(format!("Parte do ajuste foi aplicada. Uma etapa falhou: {e}"));
                }
                Err(e) => Some(e),
            }
        } else {
            None
        };
        match project::apply_chat_instruction(paths, roots, bundle, text) {
            Ok(_) if model_issue.is_some() => {
                post_chat(bundle, "system", "system", "info", "O motor local aplicou o ajuste.".into());
            }
            Ok(_) => {}
            Err(e) => {
                let why = if e.to_string() == project::NOT_UNDERSTOOD {
                    format!("Não consegui aplicar esse pedido. {LOCAL_HELP}")
                } else {
                    format!("Não consegui aplicar o ajuste: {e}")
                };
                return Err(model_issue.map_or(why.clone(), |issue| format!("{issue} {why}")));
            }
        }
    }
    if std::fs::read(&edl_path).is_ok_and(|after| after != before) {
        Ok(())
    } else {
        Err("O pedido não mudou a mistura. Tente indicar a camada e o ajuste desejado.".into())
    }
}

#[tauri::command]
async fn send_chat_message(
    text: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("Escreva o ajuste que deseja fazer.".into());
    }
    let bundle = state.active_bundle.lock().unwrap().clone()
        .ok_or_else(|| "Abra um projeto antes de editar.".to_string())?;
    let edl_path = bundle.join("edl.json");
    if !edl_path.exists() {
        return Err("O áudio ainda está sendo montado.".into());
    }
    let running = Arc::clone(&state.session_running);
    if running.swap(true, Ordering::AcqRel) {
        return Err("A equipe ainda está trabalhando. Aguarde para enviar outro pedido.".into());
    }

    let paths = state.paths.clone();
    let settings = state.settings.lock().unwrap().clone();
    let app_bg = app.clone();
    let job_bundle = bundle.clone();
    let result = tokio::task::spawn_blocking(move || ajustar_mistura(&paths, &settings, &job_bundle, &text, || { let _ = app_bg.emit("project-updated", ()); }))
        .await.unwrap_or_else(|_| Err("O processamento da edição foi interrompido.".into()));

    if let Err(message) = &result {
        post_chat(&bundle, "system", "system", "error", message.clone());
    }
    {
        let active = state.active_bundle.lock().unwrap();
        if active.as_ref() == Some(&bundle) {
            sync_player_from_bundle_edl(&bundle, &state.last_edl_bytes, &state.player);
        }
    }
    running.store(false, Ordering::Release);
    let _ = app.emit("project-updated", ());
    result
}

/// Nomes das gravações em português para a timeline (6.11.35). Traduz pelo modelo do chat os que
/// ainda não estão no cache `clip-names-pt.json`; sem modelo, devolve só o que já está no cache.
#[tauri::command]
async fn translate_clip_names(filenames: Vec<String>, state: State<'_, AppState>) -> Result<std::collections::HashMap<String, String>, String> {
    let paths = state.paths.clone();
    let settings = state.settings.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let cache_path = paths.data_dir.join("clip-names-pt.json");
        let mut cache: std::collections::HashMap<String, String> = std::fs::read(&cache_path).ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
        // Nomes que a IA já tentou nesta sessão não voltam a gastar o modelo a cada projeto aberto.
        static TRIED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let mut tried = TRIED.lock().unwrap();
        let missing: Vec<String> = filenames.iter().filter(|name| !cache.contains_key(*name) && !tried.contains(*name)).take(60).cloned().collect();
        tried.extend(missing.iter().cloned());
        drop(tried);
        if !missing.is_empty() {
            let models = ai_models::load_models(&paths.data_dir);
            let id = ai_models::model_for("chat", settings.ai_models.as_ref(), &models);
            if let Some(model) = models.iter().find(|m| m.id == id && ai::runtime_available(m)) {
                let prompt = format!(
                    "Traduza para português do Brasil o nome de cada gravação de som abaixo, como um rótulo curto (2 a 7 palavras), descrevendo o som em linguagem natural. Ignore números, códigos, taxa de amostragem e extensão. Exemplo: \"Rain Hitting Roof of a Tent 48000 1.wav\" vira \"Chuva no teto da barraca\". Devolva somente JSON: um objeto em que cada chave é o nome original exato e o valor é o rótulo.\n\n{}",
                    serde_json::to_string(&missing).unwrap_or_default()
                );
                if let Ok(reply) = ai::run_model(model, &prompt, None, std::time::Duration::from_secs(90)) {
                    let json = reply.find('{').zip(reply.rfind('}')).filter(|(a, b)| b > a).map(|(a, b)| &reply[a..=b]);
                    if let Some(labels) = json.and_then(|text| serde_json::from_str::<std::collections::HashMap<String, String>>(text).ok()) {
                        for name in &missing {
                            if let Some(label) = labels.get(name).map(|l| l.trim()).filter(|l| !l.is_empty() && l.chars().count() <= 60) {
                                cache.insert(name.clone(), label.to_owned());
                            }
                        }
                        if let Ok(bytes) = serde_json::to_vec_pretty(&cache) {
                            let _ = audion_engine::util::atomic_write(&cache_path, &bytes);
                        }
                    }
                }
            }
        }
        Ok(filenames.into_iter().filter_map(|name| cache.get(&name).map(|label| (name, label.clone()))).collect())
    }).await.map_err(|e| e.to_string())?
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AiAgentRole {
    role: String,
    label: String,
    model: String,
    provider: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AiProviderDto {
    id: String,
    label: String,
    available: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AiModelsDto {
    models: Vec<AiModel>,
    roles: Vec<AiAgentRole>,
    providers: Vec<AiProviderDto>,
    claude_available: bool,
}

#[tauri::command(async)]
fn list_ai_models(state: State<AppState>) -> Result<AiModelsDto, String> {
    let s = state.settings.lock().unwrap().clone();
    let models = ai_models::load_models(&state.paths.data_dir);
    let roles = ai_models::AI_AGENT_ROLES
        .iter()
        .map(|(r, label, _)| {
            let model = ai_models::model_for(r, s.ai_models.as_ref(), &models);
            let provider = models
                .iter()
                .find(|m| m.id == model)
                .map(|m| m.provider.clone())
                .unwrap_or_else(|| "claude".into());
            AiAgentRole { role: r.to_string(), label: label.to_string(), model, provider }
        })
        .collect();
    let avail = ai::available_runtimes();
    let providers = ai_models::PROVIDERS
        .iter()
        .map(|(id, label)| AiProviderDto {
            id: id.to_string(),
            label: label.to_string(),
            available: *id == "mcp" || avail.iter().any(|(r, ok)| r == id && *ok),
        })
        .collect();
    Ok(AiModelsDto {
        models,
        roles,
        providers,
        claude_available: claude_cli_available(),
    })
}

#[tauri::command]
fn set_agent_model(role: String, model: String, state: State<AppState>) -> Result<AiModelsDto, String> {
    let models = ai_models::load_models(&state.paths.data_dir);
    if !ai_models::AI_AGENT_ROLES.iter().any(|(r, _, _)| *r == role) {
        return Err(format!("agente desconhecido: {}", role));
    }
    if !models.iter().any(|m| m.id == model) {
        return Err(format!("modelo fora do catálogo: {}", model));
    }
    {
        let mut s = state.settings.lock().unwrap();
        s.ai_models.get_or_insert_with(Default::default).insert(role, model);
        s.save(&state.paths).map_err(|e| e.to_string())?;
    }
    list_ai_models(state)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SoundDescription {
    text: String,
    title: Option<String>,
    source: String,
    model: Option<String>,
    warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layer_map: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    act_starts: Vec<u64>,
}

/// Título sugerido sem IA, a partir do plano de cena.
fn local_title(plan: &ScenePlan) -> String {
    let lugar = match plan.environment_mode.as_str() {
        "indoor" => "na Janela",
        "sheltered" => "no Telhado",
        _ => "na Natureza",
    };
    let extra = if plan.included_elements.iter().any(|e| e == "lareira") {
        " com Lareira"
    } else if plan.included_elements.iter().any(|e| e == "trovao" || e == "trovoes") {
        " com Trovões"
    } else if plan.included_elements.iter().any(|e| e == "floresta") {
        " na Floresta"
    } else {
        ""
    };
    let fim = match plan.suggested_sensation.as_str() {
        "dormir_profundo" => "para Dormir",
        "foco" => "para Estudar e Focar",
        "meditar" => "para Meditar",
        "tempestade" => "Tempestade Intensa",
        _ => "para Relaxar",
    };
    format!("Som de Chuva {}{} (10 Horas {})", lugar, extra, fim)
}

/// v5: devolve a imagem como data URL, para a prévia aparecer de qualquer pasta
/// (Desktop, Downloads, D:...), sem depender do escopo do protocolo de arquivos.
#[tauri::command(async)]
fn load_image_preview(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        _ => return Err("formato de imagem não suportado".into()),
    };
    let meta = std::fs::metadata(&p).map_err(|_| "imagem não encontrada".to_string())?;
    if meta.len() > 40 * 1024 * 1024 {
        return Err("imagem grande demais (máx. 40 MB)".into());
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    Ok(format!("data:{};base64,{}", mime, base64_encode(&bytes)))
}

fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Título + descrição sonora editáveis a partir da imagem: IA escolhida (Claude, Codex ou Gemini) ou análise local.
#[tauri::command]
async fn designer_eligible_recordings(title: String, description: String, image_path: Option<String>, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let catalog = state.paths.catalog_db.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let name = image_path.as_deref().and_then(|value| Path::new(value).file_name())
            .and_then(|name| name.to_str()).unwrap_or_default();
        project::designer::eligible_recordings(&catalog, &roots, &title, &description, name)
            .map_err(|error| error.to_string())
    }).await.map_err(|error| error.to_string())?
}

/// Prévia das camadas que o texto da cena vira, sem compor nada.
#[tauri::command]
async fn designer_preview_layers(title: String, description: String, duration_sec: f64) -> Result<serde_json::Value, String> {
    tokio::task::spawn_blocking(move || project::designer::preview_layers(&title, &description, duration_sec))
        .await.map_err(|error| error.to_string())
}

#[tauri::command]
async fn describe_image_quick(
    image_path: String,
    notes: Option<String>,
    previous_title: Option<String>,
    state: State<'_, AppState>,
) -> Result<visual_narrative::QuickBrief, String> {
    let s = state.settings.lock().unwrap().clone();
    let models = ai_models::load_models(&state.paths.data_dir);
    let model_id = ai_models::model_for("descritor_imagem", s.ai_models.as_ref(), &models);
    let runs_here = |m: &AiModel| m.runtime != "mcp_host" && m.vision && ai::runtime_available(m);
    let model = models.iter().find(|m| m.id == model_id).filter(|m| runs_here(m)).cloned()
        .ok_or("Nenhum modelo com visão disponível para a prévia.")?;
    tokio::task::spawn_blocking(move || visual_narrative::describe_quick(&model, Path::new(&image_path),
        &notes.unwrap_or_default(), &previous_title.unwrap_or_default()))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn describe_image_sound(
    image_path: String,
    title: Option<String>,
    notes: Option<String>,
    visual: Option<visual_narrative::VisualRequest>,
    planner: Option<String>,
    state: State<'_, AppState>,
) -> Result<SoundDescription, String> {
    let s = state.settings.lock().unwrap().clone();
    let models = ai_models::load_models(&state.paths.data_dir);
    let model_id = planner.unwrap_or_else(||ai_models::model_for("descritor_imagem", s.ai_models.as_ref(), &models));
    let runs_here = |m: &AiModel| m.runtime != "mcp_host" && m.vision && ai::runtime_available(m);
    let model = models.into_iter().find(|m| m.id == model_id);
    let title = title.unwrap_or_default();
    let notes = notes.unwrap_or_default();
    let catalog = state.paths.catalog_db.clone();
    tokio::task::spawn_blocking(move || {
        if let Some(request) = visual {
            let history = audion_engine::creative::review_history(&catalog, None, 40).map_err(|error| error.to_string())?;
            // Rodízio: a IA vê quais sons tocaram nos últimos 40 vídeos (peso maior para os recentes).
            let request = request.with_recent_scenes(history).with_recent_files(visual_narrative::recent_sounds(&catalog))
                .with_durations(visual_narrative::sound_durations(&catalog));
            let m = model.as_ref().filter(|m| runs_here(m))
                .ok_or("O modelo escolhido não está disponível para analisar a imagem. Escolha outro em Novo projeto.")?;
            let warning = None;
            let brief = visual_narrative::describe(m, Path::new(&image_path), &notes, request)?;
            return Ok(SoundDescription { text: brief.description, title: brief.title, source: m.provider.clone(),
                model: Some(m.id.clone()), warning, layer_map: brief.layer_map, act_starts: brief.act_starts });
        }
        let local = |warning: Option<String>| {
            let plan = project::analyze_scene_brief(Some(&image_path), Some(&title), Some(&notes), None, None);
            SoundDescription {
                text: project::local_sound_description(&plan, &title),
                title: Some(local_title(&plan)),
                source: "local".into(),
                model: None,
                warning,
                layer_map: None,
                act_starts: Vec::new(),
            }
        };
        Ok(match model {
            Some(m) if m.runtime != "mcp_host" && m.vision && ai::runtime_available(&m) => {
                match ai::describe_image(&m, Path::new(&image_path), &title, &notes) {
                    Ok(b) => SoundDescription {
                        text: b.description,
                        title: b.title,
                        source: m.provider.clone(),
                        model: Some(m.id.clone()),
                        warning: None,
                        layer_map: None,
                        act_starts: Vec::new(),
                    },
                    Err(e) => local(Some(format!("{} Gerei pela análise local da imagem.", e))),
                }
            }
            Some(m) if m.runtime != "mcp_host" => local(Some(format!(
                "{} não está instalado neste PC; gerei pela análise local da imagem.",
                m.label
            ))),
            _ => local(Some("O descritor está em modo só MCP; gerei pela análise local da imagem.".into())),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_studio_agents() -> Vec<(String, String)> {
    project::STUDIO_AGENTS
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[tauri::command]
async fn run_studio_agent(role: String, app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    if state.session_running.swap(true, Ordering::Relaxed) {
        return Err("A equipe ainda está trabalhando neste projeto. Espere terminar.".into());
    }
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let b2 = bundle.clone();
    let progress = app.clone();
    let res = tokio::task::spawn_blocking(move || project::run_studio_agent_reporting(&paths, &roots, &b2, &role,
        &|done, total| { let _ = progress.emit("agent-progress", (done, total)); })).await;
    state.session_running.store(false, Ordering::Relaxed);
    let out = res.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    sync_player_from_bundle_edl(&bundle, &state.last_edl_bytes, &state.player);
    let _ = app.emit("project-updated", ());
    Ok(out)
}

#[tauri::command]
async fn cancel_variation(state: State<'_, AppState>) -> Result<(), String> {
    let (target, id) = state.variation_target.lock().unwrap().clone()
        .ok_or("A variação ainda não começou ou já foi salva.")?;
    tokio::task::spawn_blocking(move || audion_engine::composition::cancel(&target, &id))
        .await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn new_variation(avoid_repeats: Option<bool>, keep_manual: Option<bool>, app: AppHandle, state: State<'_, AppState>, wait_ai: bool) -> Result<ProjectInfo, String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    if state.session_running.swap(true, Ordering::AcqRel) {
        return Err("A equipe ainda está trabalhando neste projeto. Espere terminar.".into());
    }
    let settings = state.settings.lock().unwrap().clone();
    let brain = director_model(&state.paths, &settings).filter(|m| wait_ai && m.runtime != "mcp_host");
    let paths = state.paths.clone();
    let progress = state.variation_target.clone();
    let task = tokio::task::spawn_blocking(move || -> anyhow::Result<ProjectInfo> {
        let avoid = if avoid_repeats == Some(true) {
            encoder::originality(&paths, &bundle).map_err(anyhow::Error::msg)?.repeated_clips
        } else {
            Vec::new()
        };
        let variant = project::create_variation_bundle(&paths, &bundle, keep_manual.unwrap_or(true))?;
        memory::bind(&paths,&variant.project_id,&memory::channel(&paths,&project::project_info_at(&bundle)?.project_id)?)?;
        let target = PathBuf::from(&variant.bundle_path);
        let draft = audion_engine::director_draft::Draft::capture(&paths, &variant)?;
        audion_engine::composition::prepare(&target, &variant.project_id)?;
        *progress.lock().unwrap() = Some((target.clone(), variant.project_id.clone()));
        let update = || { let _ = app.emit("variation-progress", project::load_chat(&target)); };
        update();
        if let Some(model) = brain.as_ref().filter(|m| ai::runtime_available(m)) {
            if let Err(error) = ai_direct(&paths, &target, model) {
                let _ = std::fs::remove_file(target.join(audion_engine::creative::AI_BRIEF_FILE));
                post_chat(&target, "system", "system", "info", format!("{error} Segui com o motor interno."));
            }
        }
        let outcome = project::run_team_avoiding(&paths, &settings.vault_roots, &target, &avoid, update).map(|project| project.info);
        if outcome.is_err() && !target.join("edl.json").exists() {
            if !audion_engine::composition::cancelled(&target) {
                audion_engine::composition::cancel(&target, &variant.project_id)?;
            }
            if let Err(err) = draft.discard(&paths, &target, &variant.project_id) {
                let cause = outcome.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
                anyhow::bail!("{cause} A pasta da tentativa ficou em {}. {err}", target.display());
            }
        }
        outcome
    }).await;
    *state.variation_target.lock().unwrap() = None;
    state.session_running.store(false, Ordering::Release);
    let info = task.map_err(|e| e.to_string())?.map_err(|e| format!("Não consegui gerar a variação: {e}"))?;
    Ok(info)
}

#[tauri::command]
fn set_project_loop(seconds: Option<u32>, state: State<'_, AppState>) -> Result<ProjectInfo, String> {
    let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "Abra um projeto primeiro.".to_string())?;
    project::save_loop_preference(&bundle, seconds).map_err(|e| e.to_string())
}

#[tauri::command]
fn extend_layer(mut edl: Edl, track_id: String, target: f64) -> Result<Edl, String> {
    project::extend_layer(&mut edl, &track_id, target).map_err(|e| e.to_string())?;
    Ok(edl)
}

#[tauri::command]
async fn add_requested_layer(name: String, description: String, app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    add_layer_with(app, state, move |paths, roots, bundle| project::add_requested_layer(paths, roots, bundle, &name, &description)).await
}

/// Põe no projeto uma camada sugerida (ver `suggest_layers`).
#[tauri::command]
async fn add_suggested_layer(suggestion: LayerSuggestion, app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    add_layer_with(app, state, move |paths, roots, bundle| project::suggest::add_suggested_layer(paths, roots, bundle,
        &suggestion.clip_id, &suggestion.name, suggestion.per_hour, suggestion.level_db, suggestion.pan)).await
}

#[derive(serde::Deserialize)]
struct LayerSuggestion { clip_id: String, name: String, per_hour: f64, level_db: f64, pan: f64 }

/// Ideias de camadas novas para o projeto aberto. Com `use_ai`, quem escolhe é o modelo do chat.
#[tauri::command]
async fn suggest_layers(seen: Vec<String>, use_ai: bool, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "Abra um projeto primeiro.".to_string())?;
    let paths = state.paths.clone();
    let settings = state.settings.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let roots = &settings.vault_roots;
        if !use_ai {
            let items = project::suggest::suggest_layers(&paths, roots, &bundle, &seen).map_err(|error| error.to_string())?;
            return Ok(serde_json::json!({ "source": "Bruma", "items": items }));
        }
        let models = ai_models::load_models(&paths.data_dir);
        let id = ai_models::model_for("chat", settings.ai_models.as_ref(), &models);
        let model = models.iter().find(|model| model.id == id && ai::runtime_available(model))
            .ok_or_else(|| "Escolha um modelo de IA para o Chat em Ajustes → Modelos de IA.".to_string())?;
        let (prompt, options, usage) = project::suggest::ai_request(&paths, roots, &bundle, &seen).map_err(|error| error.to_string())?;
        let reply = ai::run_model(model, &prompt, None, std::time::Duration::from_secs(150))?;
        let items = project::suggest::read_ai_reply(&reply, &options, &usage).map_err(|error| error.to_string())?;
        Ok(serde_json::json!({ "source": model.label, "items": items }))
    }).await.map_err(|error| error.to_string())?
}

/// Selo de qualidade da gravação clicada. `library`: fora de um projeto, vale o canal escolhido.
#[tauri::command]
async fn diagnose_clip(clip_id: String, library: bool, state: State<'_, AppState>) -> Result<project::suggest::ClipDiagnosis, String> {
    let bundle = state.active_bundle.lock().unwrap().clone().filter(|_| !library);
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || {
        let id = bundle.map(|b| project::project_info_at(&b)).transpose()?.map(|info| info.project_id);
        project::suggest::diagnose_clip(&paths, id.as_deref(), &clip_id)
    }).await.map_err(|error| error.to_string())?.map_err(|error: anyhow::Error| error.to_string())
}

/// Gravações do acervo para a superfície escolhida ao criar.
#[tauri::command]
async fn surface_recordings(surface: String, state: State<'_, AppState>) -> Result<Vec<project::suggest::SurfaceRecording>, String> {
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || project::suggest::surface_recordings(&paths, &roots, &surface).map_err(|error| error.to_string()))
        .await.map_err(|error| error.to_string())?
}

async fn add_layer_with(app: AppHandle, state: State<'_, AppState>,
    add: impl FnOnce(&AppPaths, &[String], &Path) -> anyhow::Result<String> + Send + 'static) -> Result<String, String> {
    let bundle = state.active_bundle.lock().unwrap().clone().ok_or_else(|| "Abra um projeto primeiro.".to_string())?;
    if state.session_running.swap(true, Ordering::AcqRel) {
        return Err("A equipe ainda está trabalhando. Aguarde para adicionar a camada.".into());
    }
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let work = bundle.clone();
    let result = tokio::task::spawn_blocking(move || add(&paths, &roots, &work)).await;
    state.session_running.store(false, Ordering::Release);
    let id = result.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    if state.active_bundle.lock().unwrap().as_ref() == Some(&bundle) {
        sync_player_from_bundle_edl(&bundle, &state.last_edl_bytes, &state.player);
        let _ = app.emit("project-updated", ());
    }
    Ok(id)
}


// ======================= v5.1: acervo local e pacotes =======================

/// Pasta "acervo" ao lado do executável.
fn bundled_library_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|d| d.join("acervo"))
}

fn is_cloud_path(p: &str) -> bool {
    let n = util::normalize_text(p);
    n.contains("meu drive") || n.contains("my drive") || n.contains("google drive") || n.contains("onedrive") || n.contains("dropbox")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct LibraryStatus {
    roots: Vec<String>,
    cloud_roots: Vec<String>,
    local_default: String,
    local_exists: bool,
    busy: bool,
}

#[tauri::command(async)]
fn library_status(state: State<AppState>) -> LibraryStatus {
    let s = state.settings.lock().unwrap().clone();
    let local = bundled_library_dir().unwrap_or_else(|| state.paths.data_dir.join("acervo"));
    LibraryStatus {
        cloud_roots: s.vault_roots.iter().filter(|r| is_cloud_path(r)).cloned().collect(),
        roots: s.vault_roots,
        local_exists: local.is_dir(),
        local_default: local.to_string_lossy().into_owned(),
        busy: state.session_running.load(Ordering::Relaxed),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct LibraryDone {
    ok: bool,
    message: String,
}

/// Roda uma tarefa de acervo em segundo plano, reindexa e avisa a interface.
fn spawn_library_job<J>(app: AppHandle, state: &State<AppState>, job: J) -> Result<(), String>
where
    J: FnOnce(&AppPaths, &Arc<AtomicBool>, &AppHandle) -> Result<(String, Option<Vec<String>>), String> + Send + 'static,
{
    if state.session_running.swap(true, Ordering::Relaxed) {
        return Err("Há outra tarefa em andamento. Espere terminar.".into());
    }
    let paths = state.paths.clone();
    let running = Arc::clone(&state.session_running);
    let cancel = Arc::clone(&state.library_cancel);
    cancel.store(false, Ordering::Relaxed);
    let settings_now = state.settings.lock().unwrap().clone();
    std::thread::spawn(move || {
        let res = job(&paths, &cancel, &app);
        let done = match res {
            Ok((msg, new_roots)) => {
                let mut s = settings_now;
                if let Some(r) = new_roots {
                    s.vault_roots = r;
                    let _ = s.save(&paths);
                }
                let app2 = app.clone();
                let scan = catalog::scan_vault(&paths.catalog_db, &s.vault_roots, |p| {
                    let _ = app2.emit("scan-progress", p);
                });
                // Atualiza os ajustes em memória do app.
                if let Some(st) = app.try_state::<AppState>() {
                    *st.settings.lock().unwrap() = s.clone();
                }
                match scan {
                    Ok(sum) => LibraryDone { ok: true, message: format!("{} Catálogo: {} gravações.", msg, sum.indexed) },
                    Err(e) => LibraryDone { ok: false, message: format!("{} Mas a reindexação falhou: {}", msg, e) },
                }
            }
            Err(e) => LibraryDone { ok: false, message: e },
        };
        running.store(false, Ordering::Relaxed);
        let _ = app.emit("library-done", done);
    });
    Ok(())
}

/// Copia o acervo (ex.: do Google Drive) para uma pasta local e passa a usar a cópia.
#[tauri::command]
fn copy_library_to_local(dest: Option<String>, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let s = state.settings.lock().unwrap().clone();
    let dest = dest
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .or_else(bundled_library_dir)
        .ok_or_else(|| "escolha uma pasta de destino".to_string())?;
    let sources: Vec<String> = s.vault_roots.iter().filter(|r| Path::new(r) != dest.as_path()).cloned().collect();
    spawn_library_job(app, &state, move |_paths, cancel, app| {
        let r = audion_engine::library::copy_library(&sources, &dest, cancel, |p| {
            let _ = app.emit("library-progress", p);
        })
        .map_err(|e| e.to_string())?;
        // A cópia local substitui as pastas de nuvem; pastas locais extras continuam.
        let mut roots = vec![r.dest.clone()];
        roots.extend(sources.into_iter().filter(|x| !is_cloud_path(x)));
        Ok((r.message, Some(roots)))
    })
}

#[tauri::command]
fn cancel_library_job(state: State<AppState>) {
    state.library_cancel.store(true, Ordering::Relaxed);
}

/// Cria um pacote `.audionpack` com as gravações indexadas desde `since` (AAAA-MM-DD) ou todas.
#[tauri::command]
fn export_library_pack(since: Option<String>, out_file: String, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let mut out = PathBuf::from(out_file);
    if out.extension().and_then(|e| e.to_str()) != Some("audionpack") {
        out.set_extension("audionpack");
    }
    spawn_library_job(app, &state, move |paths, _cancel, app| {
        let r = audion_engine::library::export_pack(
            &paths.catalog_db,
            &roots,
            since.as_deref().filter(|d| !d.trim().is_empty()),
            &out,
            |p| {
                let _ = app.emit("library-progress", p);
            },
        )
        .map_err(|e| e.to_string())?;
        Ok((format!("{} Salvo em {}.", r.message, r.dest), None))
    })
}

/// Importa um `.audionpack` para o acervo local (pasta "acervo" ao lado do programa por padrão).
#[tauri::command]
fn import_library_pack(pack: String, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let s = state.settings.lock().unwrap().clone();
    let dest = s
        .vault_roots
        .iter()
        .find(|r| !is_cloud_path(r) && Path::new(r).is_dir())
        .map(PathBuf::from)
        .or_else(bundled_library_dir)
        .ok_or_else(|| "não encontrei uma pasta de acervo local".to_string())?;
    let roots = s.vault_roots.clone();
    spawn_library_job(app, &state, move |_paths, _cancel, app| {
        let r = audion_engine::library::import_pack(Path::new(&pack), &dest, |p| {
            let _ = app.emit("library-progress", p);
        })
        .map_err(|e| e.to_string())?;
        let d = dest.to_string_lossy().into_owned();
        let mut new_roots = roots.clone();
        if !new_roots.iter().any(|x| Path::new(x) == dest.as_path()) {
            new_roots.insert(0, d);
        }
        Ok((r.message, Some(new_roots)))
    })
}


// ======================= v5.2: chaves de API (opcionais) =======================

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ApiKeysStatus {
    claude: bool,
    codex: bool,
    gemini: bool,
}

#[tauri::command(async)]
fn api_keys_status() -> ApiKeysStatus {
    ApiKeysStatus { claude: keys::has("claude"), codex: keys::has("codex"), gemini: keys::has("gemini") }
}

#[tauri::command]
fn set_api_key(provider: String, key: String) -> Result<ApiKeysStatus, String> {
    keys::set(&provider, &key)?;
    Ok(api_keys_status())
}

#[tauri::command]
fn remove_api_key(provider: String) -> Result<ApiKeysStatus, String> {
    keys::remove(&provider)?;
    Ok(api_keys_status())
}

#[tauri::command]
fn set_headphone_mode(enabled: bool, app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let bundle = state
        .active_bundle
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "nenhum projeto aberto".to_string())?;
    project::set_headphone_mode(&bundle, enabled).map_err(|e| e.to_string())?;
    sync_player_from_bundle_edl(&bundle, &state.last_edl_bytes, &state.player);
    let _ = app.emit("project-updated", ());
    Ok(())
}

#[tauri::command]
fn stop_ai_session(state: State<AppState>) {
    state.session_running.store(false, Ordering::Relaxed);
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("caminho não existe: {}", path));
    }
    Command::new("explorer.exe")
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn file_sig(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mt = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    Some(format!("{}:{}", meta.len(), mt))
}

fn spawn_bundle_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_bundle: Option<PathBuf> = None;
        let mut last_sig = String::new();
        let mut last_edl_sig = String::new();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(600));
            let st = app.state::<AppState>();
            if agente::pedido_de_abertura(&st.paths).is_some() && !st.session_running.load(Ordering::Acquire) {
                let _ = app.emit("abrir-projeto", ());
            }
            let bundle = st.active_bundle.lock().unwrap().clone();
            let Some(b) = bundle else {
                last_bundle = None;
                last_sig.clear();
                last_edl_sig.clear();
                continue;
            };

            let mut sig = String::new();
            for fname in ["edl.json", "report.json", "chat_transcript.jsonl"] {
                if let Some(fsig) = file_sig(&b.join(fname)) {
                    sig.push_str(&format!("{}:{};", fname, fsig));
                }
            }
            let edl_sig = file_sig(&b.join("edl.json")).unwrap_or_default();

            if last_bundle.as_ref() != Some(&b) {
                last_bundle = Some(b);
                last_sig = sig;
                last_edl_sig = edl_sig;
                continue;
            }

            if !edl_sig.is_empty() && edl_sig != last_edl_sig {
                last_edl_sig = edl_sig;
                if let Ok(bytes) = std::fs::read(b.join("edl.json")) {
                    let changed_externally = {
                        let guard = st.last_edl_bytes.lock().unwrap();
                        guard.as_deref() != Some(bytes.as_slice())
                    };
                    if changed_externally {
                        if let Ok(edl) = serde_json::from_slice::<Edl>(&bytes) {
                            *st.last_edl_bytes.lock().unwrap() = Some(bytes);
                            st.player.update_edl(edl);
                        }
                    }
                }
            }

            if !sig.is_empty() && sig != last_sig {
                let prev_empty = last_sig.is_empty();
                last_sig = sig;
                if !prev_empty {
                    let _ = app.emit("project-updated", ());
                }
            }
        }
    });
}

#[tauri::command]
fn validate_rain_score(json: String) -> Result<Value, String> {
    let score = audion_engine::rain_score::RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
    serde_json::to_value(score.summary()).map_err(|err| err.to_string())
}

#[tauri::command]
async fn preview_rain_score(app: AppHandle, state: State<'_, AppState>, json: String) -> Result<Vec<audion_engine::rain_render::RainSample>, String> {
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || {
        let score = audion_engine::rain_score::RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
        let destination = std::env::temp_dir()
            .join("AudionStudioV6")
            .join(format!("preview-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|err| err.to_string())?.as_nanos()));
        let samples = audion_engine::rain_render::previews_with_library(&score, &destination, &roots)
            .map_err(|err| format!("{err:#}"))?;
        let scope = app.asset_protocol_scope();
        for sample in &samples {
            scope.allow_file(&sample.path).map_err(|err| err.to_string())?;
        }
        Ok(samples)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn export_rain_score(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
    destination: String,
    loop_tail_seconds: Option<u32>,
) -> Result<audion_engine::rain_render::RainSample, String> {
    use audion_engine::rain_render::{self, AudioFormat};
    use audion_engine::rain_score::RainScore;
    let score = RainScore::parse(&json).map_err(|err| format!("{err:#}"))?;
    let output = PathBuf::from(destination);
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut job = state.rain_export.lock().unwrap();
        if job.is_some() {
            return Err("Já existe uma exportação de partitura em andamento.".into());
        }
        *job = Some(cancel.clone());
    }
    let result = tokio::task::spawn_blocking(move || {
        let progress = |value| {
            anyhow::ensure!(!cancel.load(Ordering::Relaxed), "Exportação cancelada.");
            let _ = app.emit("rain-export-progress", value);
            Ok(())
        };
        match loop_tail_seconds {
            Some(seconds) => rain_render::render_looped_library_progress(&score, &output, &roots, seconds, progress),
            None => rain_render::render_library_progress(&score, &output, 0.0, score.duration_seconds, AudioFormat::Flac, &roots, progress),
        }.map_err(|err| format!("{err:#}"))
    }).await;
    *state.rain_export.lock().unwrap() = None;
    result.map_err(|err| err.to_string())?
}

#[tauri::command]
fn cancel_rain_export(state: State<'_, AppState>) {
    if let Some(job) = state.rain_export.lock().unwrap().as_ref() {
        job.store(true, Ordering::Relaxed);
    }
}

// Windows queries ICON_BIG for the taskbar and ICON_SMALL for the title bar.
// Keep the two handles alive for the lifetime of our single main window.
#[cfg(windows)]
fn set_shell_icons(window: &tauri::WebviewWindow) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ExtractIconExW(file: *const u16, index: i32, large: *mut isize, small: *mut isize, count: u32) -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    }
    let (Ok(hwnd), Ok(path)) = (window.hwnd(), std::env::current_exe()) else { return };
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut big, mut small) = (0, 0);
    // SAFETY: the path is terminated, output buffers each hold one icon,
    // and setup runs on the UI thread with a live native window.
    unsafe {
        ExtractIconExW(file.as_ptr(), 0, &mut big, &mut small, 1);
        for (kind, icon) in [(0, small), (1, big)] {
            if icon != 0 {
                SendMessageW(hwnd.0 as isize, 0x0080, kind, icon);
            }
        }
    }
}

fn main() {
    let data_dir = std::env::var_os("BRUMA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let executable = std::env::current_exe().expect("executável do Audion indisponível");
            executable.with_file_name("Dados-v1")
        });
    let paths = AppPaths::resolve(Some(data_dir)).expect("falha ao inicializar diretórios");
    if encoder::standalone() {
        encoder::run(paths);
        return;
    }
    let mut settings = Settings::load(&paths);
    // v5.1: pasta "acervo" ao lado do programa entra sozinha no acervo (somente leitura).
    if let Some(local) = bundled_library_dir().filter(|p| p.is_dir()) {
        let l = local.to_string_lossy().into_owned();
        if !settings.vault_roots.iter().any(|r| Path::new(r) == local.as_path()) {
            settings.vault_roots.insert(0, l);
        }
    }
    // Antes de gravar os ajustes: o agente roda ao lado da janela aberta e não pode mexer neles.
    if let Some(pedido) = agente::pedido() {
        std::process::exit(agente::executar(&paths, &settings, &pedido));
    }
    let _ = settings.save(&paths);

    // Suporte a execução CLI utilitária para pré-indexar o acervo ou testar composição sem abrir janela
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a=="--cli-index"){
        let s=catalog::index_vault(&paths.catalog_db,&settings.vault_roots,|_|{}).expect("index");
        std::fs::write(paths.catalog_db.with_file_name("index-summary.json"),serde_json::to_vec(&s).unwrap()).unwrap();
        return;
    }
    if args.iter().any(|a| a == "--cli-scan") {
        
        let summary = catalog::scan_vault(&paths.catalog_db, &settings.vault_roots, |p| {
            if p.done == 1 || p.done % 40 == 0 || p.done == p.total {
                println!("[{}/{}] {}", p.done, p.total, p.current);
            }
        })
        .expect("falha no scan");
        println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        return;
    }

    if std::env::var_os("BRUMA_REGISTER_ON_START").is_some() {
        let _ = register_antigravity_mcp_impl(&paths, &settings);
    }
    let active = project::get_active_bundle(&paths);
    let initial_edl_bytes = active
        .as_ref()
        .and_then(|b| std::fs::read(b.join("edl.json")).ok());

    let app_state = AppState {
        paths,
        settings: Mutex::new(settings),
        active_bundle: Mutex::new(active),
        variation_target: Arc::default(),
        director_draft: Mutex::new(None),
        edl_gate: Arc::new(Mutex::new(())),
        last_edl_bytes: Arc::new(Mutex::new(initial_edl_bytes)),
        export_cancel: Arc::new(AtomicBool::new(false)),
        rain_export: Mutex::new(None),
        library_cancel: Arc::new(AtomicBool::new(false)),
        session_running: Arc::new(AtomicBool::new(false)),
        player: Arc::new(NativePlayer::new()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(|app| {
            let paths = app.state::<AppState>().paths.clone();
            // A tela só abre arquivos dos projetos (capas e prévias); os temporários são liberados um a um.
            app.asset_protocol_scope().allow_directory(&paths.projects_dir, true)?;
            let data = paths.data_dir.join("WebView");
            let window = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .data_directory(data)
                .build()?;
            #[cfg(windows)]
            set_shell_icons(&window);
            // Enquanto a trava existe, o modo agente sabe que há janela para receber o projeto.
            app.manage(agente::travar_janela(&app.state::<AppState>().paths));
            spawn_bundle_watcher(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![video::project_cover,intelligence::creative_action,take_open_request,channel_peaks,label_session,session_snapshot,import_recording,
            translate_clip_names,
            ambient_bridge::import_ambient_wav_to_layer,
            ambient_bridge::export_project_tracks_for_ambient,
            ambient_bridge::export_project_arrangement_for_ambient,
            place_library_clip,
            list_library,
            library_preview,
            validate_rain_score,
            preview_rain_score,
            rain_ui::rain_library_files,
            rain_ui::normalize_rain_project,
            rain_ui::save_rain_workspace,
            rain_ui::open_rain_workspace,
            rain_ui::list_rain_workspaces,
            rain_ui::audition_rain_score,
            rain_ui::audition_rain_thunder,
            rain_ui::save_rain_json,
            rain_ui::direct_rain_controls,
            export_rain_score,
            cancel_rain_export,
            get_settings,
            update_settings,
            set_vault_roots,
            set_provider,
            list_audio_devices, list_irs,
            get_cache_stats,
            clear_cache,
            scan_vault,
            get_categories,
            create_project,
            list_projects,
            project_listing_stats,
            open_project,
            get_project_state,
            save_edl,
            merge_track_clips,
            native_update_edl,
            undo_edl,
            redo_edl,
            get_track_overviews,
            get_clip_peaks,
            preview_render,
            analyze_image,
            analyze_scene_brief,
            native_play,
            native_preview_pause,
            native_stop,
            native_seek,
            native_span,
            describe_image_quick,
            native_volume,
            native_prepare,
            native_position,
            estimate_export,
            check_export_originality,
            start_export,
            encoder::open_encoder,
            encoder::queue_summary,
            cancel_export,
            export_audition_session,
            get_ai_status,
            register_antigravity_mcp,
            start_ai_session,
            cancel_composition,
            send_chat_message,
            stop_ai_session,
            open_path,
            list_ai_models,
            connections::provider_action,
            set_agent_model,
            describe_image_sound,
            designer_eligible_recordings,
            designer_preview_layers,
            list_studio_agents,
            run_studio_agent,
            new_variation,
            cancel_variation,
            set_project_loop,
            extend_layer,
            suggest_layers, add_suggested_layer, surface_recordings, diagnose_clip, add_requested_layer,
            set_headphone_mode,
            load_image_preview,
            video::prepare_video,
            compose_internal,
            library_status,
            copy_library_to_local,
            cancel_library_job,
            export_library_pack,
            import_library_pack,
            api_keys_status,
            set_api_key,
            remove_api_key
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar Bruma Studio");
}

#[tauri::command]
async fn import_recording(path:String, at:f64,state:State<'_,AppState>)->Result<(),String>{
    let bundle=state.active_bundle.lock().unwrap().clone().ok_or("Abra um projeto.")?;
    let paths=state.paths.clone();
    let gate=Arc::clone(&state.edl_gate);
    let dest=bundle.clone();
    tokio::task::spawn_blocking(move||audion_engine::clip_bounce::import_recording(&paths,&dest,std::path::Path::new(&path),at,&gate))
        .await.map_err(|e|e.to_string())?.map_err(|e|e.to_string())?;
    if state.active_bundle.lock().unwrap().as_ref()==Some(&bundle){
        sync_player_from_bundle_edl(&bundle,&state.last_edl_bytes,&state.player);
    }
    Ok(())
}

#[tauri::command]
fn label_session(title:String,project_id:String,state:State<AppState>)->Result<(),String>{
    let _lock=state.edl_gate.lock().map_err(|_|"Ocupado")?;
    let bundle=state.active_bundle.lock().unwrap().clone().ok_or("Abra um projeto.")?;
    let path=bundle.join("manifest.json");
    let mut info:ProjectInfo=serde_json::from_slice(&std::fs::read(&path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if project_id!=info.project_id || title.trim().is_empty() || title.chars().count()>150{return Err("Confira o nome e o projeto aberto.".into())}
    info.title=title.trim().into();
    util::atomic_write(&path,&serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    project::set_active_project(&state.paths,&info).map_err(|e|e.to_string())
}
#[tauri::command]
fn session_snapshot(path:String,state:State<AppState>)->Result<(),String>{
    let bundle=state.active_bundle.lock().unwrap().clone().ok_or("Abra um projeto.")?;
    let file=std::path::Path::new(&path);
    if file.extension().and_then(|e|e.to_str())!=Some("json") || file.starts_with(&bundle){return Err("Escolha um .json fora da pasta do projeto".into())}
    let bytes=std::fs::read(bundle.join("edl.json")).map_err(|e|e.to_string())?;
    util::atomic_write(file,&bytes).map_err(|e|e.to_string())
}



#[tauri::command]
fn channel_peaks()->Vec<[f32;2]>{mixer::take_peaks()}
