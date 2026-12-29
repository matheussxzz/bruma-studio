use super::{sync_player_from_bundle_edl, AppState};
use audion_engine::clip_bounce;
use audion_engine::decode;
use audion_engine::edl::{self, ColorToken, CrossfadeCurve, Edl, RemixMode, Segment, Track, TrackRole};
use audion_engine::mixer::ChunkedMixer;
use audion_engine::paths::AppPaths;
use audion_engine::project::{self, ProjectInfo};
use audion_engine::render::WavRf64Writer;
use audion_engine::util;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_IMPORT_WAV_BYTES: usize = 256 * 1024 * 1024;
const PEAK_BUCKETS: usize = 1200;

static UNIQUE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImportAmbientWavResult {
    pub ok: bool,
    pub saved_path: String,
    pub layer_name: String,
    pub attached_mode: String,
    pub track_index: Option<usize>,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BrumaAmbientTrackStem {
    pub track_id: String,
    pub index: usize,
    pub name: String,
    pub gain_db: f64,
    pub pan: f64,
    pub muted: bool,
    pub solo: bool,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub wav_base64: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BrumaAmbientProjectPayload {
    pub project_id: String,
    pub project_name: String,
    pub duration_sec: f64,
    pub tracks: Vec<BrumaAmbientTrackStem>,
}

/// Serializa amostras estéreo f32 [-1, 1] em um arquivo RIFF/WAVE 16-bit PCM em memória,
/// aplicando um micro fade-in/out de 10 ms nas bordas para loop limpo no Estúdio WASM.
fn encode_wav16_pcm_bytes(sample_rate: u32, samples: &[[f32; 2]]) -> Vec<u8> {
    let frames = samples.len();
    let data_bytes = (frames * 4) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate.saturating_mul(4);
    let fade_frames = ((sample_rate as usize) / 100).min(frames / 4);

    let mut out = Vec::with_capacity(44 + frames * 4);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes());  // PCM format
    out.extend_from_slice(&2u16.to_le_bytes());  // stereo
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());  // block align (2ch * 2B)
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for (i, &[l, r]) in samples.iter().enumerate() {
        let env = if fade_frames > 0 && i < fade_frames {
            i as f32 / fade_frames as f32
        } else if fade_frames > 0 && i + fade_frames >= frames {
            (frames - 1 - i) as f32 / fade_frames as f32
        } else {
            1.0
        };
        let li = ((l * env).clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let ri = ((r * env).clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&li.to_le_bytes());
        out.extend_from_slice(&ri.to_le_bytes());
    }
    out
}

fn export_bundle_tracks_for_ambient(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    preview_sec: Option<f64>,
) -> Result<BrumaAmbientProjectPayload, String> {
    let manifest_path = bundle.join("manifest.json");
    let edl_path = bundle.join("edl.json");
    if !manifest_path.is_file() || !edl_path.is_file() {
        return Ok(BrumaAmbientProjectPayload {
            project_id: String::new(),
            project_name: String::new(),
            duration_sec: 0.0,
            tracks: Vec::new(),
        });
    }

    let info: ProjectInfo = serde_json::from_slice(
        &std::fs::read(&manifest_path).map_err(|e| format!("Falha ao ler manifest.json: {e}"))?,
    )
    .map_err(|e| format!("manifest.json inválido: {e}"))?;
    let edl: Edl = serde_json::from_slice(
        &std::fs::read(&edl_path).map_err(|e| format!("Falha ao ler edl.json: {e}"))?,
    )
    .map_err(|e| format!("edl.json inválido: {e}"))?;

    let total_dur = (edl.total_duration_sec as f64).max(1.0);
    let stem_sec = preview_sec
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(32.0)
        .clamp(8.0, 64.0)
        .min(total_dur);
    let sample_rate = if edl.sample_rate > 0 { edl.sample_rate } else { 44_100 };

    let mut stems = Vec::with_capacity(edl.tracks.len());
    for (index, trk) in edl.tracks.iter().enumerate() {
        let mut single_trk = trk.clone();
        single_trk.gain_db = 0.0;
        single_trk.mute = Some(false);
        single_trk.solo = Some(false);

        let mut single_edl = edl.clone().without_sleep_layers();
        single_edl.sample_rate = sample_rate;
        single_edl.tracks = vec![single_trk];

        // Se a faixa só entra mais tarde na timeline (ex.: trovões ou vento em ato posterior),
        // captura a janela a partir do início real dela para não gerar um stem silencioso.
        let earliest_seg = trk
            .segments
            .iter()
            .map(|s| s.timeline_start_sec)
            .filter(|t| t.is_finite() && *t >= 0.0)
            .fold(f64::INFINITY, f64::min);
        let render_start = if earliest_seg.is_finite() && earliest_seg >= stem_sec * 0.5 {
            earliest_seg.min((total_dur - stem_sec).max(0.0))
        } else {
            0.0
        };

        let samples = match ChunkedMixer::new(
            &single_edl,
            &paths.catalog_db,
            roots,
            Some(&paths.cache_dir),
        ) {
            Ok(mut mixer) => mixer
                .render_window(&single_edl, render_start, stem_sec, 1.0)
                .unwrap_or_else(|_| vec![[0.0f32; 2]; (stem_sec * sample_rate as f64).round() as usize]),
            Err(_) => vec![[0.0f32; 2]; (stem_sec * sample_rate as f64).round() as usize],
        };

        let actual_dur = samples.len() as f64 / sample_rate as f64;
        let wav_bytes = encode_wav16_pcm_bytes(sample_rate, &samples);
        let wav_base64 = crate::base64_encode(&wav_bytes);

        stems.push(BrumaAmbientTrackStem {
            track_id: trk.id.clone(),
            index,
            name: trk.name.clone(),
            gain_db: trk.gain_db,
            pan: trk.pan,
            muted: trk.mute.unwrap_or(false),
            solo: trk.solo.unwrap_or(false),
            duration_sec: actual_dur,
            sample_rate,
            wav_base64,
        });
    }

    Ok(BrumaAmbientProjectPayload {
        project_id: info.project_id,
        project_name: info.title,
        duration_sec: stem_sec,
        tracks: stems,
    })
}

#[tauri::command]
pub async fn export_project_tracks_for_ambient(
    preview_sec: Option<f64>,
    state: State<'_, AppState>,
) -> Result<BrumaAmbientProjectPayload, String> {
    let Some(bundle) = state.active_bundle.lock().unwrap().clone() else {
        return Ok(BrumaAmbientProjectPayload {
            project_id: String::new(),
            project_name: String::new(),
            duration_sec: 0.0,
            tracks: Vec::new(),
        });
    };
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();

    tokio::task::spawn_blocking(move || {
        export_bundle_tracks_for_ambient(&paths, &roots, &bundle, preview_sec)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Decodifica base64 padrão (aceita prefixo opcional `data:...;base64,` e espaços/quebras de linha).
fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let payload = match input.split_once(",") {
        Some((head, tail)) if head.trim_start().starts_with("data:") && head.contains(";base64") => tail,
        _ => input,
    };

    let mut out = Vec::with_capacity((payload.len() / 4) * 3);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut pad = 0usize;

    for b in payload.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            pad += 1;
            continue;
        }
        if pad > 0 {
            return Err("Base64 inválido: dados após padding '='.".into());
        }
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("Base64 inválido no WAV enviado pelo Ambient Studio.".into()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
            if out.len() > MAX_IMPORT_WAV_BYTES {
                return Err("Arquivo WAV excede o limite de 256 MB para importação.".into());
            }
        }
    }

    if out.len() < 44 {
        return Err("Arquivo WAV vazio ou incompleto.".into());
    }
    if &out[..4] != b"RIFF" && &out[..4] != b"RF64" {
        return Err("Conteúdo recebido não possui cabeçalho WAV (RIFF/RF64).".into());
    }
    Ok(out)
}

fn sanitize_slug(name: &str) -> String {
    let normalized = util::normalize_text(name);
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_sep = false;
        } else if !prev_sep && !slug.is_empty() {
            slug.push('_');
            prev_sep = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "ambient_layer".into()
    } else {
        trimmed
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn next_unique_u128(seed_bytes: &[u8]) -> u128 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = UNIQUE_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
    let mut hash: u128 = 0xcbf2_9ce4_8422_2325_u128 ^ nanos ^ (seq << 64);
    for &b in seed_bytes.iter().take(256) {
        hash ^= b as u128;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3_u128);
    }
    hash ^ (seq.wrapping_mul(0x9e37_79b9_7f4a_7c15_u128))
}

