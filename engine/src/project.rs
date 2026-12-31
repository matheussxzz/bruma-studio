//! Gerenciamento do bundle `.audionproj/`, direção criativa psicoacústica (Descrição + 6 Sensações),
//! equipe multiagente nativa, chat composto inteligente e relatório de edição.

pub mod designer;
pub mod suggest;
mod narrative;
mod variation;
pub(crate) use narrative::is_close_crack as close_thunder;
mod layer_request;
pub use narrative::{NarrativeCheck, NarrativeCheckItem};

use crate::analysis::{self, ClipDetailedAnalysis};
use crate::catalog::{self, CatalogEntry};
use crate::creative;
use crate::decode;
use crate::dsp::QaBadge;
use crate::edl::{
    self, AutomationPoint, ChapterMarker, ColorToken, CrossfadeCurve, DspChain, Edl,
    RemixMode, Segment, Track, TrackRole,
};
use crate::mixer::ChunkedMixer;
use crate::paths::{AppPaths, Settings};
use crate::render;
use crate::security;
use crate::studio;
use crate::uniqueness;
use crate::util;
use anyhow::{anyhow, Context, Result};
use rand::prelude::*;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScenePlan {
    pub environment_mode: String, // "outdoor" | "indoor" | "sheltered"
    pub included_elements: Vec<String>,
    pub excluded_elements: Vec<String>,
    pub suggested_sensation: String, // "dormir_profundo" | "relaxar" | "acalmar" | "foco" | "meditar" | "tempestade"
    pub suggested_preset: String,
    pub suggested_occlusion_pct: f64,
    pub suggested_reverb_mix: f64,
    pub act_blueprint: Vec<String>,
    pub visual_cues: Vec<String>,
    pub acoustic_summary: String,
    pub warmth_score: f64,
    pub brightness_score: f64,
    pub forest_score: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProjectInfo {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub bundle_path: String,
    pub image_path: Option<String>,
    pub duration_sec: u64,
    pub style_preset: String,
    pub uniqueness_seed: u64,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_plan: Option<ScenePlan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_tail_seconds: Option<u32>,
    /// Pasta escolhida no Diretor para o áudio exportado e as gravações usadas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_dir: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChatMsg {
    pub ts: String,
    pub kind: String,       // "agent" | "user" | "system"
    pub agent_role: String, // "diretor_criativo" | "curador" | "camada_base" | ...
    pub stage: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_jump_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_summary: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ImageAnalysis {
    pub visual_cues: Vec<String>,
    pub acoustic_summary: String,
    pub suggested_preset: String,
    pub suggested_reverb_mix: f64,
    pub suggested_occlusion_pct: f64,
    pub warmth_score: f64,
    pub brightness_score: f64,
    pub forest_score: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SliceLine {
    pub source: String,
    pub timeline: String,
    pub jump_to_sec: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LayerBreakdown {
    pub track_id: String,
    pub track_name: String,
    pub clip_id: String,
    pub filename: String,
    pub slices: Vec<SliceLine>,
    pub notes: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bookmark {
    pub label: String,
    pub time_sec: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ReportPayload {
    pub summary_md: String,
    pub layers_breakdown: Vec<LayerBreakdown>,
    pub qa_badge: Option<QaBadge>,
    pub audition_bookmarks: Vec<Bookmark>,
    /// v4: resultado do Auditor de Originalidade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originality: Option<crate::creative::OriginalityReport>,
    /// v4: decisões criativas legíveis (histórias espaciais, microeventos, seed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub creative_notes: Vec<String>,
    /// 6.11.3: loudness medido no arquivo exportado inteiro (EBU R128). Vale só para a
    /// EDL que foi exportada: some quando a timeline muda.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_measurement: Option<ExportMeasurement>,
    /// 6.11.8: conferência da timeline contra a narrativa do Designer Visual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrative_check: Option<NarrativeCheck>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportMeasurement {
    #[serde(default)] pub readings: Vec<render::meter::Reading>,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub target_lufs: f64,
    pub duration_sec: f64,
    pub measured_at: String,
    pub engine_version: String,
    pub files: Vec<String>,
    /// % de semelhança acústica com o áudio exportado mais parecido, e o título dele.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acoustic_match: Option<(f64, String)>,
}

const EXPORT_LINE_PREFIX: &str = "- **Exportação medida:**";
const NARRATIVE_LINE_PREFIX: &str = "- **Fidelidade à narrativa:**";

fn strip_export_line(summary_md: &str) -> String {
    summary_md
        .lines()
        .filter(|line| !line.starts_with(EXPORT_LINE_PREFIX))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Grava no relatório o loudness medido na exportação completa, para que o QA
/// mostrado no app e no `report.md` venha do arquivo final, e não de uma amostra.
/// Devolve `false` sem gravar nada quando não há relatório ou quando a timeline
/// foi editada durante a exportação (a medição seria de outra versão).
pub fn record_export_measurement(bundle: &Path, edl: &Edl, done: &render::ExportDone, db: &Path, roots: &[String]) -> Result<bool> {
    let current = std::fs::read_to_string(bundle.join("edl.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Edl>(&text).ok())
        .and_then(|saved| serde_json::to_value(saved).ok());
    if current != Some(serde_json::to_value(edl)?) {
        return Ok(false);
    }
    let Some(mut report) = std::fs::read_to_string(bundle.join("report.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<ReportPayload>(&text).ok())
    else {
        return Ok(false);
    };
    if report.qa_badge.is_none() {
        report.qa_badge = render::render_diagnostic_sample(edl, db, roots, 0.0, 6.0).ok();
    }
    if let Some(badge) = report.qa_badge.as_mut() {
        badge.integrated_lufs = done.integrated_lufs;
        badge.true_peak_dbtp = done.true_peak_dbtp;
        badge.approved = badge.phase_correlation >= 0.10 && badge.hiss_ratio_db < 4.5 && done.true_peak_dbtp <= edl.true_peak_max_dbtp + 0.15;
    }
    let deviation = done.integrated_lufs - edl.target_lufs;
    let mut summary = strip_export_line(&report.summary_md);
    summary.push_str(&format!(
        "\n{} `{:.1} LUFS` integrados ({:+.1} dB do alvo), `{:.1} dBTP`, arquivo inteiro de {} ({}).",
        EXPORT_LINE_PREFIX,
        done.integrated_lufs,
        deviation,
        done.true_peak_dbtp,
        util::fmt_hms(edl.total_duration_sec as f64),
        util::now_iso(),
    ));
    report.summary_md = summary;
    report.export_measurement = Some(ExportMeasurement {
        readings: done.readings.clone(),
        integrated_lufs: done.integrated_lufs,
        true_peak_dbtp: done.true_peak_dbtp,
        target_lufs: edl.target_lufs,
        duration_sec: edl.total_duration_sec as f64,
        measured_at: util::now_iso(),
        engine_version: crate::VERSION.to_string(),
        files: done.files.iter().map(|file| file.path.clone()).collect(),
        acoustic_match: crate::uniqueness::closest_acoustic(db, &edl.project_id, &done.fingerprint)
            .unwrap_or_default().map(|(similarity, title)| (similarity * 100.0, title)),
    });
    // A sessão pode ter sido editada enquanto o Encoder media a saída.
    let latest: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json"))?)?;
    if serde_json::to_value(latest)? != serde_json::to_value(edl)? { return Ok(false); }
    save_report(bundle, &report)?;
    Ok(true)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ClipMeta {
    pub clip_id: String,
    pub filename: String,
    pub category: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peaks: Option<Vec<f32>>,
    #[serde(default)] pub stereo: Option<[Vec<f32>; 2]>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProjectState {
    pub info: ProjectInfo,
    pub edl: Option<Edl>,
    pub edl_version: usize,
    pub chat: Vec<ChatMsg>,
    pub report: Option<ReportPayload>,
    pub clips: HashMap<String, ClipMeta>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ActivePointer {
    pub slug: String,
    pub bundle_path: String,
}

pub fn set_active_project(paths: &AppPaths, info: &ProjectInfo) -> Result<()> {
    let ptr = ActivePointer {
        slug: info.slug.clone(),
        bundle_path: info.bundle_path.clone(),
    };
    util::atomic_write(&paths.active_file, serde_json::to_string_pretty(&ptr)?.as_bytes())
}

pub fn get_active_bundle(paths: &AppPaths) -> Option<PathBuf> {
    std::fs::read_to_string(&paths.active_file)
        .ok()
        .and_then(|s| serde_json::from_str::<ActivePointer>(&s).ok())
        .map(|p| PathBuf::from(p.bundle_path))
        .filter(|p| p.exists() && !crate::composition::cancelled(p))
}

pub fn normalize_sensation(raw: &str) -> String {
    let n = util::normalize_text(raw);
    if n.contains("tempestade") || n.contains("storm") || n.contains("dramat") {
        "tempestade".into()
    } else if n.contains("foco") || n.contains("focus") || n.contains("estud") || n.contains("trabalh") {
        "foco".into()
    } else if n.contains("medit") || n.contains("zen") {
        "meditar".into()
    } else if n.contains("acalm") || n.contains("ansied") || n.contains("asmr") || n.contains("calm") {
        "acalmar".into()
    } else if n.contains("relax") || n.contains("aconcheg") {
        "relaxar".into()
    } else {
        "dormir_profundo".into()
    }
}

pub fn normalize_intensity(raw: &str) -> String {
    let n = util::normalize_text(raw);
    if n.contains("suave") || n.contains("leve") || n.contains("frac") || n.contains("debil") {
        "suave".into()
    } else if n.contains("intens") || n.contains("fort") || n.contains("fuert") || n.contains("alta") {
        "intensa".into()
    } else {
        "equilibrada".into()
    }
}

#[derive(Clone, Debug)]
pub struct SensationProfile {
    pub id: String,
    pub label: String,
    pub target_lufs: f64,
    pub crossfade_ms: u32,
    pub reverb_mix: f64,
    pub reverb_room_size: f64,
    pub reverb_damping: f64,
    pub suppress_thunder: bool,
    pub thunder_gain_offset_db: f64,
    pub secondary_gain_offset_db: f64,
    pub act_labels: Vec<String>,
    pub act_fractions: Vec<f64>,
    pub act_gain_offsets_db: Vec<f64>,
}

pub fn build_sensation_profile(sensation: &str, intensity: &str) -> SensationProfile {
    let sens = normalize_sensation(sensation);
    let inten = normalize_intensity(intensity);
    let (lufs_delta, sec_delta): (f64, f64) = match inten.as_str() {
        "suave" => (-1.1, -2.0),
        "intensa" => (1.1, 1.8),
        _ => (0.0, 0.0),
    };

    match sens.as_str() {
        "dormir_profundo" => SensationProfile {
            id: "dormir_profundo".into(),
            label: "Dormir Profundo".into(),
            target_lufs: (-19.5 + lufs_delta).clamp(-23.0, -15.0),
            crossfade_ms: 2400,
            reverb_mix: 0.12,
            reverb_room_size: 0.42,
            reverb_damping: 0.65,
            suppress_thunder: inten == "suave",
            thunder_gain_offset_db: -6.5,
            secondary_gain_offset_db: -2.8 + sec_delta,
            // 5 atos assimétricos com curva de indução ao sono nos primeiros ~35–45 min
            act_labels: [
                "Indução ao Sono",
                "Sono Leve",
                "Delta Profundo",
                "Respiração Noturna",
                "Alvorada Suave",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.07, 0.25, 0.34, 0.22, 0.12],
            act_gain_offsets_db: vec![0.3, -1.0, -1.8, -1.3, -2.6],
        },
        "relaxar" => SensationProfile {
            id: "relaxar".into(),
            label: "Relaxar".into(),
            target_lufs: (-18.0 + lufs_delta).clamp(-22.0, -14.0),
            crossfade_ms: 2000,
            reverb_mix: 0.18,
            reverb_room_size: 0.52,
            reverb_damping: 0.55,
            suppress_thunder: inten == "suave",
            thunder_gain_offset_db: -4.0,
            secondary_gain_offset_db: -1.4 + sec_delta,
            act_labels: [
                "Acolhimento",
                "Fluxo Aconchegante",
                "Brisa Dourada",
                "Descanso Contínuo",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.18, 0.34, 0.30, 0.18],
            act_gain_offsets_db: vec![-0.5, 0.6, -0.4, -1.6],
        },
        "acalmar" => SensationProfile {
            id: "acalmar".into(),
            label: "Acalmar Ansiedade".into(),
            target_lufs: (-18.8 + lufs_delta).clamp(-23.0, -14.5),
            crossfade_ms: 2800,
            reverb_mix: 0.16,
            reverb_room_size: 0.48,
            reverb_damping: 0.62,
            suppress_thunder: true, // zero sobressaltos
            thunder_gain_offset_db: -12.0,
            secondary_gain_offset_db: -2.4 + sec_delta,
            act_labels: [
                "Aterramento",
                "Alívio Respiratório",
                "Refúgio Estável",
                "Abraço Sonoro",
                "Horizonte Sereno",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.14, 0.24, 0.28, 0.20, 0.14],
            act_gain_offsets_db: vec![-0.6, 0.2, -0.5, -0.8, -1.8],
        },
        "foco" => SensationProfile {
            id: "foco".into(),
            label: "Foco & Estudo".into(),
            target_lufs: (-16.5 + lufs_delta).clamp(-20.0, -13.5),
            crossfade_ms: 1400,
            reverb_mix: 0.10,
            reverb_room_size: 0.36,
            reverb_damping: 0.60,
            suppress_thunder: true, // mantém mascaramento cognitivo uniforme
            thunder_gain_offset_db: -12.0,
            secondary_gain_offset_db: -1.8 + sec_delta,
            act_labels: [
                "Imersão Cognitiva",
                "Fluxo Constante",
                "Clareza Sustentada",
                "Fechamento Focado",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.20, 0.32, 0.30, 0.18],
            act_gain_offsets_db: vec![-0.3, 0.2, 0.1, -0.4],
        },
        "meditar" => SensationProfile {
            id: "meditar".into(),
            label: "Meditar".into(),
            target_lufs: (-18.5 + lufs_delta).clamp(-22.5, -14.5),
            crossfade_ms: 3200,
            reverb_mix: 0.26,
            reverb_room_size: 0.68,
            reverb_damping: 0.48,
            suppress_thunder: true,
            thunder_gain_offset_db: -12.0,
            secondary_gain_offset_db: -2.0 + sec_delta,
            act_labels: [
                "Presença Inicial",
                "Espaço Aberto",
                "Silêncio Vivo",
                "Maré Lenta",
                "Retorno Sereno",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.15, 0.26, 0.26, 0.20, 0.13],
            act_gain_offsets_db: vec![-0.8, 0.4, -0.2, 0.2, -1.6],
        },
        _ => SensationProfile {
            id: "tempestade".into(),
            label: "Tempestade Imersiva".into(),
            target_lufs: (-15.5 + lufs_delta).clamp(-19.0, -12.5),
            crossfade_ms: 950,
            reverb_mix: 0.24,
            reverb_room_size: 0.68,
            reverb_damping: 0.46,
            suppress_thunder: false,
            thunder_gain_offset_db: 0.5 + sec_delta * 0.6,
            secondary_gain_offset_db: 1.8 + sec_delta,
            act_labels: [
                "Nuvens Pesadas",
                "Rajada Crescente",
                "Ápice da Tempestade",
                "Ecos Distantes",
                "Segunda Frente",
                "Chuva Pós-Tormenta",
            ].map(str::to_owned).into(),
            act_fractions: vec![0.14, 0.18, 0.24, 0.16, 0.16, 0.12],
            act_gain_offsets_db: vec![-1.2, 0.6, 2.0, -0.5, 1.2, -1.8],
        },
    }
}

const SIRENS: &[&str] = &["sirene", "sirenes", "siren", "sirens"];
const OCEAN_WORDS: &[&str] = &["mar", "mares", "onda", "ondas", "ocean", "oceano", "praia", "sea", "waves", "beach", "seaside"];

/// Elementos citados no texto. Palavras inteiras: "mata" não casa com "tomate" nem "raio" com "raiox".
/// `negated`: o texto vem logo depois de uma negação, em que "água" ou "ondas" já bastam para
/// recusar o elemento. Num texto positivo elas são ambíguas ("a água no vidro", "em ondas lentas").
fn canonical_element_hits(span: &str, negated: bool) -> Vec<&'static str> {
    let has = |words: &[&str]| creative::matches_keywords(span, words);
    let mut hits = Vec::new();
    if has(&["trovao", "trovoes", "trovoada", "trovoadas", "relampago", "relampagos", "raio", "raios",
        "thunder", "thunders", "thunderstorm", "lightning", "trueno", "truenos"])
        || (negated && has(&["tempestade", "tormenta"])) {
        hits.push("trovao");
    }
    if has(WIND_WORDS) {
        hits.push("vento");
    }
    if has(&["lareira", "fogo", "fogueira", "fire", "fireplace", "campfire", "chimenea", "hoguera", "fuego"]) {
        hits.push("lareira");
    }
    if has(&["grilo", "grilos", "cricket", "crickets", "inseto", "insetos", "grillo", "grillos"]) {
        hits.push("grilos");
    }
    if has(&["floresta", "florestas", "mata", "bosque", "selva", "forest", "woods", "jungle", "passaro", "passaros", "natureza"]) {
        hits.push("floresta");
    }
    if has(VEHICLE_KEYWORDS) {
        hits.push("carro");
    }
    if has(SIRENS) {
        hits.push("sirene");
    }
    if has(&["chuva forte", "chuva pesada", "chuva intensa", "chuva densa", "heavy rain", "lluvia fuerte", "lluvia intensa",
        "aguaceiro", "aguacero", "torrencial"]) || (!negated && has(&["tempestade", "tormenta", "temporal"])) {
        hits.push("chuva_forte");
    }
    if has(&["riacho", "riachos", "corrego", "cachoeira", "cascata", "stream", "creek", "brook", "waterfall", "arroyo", "cascada"])
        || (negated && has(&["agua", "water"])) {
        hits.push("agua");
    }
    if has(&["mar", "oceano", "praia", "litoral", "ocean", "sea", "seaside", "beach", "playa", "ondas do mar"])
        || (negated && has(OCEAN_WORDS)) {
        hits.push("mar");
    }
    if has(&["abafar", "abafado", "oclusao", "vidro", "janela", "ventana"]) {
        hits.push("abafar");
    }
    hits
}

/// Palavras que podem vir entre a negação e o elemento recusado ("sem nenhum som de carro").
const NEGATION_FILLERS: &[&str] = &["+", "sem", "sin", "without", "de", "do", "da", "dos", "das", "o", "a", "os", "as", "um", "uma", "el", "la", "los", "las",
    "som", "sons", "sonido", "sonidos", "ruido", "ruidos", "barulho", "barulhos", "qualquer", "nenhum", "nenhuma", "ningun",
    "muito", "muita", "mais", "any", "the", "sound", "sounds", "of", "camada", "camadas", "efeito", "efeitos", "gravacao", "gravacoes"];

/// Elementos recusados logo depois de uma negação. Só conta o que é negado de fato: em "sem
/// encobrir a água" ou "sem interromper o ruído da mata" a negação recai sobre o verbo, e em
/// "nenhum trovão pode soar perto" sobre a distância; o elemento continua na cena.
fn negated_elements(span: &str) -> Vec<&'static str> {
    let list = [" ou ", " e ", " nem ", " ni ", " y ", " or ", " and "].iter().fold(span.to_owned(), |text, joint| text.replace(joint, ",+ "));
    let mut hits = Vec::new();
    for (index, item) in list.split(',').enumerate() {
        let words: Vec<&str> = item.split_whitespace().collect();
        // Depois da primeira vírgula só segue sendo lista enquanto os itens forem curtos.
        if index > 0 && words.len() > 4 && !item.contains(" deve") {
            break;
        }
        let words: Vec<&str> = words.into_iter().skip_while(|word| NEGATION_FILLERS.contains(word)).collect();
        // Um verbo na frente ("elevar", "encobrir") recebe a negação no lugar do elemento.
        let head = words.iter().take(3).copied().collect::<Vec<_>>().join(" ");
        let first = words.first().copied().unwrap_or("");
        let found = canonical_element_hits(&head, true);
        let leads = !canonical_element_hits(first, true).is_empty()
            || found == ["chuva_forte"] && matches!(first, "chuva" | "heavy" | "lluvia")
            || matches!(first, "rajada" | "rajadas" | "passagem" | "canto" | "cantos" | "estrondo" | "estrondos");
        let only_qualified = found == ["trovao"] && creative::matches_keywords(item, &["perto", "proximo", "proximos", "alto", "altos", "fortes", "secos",
            "acima", "repente", "brusco", "bruscos", "assustador", "assustadores", "cerca", "loud", "close"]);
        if !leads || only_qualified {
            continue;
        }
        // "sem trovões, chuva forte e constante": a chuva depois da vírgula é um pedido.
        let joined = index == 0 || item.starts_with('+') || item.contains("sem ");
        for element in found {
            if (element != "chuva_forte" || joined) && !hits.contains(&element) {
                hits.push(element);
            }
        }
    }
    hits
}

/// Tira do texto a sugestão de rodízio do canal ("Variar as tomadas mais frequentes de chuva com
/// trovoada"): são nomes de pastas do acervo, não sons pedidos para a cena.
pub(crate) fn without_channel_habits(norm: &str) -> String {
    const HABIT: &str = "variar as tomadas mais frequentes de ";
    let mut out = norm.to_owned();
    while let Some(start) = out.find(HABIT) {
        let end = out[start..].find(['.', '\n']).map_or(out.len(), |offset| start + offset);
        out.replace_range(start..end, "");
    }
    out
}

pub(crate) fn parse_exclusions_and_inclusions(norm: &str) -> (Vec<String>, Vec<String>) {
    // Extrai cláusulas negativas a partir de gatilhos ("sem ", "nao quero ", "evite ", etc.)
    let triggers = [
        "sem ",
        "sin ",
        "without ",
        "nao quero ",
        "no quiero ",
        "nao ha ",
        "no hay ",
        "nao tem ",
        "nao existe ",
        "nao existem ",
        "nao deve haver ",
        "ausencia de ",
        "nao colocar ",
        "nao adicione ",
        "nao incluir ",
        "nao inclua ",
        "evite ",
        "evitar ",
        "zero ",
        "nenhum ",
        "nenhuma ",
        "ningun ",
    ];
    let terminators = [
        '.', ';', ':', '!', '?', '(', '\n',
    ];
    let word_stops = [" mas ", " com ", " apenas ", " somente ", " para ", " quero ", " que ", " pero ", " con ", " but ", " with ", " porque "];

    let norm = without_channel_habits(norm);
    let norm = norm.as_str();
    let mut excluded: Vec<String> = Vec::new();
    let mut neg_ranges: Vec<(usize, usize)> = Vec::new();

    for trig in triggers {
        let mut search_from = 0usize;
        while let Some(rel_idx) = norm[search_from..].find(trig) {
            let start = search_from + rel_idx;
            let body_start = start + trig.len();
            search_from = body_start;
            // "quase nenhum trovão" ainda tem trovão.
            if norm[..start].chars().next_back().is_some_and(char::is_alphanumeric)
                || norm[..start].trim_end().ends_with("quase") || norm[..start].trim_end().ends_with("casi") {
                continue;
            }
            let tail = &norm[body_start..];
            let mut end_rel = tail.len();
            if let Some(p) = tail.find(|c: char| terminators.contains(&c)) {
                end_rel = end_rel.min(p);
            }
            for ws in word_stops {
                if let Some(p) = tail.find(ws) {
                    end_rel = end_rel.min(p);
                }
            }
            let hits = negated_elements(&norm[body_start..body_start + end_rel]);
            // Sem elemento recusado, a frase continua valendo como descrição da cena.
            if hits.is_empty() {
                continue;
            }
            for el in hits {
                if !excluded.contains(&el.to_string()) {
                    excluded.push(el.to_string());
                }
            }
            neg_ranges.push((start, body_start + end_rel));
            search_from = body_start + end_rel;
        }
    }

    // Constrói texto positivo removendo os trechos negativos
    let mut positive = String::with_capacity(norm.len());
    let mut idx = 0usize;
    neg_ranges.sort_by_key(|r| r.0);
    for (s, e) in neg_ranges {
        if s > idx {
            positive.push_str(&norm[idx..s]);
            positive.push(' ');
        }
        idx = idx.max(e);
    }
    if idx < norm.len() {
        positive.push_str(&norm[idx..]);
    }

    let mut included: Vec<String> = Vec::new();
    if creative::matches_keywords(&positive, &["chuva", "chuvas", "chuvisco", "garoa", "rain", "raining", "rainy", "rainfall", "lluvia", "llovizna"]) {
        included.push("chuva_suave".into());
    }
    for el in canonical_element_hits(&positive, false) {
        if el == "abafar" {
            continue;
        }
        if !excluded.contains(&el.to_string()) && !included.contains(&el.to_string()) {
            included.push(el.to_string());
        }
    }
    if creative::matches_keywords(&positive, &["telhado", "telhados", "roof", "rooftop", "techo", "tejado"]) {
        included.push("telhado".into());
    }
    if creative::matches_keywords(&positive, &["barraca", "barracas", "tent", "tents", "carpa"]) {
        included.push("barraca".into());
    }
    if included.is_empty() {
        included.push("chuva_suave".into());
    }

    (included, excluded)
}

/// Onde o ouvinte está, segundo um texto: `None` quando ele não diz.
fn environment_of(norm: &str) -> Option<&'static str> {
    let has = |words: &[&str]| creative::matches_keywords(norm, words);
    // O entorno pode estar ao ar livre enquanto o ouvinte permanece sob a lona.
    if has(&["dentro de uma barraca", "dentro da barraca", "dentro de sua barraca", "no interior da barraca",
        "sob a lona da barraca", "inside the tent", "inside a tent"]) {
        Some("sheltered")
    } else if has(&["ar livre", "aire libre", "campo aberto", "ceu aberto", "sem janela", "sem vidro", "sem abafar", "outdoor", "outdoors"]) {
        Some("outdoor")
    } else if has(&["telhado", "telhas", "zinco", "roof", "rooftop", "techo", "tejado"]) && !has(&["janela", "window", "windows", "ventana", "vidro"]) {
        // "no telhado de metal da cabana": quem recebe a chuva é o telhado, não a cabana.
        Some("sheltered")
    } else if has(&["janela", "window", "windows", "ventana", "vidro", "cabana", "cabin", "quarto", "habitacion", "sala", "interior"]) {
        Some("indoor")
    } else if has(&["telhado", "roof", "rooftop", "techo", "tejado", "barraca", "tent", "carpa", "lona", "camping", "carro", "car", "coche"]) {
        Some("sheltered")
    } else if has(&["rua", "asfalto", "calcada", "estrada", "calle", "street", "riacho", "arroyo", "praia", "jardim", "caverna", "cueva"]) {
        Some("outdoor")
    } else {
        None
    }
}

/// Analisa imagem + título + descrição + sensação + intensidade e produz um `ScenePlan` completo.
pub fn analyze_scene_brief(
    image_path: Option<&str>,
    title: Option<&str>,
    description: Option<&str>,
    sensation: Option<&str>,
    intensity: Option<&str>,
) -> ScenePlan {
    let mut brightness = 0.28_f64;
    let mut warmth = 0.42_f64;
    let mut forest = 0.20_f64;
    let mut decoded_pixels = false;

    if let Some(img) = image_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(img);
        if p.exists() && p.is_file() {
            if let Some(ffmpeg) = util::find_ffmpeg() {
                let mut cmd = std::process::Command::new(ffmpeg);
                cmd.args([
                    "-v",
                    "error",
                    "-i",
                    img,
                    "-vf",
                    "scale=32:32:flags=area",
                    "-frames:v",
                    "1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "pipe:1",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x08000000);
                }
                if let Ok(out) = cmd.output() {
                    if out.status.success() && out.stdout.len() >= 3072 {
                        let px = &out.stdout[..3072];
                        let n = 1024.0_f64;
                        let mut sum_lum = 0.0;
                        let mut sum_r = 0.0;
                        let mut sum_b = 0.0;
                        let mut sum_green_excess = 0.0;
                        let mut green_count = 0.0;

                        for rgb in px.chunks_exact(3) {
                            let r = rgb[0] as f64 / 255.0;
                            let g = rgb[1] as f64 / 255.0;
                            let b = rgb[2] as f64 / 255.0;
                            sum_lum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                            sum_r += r;
                            sum_b += b;
                            let excess = (g - 0.5 * (r + b)).max(0.0);
                            sum_green_excess += excess;
                            if g > r * 1.06 && g > b * 1.08 && g > 0.12 {
                                green_count += 1.0;
                            }
                        }

                        let avg_r = sum_r / n;
                        let avg_b = sum_b / n;
                        brightness = (sum_lum / n).clamp(0.0, 1.0);
                        warmth = (0.5 + (avg_r - avg_b) * 1.5).clamp(0.0, 1.0);
                        let g_excess = (sum_green_excess / n) * 4.0;
                        let g_frac = (green_count / n) * 1.4;
                        forest = (0.5 * g_excess + 0.5 * g_frac).clamp(0.0, 1.0);
                        decoded_pixels = true;
                    }
                }
            }
        }
    }

    // Uma negação no final de um campo não se estende ao próximo.
    let combined_text = format!(
        "{}. {}. {}",
        title.unwrap_or(""),
        description.unwrap_or(""),
        image_path
            .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or("")
    );
    let norm = util::normalize_text(&combined_text);
    let (mut included_elements, excluded_elements) = parse_exclusions_and_inclusions(&norm);

    // O título manda: "vidro do carro" não vira ar livre porque o texto cita um "espaço aberto lá
    // fora". Sem pista no título vale O LUGAR (os dois primeiros parágrafos) e, por fim, o texto todo.
    let title_norm = util::normalize_text(title.unwrap_or(""));
    let place_norm = util::normalize_text(&description.unwrap_or("").split("\n\n").take(2).collect::<Vec<_>>().join(". "));
    let place = environment_of(&place_norm);
    let listener_in_tent = [&place_norm, &norm].iter().any(|text| creative::matches_keywords(text, &["dentro de uma barraca",
        "dentro da barraca", "dentro de sua barraca", "no interior da barraca", "sob a lona da barraca", "inside the tent", "inside a tent"]));
    // "À janela com chuva no telhado": quem recebe a chuva é o telhado.
    let sheltered_title = narrative::surface_in(title.unwrap_or("")).is_some_and(|surface| surface.environment == "sheltered");
    let environment_mode = if let Some(surface) = narrative::chosen_surface(description.unwrap_or("")) {
        surface.environment
    } else if listener_in_tent {
        "sheltered"
    } else if excluded_elements.iter().any(|e| e == "abafar") {
        "outdoor"
    } else if sheltered_title {
        "sheltered"
    } else {
        environment_of(&title_norm).or(place).or_else(|| environment_of(&norm)).unwrap_or("outdoor")
    }.to_string();

    let has_forest = included_elements.iter().any(|e| e == "floresta" || e == "grilos")
        || (!excluded_elements.iter().any(|e| e == "floresta") && forest > 0.30);
    if has_forest && !included_elements.iter().any(|e| e == "floresta") && !excluded_elements.iter().any(|e| e == "floresta") {
        included_elements.push("floresta".into());
    }
    let has_fire = included_elements.iter().any(|e| e == "lareira");
    let storm_excluded = excluded_elements.iter().any(|e| e == "trovao")
        && excluded_elements.iter().any(|e| e == "chuva_forte");
    let has_storm = (included_elements.iter().any(|e| e == "trovao" || e == "chuva_forte")
        || norm.contains("tempestade")
        || norm.contains("storm"))
        && !storm_excluded;
    let has_focus = norm.contains("foco")
        || norm.contains("estudo")
        || norm.contains("study")
        || norm.contains("trabalho")
        || norm.contains("lofi");
    let has_meditate = norm.contains("medit") || norm.contains("zen");
    let has_calm = norm.contains("acalm") || norm.contains("ansied") || norm.contains("asmr");
    let has_relax = norm.contains("relax") || norm.contains("aconcheg");
    let has_sleep = norm.contains("sono")
        || norm.contains("duerm")
        || norm.contains("noche")
        || norm.contains("dormir")
        || norm.contains("sleep")
        || norm.contains("noite")
        || norm.contains("night")
        || norm.contains("madrugada");

    if !decoded_pixels {
        if has_fire {
            warmth = 0.78;
        } else if has_storm || has_sleep {
            warmth = 0.30;
        }
        if has_forest {
            forest = 0.72;
        }
        if has_sleep || has_storm {
            brightness = 0.22;
        } else if has_focus {
            brightness = 0.52;
        }
    }

    let suggested_sensation = if let Some(s) = sensation.map(str::trim).filter(|s| !s.is_empty()) {
        normalize_sensation(s)
    } else if has_storm && !excluded_elements.iter().any(|e| e == "trovao") {
        "tempestade".to_string()
    } else if has_focus {
        "foco".to_string()
    } else if has_meditate {
        "meditar".to_string()
    } else if has_calm {
        "acalmar".to_string()
    } else if has_relax {
        "relaxar".to_string()
    } else {
        "dormir_profundo".to_string()
    };

    let inten = intensity
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_intensity)
        .unwrap_or_else(|| "equilibrada".to_string());
    let profile = build_sensation_profile(&suggested_sensation, &inten);

    let suggested_occlusion_pct: f64 = match environment_mode.as_str() {
        "sheltered" if listener_in_tent => 0.0,
        "indoor" => {
            let base: f64 = if has_storm || brightness < 0.35 {
                48.0
            } else {
                42.0
            };
            if inten == "suave" {
                (base - 10.0).max(24.0)
            } else {
                base
            }
        }
        "sheltered" => {
            if norm.contains("telhado") || norm.contains("roof") {
                34.0
            } else {
                24.0
            }
        }
        _ => 0.0, // outdoor = zero oclusão artificial!
    };

    let suggested_reverb_mix = if environment_mode == "outdoor" && profile.reverb_mix < 0.16 {
        (profile.reverb_mix + 0.02).min(0.30)
    } else {
        profile.reverb_mix
    };

    let mut visual_cues = Vec::new();
    match environment_mode.as_str() {
        "indoor" => visual_cues.push("Interior / Vidro (Oclusão Suave)".into()),
        "sheltered" => visual_cues.push("Abrigado (Telhado / Barraca)".into()),
        _ => visual_cues.push("Ambiente Aberto (Pass-Through Transparente)".into()),
    }
    if brightness < 0.35 {
        visual_cues.push("Ambiente Noturno".into());
    } else if brightness < 0.65 {
        visual_cues.push("Luz Suave / Crepúsculo".into());
    } else {
        visual_cues.push("Ambiente Iluminado".into());
    }
    if has_fire || (warmth > 0.60 && !excluded_elements.iter().any(|e| e == "lareira")) {
        visual_cues.push("Calor Aconchegante / Lareira".into());
    } else if warmth < 0.42 {
        visual_cues.push("Tons Frios de Chuva".into());
    }
    if has_forest {
        visual_cues.push("Floresta / Vegetação".into());
    }
    if has_storm {
        visual_cues.push("Clima de Tempestade".into());
    }
    if !excluded_elements.is_empty() {
        visual_cues.push(format!("Exclusões: {}", excluded_elements.join(", ")));
    }

    let act_blueprint: Vec<String> = profile
        .act_labels
        .iter()
        .zip(profile.act_fractions.iter())
        .map(|(lbl, frac)| format!("{} ({:.0}%)", lbl, frac * 100.0))
        .collect();

    let env_label = match environment_mode.as_str() {
        "indoor" => "ambiente fechado/vidro",
        "sheltered" => "abrigo (telhado/barraca)",
        _ => "ambiente ao ar livre (pass-through 0% oclusão)",
    };

    let acoustic_summary = format!(
        "Cena em {} | Sensação {} ({}, alvo {:.1} LUFS, reverb {:.0}%, oclusão {:.0}%). Elementos: [{}]{}.",
        env_label,
        profile.label,
        inten,
        profile.target_lufs,
        suggested_reverb_mix * 100.0,
        suggested_occlusion_pct,
        included_elements.join(", "),
        if excluded_elements.is_empty() {
            String::new()
        } else {
            format!(" | Excluídos: [{}]", excluded_elements.join(", "))
        }
    );

    ScenePlan {
        environment_mode,
        included_elements,
        excluded_elements,
        suggested_preset: suggested_sensation.clone(),
        suggested_sensation,
        suggested_occlusion_pct: suggested_occlusion_pct.round(),
        suggested_reverb_mix: (suggested_reverb_mix * 100.0).round() / 100.0,
        act_blueprint,
        visual_cues,
        acoustic_summary,
        warmth_score: (warmth * 100.0).round() / 100.0,
        brightness_score: (brightness * 100.0).round() / 100.0,
        forest_score: (forest * 100.0).round() / 100.0,
    }
}

/// Wrapper de compatibilidade para o contrato v2 `analyze_image`.
pub fn analyze_image(image_path: Option<&str>, title: Option<&str>) -> ImageAnalysis {
    let plan = analyze_scene_brief(image_path, title, None, None, None);
    let legacy_preset = if plan.suggested_sensation == "dormir_profundo" {
        "sono_profundo".to_string()
    } else {
        plan.suggested_preset
    };
    ImageAnalysis {
        visual_cues: plan.visual_cues,
        acoustic_summary: plan.acoustic_summary,
        suggested_preset: legacy_preset,
        suggested_reverb_mix: plan.suggested_reverb_mix,
        suggested_occlusion_pct: plan.suggested_occlusion_pct,
        warmth_score: plan.warmth_score,
        brightness_score: plan.brightness_score,
        forest_score: plan.forest_score,
    }
}

/// Cria o projeto e o torna o ativo da janela e do MCP.
pub fn create_project(
    paths: &AppPaths, title: &str, description: Option<&str>, sensation: Option<&str>, intensity: Option<&str>,
    image_path: Option<&str>, duration_sec: u64, style_preset: Option<&str>,
) -> Result<ProjectInfo> {
    let info = create_project_bundle(paths, title, description, sensation, intensity, image_path, duration_sec, style_preset)?;
    set_active_project(paths, &info)?;
    Ok(info)
}

/// Cria o projeto sem trocar o que está aberto (modo agente, que roda ao lado da janela).
pub fn create_project_bundle(
    paths: &AppPaths,
    title: &str,
    description: Option<&str>,
    sensation: Option<&str>,
    intensity: Option<&str>,
    image_path: Option<&str>,
    duration_sec: u64,
    style_preset: Option<&str>,
) -> Result<ProjectInfo> {
    let base_slug = util::slugify(title);
    let mut slug = base_slug.clone();
    let mut n = 2;
    while paths.projects_dir.join(format!("{}.audionproj", slug)).exists() {
        slug = format!("{}-{}", base_slug, n);
        n += 1;
    }

    let bundle = paths.projects_dir.join(format!("{}.audionproj", slug));
    std::fs::create_dir(&bundle)?;
    for sub in ["intake", "edl.history", "diagnostics", ".runtime"] {
        std::fs::create_dir_all(bundle.join(sub))?;
    }

    let copied_image = if let Some(img) = image_path.filter(|s| !s.trim().is_empty()) {
        let src = Path::new(img);
        if src.exists() && src.is_file() {
            let ext = src
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("jpg");
            let dst = bundle.join("intake").join(format!("frame.{}", ext));
            std::fs::copy(src, &dst)?;
            Some(dst.to_string_lossy().into_owned())
        } else {
            None
        }
    } else {
        None
    };

    let clean_desc = description
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let resolved_sensation = sensation
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_sensation)
        .or_else(|| {
            style_preset
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(normalize_sensation)
        })
        .unwrap_or_else(|| "dormir_profundo".into());

    let resolved_intensity = intensity
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_intensity)
        .unwrap_or_else(|| "equilibrada".into());

    let resolved_style_preset = sensation
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_sensation)
        .or_else(|| {
            style_preset
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
        .unwrap_or_else(|| "dormir_profundo".into());

    let scene_plan = analyze_scene_brief(
        copied_image.as_deref(),
        Some(title.trim()),
        clean_desc.as_deref(),
        Some(&resolved_sensation),
        Some(&resolved_intensity),
    );

    let seed = (rand::random::<u32>() as u64).max(1000);
    let info = ProjectInfo {
        project_id: Uuid::new_v4().to_string(),
        slug,
        title: title.trim().to_string(),
        bundle_path: bundle.to_string_lossy().into_owned(),
        image_path: copied_image,
        duration_sec: duration_sec.clamp(60, 86400),
        style_preset: resolved_style_preset,
        uniqueness_seed: seed,
        created_at: util::now_iso(),
        description: clean_desc,
        sensation: Some(resolved_sensation),
        intensity: Some(resolved_intensity),
        scene_plan: Some(scene_plan),
        variation_group: None,
        variation_number: None,
        loop_tail_seconds: None,
        export_dir: None,
    };

    util::atomic_write(
        &bundle.join("manifest.json"),
        serde_json::to_string_pretty(&info)?.as_bytes(),
    )?;
    Ok(info)
}

// Depois de copiar Dados-v1, o manifesto pode apontar para outra instalação.
// A pasta encontrada neste perfil é a referência para abrir e editar a sessão.
pub fn project_info_at(bundle: &Path) -> Result<ProjectInfo> {
    let mut info: ProjectInfo = serde_json::from_slice(&std::fs::read(bundle.join("manifest.json"))?)?;
    info.bundle_path = bundle.to_string_lossy().into_owned();
    if let Some(name) = bundle.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".audionproj")) {
        info.slug = name.to_owned();
    }
    Ok(info)
}

pub fn list_projects(paths: &AppPaths) -> Result<Vec<ProjectInfo>> {
    let mut list = Vec::new();
    if !paths.projects_dir.exists() {
        return Ok(list);
    }
    for entry in std::fs::read_dir(&paths.projects_dir)?.flatten() {
        if crate::composition::cancelled(&entry.path()) {continue;}
        if let Ok(info) = project_info_at(&entry.path()) {
            if info.variation_number.is_none() || entry.path().join("edl.json").is_file() {
                list.push(info);
            }
        }
    }
    list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(list)
}

/// Refaz o histórico do Auditor com os projetos do disco que não estão nele e devolve quantos
/// entraram. Vale a timeline salva: o que foi editado depois de exportar entra como está hoje.
pub fn rebuild_history_from_projects(paths: &AppPaths) -> Result<usize> {
    let conn = catalog::init_db(&paths.catalog_db)?;
    uniqueness::init_tables(&conn)?;
    let mut added = 0;
    for info in list_projects(paths)? {
        let known: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM projects_history WHERE project_id = ?1)", [&info.project_id], |r| r.get(0))?;
        let Some(edl) = std::fs::read(Path::new(&info.bundle_path).join("edl.json")).ok()
            .and_then(|raw| serde_json::from_slice::<Edl>(&raw).ok())
            .filter(|edl| !known && edl.project_id == info.project_id) else { continue };
        uniqueness::record_project_edl(&paths.catalog_db, &info.title, &edl)?;
        if let Some(brief) = &edl.creative_brief {
            creative::record_brief(&paths.catalog_db, &info.project_id, &info.title, brief)?;
        }
        // A data original mantém a ordem dos vídeos para o descanso por canal.
        for table in ["projects_history", "creative_history"] {
            conn.execute(&format!("UPDATE {table} SET created_at = ?2 WHERE project_id = ?1"), [&info.project_id, &info.created_at])?;
        }
        uniqueness::classify_projects(&conn, Some(&info.project_id))?;
        added += 1;
    }
    uniqueness::protect(&conn)?;
    Ok(added)
}

/// Dados da lista Recente: (tem áudio, bytes no disco, última alteração em ms).
pub fn listing_stats(bundle: &Path) -> (bool, u64, u64) {
    let mut size = 0;
    let mut modified = 0;
    for entry in walkdir::WalkDir::new(bundle).into_iter().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() { size += meta.len(); }
        if let Ok(ms) = meta.modified().map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)) {
            modified = modified.max(ms);
        }
    }
    (bundle.join("edl.json").is_file(), size, modified)
}

pub fn save_loop_preference(bundle: &Path, seconds: Option<u32>) -> Result<ProjectInfo> {
    anyhow::ensure!(matches!(seconds, None | Some(180 | 300)), "Escolha 3 ou 5 minutos para o loop.");
    let path = bundle.join("manifest.json");
    let mut info = project_info_at(bundle)?;
    info.loop_tail_seconds = seconds;
    util::atomic_write(&path, &serde_json::to_vec_pretty(&info)?)?;
    Ok(info)
}

pub fn save_export_dir(bundle: &Path, folder: &str) -> Result<ProjectInfo> {
    let mut info = project_info_at(bundle)?;
    info.export_dir = Some(folder.into());
    util::atomic_write(&bundle.join("manifest.json"), &serde_json::to_vec_pretty(&info)?)?;
    Ok(info)
}

/// `keep_manual`: efeitos, faixas extras e nomes de atos mexidos à mão passam para a versão nova.
pub fn create_variation_bundle(paths: &AppPaths, source: &Path, keep_manual: bool) -> Result<ProjectInfo> {
    anyhow::ensure!(source.join("edl.json").is_file(), "Aguarde a primeira composição.");
    let mut info: ProjectInfo = serde_json::from_slice(&std::fs::read(source.join("manifest.json"))?)?;
    let group = info.variation_group.clone().unwrap_or_else(|| info.project_id.clone());
    let family: Vec<ProjectInfo> = list_projects(paths)?.into_iter()
        .filter(|item| item.variation_group.as_deref().unwrap_or(&item.project_id) == group).collect();
    let number = family.iter().map(|item| item.variation_number.unwrap_or(1)).max().unwrap_or(1) + 1;
    let id = Uuid::new_v4();
    let slug = format!("{}-v{}-{}", util::slugify(&info.title), number, &id.simple().to_string()[..8]);
    let bundle = paths.projects_dir.join(format!("{slug}.audionproj"));
    std::fs::create_dir(&bundle)?;
    for sub in ["intake", "edl.history", "diagnostics", ".runtime"] {
        std::fs::create_dir(bundle.join(sub))?;
    }
    let image = info.image_path.as_deref().map(Path::new).filter(|path| path.is_file());
    if let Some(path) = image {
        let intake = bundle.join("intake");
        let destination = intake.join(path.file_name().ok_or_else(|| anyhow!("Imagem inválida."))?);
        std::fs::copy(path, &destination)?;
        info.image_path = Some(destination.to_string_lossy().into_owned());
    } else {
        info.image_path = None;
    }
    info.project_id = id.to_string();
    info.slug = slug;
    info.bundle_path = bundle.to_string_lossy().into_owned();
    info.uniqueness_seed = (rand::random::<u32>() as u64).max(1000);
    info.created_at = util::now_iso();
    designer::copy_plan(source, &bundle)?;
    info.variation_group = Some(group);
    info.variation_number = Some(number);
    let family: Vec<PathBuf> = family.into_iter().map(|item| item.bundle_path.into()).collect();
    variation::prepare(&bundle, &mut info, source, &family, keep_manual)?;
    util::atomic_write(&bundle.join("manifest.json"), &serde_json::to_vec_pretty(&info)?)?;
    Ok(info)
}

/// As outras versões do mesmo vídeo (a origem e as variações dela).
pub fn variation_family(paths: &AppPaths, project_id: &str) -> std::collections::HashSet<String> {
    let projects: Vec<ProjectInfo> = std::fs::read_dir(&paths.projects_dir).into_iter().flatten().flatten()
        .filter_map(|entry| project_info_at(&entry.path()).ok()).collect();
    let group = |info: &ProjectInfo| info.variation_group.clone().unwrap_or_else(|| info.project_id.clone());
    let Some(mine) = projects.iter().find(|info| info.project_id == project_id).map(group) else { return Default::default() };
    projects.iter().filter(|info| info.project_id != project_id && group(info) == mine)
        .map(|info| info.project_id.clone()).collect()
}

pub fn count_history(bundle: &Path) -> usize {
    let hdir = bundle.join("edl.history");
    std::fs::read_dir(hdir)
        .map(|it| it.flatten().filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json")).count())
        .unwrap_or(0)
}

pub fn append_chat(bundle: &Path, msg: &ChatMsg) -> Result<()> {
    let path = bundle.join("chat_transcript.jsonl");
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(msg)?)?;
    Ok(())
}

pub fn load_chat(bundle: &Path) -> Vec<ChatMsg> {
    let path = bundle.join("chat_transcript.jsonl");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|l| serde_json::from_str::<ChatMsg>(l).ok())
        .collect()
}

pub fn save_edl_versioned(bundle: &Path, edl: &Edl) -> Result<usize> {
    let hdir = bundle.join("edl.history");
    std::fs::create_dir_all(&hdir)?;
    let next_idx = count_history(bundle) + 1;
    let snap = hdir.join(format!("edl_v{:03}.json", next_idx));
    let bytes = serde_json::to_vec_pretty(edl)?;
    util::atomic_write(&snap, &bytes)?;
    util::atomic_write(&bundle.join("edl.json"), &bytes)?;
    refresh_revision_report(bundle,edl)?;
    for entry in std::fs::read_dir(&hdir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "redo") {
            std::fs::remove_file(path)?;
        }
    }
    Ok(next_idx)
}

pub fn undo_edl(bundle: &Path) -> Result<Edl> {
    let count = count_history(bundle);
    if count < 2 {
        return Err(anyhow!("não há versão anterior para desfazer"));
    }
    let history = bundle.join("edl.history");
    let current = history.join(format!("edl_v{count:03}.json"));
    let previous = history.join(format!("edl_v{:03}.json", count - 1));
    restore_edl_revision(bundle, &previous, &current, &current.with_extension("redo"))
}

pub fn redo_edl(bundle: &Path) -> Result<Edl> {
    let next = count_history(bundle) + 1;
    let restored = bundle.join("edl.history").join(format!("edl_v{next:03}.json"));
    let pending = restored.with_extension("redo");
    if !pending.is_file() {
        return Err(anyhow!("não há alteração para refazer"));
    }
    restore_edl_revision(bundle, &pending, &pending, &restored)
}

fn restore_edl_revision(bundle: &Path, revision: &Path, from: &Path, to: &Path) -> Result<Edl> {
    let bytes = std::fs::read(revision)?;
    let edl: Edl = serde_json::from_slice(&bytes)?;
    std::fs::rename(from, to)?;
    if let Err(error) = util::atomic_write(&bundle.join("edl.json"), &bytes) {
        std::fs::rename(to, from)?;
        return Err(error);
    }
    refresh_revision_report(bundle,&edl)?;
    Ok(edl)
}

mod review;
use review::{refresh_revision_report,markdown};
pub fn save_report(bundle: &Path, report: &ReportPayload) -> Result<()> {
    util::atomic_write(
        &bundle.join("report.json"),
        serde_json::to_string_pretty(report)?.as_bytes(),
    )?;
    util::atomic_write(&bundle.join("report.md"), markdown(report).as_bytes())?;
    Ok(())
}

pub fn load_project_state(paths: &AppPaths, bundle: &Path) -> Result<ProjectState> {
    let info = project_info_at(bundle)?;
    let edl: Option<Edl> = std::fs::read_to_string(bundle.join("edl.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let report: Option<ReportPayload> = std::fs::read_to_string(bundle.join("report.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let chat = load_chat(bundle);
    let edl_version = count_history(bundle);

    let mut clips = HashMap::new();
    if let Some(ref e) = edl {
        let mut lazy_roots: Option<Vec<String>> = None;
        for trk in &e.tracks {
            for seg in &trk.segments {
                if !clips.contains_key(&seg.source_clip_id) {
                    if seg.remix_mode == RemixMode::Direct {
                        if let Ok(wave) = crate::clip_bounce::open_project_audio(&paths.catalog_db, &e.project_id, &seg.source_clip_id) {
                            clips.insert(seg.source_clip_id.clone(), ClipMeta {
                                clip_id: seg.source_clip_id.clone(),
                                filename: format!("{} · Mesclado.wav", trk.name),
                                category: "Clipe mesclado".into(),
                                duration_sec: wave.duration(),
                                sample_rate: wave.sample_rate,
                                channels: 2,
                                peaks: wave.peaks(), stereo: None,
                            });
                        }
                    } else if let Ok(rec) = catalog::get_clip_by_id(&paths.catalog_db, &seg.source_clip_id) {
                        let cached = decode::load_cached_peaks(&paths.cache_dir, &seg.source_clip_id);
                        let peaks = if cached.is_some() {
                            cached
                        } else {
                            let roots = lazy_roots.get_or_insert_with(|| Settings::load(paths).vault_roots);
                            let full = security::resolve_vault_file(&rec.root_folder, &rec.rel_path, roots).ok();
                            decode::ensure_peaks_cache(
                                &paths.cache_dir,
                                full.as_deref(),
                                &seg.source_clip_id,
                                rec.entry.duration_sec,
                            )
                        };
                        clips.insert(
                            seg.source_clip_id.clone(),
                            ClipMeta {
                                clip_id: rec.entry.clip_id,
                                filename: rec.entry.filename,
                                category: rec.entry.category,
                                duration_sec: rec.entry.duration_sec,
                                sample_rate: rec.entry.sample_rate,
                                channels: rec.entry.channels,
                                stereo: if rec.entry.channels>1 {decode::stereo_envelope(&paths.cache_dir,&seg.source_clip_id,rec.entry.duration_sec)} else {None},
                                peaks,
                            },
                        );
                    }
                }
            }
        }
    }

    Ok(ProjectState {
        info,
        edl,
        edl_version,
        chat,
        report,
        clips,
    })
}

/// Troca o volume rápido da indexação pelo da análise completa, quando há uma.
fn use_measured_loudness(clip: &mut CatalogEntry, analyses: &HashMap<String, ClipDetailedAnalysis>) {
    if let Some(measured) = analyses.get(&clip.clip_id) {
        clip.integrated_lufs = measured.integrated_lufs;
    }
}

/// Analisa várias gravações ao mesmo tempo. As já analisadas vêm do banco; as que falham ficam de fora.
fn analyze_clips(paths: &AppPaths, roots: &[String], ids: &HashSet<String>) -> Result<HashMap<String, ClipDetailedAnalysis>> {
    let (job, cache) = (crate::composition::current(), crate::director_cache::current());
    let found = ids.par_iter().filter_map(|id| crate::director_cache::scoped(cache.clone(), || crate::composition::scoped(job.clone(), || {
        crate::composition::check().ok()?;
        Some((id.clone(), analysis::analyze_clip_detailed(&paths.catalog_db, roots, id).ok()?))
    }))).collect();
    crate::composition::check()?;
    Ok(found)
}

/// Pré-aquece proxies WAV SSD (`vault-cache/proxy_v3/<clip_id>.wav`) e picos reais (`vault-cache/peaks/<clip_id>.json`).
pub fn prewarm_edl_cache(paths: &AppPaths, roots: &[String], edl: &Edl) {
    let mut unique: HashMap<String, (PathBuf, f64)> = HashMap::new();
    for trk in &edl.tracks {
        for seg in &trk.segments {
            if !unique.contains_key(&seg.source_clip_id) {
                if let Ok(rec) = catalog::get_clip_by_id(&paths.catalog_db, &seg.source_clip_id) {
                    if let Ok(full) =
                        security::resolve_vault_file(&rec.root_folder, &rec.rel_path, roots)
                    {
                        unique.insert(seg.source_clip_id.clone(), (full, rec.entry.duration_sec));
                    }
                }
            }
        }
    }
    let items: Vec<(String, PathBuf, f64)> = unique
        .into_iter()
        .map(|(cid, (p, d))| (cid, p, d))
        .collect();
    let job = crate::composition::current();
    let cache = crate::director_cache::current();
    items.par_iter().for_each(|(cid, full, dur)| crate::director_cache::scoped(cache.clone(), || crate::composition::scoped(job.clone(), || {
        if crate::composition::check().is_err() {return;}
        let _ = decode::ensure_proxy_wav(full, &paths.cache_dir, cid);
        if crate::composition::check().is_err() {return;}
        let _ = decode::ensure_peaks_cache(&paths.cache_dir, Some(full), cid, *dur);
    })));
}

fn build_layers_breakdown(db_path: &Path, edl: &Edl) -> Vec<LayerBreakdown> {
    let mut breakdown = Vec::new();
    for trk in &edl.tracks {
        let first_cid = trk
            .segments
            .first()
            .map(|s| s.source_clip_id.clone())
            .unwrap_or_default();
        let fname = catalog::get_clip_by_id(db_path, &first_cid)
            .map(|r| r.entry.filename)
            .unwrap_or_else(|_| first_cid.clone());
        let slices = trk
            .segments
            .iter()
            .take(8)
            .map(|s| SliceLine {
                source: format!(
                    "{}–{}",
                    util::fmt_ms(s.source_start_sec),
                    util::fmt_ms(s.source_end_sec)
                ),
                timeline: format!(
                    "{} → {}",
                    util::fmt_hms(s.timeline_start_sec),
                    util::fmt_hms(s.timeline_end_sec)
                ),
                jump_to_sec: s.timeline_start_sec,
            })
            .collect();
        breakdown.push(LayerBreakdown {
            track_id: trk.id.clone(),
            track_name: trk.name.clone(),
            clip_id: first_cid,
            filename: fname,
            slices,
            notes: format!(
                "{} bloco(s), ganho {:.1} dB, pan {:.2}",
                trk.segments.len(),
                trk.gain_db,
                trk.pan
            ),
        });
    }
    breakdown
}

pub(crate) fn entry_matches_exclusion(entry: &CatalogEntry, excluded: &[String]) -> bool {
    recording_matches_exclusion(&entry.category, &entry.filename, &entry.tags.join(" "), excluded)
}

const VEHICLE_KEYWORDS: &[&str] = &[
    "carro", "carros", "automovel", "automoveis", "car", "cars", "vehicle", "vehicles", "veiculo", "veiculos",
    "windshield", "windscreen", "windshi", "windshie", "parabrisa", "para brisa", "driving",
    "traffic", "trafego", "transito", "highway", "coche", "coches",
];

pub(crate) fn recording_matches_exclusion(category: &str, filename: &str, tags: &str, excluded: &[String]) -> bool {
    if excluded.is_empty() { return false; }
    let identity = util::normalize_text(&format!("{category} {filename}"));
    let hay = format!("{identity} {}", util::normalize_text(tags));
    for ex in excluded {
        let hit = match ex.as_str() {
            "trovao" => hay.contains("trovo") || hay.contains("trovao")
                // O acervo corta nomes longos: "distant-thunde.wav", "rain-and-thun.wav".
                || hay.contains("thunde") || creative::matches_keywords(&identity, &["thun"]),
            "vento" => creative::matches_keywords(&identity, WIND_WORDS),
            "lareira" => hay.contains("lareira") || hay.contains("fire") || hay.contains("fogo") || hay.contains("fogueira"),
            "carro" => creative::matches_keywords(&hay, VEHICLE_KEYWORDS),
            "grilos" => hay.contains("grilo") || hay.contains("cricket"),
            "floresta" => hay.contains("floresta") || hay.contains("forest") || hay.contains("mata"),
            "sirene" => creative::matches_keywords(&identity, SIRENS),
            "chuva_forte" => creative::matches_keywords(&identity, &["heavy", "storm", "rainstorm", "torrencial", "aguaceiro"])
                || (creative::matches_keywords(&identity, &["chuva"]) && creative::matches_keywords(&identity, &["forte", "pesada", "intensa"])),
            "agua" => creative::matches_keywords(&hay, &[
                "agua", "riacho", "stream", "creek", "cachoeira", "corrego", "waterfall", "brook",
            ]),
            "mar" => creative::matches_keywords(&hay, OCEAN_WORDS),
            _ => false,
        };
        if hit {
            return true;
        }
    }
    false
}

pub(crate) fn pick_ranked_clips(
    pool: &[CatalogEntry],
    used: &HashSet<String>,
    excluded: &[String],
    max_count: usize,
    rng: &mut ChaCha8Rng,
    recent_usage: &HashMap<String, u32>,
) -> Vec<CatalogEntry> {
    let mut eligible: Vec<CatalogEntry> = pool
        .iter()
        .filter(|c| !used.contains(&c.clip_id) && !entry_matches_exclusion(c, excluded))
        .cloned()
        .collect();
    // Com áudios escolhidos o acervo é pequeno: repetir aqui poria o mesmo som em duas faixas.
    if eligible.is_empty() && !catalog::is_limited() {
        eligible = pool
            .iter()
            .filter(|c| !entry_matches_exclusion(c, excluded))
            .cloned()
            .collect();
    }
    let reuse = |clip: &CatalogEntry| recent_usage.get(&clip.clip_id).copied().unwrap_or(0);
    eligible.sort_by(|a, b| {
        reuse(a).cmp(&reuse(b))
            .then_with(|| b.loop_suitability.total_cmp(&a.loop_suitability))
            .then_with(|| b.duration_sec.total_cmp(&a.duration_sec))
    });
    if let Some(first) = eligible.first() {
        let least_used = reuse(first);
        let count = eligible.iter().take(6).take_while(|clip| reuse(clip) == least_used).count();
        let first_idx = rng.gen_range(0..count);
        eligible.swap(0, first_idx);
    }
    eligible.into_iter().take(max_count).collect()
}

fn loop_window(
    analysis: Option<&ClipDetailedAnalysis>,
    duration: f64,
    act: usize,
    acts: usize,
    stable: bool,
    variety: f64,
    shift: f64,
    rng: &mut ChaCha8Rng,
) -> [f64; 2] {
    if duration <= 16.0 { return [0.0, duration]; }
    let position = (act as f64 + rng.gen_range(0.33..0.67)) / acts.max(1) as f64;
    let width = if stable { rng.gen_range(1.1..1.9) } else { rng.gen_range(0.75..1.45) };
    let desired = (duration * width * (1.24 - 0.48 * variety) / acts.max(1) as f64)
        .clamp(8.0, duration);
    let anchor = (position * duration + shift).min(duration);
    let zones = analysis.into_iter().flat_map(|clip| &clip.clean_zones)
        .map(|zone| [zone[0].clamp(0.0, duration), zone[1].clamp(0.0, duration)])
        .filter(|zone| zone[1] - zone[0] >= 8.0);
    let distance = |zone: &[f64; 2]| {
        (anchor - anchor.clamp(zone[0], zone[1])).abs()
            + (desired - (zone[1] - zone[0])).max(0.0) * 0.35
    };
    let scope = zones.min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or([0.0, duration]);
    let length = desired.min(scope[1] - scope[0]);
    let start = (anchor - length * 0.5).clamp(scope[0], (scope[1] - length).max(scope[0]));
    [start, start + length]
}

/// Gravação de até este tamanho vira camada contínua por remontagem (`TextureWeave`).
const WEAVE_MAX_SEC: f64 = 600.0;

/// O que a narrativa pede de um ato para uma camada contínua (etapa 3).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ActTarget {
    /// 0 = o ato mais calmo da camada, 1 = o mais cheio.
    pub energy: f64,
    /// 0 = longe/abafado, 1 = perto/brilhante; `None` quando a cena não diz.
    pub bright: Option<f64>,
}

impl ActTarget {
    /// Largura do estéreo do ato: calmo/distante mais estreito, cheio um pouco mais largo.
    pub(crate) fn stereo_width(self) -> f64 {
        let near = self.bright.unwrap_or(0.5);
        (0.84 + 0.22 * self.energy + 0.1 * (near - 0.5)).clamp(0.78, 1.12)
    }
}

/// Energias 0..1 dos atos a partir de uma curva em dB (o mais baixo vira 0, o mais alto 1).
/// Curva quase plana fica no meio: aí quem separa os atos é a recusa de repetir o trecho.
pub(crate) fn act_energies(levels_db: &[f64]) -> Vec<f64> {
    let lo = levels_db.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = levels_db.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    levels_db.iter().map(|db| if hi - lo < 0.5 { 0.5 } else { (db - lo) / (hi - lo) }).collect()
}

/// Trecho "casa" de um ato (etapa 3): a janela de 30–60 s da gravação cujo caráter
/// (nível + gotas fortes, e brilho quando a cena fala de perto/longe) mais combina com o
/// ato, evitando trechos que outros atos da mesma camada já usam. Determinístico.
pub(crate) fn home_window(
    analysis: Option<&ClipDetailedAnalysis>,
    duration: f64,
    target: ActTarget,
    taken: &[[f64; 2]],
) -> Option<[f64; 2]> {
    let sections = &analysis?.sections;
    let width = (duration * 0.3).clamp(20.0, 60.0);
    if duration < width / 0.6 || sections.len() < 20 {
        return None;
    }
    let blocks = (width / 2.0).round() as usize;
    let zones: Vec<[f64; 2]> = analysis.into_iter().flat_map(|a| a.clean_zones.iter().copied())
        .filter(|z| z[1] - z[0] >= width).collect();
    let edge = (duration * 0.04).clamp(0.5, 2.0);
    struct Cand { at: [f64; 2], level: f64, active: f64, bright: f64 }
    let cands: Vec<Cand> = sections.windows(blocks).filter_map(|w| {
        let at = [w[0].start, w[blocks - 1].end];
        let inside = zones.is_empty() || zones.iter().any(|z| at[0] >= z[0] && at[1] <= z[1]);
        let quiet = w.iter().any(|x| x.level_db < -52.0);
        (inside && !quiet && at[0] >= edge && at[1] <= duration - edge).then(|| Cand {
            at,
            level: w.iter().map(|x| x.level_db).sum::<f64>() / blocks as f64,
            active: w.iter().map(|x| x.activity).sum::<f64>() / blocks as f64,
            bright: w.iter().map(|x| x.bright_db).sum::<f64>() / blocks as f64,
        })
    }).collect();
    if cands.len() < 2 {
        return None;
    }
    let rank = |value: &dyn Fn(&Cand) -> f64, x: f64| {
        cands.iter().filter(|c| value(c) < x).count() as f64 / (cands.len() - 1) as f64
    };
    cands.iter().map(|c| {
        let energy = 0.6 * rank(&|c| c.level, c.level) + 0.4 * rank(&|c| c.active, c.active);
        let mut cost = (energy - target.energy).abs();
        if let Some(near) = target.bright {
            cost += 0.35 * (rank(&|c| c.bright, c.bright) - near).abs();
        }
        let shared = taken.iter().map(|t| (c.at[1].min(t[1]) - c.at[0].max(t[0])).max(0.0)).sum::<f64>();
        cost += 1.5 * shared / width;
        (cost, c.at)
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at)| at)
}


/// Como uma camada contínua toca a gravação num ato: (trecho, modo, tamanho dos pedaços,
/// trecho casa). Gravação curta (até 10 min) é remontada inteira com pedaços sorteados,
/// a maior parte vinda do trecho casa do ato (etapa 3), porque o loop dela o ouvido
/// aprende; com trovão os pedaços são longos para não cortar o ronco no meio. Gravação
/// longa segue a janela longa do ato em loop, como antes.
pub(crate) fn continuous_source(
    clip: &CatalogEntry,
    analysis: Option<&ClipDetailedAnalysis>,
    act: usize,
    acts: usize,
    target: ActTarget,
    taken: &mut Vec<[f64; 2]>,
    rng: &mut ChaCha8Rng,
) -> ([f64; 2], RemixMode, Option<[f64; 2]>, Option<[f64; 2]>) {
    let duration = clip.duration_sec;
    if duration > WEAVE_MAX_SEC {
        return (loop_window(analysis, duration, act, acts, true, 0.45, 0.0, rng), RemixMode::SourceLoop, None, None);
    }
    let words = util::normalize_text(&format!("{} {}", clip.category, clip.filename));
    let thunder = ["trov", "thunder", "storm", "tempest"].iter().any(|word| words.contains(word));
    // Faixa aceita pelo EDL: [1..180] s (trovão longo passava de 180 e quebrava a composição).
    if thunder {
        let lo = (duration * 0.3).clamp(1.0, 8.0);
        return ([0.0, duration], RemixMode::TextureWeave, Some([lo, (duration * 0.45).clamp(10.0, 180.0).max(lo)]), None);
    }
    let home = home_window(analysis, duration, target, taken);
    taken.extend(home);
    // Ato calmo: pedaços longos, a chuva "respira"; ato cheio: pedaços curtos, mais movimento.
    let pieces = home.and_then(|_| match target.energy {
        e if e < 0.35 => Some([4.0, 9.0]),
        e if e > 0.65 => Some([2.5, 6.0]),
        _ => None,
    });
    ([0.0, duration], RemixMode::TextureWeave, pieces, home)
}

fn clamp_sub_slice_range(src_span: f64) -> Option<[f64; 2]> {
    if src_span >= 65.0 {
        Some([22.0, 62.0])
    } else if src_span >= 45.0 {
        Some([22.0, (src_span * 0.85).clamp(24.0, 62.0)])
    } else if src_span >= 18.0 {
        let lo = (src_span * 0.35).clamp(5.0, 14.0);
        let hi = (src_span * 0.78).clamp(lo + 2.0, src_span);
        Some([lo, hi])
    } else {
        None
    }
}

fn build_transparent_dsp(
    plan: &ScenePlan,
    profile: &SensationProfile,
    clip_ana: Option<&ClipDetailedAnalysis>,
    primary_ana: Option<&ClipDetailedAnalysis>,
    is_secondary_or_bg: bool,
    is_wind: bool,
    is_thunder: bool,
) -> DspChain {
    let allow_occlusion = plan.environment_mode != "outdoor"
        && plan.suggested_occlusion_pct > 0.0
        && !plan.excluded_elements.iter().any(|e| e == "abafar");
    let occ_pct = if allow_occlusion {
        plan.suggested_occlusion_pct
    } else {
        0.0
    };
    let has_clicks = clip_ana.map(|a| a.has_clicks).unwrap_or(false);

    // Adaptive Spectral Unmasking: só atua se a análise multibanda detectar presença/ar excessivos
    let mut de_harsh_band_hz = None;
    let mut de_harsh_cut_db = None;
    let mut anti_hiss_air_shelf_db = None;
    let mut eq_enabled = false;

    if is_secondary_or_bg && !is_thunder {
        if let (Some(sec), Some(prim)) = (clip_ana, primary_ana) {
            if sec.band_presence_db > -9.5 && prim.band_presence_db > -11.0 {
                de_harsh_band_hz = Some(3600.0);
                de_harsh_cut_db = Some(-1.6);
                eq_enabled = true;
            }
        }
    }
    if let Some(ana) = clip_ana {
        if ana.band_air_db > HISS_AIR_DB && !is_thunder {
            anti_hiss_air_shelf_db = Some(-1.8);
            eq_enabled = true;
        }
    }

    if is_thunder {
        return DspChain {
            highpass_hz: Some(22.0),
            lowpass_hz: Some(if profile.id == "dormir_profundo" { 1800.0 } else { 2600.0 }),
            anti_hiss_air_shelf_db: None,
            downward_expander_enabled: Some(true),
            eq_enabled: Some(false),
            occlusion_enabled: Some(allow_occlusion),
            window_occlusion_pct: Some(occ_pct),
            reverb_enabled: Some(true),
            reverb_mix: Some((profile.reverb_mix + 0.12).clamp(0.18, 0.42)),
            reverb_room_size: Some(0.76),
            reverb_damping: Some(0.46),
            reverb_pre_delay_ms: Some(26.0),
            stereo_enabled: Some(false),
            warmth_enabled: Some(false),
            autopan_enabled: Some(false),
            de_clicker_enabled: Some(has_clicks),
            bypass_all: Some(false),
            ..Default::default()
        };
    }

    if is_wind {
        return DspChain {
            highpass_hz: Some(55.0),
            lowpass_hz: None,
            anti_hiss_air_shelf_db,
            de_harsh_band_hz,
            de_harsh_cut_db,
            eq_enabled: Some(eq_enabled),
            occlusion_enabled: Some(allow_occlusion),
            window_occlusion_pct: Some(occ_pct),
            reverb_enabled: Some(profile.reverb_mix > 0.02),
            reverb_mix: Some((profile.reverb_mix + 0.04).min(0.32)),
            reverb_room_size: Some(profile.reverb_room_size.max(0.58)),
            reverb_damping: Some(profile.reverb_damping),
            reverb_pre_delay_ms: Some(22.0),
            stereo_enabled: Some(false),
            warmth_enabled: Some(false),
            autopan_enabled: Some(true),
            wind_autopan_hz: Some(0.06),
            wind_autopan_depth: Some(0.55),
            de_clicker_enabled: Some(has_clicks),
            bypass_all: Some(false),
            ..Default::default()
        };
    }

    DspChain {
        highpass_hz: Some(28.0),
        lowpass_hz: None,
        anti_hiss_air_shelf_db,
        de_harsh_band_hz,
        de_harsh_cut_db,
        eq_enabled: Some(eq_enabled),
        occlusion_enabled: Some(allow_occlusion),
        window_occlusion_pct: Some(occ_pct),
        reverb_enabled: Some(profile.reverb_mix > 0.02),
        reverb_mix: Some(profile.reverb_mix),
        reverb_room_size: Some(profile.reverb_room_size),
        reverb_damping: Some(profile.reverb_damping),
        reverb_pre_delay_ms: Some(18.0),
        stereo_enabled: Some(false),
        warmth_enabled: Some(false),
        autopan_enabled: Some(false),
        de_clicker_enabled: Some(has_clicks),
        bypass_all: Some(false),
        ..Default::default()
    }
}

fn build_act_segments(
    prefix: &str,
    clips: &[CatalogEntry],
    analyses: &HashMap<String, ClipDetailedAnalysis>,
    total_dur: f64,
    tl_start: f64,
    tl_end: f64,
    profile: &SensationProfile,
    shift: f64,
    seed_base: u64,
    variety: f64,
    rng: &mut ChaCha8Rng,
) -> Vec<Segment> {
    let span = (tl_end - tl_start).max(1.0);
    let act_count = profile.act_fractions.len().max(1);
    let mut segs = Vec::new();
    // Cada ato toca uma gravação da faixa. Com uma gravação só (o padrão), todos os atos
    // a compartilham e cada um escolhe a sua janela. Com parceiras (camada base abaixo da
    // meta de material distinto), os atos são repartidos em blocos contíguos entre elas, e
    // cada gravação divide o próprio comprimento só entre os atos que ocupa.
    let assign = act_owners(clips, act_count);
    let energies = act_energies(&profile.act_gain_offsets_db);
    let mut taken: HashMap<String, Vec<[f64; 2]>> = HashMap::new();
    let reference_lufs = Some(clips[0].integrated_lufs);
    let (seam_offset, crossfade_ms) = match prefix {
        "base" => (0.0, 4000),
        "body" => (6.0, 3500),
        "fill" => (12.0, 4500),
        "heavy" => (-6.0, 3500),
        "nature" => (18.0, 4000),
        "wind" => (24.0, 4000),
        _ => (0.0, 4000),
    };
    let mut cursor = tl_start;
    let mut nominal_end = tl_start;
    let seam_offset = seam_offset * (span / 600.0).min(1.0);
    for (act_idx, &frac) in profile.act_fractions.iter().enumerate() {
        nominal_end += span * frac;
        let next_end = if act_idx + 1 == act_count {
            tl_end
        } else {
            (nominal_end + seam_offset).clamp(cursor, tl_end)
        };
        if next_end - cursor < 4.0 && !segs.is_empty() {
            if let Some(last) = segs.last_mut() {
                let l: &mut Segment = last;
                l.timeline_end_sec = tl_end;
            }
            break;
        }

        let clip_idx = assign.get(act_idx).copied().unwrap_or(0).min(clips.len() - 1);
        let clip = &clips[clip_idx];
        let local_acts = assign.iter().filter(|&&idx| idx == clip_idx).count();
        let local_act = assign[..act_idx.min(assign.len())].iter().filter(|&&idx| idx == clip_idx).count();
        // Gravação curta: remontagem da gravação inteira em vez de loop. Longa: a janela
        // longa do ato em loop, como sempre.
        let target = ActTarget { energy: energies.get(act_idx).copied().unwrap_or(0.5), bright: None };
        let ([s0, s1], mode, pieces, home) = if clip.duration_sec > WEAVE_MAX_SEC {
            (loop_window(
                analyses.get(&clip.clip_id), clip.duration_sec, local_act, local_acts,
                profile.id == "dormir_profundo" || profile.id == "meditar", variety, shift, rng,
            ), RemixMode::SourceLoop, None, None)
        } else {
            let taken = taken.entry(clip.clip_id.clone()).or_default();
            continuous_source(clip, analyses.get(&clip.clip_id), local_act, local_acts, target, taken, rng)
        };

        // Curva fisiológica assimétrica: dormir_profundo recebe indução nos primeiros ~30–45 min no Ato 1
        let act_gain = profile.act_gain_offsets_db[act_idx];
        let mut pts = Vec::new();
        if profile.id == "dormir_profundo" && act_idx == 0 {
            let induction_peak = cursor + (next_end - cursor) * 0.25;
            let induction_settle = cursor + (next_end - cursor) * 0.85;
            pts.push(AutomationPoint { time_sec: cursor, gain_db: -0.6, linear: None });
            pts.push(AutomationPoint { time_sec: induction_peak, gain_db: 0.4, linear: None });
            pts.push(AutomationPoint { time_sec: induction_settle, gain_db: -1.4, linear: None });
            pts.push(AutomationPoint { time_sec: next_end, gain_db: act_gain, linear: None });
        } else {
            let mid = 0.5 * (cursor + next_end);
            let prev_g = if act_idx == 0 { -0.5 } else { profile.act_gain_offsets_db[act_idx - 1] };
            pts.push(AutomationPoint { time_sec: cursor, gain_db: prev_g, linear: None });
            pts.push(AutomationPoint { time_sec: mid, gain_db: act_gain, linear: None });
            let end_g = if act_idx + 1 == act_count {
                (act_gain - 1.2).max(-6.0)
            } else {
                0.5 * (act_gain + profile.act_gain_offsets_db[act_idx + 1])
            };
            pts.push(AutomationPoint { time_sec: next_end, gain_db: end_g, linear: None });
        }
        // Uma gravação parceira entra no mesmo nível da principal.
        if clip_idx > 0 {
            pts = match_clip_loudness(pts, clip, reference_lufs);
        }

        let _ = total_dur;
        segs.push(Segment {
            playback_trim: None,
            segment_id: format!("seg_{}_{:02}", prefix, act_idx + 1),
            source_clip_id: clip.clip_id.clone(),
            source_start_sec: s0,
            source_end_sec: s1,
            timeline_start_sec: cursor,
            timeline_end_sec: next_end,
            remix_mode: mode,
            sub_slice_range_sec: pieces,
            crossfade_ms,
            transition_in_crossfade_ms: Some(match prefix {
                "body" => 600_000,
                "fill" | "nature" => 300_000,
                "heavy" | "wind" => 900_000,
                _ => 900_000,
            }),
            crossfade_curve: Some(CrossfadeCurve::EqualPower),
            zero_crossing_snap_ms: Some(12),
            segment_seed: Some(seed_base.wrapping_add(rng.gen::<u32>() as u64 + act_idx as u64 + 1)),
            slack_variation_pct: Some(if profile.id == "foco" { 35.0 } else { 62.0 }),
            micro_pitch_cents_range: None, // pitch estritamente neutro por padrão!
            micro_gain_db_range: Some(if profile.id == "foco" { [-0.4, 0.4] } else { [-0.8, 0.8] }),
            perlin_intensity_mod: Some(true),
            automation_points: Some(pts),
            edit: None, home_window_sec: home,
            stereo_width: home.map(|_| target.stereo_width()),
        });
        cursor = next_end;
    }
    for i in 1..segs.len() {
        if let Some(join) = crate::remix::segment_join(&segs[i - 1], &segs[i]).filter(|join| join.end - join.start <= 6.001) {
            segs[i - 1].timeline_end_sec = join.end;
        }
    }
    segs
}

/// Meta da camada base: minutos de gravação distinta por hora de vídeo. Abaixo dela,
/// a gravação principal ganha parceiras da mesma perspectiva (6.11.4+).
pub(crate) const BASE_DISTINCT_MIN_PER_HOUR: f64 = 4.0;

/// Segundos que um ato consegue tirar de uma gravação: a maior zona limpa contínua
/// (a janela de loop não atravessa pausas), ou o arquivo inteiro sem análise.
fn usable_seconds(clip: &CatalogEntry) -> f64 {
    let longest = clip.clean_zones.iter().flatten()
        .map(|zone| (zone[1].min(clip.duration_sec) - zone[0].max(0.0)).max(0.0))
        .fold(0.0f64, f64::max);
    if longest >= 8.0 { longest } else { clip.duration_sec }
}

const CANVAS_SURFACE: &[&str] = &["barraca", "barracas", "tent", "tent2", "tents", "lona", "lonas", "tarp", "canvas", "umbrella"];
const GLASS_SURFACE: &[&str] = &["janela", "janelas", "window", "windows", "glass", "vidro", "vidros", "windowpane"];
const VEHICLE_SURFACE: &[&str] = &["car", "cars", "carro", "carros", "automovel", "veiculo", "vehicle", "driving", "traffic", "highway", "windshield", "windscreen"];

/// Gravação de uma superfície (lona, vidro, carro) que a cena não menciona.
pub(crate) fn surface_not_in_scene(clip: &CatalogEntry, scene_norm: &str) -> bool {
    let name = util::normalize_text(&format!("{} {}", clip.category, clip.filename));
    // A pasta "janela" do acervo guarda gravações variadas; o vidro só conta pelo nome do arquivo.
    let file = util::normalize_text(&clip.filename);
    [(CANVAS_SURFACE, &name), (GLASS_SURFACE, &file), (VEHICLE_SURFACE, &name)].iter().any(|(words, text)| {
        creative::matches_keywords(text, words) && !creative::matches_keywords(scene_norm, words)
    })
}

/// Dono de cada ato, em blocos contíguos na ordem das gravações. Com menos gravações
/// que atos, os atos extras vão para quem tem mais material utilizável, para que a
/// gravação mais curta não seja repetida por horas.
pub(crate) fn act_owners(clips: &[CatalogEntry], acts: usize) -> Vec<usize> {
    let acts = acts.max(1);
    if clips.len() <= 1 {
        return vec![0; acts];
    }
    if clips.len() >= acts {
        return (0..acts).map(|act| act * clips.len() / acts).collect();
    }
    let mut counts = vec![1usize; clips.len()];
    for _ in clips.len()..acts {
        let best = (0..clips.len())
            .max_by(|&a, &b| {
                (usable_seconds(&clips[a]) / counts[a] as f64)
                    .total_cmp(&(usable_seconds(&clips[b]) / counts[b] as f64))
                    .then(b.cmp(&a))
            })
            .unwrap_or(0);
        counts[best] += 1;
    }
    counts.iter().enumerate().flat_map(|(idx, &n)| std::iter::repeat_n(idx, n)).collect()
}

/// Escolhe gravações parceiras para a camada base quando a principal sozinha não
/// alcança `needed_sec` de material distinto. Só aceita a mesma pasta (perspectiva),
/// timbre próximo (centroide espectral entre 0,7× e 1,43×) e conteúdo inédito no
/// projeto (o hash descarta cópias do mesmo arquivo em outras pastas).
#[allow(clippy::too_many_arguments)]
fn base_partner_chain(
    primary: &CatalogEntry,
    candidates: &[CatalogEntry],
    used: &HashSet<String>,
    excluded: &[String],
    hashes: &HashMap<String, String>,
    needed_sec: f64,
    min_recordings: usize,
    max_partners: usize,
    recent_usage: &HashMap<String, u32>,
    accept: impl Fn(&CatalogEntry) -> bool,
) -> Vec<CatalogEntry> {
    let mut have = usable_seconds(primary);
    if have >= needed_sec && min_recordings <= 1 || max_partners == 0 {
        return Vec::new();
    }
    let hash_of = |clip: &CatalogEntry| hashes.get(&clip.clip_id).cloned().unwrap_or_else(|| clip.clip_id.clone());
    let mut seen: HashSet<String> = used.iter().filter_map(|id| hashes.get(id).cloned()).collect();
    seen.insert(hash_of(primary));
    // O mesmo som em mp3 e wav tem hashes diferentes: vale também o nome.
    let mut sounds = HashSet::from([util::sound_key(&primary.filename)]);
    let centroid = primary.spectral_centroid_hz;
    let timbre_gap = |clip: &CatalogEntry| {
        if centroid > 1.0 && clip.spectral_centroid_hz > 1.0 {
            (clip.spectral_centroid_hz / centroid).ln().abs()
        } else {
            0.0
        }
    };
    let mut pool: Vec<&CatalogEntry> = candidates
        .iter()
        .filter(|clip| {
            clip.clip_id != primary.clip_id
                && !used.contains(&clip.clip_id)
                && rain_folder(clip, primary)
                && clip.duration_sec >= 60.0
                && timbre_gap(clip) <= 0.36
                && !entry_matches_exclusion(clip, excluded)
                && accept(clip)
        })
        .collect();
    // Prefere timbre parecido, gravações longas e as menos usadas nos vídeos anteriores.
    let score = |clip: &CatalogEntry| {
        usable_seconds(clip).min(1800.0) / 60.0
            - 40.0 * timbre_gap(clip)
            - 3.0 * recent_usage.get(&clip.clip_id).copied().unwrap_or(0) as f64
    };
    // A mesma pasta (mesma sessão de gravação, em geral) vem antes de qualquer outra.
    let same = |clip: &CatalogEntry| clip.category.eq_ignore_ascii_case(&primary.category);
    pool.sort_by(|a, b| same(b).cmp(&same(a)).then(score(b).total_cmp(&score(a))));
    let mut chosen = Vec::new();
    for clip in pool {
        if chosen.len() >= max_partners || have >= needed_sec && chosen.len() + 1 >= min_recordings {
            break;
        }
        if !seen.insert(hash_of(clip)) || !sounds.insert(util::sound_key(&clip.filename)) {
            continue;
        }
        have += usable_seconds(clip);
        chosen.push(clip.clone());
    }
    chosen
}

/// Tira do sorteio da base as gravações que nem com as parceiras chegam a `needed_sec`.
/// Se nenhuma chega, ficam as que passam de 60% da melhor, para ainda haver sorteio.
fn keep_reaching(pool: &mut Vec<CatalogEntry>, reach: &HashMap<String, f64>, needed_sec: f64) {
    let best = reach.values().copied().fold(0.0, f64::max);
    let goal = if best >= needed_sec { needed_sec } else { 0.6 * best };
    narrative::keep_fitting(pool, |clip| reach.get(&clip.clip_id).is_some_and(|sec| *sec >= goal));
}

/// Pasta aceita para parceira da base: a mesma da principal ou outra pasta de chuva sem
/// trovão (6.11.26). O assunto, a perspectiva e o timbre continuam filtrados à parte.
fn rain_folder(clip: &CatalogEntry, primary: &CatalogEntry) -> bool {
    if clip.category.eq_ignore_ascii_case(&primary.category) {
        return true;
    }
    let folder = util::normalize_text(&clip.category);
    // "chuva com lareira", "chuva com o mar": a pasta traz outro elemento que o nome do arquivo pode não citar.
    folder.contains("chuva") && !folder.contains("trovo") && !folder.contains(" com ")
}

/// Teto de gravações da base (principal + parceiras): até 3 por ato, sem blocos menores
/// que 20 min (10 min em vídeos de até 1 h). Acima do número de atos, os atos são repartidos (`split_acts`).
pub(crate) fn base_clip_cap(acts: usize, total_dur: f64) -> usize {
    (acts * 3).min((total_dur / if total_dur <= 3600.0 { 600.0 } else { 1200.0 }) as usize).max(acts).max(1)
}

/// Reparte os atos para caber `clips` gravações, uma por bloco. Os blocos extras vão para
/// os atos mais longos; o ganho de cada bloco é o do ato, então a curva só muda nas
/// fronteiras reais. Em Dormir profundo o ato 1 (indução) nunca é repartido.
pub(crate) fn split_acts(profile: &SensationProfile, clips: usize) -> SensationProfile {
    let acts = profile.act_fractions.len();
    if clips <= acts || acts == 0 {
        return profile.clone();
    }
    let keep_first = profile.id == "dormir_profundo";
    let mut parts = vec![1usize; acts];
    for _ in acts..clips {
        let best = (0..acts)
            .filter(|&act| !(keep_first && act == 0))
            .max_by(|&a, &b| (profile.act_fractions[a] / parts[a] as f64).total_cmp(&(profile.act_fractions[b] / parts[b] as f64)));
        match best { Some(act) => parts[act] += 1, None => break }
    }
    let mut out = profile.clone();
    out.act_fractions = Vec::new();
    out.act_gain_offsets_db = Vec::new();
    out.act_labels = Vec::new();
    for act in 0..acts {
        for _ in 0..parts[act] {
            out.act_fractions.push(profile.act_fractions[act] / parts[act] as f64);
            out.act_gain_offsets_db.push(profile.act_gain_offsets_db[act]);
            out.act_labels.push(profile.act_labels.get(act).cloned().unwrap_or_default());
        }
    }
    out
}

/// Minutos de gravação distinta que uma faixa usa: une as janelas de origem de cada
/// gravação, sem contar duas vezes o mesmo trecho.
pub fn distinct_source_minutes(track: &Track) -> f64 {
    let mut by_clip: HashMap<&str, Vec<[f64; 2]>> = HashMap::new();
    for segment in &track.segments {
        by_clip.entry(segment.source_clip_id.as_str()).or_default()
            .push([segment.source_start_sec.min(segment.source_end_sec), segment.source_end_sec.max(segment.source_start_sec)]);
    }
    let mut total = 0.0;
    for windows in by_clip.values_mut() {
        windows.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut current: Option<[f64; 2]> = None;
        for window in windows.iter() {
            match current.as_mut() {
                Some(open) if window[0] <= open[1] => open[1] = open[1].max(window[1]),
                _ => {
                    if let Some(done) = current.take() { total += done[1] - done[0]; }
                    current = Some(*window);
                }
            }
        }
        if let Some(done) = current { total += done[1] - done[0]; }
    }
    total / 60.0
}

/// Soma a compensação de volume do clipe (referência - loudness do clipe, ±12 dB) à automação.
pub(crate) fn match_clip_loudness(
    mut pts: Vec<AutomationPoint>,
    clip: &CatalogEntry,
    ref_lufs: Option<f64>,
) -> Vec<AutomationPoint> {
    let l = clip.integrated_lufs;
    if let Some(r) = ref_lufs {
        if l.is_finite() && l > -70.0 && l < 0.0 {
            let off = (r - l).clamp(-12.0, 12.0);
            for p in &mut pts {
                p.gain_db += off;
            }
        }
    }
    pts
}

/// Orquestrador nativo da Equipe Multiagente v3.0.0:
/// Diretor (ScenePlan + SensationProfile) -> Curador (exclusões + multi-clipe + análise full-clip)
/// -> Camadas Transparentes -> Proxies SSD -> Remix Voss 1/f -> Auditor QA.
pub fn run_builtin_sound_design_team<F>(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    on_update: F,
) -> Result<ProjectState>
where
    F: Fn(),
{
    compose(paths, roots, bundle, &on_update, &load_rejected(bundle))
}

/// Máximo de "takes" que o Auditor de Originalidade pode pedir ao Diretor.
const MAX_ORIGINALITY_RETAKES: u32 = 5;

/// Troca a seed do projeto e descarta a direção de IA anterior (ela valia para a seed antiga).
pub fn reseed_project(bundle: &Path) -> Result<u64> {
    let mf = bundle.join("manifest.json");
    let mut info: ProjectInfo = serde_json::from_str(&std::fs::read_to_string(&mf)?)?;
    let mut rng = rand::thread_rng();
    let mut next: u64 = rng.gen_range(1..=u32::MAX as u64);
    if next == info.uniqueness_seed {
        next = next.wrapping_add(7919).max(1);
    }
    info.uniqueness_seed = next;
    util::atomic_write(&mf, serde_json::to_string_pretty(&info)?.as_bytes())?;
    let _ = std::fs::remove_file(bundle.join(creative::AI_BRIEF_FILE));
    Ok(next)
}

/// Roda a equipe inteira sem trocar a seed (usada depois que uma IA gravou a direção).
pub fn run_team<F>(paths: &AppPaths, roots: &[String], bundle: &Path, on_update: F) -> Result<ProjectState>
where
    F: Fn(),
{
    run_team_avoiding(paths, roots, bundle, &[], on_update)
}

/// `run_team` deixando as gravações de `avoid` para o fim da fila de escolha.
pub fn run_team_avoiding<F>(paths: &AppPaths, roots: &[String], bundle: &Path, avoid: &[String], on_update: F) -> Result<ProjectState>
where
    F: Fn(),
{
    // Uma recusa anterior deste projeto continua valendo: não recomeça pelas mesmas gravações.
    let mut avoid = avoid.to_vec();
    avoid.extend(load_rejected(bundle));
    compose(paths, roots, bundle, &on_update, &avoid)
}

/// Os áudios que a pessoa escolheu para este projeto (`None`: o acervo inteiro).
fn chosen_ids(paths: &AppPaths, roots: &[String], bundle: &Path) -> Result<Option<HashSet<String>>> {
    designer::load(bundle)?.map_or(Ok(None), |plan| plan.priorities.chosen_ids(paths, roots))
}

fn compose<F: Fn()>(paths: &AppPaths, roots: &[String], bundle: &Path, on_update: &F, avoid: &[String]) -> Result<ProjectState> {
    let job = crate::composition::Worker::enter(bundle)?;
    let chosen = chosen_ids(paths, roots, bundle)?;
    // Quem escolheu os áudios quer todos eles, mesmo os já reprovados por repetição.
    let avoid = if chosen.is_some() { &[] } else { avoid };
    job.run(|| crate::director_cache::during(&paths.cache_dir, || catalog::limited(chosen, || run_team_attempt(paths, roots, bundle, on_update, 0, avoid))))
}

/// Gravações que reprovaram todas as tentativas deste projeto. Sai quando ele é composto.
const REJECTED_FILE: &str = "rejected-clips.json";

fn load_rejected(bundle: &Path) -> Vec<String> {
    std::fs::read(bundle.join(REJECTED_FILE)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

/// Áudios escolhidos que ainda não tocam: sem as cópias dos que já tocam e sem o que a cena recusa.
fn unused_chosen(paths: &AppPaths, edl: &Edl, excluded: &[String]) -> Result<Vec<CatalogEntry>> {
    let playing: HashSet<&str> = edl.tracks.iter().flat_map(|track| &track.segments).map(|segment| segment.source_clip_id.as_str()).collect();
    let all = catalog::all_entries(&paths.catalog_db, None)?;
    let mut sounds: HashSet<String> = all.iter().filter(|clip| playing.contains(clip.clip_id.as_str())).map(|clip| util::sound_key(&clip.filename)).collect();
    Ok(all.into_iter().filter(|clip| !entry_matches_exclusion(clip, excluded) && sounds.insert(util::sound_key(&clip.filename))).collect())
}

/// Os IDs dados e as outras cópias dos mesmos sons (mp3 e wav, ou em duas pastas).
fn with_copies(all: &[CatalogEntry], ids: &HashSet<String>) -> HashSet<String> {
    let sounds: HashSet<String> = all.iter().filter(|clip| ids.contains(&clip.clip_id)).map(|clip| util::sound_key(&clip.filename)).collect();
    ids.iter().cloned().chain(all.iter().filter(|clip| sounds.contains(&util::sound_key(&clip.filename))).map(|clip| clip.clip_id.clone())).collect()
}

/// Gera uma variação inédita: troca a seed do projeto e roda a equipe de novo.
pub fn new_variation<F>(paths: &AppPaths, roots: &[String], bundle: &Path, on_update: F) -> Result<ProjectState>
where
    F: Fn(),
{
    reseed_project(bundle)?;
    if bundle.join("edl.json").is_file() {
        let mut info = project_info_at(bundle)?;
        variation::prepare(bundle, &mut info, bundle, &[bundle.to_path_buf()], true)?;
        util::atomic_write(&bundle.join("manifest.json"), &serde_json::to_vec_pretty(&info)?)?;
    }
    compose(paths, roots, bundle, &on_update, &load_rejected(bundle))
}

fn run_team_attempt<F>(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    on_update: &F,
    variation: u32,
    avoid: &[String],
) -> Result<ProjectState>
where
    F: Fn(),
{
    crate::composition::check()?;
    let info: ProjectInfo =
        serde_json::from_str(&std::fs::read_to_string(bundle.join("manifest.json"))?)?;
    // v4: cada agente tem o próprio gerador derivado da seed (curador, trovões, microeventos...).
    let mut rng = creative::agent_rng(info.uniqueness_seed, "curador", variation);
    let mut thunder_rng = creative::agent_rng(info.uniqueness_seed, "trovoes", variation);
    let total_dur = info.duration_sec as f64;

    let saved_designer = designer::load(bundle)?;
    let mut plan = info.scene_plan.clone().unwrap_or_else(|| {
        analyze_scene_brief(
            info.image_path.as_deref(),
            Some(&info.title),
            info.description.as_deref(),
            info.sensation.as_deref().or(Some(&info.style_preset)),
            info.intensity.as_deref(),
        )
    });
    if saved_designer.is_some() {
        // Revalida as exclusões também ao recompor projetos do Designer já salvos.
        let (_, exclusions) = parse_exclusions_and_inclusions(&util::normalize_text(
            info.description.as_deref().unwrap_or(""),
        ));
        for excluded in exclusions {
            plan.included_elements.retain(|element| element != &excluded);
            if !plan.excluded_elements.contains(&excluded) {
                plan.excluded_elements.push(excluded);
            }
        }
    }
    let sensation = info
        .sensation
        .as_deref()
        .map(normalize_sensation)
        .unwrap_or_else(|| plan.suggested_sensation.clone());
    let intensity = info
        .intensity
        .as_deref()
        .map(normalize_intensity)
        .unwrap_or_else(|| "equilibrada".into());
    let mut profile = build_sensation_profile(&sensation, &intensity);
    let mut digest = crate::memory::channel_history(paths, &info.project_id)?;
    let originality_rules = crate::memory::originality_rules(paths, &digest.channel_id)?;
    crate::memory::enrich(paths,&info.project_id,&mut digest.clip_usage)?;
    digest.apply_channel_cooldown();
    // Gravações que reprovaram os takes anteriores vão para o fim de todas as filas.
    for id in avoid {
        *digest.clip_usage.entry(id.clone()).or_default() += creative::REJECTED_USAGE;
        *digest.clip_weight.entry(id.clone()).or_default() += narrative::REJECTED_WEIGHT;
    }
    let mut history = variation::load(bundle).unwrap_or_default();
    // Cópias da mesma gravação (mp3 e wav) contam como a mesma base.
    let stale: HashSet<String> = if history.bases.is_empty() { HashSet::new() } else {
        let all = catalog::all_entries(&paths.catalog_db, None)?;
        let sounds: HashSet<String> = all.iter().filter(|clip| history.bases.contains(&clip.clip_id)).map(|clip| util::sound_key(&clip.filename)).collect();
        all.into_iter().filter(|clip| sounds.contains(&util::sound_key(&clip.filename))).map(|clip| clip.clip_id).collect()
    };
    let sleep = studio::needs_sleep_safe(Some(&sensation));
    let asked_strength = narrative::asked_strength(&format!("{}. {}", info.title, info.description.as_deref().unwrap_or("")));
    let strength = asked_strength.or(match sensation.as_str() { "tempestade" => Some(true), _ => sleep.then_some(false) });
    let fits_strength = |clip: &CatalogEntry| match strength {
        Some(true) => !narrative::is_light(clip), Some(false) => !narrative::is_heavy(clip), None => true };
    if let Some(acts) = &history.acts {
        profile.act_labels = acts.iter().map(|act| act.name.clone()).collect();
        profile.act_fractions = acts.iter().map(|act| (act.end - act.start) / total_dur).collect();
        profile.act_gain_offsets_db = acts.iter().map(|act| act.gain_db).collect();
    }
    // Uma nova versão já procura outras fontes no primeiro passe.
    // O contador de tentativas do auditor permanece independente.
    let take = variation.saturating_add(info.variation_number.unwrap_or(1).saturating_sub(1).max(u32::from(!stale.is_empty())))
        // Continuar depois de uma recusa já troca as gravações na primeira tentativa.
        .max(u32::from(!avoid.is_empty()));
    let mut designer = saved_designer.map(|saved| saved.resolve(paths, roots, &plan, info.duration_sec,
        &format!("{}\n{}", info.title, info.description.as_deref().unwrap_or("")), &digest, &mut rng, take, &stale)).transpose()?;
    if let Some(plan) = &mut designer { plan.acts = history.acts.take(); }
    let own_arc = designer.is_none() && history.acts.is_some();
    if designer.as_ref().is_some_and(designer::Prepared::has_tent_surface) {
        plan.suggested_occlusion_pct = 0.0;
    }
    // v4 — Diretor Criativo: 16 propostas inéditas, fica a mais distante do histórico.
    let mut brief = creative::choose_brief(
        info.uniqueness_seed,
        variation,
        profile.act_fractions.len(),
        &digest,
        16,
    );
    // v5: "cérebro da criação" externo (Claude, Codex, Gemini ou host MCP), se houver.
    let ai_direction: Option<creative::BriefOverride> = std::fs::read(bundle.join(creative::AI_BRIEF_FILE))
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok());
    if let Some(o) = &ai_direction {
        creative::apply_override(&mut brief, o);
    }
    if !history.vectors.is_empty() {
        brief = creative::choose_novel_brief(brief, &history.vectors, ai_direction.as_ref(), variation::MIN_NOVELTY);
    }
    // Os atos da sensação continuam guiando a curva, mas com tamanhos e ganhos próprios deste vídeo.
    if !own_arc {
        // Exceção fisiológica: em "dormir profundo" o Ato 1 é a indução (30–45 min) e só varia ±8%.
        let lock_first = profile.id == "dormir_profundo" && !profile.act_fractions.is_empty();
        let mut fr: Vec<f64> = profile
            .act_fractions
            .iter()
            .zip(brief.act_jitter.iter().chain(std::iter::repeat(&0.0)))
            .enumerate()
            .map(|(i, (f, j))| {
                if lock_first && i == 0 {
                    f * (1.0 + j.clamp(-0.08, 0.08))
                } else {
                    (f * (1.0 + j)).max(0.02)
                }
            })
            .collect();
        let (fixed, rest_target) = if lock_first { (1usize, 1.0 - fr[0]) } else { (0usize, 1.0) };
        let rest_sum: f64 = fr[fixed..].iter().sum();
        if rest_sum > 0.0 {
            for f in &mut fr[fixed..] {
                *f *= rest_target / rest_sum;
            }
            profile.act_fractions = fr;
        }
        for (g, j) in profile
            .act_gain_offsets_db
            .iter_mut()
            .zip(brief.act_gain_jitter_db.iter())
        {
            *g = (*g + j).clamp(-9.0, 3.0);
        }
    }

    let emit = |role: &str, stage: &str, msg: String, pct: f64| {
        let _ = append_chat(
            bundle,
            &ChatMsg {
                ts: util::now_iso(),
                kind: "agent".into(),
                agent_role: role.into(),
                stage: stage.into(),
                message: msg,
                progress_pct: Some(pct),
                preview_jump_sec: None,
                diff_summary: None,
            },
        );
        on_update();
    };

    crate::composition::check()?;
    emit(
        "revisor",
        "review",
        if variation > 0 {
            format!("Take {}: {}", variation + 1, digest.summary)
        } else {
            digest.summary.clone()
        },
        6.0,
    );

    if let Some(o) = &ai_direction {
        crate::composition::check()?;
        emit(
            "diretor_criativo",
            "ideation",
            format!(
                "Direção decidida por {}: {}",
                if o.autor.trim().is_empty() { "IA" } else { o.autor.trim() },
                if o.notas.trim().is_empty() { "(sem notas)" } else { o.notas.trim() }
            ),
            12.0,
        );
    }

    crate::composition::check()?;
    emit(
        "diretor_criativo",
        "ideation",
        format!(
            "Direção v4 (seed #{}, novidade {:.2}) para \"{}\" ({}h, sensação {}, intensidade {}): {}.",
            info.uniqueness_seed,
            brief.novelty_score,
            info.title,
            (total_dur / 3600.0).round(),
            profile.label,
            intensity,
            plan.acoustic_summary
        ),
        14.0,
    );

    // 2. Curador de Acervo (consulta SQLite honrando inclusões, exclusões e multi-clipe)
    let mut used_ids: HashSet<String> = HashSet::new();
    let norm_brief = without_channel_habits(&util::normalize_text(&format!(
        "{}. {}",
        info.title,
        info.description.as_deref().unwrap_or("")
    )));

    // O curador automático não deve importar uma sirene como parte de uma
    // chuva "heavy rain". As gravações obrigatórias do usuário já foram resolvidas.
    let mut automatic_exclusions = plan.excluded_elements.clone();
    if !creative::matches_keywords(&norm_brief, SIRENS)
        && !automatic_exclusions.iter().any(|item| item == "sirene")
    {
        automatic_exclusions.push("sirene".to_owned());
    }
    let excluded = &automatic_exclusions;
    let surface = narrative::rain_surface(&info.title, info.description.as_deref().unwrap_or(""))
        // Dentro de uma cabana sem janela citada, o que se ouve é o telhado.
        .or_else(|| narrative::surface_in(if plan.environment_mode != "indoor" { "" }
            else if creative::matches_keywords(&norm_brief, &["cabana", "cabin", "chale"]) { "telhado" } else { "janela" }));
    let base_query_root = surface.map_or("chuva fraca rain light drizzle", |surface| surface.query);
    let other_surface = |clip: &CatalogEntry| surface.is_some_and(|wanted| narrative::wrong_surface(wanted, clip)
        // Pastas de mata guardam gravações sem chuva, que não servem de base.
        || matches!(wanted.id, "folhas" | "aberta") && !narrative::names_rain(clip));
    let flavor = ["", " constante steady", " natural ambiente", " suave soft gentle"]
        [(brief.search_flavor as usize) % 4];
    let base_query_owned = format!("{}{}", base_query_root, flavor);
    let base_query = base_query_owned.as_str();

    // A cena inteira (título, narrativa e elementos pedidos). Nenhuma chuva escolhida traz
    // mar, lareira, carro etc. que ela não pede (6.11.27).
    let scene_elements = format!("{} {}", norm_brief, plan.included_elements.join(" "));
    let mut base_pool =
        catalog::search_library(&paths.catalog_db, base_query, &[], Some(18.0), None, 24)?;
    if base_pool.iter().all(|c| entry_matches_exclusion(c, excluded)) {
        base_pool =
            catalog::search_library(&paths.catalog_db, "chuva rain", &[], Some(12.0), None, 24)?;
    }
    if base_pool.iter().all(|c| entry_matches_exclusion(c, excluded)) {
        base_pool = catalog::search_library(&paths.catalog_db, "", &[], Some(10.0), None, 24)?;
    }
    // Entre os escolhidos, um trovão curto não vira a base contínua; uma tempestade longa, só sem outra opção.
    if catalog::is_limited() {
        let rain = |c: &CatalogEntry| narrative::names_rain(c) || !creative::matches_keywords(&narrative::clip_words(c), &["trovao", "trovoada", "thunder", "thunderstorm"]);
        base_pool.retain(|c| rain(c) || c.duration_sec >= 60.0);
        narrative::keep_fitting(&mut base_pool, rain);
    }
    // Reserve material para o corpo e o preenchimento antes de distribuir a variedade entre atos.
    // O acervo inteiro, e não os primeiros da busca: esses se esgotam com o canal cheio de vídeos.
    let library = catalog::all_entries(&paths.catalog_db, None)?;
    let rain_pool: Vec<_> = library.iter().filter(|c| c.duration_sec >= 16.0).cloned()
    .filter(|c| {
        let hay = util::normalize_text(&format!("{} {}", c.category, c.filename));
        !entry_matches_exclusion(c, excluded)
            && designer.as_ref().is_none_or(|plan| plan.allows_automatic_texture(c))
            && creative::matches_keywords(&hay, &["chuva", "rain", "raining", "drizzle"])
            && !narrative::brings_foreign_element(&scene_elements, c)
            && !other_surface(c)
            && (surface.is_some() || !surface_not_in_scene(c, &norm_brief))
            && !creative::matches_keywords(&hay, &["trovao", "trovoada", "thunder", "thunde", "thun", "storm"])
    })
    .collect();
    let perspective: &[&str] = surface.map_or(&[], |surface| surface.files);
    let matches_perspective = |item: &CatalogEntry| {
        let hay = util::normalize_text(&format!("{} {} {}", item.category, item.filename, item.tags.join(" ")));
        creative::matches_keywords(&hay, perspective) && !entry_matches_exclusion(item, excluded) && !other_surface(item)
    };
    if !perspective.is_empty() && base_pool.iter().any(matches_perspective) {
        base_pool.retain(matches_perspective);
    } else if let Some(wanted) = surface.filter(|surface| !surface.files.is_empty()) {
        emit("curador", "curation", format!("O acervo não tem gravação utilizável de chuva em {}. A base usa a chuva mais próxima.", wanted.id), 16.0);
    }
    if base_pool.iter().any(|item| !other_surface(item)) {
        base_pool.retain(|item| !other_surface(item));
    }
    // Sem perspectiva definida, uma gravação de barraca ou de dentro do carro só serve
    // de base se a cena falar dela ("chuva forte" casava com "hard rain falling tent").
    if perspective.is_empty() && base_pool.iter().any(|item| !surface_not_in_scene(item, &norm_brief)) {
        base_pool.retain(|item| !surface_not_in_scene(item, &norm_brief));
    }
    if base_pool.iter().any(|item| !narrative::brings_foreign_element(&scene_elements, item)) {
        base_pool.retain(|item| !narrative::brings_foreign_element(&scene_elements, item));
    }
    narrative::keep_fitting(&mut base_pool, &fits_strength);
    // Reprovadas neste projeto, com as cópias em mp3 e wav: nem principal nem parceira da base.
    let rejected = with_copies(&library, &avoid.iter().cloned().collect());
    let spent = |clip: &CatalogEntry| stale.contains(&clip.clip_id) || rejected.contains(&clip.clip_id);
    if !rejected.is_empty() || base_pool.iter().all(spent) {
        // A busca só trouxe gravação de outra versão ou já reprovada: procura no acervo inteiro.
        let known: HashSet<String> = base_pool.iter().map(|clip| clip.clip_id.clone()).collect();
        base_pool.extend(rain_pool.iter().filter(|clip| !known.contains(&clip.clip_id) && !spent(clip) && fits_strength(clip)
            && (perspective.is_empty() || matches_perspective(clip)) && (!perspective.is_empty() || !surface_not_in_scene(clip, &norm_brief))).cloned());
    }
    narrative::keep_fitting(&mut base_pool, |clip| !spent(clip));
    if asked_strength == Some(false) { narrative::keep_fitting(&mut base_pool, narrative::is_light); }
    let needed_sec = originality_rules.base_needed_sec(total_dur);
    let act_count = designer.as_ref().map_or(profile.act_fractions.len(), |plan| plan.act_count(total_dur));
    let mut candidates = base_pool.clone();
    for clip in catalog::all_entries(&paths.catalog_db, Some(60.0)).unwrap_or_default() {
        if !candidates.iter().any(|known| known.clip_id == clip.clip_id) {
            candidates.push(clip);
        }
    }
    let hashes = {
        let ids: Vec<&str> = candidates.iter().map(|clip| clip.clip_id.as_str())
            .chain(designer.iter().flat_map(|plan| plan.narrative_clip_ids()))
            .collect();
        catalog::content_hashes(&paths.catalog_db, &ids).unwrap_or_default()
    };
    let partner_chain = |primary: &CatalogEntry, used: &HashSet<String>, from_past: bool, needed: f64, taken: usize| base_partner_chain(
        primary,
        &candidates,
        used,
        excluded,
        &hashes,
        needed,
        // Vídeo longo troca de gravação a cada ato, até onde o acervo deixar.
        if total_dur > 3600.0 { originality_rules.base_min_recordings.max(act_count).saturating_sub(taken) } else { 1 },
        // No Designer, os atos vêm do plano da cena, não do modelo da sensação.
        // Base obrigatória do usuário: toca sozinha, sem parceiras.
        if designer.as_ref().is_some_and(designer::Prepared::base_pinned) { 0 } else {
            base_clip_cap(act_count, total_dur).saturating_sub(1 + taken)
        },
        &digest.clip_usage,
        |clip| {
            (perspective.is_empty() || matches_perspective(clip)) && fits_strength(clip) && !rejected.contains(&clip.clip_id) && (from_past || !stale.contains(&clip.clip_id))
                && designer.as_ref().is_none_or(|plan| plan.allows_automatic_texture(clip))
                && narrative::shares_subjects(primary, clip)
                && !narrative::brings_foreign_element(&scene_elements, clip)
        },
    );
    // Uma versão nova muda a gravação principal. As parceiras vêm primeiro das inéditas; as das
    // outras versões só completam o que faltar, para a base não virar um loop curto.
    let partners_of = |primary: &CatalogEntry, used: &HashSet<String>| {
        let mut partners = partner_chain(primary, used, false, needed_sec, 0);
        if !stale.is_empty() {
            let have: f64 = partners.iter().map(usable_seconds).sum();
            let mut used = used.clone();
            used.extend(partners.iter().map(|clip| clip.clip_id.clone()));
            let sounds: HashSet<String> = partners.iter().map(|clip| util::sound_key(&clip.filename)).collect();
            partners.extend(partner_chain(primary, &used, true, needed_sec - have, partners.len())
                .into_iter().filter(|clip| !sounds.contains(&util::sound_key(&clip.filename))));
        }
        partners
    };
    let base_clips = if let Some(clip) = designer.as_ref().and_then(designer::Prepared::close) {
        vec![clip.clone()]
    } else {
        // Uma gravação curta e sem parceiras parecidas se repetiria o vídeo inteiro: só entram no
        // sorteio as que, com as parceiras, chegam à meta. As de takes reprovados ficam de fora.
        let reserved = with_copies(&library, &designer.iter().flat_map(|plan| plan.narrative_clip_ids().map(str::to_owned)).collect());
        narrative::keep_fitting(&mut base_pool, |clip| !reserved.contains(&clip.clip_id));
        let reach: HashMap<String, f64> = base_pool.iter().filter(|clip| !rejected.contains(&clip.clip_id)).map(|clip| {
            let partners = partners_of(clip, &reserved);
            (clip.clip_id.clone(), usable_seconds(clip) + partners.iter().map(usable_seconds).sum::<f64>())
        }).collect();
        keep_reaching(&mut base_pool, &reach, needed_sec);
        pick_ranked_clips(&base_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage)
    };
    if base_clips.is_empty() && catalog::is_limited() {
        anyhow::bail!("Os áudios escolhidos não têm um som contínuo de 10 segundos ou mais para a base. Marque também uma gravação de chuva em \"Áudios do projeto\".");
    }
    if let Some(plan) = designer.as_ref().filter(|_| catalog::is_limited()) {
        used_ids.extend(plan.slot_clip_ids().map(str::to_owned));
    }
    if base_clips.is_empty() {
        return Err(anyhow!(
            "Nenhum áudio compatível encontrado no acervo: falta pelo menos 1 gravação de chuva{} com 10 segundos ou mais. Adicione à pasta do acervo e clique em Reindexar.",
            surface.map_or(String::new(), |surface| format!(" em {}", surface.id))
        ));
    }
    for c in &base_clips {
        used_ids.insert(c.clip_id.clone());
    }
    // As gravações das camadas da narrativa ficam reservadas: a base não as repete.
    if let Some(plan) = &designer {
        used_ids.extend(plan.narrative_clip_ids().map(str::to_owned));
    }
    used_ids = with_copies(&library, &used_ids);
    let explicit_change = norm_brief.split(['.', '\n', ';']).find_map(|line| {
        if (line.contains("mesma faixa") || line.contains("chuva base") || line.contains("chuva principal"))
            && (line.contains("trocar") || line.contains("substituir") || line.contains("troque"))
        {
            parse_time_tokens_sec(line).first().map(|(_, time)| *time)
        } else { None }
    }).filter(|time| *time >= (total_dur * 0.15).max(60.0) && *time < total_dur - 45.0);
    let replacement = explicit_change.filter(|_| designer.as_ref().and_then(designer::Prepared::close).is_none()).and_then(|time| {
        let original = &base_clips[0];
        let compatible: Vec<_> = base_pool.iter().filter(|item| {
            item.category.eq_ignore_ascii_case(&original.category) && !used_ids.contains(&item.clip_id)
        }).cloned().collect();
        pick_ranked_clips(&compatible, &used_ids, excluded, 1, &mut rng, &digest.clip_usage)
            .into_iter().next().map(|clip| (time, clip))
    });
    if let Some((_, clip)) = &replacement { used_ids.insert(clip.clip_id.clone()); }

    // Meta de material distinto: se a gravação principal é curta para a duração do vídeo,
    // acrescenta parceiras da mesma perspectiva, que assumem atos inteiros e entram com o
    // crossfade longo entre atos. Uma troca pedida pelo usuário tem prioridade.
    let mut base_clips = base_clips;
    if replacement.is_none() {
        let partners = partners_of(&base_clips[0], &used_ids);
        if !partners.is_empty() {
            crate::composition::check()?;
            emit(
                "curador",
                "curation",
                format!(
                    "Base com {} gravações da mesma perspectiva para alcançar {:.0} min de material distinto: {}.",
                    partners.len() + 1,
                    needed_sec / 60.0,
                    std::iter::once(&base_clips[0]).chain(partners.iter())
                        .map(|clip| clip.filename.as_str()).collect::<Vec<_>>().join(", ")
                ),
                30.0,
            );
        }
        for clip in &partners {
            used_ids.insert(clip.clip_id.clone());
        }
        base_clips.extend(partners);
    }
    if let Some(plan) = designer.as_mut().filter(|_| catalog::is_limited()) {
        plan.take_as_base(&base_clips[0]);
    }

    used_ids = with_copies(&library, &used_ids);
    let heavy_start = total_dur
        * brief.heavy_start_frac.max(if profile.id == "dormir_profundo" { 0.06 } else { 0.0 });

    // Camada 2: Textura de chuva secundária (só se "chuva_forte" não estiver excluída)
    // Garoa pedida não ganha camada de chuva forte por conta própria.
    let heavy_clips = if !excluded.iter().any(|e| e == "chuva_forte") && asked_strength != Some(false) {
        let h_query = if plan.environment_mode == "indoor" {
            "telhado roof chuva forte heavy"
        } else {
            "chuva forte heavy storm"
        };
        let mut h_pool =
            catalog::search_library(&paths.catalog_db, h_query, &[], Some(15.0), None, 24)?;
        if h_pool.is_empty() {
            h_pool = catalog::search_library(&paths.catalog_db, "chuva rain", &[], Some(15.0), None, 24)?;
        }
        let available = rain_pool.iter().filter(|clip| !used_ids.contains(&clip.clip_id)).count();
        let reserve = if heavy_start > 0.001 { 2 } else { 1 };
        let extra = available.saturating_sub(reserve);
        h_pool.retain(|clip| !used_ids.contains(&clip.clip_id)
            && !narrative::brings_foreign_element(&scene_elements, clip)
            && !other_surface(clip)
            && designer.as_ref().is_none_or(|plan| plan.allows_automatic_texture(clip))
            && (extra > 0 || !rain_pool.iter().any(|c| c.clip_id == clip.clip_id)));
        narrative::keep_fitting(&mut h_pool, &fits_strength);
        let picked = pick_ranked_clips(
            &h_pool, &used_ids, excluded, 1,
            &mut rng, &digest.clip_usage,
        );
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        picked
    } else {
        Vec::new()
    };

    // O fundo contínuo usa gravações independentes; não duplica nenhuma das chuvas já escolhidas.
    let needs_body = heavy_clips.is_empty() || heavy_start > 0.001;
    let used_ids_and_copies = with_copies(&library, &used_ids);
    let mut heard = HashSet::new();
    let mut rain_pool: Vec<_> = rain_pool.into_iter().filter(|c| !used_ids_and_copies.contains(&c.clip_id) && heard.insert(util::sound_key(&c.filename))).collect();
    if asked_strength == Some(false) { rain_pool.retain(&fits_strength); } else { narrative::keep_fitting(&mut rain_pool, &fits_strength); }
    let supporting_rain = pick_ranked_clips(
        &rain_pool, &used_ids, excluded, if needs_body { 2 } else { 1 }, &mut rng, &digest.clip_usage,
    );
    used_ids.extend(supporting_rain.iter().map(|c| c.clip_id.clone()));

    // Camada 3: Natureza / Floresta / Grilos / Lareira / Água / Mar
    let want_fire = plan.included_elements.iter().any(|e| e == "lareira")
        && !excluded.iter().any(|e| e == "lareira");
    let want_water = plan.included_elements.iter().any(|e| e == "agua")
        && !excluded.iter().any(|e| e == "agua");
    let want_ocean = plan.included_elements.iter().any(|e| e == "mar")
        && !excluded.iter().any(|e| e == "mar");
    let allow_forest = !excluded.iter().any(|e| e == "floresta")
        && !excluded.iter().any(|e| e == "grilos");

    let mut nature_clips = Vec::new();
    if want_fire {
        let f_pool = catalog::search_library(&paths.catalog_db, "lareira fire crackling", &[], Some(10.0), None, 16)?;
        let picked = pick_ranked_clips(&f_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage);
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        nature_clips.extend(picked);
    }
    if want_water {
        let w_pool = catalog::search_library(&paths.catalog_db, "agua riacho stream creek", &[], Some(10.0), None, 16)?;
        let picked = pick_ranked_clips(&w_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage);
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        nature_clips.extend(picked);
    } else if want_ocean {
        let m_pool = catalog::search_library(&paths.catalog_db, "mar ocean sea waves ondas", &[], Some(10.0), None, 16)?;
        let picked = pick_ranked_clips(&m_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage);
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        nature_clips.extend(picked);
    } else if allow_forest && plan.included_elements.iter().any(|e| e == "floresta" || e == "grilos") {
        let n_pool = catalog::search_library(&paths.catalog_db, "floresta natureza grilos forest nature", &[], Some(10.0), None, 16)?;
        let picked = pick_ranked_clips(&n_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage);
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        nature_clips.extend(picked);
    }

    // Camada 4: Vento, só quando a cena o cita ou o ouvinte está ao ar livre (nunca se "vento" foi excluído).
    // Dentro de um carro ou de um quarto ele tocava em todo vídeo sem a cena pedir.
    let wants_wind = plan.environment_mode == "outdoor" || profile.id == "tempestade"
        || plan.included_elements.iter().any(|e| e == "vento");
    let wind_clips = if wants_wind && !excluded.iter().any(|e| e == "vento") {
        let w_pool: Vec<CatalogEntry> =
            catalog::search_library(&paths.catalog_db, "vento wind breeze", &[], Some(10.0), None, 24)?
                .into_iter()
                .filter(|c| {
                    let hay = util::normalize_text(&format!("{} {} {}", c.category, c.filename, c.tags.join(" ")));
                    creative::matches_keywords(&hay, WIND_WORDS)
                })
                .collect();
        let picked = pick_ranked_clips(&w_pool, &used_ids, excluded, 1, &mut rng, &digest.clip_usage);
        for c in &picked {
            used_ids.insert(c.clip_id.clone());
        }
        picked
    } else {
        Vec::new()
    };

    // Camada 5: Trovões espaciais. Sensações calmas não os colocam por conta própria, mas o trovão
    // que o título ou a narrativa pede entra, mais raro e mais baixo.
    let asked_thunder = plan.included_elements.iter().any(|e| e == "trovao");
    let thunder_pool = if !excluded.iter().any(|e| e == "trovao") && brief.thunder_density > 0.0
        && (asked_thunder || !profile.suppress_thunder) {
        let mut raw_t = catalog::search_library(
            &paths.catalog_db,
            "trovoada thunder trovoes",
            &[],
            Some(3.0),
            Some(60.0),
            48,
        )?;
        // Rodízio: os menos tocados nos vídeos anteriores primeiro (a ordem da busca desempata).
        raw_t.sort_by_key(|c| digest.clip_usage.get(&c.clip_id).copied().unwrap_or(0));
        // Fora da tempestade, o trovão que ronca longe vem primeiro.
        if profile.id != "tempestade" { raw_t.sort_by_key(|c| !narrative::is_far(c)); }
        raw_t.retain(|c| !entry_matches_exclusion(c, excluded) && !(catalog::is_limited() && used_ids.contains(&c.clip_id)));
        let found = raw_t.len();
        if sleep { raw_t.retain(|c| !narrative::is_close_crack(c)); }
        else if profile.id != "tempestade" { narrative::keep_fitting(&mut raw_t, |c| !narrative::is_close_crack(c)); }
        if sleep && raw_t.is_empty() && found > 0 {
            emit("curador", "curation", "O acervo só tem trovões de estalo, que assustam quem dorme: deixei sem trovão. Adicione gravações de trovão distante (distant, rumble).".into(), 32.0);
        }
        raw_t
    } else {
        Vec::new()
    };

    // Análise completa (full-clip em blocos de 2s, clean_zones e 4 bandas espectrais)
    let analyzed: HashSet<String> = base_clips
        .iter()
        .chain(replacement.iter().map(|(_, clip)| clip)).chain(heavy_clips.iter())
        .chain(supporting_rain.iter())
        .chain(nature_clips.iter())
        .chain(wind_clips.iter())
        .map(|c| c.clip_id.clone())
        .collect();
    let mut analyses = analyze_clips(paths, roots, &analyzed)?;
    // O volume do catálogo é a medida rápida da indexação e erra vários dB. Vale o da análise.
    let (mut heavy_clips, mut supporting_rain, mut nature_clips, mut wind_clips, mut replacement) =
        (heavy_clips, supporting_rain, nature_clips, wind_clips, replacement);
    base_clips.iter_mut().chain(&mut heavy_clips).chain(&mut supporting_rain).chain(&mut nature_clips).chain(&mut wind_clips)
        .chain(replacement.iter_mut().map(|(_, clip)| clip)).for_each(|clip| use_measured_loudness(clip, &analyses));
    let primary_ana = analyses.get(&base_clips[0].clip_id).cloned();

    crate::composition::check()?;
    emit(
        "curador",
        "curation",
        format!(
            "Curadoria full-clip: Base '{}' ({} clipe(s)), Secundária {}, Ambiência {}, Vento {}, Trovões {}.",
            base_clips[0].filename,
            base_clips.len(),
            heavy_clips.len(),
            nature_clips.len(),
            wind_clips.len(),
            thunder_pool.len().min(6)
        ),
        34.0,
    );

    // Verifica unicidade multi-faixa para deslocar offsets caso projeto anterior já tenha usado conjunto similar
    let cand_ids: Vec<String> = used_ids.iter().cloned().collect();
    let uniq = uniqueness::check_uniqueness_v3(
        &paths.catalog_db,
        &cand_ids,
        &[[0.0, 60.0]],
        info.uniqueness_seed,
        Some(&sensation),
        None,
    )
    .ok();
    let shift: f64 = if uniq.as_ref().map(|u| !u.is_unique).unwrap_or(false) {
        rng.gen_range(4.0..=12.0)
    } else {
        0.0
    };

    let mut tracks = Vec::new();

    // Faixa 1: Base Ambience (progressão multi-clipe através dos atos fisiológicos)
    let base_name = surface.map_or("Chuva Natural (Base)", |surface| surface.track);
    let base_profile = split_acts(&profile, base_clips.len());
    // Sem blocos para todas (ex.: ato único de indução), as sobras não entram.
    base_clips.truncate(base_profile.act_fractions.len().max(1));
    let mut base_segs = build_act_segments(
        "base",
        &base_clips,
        &analyses,
        total_dur,
        0.0,
        replacement.as_ref().map_or(total_dur, |(at, _)| at + 24.0),
        &base_profile,
        shift,
        10, brief.loop_variety.unwrap_or(0.5),
        &mut rng,
    );
    if let Some((at, clip)) = &replacement {
        let next = build_act_segments(
            "base", std::slice::from_ref(clip), &analyses, total_dur,
            *at, total_dur, &profile, shift, 91, brief.loop_variety.unwrap_or(0.5), &mut rng,
        );
        base_segs.extend(next.into_iter().map(|mut segment| {
            segment.segment_id.push_str("_troca");
            segment
        }));
    }
    tracks.push(Track {
        id: "trk_rain_base".into(),
        name: base_name.into(),
        role: TrackRole::BaseAmbience,
        color_token: Some(ColorToken::RainBlue),
        gain_db: brief.base_gain_db,
        pan: brief.base_pan,
        mute: Some(false),
        solo: Some(false), meander: None, gain_automation: None,
        dsp_chain: Some(build_transparent_dsp(
            &plan,
            &profile,
            primary_ana.as_ref(),
            primary_ana.as_ref(),
            false,
            false,
            false,
        )),
        segments: base_segs,
    });

    // Níveis e lados próprios deste vídeo, sempre abaixo da base.
    let (body_gain, fill_gain) = (rng.gen_range(-8.0..=-5.0), rng.gen_range(-12.0..=-8.5));
    let body_pan = rng.gen_range(0.03..=0.12) * if rng.gen::<bool>() { 1.0 } else { -1.0 };
    for (index, clip) in supporting_rain.iter().enumerate() {
        let is_body = needs_body && index == 0;
        let (prefix, name, start, gain, pan, seed) = if is_body {
            ("body", "Corpo da Chuva", 0.0, body_gain, body_pan, 410)
        } else {
            ("fill", "Preenchimento de Chuva", 7.0, fill_gain, -2.0 * body_pan, 470)
        };
        tracks.push(Track {
            id: format!("trk_rain_{prefix}"),
            name: name.into(),
            role: TrackRole::SecondaryTexture,
            color_token: Some(if is_body { ColorToken::HeavyRainIndigo } else { ColorToken::WindTeal }),
            gain_db: gain,
            pan,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: Some(build_transparent_dsp(
                &plan, &profile, analyses.get(&clip.clip_id), primary_ana.as_ref(), true, false, false,
            )),
            segments: build_act_segments(
                prefix, std::slice::from_ref(clip), &analyses, total_dur, start,
                total_dur, &profile, shift + start, seed, brief.loop_variety.unwrap_or(0.5), &mut rng,
            ),
        });
    }

    // Faixa 2: Camada Secundária de Chuva Forte (se não excluída)
    if !heavy_clips.is_empty() {
        let h_ana = analyses.get(&heavy_clips[0].clip_id);
        let h_start = heavy_start;
        let h_segs = build_act_segments(
            "heavy",
            &heavy_clips,
            &analyses,
            total_dur,
            h_start,
            total_dur,
            &profile,
            shift + 3.0,
            100, brief.loop_variety.unwrap_or(0.5),
            &mut rng,
        );
        tracks.push(Track {
            id: "trk_heavy_rain_ground".into(),
            name: if plan.environment_mode == "indoor" {
                "Chuva Forte Exterior".into()
            } else {
                "Chuva Contínua Densa".into()
            },
            role: TrackRole::SecondaryTexture,
            color_token: Some(ColorToken::HeavyRainIndigo),
            gain_db: (brief.heavy_gain_db + profile.secondary_gain_offset_db).clamp(-16.0, 2.0),
            pan: brief.heavy_pan,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: Some(build_transparent_dsp(
                &plan,
                &profile,
                h_ana,
                primary_ana.as_ref(),
                true,
                false,
                false,
            )),
            segments: h_segs,
        });
    }

    // Faixa 3: Natureza / Floresta / Água / Mar / Lareira
    for (index, nc) in nature_clips.iter().enumerate() {
        let n_ana = analyses.get(&nc.clip_id);
        let n_norm = util::normalize_text(&format!("{} {}", nc.category, nc.filename));
        let is_fire_clip = n_norm.contains("lareira") || n_norm.contains("fire");
        let is_water_clip = n_norm.contains("agua") || n_norm.contains("riacho") || n_norm.contains("stream");
        let is_ocean_clip = creative::matches_keywords(&n_norm, OCEAN_WORDS);
        let (tid, tname, token, g_db) = if is_fire_clip {
            ("trk_fire", "Lareira Aconchegante", ColorToken::ThunderAmber, -8.5)
        } else if is_water_clip {
            ("trk_water", "Riacho & Água", ColorToken::WindTeal, -8.8)
        } else if is_ocean_clip {
            ("trk_ocean", "Ondas do Mar", ColorToken::WindTeal, -7.5)
        } else {
            ("trk_nature", "Ambiência de Floresta", ColorToken::NatureSage, -9.8)
        };
        if tracks.iter().any(|track| track.id == tid) {
            continue;
        }
        let mut n_segs = build_act_segments(
            "nature",
            std::slice::from_ref(nc),
            &analyses,
            total_dur,
            0.0,
            total_dur,
            &profile,
            shift + 2.0 + index as f64 * 3.0,
            200, brief.loop_variety.unwrap_or(0.5),
            &mut rng,
        );
        for segment in &mut n_segs {
            segment.segment_id.push_str(tid);
        }
        tracks.push(Track {
            id: tid.into(),
            name: tname.into(),
            role: TrackRole::SubRoomTone,
            color_token: Some(token),
            gain_db: (0.5 * (g_db + brief.nature_gain_db) + profile.secondary_gain_offset_db * 0.5)
                .clamp(-18.0, 2.0),
            pan: brief.nature_pan,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: Some(build_transparent_dsp(
                &plan,
                &profile,
                n_ana,
                primary_ana.as_ref(),
                true,
                false,
                false,
            )),
            segments: n_segs,
        });
    }

    // Faixa 4: Vento com Auto-Pan constante em potência
    let wind_start = total_dur * brief.wind_window[0];
    let wind_end = total_dur * brief.wind_window[1];
    if !wind_clips.is_empty() {
        let w_ana = analyses.get(&wind_clips[0].clip_id);
        let w_segs = build_act_segments(
            "wind",
            &wind_clips,
            &analyses,
            total_dur,
            wind_start,
            wind_end,
            &profile,
            shift + 5.0,
            300, brief.loop_variety.unwrap_or(0.5),
            &mut rng,
        );
        tracks.push(Track {
            id: "trk_wind".into(),
            name: "Brisa na Vegetação".into(),
            role: TrackRole::SecondaryTexture,
            color_token: Some(ColorToken::WindTeal),
            gain_db: (brief.wind_gain_db + profile.secondary_gain_offset_db * 0.6).clamp(-18.0, 2.0),
            pan: brief.wind_pan,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: Some(build_transparent_dsp(
                &plan,
                &profile,
                w_ana,
                primary_ana.as_ref(),
                true,
                true,
                false,
            )),
            segments: w_segs,
        });
    }

    // Faixa 5: Trovões Espaciais (apenas se não excluído e não suprimido pela sensação)
    if !thunder_pool.is_empty() {
        let acts = designer.as_ref().map_or(profile.act_fractions.len(), |plan| plan.act_count(total_dur));
        // Pelo menos um por ato, enquanto couberem com folga.
        let floor = acts.min((total_dur / 60.0) as usize).max(1);
        let mut t_segs = Vec::new();
        let mut cursor = total_dur * thunder_rng.gen_range(0.04..=0.14);
        let raw_count = if profile.id == "tempestade" {
            (total_dur / 1800.0) * brief.thunder_density
        } else {
            (total_dur / 3600.0) * brief.thunder_density
        };
        let base_count = if profile.id == "tempestade" {
            (raw_count.round() as usize).clamp(floor.max(3), 26.max(floor))
        } else {
            (raw_count.round() as usize).clamp(floor, floor.max(if profile.suppress_thunder { 5 } else { 12 }))
        };
        let mut previous = usize::MAX;
        let avg_gap = (total_dur * 0.84) / base_count as f64;
        for i in 0..base_count {
            // `spread_thunder` põe cada um no ato certo; aqui só precisam caber.
            cursor = cursor.min(total_dur - 45.0).max(0.0);
            // Nunca o mesmo trovão duas vezes seguidas.
            let choices = thunder_pool.len().min(8);
            let mut pick = thunder_rng.gen_range(0..choices);
            if pick == previous { pick = (pick + 1) % choices; }
            previous = pick;
            let tc = &thunder_pool[pick];
            let clip_len = tc.duration_sec.min(34.0).max(0.5);
            let end = (cursor + clip_len).min(total_dur - 2.0);
            // Trovão cortado antes do fim some aos poucos, sem parar no meio do ronco.
            let tail = (tc.duration_sec > clip_len + 0.1).then(|| vec![
                AutomationPoint { time_sec: cursor, gain_db: 0.0, linear: None },
                AutomationPoint { time_sec: cursor + (end - cursor) * 0.75, gain_db: 0.0, linear: None },
                AutomationPoint { time_sec: end, gain_db: -36.0, linear: None },
            ]);
            t_segs.push(Segment {
                edit: None, home_window_sec: None, stereo_width: None,
                playback_trim: None,
                segment_id: format!("seg_thunder_{:02}", i + 1),
                source_clip_id: tc.clip_id.clone(),
                source_start_sec: 0.0,
                source_end_sec: clip_len,
                timeline_start_sec: cursor,
                timeline_end_sec: end,
                remix_mode: RemixMode::OneShotEvent,
                sub_slice_range_sec: None,
                crossfade_ms: 500,
                transition_in_crossfade_ms: Some(350),
                crossfade_curve: Some(CrossfadeCurve::SCurve),
                zero_crossing_snap_ms: None,
                segment_seed: None,
                slack_variation_pct: None,
                micro_pitch_cents_range: None,
                micro_gain_db_range: None,
                perlin_intensity_mod: Some(false),
                automation_points: tail,
            });
            cursor += (avg_gap * thunder_rng.gen_range(0.45..=1.6)).max(clip_len + 20.0);
        }

        if !t_segs.is_empty() {
            tracks.push(Track {
                id: "trk_thunder".into(),
                name: if thunder_pool.iter().take(8).any(narrative::is_close_crack) { "Trovões da Tempestade" } else { "Trovões Distantes" }.into(),
                role: TrackRole::EventDrama,
                color_token: Some(ColorToken::ThunderAmber),
                gain_db: (brief.thunder_gain_db + profile.thunder_gain_offset_db.max(-9.0)).clamp(-18.0, 2.0),
                pan: 0.0,
                mute: Some(false),
                solo: Some(false), meander: None, gain_automation: None,
                dsp_chain: Some(build_transparent_dsp(
                    &plan,
                    &profile,
                    None,
                    primary_ana.as_ref(),
                    false,
                    false,
                    true,
                )),
                segments: t_segs,
            });
        }
    }

    crate::composition::check()?;
    emit(
        "camada_base",
        "layers",
        format!(
            "{} camadas estruturadas ({} atos fisiológicos). Pré-aquecendo proxies SSD Float32...",
            tracks.len(),
            profile.act_labels.len()
        ),
        56.0,
    );

    // Marcadores de capítulos alinhados aos atos fisiológicos
    let mut markers = Vec::new();
    let mut t_acc = 0.0f64;
    for (idx, (lbl, &frac)) in profile
        .act_labels
        .iter()
        .zip(profile.act_fractions.iter())
        .enumerate()
    {
        let mark_t = if idx == 0 {
            8.0_f64.min(total_dur * 0.05)
        } else {
            t_acc.min((total_dur - 12.0).max(0.0))
        };
        markers.push(ChapterMarker {
            time_sec: mark_t,
            label: if idx == 0 {
                lbl.to_string()
            } else {
                format!("{} {}", util::fmt_hours_short(mark_t), lbl)
            },
            highlight_audition: true,
        });
        t_acc += total_dur * frac;
    }

    let mut edl = Edl {
        schema_version: "4.0.0".into(),
        project_id: info.project_id.clone(),
        uniqueness_seed: info.uniqueness_seed,
        total_duration_sec: info.duration_sec,
        sample_rate: 48000,
        target_lufs: profile.target_lufs,
        true_peak_max_dbtp: -1.0,
        cached_calibration_gain: None,
        sensation: Some(sensation.clone()),
        tracks,
        chapter_markers: markers.clone(),
        headphone_binaural: None, headphone_bs2b: None, user_markers: None, binaural_sleep: None,
        // Sono profundo ganha uma cama marrom quase inaudível, que cobre as pequenas variações.
        acoustic_bed: (sensation == "dormir_profundo" && !catalog::is_limited()).then_some(edl::AcousticBed { kind: edl::BedKind::Brown, level_db: -28.0 }),
        creative_brief: Some(brief.clone()),
        master_automation: None,
        bass_mono_hz: None,
    };

    // v4 — Espacializador (agente independente)
    let stories = studio::apply_spatial_paths(&mut edl, &brief);
    if let Some(designer) = &mut designer {
        // Etapa 3: as camadas da cena também escolhem trecho casa por ato, então precisam
        // do mapa por trecho das suas gravações.
        let missing: HashSet<String> = designer.narrative_clip_ids()
            .filter(|id| !analyses.contains_key(*id)).map(str::to_owned).collect();
        analyses.extend(analyze_clips(paths, roots, &missing)?);
        designer.use_measured_loudness(&analyses);
        designer.apply(&mut edl, &analyses, &mut rng, base_clips.get(1..).unwrap_or(&[]), asked_thunder)?;
        markers.clone_from(&edl.chapter_markers);
        crate::composition::check()?;
        emit("diretor_criativo", "designer", "Gravações e automações do Designer aplicadas à timeline.".into(), 46.0);
        let notes = designer.narrative_notes();
        if !notes.is_empty() {
            crate::composition::check()?;
            emit("curador", "curation", format!("Camadas da narrativa no acervo: {}.", notes.join("; ")), 46.5);
        }
        let priorities = designer.priority_notes();
        if !priorities.is_empty() {
            crate::composition::check()?;
            emit("curador", "curation", format!("Prioridades do projeto: {}", priorities.join(" ")), 46.6);
        }
    }
    // Os atos só são definitivos aqui: agora cada trovão vai para o seu e ganha lugar no espaço.
    variation::spread_thunder(&mut edl, &mut thunder_rng);
    studio::place_thunder_in_space(&mut edl, &brief, Some("trk_thunder"));
    crate::composition::check()?;
    emit(
        "espacializador",
        "spatial",
        if stories.is_empty() {
            "Camadas mantidas em posição fixa neste vídeo.".into()
        } else {
            format!("Narrativa espacial: {}.", stories.join("; "))
        },
        48.0,
    );

    // v4 — Microeventos (agente independente)
    let narrative_covers = designer.as_ref().is_some_and(|designer| designer.covers_scene());
    let micro = if narrative_covers { None } else { studio::build_micro_events_track(
        &paths.catalog_db,
        &edl,
        &brief,
        &studio::MicroEventContext {
            environment_mode: &plan.environment_mode,
            sensation: &sensation,
            excluded,
        },
    )
    .unwrap_or(None) };
    let micro_labels: Vec<String> = micro.as_ref().map(|(_, l)| l.clone()).unwrap_or_default();
    let micro_count = micro.as_ref().map(|(t, _)| t.segments.len()).unwrap_or(0);
    studio::upsert_micro_track(&mut edl, micro.map(|(t, _)| t));
    let fixed = designer.as_ref().map(|d| d.fixed_tracks()).unwrap_or_default();
    let changes = rotation::arrange(&mut edl, &fixed);
    if catalog::is_limited() {
        let rest = unused_chosen(paths, &edl, excluded)?;
        analyses.extend(analyze_clips(paths, roots, &rest.iter().map(|clip| clip.clip_id.clone()).collect())?);
        let mut rest = rest;
        rest.iter_mut().for_each(|clip| use_measured_loudness(clip, &analyses));
        narrative::play_rest(&mut edl, rest, &analyses, &mut rng);
    }
    variation::individual_curves(&mut edl);
    let event_lufs: HashMap<String, f64> = edl.tracks.iter().filter(|t| t.role == TrackRole::EventDrama)
        .flat_map(|t| &t.segments).map(|s| s.source_clip_id.clone()).collect::<HashSet<_>>().into_iter()
        .filter_map(|id| Some((id.clone(), catalog::get_clip_by_id(&paths.catalog_db, &id).ok()?.entry.integrated_lufs)))
        .filter(|(_, lufs)| lufs.is_finite() && (-70.0..0.0).contains(lufs)).collect();
    limit_events(&mut edl, &analyses, &event_lufs);
    if changes.rotated > 0 || changes.peak > 6 {
        emit("microeventos", "events", format!(
            "Distribuição por janela narrativa · {} faixas alternadas · pico de {} simultâneas. Base, prioridades e eventos preservados.",
            changes.rotated, changes.peak), 48.0);
    }
    crate::composition::check()?;
    emit(
        "microeventos",
        "events",
        if narrative_covers {
            "Microeventos genéricos desligados: os eventos vêm da narrativa da cena.".into()
        } else if micro_count == 0 {
            "Nenhum microevento compatível encontrado no acervo para esta cena (goteira, madeira, pássaros, carros...).".into()
        } else {
            format!(
                "{} microeventos raros espalhados sem padrão: {}.",
                micro_count,
                micro_labels.join(", ")
            )
        },
        52.0,
    );

    // v4 — Movimento lento (drift espectral de 10–40 min)
    studio::apply_slow_drift(&mut edl, &brief);
    studio::soften_thunder(&mut edl);
    // Cada ato leva o ouvinte a um lugar: a janela, a largura e a distância acompanham.
    let moved = narrative::apply_scene(&mut edl, &format!("{}\n{}", info.title, info.description.as_deref().unwrap_or("")), excluded);
    if moved > 0 {
        emit("espacializador", "spatial", format!("Espaço ligado à narrativa em {moved} ato(s): janela, largura e distância."), 52.5);
    }
    studio::apply_micro_pitch(&mut edl.tracks, edl.uniqueness_seed, &digest.channel_id);
    crate::memory::apply_template(&mut edl, &crate::memory::channel_template(paths, &digest.channel_id)?)
        .context("O modelo de som do canal está inválido. Salve o canal de novo em Inteligência > Canais.")?;

    edl::validate_edl(&mut edl, Some(&paths.catalog_db))?;
    if catalog::is_limited() {
        let playing: HashSet<&str> = edl.tracks.iter().flat_map(|t| &t.segments).map(|s| s.source_clip_id.as_str()).collect();
        let (used, out): (Vec<_>, Vec<_>) = catalog::all_entries(&paths.catalog_db, None)?.into_iter().partition(|c| playing.contains(c.clip_id.as_str()));
        let mut note = format!("Áudios escolhidos: {} de {} estão no áudio.", used.len(), used.len() + out.len());
        if !out.is_empty() {
            note.push_str(&format!(" Ficaram de fora, por serem cópia de outro escolhido, por a cena pedir sem esse som ou por falta de espaço: {}.",
                out.iter().map(|c| c.filename.as_str()).collect::<Vec<_>>().join(", ")));
        }
        emit("curador", "curation", note, 57.0);
    }

    // v4 — Auditor de Originalidade: se repetir demais um vídeo anterior, devolve ao Diretor.
    let originality = creative::audit_originality(&paths.catalog_db, &edl, &digest, &originality_rules)?;
    // Com áudios escolhidos não há outros para tentar: o áudio sai, o relatório continua
    // reprovado e a exportação pede confirmação.
    if originality.blocks && !catalog::is_limited() && variation < MAX_ORIGINALITY_RETAKES {
        crate::composition::check()?;
        emit(
            "auditor_originalidade",
            "originality",
            format!(
                "Reprovado: {} Pedindo um novo take ao Diretor.",
                originality.notes.join(" ")
            ),
            58.0,
        );
        crate::composition::check()?;
        let avoid: Vec<String> = avoid.iter().cloned().chain(originality.culprits).collect();
        return run_team_attempt(paths, roots, bundle, on_update, variation + 1, &avoid);
    }
    if originality.blocks && !catalog::is_limited() {
        let mut rejected: Vec<String> = avoid.iter().cloned().chain(originality.culprits.iter().cloned()).collect();
        rejected.sort();
        rejected.dedup();
        // Se não der para gravar, a próxima composição só recomeça do zero.
        let _ = util::atomic_write(&bundle.join(REJECTED_FILE), &serde_json::to_vec(&rejected)?);
        let missing = creative::missing_recordings(&paths.catalog_db, &rejected, &digest)?;
        let total: usize = missing.iter().map(|(_, count)| count).sum();
        let advice = if total == 0 {
            let layers: Vec<String> = edl.tracks.iter().filter(|track| track.segments.iter().any(|s| originality.culprits.contains(&s.source_clip_id)))
                .map(|track| format!("\"{}\"", track.name)).collect();
            format!("Só encontrei gravações já usadas para {}. Mude a narrativa ou a base da chuva, confira as gravações protegidas ou adicione sons assim ao acervo e reindexe.",
                if layers.is_empty() { "esta cena".to_owned() } else { layers.join(", ") })
        } else {
            format!("Acervo pequeno para esta cena: {} pelo menos {total} {} em {}. Adicione à pasta do acervo, reindexe e gere de novo.",
                if total == 1 { "falta" } else { "faltam" },
                if total == 1 { "gravação compatível" } else { "gravações compatíveis" },
                missing.iter().map(|(category, count)| format!("\"{category}\" ({count})")).collect::<Vec<_>>().join(", "))
        };
        anyhow::bail!("Não encontrei um arranjo com reuso aceitável após {} tentativas. {advice} {}",
            variation + 1, originality.notes.join(" "));
    }
    // O trabalho manual entra depois da auditoria: é escolha da pessoa e não pede outro take.
    let composed = edl.clone();
    let mut originality = originality;
    if let Some(manual) = &history.manual {
        let kept = manual.apply(&mut edl)?;
        if kept > 0 {
            edl::validate_edl(&mut edl, Some(&paths.catalog_db)).context("Não consegui trazer o trabalho manual da versão anterior. Desligue \"manter meu trabalho manual\" e tente de novo.")?;
            originality = creative::audit_originality(&paths.catalog_db, &edl, &digest, &originality_rules)?;
            markers.clone_from(&edl.chapter_markers);
            emit("system", "manual", format!("Trouxe {kept} ajuste(s) feitos à mão na versão anterior."), 59.0);
        }
    }
    crate::composition::check()?;
    emit(
        "auditor_originalidade",
        "originality",
        originality.notes.join(" "),
        60.0,
    );

    crate::composition::check()?;
    emit("nivelador", "leveling", "Preparando as gravações escolhidas. As que estão só na nuvem são baixadas agora, e isso pode levar alguns minutos.".into(), 61.0);
    prewarm_edl_cache(paths, roots, &edl);

    // v5.1 — Nivelador: mede o vídeo a cada 15 min e alisa o que fugir do volume típico.
    crate::composition::check()?;
    let leveling_note = match studio::level_loudness(&mut edl, &paths.catalog_db, roots, Some(&paths.cache_dir), &|_, _| {}) {
        Ok(r) => {
            crate::composition::check()?;
            emit("nivelador", "leveling", r.summary.clone(), 66.0);
            Some(r.summary)
        }
        Err(e) => {
            crate::composition::check()?;
            emit("nivelador", "leveling", format!("Não consegui medir o volume ao longo do vídeo: {}", e), 66.0);
            None
        }
    };

    crate::composition::check()?;
    emit("remix_engineer", "crossfades",
        format!("Preparando as transições contínuas ao longo de {}h{:02} ({} min).",
            info.duration_sec / 3600, info.duration_sec / 60 % 60, info.duration_sec / 60), 71.0);
    if let Ok(mut mixer) = ChunkedMixer::new(&edl, &paths.catalog_db, roots, Some(&paths.cache_dir)).map(ChunkedMixer::for_offline_render)
    {
        if let Ok(gain) = render::estimate_calibration_gain(&edl, &mut mixer) {
            edl.cached_calibration_gain = Some((gain * 10000.0).round() / 10000.0);
            let gain_db = 20.0 * gain.log10();
            if gain_db > render::NOISY_CALIBRATION_DB {
                emit("auditor_qa", "qa", format!(
                    "Atenção: as gravações desta mistura são muito baixas e o volume final subiu {gain_db:.0} dB. Ouça se aparece chiado; se aparecer, troque a base ou adicione gravações mais altas ao acervo."), 75.0);
            }
        }
    }

    crate::composition::check()?;
    emit(
        "remix_engineer",
        "remix",
        format!(
            "Remix Voss-McCartney 1/f aperiódico, micro-afinação sutil, macro-janelas nas clean_zones e proxies Float32 prontos (modo {}).",
            plan.environment_mode
        ),
        76.0,
    );

    let diag_at = (total_dur * 0.28).min((total_dur - 8.0).max(0.0));
    crate::composition::check()?;
    let mut qa = render::render_diagnostic_sample(&edl, &paths.catalog_db, roots, diag_at, 6.0)?;
    let mut attempts=0;
    for take in 1..=3u64 {
        let Some(time)=qa.failed_join_sec else{break};
        let mut next=edl.clone();
        let mut changed=false;
        for t in next.tracks.iter_mut().filter(|t|t.role==TrackRole::BaseAmbience){
            for s in t.segments.iter_mut().filter(|s|s.remix_mode==RemixMode::TextureWeave && s.timeline_start_sec<=time && s.timeline_end_sec+900.>=time){
                s.segment_seed=Some(s.segment_seed.unwrap_or(1).wrapping_add(take*7919));
                changed=true;
            }
        }
        if !changed {break}
        attempts+=1;
        let check=render::render_diagnostic_sample(&next,&paths.catalog_db,roots,diag_at,6.0)?;
        if check.failed_join_sec.is_none() || check.seam_max_delta_db<qa.seam_max_delta_db {edl=next;qa=check;}
    }
    crate::composition::begin_save(bundle)?;
    crate::director_cache::publish();
    variation::save_composed(bundle, &composed)?;
    let _ = std::fs::remove_file(bundle.join(REJECTED_FILE));
    save_edl_versioned(bundle, &edl)?;
    let _ = uniqueness::record_project_edl(&paths.catalog_db, &info.title, &edl);
    let _ = creative::record_brief(&paths.catalog_db, &info.project_id, &info.title, &brief);




    emit(
        "auditor_qa",
        "qa",
        format!(
            "Amostra de 6 s conferida: {:.1} LUFS, True Peak {:.1} dBTP, Fase {:.2}, Anti-Chiado {:.1} dB. O volume do vídeo inteiro é medido na exportação.",
            qa.integrated_lufs, qa.true_peak_dbtp, qa.phase_correlation, qa.hiss_ratio_db
        ),
        94.0,
    );

    let breakdown = build_layers_breakdown(&paths.catalog_db, &edl);
    let base_track = edl.tracks.iter().find(|track| track.id == "trk_rain_base");
    let base_distinct_min = base_track.map(distinct_source_minutes).unwrap_or(0.0);
    let base_recordings = base_track
        .map(|track| track.segments.iter().map(|segment| segment.source_clip_id.as_str()).collect::<HashSet<_>>().len())
        .unwrap_or(0);
    let base_per_hour = base_distinct_min / (total_dur / 3600.0).max(1e-6);
    let mut summary_md = format!(
        "### Relatório Bruma Studio — {}\n\n\
         - **Sensação & Intensidade:** `{}` (`{}`) | **Alvo:** `{:.1} LUFS` | **Duração:** {}\n\
         - **Ambiente:** `{}` (Oclusão `{:.0}%`, Reverb `{:.0}%`) | **Seed:** `#{}`\n\
         - **Atos ({}):** {}\n\
         - **Exclusões Respeitadas:** {}\n\
         - **Camadas Ativas ({}):** {}\n\
         - **QA da amostra (6 s, estimativa):** `{:.1} LUFS`, `{:.1} dBTP`, fase `{:.2}`. O loudness definitivo é medido na exportação.",
        info.title,
        profile.label,
        intensity,
        edl.target_lufs,
        util::fmt_hms(total_dur),
        plan.environment_mode,
        plan.suggested_occlusion_pct,
        plan.suggested_reverb_mix * 100.0,
        info.uniqueness_seed,
        markers.len(),
        markers.iter().map(|mark| mark.label.as_str()).collect::<Vec<_>>().join(" → "),
        if plan.excluded_elements.is_empty() {
            "Nenhuma".into()
        } else {
            plan.excluded_elements.join(", ")
        },
        edl.tracks.len(),
        edl.tracks
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        qa.integrated_lufs,
        qa.true_peak_dbtp,
        qa.phase_correlation
    );
    summary_md.push_str(&format!("\n- Emendas da base · {} novas tentativas · {}.",attempts,if qa.failed_join_sec.is_some(){"revisar queda ou subida acima de 1,5 dB"}else{"sem alerta nas janelas avaliadas"}));

    summary_md.push_str(&format!(
        "
- **Material distinto da base:** `{:.1} min` de {} gravação(ões) em {} (`{:.1} min/h`, meta {:.0} min/h).",
        base_distinct_min,
        base_recordings,
        util::fmt_hms(total_dur),
        base_per_hour,
        BASE_DISTINCT_MIN_PER_HOUR,
    ));
    let mut creative_notes = vec![
        format!(
            "Seed #{} (take {}). A EDL salva no projeto reproduz este vídeo exatamente; \"Nova variação\" cria outro inédito.",
            info.uniqueness_seed,
            variation + 1
        ),
        format!("Novidade em relação aos vídeos anteriores: {:.2}.", brief.novelty_score),
    ];
    creative_notes.extend(stories.iter().cloned());
    if !micro_labels.is_empty() {
        creative_notes.push(format!("Microeventos ({}): {}.", micro_count, micro_labels.join(", ")));
    }
    creative_notes.push(format!(
        "Movimento lento: inclinação espectral de até {:.1} dB em ciclos de 10–40 min.",
        brief.drift_depth_db
    ));
    if let Some(n) = leveling_note {
        creative_notes.push(n);
    }
    let audit_map = designer.as_ref().map(|plan|plan.audit_map()).filter(|(map,_)|!map.layers.is_empty() || !map.gaps.is_empty());
    std::fs::write(bundle.join("audit-map.json"),serde_json::to_vec(&audit_map)?)?;
    let narrative_check = designer.as_ref().and_then(|plan| plan.narrative_check(&edl));
    if let Some(check) = &narrative_check {
        emit("auditor_qa", "qa", format!("Fidelidade à narrativa: {}.", check.summary_line()), 95.0);
        summary_md.push_str(&format!("\n{NARRATIVE_LINE_PREFIX} {}.", check.summary_line()));
        for item in check.items.iter().filter(|item| item.status != "ok") {
            summary_md.push_str(&format!("\n  - {} ({}): {}.", item.som, item.status, item.detail));
        }
    }
    let report = ReportPayload {
        narrative_check,
        originality: Some(originality.clone()),
        creative_notes,
        summary_md,
        layers_breakdown: breakdown,
        qa_badge: Some(qa),
        export_measurement: None,
        audition_bookmarks: markers
            .into_iter()
            .map(|m| Bookmark {
                label: m.label,
                time_sec: m.time_sec,
            })
            .collect(),
    };
    save_report(bundle, &report)?;
    on_update();

    load_project_state(paths, bundle)
}

#[derive(Clone)]
struct LayerTemplate {
    key: &'static str,
    query: &'static str,
    track_id: &'static str,
    track_name: &'static str,
    role: TrackRole,
    color: ColorToken,
    default_gain_db: f64,
    default_pan: f64,
    dsp: fn() -> DspChain,
}

fn layer_templates() -> [LayerTemplate; 10] {
    [
        LayerTemplate {
            key: "lareira",
            query: "lareira fire crackling",
            track_id: "trk_fire",
            track_name: "Lareira Aconchegante",
            role: TrackRole::SubRoomTone,
            color: ColorToken::ThunderAmber,
            default_gain_db: -9.0,
            default_pan: -0.08,
            dsp: || DspChain {
                highpass_hz: Some(45.0),
                warmth_enabled: Some(true),
                tape_warmth_pct: Some(22.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.14),
                reverb_room_size: Some(0.45),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(18.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "floresta",
            query: "floresta natureza grilos forest",
            track_id: "trk_forest",
            track_name: "Floresta & Grilos",
            role: TrackRole::SubRoomTone,
            color: ColorToken::NatureSage,
            default_gain_db: -10.0,
            default_pan: 0.06,
            dsp: || DspChain {
                highpass_hz: Some(40.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.20),
                reverb_room_size: Some(0.58),
                reverb_damping: Some(0.50),
                reverb_pre_delay_ms: Some(20.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "agua",
            query: "agua stream creek riacho",
            track_id: "trk_water",
            track_name: "Água & Riacho",
            role: TrackRole::SubRoomTone,
            color: ColorToken::WindTeal,
            default_gain_db: -9.5,
            default_pan: 0.08,
            dsp: || DspChain {
                highpass_hz: Some(45.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.16),
                reverb_room_size: Some(0.52),
                reverb_damping: Some(0.52),
                reverb_pre_delay_ms: Some(18.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "mar",
            query: "mar ocean sea waves ondas",
            track_id: "trk_ocean",
            track_name: "Ondas do Mar",
            role: TrackRole::SecondaryTexture,
            color: ColorToken::WindTeal,
            default_gain_db: -8.0,
            default_pan: 0.0,
            dsp: || DspChain {
                highpass_hz: Some(32.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.22),
                reverb_room_size: Some(0.65),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(22.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "telhado",
            query: "telhado roof chuva",
            track_id: "trk_roof",
            track_name: "Chuva no Telhado",
            role: TrackRole::SecondaryTexture,
            color: ColorToken::HeavyRainIndigo,
            default_gain_db: -6.5,
            default_pan: -0.04,
            dsp: || DspChain {
                highpass_hz: Some(35.0),
                occlusion_enabled: Some(true),
                window_occlusion_pct: Some(32.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.14),
                reverb_room_size: Some(0.45),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(16.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "barraca",
            query: "barraca tent chuva",
            track_id: "trk_tent",
            track_name: "Chuva na Barraca",
            role: TrackRole::BaseAmbience,
            color: ColorToken::RainBlue,
            default_gain_db: -4.5,
            default_pan: 0.0,
            dsp: || DspChain {
                highpass_hz: Some(35.0),
                occlusion_enabled: Some(true),
                window_occlusion_pct: Some(24.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.10),
                reverb_room_size: Some(0.35),
                reverb_damping: Some(0.60),
                reverb_pre_delay_ms: Some(14.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "vento",
            query: "vento wind",
            track_id: "trk_wind",
            track_name: "Brisa na Vegetação",
            role: TrackRole::SecondaryTexture,
            color: ColorToken::WindTeal,
            default_gain_db: -7.5,
            default_pan: 0.05,
            dsp: || DspChain {
                highpass_hz: Some(55.0),
                autopan_enabled: Some(true),
                wind_autopan_hz: Some(0.06),
                wind_autopan_depth: Some(0.55),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.20),
                reverb_room_size: Some(0.65),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(22.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "trovao",
            query: "trovoada thunder trovoes",
            track_id: "trk_thunder",
            track_name: "Trovões Distantes",
            role: TrackRole::EventDrama,
            color: ColorToken::ThunderAmber,
            default_gain_db: -3.2,
            default_pan: -0.10,
            dsp: || DspChain {
                highpass_hz: Some(22.0),
                lowpass_hz: Some(2400.0),
                downward_expander_enabled: Some(true),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.30),
                reverb_room_size: Some(0.76),
                reverb_damping: Some(0.46),
                reverb_pre_delay_ms: Some(26.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "chuva_forte",
            query: "chuva forte heavy storm",
            track_id: "trk_heavy_rain_ground",
            track_name: "Chuva Forte no Chão",
            role: TrackRole::SecondaryTexture,
            color: ColorToken::HeavyRainIndigo,
            default_gain_db: -6.0,
            default_pan: 0.04,
            dsp: || DspChain {
                highpass_hz: Some(32.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.16),
                reverb_room_size: Some(0.56),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(18.0),
                ..Default::default()
            },
        },
        LayerTemplate {
            key: "chuva",
            query: "chuva fraca rain light",
            track_id: "trk_rain_extra",
            track_name: "Chuva Suave",
            role: TrackRole::BaseAmbience,
            color: ColorToken::RainBlue,
            default_gain_db: -4.0,
            default_pan: 0.0,
            dsp: || DspChain {
                highpass_hz: Some(28.0),
                reverb_enabled: Some(true),
                reverb_mix: Some(0.12),
                reverb_room_size: Some(0.45),
                reverb_damping: Some(0.55),
                reverb_pre_delay_ms: Some(18.0),
                ..Default::default()
            },
        },
    ]
}

fn detect_requested_template(norm: &str) -> Option<LayerTemplate> {
    let tpls = layer_templates();
    let pick = |key: &str| tpls.into_iter().find(|t| t.key == key);
    if norm.contains("lareira") || norm.contains("fogo") || norm.contains("crepit") {
        return pick("lareira");
    }
    if norm.contains("floresta") || norm.contains("grilo") || norm.contains("mata") || norm.contains("natureza") {
        return pick("floresta");
    }
    if norm.contains("agua") || norm.contains("riacho") || norm.contains("cachoeira") || norm.contains("corrego") {
        return pick("agua");
    }
    if norm.contains("mar") || norm.contains("onda") || norm.contains("oceano") || norm.contains("praia") {
        return pick("mar");
    }
    if norm.contains("telhado") || norm.contains("zinco") {
        return pick("telhado");
    }
    if norm.contains("barraca") || norm.contains("camping") || norm.contains("lona") {
        return pick("barraca");
    }
    if norm.contains("vent") || norm.contains("brisa") {
        return pick("vento");
    }
    if norm.contains("trovo") || norm.contains("trovao") || norm.contains("relampago") {
        return pick("trovao");
    }
    if norm.contains("chuva forte") || norm.contains("chao") || norm.contains("tempestade") {
        return pick("chuva_forte");
    }
    if norm.contains("chuva") || norm.contains("chuvisco") || norm.contains("garoa") {
        return pick("chuva");
    }
    None
}

/// Clipe de uma gravação do acervo entre `start` e `end` na timeline, como o Diretor monta:
/// pontual toca uma vez, gravação longa repete, a média vira trama contínua.
fn catalog_segment(
    clip: &CatalogEntry, start: f64, end: f64, one_shot: bool, steady: bool, seed: u64,
    automation_points: Option<Vec<AutomationPoint>>,
) -> Segment {
    Segment {
        edit: None, home_window_sec: None, stereo_width: None,
        playback_trim: None, segment_id: String::new(), source_clip_id: clip.clip_id.clone(),
        source_start_sec: 0.0, source_end_sec: clip.duration_sec, timeline_start_sec: start, timeline_end_sec: end,
        remix_mode: if one_shot {
            RemixMode::OneShotEvent
        } else if clip.duration_sec > WEAVE_MAX_SEC {
            RemixMode::SourceLoop
        } else {
            RemixMode::TextureWeave
        },
        sub_slice_range_sec: if one_shot || clip.duration_sec > WEAVE_MAX_SEC { None } else {
            continuous_source(clip, None, 0, 1, ActTarget { energy: 0.5, bright: None }, &mut Vec::new(), &mut ChaCha8Rng::seed_from_u64(0)).2
        },
        crossfade_ms: 4000, transition_in_crossfade_ms: None,
        crossfade_curve: Some(CrossfadeCurve::EqualPower), zero_crossing_snap_ms: None,
        segment_seed: Some(seed),
        slack_variation_pct: Some(if steady { 0.0 } else { 28.0 }), micro_pitch_cents_range: None,
        micro_gain_db_range: None, perlin_intensity_mod: Some(!steady && !one_shot),
        automation_points,
    }
}

/// Põe uma gravação do acervo numa camada (ou numa camada nova, se `track_id` for `None`)
/// a partir de `start_sec`, com a duração da gravação. Devolve a timeline nova (ainda sem
/// salvar), o id da camada e o id do clipe.
pub fn place_library_clip(
    paths: &AppPaths, edl: &Edl, clip_id: &str, track_id: Option<&str>, start_sec: f64,
) -> Result<(Edl, String, String)> {
    let clip = catalog::get_clip_by_id(&paths.catalog_db, clip_id)
        .map_err(|_| anyhow!("Gravação não encontrada no acervo."))?.entry;
    let mut edl = edl.clone();
    let total = edl.total_duration_sec as f64;
    let start = start_sec.clamp(0.0, (total - 1.0).max(0.0));
    let one_shot = clip.duration_sec < 3.0;
    let end = (start + clip.duration_sec).min(total);
    anyhow::ensure!(end - start >= 0.05, "Não cabe um clipe nesse ponto da timeline.");
    let short_id = Uuid::new_v4().simple().to_string();
    let seed = edl.uniqueness_seed.wrapping_add(edl.tracks.len() as u64 * 131 + 7);
    let mut seg = catalog_segment(&clip, start, end, one_shot, true, seed, None);
    seg.segment_id = format!("seg_{}", &short_id[..20]);
    let track_id = match track_id {
        Some(id) => {
            let track = edl.tracks.iter_mut().find(|t| t.id == id).ok_or_else(|| anyhow!("A camada escolhida não existe mais."))?;
            track.segments.push(seg.clone());
            track.segments.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));
            id.to_string()
        }
        None => {
            anyhow::ensure!(edl.tracks.len() < crate::edl::MAX_TRACKS, "O projeto já tem {} camadas.", crate::edl::MAX_TRACKS);
            let id = format!("trk_custom_{}", &short_id[..16]);
            let name: String = clip.filename.rsplit_once('.').map_or(clip.filename.as_str(), |(n, _)| n).chars().take(80).collect();
            edl.tracks.push(Track {
                id: id.clone(), name, role: TrackRole::SecondaryTexture, color_token: Some(ColorToken::NatureSage),
                gain_db: -12.0, pan: 0.0, mute: Some(false), solo: Some(false), meander: None, gain_automation: None, dsp_chain: None,
                segments: vec![seg.clone()],
            });
            id
        }
    };
    edl.cached_calibration_gain = None;
    Ok((edl, track_id, seg.segment_id))
}

pub fn add_requested_layer(
    paths: &AppPaths, roots: &[String], bundle: &Path, name: &str, description: &str,
) -> Result<String> {
    let name = name.trim();
    let description = description.trim();
    anyhow::ensure!(!name.is_empty() && name.chars().count() <= 80, "Dê um nome de até 80 caracteres à camada.");
    anyhow::ensure!(!description.is_empty() && description.chars().count() <= 1200, "Descreva o som em até 1.200 caracteres.");
    let state = load_project_state(paths, bundle)?;
    let mut edl = state.edl.clone().ok_or_else(|| anyhow!("Componha o áudio antes de adicionar uma camada."))?;
    anyhow::ensure!(edl.tracks.len() < crate::edl::MAX_TRACKS, "O projeto já tem {} camadas.", crate::edl::MAX_TRACKS);
    let old = edl.clone();
    let norm = util::normalize_text(description);
    let name_norm = util::normalize_text(name);
    let kind = detect_requested_template(&name_norm).or_else(|| detect_requested_template(&norm));
    let total = edl.total_duration_sec as f64;
    let request = layer_request::parse(&norm, total)?;
    let (start, end) = (request.start, request.end);
    let short_id = Uuid::new_v4().simple().to_string();
    let id = format!("trk_custom_{}", &short_id[..16]);
    let mut track = if kind.as_ref().is_some_and(|kind| kind.key == "trovao") {
        anyhow::ensure!(end - start >= 30.0, "Reserve ao menos 30 segundos para distribuir os trovões.");
        let count = thunder_count(&norm);
        let mut temporary = edl.clone();
        temporary.tracks.retain(|track| track.role == TrackRole::BaseAmbience);
        let seed = edl.uniqueness_seed.wrapping_add(edl.tracks.len() as u64 * 31);
        studio::add_thunder_events(&paths.catalog_db, &mut temporary, start, end, count, seed)?;
        temporary.tracks.pop().filter(|track| !track.segments.is_empty())
            .ok_or_else(|| anyhow!("O intervalo não comporta um trovão."))?
    } else {
        let query = kind.as_ref().map_or(name, |kind| kind.query);
        let brief_tokens = ["de","do","da","em","som","uma","com","sem","mais","pouco","constante","variado","suave"];
        let distinctive = norm.split_whitespace()
            .filter(|word| word.len() >= 4 && !brief_tokens.contains(word)
                && word.chars().all(char::is_alphabetic))
            .take(12).collect::<Vec<_>>();
        let used: HashSet<_> = edl.tracks.iter().flat_map(|track| &track.segments).map(|clip| &clip.source_clip_id).collect();
        let event = norm.contains("pontual") || norm.contains("uma vez") || norm.contains("isolado");
        let heavy = kind.as_ref().is_some_and(|k| k.key == "chuva_forte");
        let candidates = catalog::search_library(&paths.catalog_db, query, &[], Some(if event { 0.25 } else { 3.0 }), None, 50)?;
        let clip = candidates.iter().enumerate().max_by_key(|(index, clip)| {
            let label = util::normalize_text(&format!("{} {} {}", clip.category, clip.filename, clip.tags.join(" ")));
            let rain_match = heavy && (label.contains("chuva forte") || label.contains("heavy rain") || label.contains("heavy-rain"));
            let unwanted_thunder = heavy && !norm.contains("trovo") && !norm.contains("trovao")
                && (label.contains("thunder") || label.contains("trovo"));
            i32::from(rain_match) * 120 - i32::from(unwanted_thunder) * 180
                + distinctive.iter().filter(|word| label.contains(**word)).count() as i32 * 9
                + i32::from(!used.contains(&clip.clip_id)) * 4 - *index as i32
        }).map(|(_, clip)| clip).ok_or_else(|| anyhow!("Não encontrei gravações de '{}' no acervo indexado.", name))?;
        let one_shot = event;
        let end_clip = if one_shot { end.min(start + clip.duration_sec) } else { end };
        let steady = norm.contains("constante") || norm.contains("continu");
        let automation_points = if one_shot { None } else { request.curve(&norm) };
        Track {
            id: id.clone(), name: name.into(),
            role: kind.as_ref().map_or(TrackRole::SecondaryTexture, |kind| kind.role.clone()),
            color_token: Some(kind.as_ref().map_or(ColorToken::NatureSage, |kind| kind.color.clone())),
            gain_db: kind.as_ref().map_or(-12.0, |kind| kind.default_gain_db),
            pan: kind.as_ref().map_or(0.0, |kind| kind.default_pan),
            mute: Some(false), solo: Some(false), meander: None, gain_automation: None, dsp_chain: kind.map(|kind| (kind.dsp)()),
            segments: vec![Segment {
                edit: None, home_window_sec: None, stereo_width: None,
                playback_trim: None, segment_id: String::new(), source_clip_id: clip.clip_id.clone(),
                source_start_sec: 0.0, source_end_sec: clip.duration_sec, timeline_start_sec: start, timeline_end_sec: end_clip,
                remix_mode: if one_shot {
                    RemixMode::OneShotEvent
                } else if clip.duration_sec > WEAVE_MAX_SEC {
                    RemixMode::SourceLoop
                } else {
                    RemixMode::TextureWeave
                },
                sub_slice_range_sec: if one_shot || clip.duration_sec > WEAVE_MAX_SEC { None } else {
                    continuous_source(clip, None, 0, 1, ActTarget { energy: 0.5, bright: None }, &mut Vec::new(), &mut ChaCha8Rng::seed_from_u64(0)).2
                },
                crossfade_ms: 4000, transition_in_crossfade_ms: None,
                crossfade_curve: Some(CrossfadeCurve::EqualPower), zero_crossing_snap_ms: None,
                segment_seed: Some(edl.uniqueness_seed.wrapping_add(edl.tracks.len() as u64 + 77)),
                slack_variation_pct: Some(if steady { 0.0 } else { 28.0 }), micro_pitch_cents_range: None,
                micro_gain_db_range: None, perlin_intensity_mod: Some(!steady && !one_shot),
                automation_points,
            }],
        }
    };
    track.id = id.clone();
    track.name = name.into();
    for (index, clip) in track.segments.iter_mut().enumerate() { clip.segment_id = format!("seg_{id}_{index}"); }
    let mut notes = vec![format!("Camada '{}' adicionada: {}", name, description)];
    if norm.contains("suave") || norm.contains("discret") { track.gain_db -= 3.0; }
    if norm.contains("intens") || norm.contains("alto") { track.gain_db = (track.gain_db + 2.0).min(-2.0); }
    apply_dsp_adjustments(&norm, &mut track, &mut notes);
    let jump = track.segments[0].timeline_start_sec;
    let finish = track.segments.iter().map(|s| s.timeline_end_sec).fold(jump, f64::max);
    notes.push(format!("Intervalo de {} a {}", util::fmt_hours_short(jump), util::fmt_hours_short(finish)));
    studio::apply_micro_pitch(std::slice::from_mut(&mut track), edl.uniqueness_seed,
        &crate::memory::channel(paths, &edl.project_id)?);
    edl.tracks.push(track);
    edl.cached_calibration_gain = None;
    commit_chat_edit(paths, roots, bundle, state, &old, edl, notes, Some(jump), "diretor_criativo", None)?;
    Ok(id)
}

#[derive(Debug, Clone, PartialEq)]
enum ParsedTimeSpan {
    Range { start: f64, end: f64, jump: f64 },
    Anchor { at: f64 },
}

fn parse_time_tokens_sec(norm: &str) -> Vec<(usize, f64)> {
    let bytes = norm.as_bytes();
    let mut found = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let num: f64 = norm[start..i].parse().unwrap_or(0.0);
            let rest = &norm[i..];
            if rest.starts_with('h') {
                let mut j = i + 1;
                let m_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let has_mins = j > m_start;
                let mins = if has_mins {
                    norm[m_start..j].parse::<f64>().unwrap_or(0.0)
                } else {
                    0.0
                };
                let after = norm.as_bytes().get(j).copied().unwrap_or(b' ');
                if has_mins || !after.is_ascii_alphabetic() || rest.starts_with("hora") {
                    found.push((start, num * 3600.0 + mins * 60.0));
                    i = j;
                    continue;
                }
            } else if rest.starts_with(" hora") || rest.starts_with("hora") {
                found.push((start, num * 3600.0));
            } else if rest.starts_with(" min") || rest.starts_with("min") {
                found.push((start, num * 60.0));
            }
        } else {
            i += 1;
        }
    }
    found
}

fn parse_time_span_pt(norm: &str, total_dur: f64) -> Option<ParsedTimeSpan> {
    let tokens = parse_time_tokens_sec(norm);
    if tokens.is_empty() {
        return None;
    }

    if norm.contains("primeir") {
        let len = tokens[0].1.clamp(15.0, total_dur);
        return Some(ParsedTimeSpan::Range {
            start: 0.0,
            end: len,
            jump: (len * 0.05).clamp(5.0, 18.0).min(len * 0.5),
        });
    }

    if norm.contains("ultim") || norm.contains("finais") {
        let len = tokens[0].1.clamp(15.0, total_dur);
        let start = (total_dur - len).max(0.0);
        return Some(ParsedTimeSpan::Range {
            start,
            end: total_dur,
            jump: (start + 8.0).min((total_dur - 5.0).max(0.0)),
        });
    }

    if (norm.contains("depois das") || norm.contains("a partir d") || norm.contains("apos ")) && tokens.len() == 1 {
        let start = tokens[0].1.clamp(0.0, (total_dur - 15.0).max(0.0));
        return Some(ParsedTimeSpan::Range {
            start,
            end: total_dur,
            jump: (start + 8.0).min((total_dur - 5.0).max(0.0)),
        });
    }

    if tokens.len() >= 2
        && (norm.contains("entre ")
            || norm.contains("de ")
            || norm.contains(" as ")
            || norm.contains(" ate ")
            || norm.contains(" a ")
            || norm.contains(" e ")
            || norm.contains('-'))
    {
        let mut a = tokens[0].1;
        let mut b = tokens[1].1;
        if b < a {
            std::mem::swap(&mut a, &mut b);
        }
        let s = a.clamp(0.0, (total_dur - 15.0).max(0.0));
        let e = b.clamp((s + 15.0).min(total_dur), total_dur);
        return Some(ParsedTimeSpan::Range {
            start: s,
            end: e,
            jump: (s + 8.0).min((e - 2.0).max(s)),
        });
    }

    let anchor = tokens[0].1.clamp(0.0, (total_dur - 10.0).max(0.0));
    Some(ParsedTimeSpan::Anchor { at: anchor })
}

fn apply_dsp_adjustments(norm: &str, trk: &mut Track, notes: &mut Vec<String>) -> bool {
    let mut changed = false;
    let mut dsp = trk.dsp_chain.clone().unwrap_or_default();
    let wants_less = norm.contains("menos")
        || norm.contains("reduz")
        || norm.contains("tirar")
        || norm.contains("tire")
        || norm.contains("sem ")
        || norm.contains("suav")
        || norm.contains("desativ")
        || norm.contains("baix");

    if norm.contains("reverb") || norm.contains("eco") || norm.contains("espac") || norm.contains("sala") {
        let cur = dsp.reverb_mix.unwrap_or(0.14);
        let next = if wants_less {
            (cur - 0.12).max(0.0)
        } else {
            (cur + 0.16).clamp(0.22, 0.65)
        };
        dsp.reverb_enabled = Some(next > 0.01);
        dsp.reverb_mix = Some((next * 100.0).round() / 100.0);
        if !wants_less {
            dsp.reverb_room_size = Some(dsp.reverb_room_size.unwrap_or(0.50).max(0.62));
            dsp.reverb_damping = Some(dsp.reverb_damping.unwrap_or(0.50));
            dsp.reverb_pre_delay_ms = Some(dsp.reverb_pre_delay_ms.unwrap_or(18.0));
        }
        notes.push(format!("Reverb {:.0}% em {}", next * 100.0, trk.name));
        changed = true;
    }

    if norm.contains("vidro") || norm.contains("janela") || norm.contains("oclusao") || norm.contains("abafad") {
        let cur = dsp.window_occlusion_pct.unwrap_or(35.0);
        let next = if wants_less || norm.contains("abrir") {
            (cur - 25.0).max(0.0)
        } else {
            (cur + 22.0).clamp(40.0, 90.0)
        };
        dsp.occlusion_enabled = Some(next > 0.5);
        dsp.window_occlusion_pct = Some(next.round());
        notes.push(format!("Janela/Vidro {:.0}% em {}", next, trk.name));
        changed = true;
    }

    if norm.contains("estereo") || norm.contains("largo") || norm.contains("abertura") || norm.contains("width") {
        let cur = dsp.stereo_width.unwrap_or(1.0);
        let next = if wants_less || norm.contains("mono") || norm.contains("fechar") {
            (cur - 0.30).max(0.30)
        } else {
            (cur + 0.30).clamp(1.30, 1.85)
        };
        dsp.stereo_enabled = Some((next - 1.0).abs() > 0.02);
        dsp.stereo_width = Some((next * 100.0).round() / 100.0);
        notes.push(format!("Estéreo {:.0}% em {}", next * 100.0, trk.name));
        changed = true;
    }

    if norm.contains("calor")
        || norm.contains("warmth")
        || norm.contains("aveludad")
        || norm.contains("fita")
        || norm.contains("tape")
        || norm.contains("quente")
    {
        let cur = dsp.tape_warmth_pct.unwrap_or(15.0);
        let next = if wants_less {
            (cur - 25.0).max(0.0)
        } else {
            (cur + 25.0).clamp(25.0, 85.0)
        };
        dsp.warmth_enabled = Some(next > 0.5);
        dsp.tape_warmth_pct = Some(next.round());
        notes.push(format!("Tape Warmth {:.0}% em {}", next, trk.name));
        changed = true;
    }

    if norm.contains("de-click") || norm.contains("declick") || norm.contains("estalo") || norm.contains("clique") {
        let enable = !wants_less;
        dsp.de_clicker_enabled = Some(enable);
        notes.push(format!(
            "De-Clicker {} em {}",
            if enable { "ativado" } else { "desativado" },
            trk.name
        ));
        changed = true;
    }

    if norm.contains("autopan") || norm.contains("auto-pan") || norm.contains("movimento") {
        if wants_less {
            dsp.autopan_enabled = Some(false);
            dsp.wind_autopan_depth = Some(0.0);
        } else {
            dsp.autopan_enabled = Some(true);
            dsp.wind_autopan_hz = Some(dsp.wind_autopan_hz.unwrap_or(0.06).max(0.05));
            dsp.wind_autopan_depth = Some(dsp.wind_autopan_depth.unwrap_or(0.55).max(0.55));
        }
        notes.push(format!("Auto-Pan ajustado em {}", trk.name));
        changed = true;
    }

    if norm.contains("chiado") || norm.contains("agudo") || norm.contains("hiss") || norm.contains("aspero") {
        let cur_sh = dsp.anti_hiss_air_shelf_db.unwrap_or(-1.2);
        dsp.anti_hiss_air_shelf_db = Some((cur_sh - 1.5).max(-6.0));
        dsp.lowpass_hz = Some(dsp.lowpass_hz.unwrap_or(15000.0).min(10800.0));
        dsp.de_harsh_band_hz = Some(4200.0);
        dsp.de_harsh_cut_db = Some(-2.2);
        dsp.eq_enabled = Some(true);
        notes.push(format!("Conforto de agudos/anti-chiado aplicado em {}", trk.name));
        changed = true;
    }

    if changed {
        trk.dsp_chain = Some(dsp);
    }
    changed
}

fn track_matches_template(trk: &Track, tpl: &LayerTemplate) -> bool {
    let tid = trk.id.as_str();
    let tname = util::normalize_text(&trk.name);
    match tpl.key {
        "lareira" => tid.contains("fire") || tname.contains("lareira") || tname.contains("fogo"),
        "floresta" => {
            tid.contains("forest")
                || tid.contains("nature")
                || tname.contains("floresta")
                || tname.contains("nature")
                || tname.contains("grilo")
        }
        "agua" => tid.contains("water") || tname.contains("agua") || tname.contains("riacho"),
        "mar" => tid.contains("ocean") || tname.contains("mar") || tname.contains("onda"),
        "telhado" => tid.contains("roof") || tname.contains("telhado"),
        "barraca" => tid.contains("tent") || tname.contains("barraca"),
        "vento" => tid.contains("wind") || tname.contains("vent") || tname.contains("brisa"),
        "trovao" => trk.role == TrackRole::EventDrama || tname.contains("trovo"),
        "chuva_forte" => {
            tid.contains("heavy") || tname.contains("chuva forte") || tname.contains("chao") || tname.contains("densa")
        }
        "chuva" => trk.role == TrackRole::BaseAmbience || tname.contains("chuva"),
        _ => false,
    }
}

fn has_action_or_modifier_keyword(s: &str) -> bool {
    let kws = [
        "remov", "exclu", "tirar", "tire", "retir", "apag", "delet",
        "mutar", "mute", "silenci", "desmut", "ativar", "ligar",
        "adicion", "coloc", "inclu", "inser", "bota", "soma", "criar",
        "mais ", "menos ", "aument", "diminu", "reduz", "baix", "subir", "suav",
        "deixar", "deixe", "tornar", "puro", "sem filtro", "reverb", "vidro", "agudo", "chiado",
        "aconcheg", "dormir", "calmo", "foco", "meditar", "tempestade",
    ];
    kws.iter().any(|k| s.contains(k))
}

fn split_compound_clauses(text: &str) -> Vec<String> {
    let norm = util::normalize_text(text);
    let mut raw_parts: Vec<String> = Vec::new();
    for semi in norm.split(';') {
        let mut s = semi.trim().to_string();
        if s.is_empty() {
            continue;
        }
        // Protege expressões temporais "depois das/de/dos" antes de dividir conectores compostos
        for protected in [" depois das ", " depois dos ", " depois de "] {
            let ph = protected.replace(" depois ", " __DEPOIS_TIME__ ");
            s = s.replace(protected, &ph);
        }
        for sep in [" alem disso ", " e tambem ", " tambem ", " depois ", " mas "] {
            s = s.replace(sep, " | ");
        }
        s = s.replace("__DEPOIS_TIME__", "depois");
        let mut acc = String::new();
        let mut cursor = 0usize;
        while let Some(pos) = s[cursor..].find(" e ") {
            let abs = cursor + pos;
            let left_part = &s[..abs];
            let right_part = s[abs + 3..].trim();
            acc.push_str(&s[cursor..abs]);

            // Preserva "entre 4h e 6h", "das 2h e 4h" sem quebrar
            let inside_entre = left_part
                .rfind("entre ")
                .map(|ep| !has_action_or_modifier_keyword(&left_part[ep..]))
                .unwrap_or(false);

            let should_split = !inside_entre
                && (has_action_or_modifier_keyword(right_part)
                    || detect_requested_template(right_part).is_some());

            if should_split {
                raw_parts.push(acc.trim().to_string());
                acc.clear();
            } else {
                acc.push_str(" e ");
            }
            cursor = abs + 3;
        }
        acc.push_str(&s[cursor..]);
        for piece in acc.split('|') {
            let p = piece.trim();
            if !p.is_empty() {
                raw_parts.push(p.to_string());
            }
        }
    }

    // Se uma cláusula seguinte for só um elemento sem verbo (ex: "remover vento e lareira"), herda o verbo anterior
    let mut out: Vec<String> = Vec::with_capacity(raw_parts.len());
    let mut last_verb: Option<&'static str> = None;
    for part in raw_parts {
        let verb_now = if part.contains("remov") || part.contains("exclu") || part.contains("tirar") || part.contains("apag") {
            Some("remover")
        } else if part.contains("mutar") || part.contains("silenci") {
            Some("mutar")
        } else if part.contains("adicion") || part.contains("coloc") || part.contains("inclu") || part.contains("inser") {
            Some("adicionar")
        } else {
            None
        };
        if let Some(v) = verb_now {
            last_verb = Some(v);
            out.push(part);
        } else if !has_action_or_modifier_keyword(&part) && detect_requested_template(&part).is_some() {
            if let Some(v) = last_verb {
                out.push(format!("{} {}", v, part));
            } else {
                out.push(part);
            }
        } else {
            out.push(part);
        }
    }

    if out.is_empty() {
        vec![norm]
    } else {
        out
    }
}

/// Quantidade pedida logo antes de "trovões": "mais 4 trovões", "dois novos trovões".
fn thunder_count(norm: &str) -> Option<usize> {
    let words: Vec<&str> = norm.split_whitespace().collect();
    let at = words.iter().position(|word| word.starts_with("trov"))?;
    words[at.saturating_sub(2)..at].iter().rev().find_map(|word| match *word {
        "um" | "uma" => Some(1), "dois" | "duas" => Some(2), "tres" => Some(3), "quatro" => Some(4),
        "cinco" => Some(5), "seis" => Some(6), "sete" => Some(7), "oito" => Some(8), "nove" => Some(9), "dez" => Some(10),
        word => word.parse().ok().filter(|n| *n > 0),
    })
}

fn apply_single_clause(
    clause_norm: &str,
    edl: &mut Edl,
    paths: &AppPaths,
    applied_notes: &mut Vec<String>,
    preview_jump_sec: &mut Option<f64>,
) -> Result<()> {
    let total_dur = edl.total_duration_sec as f64;
    let time_span = parse_time_span_pt(clause_norm, total_dur);
    let req_tpl = detect_requested_template(clause_norm);

    let (tl_start, tl_end, span_jump) = match &time_span {
        Some(ParsedTimeSpan::Range { start, end, jump }) => (*start, *end, *jump),
        Some(ParsedTimeSpan::Anchor { at }) => (
            *at,
            (*at + 3600.0).min(total_dur).max((*at + 20.0).min(total_dur)),
            *at,
        ),
        None => (0.0, total_dur, 12.0),
    };

    // 1) Modo 100% Puro / Pass-Through sem filtros
    if clause_norm.contains("100% puro")
        || clause_norm.contains("sem filtro")
        || clause_norm.contains("som puro")
        || clause_norm.contains("pass-through")
        || clause_norm.contains("passthrough")
        || (clause_norm.contains("puro") && clause_norm.contains("deix"))
    {
        for trk in &mut edl.tracks {
            let mut dsp = trk.dsp_chain.clone().unwrap_or_default();
            dsp.bypass_all = Some(false);
            dsp.occlusion_enabled = Some(false);
            dsp.window_occlusion_pct = Some(0.0);
            dsp.warmth_enabled = Some(false);
            dsp.tape_warmth_pct = Some(0.0);
            dsp.eq_enabled = Some(false);
            dsp.eq_3band = None;
            dsp.lowpass_hz = None;
            dsp.anti_hiss_air_shelf_db = None;
            dsp.de_harsh_band_hz = None;
            dsp.de_harsh_cut_db = None;
            dsp.highpass_hz = Some(28.0);
            trk.dsp_chain = Some(dsp);
        }
        applied_notes.push("Modo 100% Puro (Pass-Through) aplicado em todas as camadas".into());
        if preview_jump_sec.is_none() {
            *preview_jump_sec = Some(12.0);
        }
        return Ok(());
    }

    // 2) Comandos globais de sensação / aconchego / sono / calma
    if req_tpl.is_none()
        && (clause_norm.contains("aconcheg")
            || clause_norm.contains("para dormir")
            || clause_norm.contains("dormir")
            || clause_norm.contains("mais calmo")
            || clause_norm.contains("relaxante"))
    {
        let target_sens = if clause_norm.contains("dormir") {
            "dormir_profundo"
        } else if clause_norm.contains("calmo") {
            "acalmar"
        } else {
            "relaxar"
        };
        edl.sensation = Some(target_sens.into());
        edl.target_lufs = (edl.target_lufs - 1.2).clamp(-22.0, -14.5);
        for trk in &mut edl.tracks {
            if trk.role == TrackRole::EventDrama || trk.role == TrackRole::SecondaryTexture {
                trk.gain_db = (trk.gain_db - 2.0).clamp(edl::TRACK_GAIN_MIN_DB, edl::TRACK_GAIN_MAX_DB);
            }
            let mut dsp = trk.dsp_chain.clone().unwrap_or_default();
            if clause_norm.contains("aconcheg") {
                dsp.warmth_enabled = Some(true);
                dsp.tape_warmth_pct = Some(dsp.tape_warmth_pct.unwrap_or(0.0).max(20.0));
            }
            dsp.anti_hiss_air_shelf_db = Some(dsp.anti_hiss_air_shelf_db.unwrap_or(0.0).min(-1.6));
            dsp.eq_enabled = Some(true);
            trk.dsp_chain = Some(dsp);
        }
        applied_notes.push(format!(
            "Mistura ajustada para '{}' ({:.1} LUFS, agudos suaves)",
            target_sens, edl.target_lufs
        ));
        if preview_jump_sec.is_none() {
            *preview_jump_sec = Some(12.0);
        }
        return Ok(());
    }

    let is_filter_only_phrase = clause_norm.contains("agudo")
        || clause_norm.contains("chiado")
        || clause_norm.contains("hiss")
        || clause_norm.contains("reverb")
        || clause_norm.contains("eco")
        || clause_norm.contains("vidro")
        || clause_norm.contains("oclusao")
        || clause_norm.contains("calor")
        || clause_norm.contains("warmth")
        || clause_norm.contains("autopan")
        || clause_norm.contains("auto-pan")
        || clause_norm.contains("filtro");

    let wants_delete = (clause_norm.contains("remov")
        || clause_norm.contains("exclu")
        || clause_norm.contains("tirar")
        || clause_norm.contains("tire")
        || clause_norm.contains("retir")
        || clause_norm.contains("apag")
        || clause_norm.contains("delet"))
        && !is_filter_only_phrase;

    let wants_mute = (clause_norm.contains("mutar")
        || clause_norm.contains("mute")
        || clause_norm.contains("silenci"))
        && !is_filter_only_phrase;

    let wants_unmute = clause_norm.contains("desmut")
        || clause_norm.contains("reativ")
        || clause_norm.contains("desilenci");

    // 3) Remoção real ou Mute
    if wants_delete || wants_mute || wants_unmute {
        if let Some(ref tpl) = req_tpl {
            let matching_ids: Vec<String> = edl
                .tracks
                .iter()
                .filter(|t| track_matches_template(t, tpl))
                .map(|t| t.id.clone())
                .collect();

            if !matching_ids.is_empty() {
                if wants_delete && edl.tracks.len() > matching_ids.len() {
                    let removed_names: Vec<String> = edl
                        .tracks
                        .iter()
                        .filter(|t| matching_ids.contains(&t.id))
                        .map(|t| t.name.clone())
                        .collect();
                    if preview_jump_sec.is_none() {
                        *preview_jump_sec = edl
                            .tracks
                            .iter()
                            .find(|t| matching_ids.contains(&t.id))
                            .and_then(|t| t.segments.first().map(|s| s.timeline_start_sec));
                    }
                    edl.tracks.retain(|t| !matching_ids.contains(&t.id));
                    applied_notes.push(format!("Faixa '{}' removida", removed_names.join(", ")));
                    return Ok(());
                } else {
                    for trk in &mut edl.tracks {
                        if matching_ids.contains(&trk.id) {
                            trk.mute = Some(!wants_unmute);
                            applied_notes.push(format!(
                                "Faixa '{}' {}",
                                trk.name,
                                if wants_unmute { "reativada" } else { "silenciada" }
                            ));
                            if preview_jump_sec.is_none() {
                                *preview_jump_sec = trk.segments.first().map(|s| s.timeline_start_sec);
                            }
                        }
                    }
                    return Ok(());
                }
            }
        }
    }

    // 4) Adicionar nova camada ou segmento temporal
    let wants_add = clause_norm.contains("adicion")
        || clause_norm.contains("coloc")
        || clause_norm.contains("coloq")
        || clause_norm.contains("acrescent")
        || clause_norm.contains("ponha")
        || clause_norm.contains("bote")
        || clause_norm.contains("inclu")
        || clause_norm.contains("inser")
        || clause_norm.contains("bota")
        || clause_norm.contains("soma")
        || clause_norm.contains("criar");

    let matched_existing = req_tpl
        .as_ref()
        .map(|tpl| edl.tracks.iter().any(|trk| track_matches_template(trk, tpl)))
        .unwrap_or(false);

    // "diminuir trovões" ou "sem vento" num áudio que não tem a camada: não é pedido para criá-la.
    let wants_less = clause_norm.split_whitespace().any(|word| matches!(word, "menos" | "sem")
        || ["diminu", "reduz", "abaix", "baix", "atenu", "suaviz"].iter().any(|stem| word.starts_with(stem)));
    if let Some(tpl) = req_tpl.as_ref().filter(|_| wants_less && !wants_add && !matched_existing) {
        anyhow::bail!("Este áudio não tem a camada “{}”, então não há o que diminuir.", tpl.track_name);
    }

    if wants_add || (req_tpl.is_some() && !matched_existing && !wants_delete && !wants_mute) {
        // v5: trovões viram eventos espalhados, nunca um clipe esticado por horas.
        if req_tpl.as_ref().map(|t| t.key == "trovao").unwrap_or(false) {
            let seed = edl.uniqueness_seed;
            let note = studio::add_thunder_events(&paths.catalog_db, edl, tl_start, tl_end, thunder_count(clause_norm), seed)?;
            applied_notes.push(note);
            if preview_jump_sec.is_none() {
                *preview_jump_sec = Some(span_jump);
            }
            return Ok(());
        }
        if let Some(ref tpl) = req_tpl {
            let existing_ids: HashSet<String> = edl
                .tracks
                .iter()
                .flat_map(|t| t.segments.iter().map(|s| s.source_clip_id.clone()))
                .collect();
            let mut pool = catalog::search_library(
                &paths.catalog_db,
                tpl.query,
                &[],
                Some(if tpl.key == "trovao" { 3.0 } else { 10.0 }),
                None,
                20,
            )?;
            if pool.is_empty() {
                pool = catalog::search_library(&paths.catalog_db, "", &[], Some(10.0), None, 20)?;
            }
            if let Some(chosen) = pool
                .iter()
                .find(|c| !existing_ids.contains(&c.clip_id))
                .or_else(|| pool.first())
                .cloned()
            {
                let s_end = chosen.duration_sec.max(if tpl.key == "trovao" {
                    0.5
                } else {
                    8.0_f64.min(chosen.duration_sec)
                });
                let seg_id = format!("seg_chat_{}_{}", edl.tracks.len() + 1, applied_notes.len() + 1);
                let mut auto_pts = None;
                if tl_end < total_dur - 1.0 {
                    let span = (tl_end - tl_start).max(10.0);
                    let fade_edge = (span * 0.08).clamp(4.0, 90.0);
                    auto_pts = Some(vec![
                        AutomationPoint { time_sec: tl_start, gain_db: 0.0, linear: None },
                        AutomationPoint { time_sec: (tl_end - fade_edge).max(tl_start), gain_db: 0.0, linear: None },
                        AutomationPoint { time_sec: tl_end, gain_db: -16.0, linear: None },
                    ]);
                }

                let new_seg = Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: seg_id,
                    source_clip_id: chosen.clip_id.clone(),
                    source_start_sec: 0.0,
                    source_end_sec: s_end,
                    timeline_start_sec: tl_start,
                    timeline_end_sec: tl_end.max((tl_start + 12.0).min(total_dur)),
                    remix_mode: if tpl.key == "trovao" {
                        RemixMode::OneShotEvent
                    } else {
                        RemixMode::AuditionSeamlessRemix
                    },
                    sub_slice_range_sec: if tpl.key == "trovao" {
                        None
                    } else {
                        clamp_sub_slice_range(s_end)
                    },
                    crossfade_ms: 1400,
                    transition_in_crossfade_ms: Some(4000),
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: Some(12),
                    segment_seed: Some(edl.uniqueness_seed.wrapping_add(edl.tracks.len() as u64 + 77)),
                    slack_variation_pct: Some(60.0),
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: Some([-0.8, 0.8]),
                    perlin_intensity_mod: Some(tpl.key != "trovao"),
                    automation_points: auto_pts,
                };

                if let Some(existing) = edl.tracks.iter_mut().find(|t| track_matches_template(t, tpl)) {
                    existing.segments.push(new_seg);
                    apply_dsp_adjustments(clause_norm, existing, applied_notes);
                    applied_notes.push(format!(
                        "Segmento '{}' adicionado em {} ({} → {})",
                        chosen.filename,
                        existing.name,
                        util::fmt_hms(tl_start),
                        util::fmt_hms(tl_end)
                    ));
                } else {
                    let mut trk_id = tpl.track_id.to_string();
                    if edl.tracks.iter().any(|t| t.id == trk_id) {
                        trk_id = format!("{}_{}", tpl.track_id, edl.tracks.len() + 1);
                    }
                    let mut new_trk = Track {
                        id: trk_id,
                        name: tpl.track_name.into(),
                        role: tpl.role.clone(),
                        color_token: Some(tpl.color.clone()),
                        gain_db: tpl.default_gain_db,
                        pan: tpl.default_pan,
                        mute: Some(false),
                        solo: Some(false), meander: None, gain_automation: None,
                        dsp_chain: Some((tpl.dsp)()),
                        segments: vec![new_seg],
                    };
                    apply_dsp_adjustments(clause_norm, &mut new_trk, applied_notes);
                    applied_notes.push(format!(
                        "Nova camada '{}' ({}) em {} → {}",
                        new_trk.name,
                        chosen.filename,
                        util::fmt_hms(tl_start),
                        util::fmt_hms(tl_end)
                    ));
                    edl.tracks.push(new_trk);
                }
                if preview_jump_sec.is_none() {
                    *preview_jump_sec = Some(span_jump);
                }
                return Ok(());
            }
        }
    }

    // 5) Ajustes de ganho, automação temporal e DSP em camadas existentes
    let wants_louder = clause_norm.contains("mais")
        || clause_norm.contains("fort")
        || clause_norm.contains("aument")
        || clause_norm.contains("subir")
        || clause_norm.contains("reforc");
    let wants_softer = clause_norm.contains("suav")
        || clause_norm.contains("reduz")
        || clause_norm.contains("diminu")
        || clause_norm.contains("baix")
        || clause_norm.contains("menos")
        || clause_norm.contains("calma");

    let has_dsp_kw = clause_norm.contains("reverb")
        || clause_norm.contains("eco")
        || clause_norm.contains("espac")
        || clause_norm.contains("sala")
        || clause_norm.contains("vidro")
        || clause_norm.contains("janela")
        || clause_norm.contains("oclusao")
        || clause_norm.contains("abafad")
        || clause_norm.contains("estereo")
        || clause_norm.contains("largo")
        || clause_norm.contains("abertura")
        || clause_norm.contains("width")
        || clause_norm.contains("calor")
        || clause_norm.contains("warmth")
        || clause_norm.contains("aveludad")
        || clause_norm.contains("fita")
        || clause_norm.contains("tape")
        || clause_norm.contains("quente")
        || clause_norm.contains("de-click")
        || clause_norm.contains("declick")
        || clause_norm.contains("estalo")
        || clause_norm.contains("clique")
        || clause_norm.contains("autopan")
        || clause_norm.contains("auto-pan")
        || clause_norm.contains("movimento")
        || clause_norm.contains("chiado")
        || clause_norm.contains("agudo")
        || clause_norm.contains("hiss")
        || clause_norm.contains("aspero");

    for trk in &mut edl.tracks {
        let matches_target = match req_tpl.as_ref() {
            Some(tpl) => {
                if tpl.key == "chuva_forte" && clause_norm.contains("chao") {
                    let tname = util::normalize_text(&trk.name);
                    trk.id.contains("ground") || tname.contains("chao") || tname.contains("densa") || tname.contains("exterior")
                } else {
                    track_matches_template(trk, tpl)
                }
            }
            None => {
                clause_norm.contains("chiado")
                    || clause_norm.contains("agudo")
                    || clause_norm.contains("hiss")
                    || trk.role == TrackRole::BaseAmbience
            }
        };
        if !matches_target {
            continue;
        }

        if has_dsp_kw {
            apply_dsp_adjustments(clause_norm, trk, applied_notes);
            if preview_jump_sec.is_none() {
                *preview_jump_sec = trk.segments.first().map(|s| s.timeline_start_sec);
            }
        }

        if (wants_louder || wants_softer)
            && !clause_norm.contains("chiado")
            && !clause_norm.contains("agudo")
            && !clause_norm.contains("hiss")
        {
            let is_pure_fx = (clause_norm.contains("reverb")
                || clause_norm.contains("vidro")
                || clause_norm.contains("estereo")
                || clause_norm.contains("calor")
                || clause_norm.contains("warmth"))
                && !clause_norm.contains("chuva")
                && !clause_norm.contains("trovo")
                && !clause_norm.contains("vent")
                && !clause_norm.contains("lareira");
            if !is_pure_fx {
                let delta: f64 = if wants_softer { -2.8 } else { 2.4 };
                match &time_span {
                    Some(ParsedTimeSpan::Anchor { at }) => {
                        let seg_idx = trk
                            .segments
                            .iter()
                            .position(|s| *at >= s.timeline_start_sec && *at <= s.timeline_end_sec)
                            .unwrap_or(0);
                        if let Some(seg) = trk.segments.get_mut(seg_idx) {
                            let t_mid = (*at).clamp(seg.timeline_start_sec, seg.timeline_end_sec);
                            let mut pts = seg.automation_points.take().unwrap_or_else(|| {
                                vec![
                                    AutomationPoint { time_sec: seg.timeline_start_sec, gain_db: 0.0, linear: None },
                                    AutomationPoint { time_sec: seg.timeline_end_sec, gain_db: 0.0, linear: None },
                                ]
                            });
                            let left = (t_mid - 600.0).max(seg.timeline_start_sec);
                            let right = (t_mid + 2400.0).min(seg.timeline_end_sec);
                            pts.push(AutomationPoint { time_sec: left, gain_db: 0.0, linear: None });
                            pts.push(AutomationPoint {
                                time_sec: t_mid,
                                gain_db: (delta * 1.25).clamp(-12.0, 5.5), linear: None
                            });
                            pts.push(AutomationPoint {
                                time_sec: (t_mid + 1200.0).min(right),
                                gain_db: delta.clamp(-12.0, 5.5), linear: None
                            });
                            pts.push(AutomationPoint { time_sec: right, gain_db: 0.0, linear: None });
                            pts.sort_by(|a, b| {
                                a.time_sec
                                    .partial_cmp(&b.time_sec)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            });
                            pts.dedup_by(|a, b| (a.time_sec - b.time_sec).abs() < 5.0);
                            seg.automation_points = Some(pts);
                            *preview_jump_sec = Some(t_mid);
                            applied_notes.push(format!(
                                "{} {} ({:+.1} dB) às {}",
                                trk.name,
                                if wants_softer { "suavizada" } else { "reforçada" },
                                delta,
                                util::fmt_hours_short(t_mid)
                            ));
                        }
                    }
                    Some(ParsedTimeSpan::Range { start, end, jump }) => {
                        let seg_idx = trk
                            .segments
                            .iter()
                            .position(|s| s.timeline_end_sec > *start && s.timeline_start_sec < *end)
                            .unwrap_or(0);
                        if let Some(seg) = trk.segments.get_mut(seg_idx) {
                            let s0 = start.max(seg.timeline_start_sec);
                            let s1 = end.min(seg.timeline_end_sec);
                            let mut pts = seg.automation_points.take().unwrap_or_default();
                            pts.push(AutomationPoint { time_sec: s0, gain_db: delta, linear: None });
                            pts.push(AutomationPoint { time_sec: s1, gain_db: delta, linear: None });
                            pts.sort_by(|a, b| {
                                a.time_sec
                                    .partial_cmp(&b.time_sec)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            });
                            pts.dedup_by(|a, b| (a.time_sec - b.time_sec).abs() < 5.0);
                            seg.automation_points = Some(pts);
                            if preview_jump_sec.is_none() {
                                *preview_jump_sec = Some(*jump);
                            }
                            applied_notes.push(format!(
                                "{} ({:+.1} dB) em {} → {}",
                                trk.name,
                                delta,
                                util::fmt_hms(s0),
                                util::fmt_hms(s1)
                            ));
                        }
                    }
                    None => {
                        trk.gain_db = (trk.gain_db + delta).clamp(edl::TRACK_GAIN_MIN_DB, edl::TRACK_GAIN_MAX_DB);
                        if preview_jump_sec.is_none() {
                            *preview_jump_sec = trk.segments.first().map(|s| s.timeline_start_sec);
                        }
                        applied_notes.push(format!(
                            "{} ajustada para {:.1} dB",
                            trk.name, trk.gain_db
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}

/// Processa instruções simples ou compostas em linguagem natural em português, aplica TODAS as cláusulas
/// em um único commit atômico de EDL, pré-aquece proxies SSD, re-audita QA e publica `ChatMsg`.
pub fn apply_chat_instruction(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    text: &str,
) -> Result<ChatMsg> {
    let mut st = load_project_state(paths, bundle)?;
    let mut edl = st
        .edl
        .take()
        .ok_or_else(|| anyhow!("EDL ainda não gerada para este projeto"))?;
    let old_edl = edl.clone();

    let clauses = split_compound_clauses(text);
    let mut applied_notes: Vec<String> = Vec::new();
    let mut preview_jump_sec: Option<f64> = None;

    for clause in &clauses {
        apply_single_clause(clause, &mut edl, paths, &mut applied_notes, &mut preview_jump_sec)?;
    }

    if applied_notes.is_empty() {
        return Err(anyhow!(NOT_UNDERSTOOD));
    }

    commit_chat_edit(paths, roots, bundle, st, &old_edl, edl, applied_notes, preview_jump_sec, "auditor_qa", None)
}


/// Valida, pré-aquece, recalibra, salva com histórico, re-audita e publica a resposta no chat.
#[allow(clippy::too_many_arguments)]
fn commit_chat_edit(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    st: ProjectState,
    old_edl: &Edl,
    mut edl: Edl,
    applied_notes: Vec<String>,
    preview_jump_sec: Option<f64>,
    agent_role: &str,
    reply: Option<String>,
) -> Result<ChatMsg> {
    let total_dur = edl.total_duration_sec as f64;
    edl::validate_edl(&mut edl, Some(&paths.catalog_db))?;
    prewarm_edl_cache(paths, roots, &edl);

    if let Ok(mut mixer) = ChunkedMixer::new(&edl, &paths.catalog_db, roots, Some(&paths.cache_dir)).map(ChunkedMixer::for_offline_render)
    {
        if let Ok(gain) = render::estimate_calibration_gain(&edl, &mut mixer) {
            edl.cached_calibration_gain = Some((gain * 10000.0).round() / 10000.0);
        }
    }

    save_edl_versioned(bundle, &edl)?;
    let _ = uniqueness::record_project_edl(&paths.catalog_db, &st.info.title, &edl);

    let jump = preview_jump_sec
        .unwrap_or(10.0)
        .clamp(0.0, (total_dur - 8.0).max(0.0));
    let qa = render::render_diagnostic_sample(&edl, &paths.catalog_db, roots, jump, 6.0)?;

    if let Some(mut rep) = load_project_state(paths,bundle)?.report {
        rep.qa_badge = Some(qa.clone());
        rep.layers_breakdown = build_layers_breakdown(&paths.catalog_db, &edl);
        // A timeline mudou: a medição da exportação anterior não vale mais.
        rep.export_measurement = None;
        rep.summary_md = strip_export_line(&rep.summary_md);
        save_report(bundle, &rep)?;
    }

    let base_diff = edl::compute_edl_diff(Some(old_edl), &edl);
    let diff_summary = if applied_notes.len() == 1 {
        format!("{} ({})", applied_notes[0], base_diff)
    } else {
        format!("{} ({})", applied_notes.join(" · "), base_diff)
    };

    let msg = ChatMsg {
        ts: util::now_iso(),
        kind: "agent".into(),
        agent_role: agent_role.into(),
        stage: "chat".into(),
        message: match reply.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => format!(
                "{}\n\nFeito: {}. ({:.1} LUFS, {:.1} dBTP)",
                r,
                applied_notes.join("; "),
                qa.integrated_lufs,
                qa.true_peak_dbtp
            ),
            None => format!(
                "Feito: {}. ({:.1} LUFS, {:.1} dBTP)",
                applied_notes.join("; "),
                qa.integrated_lufs,
                qa.true_peak_dbtp
            ),
        },
        progress_pct: Some(100.0),
        preview_jump_sec: Some(jump.round()),
        diff_summary: Some(diff_summary),
    };
    append_chat(bundle, &msg)?;
    Ok(msg)
}


// ======================= v5: chat que edita o áudio pronto =======================

/// Plano devolvido pelo modelo de IA: uma resposta curta + ações que o motor aplica.
#[derive(Deserialize, Debug, Default, Clone)]
pub struct ChatPlan {
    #[serde(default)]
    pub resposta: String,
    #[serde(default)]
    pub acoes: Vec<ChatAction>,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum ChatAction {
    /// Ajusta o volume de uma camada (relativo em dB ou valor absoluto).
    Volume {
        faixa: String,
        #[serde(default)]
        delta_db: Option<f64>,
        #[serde(default)]
        valor_db: Option<f64>,
    },
    Mudo {
        faixa: String,
        #[serde(default = "default_true")]
        mudo: bool,
    },
    Remover {
        faixa: String,
    },
    Pan {
        faixa: String,
        valor: f64,
    },
    AdicionarCamada {
        tipo: String,
        #[serde(default)]
        inicio_h: Option<f64>,
        #[serde(default)]
        fim_h: Option<f64>,
    },
    Trovoes {
        #[serde(default)]
        inicio_h: Option<f64>,
        #[serde(default)]
        fim_h: Option<f64>,
        #[serde(default)]
        quantidade: Option<usize>,
    },
    Efeito {
        faixa: String,
        #[serde(default)]
        abafar_pct: Option<f64>,
        #[serde(default)]
        reverb_pct: Option<f64>,
        #[serde(default)]
        largura: Option<f64>,
        #[serde(default)]
        agudos_db: Option<f64>,
    },
    Agente {
        papel: String,
    },
    NovaVariacao,
    /// Volume de uma camada só num trecho do vídeo (6.11.35): -60 dB = silêncio.
    Trecho {
        faixa: String,
        inicio_h: f64,
        fim_h: f64,
        ganho_db: f64,
    },
    /// Estica a camada por mais `minutos` a partir de onde ela termina (6.11.35).
    Estender {
        faixa: String,
        minutos: f64,
    },
    /// Frase simples para o intérprete local (ex.: "adicionar riacho de 2h a 5h").
    Comando {
        texto: String,
    },
}

/// Camadas que o chat sabe criar (as mesmas do intérprete local).
pub fn chat_layer_types() -> Vec<&'static str> {
    layer_templates().iter().map(|t| t.key).collect()
}

/// Resumo compacto da mistura para o modelo (cabe folgado em qualquer contexto).
pub fn mix_summary(edl: &Edl) -> String {
    let mut out = format!(
        "Duração: {} | Alvo: {:.1} LUFS | Modo fone: {}\nCamadas:\n",
        util::fmt_hms(edl.total_duration_sec as f64),
        edl.target_lufs,
        if edl.headphone_binaural.unwrap_or(false) { "ligado" } else { "desligado" }
    );
    for (n, t) in edl.tracks.iter().enumerate() {
        let first = t.segments.iter().map(|s| s.timeline_start_sec).fold(f64::INFINITY, f64::min);
        let last = t.segments.iter().map(|s| s.timeline_end_sec).fold(0.0, f64::max);
        let dsp = t.dsp_chain.clone().unwrap_or_default();
        out.push_str(&format!(
            "- #{} | id={} | nome=\"{}\" | volume={:+.1} dB | pan={:+.2} | {} | {} trecho(s) de {} a {} | abafar={:.0}% | reverb={:.0}%\n",
            n + 1,
            t.id,
            t.name,
            t.gain_db,
            t.pan,
            if t.mute.unwrap_or(false) { "MUDO" } else { "ativo" },
            t.segments.len(),
            if first.is_finite() { util::fmt_hms(first) } else { "-".into() },
            util::fmt_hms(last),
            dsp.window_occlusion_pct.unwrap_or(0.0),
            dsp.reverb_mix.unwrap_or(0.0) * 100.0
        ));
    }
    out
}

/// Prompt único usado com Claude, Codex ou Gemini.
pub fn build_chat_prompt(summary: &str, user_text: &str) -> String {
    format!(
        "Você é o engenheiro de mixagem do Audion Studio, que monta vídeos longos de chuva a partir das gravações do criador.\n\
         O áudio já foi montado. Transforme o pedido do criador em ações sobre a mistura abaixo.\n\n\
         MISTURA ATUAL\n{summary}\n\
         Tipos de camada que podem ser adicionados: {tipos}.\n\n\
         Responda SOMENTE com um JSON neste formato, sem texto fora dele:\n\
         {{\"resposta\": \"1 ou 2 frases em português dizendo o que mudou e em que horário ouvir\", \"acoes\": [ ... ]}}\n\n\
         Ações possíveis (\"faixa\" é o id da camada ou o número dela na timeline, como \"3\" para a camada #3; o criador chama as camadas pelo número):\n\
         {{\"acao\":\"volume\",\"faixa\":\"trk_fire\",\"delta_db\":3}}   (aumentar/diminuir; use delta_db entre -12 e +6; \"um pouco\" = 2, \"bem mais\" = 5)\n\
         {{\"acao\":\"volume\",\"faixa\":\"trk_fire\",\"valor_db\":-4}}  (volume exato, entre -48 e +6)\n\
         {{\"acao\":\"mudo\",\"faixa\":\"trk_wind\",\"mudo\":true}}\n\
         {{\"acao\":\"remover\",\"faixa\":\"trk_thunder\"}}\n\
         {{\"acao\":\"pan\",\"faixa\":\"trk_wind\",\"valor\":-0.4}}  (-1 esquerda .. +1 direita)\n\
         {{\"acao\":\"adicionar_camada\",\"tipo\":\"lareira\",\"inicio_h\":0,\"fim_h\":3}}  (sem horários = o vídeo todo)\n\
         {{\"acao\":\"trovoes\",\"inicio_h\":2,\"fim_h\":6,\"quantidade\":8}}  (trovões espalhados; sem horários = o vídeo todo)\n\
         {{\"acao\":\"efeito\",\"faixa\":\"trk_rain_base\",\"abafar_pct\":40,\"reverb_pct\":15,\"largura\":1.2,\"agudos_db\":-2}}  (só os campos que mudam)\n\
         {{\"acao\":\"agente\",\"papel\":\"microeventos\"}}  (papéis: espacializador, microeventos, movimento_lento, nivelador = alisa saltos de volume)\n\
         {{\"acao\":\"trecho\",\"faixa\":\"2\",\"inicio_h\":5,\"fim_h\":7,\"ganho_db\":-60}}  (volume só naquele horário: -60 = parar/silêncio, -6 = mais leve, +4 = mais forte; uma narrativa vira várias ações trecho em sequência)\n\
         {{\"acao\":\"estender\",\"faixa\":\"2\",\"minutos\":30}}  (a camada continua por mais N minutos a partir de onde termina)\n\
         {{\"acao\":\"nova_variacao\"}}  (só se o criador pedir um vídeo totalmente novo)\n\n\
         Regras: mexa só no que foi pedido; prefira ajustar camadas existentes a criar novas (\"aumentar a lareira\" é volume na camada de lareira, não uma camada nova); \
         se o pedido for impossível com estas ações, devolva \"acoes\": [] e explique na resposta.\n\n\
         PEDIDO DO CRIADOR\n{user_text}",
        summary = summary,
        tipos = chat_layer_types().join(", "),
        user_text = user_text.trim()
    )
}

/// Extrai o JSON do plano mesmo que o modelo coloque texto ou ``` em volta.
pub fn parse_chat_plan(text: &str) -> Result<ChatPlan> {
    let start = text.find('{').ok_or_else(|| anyhow!("o modelo não devolveu um plano"))?;
    let end = text.rfind('}').ok_or_else(|| anyhow!("o modelo não devolveu um plano"))?;
    if end <= start {
        return Err(anyhow!("o modelo não devolveu um plano"));
    }
    let plan: ChatPlan = serde_json::from_str(&text[start..=end])
        .map_err(|e| anyhow!("plano do modelo inválido: {}", e))?;
    Ok(plan)
}

/// Encontra a camada pelo id, pelo nome ou pelo tipo (lareira, vento...).
/// Ganho fixo entre `a` e `b` com rampas curtas, mantendo a automação de fora do trecho.
fn shape_span(points: Option<Vec<AutomationPoint>>, a: f64, b: f64, gain_db: f64) -> Vec<AutomationPoint> {
    let ramp = ((b - a) / 4.0).clamp(1.0, 20.0);
    let old = points.unwrap_or_default();
    let before = crate::remix::evaluate_automation_db(Some(&old), a - ramp);
    let after = crate::remix::evaluate_automation_db(Some(&old), b + ramp);
    let mut pts: Vec<AutomationPoint> = old.into_iter().filter(|p| p.time_sec < a - ramp || p.time_sec > b + ramp).collect();
    for (time_sec, gain_db) in [(a - ramp, before), (a, gain_db), (b, gain_db), (b + ramp, after)] {
        pts.push(AutomationPoint { time_sec: time_sec.max(0.0), gain_db, linear: None });
    }
    pts.sort_by(|x, y| x.time_sec.total_cmp(&y.time_sec));
    pts
}

/// Edição numérica usada pelo menu da timeline, sem passar pelo chat.
pub fn extend_layer(edl: &mut Edl, track_id: &str, target: f64) -> Result<()> {
    let t = edl.tracks.iter_mut().find(|t| t.id == track_id).context("Camada não encontrada.")?;
    let last = t.segments.iter().enumerate().max_by(|a,b| a.1.timeline_end_sec.total_cmp(&b.1.timeline_end_sec))
        .map(|(i,_)| i).context("Camada vazia.")?;
    anyhow::ensure!(target.is_finite() && target <= edl.total_duration_sec as f64 && target > t.segments[last].timeline_end_sec,
        "Escolha um fim posterior ao último clipe e dentro da duração do projeto.");
    extend_track(t, last, target)?;
    edl.cached_calibration_gain = None;
    Ok(())
}

/// Leva a camada até `target`: gravação direta é repetida em cópias; som recriado só estica.
fn extend_track(track: &mut Track, last: usize, target: f64) -> Result<()> {
    let seg = track.segments[last].clone();
    if seg.remix_mode != RemixMode::Direct {
        let clip = &mut track.segments[last];
        if let Some(trim) = &mut clip.playback_trim {
            trim.duration_sec = trim.duration_sec.max(trim.offset_sec + target - clip.timeline_start_sec);
        }
        if clip.remix_mode == RemixMode::OneShotEvent {
            clip.remix_mode = RemixMode::SourceLoop;
        }
        clip.timeline_end_sec = target;
        return Ok(());
    }
    let len = seg.timeline_end_sec - seg.timeline_start_sec;
    let mut start = seg.timeline_end_sec;
    anyhow::ensure!(len > 0. && (target - start) / len <= 2048., "Trecho curto demais para tantas cópias. Mescle um trecho maior.");
    while start < target - 0.000001 {
        let end = (start + len).min(target);
        let shift = start - seg.timeline_start_sec;
        track.segments.push(Segment {
            segment_id: format!("seg_ext_{}", Uuid::new_v4().simple()),
            timeline_start_sec: start,
            timeline_end_sec: end,
            source_end_sec: seg.source_start_sec + (end - start),
            automation_points: seg.automation_points.as_ref()
                .map(|pts| pts.iter().map(|p| AutomationPoint { time_sec: p.time_sec + shift, gain_db: p.gain_db, linear: None }).collect()),
            ..seg.clone()
        });
        start = end;
    }
    Ok(())
}

/// Número da faixa como aparece na timeline (6.11.35): "3", "#3", "camada 3", "faixa 3".
fn track_number(norm: &str) -> Option<usize> {
    norm.trim().trim_start_matches('#').trim_start_matches("camada").trim_start_matches("faixa").trim().parse().ok()
}

fn resolve_track_index(edl: &Edl, faixa: &str) -> Option<usize> {
    if let Some(i) = edl.tracks.iter().position(|t| t.id == faixa) {
        return Some(i);
    }
    let norm = util::normalize_text(faixa);
    if let Some(n) = track_number(&norm) {
        return (1..=edl.tracks.len()).contains(&n).then(|| n - 1);
    }
    if let Some(i) = edl
        .tracks
        .iter()
        .position(|t| util::normalize_text(&t.name).contains(&norm) || norm.contains(&util::normalize_text(&t.name)))
    {
        return Some(i);
    }
    let tpl = detect_requested_template(&norm)?;
    edl.tracks.iter().position(|t| track_matches_template(t, &tpl))
}

/// Resultado de aplicar um plano: a mensagem publicada e pedidos que rodam depois de salvar.
pub struct ChatPlanOutcome {
    pub message: ChatMsg,
    pub agents_to_run: Vec<String>,
    pub wants_new_variation: bool,
}

/// Aplica o plano do modelo sobre a EDL ativa (tudo ou nada) e publica a resposta.
pub fn apply_chat_plan(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    plan: &ChatPlan,
    agent_role: &str,
) -> Result<ChatPlanOutcome> {
    let mut st = load_project_state(paths, bundle)?;
    let mut edl = st
        .edl
        .take()
        .ok_or_else(|| anyhow!("EDL ainda não gerada para este projeto"))?;
    let old_edl = edl.clone();
    let total_dur = edl.total_duration_sec as f64;
    let mut notes: Vec<String> = Vec::new();
    let mut jump: Option<f64> = None;
    let mut agents = Vec::new();
    let mut new_var = false;
    let hours = |h: Option<f64>, default: f64| h.map(|x| (x * 3600.0).clamp(0.0, total_dur)).unwrap_or(default);

    for a in &plan.acoes {
        match a {
            ChatAction::Volume { faixa, delta_db, valor_db } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                let t = &mut edl.tracks[i];
                let before = t.gain_db;
                t.gain_db = match (valor_db, delta_db) {
                    (Some(v), _) => *v,
                    (None, Some(d)) => before + d.clamp(-24.0, 12.0),
                    _ => before,
                }
                .clamp(edl::TRACK_GAIN_MIN_DB, edl::TRACK_GAIN_MAX_DB);
                notes.push(format!("{} de {:+.1} para {:+.1} dB", t.name, before, t.gain_db));
            }
            ChatAction::Mudo { faixa, mudo } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                edl.tracks[i].mute = Some(*mudo);
                notes.push(format!("{} {}", edl.tracks[i].name, if *mudo { "em mudo" } else { "ativada" }));
            }
            ChatAction::Remover { faixa } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                if edl.tracks.len() <= 1 {
                    return Err(anyhow!("não dá para remover a única camada"));
                }
                let t = edl.tracks.remove(i);
                notes.push(format!("{} removida", t.name));
            }
            ChatAction::Pan { faixa, valor } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                edl.tracks[i].pan = valor.clamp(-1.0, 1.0);
                notes.push(format!("{} no pan {:+.2}", edl.tracks[i].name, edl.tracks[i].pan));
            }
            ChatAction::AdicionarCamada { tipo, inicio_h, fim_h } => {
                let a_h = inicio_h.unwrap_or(0.0).max(0.0);
                let b_h = fim_h.unwrap_or(total_dur / 3600.0).max(a_h + 0.05);
                let clause = util::normalize_text(&format!("adicionar {} de {}h a {}h", tipo, fmt_h(a_h), fmt_h(b_h)));
                let n0 = notes.len();
                apply_single_clause(&clause, &mut edl, paths, &mut notes, &mut jump)?;
                if notes.len() == n0 {
                    return Err(anyhow!("não consegui criar a camada '{}'", tipo));
                }
            }
            ChatAction::Trovoes { inicio_h, fim_h, quantidade } => {
                let a = hours(*inicio_h, 0.0);
                let b = hours(*fim_h, total_dur);
                let seed = edl.uniqueness_seed;
                notes.push(studio::add_thunder_events(&paths.catalog_db, &mut edl, a, b, *quantidade, seed)?);
                jump.get_or_insert(a + 60.0);
            }
            ChatAction::Efeito { faixa, abafar_pct, reverb_pct, largura, agudos_db } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                let t = &mut edl.tracks[i];
                let c = t.dsp_chain.get_or_insert_with(DspChain::default);
                let mut parts = Vec::new();
                if let Some(v) = abafar_pct {
                    c.window_occlusion_pct = Some(v.clamp(0.0, 100.0));
                    c.occlusion_enabled = Some(*v > 0.5);
                    parts.push(format!("abafar {:.0}%", v));
                }
                if let Some(v) = reverb_pct {
                    c.reverb_mix = Some((v / 100.0).clamp(0.0, 1.0));
                    c.reverb_enabled = Some(*v > 0.2);
                    parts.push(format!("reverb {:.0}%", v));
                }
                if let Some(v) = largura {
                    c.stereo_width = Some(v.clamp(0.0, 2.0));
                    parts.push(format!("largura {:.2}", v));
                }
                if let Some(v) = agudos_db {
                    let eq = c.eq_3band.get_or_insert_with(Default::default);
                    eq.high_db = Some(v.clamp(-12.0, 6.0));
                    c.eq_enabled = Some(true);
                    parts.push(format!("agudos {:+.1} dB", v));
                }
                c.bypass_all = Some(false);
                notes.push(format!("{}: {}", t.name, parts.join(", ")));
            }
            ChatAction::Agente { papel } => {
                if STUDIO_AGENTS.iter().any(|(r, _)| r == papel) {
                    agents.push(papel.clone());
                }
            }
            ChatAction::NovaVariacao => new_var = true,
            ChatAction::Trecho { faixa, inicio_h, fim_h, ganho_db } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                let (a, b) = (hours(Some(*inicio_h), 0.0), hours(Some(*fim_h), total_dur));
                if b - a < 1.0 {
                    return Err(anyhow!("trecho vazio na camada '{}'", faixa));
                }
                let gain = ganho_db.clamp(-60.0, 6.0);
                let t = &mut edl.tracks[i];
                for seg in t.segments.iter_mut().filter(|s| s.timeline_end_sec > a && s.timeline_start_sec < b) {
                    seg.automation_points = Some(shape_span(seg.automation_points.take(), a, b, gain));
                }
                notes.push(format!("{}: {} de {} a {}", t.name,
                    if gain <= -40.0 { "silêncio".to_string() } else { format!("{:+.1} dB", gain) },
                    util::fmt_hours_short(a), util::fmt_hours_short(b)));
                jump.get_or_insert(a);
            }
            ChatAction::Estender { faixa, minutos } => {
                let i = resolve_track_index(&edl, faixa).ok_or_else(|| anyhow!("camada '{}' não existe", faixa))?;
                let t = &mut edl.tracks[i];
                let last = t.segments.iter().enumerate()
                    .max_by(|x, y| x.1.timeline_end_sec.total_cmp(&y.1.timeline_end_sec)).map(|(k, _)| k)
                    .ok_or_else(|| anyhow!("a camada '{}' está vazia", t.name))?;
                let end = t.segments[last].timeline_end_sec;
                let target = (end + minutos.clamp(1.0, 600.0) * 60.0).min(total_dur);
                if target - end < 1.0 {
                    return Err(anyhow!("a camada '{}' já vai até o fim do vídeo", t.name));
                }
                extend_track(t, last, target)?;
                notes.push(format!("{} estendida até {}", t.name, util::fmt_hours_short(target)));
                jump.get_or_insert(end);
            }
            ChatAction::Comando { texto } => {
                let n0 = notes.len();
                for clause in split_compound_clauses(texto) {
                    apply_single_clause(&clause, &mut edl, paths, &mut notes, &mut jump)?;
                }
                if notes.len() == n0 {
                    return Err(anyhow!("não entendi o comando '{}'", texto));
                }
            }
        }
    }

    if notes.is_empty() {
        // Nada a mudar na mistura: publica só a resposta (ou o pedido de agente/variação).
        let msg = ChatMsg {
            ts: util::now_iso(),
            kind: "agent".into(),
            agent_role: agent_role.into(),
            stage: "chat".into(),
            message: if plan.resposta.trim().is_empty() {
                "Não encontrei nada para mudar com esse pedido.".into()
            } else {
                plan.resposta.trim().to_string()
            },
            progress_pct: Some(100.0),
            preview_jump_sec: None,
            diff_summary: None,
        };
        append_chat(bundle, &msg)?;
        return Ok(ChatPlanOutcome { message: msg, agents_to_run: agents, wants_new_variation: new_var });
    }

    let msg = commit_chat_edit(
        paths,
        roots,
        bundle,
        st,
        &old_edl,
        edl,
        notes,
        jump,
        agent_role,
        Some(plan.resposta.clone()),
    )?;
    Ok(ChatPlanOutcome { message: msg, agents_to_run: agents, wants_new_variation: new_var })
}

fn fmt_h(h: f64) -> String {
    let whole = h.floor();
    let mins = ((h - whole) * 60.0).round();
    if mins >= 1.0 {
        format!("{}h{:02}", whole as u64, mins as u64)
    } else {
        format!("{}", whole as u64)
    }
}

/// Palavras que identificam gravações de vento de verdade (não chuva com "wind" no meio).
const WIND_WORDS: &[&str] = &["vento", "ventos", "ventania", "wind", "winds", "windy", "breeze", "brisa", "gust", "gusts", "rajada", "rajadas", "howling", "viento", "vientos", "rafaga", "rafagas"];

/// Erro do intérprete local quando não reconhece o pedido (nada é alterado).
pub const NOT_UNDERSTOOD: &str = "NAO_ENTENDI";

/// Agentes que podem ser executados sozinhos (UI, chat ou MCP), sem refazer o vídeo inteiro.
pub const STUDIO_AGENTS: &[(&str, &str)] = &[
    ("revisor", "Revisor: resume os vídeos anteriores e o que não repetir"),
    ("espacializador", "Espacializador: cria uma nova narrativa de movimento no espaço"),
    ("microeventos", "Microeventos: sorteia novos eventos raros (goteiras, madeira, pássaros...)"),
    ("movimento_lento", "Movimento lento: novo drift espectral de 10–40 min"),
    ("auditor_originalidade", "Auditor de originalidade: mede repetição contra vídeos anteriores"),
    ("nivelador", "Nivelador: mede o volume a cada 15 min e alisa saltos (e checa a fase)"),
];

fn agent_chat(bundle: &Path, role: &str, stage: &str, message: String) -> Result<()> {
    append_chat(
        bundle,
        &ChatMsg {
            ts: util::now_iso(),
            kind: "agent".into(),
            agent_role: role.into(),
            stage: stage.into(),
            message,
            progress_pct: Some(100.0),
            preview_jump_sec: None,
            diff_summary: None,
        },
    )
}

/// Executa UM agente do estúdio sobre o projeto ativo e devolve o que ele fez.
pub fn run_studio_agent(paths: &AppPaths, roots: &[String], bundle: &Path, role: &str) -> Result<String> {
    run_studio_agent_reporting(paths, roots, bundle, role, &|_, _| {})
}

/// `run_studio_agent` avisando o andamento (feito, total) quando o agente mede o vídeo.
pub fn run_studio_agent_reporting(paths: &AppPaths, roots: &[String], bundle: &Path, role: &str, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<String> {
    catalog::limited(chosen_ids(paths, roots, bundle)?, || studio_agent(paths, roots, bundle, role, progress))
}

fn studio_agent(paths: &AppPaths, roots: &[String], bundle: &Path, role: &str, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<String> {
    let st = load_project_state(paths, bundle)?;
    let info = st.info.clone();
    let digest = crate::memory::channel_history(paths, &info.project_id)?;

    if role == "revisor" {
        let mut msg = digest.summary.clone();
        if !digest.recent_stories.is_empty() {
            msg.push_str(&format!(
                " Histórias espaciais recentes: {}.",
                digest.recent_stories.iter().take(4).cloned().collect::<Vec<_>>().join("; ")
            ));
        }
        if !digest.recent_event_kinds.is_empty() {
            let mut ev: Vec<(&String, &u32)> = digest.recent_event_kinds.iter().collect();
            ev.sort_by(|a, b| b.1.cmp(a.1));
            msg.push_str(&format!(
                " Microeventos mais usados: {}.",
                ev.iter().take(4).map(|(k, n)| format!("{} ({}x)", k, n)).collect::<Vec<_>>().join(", ")
            ));
        }
        agent_chat(bundle, "revisor", "review", msg.clone())?;
        return Ok(msg);
    }

    let mut edl = st.edl.ok_or_else(|| anyhow!("EDL ainda não gerada para este projeto"))?;

    if role == "auditor_originalidade" {
        let rep = creative::audit_originality(&paths.catalog_db, &edl, &digest, &crate::memory::originality_rules(paths, &digest.channel_id)?)?;
        let msg = rep.notes.join(" ");
        agent_chat(bundle, "auditor_originalidade", "originality", msg.clone())?;
        if let Some(mut r) = st.report {
            r.originality = Some(rep);
            let _ = save_report(bundle, &r);
        }
        return Ok(msg);
    }

    // Os demais agentes trabalham com uma proposta nova só para a parte deles.
    let mut brief = edl.creative_brief.clone().unwrap_or_else(|| {
        creative::choose_brief(info.uniqueness_seed, 0, 5, &digest, 8)
    });
    let take: u32 = rand::thread_rng().gen_range(1..=u32::MAX / 2);
    let fresh = creative::choose_brief(info.uniqueness_seed ^ take as u64, take, 5, &digest, 12);
    let plan = info.scene_plan.clone();
    let excluded: Vec<String> = plan.as_ref().map(|p| p.excluded_elements.clone()).unwrap_or_default();
    let env_mode = plan.as_ref().map(|p| p.environment_mode.clone()).unwrap_or_else(|| "outdoor".into());
    let sensation = edl.sensation.clone().unwrap_or_else(|| "relaxar".into());

    let msg = match role {
        "espacializador" => {
            brief.spatial_paths = fresh.spatial_paths.clone();
            brief.thunder_side_bias = fresh.thunder_side_bias;
            brief.seed = fresh.seed;
            brief.variation = fresh.variation;
            for t in &mut edl.tracks {
                if let Some(c) = t.dsp_chain.as_mut() {
                    if t.id != studio::MICRO_TRACK_ID {
                        c.pan_automation = None;
                        c.distance_automation = None;
                    }
                }
            }
            let stories = studio::apply_spatial_paths(&mut edl, &brief);
            studio::place_thunder_in_space(&mut edl, &brief, None);
            format!("Nova narrativa espacial: {}.", if stories.is_empty() { "camadas fixas".into() } else { stories.join("; ") })
        }
        "microeventos" => {
            brief.micro_event_kinds = fresh.micro_event_kinds.clone();
            brief.micro_events_per_hour = fresh.micro_events_per_hour;
            brief.seed = fresh.seed;
            brief.variation = fresh.variation;
            let built = studio::build_micro_events_track(
                &paths.catalog_db,
                &edl,
                &brief,
                &studio::MicroEventContext { environment_mode: &env_mode, sensation: &sensation, excluded: &excluded },
            )?;
            match built {
                Some((trk, labels)) => {
                    let n = trk.segments.len();
                    studio::upsert_micro_track(&mut edl, Some(trk));
                    format!("{} microeventos novos: {}.", n, labels.join(", "))
                }
                None => {
                    studio::upsert_micro_track(&mut edl, None);
                    "Nenhum clipe de microevento compatível no acervo para esta cena.".into()
                }
            }
        }
        "nivelador" => {
            let before = edl.clone();
            let r = studio::level_loudness(&mut edl, &paths.catalog_db, roots, Some(&paths.cache_dir), progress)?;
            if let Ok(mut mixer) = ChunkedMixer::new(&edl, &paths.catalog_db, roots, Some(&paths.cache_dir)).map(ChunkedMixer::for_offline_render) {
                if let Ok(gain) = render::estimate_calibration_gain(&edl, &mut mixer) {
                    edl.cached_calibration_gain = Some((gain * 10000.0).round() / 10000.0);
                }
            }
            format!("{}\n{}", r.summary, studio::describe_level_changes(&before, &edl))
        }
        "movimento_lento" => {
            brief.drift_depth_db = fresh.drift_depth_db;
            brief.seed = fresh.seed;
            brief.variation = fresh.variation;
            studio::apply_slow_drift(&mut edl, &brief);
            format!("Novo movimento lento: até {:.1} dB em ciclos de 10–40 min.", brief.drift_depth_db)
        }
        other => return Err(anyhow!("agente desconhecido: {}", other)),
    };

    edl.schema_version = "4.0.0".into();
    edl.creative_brief = Some(brief.clone());
    edl::validate_edl(&mut edl, Some(&paths.catalog_db))?;
    prewarm_edl_cache(paths, roots, &edl);
    save_edl_versioned(bundle, &edl)?;
    let _ = uniqueness::record_project_edl(&paths.catalog_db, &info.title, &edl);
    let _ = creative::record_brief(&paths.catalog_db, &info.project_id, &info.title, &brief);
    agent_chat(bundle, role, "agent", msg.clone())?;
    Ok(msg)
}

/// Liga/desliga o modo fone (crossfeed binaural) da EDL ativa.
/// Acima disto (8 kHz para cima em relação ao som todo) a gravação conta como chiada.
pub(crate) const HISS_AIR_DB: f64 = -7.5;

pub fn set_headphone_mode(bundle: &Path, enabled: bool) -> Result<Edl> {
    let raw = std::fs::read(bundle.join("edl.json"))?;
    let mut edl: Edl = serde_json::from_slice(&raw)?;
    edl.headphone_binaural = if enabled { Some(true) } else { None };
    edl.headphone_bs2b = edl.headphone_binaural;
    save_edl_versioned(bundle, &edl)?;
    Ok(edl)
}

/// Descrição sonora local (sem IA), montada a partir do ScenePlan. Usada quando o Claude não
/// está disponível; o usuário edita o texto do mesmo jeito.
pub fn local_sound_description(plan: &ScenePlan, title: &str) -> String {
    let lugar = match plan.environment_mode.as_str() {
        "indoor" => "dentro de casa, ouvindo a chuva do lado de fora da janela",
        "sheltered" => "abrigado, com a chuva caindo bem perto, sobre a cobertura",
        _ => "ao ar livre, no meio da chuva",
    };
    let mut parts = vec![format!(
        "\"{}\": o ouvinte está {}. {}",
        title.trim(),
        lugar,
        plan.acoustic_summary.trim()
    )];
    if !plan.included_elements.is_empty() {
        parts.push(format!("Incluir: {}.", plan.included_elements.join(", ").replace('_', " ")));
    }
    if !plan.excluded_elements.is_empty() {
        parts.push(format!(
            "{}.",
            plan.excluded_elements
                .iter()
                .map(|e| format!("sem {}", e.replace('_', " ")))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !plan.act_blueprint.is_empty() {
        parts.push(format!("Evolução: {}.", plan.act_blueprint.join(" → ")));
    }
    parts.push(format!("Sensação: {}.", plan.suggested_sensation.replace('_', " ")));
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_span_holds_the_gain_inside_and_keeps_the_rest() {
        let pts = shape_span(None, 3600.0, 7200.0, -60.0);
        let at = |t: f64| crate::remix::evaluate_automation_db(Some(&pts), t);
        assert!(at(0.0).abs() < 1e-9 && at(10_000.0).abs() < 1e-9);
        assert!((at(5000.0) + 60.0).abs() < 1e-9);
        let again = shape_span(Some(pts.clone()), 7200.0, 9000.0, 4.0);
        let at2 = |t: f64| crate::remix::evaluate_automation_db(Some(&again), t);
        assert!((at2(5000.0) + 60.0).abs() < 1e-9, "o trecho anterior foi apagado");
        assert!((at2(8000.0) - 4.0).abs() < 1e-9);
    }

    /// Frases tiradas de projetos reais em que a 3.7 errava a cena.
    #[test]
    fn scene_reads_real_negations_and_metaphors() {
        let read = |text: &str| parse_exclusions_and_inclusions(&util::normalize_text(text));
        for (text, excluded) in [
            ("Alguns escorridos, sem encobrir a água batendo nas agulhas.", vec![]),
            ("Os filetes descem sem interromper o ruído da mata.", vec![]),
            ("Nenhum trovão pode soar perto.", vec![]),
            ("Quase nenhum trovão. Quase sem trovão.", vec![]),
            ("Sem trovões, música, vozes ou veículos. Vento leve.", vec!["trovao", "carro"]),
            ("Nenhum som de carro, sirene ou voz deve aparecer.", vec!["carro", "sirene"]),
            ("Não há tempestade rondando nem trovão.", vec!["trovao"]),
            ("Chuva sem mar e sem vento audível.", vec!["mar", "vento"]),
            ("Chuva no quarto. Evitar trovoadas.", vec!["trovao"]),
            ("Lluvia fuerte en el techo, sin truenos ni viento.", vec!["trovao", "vento"]),
            ("Rain on the roof without thunder.", vec!["trovao"]),
            ("Sem trovões, chuva forte e constante.", vec!["trovao"]),
        ] {
            assert_eq!(read(text).1, excluded, "{text}");
        }
        let included = read("Chuva no vidro. Uma trovoada passa em ondas lentas e a água escorre.").0;
        assert_eq!(included, ["chuva_suave", "trovao"]);
        // O rodízio do canal cita pastas do acervo, não sons da cena.
        assert_eq!(read("chuva na janela. Variar as tomadas mais frequentes de chuva com agua, chuva forte com trovoada").0, ["chuva_suave"]);
        let place = |title: &str, text: &str| analyze_scene_brief(None, Some(title), Some(text), None, None).environment_mode;
        assert_eq!(place("Durma com chuva no vidro do carro", "Dá para sentir o tamanho do espaço aberto lá fora."), "indoor");
        assert_eq!(place("Chuva forte no asfalto da rua", "Olhando as janelas amarelas da casa em frente."), "outdoor");
        assert_eq!(place("Durma melhor", "O LUGAR\nVocê está sob o telhado."), "sheltered");
    }

    #[test]
    fn track_number_reads_how_the_creator_names_a_layer() {
        assert_eq!(track_number("3"), Some(3));
        assert_eq!(track_number("#12"), Some(12));
        assert_eq!(track_number(&util::normalize_text("Camada 4")), Some(4));
        assert_eq!(track_number(&util::normalize_text("faixa 2")), Some(2));
        assert_eq!(track_number("trk_rain_base"), None);
        assert_eq!(track_number("vento"), None);
    }

    #[test]
    fn home_window_follows_the_act_energy_and_avoids_repeating() {
        // 180 s: primeira metade calma (-32 dB, sem gotas fortes), segunda cheia (-20 dB).
        let sections = (0..90).map(|i| {
            let loud = i >= 45;
            crate::analysis::SectionStat { start: i as f64 * 2.0, end: i as f64 * 2.0 + 2.0,
                level_db: if loud { -20.0 } else { -32.0 } + (i % 7) as f64 * 0.1,
                bright_db: -12.0, activity: if loud { 0.4 } else { 0.0 } }
        }).collect();
        let ana = ClipDetailedAnalysis {
            clip_id: "c".into(), filename: "rain.wav".into(), category: "chuva".into(), duration_sec: 180.0,
            sample_rate: 48000, channels: 2, integrated_lufs: -24.0, true_peak_dbtp: -3.0, noise_floor_dbfs: -60.0,
            spectral_centroid_hz: 3000.0, transient_density: 5.0, loop_suitability: 0.9, recommended_slices: vec![],
            clean_for_layering: true, clean_zones: vec![[0.0, 180.0]], band_sub_db: -20.0, band_warm_db: -6.0,
            band_presence_db: -12.0, band_air_db: -20.0, stereo_width_est: 0.4, has_clicks: false, sections,
        };
        let calm = home_window(Some(&ana), 180.0, ActTarget { energy: 0.0, bright: None }, &[]).unwrap();
        let full = home_window(Some(&ana), 180.0, ActTarget { energy: 1.0, bright: None }, &[]).unwrap();
        assert!(calm[1] <= 92.0, "ato calmo deveria morar na metade calma: {calm:?}");
        assert!(full[0] >= 88.0, "ato cheio deveria morar na metade cheia: {full:?}");
        assert!(calm[1] - calm[0] >= 30.0);
        let again = home_window(Some(&ana), 180.0, ActTarget { energy: 0.0, bright: None }, &[calm]).unwrap();
        let shared = (again[1].min(calm[1]) - again[0].max(calm[0])).max(0.0);
        assert!(shared < (calm[1] - calm[0]) * 0.5, "dois atos calmos repetiram o trecho: {calm:?} {again:?}");
        assert!(home_window(Some(&ana), 19.0, ActTarget { energy: 0.5, bright: None }, &[]).is_none());
    }

    fn rain_entry(id: &str, category: &str, minutes: f64, centroid: f64, lufs: f64) -> CatalogEntry {
        CatalogEntry {
            clip_id: id.into(),
            filename: format!("{id}.wav"),
            category: category.into(),
            duration_sec: minutes * 60.0,
            sample_rate: 48000,
            channels: 2,
            integrated_lufs: lufs,
            true_peak_dbtp: -3.0,
            noise_floor_dbfs: -60.0,
            spectral_centroid_hz: centroid,
            transient_density: 0.2,
            loop_suitability: 0.8,
            tags: Vec::new(),
            clean_zones: None,
            band_sub_db: None,
            band_warm_db: None,
            band_presence_db: None,
            band_air_db: None,
            stereo_width_est: None,
            has_clicks: None,
        }
    }

    #[test]
    fn short_base_gets_partners_from_the_same_perspective() {
        let primary = rain_entry("principal", "janela", 1.7, 2000.0, -24.0);
        let candidates = vec![
            rain_entry("outra_pasta", "telhado", 20.0, 2000.0, -24.0),
            rain_entry("timbre_distante", "janela", 20.0, 6000.0, -24.0),
            rain_entry("copia", "janela", 15.0, 2100.0, -24.0),
            rain_entry("copia_em_outra_pasta", "janela", 15.0, 2100.0, -24.0),
            rain_entry("longa", "janela", 12.0, 2200.0, -21.0),
            rain_entry("curta_demais", "janela", 0.5, 2000.0, -24.0),
            CatalogEntry { filename: "(USADO) ".to_owned() + &primary.filename.replace(".wav", ".mp3"), ..rain_entry("mp3_da_principal", "janela", 15.0, 2000.0, -24.0) },
        ];
        let hashes: HashMap<String, String> = [
            ("copia", "h1"), ("copia_em_outra_pasta", "h1"), ("longa", "h2"), ("principal", "h0"),
        ].into_iter().map(|(id, hash)| (id.to_string(), hash.to_string())).collect();
        let used: HashSet<String> = ["principal".to_string()].into_iter().collect();
        let partners = base_partner_chain(
            &primary, &candidates, &used, &[], &hashes, 40.0 * 60.0, 1, 4, &HashMap::new(), |_| true,
        );
        let ids: Vec<_> = partners.iter().map(|clip| clip.clip_id.as_str()).collect();
        assert!(!ids.contains(&"outra_pasta"));
        assert!(!ids.contains(&"timbre_distante"));
        assert!(!ids.contains(&"mp3_da_principal"));
        assert!(!ids.contains(&"curta_demais"));
        assert!(!(ids.contains(&"copia") && ids.contains(&"copia_em_outra_pasta")));
        assert!(ids.contains(&"longa"));

        // Uma gravação principal que já cumpre a meta continua sozinha.
        let long_primary = rain_entry("principal", "janela", 45.0, 2000.0, -24.0);
        assert!(base_partner_chain(
            &long_primary, &candidates, &used, &[], &hashes, 40.0 * 60.0, 1, 4, &HashMap::new(), |_| true,
        ).is_empty());
    }

    #[test]
    fn base_draw_skips_recordings_that_cannot_fill_the_video() {
        let pool: Vec<_> = ["curta", "media", "longa", "reprovada"].map(|id| rain_entry(id, "telhado", 1.0, 2000.0, -24.0)).into();
        let reach: HashMap<String, f64> = [("curta", 36.0), ("media", 400.0), ("longa", 600.0)].map(|(id, sec)| (id.to_owned(), sec)).into();
        let kept = |needed: f64, reach: &HashMap<String, f64>| {
            let mut pool = pool.clone();
            keep_reaching(&mut pool, reach, needed);
            pool.into_iter().map(|clip| clip.clip_id).collect::<Vec<_>>()
        };
        assert_eq!(kept(540.0, &reach), ["longa"]);
        assert_eq!(kept(2400.0, &reach), ["media", "longa"], "ninguém chega: ficam as mais próximas");
        assert_eq!(kept(540.0, &HashMap::new()).len(), 4, "todas reprovadas: o sorteio continua");
    }

    #[test]
    fn split_acts_keeps_induction_and_folders_stay_rain_only() {
        let profile = build_sensation_profile("dormir_profundo", "equilibrada");
        let acts = profile.act_fractions.len();
        let split = split_acts(&profile, acts + 4);
        assert_eq!(split.act_fractions.len(), acts + 4);
        assert!((split.act_fractions.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert_eq!(split.act_fractions[0], profile.act_fractions[0], "a indução não é repartida");
        assert_eq!(split.act_gain_offsets_db.len(), split.act_fractions.len());
        let primary = rain_entry("principal", "janela", 2.0, 2000.0, -24.0);
        assert!(rain_folder(&rain_entry("a", "chuva fraca normal", 2.0, 2000.0, -24.0), &primary));
        assert!(!rain_folder(&rain_entry("b", "chuva com lareira", 2.0, 2000.0, -24.0), &primary));
        assert!(!rain_folder(&rain_entry("c", "chuva forte com trovoada", 2.0, 2000.0, -24.0), &primary));
        assert!(!rain_folder(&rain_entry("d", "telhado", 2.0, 2000.0, -24.0), &primary));
        let mut sea = rain_entry("e", "chuva fraca normal", 2.0, 2000.0, -24.0);
        sea.filename = "rain-ocean-waves-night.wav".into();
        assert!(narrative::brings_foreign_element("chuva calma no vidro do quarto", &sea));
        assert!(!narrative::brings_foreign_element("chuva no mar a noite", &sea));
        assert!(narrative::brings_foreign_element("chuva no vidro, sem mar", &sea));
    }

    #[test]
    fn partners_take_whole_acts_and_raise_distinct_material() {
        let profile = build_sensation_profile("dormir_profundo", "equilibrada");
        let analyses = HashMap::new();
        let total = 10.0 * 3600.0;
        let solo = vec![rain_entry("principal", "janela", 1.7, 2000.0, -24.0)];
        let chain = vec![
            rain_entry("principal", "janela", 1.7, 2000.0, -24.0),
            rain_entry("p2", "janela", 9.0, 2100.0, -20.0),
            rain_entry("p3", "janela", 12.0, 1900.0, -26.0),
        ];
        let build = |clips: &[CatalogEntry]| {
            let mut rng = ChaCha8Rng::seed_from_u64(7);
            build_act_segments("base", clips, &analyses, total, 0.0, total, &profile, 0.0, 10, 0.5, &mut rng)
        };
        let track = |segments: Vec<Segment>| Track {
            id: "trk_rain_base".into(), name: "Base".into(), role: TrackRole::BaseAmbience,
            color_token: None, gain_db: 0.0, pan: 0.0, mute: None, solo: None, meander: None, gain_automation: None, dsp_chain: None, segments,
        };
        let solo_segs = build(&solo);
        let chain_segs = build(&chain);
        assert_eq!(solo_segs.len(), chain_segs.len());
        // Os atos ficam em blocos contíguos: a principal abre a noite e nenhuma gravação volta depois de sair.
        let order: Vec<_> = chain_segs.iter().map(|segment| segment.source_clip_id.clone()).collect();
        assert_eq!(order[0], "principal");
        let mut seen = Vec::new();
        for id in &order {
            if seen.last() != Some(id) {
                assert!(!seen.contains(id), "gravação voltou depois de sair: {order:?}");
                seen.push(id.clone());
            }
        }
        assert_eq!(seen.len(), 3);
        // Parceiras entram no nível da principal.
        let p2 = chain_segs.iter().find(|segment| segment.source_clip_id == "p2").unwrap();
        let main = chain_segs.iter().find(|segment| segment.source_clip_id == "principal").unwrap();
        let first = |segment: &Segment| segment.automation_points.as_ref().unwrap()[1].gain_db;
        assert!(first(p2) < first(main) - 2.0);
        assert!(distinct_source_minutes(&track(chain_segs)) > 3.0 * distinct_source_minutes(&track(solo_segs)));
    }

    #[test]
    fn tent_and_car_recordings_need_the_scene_to_mention_them() {
        let tent = rain_entry("clip_tent", "barraca", 1.0, 1000.0, -20.0);
        let mut car = rain_entry("clip_car", "janela", 1.0, 1000.0, -20.0);
        car.filename = "inside-car-driving-highway-rain.wav".into();
        let street = rain_entry("clip_street", "chuva forte", 1.0, 1000.0, -20.0);
        let asphalt = util::normalize_text("Chuva forte no asfalto entre casas, ouvinte na varanda");
        assert!(surface_not_in_scene(&tent, &asphalt));
        assert!(surface_not_in_scene(&car, &asphalt));
        assert!(!surface_not_in_scene(&street, &asphalt));
        assert!(!surface_not_in_scene(&tent, &util::normalize_text("Chuva na lona da barraca")));
        assert!(!surface_not_in_scene(&car, &util::normalize_text("Chuva no carro parado")));
        let mut glass = rain_entry("clip_glass", "janela", 1.0, 1000.0, -20.0);
        glass.filename = "rain-on-window-glass-01.mp3".into();
        let leaves_in_window_folder = rain_entry("clip_leaves", "janela", 1.0, 1000.0, -20.0);
        assert!(surface_not_in_scene(&glass, &asphalt));
        assert!(!surface_not_in_scene(&leaves_in_window_folder, &asphalt));
        assert!(!surface_not_in_scene(&glass, &util::normalize_text("Chuva no vidro da janela")));
    }

    #[test]
    fn extra_acts_go_to_the_longest_recording() {
        let short = rain_entry("clip_short", "barraca", 1.2, 1000.0, -20.0);
        let long = rain_entry("clip_long", "barraca", 10.0, 1000.0, -20.0);
        let mid = rain_entry("clip_mid", "barraca", 5.0, 1000.0, -20.0);
        assert_eq!(act_owners(&[short.clone(), long.clone(), mid.clone()], 5), vec![0, 1, 1, 1, 2]);
        assert_eq!(act_owners(&[short.clone()], 3), vec![0, 0, 0]);
        assert_eq!(act_owners(&[short, long, mid], 3), vec![0, 1, 2]);
    }

    #[test]
    fn distinct_minutes_do_not_count_overlapping_windows_twice() {
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let profile = build_sensation_profile("relaxar", "equilibrada");
        let clip = vec![rain_entry("a", "janela", 10.0, 2000.0, -24.0)];
        let mut segments = build_act_segments("base", &clip, &HashMap::new(), 3600.0, 0.0, 3600.0, &profile, 0.0, 1, 0.5, &mut rng);
        for segment in &mut segments {
            segment.source_start_sec = 60.0;
            segment.source_end_sec = 180.0;
        }
        let track = Track {
            id: "trk_rain_base".into(), name: "Base".into(), role: TrackRole::BaseAmbience,
            color_token: None, gain_db: 0.0, pan: 0.0, mute: None, solo: None, meander: None, gain_automation: None, dsp_chain: None, segments,
        };
        assert!((distinct_source_minutes(&track) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn loop_windows_scale_with_recording_and_follow_the_acts() {
        let mut widths = Vec::new();
        for duration in [60.0, 240.0, 600.0] {
            let mut rng = ChaCha8Rng::seed_from_u64(42);
            let windows: Vec<_> = (0..4)
                .map(|act| loop_window(None, duration, act, 4, false, 0.5, 0.0, &mut rng))
                .collect();
            assert!(windows.iter().all(|[start, end]| *start >= 0.0 && *end <= duration + 1e-9));
            assert!(windows.windows(2).all(|pair| pair[0][0] < pair[1][0]));
            widths.push(windows[0][1] - windows[0][0]);
        }
        assert!(widths.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn director_negations_stop_at_field_boundaries() {
        let scene = analyze_scene_brief(None, Some("Chuva sem trovões"),
            Some("Vento entre as árvores e lareira. Sem chuva pesada e sem sirenes."), None, None);
        for wanted in ["vento", "lareira"] {
            assert!(scene.included_elements.iter().any(|item| item == wanted));
        }
        for excluded in ["trovao", "chuva_forte", "sirene"] {
            assert!(scene.excluded_elements.iter().any(|item| item == excluded));
        }
        let refused = |filename| recording_matches_exclusion("chuva", filename, "", &scene.excluded_elements);
        assert!(refused("city-siren.wav"));
        assert!(refused("chuva-pesada.wav"));
        assert!(!refused("chuva-suave.wav"));
    }

    #[test]
    fn director_ocean_keywords_match_words_only() {
        let denied = vec!["mar".to_owned()];
        assert!(!recording_matches_exclusion("chuva", "chuva-na-marquise.wav", "", &denied));
        assert!(recording_matches_exclusion("chuva", "sea-wind.wav", "", &denied));
    }

    #[test]
    fn designer_narrative_keeps_the_forest_and_tent_perspective() {
        let plan = analyze_scene_brief(None, Some("Chuva na lona"), Some(
            "Ao ar livre, mas dentro de uma barraca, ouça a floresta e grilos. Evite motores e qualquer elemento que quebre o isolamento da mata. Não incluir trovões, lareira ou riacho. Sem chuva forte."
        ), None, None);
        assert_eq!(plan.environment_mode, "sheltered");
        assert_eq!(plan.suggested_occlusion_pct, 0.0);
        assert!(plan.included_elements.iter().any(|element| element == "floresta"));
        assert!(!plan.excluded_elements.iter().any(|element| element == "floresta"));
        for element in ["trovao", "lareira", "agua", "chuva_forte"] {
            assert!(plan.excluded_elements.iter().any(|found| found == element));
        }
    }

    #[test]
    fn designer_narrative_understands_absence_of_fire_and_stream() {
        for sentence in ["Não há lareira, riacho ou mar próximos.", "Sem lareira e sem riacho."] {
            let description = format!(
                "Dentro de uma barraca, a chuva cai na lona e nas folhas. {sentence} O vento continua."
            );
            let plan = analyze_scene_brief(None, None, Some(&description), None, None);
            for excluded in ["lareira", "agua"] {
                assert!(plan.excluded_elements.iter().any(|element| element == excluded));
                assert!(!plan.included_elements.iter().any(|element| element == excluded));
            }
            assert!(plan.included_elements.iter().any(|element| element == "vento"));
        }
    }

    #[test]
    fn analyzes_title_cues_without_image() {
        let res = analyze_image(None, Some("Tempestade na Floresta com Lareira e Janela"));
        assert_eq!(res.suggested_preset, "tempestade");
        assert!(res.suggested_occlusion_pct >= 40.0);
        assert!(res.forest_score > 0.5);
        assert!(res.warmth_score > 0.6);
        assert!(!res.visual_cues.is_empty());
    }

    #[test]
    fn parses_portuguese_time_spans() {
        let total = 36000.0;
        assert_eq!(
            parse_time_span_pt("adicionar lareira nas primeiras 2h", total),
            Some(ParsedTimeSpan::Range {
                start: 0.0,
                end: 7200.0,
                jump: 18.0
            })
        );
        assert_eq!(
            parse_time_span_pt("entre 4h e 6h colocar vento", total),
            Some(ParsedTimeSpan::Range {
                start: 14400.0,
                end: 21600.0,
                jump: 14408.0
            })
        );
        assert_eq!(
            parse_time_span_pt("6h as 9h colocar mar", total),
            Some(ParsedTimeSpan::Range {
                start: 21600.0,
                end: 32400.0,
                jump: 21608.0
            })
        );
        assert_eq!(
            parse_time_span_pt("mais chuva forte no chao as 4h30", total),
            Some(ParsedTimeSpan::Anchor { at: 16200.0 })
        );
        assert_eq!(
            parse_time_span_pt("de 2h30 ate 4h15 colocar agua", total),
            Some(ParsedTimeSpan::Range {
                start: 9000.0,
                end: 15300.0,
                jump: 9008.0
            })
        );
        assert_eq!(
            parse_time_span_pt("nos primeiros 45 minutos", total),
            Some(ParsedTimeSpan::Range {
                start: 0.0,
                end: 2700.0,
                jump: 18.0
            })
        );
        assert_eq!(
            parse_time_span_pt("na ultima 1 hora", total),
            Some(ParsedTimeSpan::Range {
                start: 32400.0,
                end: 36000.0,
                jump: 32408.0
            })
        );
        assert_eq!(
            parse_time_span_pt("depois das 3h", total),
            Some(ParsedTimeSpan::Range {
                start: 10800.0,
                end: 36000.0,
                jump: 10808.0
            })
        );
    }

    fn write_test_wav(path: &Path, seconds: usize, freq_hz: f64, amp: f64) {
        use std::io::BufWriter;
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        let sr = 48000usize;
        let frames = sr * seconds;
        let mut w = BufWriter::new(std::fs::File::create(path).unwrap());
        let data_bytes = (frames * 4) as u32;
        w.write_all(b"RIFF").unwrap();
        w.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
        w.write_all(b"WAVEfmt ").unwrap();
        w.write_all(&16u32.to_le_bytes()).unwrap();
        w.write_all(&1u16.to_le_bytes()).unwrap();
        w.write_all(&2u16.to_le_bytes()).unwrap();
        w.write_all(&(sr as u32).to_le_bytes()).unwrap();
        w.write_all(&((sr * 4) as u32).to_le_bytes()).unwrap();
        w.write_all(&4u16.to_le_bytes()).unwrap();
        w.write_all(&16u16.to_le_bytes()).unwrap();
        w.write_all(b"data").unwrap();
        w.write_all(&data_bytes.to_le_bytes()).unwrap();
        for i in 0..frames {
            let s = ((2.0 * std::f64::consts::PI * freq_hz * (i as f64 / sr as f64)).sin()
                * amp
                * 32767.0) as i16;
            w.write_all(&s.to_le_bytes()).unwrap();
            w.write_all(&s.to_le_bytes()).unwrap();
        }
        w.flush().unwrap();
    }

    fn seed_test_vault(vault: &Path) {
        write_test_wav(&vault.join("janela").join("rain_window_soft.wav"), 22, 240.0, 0.25);
        write_test_wav(&vault.join("chuva").join("rain_open_air_gentle.wav"), 22, 260.0, 0.24);
        write_test_wav(&vault.join("telhado").join("rain_roof_waves.wav"), 22, 310.0, 0.28);
        write_test_wav(&vault.join("chuva forte").join("heavy_rain_ground.wav"), 22, 180.0, 0.30);
        write_test_wav(&vault.join("floresta").join("forest_night_ambience.wav"), 22, 420.0, 0.15);
        write_test_wav(&vault.join("vento").join("wind_trees.wav"), 22, 130.0, 0.20);
        write_test_wav(&vault.join("trovoadas").join("distant_thunder.wav"), 10, 75.0, 0.40);
        write_test_wav(&vault.join("lareira").join("fireplace_crackling.wav"), 22, 520.0, 0.18);
    }

    #[test]
    fn analyzes_real_image_via_ffmpeg_pipe() {
        if util::find_ffmpeg().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("audion_img_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ppm = dir.join("forest_night.ppm");
        let mut bytes = Vec::from(b"P6\n16 16\n255\n".as_slice());
        for _ in 0..(16 * 16) {
            bytes.extend_from_slice(&[18, 88, 30]); // verde escuro de floresta noturna
        }
        std::fs::write(&ppm, bytes).unwrap();

        let analysis = analyze_image(Some(ppm.to_str().unwrap()), Some("Chuva na Janela"));
        assert!(analysis.forest_score > 0.45, "forest_score was {}", analysis.forest_score);
        assert!(analysis.brightness_score < 0.40, "brightness was {}", analysis.brightness_score);
        assert_eq!(analysis.suggested_preset, "sono_profundo");
        assert!(analysis.suggested_occlusion_pct >= 40.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_air_scene_disables_window_occlusion() {
        let p1 = analyze_scene_brief(
            None,
            Some("Chuva Suave na Floresta"),
            Some("Céu aberto, riacho calmo, som puro sem abafar"),
            Some("relaxar"),
            Some("equilibrada"),
        );
        assert_eq!(p1.environment_mode, "outdoor");
        assert_eq!(p1.suggested_occlusion_pct, 0.0);

        // Mesmo se houver "janela" mas negada por "sem janela" / "ao ar livre", deve ser outdoor
        let p2 = analyze_scene_brief(
            None,
            Some("Chuva ao Ar Livre sem janela"),
            Some("Na mata aberta"),
            Some("dormir_profundo"),
            None,
        );
        assert_eq!(p2.environment_mode, "outdoor");
        assert_eq!(p2.suggested_occlusion_pct, 0.0);

        // Apenas quando explícito e não negado vira indoor
        let p3 = analyze_scene_brief(
            None,
            Some("Chuva na Janela da Cabana"),
            None,
            Some("relaxar"),
            None,
        );
        assert_eq!(p3.environment_mode, "indoor");
        assert!(p3.suggested_occlusion_pct >= 30.0);

        // Valida E2E na EDL gerada para cena ao ar livre
        let base = std::env::temp_dir().join(format!("audion_openair_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let data = base.join("data");
        seed_test_vault(&vault);

        let paths = AppPaths::resolve(Some(data)).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();

        let info = create_project(
            &paths,
            "Chuva na Floresta ao Ar Livre",
            Some("Som natural puro sem abafar"),
            Some("relaxar"),
            Some("equilibrada"),
            None,
            36000,
            None,
        )
        .unwrap();
        let state =
            run_builtin_sound_design_team(&paths, &roots, Path::new(&info.bundle_path), || {}).unwrap();
        let edl = state.edl.unwrap();
        for trk in &edl.tracks {
            let dsp = trk.dsp_chain.as_ref().unwrap();
            assert_eq!(dsp.occlusion_enabled, Some(false), "track {} habilitou oclusão em outdoor!", trk.id);
            assert_eq!(dsp.window_occlusion_pct.unwrap_or(0.0), 0.0);
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn excluded_elements_are_never_added() {
        let base = std::env::temp_dir().join(format!("audion_excl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let data = base.join("data");
        seed_test_vault(&vault);

        let paths = AppPaths::resolve(Some(data)).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();

        let info = create_project(
            &paths,
            "Chuva na Floresta",
            Some("Chuva calma sem trovões, sem vento, sem lareira e sem chuva forte"),
            Some("dormir_profundo"),
            Some("equilibrada"),
            None,
            36000,
            None,
        )
        .unwrap();
        let plan = info.scene_plan.as_ref().unwrap();
        assert!(plan.excluded_elements.contains(&"trovao".to_string()));
        assert!(plan.excluded_elements.contains(&"vento".to_string()));
        assert!(plan.excluded_elements.contains(&"lareira".to_string()));
        assert!(plan.excluded_elements.contains(&"chuva_forte".to_string()));

        let state =
            run_builtin_sound_design_team(&paths, &roots, Path::new(&info.bundle_path), || {}).unwrap();
        let edl = state.edl.unwrap();
        for trk in &edl.tracks {
            assert_ne!(trk.role, TrackRole::EventDrama, "trovão ou evento adicionado com acervo sem microeventos!");
            assert_ne!(trk.id, "trk_wind", "vento adicionado apesar de excluído!");
            assert_ne!(trk.id, "trk_fire", "lareira adicionada apesar de excluída!");
            assert_ne!(trk.id, "trk_heavy_rain_ground", "chuva forte adicionada apesar de excluída!");
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn six_sensations_produce_distinct_targets_and_acts() {
        let base = std::env::temp_dir().join(format!("audion_sens_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let data = base.join("data");
        seed_test_vault(&vault);

        let paths = AppPaths::resolve(Some(data)).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();

        let sensations = [
            "dormir_profundo",
            "relaxar",
            "acalmar",
            "foco",
            "meditar",
            "tempestade",
        ];
        let mut lufs_set = Vec::new();
        for sens in sensations {
            // Cada sensação é testada contra o mesmo acervo inicial, sem comparar cenários deste teste.
            let conn = catalog::init_db(&paths.catalog_db).unwrap();
            uniqueness::init_tables(&conn).unwrap();
            creative::init_tables(&conn).unwrap();
            conn.execute_batch("DELETE FROM used_slices; DELETE FROM projects_history; DELETE FROM creative_history;").unwrap();
            let info = create_project(
                &paths,
                &format!("Cena {}", sens),
                Some("Chuva com floresta e clima natural"),
                Some(sens),
                Some("equilibrada"),
                None,
                36000,
                None,
            )
            .unwrap();
            let state = run_builtin_sound_design_team(&paths, &roots, Path::new(&info.bundle_path), || {}).unwrap();
            let edl = state.edl.unwrap();
            assert_eq!(edl.schema_version, "4.0.0");
            assert_eq!(edl.sensation.as_deref(), Some(sens));
            lufs_set.push((sens, edl.target_lufs, edl.chapter_markers.len()));

            if matches!(sens, "acalmar" | "foco" | "meditar") {
                assert!(
                    !edl.tracks.iter().any(|t| t.id == "trk_thunder"),
                    "sensação {} deveria suprimir trovões",
                    sens
                );
            }
            if sens == "dormir_profundo" {
                let base_trk = edl.tracks.iter().find(|t| t.role == TrackRole::BaseAmbience).unwrap();
                assert_eq!(base_trk.segments.len(), 5, "dormir_profundo deve ter 5 atos");
                let act1_dur = base_trk.segments[0].timeline_end_sec - base_trk.segments[0].timeline_start_sec;
                assert!(
                    (1800.0..=3000.0).contains(&act1_dur),
                    "Ato 1 de indução ao sono esperado ~30-45min (2520s em 10h), veio {:.0}s",
                    act1_dur
                );
            }
            if sens == "tempestade" {
                assert!(edl.tracks.iter().any(|t| t.role == TrackRole::EventDrama));
                assert_eq!(edl.chapter_markers.len(), 6);
            }
        }

        let sleep_lufs = lufs_set.iter().find(|x| x.0 == "dormir_profundo").unwrap().1;
        let storm_lufs = lufs_set.iter().find(|x| x.0 == "tempestade").unwrap().1;
        assert!(storm_lufs > sleep_lufs + 2.5);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn moved_project_uses_current_folder_without_rewriting_original() {
        let root = std::env::temp_dir().join(format!("bruma_copy_{}", Uuid::new_v4()));
        let paths = AppPaths::resolve(Some(root.clone())).unwrap();
        let original = create_project(&paths, "Original", None, None, None, None, 3600, None).unwrap();
        let copy = paths.projects_dir.join("copia.audionproj");
        std::fs::create_dir_all(&copy).unwrap();
        let manifest = PathBuf::from(&original.bundle_path).join("manifest.json");
        let bytes = std::fs::read(&manifest).unwrap();
        std::fs::write(copy.join("manifest.json"), &bytes).unwrap();
        let listed = list_projects(&paths).unwrap().into_iter().find(|p| p.slug == "copia").unwrap();
        assert_eq!(PathBuf::from(listed.bundle_path), copy);
        let state = load_project_state(&paths, &copy).unwrap();
        assert_eq!(state.info.slug, "copia");
        assert_eq!(PathBuf::from(state.info.bundle_path), copy);
        assert_eq!(save_loop_preference(&copy, Some(180)).unwrap().slug, "copia");
        assert_eq!(std::fs::read(manifest).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn compound_chat_removes_track_and_undos() {
        let base = std::env::temp_dir().join(format!("audion_comp_chat_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let data = base.join("data");
        seed_test_vault(&vault);

        let paths = AppPaths::resolve(Some(data)).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();

        let info = create_project(
            &paths,
            "Tempestade na Janela",
            None,
            Some("tempestade"),
            Some("equilibrada"),
            None,
            36000,
            None,
        )
        .unwrap();
        let bundle = PathBuf::from(&info.bundle_path);
        let initial = run_builtin_sound_design_team(&paths, &roots, &bundle, || {}).unwrap();
        let initial_edl = initial.edl.unwrap();
        assert!(initial_edl.tracks.iter().any(|t| t.id == "trk_thunder"));
        assert!(!initial_edl.tracks.iter().any(|t| t.id == "trk_fire"));

        // Comando composto: remove trk_thunder de verdade E adiciona lareira de 2h30 até 4h15 em 1 commit atômico!
        let msg = apply_chat_instruction(
            &paths,
            &roots,
            &bundle,
            "Remover trovões e adicionar lareira de 2h30 até 4h15",
        )
        .unwrap();
        let diff = msg.diff_summary.unwrap();
        assert!(diff.contains("removida"), "diff_summary deveria mencionar remoção: {}", diff);
        assert!(diff.contains("Lareira") || diff.contains("lareira"), "diff_summary deveria mencionar lareira: {}", diff);

        let after = load_project_state(&paths, &bundle).unwrap();
        assert_eq!(after.edl_version, 2);
        let after_edl = after.edl.unwrap();
        assert!(
            !after_edl.tracks.iter().any(|t| t.id == "trk_thunder"),
            "trk_thunder deveria ter sido removida da EDL!"
        );
        let fire = after_edl.tracks.iter().find(|t| t.id == "trk_fire").expect("trk_fire deveria existir");
        assert!((fire.segments[0].timeline_start_sec - 9000.0).abs() < 1.0);
        assert!((fire.segments[0].timeline_end_sec - 15300.0).abs() < 1.0);

        // Undo restaura estado exato antes do comando composto
        let restored = undo_edl(&bundle).unwrap();
        assert!(restored.tracks.iter().any(|t| t.id == "trk_thunder"));
        assert!(!restored.tracks.iter().any(|t| t.id == "trk_fire"));
        let reapplied = redo_edl(&bundle).unwrap();
        assert!(reapplied.tracks.iter().any(|t| t.id == "trk_fire"));
        let restored = undo_edl(&bundle).unwrap();
        save_edl_versioned(&bundle, &restored).unwrap();
        assert!(redo_edl(&bundle).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn full_v2_composition_proxies_peaks_and_chat_roundtrip() {
        let base = std::env::temp_dir().join(format!("audion_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let data = base.join("data");
        seed_test_vault(&vault);

        let paths = AppPaths::resolve(Some(data)).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        let summary = catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        assert_eq!(summary.indexed, 8);

        let info = create_project(
            &paths,
            "Chuva na Janela da Floresta",
            None,
            Some("dormir_profundo"),
            Some("equilibrada"),
            None,
            36000,
            Some("sono_profundo"),
        )
        .unwrap();
        let bundle = PathBuf::from(&info.bundle_path);

        let state = run_builtin_sound_design_team(&paths, &roots, &bundle, || {}).unwrap();
        let edl = state.edl.as_ref().unwrap();
        assert_eq!(edl.schema_version, "4.0.0");
        assert_eq!(edl.sensation.as_deref(), Some("dormir_profundo"));
        assert!(edl.tracks.len() >= 4, "expected >=4 tracks, got {}", edl.tracks.len());
        assert!(edl.cached_calibration_gain.is_some());

        for cid in state.clips.keys() {
            assert!(decode::proxy_wav_path(&paths.cache_dir, cid).exists());
            assert!(decode::peaks_json_path(&paths.cache_dir, cid).exists());
            let pk_len = state.clips[cid].peaks.as_ref().map(|p| p.len()).unwrap_or(0);
            assert!(pk_len >= 120, "expected >= 120 peaks buckets, got {}", pk_len);
        }

        let prev_out = bundle.join("diagnostics").join("test_prev.wav");
        let prev = render::render_preview_wav(edl, &paths.catalog_db, &roots, &prev_out, 5.0, 3.0)
            .unwrap();
        assert!(prev_out.exists());
        assert!(prev.duration_sec >= 2.9);

        let msg_fire =
            apply_chat_instruction(&paths, &roots, &bundle, "Adicionar lareira nas primeiras 2h")
                .unwrap();
        assert!(msg_fire.diff_summary.is_some());
        assert!(msg_fire.preview_jump_sec.is_some());

        let msg_rain =
            apply_chat_instruction(&paths, &roots, &bundle, "Mais chuva forte no chão às 4h")
                .unwrap();
        assert_eq!(msg_rain.preview_jump_sec, Some(14400.0));

        let st_after = load_project_state(&paths, &bundle).unwrap();
        assert_eq!(st_after.edl_version, 3);
        let first_mix = st_after.edl.unwrap();
        assert!(first_mix.tracks.iter().any(|t| t.id == "trk_fire"));
        let fire = add_requested_layer(&paths, &roots, &bundle, "Lareira constante", "Lareira constante e discreta de 1h a 4h").unwrap();
        let newer = load_project_state(&paths, &bundle).unwrap().edl.unwrap();
        let item = newer.tracks.iter().find(|track| track.id == fire).unwrap();
        assert_eq!(item.segments[0].timeline_start_sec, 3600.0);
        assert_eq!(item.segments[0].timeline_end_sec, 14400.0);
        assert!(matches!(item.segments[0].remix_mode, RemixMode::TextureWeave | RemixMode::SourceLoop));
        assert_eq!(serde_json::to_vec(&newer.tracks[..first_mix.tracks.len()]).unwrap(),
            serde_json::to_vec(&first_mix.tracks).unwrap());
        let thunder = add_requested_layer(&paths, &roots, &bundle, "Relâmpagos", "2 trovões de 2h a 5h").unwrap();
        let latest = load_project_state(&paths, &bundle).unwrap().edl.unwrap();
        assert!(latest.tracks.iter().find(|track| track.id == thunder).unwrap().segments
            .iter().all(|clip| clip.remix_mode == RemixMode::OneShotEvent));
        let nature = add_requested_layer(&paths, &roots, &bundle, "Som de natureza",
            "Nos últimos 30 minutos o som da natureza").unwrap();
        let latest = load_project_state(&paths, &bundle).unwrap().edl.unwrap();
        let clip = &latest.tracks.iter().find(|track| track.id == nature).unwrap().segments[0];
        assert_eq!(clip.timeline_start_sec, 34_200.0);
        assert_eq!(clip.timeline_end_sec, 36_000.0);
        let original = std::fs::read(bundle.join("edl.json")).unwrap();
        save_loop_preference(&bundle, Some(180)).unwrap();
        save_export_dir(&bundle, "D:\\Vídeos").unwrap();
        let variant = create_variation_bundle(&paths, &bundle, true).unwrap();
        assert_eq!(variant.variation_number, Some(2));
        assert_eq!(variant.variation_group.as_deref(), Some(info.project_id.as_str()));
        assert_eq!(variant.loop_tail_seconds, Some(180));
        assert_eq!(variant.export_dir.as_deref(), Some("D:\\Vídeos"));
        let mut alternate = latest;
        alternate.project_id.clone_from(&variant.project_id);
        save_edl_versioned(Path::new(&variant.bundle_path), &alternate).unwrap();
        let third = create_variation_bundle(&paths, &bundle, true).unwrap();
        assert_eq!(third.variation_number, Some(3));
        assert_eq!(std::fs::read(bundle.join("edl.json")).unwrap(), original);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn v4_two_videos_same_brief_are_different_and_agents_run_alone() {
        let base = std::env::temp_dir().join(format!("audion_v4_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        seed_test_vault(&vault);
        for i in 0..6 {
            let hz = i as f64 * 9.0;
            write_test_wav(&vault.join("chuva").join(format!("rain_light_{i}.wav")), 22, 205.0 + hz, 0.24);
            write_test_wav(&vault.join("chuva forte").join(format!("heavy_rain_{i}.wav")), 22, 305.0 + hz, 0.24);
            write_test_wav(&vault.join("floresta").join(format!("forest_rain_{i}.wav")), 22, 405.0 + hz, 0.18);
        }
        write_test_wav(&vault.join("goteira").join("goteira_balde_drip.wav"), 4, 900.0, 0.2);
        write_test_wav(&vault.join("passaros").join("passaro_bird_morning.wav"), 6, 1800.0, 0.15);
        write_test_wav(&vault.join("madeira").join("madeira_creak_estalo.wav"), 3, 600.0, 0.2);
        let paths = AppPaths::resolve(Some(base.join("data"))).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();

        let mk = |title: &str| {
            let info = create_project(&paths, title, None, Some("relaxar"), Some("equilibrada"), None, 36000, None).unwrap();
            PathBuf::from(&info.bundle_path)
        };
        let b1 = mk("Chuva Serena A");
        let s1 = run_builtin_sound_design_team(&paths, &roots, &b1, || {}).unwrap();
        let b2 = mk("Chuva Serena B");
        let s2 = run_builtin_sound_design_team(&paths, &roots, &b2, || {}).unwrap();

        let e1 = s1.edl.unwrap();
        let e2 = s2.edl.unwrap();
        let br1 = e1.creative_brief.clone().unwrap();
        let br2 = e2.creative_brief.clone().unwrap();
        assert_ne!(br1, br2, "duas receitas iguais");
        assert!(br2.novelty_score > 0.0);
        // Ganhos/pans da base não são mais constantes fixas.
        let g = |e: &Edl| e.tracks.iter().find(|t| t.id == "trk_rain_base").map(|t| (t.gain_db, t.pan)).unwrap();
        assert_ne!(g(&e1), g(&e2));

        // O Revisor do segundo vídeo enxerga o primeiro.
        let chat2 = load_chat(&b2);
        assert!(chat2.iter().any(|m| m.agent_role == "revisor" && m.message.contains("Revisei 1")),
            "revisor não viu o vídeo anterior: {:?}", chat2.iter().filter(|m| m.agent_role == "revisor").map(|m| &m.message).collect::<Vec<_>>());
        assert!(chat2.iter().any(|m| m.agent_role == "auditor_originalidade"));
        let rep2 = s2.report.unwrap();
        assert!(rep2.originality.is_some());
        assert!(!rep2.creative_notes.is_empty());

        // Espaço e drift aplicados.
        assert!(e2.tracks.iter().any(|t| t.dsp_chain.as_ref().map(|c| c.pan_automation.is_some()).unwrap_or(false)));
        assert!(e2.tracks.iter().any(|t| t.dsp_chain.as_ref().and_then(|c| c.slow_drift_enabled).unwrap_or(false)));

        // Agentes independentes rodam sozinhos e geram nova versão da EDL.
        let v_before = count_history(&b2);
        for role in ["revisor", "espacializador", "microeventos", "movimento_lento", "auditor_originalidade"] {
            let out = run_studio_agent(&paths, &roots, &b2, role).unwrap();
            assert!(!out.is_empty(), "agente {} sem resposta", role);
        }
        assert!(count_history(&b2) >= v_before + 3);

        // Nova variação troca a seed e a receita.
        let s3 = new_variation(&paths, &roots, &b2, || {}).unwrap();
        assert_ne!(s3.info.uniqueness_seed, s2.info.uniqueness_seed);
        assert_ne!(s3.edl.unwrap().creative_brief.unwrap(), br2);

        // Modo fone liga/desliga na EDL salva.
        let e = set_headphone_mode(&b2, true).unwrap();
        assert_eq!((e.headphone_binaural, e.headphone_bs2b), (Some(true), Some(true)));

        // Mixagem com tudo ligado continua finita.
        let mut mixer = ChunkedMixer::new(&e, &paths.catalog_db, &roots, Some(&paths.cache_dir)).unwrap();
        let buf = mixer.render_window(&e, 1800.0, 2.0, 1.0).unwrap();
        assert!(buf.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
        let _ = std::fs::remove_dir_all(&base);
    }


    /// Acervo com gravações leves, pesadas e trovões dos dois tipos.
    fn mood_vault(name: &str) -> (PathBuf, AppPaths, Vec<String>) {
        let root = std::env::temp_dir().join(format!("audion_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let vault = root.join("vault");
        for (i, file) in ["Rain_Light_Soft_A", "Rain_Light_Soft_B", "Drizzle_Gentle_C", "Rain_Light_D", "Rain_Light_E",
            "Rain_Heavy_Close_F", "Heavy_Rain_Hard_G", "Rain_Heavy_H", "Heavy_Rain_I", "Rain_Heavy_J"].iter().enumerate() {
            write_test_wav(&vault.join("chuva").join(format!("{file}.wav")), 25, 210.0 + 13.0 * i as f64, 0.22);
        }
        for (i, file) in ["Thunder_Close_Crack_1", "ThunderCloseCrack2", "Thunder_Distant_Rumble_1", "Thunder_Distant_Rumble_2", "Thunder_Low_Rumble_3"].iter().enumerate() {
            write_test_wav(&vault.join("trovao").join(format!("{file}.wav")), 6, 60.0 + 9.0 * i as f64, 0.3);
        }
        let paths = AppPaths::resolve(Some(root.join("data"))).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        (root, paths, roots)
    }

    fn files_of(paths: &AppPaths, edl: &Edl) -> Vec<(String, String)> {
        edl.tracks.iter().flat_map(|t| t.segments.iter().map(|s| (t.name.clone(), s.source_clip_id.clone()))).collect::<HashSet<_>>().into_iter()
            .map(|(name, id)| (name, catalog::get_clip_by_id(&paths.catalog_db, &id).unwrap().entry.filename)).collect()
    }

    fn thunder_in_every_act(edl: &Edl) {
        let times: Vec<f64> = edl.tracks.iter().filter(|t| t.id == "trk_thunder").flat_map(|t| &t.segments).map(|s| s.timeline_start_sec).collect();
        let mut starts: Vec<f64> = edl.chapter_markers.iter().map(|m| m.time_sec).collect();
        starts[0] = 0.0;
        starts.push(edl.total_duration_sec as f64);
        assert!(starts.windows(2).all(|act| times.iter().any(|t| *t >= act[0] && *t < act[1])), "atos {starts:?} trovões {times:?}");
    }

    #[test]
    fn drizzle_for_sleep_never_gets_heavy_rain_or_close_cracks() {
        let (root, paths, roots) = mood_vault("garoa");
        for n in 0..4 {
            let info = create_project(&paths, &format!("Garoa leve na janela {n}"), Some("Garoa leve com trovões distantes"), Some("dormir_profundo"), None, None, 600, None).unwrap();
            let edl = run_team(&paths, &roots, Path::new(&info.bundle_path), || {}).unwrap().edl.unwrap();
            let files = files_of(&paths, &edl);
            assert!(files.iter().all(|(_, file)| !file.contains("Heavy") && !file.contains("Crack")), "{files:?}");
            assert!(files.iter().any(|(_, file)| file.contains("Thunder")), "{files:?}");
            thunder_in_every_act(&edl);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn three_variations_change_the_recording_the_arc_and_the_recipe() {
        let (root, paths, roots) = mood_vault("variacoes");
        for (title, sensation, text) in [
            ("Tempestade na serra", "tempestade", None),
            ("Chuva leve", "relaxar", Some("00:00:00 a 00:04:00 · Chegada\nPerto — chuva leve\n00:04:00 a 00:08:00 · Quintal\nPerto — chuva fina\n00:08:00 a 00:11:00 · Pausa\nPerto — garoa\n00:11:00 a 00:15:00 · Fim\nPerto — garoa se afasta")),
        ] {
            let info = create_project(&paths, title, text, Some(sensation), None, None, 900, None).unwrap();
            let bundle = PathBuf::from(&info.bundle_path);
            let mut versions = vec![run_team(&paths, &roots, &bundle, || {}).unwrap().edl.unwrap()];
            for _ in 0..3 {
                let next = create_variation_bundle(&paths, &bundle, true).unwrap();
                versions.push(run_team(&paths, &roots, Path::new(&next.bundle_path), || {}).unwrap().edl.unwrap());
            }
            let base = |e: &Edl| e.tracks.iter().find(|t| t.role == TrackRole::BaseAmbience).unwrap().segments[0].source_clip_id.clone();
            let arc = |e: &Edl| e.chapter_markers.iter().map(|m| m.label.trim_start_matches(|c: char| c.is_ascii_digit() || c == 'h' || c == ' ').to_owned()).collect::<Vec<_>>();
            for (i, one) in versions.iter().enumerate().skip(1) {
                let novelty = one.creative_brief.as_ref().unwrap().novelty_score;
                assert!(novelty >= 0.5, "{title} variação {i}: {novelty}");
                for other in &versions[..i] {
                    // Quatro atos escritos só têm duas ordens com a abertura e o desfecho no lugar.
                    let (sound, acts) = (base(one) != base(other), arc(one) != arc(other));
                    assert!(if sensation == "tempestade" { sound && acts } else { sound || acts }, "{title}: {:?}", arc(one));
                }
                if sensation == "tempestade" { thunder_in_every_act(one); }
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn history_is_rebuilt_from_saved_projects() {
        let root = uniqueness::tests::tempfile_dir("reconstruir");
        let paths = AppPaths::resolve(Some(root.clone())).unwrap();
        let mut ids = Vec::new();
        for (title, clip) in [("Exportado", "clip_a"), ("Rascunho", "clip_b")] {
            let info = create_project(&paths, title, None, None, None, None, 36000, None).unwrap();
            let mut edl = uniqueness::tests::make_edl(&info.project_id, clip, 10.0, 70.0);
            edl.tracks.push(uniqueness::tests::make_track("trk_wind", TrackRole::SecondaryTexture, "vento", 0.0, 30.0));
            std::fs::write(Path::new(&info.bundle_path).join("edl.json"), serde_json::to_vec(&edl).unwrap()).unwrap();
            crate::memory::bind(&paths, &info.project_id, "main").unwrap();
            ids.push((info.project_id, info.created_at));
        }
        crate::memory::record(&paths, &serde_json::json!({"id":"obra","job":"1","project":ids[0].0,"channel":"main","clips":[]})).unwrap();
        assert_eq!(rebuild_history_from_projects(&paths).unwrap(), 2);
        assert_eq!(rebuild_history_from_projects(&paths).unwrap(), 0);
        let conn = catalog::init_db(&paths.catalog_db).unwrap();
        for (i, (id, created)) in ids.iter().enumerate() {
            let row: (String, String, String) = conn.query_row("SELECT created_at, channel_id, publication_status FROM projects_history WHERE project_id = ?1", [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
            assert_eq!(row, (created.clone(), "main".into(), if i == 0 { "published" } else { "draft" }.into()));
            let slices: i64 = conn.query_row("SELECT COUNT(*) FROM used_slices WHERE project_id = ?1 AND channel_id = 'main'", [id], |r| r.get(0)).unwrap();
            assert_eq!(slices, 2);
        }
        drop(conn);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Projeto com o acervo de teste e os áudios escolhidos. `slots` vai em `selected_assets`.
    fn chosen_project(paths: &AppPaths, title: &str, text: &str, sensation: &str, seconds: u64, only: &[&str], map: Option<serde_json::Value>, slots: serde_json::Value) -> PathBuf {
        let info = create_project(paths, title, Some(text), Some(sensation), Some("suave"), None, seconds, None).unwrap();
        let plan: designer::DesignerPlan = serde_json::from_value(serde_json::json!({
            "scene": { "project_title": title, "duration_seconds": seconds as f64, "target_lufs": -20.0, "selected_assets": slots,
                "automation_keyframes": [{ "time_sec": 0.0, "rainfall": { "density": 0.4, "intensity": 0.4, "wetness": 0.4, "distance": 0.5 },
                    "spectral": { "mass": [0.5, 0.7], "strength": [0.5, 0.7], "presence": [0.5, 0.7] }, "environment": { "blend": 0.3, "drops": 0.2 } }] },
            "act_names": [], "locked_paths": [], "layer_map": map, "priorities": { "folders": [], "pinned": [], "only": only },
        })).unwrap();
        plan.save(Path::new(&info.bundle_path)).unwrap();
        PathBuf::from(info.bundle_path)
    }

    #[test]
    fn chosen_recordings_are_the_only_ones_and_all_of_them_play() {
        let root = uniqueness::tests::tempfile_dir("escolhidos");
        let paths = AppPaths::resolve(Some(root.join("data"))).unwrap();
        let vault = root.join("vault");
        let mut all = vec!["chuva/rain_light_garden.wav".to_owned(), "chuva/rain_leaves_soft.wav".into(), "chuva/rain_window_close.wav".into(), "chuva/rain_roof_metal.wav".into(),
            "vento/wind_breeze.wav".into(), "natureza/forest_crickets_night.wav".into(), "trovao/thunder_far_rumble.wav".into(), "trovao/thunder_roll_low.wav".into(),
            "agua/stream_creek.wav".into(), "madeira/wood_creak.wav".into()];
        all.extend((0..18).map(|n| format!("muitas/rain_take_{}{}.wav", (b'a' + n) as char, (b'z' - n) as char)));
        for (n, file) in all.iter().enumerate() {
            write_test_wav(&vault.join(file), if file.contains("thunder") || file.contains("creak") { 8 } else { 24 + n % 5 }, 180.0 + 31.0 * n as f64, 0.2);
        }
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let names: HashMap<String, String> = catalog::indexed_files(&paths.catalog_db).unwrap().into_iter().collect();
        let playing = |edl: &Edl| -> HashSet<String> { edl.tracks.iter().flat_map(|t| &t.segments).map(|s| names[&s.source_clip_id].clone()).collect() };
        // O mesmo som nunca toca em duas faixas ao mesmo tempo.
        let no_echo = |edl: &Edl| for (i, a) in edl.tracks.iter().enumerate() { for b in &edl.tracks[i + 1..] {
            for x in &a.segments { for y in b.segments.iter().filter(|y| y.source_clip_id == x.source_clip_id) {
                let both = x.timeline_end_sec.min(y.timeline_end_sec) - x.timeline_start_sec.max(y.timeline_start_sec);
                assert!(both <= 0.0, "{} em {} e {}", names[&x.source_clip_id], a.name, b.name);
            } }
        } };
        let set = |files: &[&str]| files.iter().map(|f| f.to_string()).collect::<HashSet<_>>();
        let text = "Chuva leve no jardim, com vento e trovões distantes ao fundo.";

        // Mapa e cena citam gravações de fora: elas não entram, e as cinco escolhidas tocam.
        let five = ["chuva/rain_light_garden.wav", "chuva/rain_leaves_soft.wav", "vento/wind_breeze.wav", "trovao/thunder_far_rumble.wav", "madeira/wood_creak.wav"];
        let map = serde_json::json!({ "posicao_ouvinte": "jardim", "camadas": [
            { "tipo": "cama", "som": "chuva no telhado de metal", "arquivo": "chuva/rain_roof_metal.wav", "inicio": "00:00:00", "fim": "00:10:00", "volume_db": -12.0 },
            { "tipo": "cama", "som": "chuva nas folhas", "arquivo": "chuva/rain_leaves_soft.wav", "inicio": "00:00:00", "fim": "00:10:00", "volume_db": -14.0 },
            { "tipo": "evento", "som": "trovão baixo", "arquivo": "trovao/thunder_roll_low.wav", "inicio": "00:01:00", "fim": "00:09:00", "volume_db": -10.0 }] });
        let slots = serde_json::json!({ "close_surface": { "file": "chuva/rain_window_close.wav", "mode": "hybrid_ir_plus_granular", "granular_mix": 0.3 },
            "distant_bed": { "spectral_dna_source": "natureza/forest_crickets_night.wav" },
            "rare_events": [{ "file": "trovao/thunder_roll_low.wav", "window_seconds": [10.0, 500.0], "max_occurrences": 2, "lowpass_hz": 4000.0, "gain_db": -12.0 }] });
        let bundle = chosen_project(&paths, "Escolhidos", text, "relaxar", 600, &five, Some(map), slots);
        let state = run_team(&paths, &roots, &bundle, || {}).unwrap();
        let edl = state.edl.unwrap();
        assert_eq!(playing(&edl), set(&five));
        no_echo(&edl);
        assert!(std::fs::read_to_string(bundle.join("chat_transcript.jsonl")).unwrap().contains("Áudios escolhidos: 5 de 5"));
        // A variação e o agente avulso continuam dentro da escolha.
        let next = new_variation(&paths, &roots, &bundle, || {}).unwrap().edl.unwrap();
        assert_eq!(playing(&next), set(&five));
        no_echo(&next);
        run_studio_agent(&paths, &roots, &bundle, "microeventos").unwrap();
        assert!(playing(&load_project_state(&paths, &bundle).unwrap().edl.unwrap()).is_subset(&set(&five)));

        // Já publicados noutro vídeo: compõe do mesmo jeito, e o relatório continua reprovado.
        let mut twin = next.clone();
        twin.project_id = "publicado".into();
        uniqueness::record_publication(&paths.catalog_db, "Publicado", &twin, "main").unwrap();
        let again = chosen_project(&paths, "De novo", text, "relaxar", 600, &five, None, serde_json::json!({}));
        let state = run_team(&paths, &roots, &again, || {}).unwrap();
        assert_eq!(playing(state.edl.as_ref().unwrap()), set(&five));
        let report = state.report.unwrap().originality.unwrap();
        assert!(report.blocks && !report.approved, "{report:?}");

        // Só um áudio, para dormir: nem ruído de fundo nem outra gravação entram.
        let one = chosen_project(&paths, "Um só", "Chuva leve.", "dormir_profundo", 600, &five[..1], None, serde_json::json!({}));
        let edl = run_team(&paths, &roots, &one, || {}).unwrap().edl.unwrap();
        assert_eq!(playing(&edl), set(&five[..1]));
        assert!(edl.acoustic_bed.is_none());
        no_echo(&edl);

        // Sem chuva nenhuma, o que há de contínuo vira a base; só trovão não dá.
        let dry = ["vento/wind_breeze.wav", "natureza/forest_crickets_night.wav"];
        let bundle = chosen_project(&paths, "Sem chuva", "Noite calma na mata.", "relaxar", 600, &dry, None, serde_json::json!({}));
        assert_eq!(playing(&run_team(&paths, &roots, &bundle, || {}).unwrap().edl.unwrap()), set(&dry));
        let bundle = chosen_project(&paths, "Só trovão", "Trovões.", "tempestade", 600, &["trovao/thunder_far_rumble.wav"], None, serde_json::json!({}));
        let error = run_team(&paths, &roots, &bundle, || {}).unwrap_err().to_string();
        assert!(error.contains("som contínuo"), "{error}");

        // Muitos áudios em dez minutos: todos têm a sua vez.
        let many: Vec<&str> = all.iter().map(String::as_str).filter(|f| f.starts_with("muitas/") || f.starts_with("trovao/")).collect();
        let bundle = chosen_project(&paths, "Muitos", text, "relaxar", 600, &many, None, serde_json::json!({}));
        let edl = run_team(&paths, &roots, &bundle, || {}).unwrap().edl.unwrap();
        assert_eq!(playing(&edl), set(&many));
        no_echo(&edl);

        // Um escolhido que saiu do acervo aparece pelo nome no erro.
        let bundle = chosen_project(&paths, "Sumiu", text, "relaxar", 600, &["chuva/rain_light_garden.wav", "chuva/apagada.wav"], None, serde_json::json!({}));
        let error = run_team(&paths, &roots, &bundle, || {}).unwrap_err().to_string();
        assert!(error.contains("chuva/apagada.wav") && !error.contains("garden"), "{error}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn swapping_repeats_leaves_the_published_recording_out() {
        let root = std::env::temp_dir().join(format!("audion_swap_{}", std::process::id()));
        let paths = AppPaths::resolve(Some(root.join("data"))).unwrap();
        let vault = root.join("vault");
        for name in ["rain_light.wav", "rain_light_soft.wav", "rain_light_garden.wav"] {
            write_test_wav(&vault.join("chuva").join(name), 12, 240.0, 0.22);
        }
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let project = create_project(&paths, "Chuva", Some("Chuva leve sem chuva forte e sem trovões"), Some("foco"), Some("suave"), None, 60, None).unwrap();
        let edl = run_team(&paths, &roots, Path::new(&project.bundle_path), || {}).unwrap().edl.unwrap();
        // Outro vídeo publicou a mesma mixagem.
        let mut twin = edl.clone();
        twin.project_id = "publicado".into();
        uniqueness::record_publication(&paths.catalog_db, "Publicado", &twin, "main").unwrap();
        let rejected = crate::memory::originality_now(&paths, &edl).unwrap();
        assert!(rejected.blocks && !rejected.repeated_clips.is_empty());

        let variant = create_variation_bundle(&paths, Path::new(&project.bundle_path), true).unwrap();
        let swapped = run_team_avoiding(&paths, &roots, Path::new(&variant.bundle_path), &rejected.repeated_clips, || {}).unwrap().edl.unwrap();
        assert!(swapped.tracks.iter().flat_map(|t| &t.segments).all(|s| !rejected.repeated_clips.contains(&s.source_clip_id)));
        assert!(!crate::memory::originality_now(&paths, &swapped).unwrap().blocks);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejected_base_is_replaced_from_the_whole_library() {
        let root = std::env::temp_dir().join(format!("audion_base_{}", std::process::id()));
        let paths = AppPaths::resolve(Some(root.join("data"))).unwrap();
        let vault = root.join("vault");
        for i in 0..30 {
            write_test_wav(&vault.join("chuva").join(format!("rain_inside_car_{i:02}.wav")), 20, 200.0 + i as f64, 0.22);
        }
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        // A busca da base traz 24: todas reprovadas, sobram as que ela nunca mostrou.
        let all = catalog::all_entries(&paths.catalog_db, None).unwrap();
        let found = catalog::search_library(&paths.catalog_db, "carro car windshield chuva", &[], Some(18.0), None, 24).unwrap();
        let rejected: Vec<String> = found.iter().map(|clip| clip.clip_id.clone()).collect();
        assert!(!rejected.is_empty() && rejected.len() < all.len());
        let project = create_project(&paths, "Chuva no teto do carro", Some("Chuva constante dentro do carro, sem trovões"), Some("foco"), None, None, 60, None).unwrap();
        let edl = run_team_avoiding(&paths, &roots, Path::new(&project.bundle_path), &rejected, || {}).unwrap().edl.unwrap();
        let base = edl.tracks.iter().find(|t| t.role == TrackRole::BaseAmbience).unwrap();
        assert!(base.segments.iter().all(|s| !rejected.contains(&s.source_clip_id)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn repeated_single_source_is_not_saved_after_retakes() {
        let root = std::env::temp_dir().join(format!("audion_reject_reuse_{}", std::process::id()));
        let paths = AppPaths::resolve(Some(root.join("data"))).unwrap();
        let vault = root.join("vault");
        write_test_wav(&vault.join("chuva").join("rain_light.wav"), 12, 240.0, 0.22);
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let compose = |title| {
            let project = create_project(&paths, title, Some("Chuva leve sem chuva forte e sem trovões"), Some("foco"), Some("suave"), None, 60, None).unwrap();
            let bundle = PathBuf::from(&project.bundle_path);
            let result = run_team(&paths, &roots, &bundle, || {});
            (bundle, result)
        };
        let first = compose("Primeira chuva").1.unwrap();
        uniqueness::mark_project_published(&rusqlite::Connection::open(&paths.catalog_db).unwrap(), &first.info.project_id, "main").unwrap();
        let (bundle, result) = compose("Segunda chuva");
        let error = result.err().expect("o take repetido deve ser bloqueado");
        assert!(error.to_string().contains("reuso aceitável"), "{error}");
        assert!(error.to_string().contains("falta pelo menos 1 gravação compatível em \"chuva\" (1)"), "{error}");
        assert!(!bundle.join("edl.json").exists());
        // Continuar não recomeça pela gravação que reprovou: a nova passa e a lembrança some.
        assert_eq!(load_rejected(&bundle).len(), 1);
        write_test_wav(&vault.join("chuva").join("rain_light_garden.wav"), 12, 300.0, 0.22);
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let resumed = run_team(&paths, &roots, &bundle, || {}).unwrap().edl.unwrap();
        let old = &first.edl.unwrap().tracks[0].segments[0].source_clip_id;
        assert!(resumed.tracks.iter().flat_map(|t| &t.segments).all(|s| s.source_clip_id != *old));
        assert!(load_rejected(&bundle).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn v5_chat_plan_edits_finished_audio() {
        let base = std::env::temp_dir().join(format!("audion_v5chat_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        seed_test_vault(&vault);
        write_test_wav(&vault.join("trovoadas").join("thunder_clap_close.wav"), 8, 60.0, 0.4);
        let paths = AppPaths::resolve(Some(base.join("data"))).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let info = create_project(
            &paths,
            "Chuva com Lareira",
            Some("chuva na janela com lareira, sem trovoes"),
            Some("dormir_profundo"),
            Some("equilibrada"),
            None,
            36000,
            None,
        )
        .unwrap();
        let bundle = PathBuf::from(&info.bundle_path);
        run_builtin_sound_design_team(&paths, &roots, &bundle, || {}).unwrap();

        // O resumo cabe em poucas linhas e cita as camadas.
        let edl0: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).unwrap()).unwrap();
        let summary = mix_summary(&edl0);
        assert!(summary.len() < 4000, "resumo grande demais: {}", summary.len());
        // Pedir uma cena mais calma não deve aumentar uma camada quase silenciosa.
        let mut calm = edl0.clone();
        calm.tracks[0].role = TrackRole::SecondaryTexture;
        for (before, expected) in [(-47.0, -48.0), (12.0, 10.0)] {
            calm.tracks[0].gain_db = before;
            apply_single_clause("mais calmo", &mut calm, &paths, &mut vec![], &mut None).unwrap();
            assert_eq!(calm.tracks[0].gain_db, expected);
        }
        let prompt = build_chat_prompt(&summary, "aumente o som da lareira");
        assert!(prompt.contains("trk_"));

        // Plano com texto em volta (como os modelos costumam responder).
        let reply = "Claro!\n```json\n{\"resposta\":\"Lareira mais presente.\",\"acoes\":[{\"acao\":\"volume\",\"faixa\":\"lareira\",\"delta_db\":3},{\"acao\":\"trovoes\",\"inicio_h\":2,\"fim_h\":6,\"quantidade\":5}]}\n```";
        let plan = parse_chat_plan(reply).unwrap();
        assert_eq!(plan.acoes.len(), 2);

        let fire_before = edl0.tracks.iter().find(|t| t.id == "trk_fire").map(|t| t.gain_db);
        let out = apply_chat_plan(&paths, &roots, &bundle, &plan, "claude").unwrap();
        assert!(out.message.message.contains("Lareira mais presente"));
        let edl1: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).unwrap()).unwrap();
        if let Some(b) = fire_before {
            let a = edl1.tracks.iter().find(|t| t.id == "trk_fire").unwrap().gain_db;
            assert!((a - (b + 3.0).min(edl::TRACK_GAIN_MAX_DB)).abs() < 1e-6, "lareira {} -> {}", b, a);
        }
        // Trovões viram eventos curtos dentro da janela pedida, nunca um clipe esticado.
        let th = edl1.tracks.iter().find(|t| t.id == "trk_thunder").expect("faixa de trovões");
        assert!(!th.segments.is_empty() && th.segments.len() <= 5);
        for sg in &th.segments {
            assert_eq!(sg.remix_mode, RemixMode::OneShotEvent);
            assert!(sg.timeline_end_sec - sg.timeline_start_sec <= 41.0);
            assert!(sg.timeline_start_sec >= 7200.0 - 1.0 && sg.timeline_start_sec <= 21600.0);
        }
        assert!(th.dsp_chain.as_ref().unwrap().pan_automation.is_some());

        // Pedido que o intérprete local não entende: erro honesto e nada muda.
        let v_before = count_history(&bundle);
        let err = apply_chat_instruction(&paths, &roots, &bundle, "faça algo bonito com o céu").unwrap_err();
        assert_eq!(err.to_string(), NOT_UNDERSTOOD);
        assert_eq!(count_history(&bundle), v_before);

        // Pedir menos de uma camada que não existe não pode criá-la.
        for pedido in ["diminuir trovoes", "menos trovoes", "sem trovoes", "abaixar o trovao"] {
            let mut none = edl0.clone();
            none.tracks.retain(|t| t.role != TrackRole::EventDrama);
            let before = none.tracks.len();
            assert!(apply_single_clause(pedido, &mut none, &paths, &mut vec![], &mut None).is_err(), "{pedido}");
            assert_eq!(none.tracks.len(), before, "{pedido}");
        }
        // Vídeo de 10 min: respeita o número pedido; sem número, de 3 a 4. Todos abaixo da chuva
        // e sem encostar uns nos outros, mesmo com pedidos seguidos.
        let mut short = edl0.clone();
        short.tracks.retain(|t| t.role != TrackRole::EventDrama);
        short.total_duration_sec = 600;
        let ask = |edl: &mut Edl, text: &str| {
            let count = |edl: &Edl| edl.tracks.iter().filter(|t| t.id == "trk_thunder").map(|t| t.segments.len()).sum::<usize>();
            let before = count(edl);
            apply_single_clause(text, edl, &paths, &mut vec![], &mut None).unwrap();
            count(edl) - before
        };
        assert_eq!(ask(&mut short.clone(), "coloque mais 5 trovoes ao longe"), 5);
        assert_eq!(ask(&mut short.clone(), "adicionar dois trovoes"), 2);
        assert_eq!(ask(&mut short.clone(), "coloque um trovao"), 1);
        assert!((3..=4).contains(&ask(&mut short, "coloque mais trovoes ao longe")));
        assert!(ask(&mut short, "coloque mais 3 trovoes") >= 2);
        let lufs = |id: &str| catalog::get_clip_by_id(&paths.catalog_db, id).unwrap().entry.integrated_lufs;
        let beds = base_beds(&short);
        let thunder = short.tracks.iter().find(|t| t.id == "trk_thunder").unwrap();
        for pair in thunder.segments.windows(2) { assert!(pair[1].timeline_start_sec > pair[0].timeline_end_sec); }
        for s in &thunder.segments {
            let at = s.timeline_start_sec;
            let rain = beds.iter().filter(|(_, b)| b.timeline_start_sec <= at && at < b.timeline_end_sec)
                .map(|(gain, b)| gain + lufs(&b.source_clip_id) + crate::remix::evaluate_automation_db(b.automation_points.as_ref(), at))
                .fold(f64::NEG_INFINITY, f64::max);
            let peak = s.automation_points.iter().flatten().map(|p| p.gain_db).fold(f64::NEG_INFINITY, f64::max);
            assert!(lufs(&s.source_clip_id) + thunder.gain_db + peak <= rain - 1.9, "trovão acima da chuva");
        }

        // Gravações muito baixas: a calibração passa dos antigos 25 dB e o projeto continua válido.
        let mut quiet = edl0.clone();
        quiet.tracks.retain(|t| t.role == TrackRole::BaseAmbience);
        let gain_db = |edl: &Edl| {
            let mut mixer = ChunkedMixer::new(edl, &paths.catalog_db, &roots, Some(&paths.cache_dir)).unwrap().for_offline_render();
            20.0 * render::estimate_calibration_gain(edl, &mut mixer).unwrap().log10()
        };
        let cut = 30.0 - gain_db(&quiet);
        for t in &mut quiet.tracks { t.gain_db -= cut; }
        let gain = gain_db(&quiet);
        assert!((gain - 30.0).abs() < 1.5, "ganho {gain}");
        quiet.cached_calibration_gain = Some(10f64.powf(gain / 20.0));
        edl::validate_edl(&mut quiet, Some(&paths.catalog_db)).unwrap();

        // "coloque trovoadas" pelo intérprete local também vira eventos.
        apply_chat_instruction(&paths, &roots, &bundle, "coloque trovoadas").unwrap();
        let edl2: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).unwrap()).unwrap();
        let th2 = edl2.tracks.iter().find(|t| t.id == "trk_thunder").unwrap();
        assert!(th2.segments.iter().all(|sg| sg.timeline_end_sec - sg.timeline_start_sec <= 41.0));

        // Camada inexistente: erro, nada salvo.
        let bad = ChatPlan { resposta: String::new(), acoes: vec![ChatAction::Volume { faixa: "trk_nao_existe".into(), delta_db: Some(2.0), valor_db: None }] };
        let v2 = count_history(&bundle);
        assert!(apply_chat_plan(&paths, &roots, &bundle, &bad, "claude").is_err());
        assert_eq!(count_history(&bundle), v2);
        let _ = std::fs::remove_dir_all(&base);
    }



    #[test]
    fn priorities_pin_prefer_folder_and_rotate_recent_sounds() {
        let base = std::env::temp_dir().join(format!("pluvora_prioridades_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        for (path, seconds, hz) in [
            ("calha boa/gutter_rain_flow_a.wav", 30, 300.0), ("chuva/gutter_drain_flow_b.wav", 30, 320.0),
            ("chuva/rain_on_leaves_tree.wav", 30, 500.0), ("chuva/tree_leaves_rain_b.wav", 30, 520.0),
            ("trovao/thunder_roll_far.wav", 8, 80.0), ("trovao/thunder_crack_near.wav", 6, 90.0),
            ("metal/rain_metal_bucket.wav", 30, 900.0),
        ] {
            write_test_wav(&vault.join(path), seconds, hz, 0.2);
        }
        let paths = AppPaths::resolve(Some(base.join("data"))).unwrap();
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&paths.catalog_db, &roots, |_| {}).unwrap();
        let id = |path: &str| catalog::find_by_relative_path(&paths.catalog_db, &roots, path).unwrap().clip_id;
        let scene: ScenePlan = serde_json::from_value(serde_json::json!({
            "environment_mode": "outdoor", "included_elements": [], "excluded_elements": [], "suggested_sensation": "relaxar",
            "suggested_preset": "", "suggested_occlusion_pct": 0.0, "suggested_reverb_mix": 0.0, "act_blueprint": [],
            "visual_cues": [], "acoustic_summary": "", "warmth_score": 0.5, "brightness_score": 0.5, "forest_score": 0.5,
        })).unwrap();
        let map = serde_json::json!({ "posicao_ouvinte": "varanda da casa", "camadas": [
            { "tipo": "cama", "som": "água escorrendo na calha", "arquivo": "chuva/gutter_drain_flow_b.wav", "inicio": "00:00:00", "fim": "01:00:00", "volume_db": -12.0 },
            { "tipo": "cama", "som": "chuva nas folhas das árvores", "arquivo": "chuva/rain_on_leaves_tree.wav", "inicio": "00:00:00", "fim": "01:00:00", "volume_db": -16.0 },
            { "tipo": "evento", "som": "trovão distante", "arquivo": "trovao/thunder_roll_far.wav", "inicio": "00:10:00", "fim": "00:50:00", "volume_db": -10.0 },
        ]});
        let priorities = designer::Priorities {
            folders: vec!["Calha Boa".into()],
            pinned: vec![
                designer::Pin { file: "metal/rain_metal_bucket.wav".into(), role: designer::PinRole::Cama },
                designer::Pin { file: "trovao/thunder_crack_near.wav".into(), role: designer::PinRole::Evento },
            ],
            ..Default::default()
        };
        let pins = priorities.pinned.iter()
            .map(|pin| (pin.role, catalog::find_by_relative_path(&paths.catalog_db, &roots, &pin.file).unwrap())).collect();
        // As folhas do vídeo de ontem: a IA as escolheu mesmo assim (ela vê o uso no catálogo
        // e decide pela cena); o rodízio do motor vale para a busca.
        let recent: HashMap<String, f64> = [(id("chuva/rain_on_leaves_tree.wav"), 1.0)].into_iter().collect();
        let wishes = narrative::Wishes { retry: 0, priorities: &priorities, pins, recent_weight: &recent, sleep: false, car: false };
        let result = narrative::resolve(&paths, &roots, &scene, 3600.0, Some(&map), &HashSet::new(), &wishes);
        let chosen: Vec<(&str, bool)> = result.layers.iter().map(|layer| (layer.clip.filename.as_str(), layer.pinned)).collect();
        assert_eq!(chosen, [
            ("gutter_drain_flow_b.wav", false),  // escolha da IA mantida (ela já via a pasta preferida)
            ("rain_on_leaves_tree.wav", false),  // escolha da IA mantida
            ("thunder_crack_near.wav", true),    // obrigatório assumiu a camada de trovão
            ("rain_metal_bucket.wav", true),     // obrigatório sem camada parecida: camada nova
        ], "{:#?}", result.priority_notes);
        let added = &result.layers[3];
        assert!(!added.event && added.start == 0.0 && added.end == 3600.0);
        assert!(result.priority_notes.iter().any(|note| note.contains("Pastas preferidas: 0 de 4")), "{:?}", result.priority_notes);
        // Sem espaço para todas as faixas, os obrigatórios ficam.
        let kept = narrative::select(&result.layers, 2);
        assert_eq!(kept, [2, 3]);
        // Sem prioridades, a escolha da IA vale (só o rodízio age).
        let empty = designer::Priorities::default();
        let plain = narrative::Wishes { retry: 0, priorities: &empty, pins: Vec::new(), recent_weight: &HashMap::new(), sleep: false, car: false };
        let result = narrative::resolve(&paths, &roots, &scene, 3600.0, Some(&map), &HashSet::new(), &plain);
        let chosen: Vec<&str> = result.layers.iter().map(|layer| layer.clip.filename.as_str()).collect();
        assert_eq!(chosen, ["gutter_drain_flow_b.wav", "rain_on_leaves_tree.wav", "thunder_roll_far.wav"]);
        assert!(result.priority_notes.is_empty());
        // Na busca (camada sem indicação da IA) a pasta preferida vem primeiro e o rodízio
        // decide o empate: a de ontem perde para a inédita.
        let mut searched = map.clone();
        searched["camadas"][0]["arquivo"] = serde_json::Value::Null;
        searched["camadas"][1]["arquivo"] = serde_json::Value::Null;
        let folders = designer::Priorities { folders: vec!["Calha Boa".into()], ..Default::default() };
        let rotated = narrative::Wishes { retry: 0, priorities: &folders, pins: Vec::new(), recent_weight: &recent, sleep: false, car: false };
        let result = narrative::resolve(&paths, &roots, &scene, 3600.0, Some(&searched), &HashSet::new(), &rotated);
        assert_eq!(result.layers[0].clip.filename, "gutter_rain_flow_a.wav");
        assert_eq!(result.layers[1].clip.filename, "tree_leaves_rain_b.wav");
        // Só há gravações reprovadas para as folhas: a camada fica nas primeiras tentativas e sai
        // na quarta. As outras continuam.
        let rejected: HashMap<String, f64> = ["chuva/rain_on_leaves_tree.wav", "chuva/tree_leaves_rain_b.wav"]
            .iter().map(|path| (id(path), narrative::REJECTED_WEIGHT)).collect();
        for (retry, layers) in [(1, 3), (3, 2)] {
            let wishes = narrative::Wishes { retry, priorities: &empty, pins: Vec::new(), recent_weight: &rejected, sleep: false, car: false };
            let result = narrative::resolve(&paths, &roots, &scene, 3600.0, Some(&searched), &HashSet::new(), &wishes);
            assert_eq!(result.layers.len(), layers, "take {retry}");
            assert_eq!(result.gaps.len(), 3 - layers);
        }
        // Só gravação recente do canal: sai se a camada já reprovou um take; a versão 4 de um
        // vídeo, que começa mais adiante na contagem, não perde camada na primeira tentativa.
        let recent = crate::creative::COOLDOWN_WEIGHT;
        for (first, layers) in [(narrative::REJECTED_WEIGHT, 2), (recent, 3)] {
            let weight: HashMap<String, f64> = [(id("chuva/rain_on_leaves_tree.wav"), first), (id("chuva/tree_leaves_rain_b.wav"), recent)].into_iter().collect();
            let wishes = narrative::Wishes { retry: 3, priorities: &empty, pins: Vec::new(), recent_weight: &weight, sleep: false, car: false };
            assert_eq!(narrative::resolve(&paths, &roots, &scene, 3600.0, Some(&searched), &HashSet::new(), &wishes).layers.len(), layers);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

mod rotation;

/// Mantém cada evento ao menos 2 dB abaixo do que a base toca naquele instante. O ajuste é do
/// evento, não da faixa: um trovão num trecho calmo não apaga os outros.
fn limit_events(edl: &mut Edl, analyses: &HashMap<String, ClipDetailedAnalysis>, catalog_lufs: &HashMap<String, f64>) {
    let level=|id:&str|analyses.get(id).map(|a|a.integrated_lufs)
        .or_else(||catalog_lufs.get(id).copied()).unwrap_or(-23.);
    let beds=base_beds(edl);
    for t in edl.tracks.iter_mut().filter(|t|t.role==TrackRole::EventDrama) {
        keep_below_base(&beds,&level,t.gain_db,&mut t.segments);
    }
}

/// Trechos da base, com o volume da faixa de cada um.
pub(crate) fn base_beds(edl: &Edl) -> Vec<(f64, Segment)> {
    edl.tracks.iter().filter(|t|t.role==TrackRole::BaseAmbience)
        .flat_map(|t|t.segments.iter().map(|s|(t.gain_db,s.clone()))).collect()
}

pub(crate) fn keep_below_base(beds: &[(f64, Segment)], level: &dyn Fn(&str) -> f64, gain_db: f64, events: &mut [Segment]) {
    for s in events {
        let start=s.timeline_start_sec;
        // Na emenda de dois trechos quem manda é o mais alto.
        let base=beds.iter().filter(|(_,b)|b.timeline_start_sec<=start && start<b.timeline_end_sec)
            .map(|(gain,b)|gain+level(&b.source_clip_id)+crate::remix::evaluate_automation_db(b.automation_points.as_ref(),start))
            .fold(f64::NEG_INFINITY,f64::max);
        if !base.is_finite() {continue}
        let peak=s.automation_points.iter().flatten().map(|p|p.gain_db).reduce(f64::max).unwrap_or(0.);
        let excess=level(&s.source_clip_id)+gain_db+peak-(base-2.);
        if excess<=0. {continue}
        for p in s.automation_points.get_or_insert_with(||vec![AutomationPoint{time_sec:start,gain_db:0., linear: None }]) {
            p.gain_db=(p.gain_db-excess).max(-60.);
        }
    }
}