fn make_unique_track_id(edl: &Edl, slug: &str, unique: u128) -> String {
    let short_slug: String = slug
        .chars()
        .filter(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'))
        .take(18)
        .collect();
    let suffix = format!("{:08x}", (unique & 0xFFFF_FFFF) as u32);
    let base = if short_slug.is_empty() {
        format!("trk_amb_{suffix}")
    } else {
        format!("trk_amb_{short_slug}_{suffix}")
    };
    let mut candidate: String = base.chars().take(40).collect();
    let mut n = 1u32;
    while edl.tracks.iter().any(|t| t.id == candidate) {
        let extra = format!("_{n}");
        let keep = 40usize.saturating_sub(extra.len());
        candidate = format!("{}{}", base.chars().take(keep).collect::<String>(), extra);
        n += 1;
    }
    candidate
}

fn attach_wav_to_edl_bundle(
    paths: &AppPaths,
    bundle: &Path,
    saved_wav: &Path,
    clean_layer_name: &str,
    slug: &str,
    duration_hint: Option<f64>,
    edl_gate: &Arc<Mutex<()>>,
) -> Result<(usize, f64), String> {
    let edl_path = bundle.join("edl.json");
    let manifest_path = bundle.join("manifest.json");
    let info: ProjectInfo = serde_json::from_slice(
        &std::fs::read(&manifest_path).map_err(|e| format!("Falha ao ler manifest.json: {e}"))?,
    )
    .map_err(|e| format!("manifest.json inválido: {e}"))?;
    let edl: Edl = serde_json::from_slice(
        &std::fs::read(&edl_path).map_err(|e| format!("Falha ao ler edl.json: {e}"))?,
    )
    .map_err(|e| format!("edl.json inválido: {e}"))?;

    if info.project_id != edl.project_id {
        return Err("O projeto aberto mudou durante a importação.".into());
    }
    if edl.tracks.len() >= audion_engine::edl::MAX_TRACKS {
        return Err(format!("Limite de {} faixas na timeline atingido.", audion_engine::edl::MAX_TRACKS));
    }

    let probe = decode::probe_metadata(saved_wav)
        .map_err(|e| format!("Não foi possível ler os metadados do WAV: {e}"))?;
    let raw_dur = if probe.duration_sec.is_finite() && probe.duration_sec > 0.05 {
        probe.duration_sec
    } else {
        duration_hint.filter(|d| d.is_finite() && *d > 0.05).unwrap_or(10.0)
    };
    let max_dur = (edl.total_duration_sec as f64).max(1.0);
    let decode_dur = raw_dur.min(max_dur);

    let mut samples = decode::decode_window_stereo(saved_wav, 0.0, decode_dur + 0.5, edl.sample_rate)
        .map_err(|e| format!("Falha ao decodificar o WAV do Ambient Studio: {e}"))?;
    let max_frames = (edl.total_duration_sec as u64).saturating_mul(edl.sample_rate as u64) as usize;
    if samples.len() > max_frames {
        samples.truncate(max_frames);
    }
    if samples.is_empty() {
        return Err("O WAV exportado pelo Ambient Studio não contém amostras de áudio.".into());
    }

    let frames = samples.len() as u64;
    let exact_dur = frames as f64 / edl.sample_rate as f64;
    let unique = next_unique_u128(clean_layer_name.as_bytes());
    let clip_id = format!("clip_{unique:032x}");

    let project_audio_dir = paths
        .data_dir
        .join("project-audio")
        .join(edl.project_id.to_ascii_lowercase());
    std::fs::create_dir_all(&project_audio_dir)
        .map_err(|e| format!("Não foi possível preparar project-audio: {e}"))?;
    let project_wav_path = project_audio_dir.join(format!("{clip_id}.wav"));

    let mut writer = WavRf64Writer::create(&project_wav_path, edl.sample_rate, 32, edl.uniqueness_seed)
        .map_err(|e| format!("Falha ao criar WAV 32-bit do projeto: {e}"))?;
    let mut peaks = vec![0.0_f32; PEAK_BUCKETS];
    for (i, frame) in samples.iter().enumerate() {
        let bucket = ((i as u64).saturating_mul(PEAK_BUCKETS as u64) / frames.max(1)) as usize;
        let bucket = bucket.min(PEAK_BUCKETS - 1);
        peaks[bucket] = peaks[bucket].max(frame[0].abs().max(frame[1].abs()));
    }
    writer
        .write_frames(&samples)
        .map_err(|e| format!("Falha ao gravar amostras do projeto: {e}"))?;
    writer
        .finalize()
        .map_err(|e| format!("Falha ao finalizar WAV do projeto: {e}"))?;

    let peaks_bytes = serde_json::to_vec(&peaks).map_err(|e| e.to_string())?;
    util::atomic_write(&project_wav_path.with_extension("peaks.json"), &peaks_bytes)
        .map_err(|e| format!("Falha ao gravar peaks.json: {e}"))?;

    // Garante que o motor nativo consegue abrir o clipe exatamente como um clipe Direct.
    clip_bounce::open_project_audio(&paths.catalog_db, &edl.project_id, &clip_id)
        .map_err(|e| format!("Validação do clipe importado falhou: {e}"))?;

    let _write = edl_gate
        .lock()
        .map_err(|_| "Timeline indisponível no momento.".to_string())?;

    // Re-lê a EDL sob o lock para evitar perder edições concorrentes.
    let mut edl: Edl = serde_json::from_slice(
        &std::fs::read(&edl_path).map_err(|e| format!("Falha ao reler edl.json: {e}"))?,
    )
    .map_err(|e| format!("edl.json inválido: {e}"))?;
    if edl.tracks.len() >= audion_engine::edl::MAX_TRACKS {
        let _ = std::fs::remove_file(&project_wav_path);
        let _ = std::fs::remove_file(project_wav_path.with_extension("peaks.json"));
        return Err(format!("Limite de {} faixas na timeline atingido.", audion_engine::edl::MAX_TRACKS));
    }

    let track_id = make_unique_track_id(&edl, slug, unique);
    let segment_id = format!("seg_amb_{:012x}", (unique & 0xFFFF_FFFF_FFFF) as u64);
    let track_index = edl.tracks.len();
    edl.tracks.push(Track {
        id: track_id,
        name: clean_layer_name.to_string(),
        role: TrackRole::SecondaryTexture,
        color_token: Some(ColorToken::WindTeal),
        gain_db: 0.0,
        pan: 0.0,
        mute: Some(false),
        solo: Some(false), meander: None, gain_automation: None,
        dsp_chain: None,
        segments: vec![Segment {
            playback_trim: None,
            segment_id,
            source_clip_id: clip_id,
            source_start_sec: 0.0,
            source_end_sec: exact_dur,
            timeline_start_sec: 0.0,
            timeline_end_sec: exact_dur,
            remix_mode: RemixMode::Direct,
            sub_slice_range_sec: None,
            crossfade_ms: 4000,
            transition_in_crossfade_ms: None,
            crossfade_curve: Some(CrossfadeCurve::EqualPower),
            zero_crossing_snap_ms: None,
            segment_seed: None,
            slack_variation_pct: None,
            micro_pitch_cents_range: None,
            micro_gain_db_range: None,
            perlin_intensity_mod: None,
            automation_points: None,
            edit: None, home_window_sec: None,
            stereo_width: None,
        }],
    });

    if let Err(err) = edl::validate_edl(&mut edl, Some(&paths.catalog_db)) {
        let _ = std::fs::remove_file(&project_wav_path);
        let _ = std::fs::remove_file(project_wav_path.with_extension("peaks.json"));
        return Err(format!("EDL rejeitou a faixa importada: {err}"));
    }

    project::save_edl_versioned(bundle, &edl)
        .map_err(|e| format!("Falha ao salvar edl.json: {e}"))?;

    Ok((track_index, exact_dur))
}

#[tauri::command]
pub async fn import_ambient_wav_to_layer(
    wav_base64: String,
    layer_name: String,
    duration_sec: Option<f64>,
    rain_project_dir: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ImportAmbientWavResult, String> {
    let clean_name = {
        let trimmed = layer_name.trim();
        if trimmed.is_empty() {
            "Ambient Town".to_string()
        } else {
            trimmed.chars().take(80).collect()
        }
    };
    let slug = sanitize_slug(&clean_name);
    let filename = format!("{slug}_{}.wav", now_ms());

    let paths = state.paths.clone();
    let active_bundle = state.active_bundle.lock().unwrap().clone();
    let edl_gate = Arc::clone(&state.edl_gate);
    let rain_dir = rain_project_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let (result, updated_bundle) = tokio::task::spawn_blocking(move || -> Result<(ImportAmbientWavResult, Option<PathBuf>), String> {
        let wav_bytes = decode_base64(&wav_base64)?;

        // Caso 1: `rain_project_dir` informado.
        if let Some(ref dir) = rain_dir {
            if dir.is_dir() {
                let imports_dir = dir.join("ambient-imports");
                std::fs::create_dir_all(&imports_dir)
                    .map_err(|e| format!("Não foi possível criar pasta ambient-imports: {e}"))?;
                let saved_wav = imports_dir.join(&filename);
                util::atomic_write(&saved_wav, &wav_bytes)
                    .map_err(|e| format!("Falha ao gravar WAV importado: {e}"))?;

                // Se o diretório for um bundle `.audionproj` com `edl.json`, anexa direto à timeline.
                if dir.join("edl.json").is_file() && dir.join("manifest.json").is_file() {
                    match attach_wav_to_edl_bundle(
                        &paths,
                        dir,
                        &saved_wav,
                        &clean_name,
                        &slug,
                        duration_sec,
                        &edl_gate,
                    ) {
                        Ok((track_index, exact_dur)) => {
                            return Ok((
                                ImportAmbientWavResult {
                                    ok: true,
                                    saved_path: saved_wav.to_string_lossy().into_owned(),
                                    layer_name: clean_name.clone(),
                                    attached_mode: "edl".into(),
                                    track_index: Some(track_index),
                                    message: format!(
                                        "Faixa \"{}\" adicionada à timeline ({:.1}s).",
                                        clean_name, exact_dur
                                    ),
                                },
                                Some(dir.clone()),
                            ));
                        }
                        Err(err) => {
                            return Ok((
                                ImportAmbientWavResult {
                                    ok: true,
                                    saved_path: saved_wav.to_string_lossy().into_owned(),
                                    layer_name: clean_name.clone(),
                                    attached_mode: "rain".into(),
                                    track_index: None,
                                    message: format!(
                                        "WAV salvo no projeto, mas não foi possível anexar na timeline: {err}"
                                    ),
                                },
                                None,
                            ));
                        }
                    }
                }

                return Ok((
                    ImportAmbientWavResult {
                        ok: true,
                        saved_path: saved_wav.to_string_lossy().into_owned(),
                        layer_name: clean_name.clone(),
                        attached_mode: "rain".into(),
                        track_index: None,
                        message: format!("Áudio \"{}\" salvo em ambient-imports do projeto.", clean_name),
                    },
                    None,
                ));
            }
        }

        // Caso 2: Projeto `.audionproj` ativo com `edl.json`.
        if let Some(ref bundle) = active_bundle {
            if bundle.join("edl.json").is_file() && bundle.join("manifest.json").is_file() {
                let imports_dir = bundle.join("ambient-imports");
                std::fs::create_dir_all(&imports_dir)
                    .map_err(|e| format!("Não foi possível criar ambient-imports no projeto: {e}"))?;
                let saved_wav = imports_dir.join(&filename);
                util::atomic_write(&saved_wav, &wav_bytes)
                    .map_err(|e| format!("Falha ao gravar WAV importado: {e}"))?;

                match attach_wav_to_edl_bundle(
                    &paths,
                    bundle,
                    &saved_wav,
                    &clean_name,
                    &slug,
                    duration_sec,
                    &edl_gate,
                ) {
                    Ok((track_index, exact_dur)) => {
                        return Ok((
                            ImportAmbientWavResult {
                                ok: true,
                                saved_path: saved_wav.to_string_lossy().into_owned(),
                                layer_name: clean_name.clone(),
                                attached_mode: "edl".into(),
                                track_index: Some(track_index),
                                message: format!(
                                    "Faixa \"{}\" adicionada à timeline ({:.1}s).",
                                    clean_name, exact_dur
                                ),
                            },
                            Some(bundle.clone()),
                        ));
                    }
                    Err(err) => {
                        return Ok((
                            ImportAmbientWavResult {
                                ok: true,
                                saved_path: saved_wav.to_string_lossy().into_owned(),
                                layer_name: clean_name.clone(),
                                attached_mode: "library".into(),
                                track_index: None,
                                message: format!(
                                    "WAV salvo em ambient-imports (timeline não alterada: {err})."
                                ),
                            },
                            None,
                        ));
                    }
                }
            }
        }

        // Caso 3: Nenhum projeto aberto -> salva em `<data_dir>/AmbientTown/`.
        let lib_dir = paths.data_dir.join("AmbientTown");
        std::fs::create_dir_all(&lib_dir)
            .map_err(|e| format!("Não foi possível criar pasta AmbientTown: {e}"))?;
        let saved_wav = lib_dir.join(&filename);
        util::atomic_write(&saved_wav, &wav_bytes)
            .map_err(|e| format!("Falha ao salvar WAV em AmbientTown: {e}"))?;

        Ok((
            ImportAmbientWavResult {
                ok: true,
                saved_path: saved_wav.to_string_lossy().into_owned(),
                layer_name: clean_name.clone(),
                attached_mode: "library".into(),
                track_index: None,
                message: format!(
                    "Áudio \"{}\" salvo em Dados-v1/AmbientTown. Abra um projeto para anexar diretamente na timeline.",
                    clean_name
                ),
            },
            None,
        ))
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = app.asset_protocol_scope().allow_file(&result.saved_path);

    if let Some(bundle) = updated_bundle {
        if state.active_bundle.lock().unwrap().as_ref() == Some(&bundle) {
            sync_player_from_bundle_edl(&bundle, &state.last_edl_bytes, &state.player);
            let _ = app.emit("project-updated", ());
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decoder_roundtrip_and_wav_header_check() {
        let mut raw = b"RIFF".to_vec();
        raw.extend_from_slice(&[0u8; 44]);
        let encoded = crate::base64_encode(&raw);
        let decoded = decode_base64(&format!("data:audio/wav;base64,{encoded}")).unwrap();
        assert_eq!(decoded, raw);
    }

    #[test]
    fn slug_sanitizes_accented_and_unsafe_names() {
        assert_eq!(sanitize_slug("Chuva Suave / Janela #01!"), "chuva_suave_janela_01");
        assert_eq!(sanitize_slug("   "), "ambient_layer");
    }

    #[test]
    fn attach_wav_to_edl_bundle_produces_valid_playable_direct_track() {
        let root = std::env::temp_dir().join(format!("pluvora-amb-test-{}", now_ms()));
        let paths = AppPaths::resolve(Some(root.clone())).unwrap();
        let info = project::create_project(&paths, "Ambient Test", None, None, None, None, 120, None).unwrap();
        let bundle = PathBuf::from(&info.bundle_path);

        // Cria um EDL mínimo válido com 1 faixa Direct já existente.
        let sr = 48_000u32;
        let base_clip = format!("clip_{:032x}", next_unique_u128(b"base"));
        let pa_dir = paths.data_dir.join("project-audio").join(info.project_id.to_ascii_lowercase());
        std::fs::create_dir_all(&pa_dir).unwrap();
        let mut w = WavRf64Writer::create(&pa_dir.join(format!("{base_clip}.wav")), sr, 32, 1).unwrap();
        w.write_frames(&vec![[0.1f32, 0.1f32]; sr as usize * 2]).unwrap();
        w.finalize().unwrap();

        let edl = Edl {
            schema_version: "4.0.0".into(),
            project_id: info.project_id.clone(),
            uniqueness_seed: 42,
            total_duration_sec: 120,
            sample_rate: sr,
            target_lufs: -16.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: Some(1.0),
            sensation: None,
            headphone_binaural: None, headphone_bs2b: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
            tracks: vec![Track {
                id: "trk_base".into(),
                name: "Chuva Base".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: -2.0,
                pan: 0.0,
                mute: Some(false),
                solo: Some(false), meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    playback_trim: None,
                    segment_id: "seg_base".into(),
                    source_clip_id: base_clip,
                    source_start_sec: 0.0,
                    source_end_sec: 2.0,
                    timeline_start_sec: 0.0,
                    timeline_end_sec: 2.0,
                    remix_mode: RemixMode::Direct,
                    sub_slice_range_sec: None,
                    crossfade_ms: 4000,
                    transition_in_crossfade_ms: None,
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: None,
                    segment_seed: None,
                    slack_variation_pct: None,
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: None,
                    automation_points: None,
                    edit: None, home_window_sec: None,
                    stereo_width: None,
                }],
            }],
            chapter_markers: vec![], user_markers: None,
        };
        project::save_edl_versioned(&bundle, &edl).unwrap();

        // Cria um WAV 16-bit padrão simulando export do Ambient Town (3 segundos @ 48kHz).
        let imported_wav = bundle.join("ambient-imports").join("celesta_test.wav");
        std::fs::create_dir_all(imported_wav.parent().unwrap()).unwrap();
        let pcm = vec![[0.25f32, -0.25f32]; sr as usize * 3];
        audion_engine::render::write_standard_wav16(&imported_wav, sr, &pcm, 7).unwrap();

        let gate = Arc::new(Mutex::new(()));
        let (track_idx, dur) = attach_wav_to_edl_bundle(
            &paths,
            &bundle,
            &imported_wav,
            "Celesta Ambient",
            "celesta_ambient",
            Some(3.0),
            &gate,
        )
        .unwrap();

        assert_eq!(track_idx, 1);
        assert!((dur - 3.0).abs() < 0.05);

        let st = project::load_project_state(&paths, &bundle).unwrap();
        let updated = st.edl.expect("edl deve existir");
        assert_eq!(updated.tracks.len(), 2);
        assert_eq!(updated.tracks[1].name, "Celesta Ambient");
        let seg = &updated.tracks[1].segments[0];
        assert!(st.clips.contains_key(&seg.source_clip_id));
        assert!(st.clips[&seg.source_clip_id].peaks.is_some());

        // Valida abertura no mixer nativo
        let _mixer = audion_engine::mixer::ChunkedMixer::new(&updated, &paths.catalog_db, &[], None).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_project_tracks_for_ambient_renders_valid_multitrack_wav_stems() {
        let root = std::env::temp_dir().join(format!("pluvora-amb-export-{}", now_ms()));
        let paths = AppPaths::resolve(Some(root.clone())).unwrap();
        let info = project::create_project(&paths, "Chuva na Cabana", None, None, None, None, 120, None).unwrap();
        let bundle = PathBuf::from(&info.bundle_path);

        let sr = 48_000u32;
        let pa_dir = paths.data_dir.join("project-audio").join(info.project_id.to_ascii_lowercase());
        std::fs::create_dir_all(&pa_dir).unwrap();

        let make_direct_clip = |label: &[u8], amp: f32| -> String {
            let cid = format!("clip_{:032x}", next_unique_u128(label));
            let mut w = WavRf64Writer::create(&pa_dir.join(format!("{cid}.wav")), sr, 32, 1).unwrap();
            let frames: Vec<[f32; 2]> = (0..(sr as usize * 10))
                .map(|i| {
                    let s = ((i as f32) * 0.04).sin() * amp;
                    [s, -s]
                })
                .collect();
            w.write_frames(&frames).unwrap();
            w.finalize().unwrap();
            cid
        };

        let clip_a = make_direct_clip(b"rain", 0.35);
        let clip_b = make_direct_clip(b"wind", 0.20);

        let edl = Edl {
            schema_version: "4.0.0".into(),
            project_id: info.project_id.clone(),
            uniqueness_seed: 77,
            total_duration_sec: 120,
            sample_rate: sr,
            target_lufs: -16.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: Some(1.0),
            sensation: None,
            headphone_binaural: None, headphone_bs2b: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
            tracks: vec![
                Track {
                    id: "trk_rain".into(),
                    name: "Chuva na Janela".into(),
                    role: TrackRole::BaseAmbience,
                    color_token: Some(ColorToken::RainBlue),
                    gain_db: -3.5,
                    pan: -0.1,
                    mute: Some(false),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: None,
                    segments: vec![Segment {
                        playback_trim: None,
                        segment_id: "seg_rain".into(),
                        source_clip_id: clip_a,
                        source_start_sec: 0.0,
                        source_end_sec: 10.0,
                        timeline_start_sec: 0.0,
                        timeline_end_sec: 10.0,
                        remix_mode: RemixMode::Direct,
                        sub_slice_range_sec: None,
                        crossfade_ms: 4000,
                        transition_in_crossfade_ms: None,
                        crossfade_curve: Some(CrossfadeCurve::EqualPower),
                        zero_crossing_snap_ms: None,
                        segment_seed: None,
                        slack_variation_pct: None,
                        micro_pitch_cents_range: None,
                        micro_gain_db_range: None,
                        perlin_intensity_mod: None,
                        automation_points: None,
                        edit: None, home_window_sec: None,
                        stereo_width: None,
                    }],
                },
                Track {
                    id: "trk_wind".into(),
                    name: "Ventania nas Copas".into(),
                    role: TrackRole::SecondaryTexture,
                    color_token: Some(ColorToken::WindTeal),
                    gain_db: -6.0,
                    pan: 0.25,
                    mute: Some(true),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: None,
                    segments: vec![Segment {
                        playback_trim: None,
                        segment_id: "seg_wind".into(),
                        source_clip_id: clip_b,
                        source_start_sec: 0.0,
                        source_end_sec: 10.0,
                        timeline_start_sec: 30.0,
                        timeline_end_sec: 40.0,
                        remix_mode: RemixMode::Direct,
                        sub_slice_range_sec: None,
                        crossfade_ms: 4000,
                        transition_in_crossfade_ms: None,
                        crossfade_curve: Some(CrossfadeCurve::EqualPower),
                        zero_crossing_snap_ms: None,
                        segment_seed: None,
                        slack_variation_pct: None,
                        micro_pitch_cents_range: None,
                        micro_gain_db_range: None,
                        perlin_intensity_mod: None,
                        automation_points: None,
                        edit: None, home_window_sec: None,
                        stereo_width: None,
                    }],
                },
            ],
            chapter_markers: vec![], user_markers: None,
        };
        project::save_edl_versioned(&bundle, &edl).unwrap();

        let payload = export_bundle_tracks_for_ambient(&paths, &[], &bundle, Some(8.0)).unwrap();
        assert_eq!(payload.project_id, info.project_id);
        assert_eq!(payload.project_name, "Chuva na Cabana");
        assert!((payload.duration_sec - 8.0).abs() < 0.01);
        assert_eq!(payload.tracks.len(), 2);

        for (i, stem) in payload.tracks.iter().enumerate() {
            assert_eq!(stem.index, i);
            assert_eq!(stem.sample_rate, sr);
            assert!((stem.duration_sec - 8.0).abs() < 0.05);
            let raw = decode_base64(&stem.wav_base64).expect("stem base64 deve ser WAV RIFF válido");
            assert_eq!(&raw[0..4], b"RIFF");
            assert_eq!(&raw[8..12], b"WAVE");
            assert_eq!(&raw[12..16], b"fmt ");
            assert_eq!(&raw[36..40], b"data");
            assert_eq!(raw.len(), 44 + (sr as usize * 8 * 4));
            // Confirma áudio não-silencioso em ambas as faixas (inclusive trk_wind que começa em 30s!)
            let peak = raw[44..]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
                .max()
                .unwrap_or(0);
            assert!(peak > 500, "stem {} deveria ter áudio audível (peak={peak})", stem.name);
        }
        assert_eq!(payload.tracks[0].name, "Chuva na Janela");
        assert!(!payload.tracks[0].muted);
        assert_eq!(payload.tracks[1].name, "Ventania nas Copas");
        assert!(payload.tracks[1].muted);

        let _ = std::fs::remove_dir_all(&root);
    }
}

// ---------------------------------------------------------------------------
// 7.2 · Projeto inteiro no campo do Ambient Town (só para ver e editar).
// Quem toca e exporta é o motor do Bruma; o Ambient Town fica mudo.
// ---------------------------------------------------------------------------

/// O campo do Ambient Town tem no máximo 256 compassos a 40 bpm = 1536 s.
const AMBIENT_MAX_FIELD_SEC: f64 = 1536.0;
/// Pontos de envelope por segundo do campo e taxa do WAV de desenho (8 bits, mono).
const LENS_POINTS_PER_SEC: f64 = 30.0; // PROXY_RATE / isto tem de ser inteiro (100), senão a prévia fica mais curta que o campo
const PROXY_RATE: u32 = 3000; // menos que isso o Ambient Town recusa o arquivo ("unreadable")

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AmbientSegmentStroke {
    pub segment_id: String,
    /// Tudo em segundos do campo (tempo real ÷ escala).
    pub start_sec: f64,
    pub duration_sec: f64,
    pub label: String,
}

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AmbientArrangementTrack {
    pub track_id: String,
    pub index: usize,
    pub name: String,
    pub gain_db: f64,
    pub pan: f64,
    pub muted: bool,
    pub solo: bool,
    pub wav_base64: String,
    pub segments: Vec<AmbientSegmentStroke>,
}

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AmbientArrangementPayload {
    pub project_id: String,
    pub project_name: String,
    /// Duração real do projeto.
    pub total_sec: f64,
    /// Segundos reais por segundo do campo (1 até ~25 min; maior em projetos longos).
    pub scale: f64,
    pub field_sec: f64,
    pub bars: u32,
    pub bpm: f64,
    pub tracks: Vec<AmbientArrangementTrack>,
}

/// Escala, compassos e andamento para o campo caber o projeto inteiro.
fn field_layout(total_sec: f64) -> (f64, f64, u32, f64) {
    let total = total_sec.max(1.0);
    let scale = (total / AMBIENT_MAX_FIELD_SEC).max(1.0);
    let field = total / scale;
    let bars = ((field / 6.0).ceil() as u32).clamp(1, 256);
    // compasso de 4 tempos: bpm = 240 · compassos / segundos, para o laço bater na duração
    let bpm = (240.0 * bars as f64 / field).clamp(40.0, 240.0);
    (scale, field, bars, bpm)
}

/// Picos 0..1 do trecho da gravação de um clipe (mesmo caminho do get_clip_peaks).
fn segment_source_peaks(
    db: &Path,
    roots: &[String],
    edl: &Edl,
    seg: &Segment,
    buckets: usize,
) -> Vec<f32> {
    let (s0, s1) = (seg.source_start_sec, seg.source_end_sec.max(seg.source_start_sec + 0.01));
    let direct = || -> anyhow::Result<Vec<f32>> {
        clip_bounce::open_project_audio(db, &edl.project_id, &seg.source_clip_id)?.peaks_in(s0, s1, buckets)
    };
    let vault = || -> anyhow::Result<Vec<f32>> {
        let rec = audion_engine::catalog::get_clip_by_id(db, &seg.source_clip_id)?;
        let full = audion_engine::security::resolve_vault_file(&rec.root_folder, &rec.rel_path, roots)?;
        decode::compute_peaks_lod(&full, buckets, s0, s1)
    };
    let peaks = if seg.remix_mode == RemixMode::Direct { direct().or_else(|_| vault()) } else { vault() };
    peaks.unwrap_or_else(|_| vec![0.5; buckets.max(1)])
}

fn arrangement_for_ambient(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    old_peaks: &std::collections::HashMap<String, Vec<f32>>,
    used_peaks: &mut std::collections::HashMap<String, Vec<f32>>,
) -> Result<AmbientArrangementPayload, String> {
    let info: ProjectInfo = serde_json::from_slice(&std::fs::read(bundle.join("manifest.json")).map_err(|e| e.to_string())?)
        .map_err(|e| format!("manifest.json inválido: {e}"))?;
    let edl: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).map_err(|e| e.to_string())?)
        .map_err(|e| format!("edl.json inválido: {e}"))?;
    let total = (edl.total_duration_sec as f64).max(1.0);
    let (scale, field, bars, bpm) = field_layout(total);
    let points = (field * LENS_POINTS_PER_SEC).ceil() as usize;
    let per_point = (PROXY_RATE as f64 / LENS_POINTS_PER_SEC) as usize;

    let mut tracks = Vec::with_capacity(edl.tracks.len());
    for (index, trk) in edl.tracks.iter().enumerate() {
        let mut env = vec![0.0f32; points];
        let mut strokes = Vec::with_capacity(trk.segments.len());
        for seg in &trk.segments {
            let (t0, t1) = (seg.timeline_start_sec, seg.timeline_end_sec.max(seg.timeline_start_sec));
            let src_len = (seg.source_end_sec - seg.source_start_sec).max(0.01);
            let tl_len = (t1 - t0).max(0.01);
            // Direto e evento único andam junto com a gravação; os modos de remontagem repetem o trecho.
            let follows = matches!(seg.remix_mode, RemixMode::Direct | RemixMode::OneShotEvent) || src_len >= tl_len;
            let span = if follows { tl_len.min(src_len) } else { src_len };
            let buckets = ((span / scale) * LENS_POINTS_PER_SEC).ceil().clamp(4.0, 4000.0) as usize;
            // Onda do trecho da gravação: mover o clipe não muda a chave, só aparar ou trocar a gravação.
            let peak_key = format!("{}|{:?}|{:.4}|{:.4}|{buckets}", seg.source_clip_id, seg.remix_mode, seg.source_start_sec, seg.source_end_sec);
            let peaks = match old_peaks.get(&peak_key).or_else(|| used_peaks.get(&peak_key)) {
                Some(p) => p.clone(),
                None => segment_source_peaks(&paths.catalog_db, roots, &edl, seg, buckets),
            };
            used_peaks.insert(peak_key, peaks.clone());
            let p0 = ((t0 / scale) * LENS_POINTS_PER_SEC).floor() as usize;
            let p1 = (((t1 / scale) * LENS_POINTS_PER_SEC).ceil() as usize).min(points);
            for p in p0..p1 {
                let t = (p as f64 + 0.5) / LENS_POINTS_PER_SEC * scale;
                if t < t0 || t > t1 { continue; }
                let local = if follows { (t - t0).min(span) } else { (t - t0) % span };
                let bi = ((local / span) * peaks.len() as f64) as usize;
                let auto = util::db_to_lin(audion_engine::remix::evaluate_automation_db(seg.automation_points.as_ref(), t)) as f32;
                let v = peaks.get(bi.min(peaks.len().saturating_sub(1))).copied().unwrap_or(0.0) * auto;
                // Piso: um clipe sem fonte legível ainda aparece (o Ambient Town recusa WAV mudo).
                let v = v.max(0.03);
                if v > env[p] { env[p] = v; }
            }
            strokes.push(AmbientSegmentStroke {
                segment_id: seg.segment_id.clone(),
                start_sec: t0 / scale,
                duration_sec: tl_len / scale,
                label: audion_engine::catalog::get_clip_by_id(&paths.catalog_db, &seg.source_clip_id)
                    .map(|r| r.entry.filename).unwrap_or_else(|_| seg.source_clip_id.clone()),
            });
        }
        // WAV de desenho: tom com o volume real suavizado (~1 s), para a onda subir e descer como no
        // Ambient Town original em vez do bloco cheio do chiado da chuva. O Ambient Town só desenha e fica mudo.
        let env = smooth_envelope(&env, LENS_POINTS_PER_SEC as usize);
        let mut pcm = Vec::with_capacity(points * per_point);
        let mut phase = 0.0f32;
        for &e in &env {
            let a = e.clamp(0.0, 1.0) * 126.0;
            for _ in 0..per_point {
                phase = (phase + std::f32::consts::TAU * 150.0 / PROXY_RATE as f32) % std::f32::consts::TAU;
                pcm.push((128.0 + phase.sin() * a).round().clamp(0.0, 255.0) as u8);
            }
        }
        tracks.push(AmbientArrangementTrack {
            track_id: trk.id.clone(),
            index: index + 1, // 1 = primeira faixa (numeração e cor no campo)
            name: trk.name.clone(),
            gain_db: trk.gain_db,
            pan: trk.pan,
            muted: trk.mute.unwrap_or(false),
            solo: trk.solo.unwrap_or(false),
            wav_base64: crate::base64_encode(&wav_u8_mono(PROXY_RATE, &pcm)),
            segments: strokes,
        });
    }
    Ok(AmbientArrangementPayload {
        project_id: info.project_id,
        project_name: info.title,
        total_sec: total,
        scale,
        field_sec: field,
        bars,
        bpm,
        tracks,
    })
}

/// Média móvel centrada; mantém o silêncio e o piso de 0.03 (o Ambient Town recusa WAV mudo).
fn smooth_envelope(env: &[f32], width: usize) -> Vec<f32> {
    let half = width.max(1) / 2;
    let mut acc = vec![0.0f64; env.len() + 1];
    for (i, &v) in env.iter().enumerate() { acc[i + 1] = acc[i] + v as f64; }
    (0..env.len()).map(|i| {
        let (a, b) = (i.saturating_sub(half), (i + half + 1).min(env.len()));
        if env[i] <= 0.0 { 0.0 } else { ((acc[b] - acc[a]) / (b - a) as f64).max(0.03) as f32 }
    }).collect()
}

/// O desenho do campo guardado no projeto: só é refeito quando o edl.json (ou o manifesto) muda.
/// Reler as gravações no Drive é o que fazia a abertura levar dezenas de segundos.
const FIELD_CACHE_FORMAT: &str = "7.3-onda-suave-1";
fn field_cache_key(bundle: &Path) -> Option<String> {
    let stamp = |name: &str| -> Option<String> {
        let m = std::fs::metadata(bundle.join(name)).ok()?;
        let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(format!("{t}:{}", m.len()))
    };
    Some(format!("{FIELD_CACHE_FORMAT}|{}|{}", stamp("edl.json")?, stamp("manifest.json")?))
}

#[derive(Serialize, serde::Deserialize)]
struct FieldCache { key: String, payload: AmbientArrangementPayload }

fn cached_arrangement(paths: &AppPaths, roots: &[String], bundle: &Path) -> Result<AmbientArrangementPayload, String> {
    let file = bundle.join(".runtime").join("ambient-field-cache.json");
    let key = field_cache_key(bundle);
    if let (Some(key), Ok(bytes)) = (&key, std::fs::read(&file)) {
        if let Ok(hit) = serde_json::from_slice::<FieldCache>(&bytes) {
            if &hit.key == key { return Ok(hit.payload); }
        }
    }
    let peaks_file = bundle.join(".runtime").join("ambient-peaks-cache.json");
    let old: std::collections::HashMap<String, Vec<f32>> =
        std::fs::read(&peaks_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut peaks = std::collections::HashMap::new(); // só os trechos em uso: o arquivo não cresce a cada edição
    let payload = arrangement_for_ambient(paths, roots, bundle, &old, &mut peaks)?;
    if peaks.len() != old.len() || peaks.keys().any(|k| !old.contains_key(k)) {
        let _ = std::fs::create_dir_all(bundle.join(".runtime")).and_then(|_| std::fs::write(&peaks_file, serde_json::to_vec(&peaks).unwrap_or_default()));
    }
    if let Some(key) = key {
        // Falha ao gravar o cache não impede abrir o projeto: só a próxima abertura volta a demorar.
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(bundle))
            .and_then(|_| std::fs::write(&file, serde_json::to_vec(&FieldCache { key, payload: payload.clone() }).unwrap_or_default()));
    }
    Ok(payload)
}

fn wav_u8_mono(rate: u32, pcm: &[u8]) -> Vec<u8> {
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes()); // bytes/s
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&8u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

#[tauri::command]
pub async fn export_project_arrangement_for_ambient(state: State<'_, AppState>) -> Result<Option<AmbientArrangementPayload>, String> {
    let Some(bundle) = state.active_bundle.lock().unwrap().clone() else { return Ok(None) };
    if !bundle.join("edl.json").is_file() { return Ok(None); }
    let paths = state.paths.clone();
    let roots = state.settings.lock().unwrap().vault_roots.clone();
    tokio::task::spawn_blocking(move || cached_arrangement(&paths, &roots, &bundle).map(Some))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod lens_tests {
    use super::*;

    #[test]
    fn smoothing_keeps_silence_and_floor() {
        let e = smooth_envelope(&[0.0, 1.0, 0.0, 0.5, 0.5], 3);
        assert_eq!(e[0], 0.0);
        assert!((e[1] - 1.0 / 3.0).abs() < 1e-6);
        assert!(e.iter().all(|&v| v == 0.0 || v >= 0.03));
    }

    #[test]
    fn field_holds_the_whole_project() {
        // 15 min cabe em tempo real; 10 h é comprimido para caber no campo.
        let (s, f, bars, bpm) = field_layout(900.0);
        assert_eq!(s, 1.0);
        assert!((bars as f64 * 240.0 / bpm - f).abs() < 1e-6 && (40.0..=240.0).contains(&bpm));
        let (s, f, bars, bpm) = field_layout(36000.0);
        assert!(f <= AMBIENT_MAX_FIELD_SEC + 1e-9 && (s * f - 36000.0).abs() < 1e-6 && bars <= 256);
        assert!((bars as f64 * 240.0 / bpm - f).abs() < 1e-6);
        assert_eq!(wav_u8_mono(3000, &[128; 10]).len(), 54);
        assert_eq!(PROXY_RATE as f64 % LENS_POINTS_PER_SEC, 0.0, "a prévia tem de ter a duração exata do campo");
    }
}
