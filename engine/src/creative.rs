//! Direção criativa v4: nada de template fixo.
//!
//! Para cada vídeo, o **Diretor Criativo** sorteia várias propostas completas (ganhos, posições,
//! janelas de entrada das camadas, densidade de trovões, histórias espaciais, microeventos, drift)
//! e o **Revisor** compara cada proposta com o histórico dos vídeos anteriores, escolhendo a que
//! fica mais longe de tudo o que já foi feito. O **Auditor de Originalidade** mede depois quanto do
//! áudio-fonte (clipe + trecho) repete vídeos anteriores.
//!
//! Tudo é determinístico a partir da seed: a mesma seed reproduz o mesmo vídeo; uma seed nova
//! gera uma variação inédita.

use crate::edl::Edl;
use crate::uniqueness;
use crate::util;
use anyhow::Result;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Tipos de microevento que o estúdio sabe procurar no acervo.
/// `keywords` filtra o resultado da busca para garantir que o clipe é mesmo daquele tipo.
pub struct MicroEventKind {
    pub key: &'static str,
    pub label: &'static str,
    pub query: &'static str,
    pub keywords: &'static [&'static str],
    /// Só faz sentido ao ar livre / perto de natureza.
    pub outdoor_only: bool,
    /// Prefere o último terço do vídeo (ex.: pássaros quando a chuva passa).
    pub late_bias: bool,
}

/// Palavras inteiras (sem acento) que identificam cada tipo. Um `*` no fim aceita prefixo
/// (ex.: `goteir*` casa com "goteira" e "goteiras"), mas só para radicais com 5+ letras.
pub const MICRO_EVENT_KINDS: &[MicroEventKind] = &[
    MicroEventKind { key: "goteira", label: "Goteira", query: "goteira drip dripping balde bucket", keywords: &["goteir*", "drip", "drips", "dripping", "balde", "bucket"], outdoor_only: false, late_bias: false },
    MicroEventKind { key: "madeira", label: "Madeira estalando", query: "madeira rangido creak wood", keywords: &["madeira", "rangido", "rangidos", "rangendo", "creak", "creaks", "creaking", "creaky", "wood", "wooden"], outdoor_only: false, late_bias: false },
    MicroEventKind { key: "passaro", label: "Pássaro ao longe", query: "passaro bird canto birdsong", keywords: &["passaro", "passaros", "passarinho", "bird", "birds", "birdsong", "sabia"], outdoor_only: false, late_bias: true },
    MicroEventKind { key: "carro", label: "Carro na pista molhada", query: "carro car passando passing estrada molhada wet road", keywords: &["passing", "passando", "passby", "driveby", "traffic", "transito"], outdoor_only: false, late_bias: false },
    MicroEventKind { key: "coruja", label: "Coruja", query: "coruja owl", keywords: &["coruja", "corujas", "owl", "owls"], outdoor_only: true, late_bias: false },
    MicroEventKind { key: "sapo", label: "Sapos", query: "sapo frog", keywords: &["sapo", "sapos", "frog", "frogs", "toad", "toads"], outdoor_only: true, late_bias: false },
    MicroEventKind { key: "sino_vento", label: "Sino de vento", query: "sino de vento wind chime mensageiro", keywords: &["sino", "sinos", "chime", "chimes", "mensageiro"], outdoor_only: false, late_bias: false },
    MicroEventKind { key: "calha", label: "Água na calha", query: "calha gutter escorrendo water runoff", keywords: &["calha", "calhas", "gutter", "gutters", "runoff", "downspout"], outdoor_only: false, late_bias: false },
];

/// Palavras que tiram um clipe da lista de microeventos: ele é uma cama de chuva/trovão, não um evento.
pub const MICRO_EVENT_BLOCKLIST: &[&str] = &[
    "thunder", "thunders", "trovao", "trovoes", "trovoada", "trovoadas", "storm", "tempestade",
    "interior", "inside", "dentro",
];

/// Casa palavras inteiras: "telha" não casa com "telhado", "car" não casa com "carvalho".
pub fn matches_keywords(normalized_text: &str, keywords: &[&str]) -> bool {
    let tokens: Vec<&str> = normalized_text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    keywords.iter().any(|kw| {
        if let Some(stem) = kw.strip_suffix('*') {
            stem.len() >= 5 && tokens.iter().any(|t| t.starts_with(stem))
        } else if kw.contains(' ') {
            let phrase: Vec<&str> = kw.split(' ').collect();
            tokens.windows(phrase.len()).any(|window| window == phrase)
        } else {
            tokens.iter().any(|t| t == kw)
        }
    })
}

/// Um movimento espacial de uma camada (gerado, nunca escolhido de uma lista fixa).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SpatialPath {
    /// Papel da camada: "heavy" | "nature" | "wind" | "base".
    pub layer: String,
    /// Waypoints em fração da duração: (fração, pan, distância).
    pub waypoints: Vec<[f64; 3]>,
    /// Frase curta para o relatório ("a chuva forte vem da esquerda e se afasta").
    pub story: String,
}

/// Todas as decisões criativas de UM vídeo. Fica salvo na EDL e no histórico.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CreativeBrief {
    pub seed: u64,
    pub variation: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_variety: Option<f64>,
    pub base_gain_db: f64,
    pub heavy_gain_db: f64,
    pub nature_gain_db: f64,
    pub wind_gain_db: f64,
    pub thunder_gain_db: f64,
    pub base_pan: f64,
    pub heavy_pan: f64,
    pub nature_pan: f64,
    pub wind_pan: f64,
    /// Fração da duração onde a camada densa entra.
    pub heavy_start_frac: f64,
    /// Janela do vento (frações).
    pub wind_window: [f64; 2],
    /// Multiplicador da quantidade de trovões (0,4 .. 1,7).
    pub thunder_density: f64,
    /// -1 = trovões mais à esquerda, +1 = mais à direita.
    pub thunder_side_bias: f64,
    /// Variação dos tamanhos dos atos (somada às frações da sensação e renormalizada).
    pub act_jitter: Vec<f64>,
    /// Variação de ganho por ato (dB).
    pub act_gain_jitter_db: Vec<f64>,
    pub spatial_paths: Vec<SpatialPath>,
    /// Microeventos escolhidos para este vídeo (chaves de `MICRO_EVENT_KINDS`).
    pub micro_event_kinds: Vec<String>,
    /// Microeventos por hora (antes do ajuste da sensação).
    pub micro_events_per_hour: f64,
    /// Profundidade do movimento espectral lento (dB).
    pub drift_depth_db: f64,
    /// Escolha entre variações de busca no acervo (muda quais gravações entram).
    pub search_flavor: u32,
    /// Distância criativa até o vídeo anterior mais parecido (0..1, maior = mais diferente).
    #[serde(default)]
    pub novelty_score: f64,
}

/// Resumo do que já foi feito, montado pelo Revisor a partir do histórico local.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct HistoryDigest {
    pub videos_reviewed: usize,
    pub recent_titles: Vec<String>,
    /// clip_id -> em quantos vídeos recentes apareceu.
    pub clip_usage: HashMap<String, u32>,
    /// clip_id -> uso ponderado pela recência: o vídeo mais recente vale 1, o anterior
    /// 0,9, o outro 0,81... (rodízio: um som do vídeo de ontem pesa mais que um de 30 vídeos atrás).
    #[serde(default)]
    pub clip_weight: HashMap<String, f64>,
    pub recent_event_kinds: HashMap<String, u32>,
    pub recent_stories: Vec<String>,
    #[serde(skip)]
    pub recent_vectors: Vec<Vec<f64>>,
    pub summary: String,
}

/// Mistura determinística de seeds para dar a cada agente seu próprio gerador.
/// Mudar a lógica de um agente não altera os sorteios dos outros.
pub fn agent_seed(seed: u64, agent: &str, variation: u32) -> u64 {
    let h = blake3::hash(format!("{}:{}:{}", seed, agent, variation).as_bytes());
    let b = h.as_bytes();
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]).max(1)
}

pub fn agent_rng(seed: u64, agent: &str, variation: u32) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(agent_seed(seed, agent, variation))
}

fn side_word(p: f64) -> &'static str {
    if p < -0.25 {
        "esquerda"
    } else if p > 0.25 {
        "direita"
    } else {
        "centro"
    }
}

fn layer_word(layer: &str) -> &'static str {
    match layer {
        "heavy" => "A chuva densa",
        "nature" => "A ambiência",
        "wind" => "O vento",
        _ => "A chuva base",
    }
}

/// Gera um caminho espacial novo (passeio aleatório suave), com a frase que o descreve.
fn random_path(layer: &str, rng: &mut ChaCha8Rng) -> SpatialPath {
    let n = rng.gen_range(3..=7usize);
    let pan_range: f64 = match layer {
        "base" => rng.gen_range(0.05..=0.22),
        "wind" => rng.gen_range(0.30..=0.70),
        _ => rng.gen_range(0.20..=0.60),
    };
    let dist_max: f64 = match layer {
        "base" => rng.gen_range(0.0..=0.15),
        _ => rng.gen_range(0.15..=0.65),
    };
    let mut fracs: Vec<f64> = (0..n).map(|_| rng.gen_range(0.0..1.0)).collect();
    fracs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    fracs[0] = 0.0;
    if let Some(l) = fracs.last_mut() {
        *l = 1.0;
    }
    // Pontos quase juntos viravam um salto de lado: metade do caminho é espaçada por igual.
    for (i, f) in fracs.iter_mut().enumerate() {
        *f = 0.5 * *f + 0.5 * i as f64 / (n - 1) as f64;
    }
    let mut pan: f64 = rng.gen_range(-pan_range..=pan_range);
    let mut dist: f64 = rng.gen_range(0.0..=dist_max);
    let mut wps = Vec::with_capacity(n);
    for f in fracs {
        wps.push([f, pan, dist]);
        pan = (pan + rng.gen_range(-pan_range..=pan_range)).clamp(-pan_range, pan_range);
        dist = (dist + rng.gen_range(-dist_max * 0.7..=dist_max * 0.7)).clamp(0.0, dist_max);
    }
    let first = wps[0];
    let last = wps[wps.len() - 1];
    let max_d = wps.iter().map(|w| w[2]).fold(0.0, f64::max);
    let mut story = format!("{} começa à {}", layer_word(layer), side_word(first[1]));
    if side_word(first[1]) != side_word(last[1]) {
        story.push_str(&format!(" e termina à {}", side_word(last[1])));
    }
    if last[2] > first[2] + 0.15 {
        story.push_str(", afastando-se aos poucos");
    } else if first[2] > last[2] + 0.15 {
        story.push_str(", chegando mais perto com o tempo");
    } else if max_d > 0.35 {
        story.push_str(", vai e volta de longe");
    }
    story = story.replace("à centro", "no centro");
    SpatialPath {
        layer: layer.to_string(),
        waypoints: wps,
        story,
    }
}

/// Diretor Criativo: sorteia UMA proposta completa a partir de um gerador.
pub fn generate_brief(seed: u64, variation: u32, candidate: u32, act_count: usize) -> CreativeBrief {
    let mut rng = agent_rng(seed, &format!("diretor#{}", candidate), variation);
    let ws: f64 = rng.gen_range(0.05..=0.45);
    let we: f64 = (ws + rng.gen_range(0.30..=0.60)).min(0.97);
    let mut layers: Vec<&str> = vec!["base", "heavy", "nature", "wind"];
    layers.shuffle(&mut rng);
    let moving = rng.gen_range(2..=4usize);
    let spatial_paths = layers
        .into_iter()
        .take(moving)
        .map(|l| random_path(l, &mut rng))
        .collect();
    let mut kinds: Vec<String> = MICRO_EVENT_KINDS.iter().map(|k| k.key.to_string()).collect();
    kinds.shuffle(&mut rng);
    let n_kinds = rng.gen_range(2..=4usize);
    kinds.truncate(n_kinds);
    CreativeBrief {
        seed,
        variation,
        base_gain_db: rng.gen_range(-3.0..=-0.5),
        heavy_gain_db: rng.gen_range(-8.5..=-3.5),
        nature_gain_db: rng.gen_range(-12.5..=-7.0),
        wind_gain_db: rng.gen_range(-11.0..=-6.0),
        thunder_gain_db: rng.gen_range(-6.0..=-1.5),
        base_pan: rng.gen_range(-0.08..=0.08),
        heavy_pan: rng.gen_range(-0.25..=0.25),
        nature_pan: rng.gen_range(-0.30..=0.30),
        wind_pan: rng.gen_range(-0.20..=0.20),
        heavy_start_frac: if rng.gen_bool(0.45) { 0.0 } else { rng.gen_range(0.02..=0.20) },
        wind_window: [ws, we],
        thunder_density: rng.gen_range(0.4..=1.7),
        thunder_side_bias: rng.gen_range(-0.7..=0.7),
        act_jitter: (0..act_count).map(|_| rng.gen_range(-0.35..=0.35)).collect(),
        act_gain_jitter_db: (0..act_count).map(|_| rng.gen_range(-0.7..=0.7)).collect(),
        spatial_paths,
        micro_event_kinds: kinds,
        micro_events_per_hour: rng.gen_range(1.2..=5.5),
        drift_depth_db: rng.gen_range(0.6..=2.2),
        search_flavor: rng.gen_range(0..4),
        novelty_score: 0.0,
        loop_variety: Some(rng.gen_range(0.25..=0.75)),
    }
}

/// Vetor numérico da proposta, usado para medir "quão diferente" ela é das anteriores.
pub fn brief_vector(b: &CreativeBrief) -> Vec<f64> {
    let mut v = vec![
        (b.base_gain_db + 3.0) / 2.5,
        (b.heavy_gain_db + 8.5) / 5.0,
        (b.nature_gain_db + 12.5) / 5.5,
        (b.wind_gain_db + 11.0) / 5.0,
        (b.thunder_gain_db + 6.0) / 4.5,
        (b.heavy_pan + 0.25) / 0.5,
        (b.nature_pan + 0.30) / 0.6,
        (b.wind_pan + 0.20) / 0.4,
        b.heavy_start_frac / 0.2,
        b.wind_window[0] / 0.45,
        b.wind_window[1],
        (b.thunder_density - 0.4) / 1.3,
        (b.thunder_side_bias + 0.7) / 1.4,
        (b.micro_events_per_hour - 1.2) / 4.3,
        (b.drift_depth_db - 0.6) / 1.6,
        b.search_flavor as f64 / 3.0,
    ];
    for k in MICRO_EVENT_KINDS {
        v.push(if b.micro_event_kinds.iter().any(|x| x == k.key) { 1.0 } else { 0.0 });
    }
    for layer in ["base", "heavy", "nature", "wind"] {
        let p = b.spatial_paths.iter().find(|p| p.layer == layer);
        let (start_pan, end_pan, mean_d) = match p {
            Some(p) => {
                let n = p.waypoints.len().max(1) as f64;
                (
                    p.waypoints[0][1],
                    p.waypoints[p.waypoints.len() - 1][1],
                    p.waypoints.iter().map(|w| w[2]).sum::<f64>() / n,
                )
            }
            None => (0.0, 0.0, 0.0),
        };
        v.push((start_pan + 1.0) / 2.0);
        v.push((end_pan + 1.0) / 2.0);
        v.push(mean_d);
    }
    v
}

fn vec_distance(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()).max(1);
    let s: f64 = a.iter().zip(b.iter()).map(|(x, y)| (x - y) * (x - y)).sum();
    (s / n as f64).sqrt()
}

pub fn init_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS creative_history (
            project_id TEXT PRIMARY KEY,
            video_title TEXT NOT NULL,
            created_at TEXT NOT NULL,
            brief_json TEXT NOT NULL,
            vector_json TEXT NOT NULL
        );
        "#,
    )?;
    Ok(())
}

/// Revisor: lê rapidamente o histórico local (SQLite) e resume o que já foi usado.
/// Ignora o próprio projeto, para que refazer um vídeo não o compare consigo mesmo.
pub fn review_history(db_path: &Path, exclude_project_id: Option<&str>, limit: usize) -> Result<HistoryDigest> {
    let mut d = HistoryDigest::default();
    if !db_path.exists() {
        d.summary = "Nenhum vídeo anterior registrado ainda.".into();
        return Ok(d);
    }
    let conn = Connection::open(db_path)?;
    uniqueness::init_tables(&conn)?;
    init_tables(&conn)?;
    let excl = exclude_project_id.unwrap_or("");

    let mut recent_ids: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT project_id, video_title FROM projects_history WHERE project_id != ?1
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![excl, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for (id, title) in rows.flatten() {
            recent_ids.push(id);
            d.recent_titles.push(title);
        }
    }
    d.videos_reviewed = recent_ids.len();

    {
        let mut stmt = conn.prepare("SELECT DISTINCT source_clip_id FROM used_slices WHERE project_id = ?1")?;
        for (age, pid) in recent_ids.iter().enumerate() {
            let rows = stmt.query_map([pid], |r| r.get::<_, String>(0))?;
            for c in rows.flatten() {
                *d.clip_weight.entry(c.clone()).or_insert(0.0) += 0.9f64.powi(age as i32);
                *d.clip_usage.entry(c).or_insert(0) += 1;
            }
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT brief_json, vector_json FROM creative_history WHERE project_id != ?1
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![excl, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for (bj, vj) in rows.flatten() {
            if let Ok(v) = serde_json::from_str::<Vec<f64>>(&vj) {
                d.recent_vectors.push(v);
            }
            if let Ok(b) = serde_json::from_str::<CreativeBrief>(&bj) {
                for k in &b.micro_event_kinds {
                    *d.recent_event_kinds.entry(k.clone()).or_insert(0) += 1;
                }
                for p in &b.spatial_paths {
                    if d.recent_stories.len() < 12 {
                        d.recent_stories.push(p.story.clone());
                    }
                }
            }
        }
    }

    let mut top: Vec<(&String, &u32)> = d.clip_usage.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1));
    let overused = top.iter().filter(|(_, n)| **n >= 2).count();
    d.summary = if d.videos_reviewed == 0 {
        "Nenhum vídeo anterior registrado ainda: este será a referência inicial.".into()
    } else {
        format!(
            "Revisei {} vídeo(s) anterior(es) ({}). {} gravação(ões) aparecem em 2+ vídeos e terão prioridade baixa; {} proposta(s) criativa(s) antigas servem de referência para não repetir.",
            d.videos_reviewed,
            d.recent_titles.iter().take(3).cloned().collect::<Vec<_>>().join(", "),
            overused,
            d.recent_vectors.len()
        )
    };
    Ok(d)
}

/// Revisor + Diretor: gera `candidates` propostas e escolhe a mais distante do histórico.
pub fn choose_brief(
    seed: u64,
    variation: u32,
    act_count: usize,
    digest: &HistoryDigest,
    candidates: u32,
) -> CreativeBrief {
    let mut best: Option<(f64, CreativeBrief)> = None;
    for c in 0..candidates.max(1) {
        let mut b = generate_brief(seed, variation, c, act_count);
        let v = brief_vector(&b);
        let min_dist = digest
            .recent_vectors
            .iter()
            .map(|o| vec_distance(&v, o))
            .fold(f64::INFINITY, f64::min);
        // Penaliza microeventos que já apareceram muito nos últimos vídeos.
        let event_penalty: f64 = b
            .micro_event_kinds
            .iter()
            .map(|k| *digest.recent_event_kinds.get(k).unwrap_or(&0) as f64)
            .sum::<f64>()
            * 0.01;
        let novelty = if min_dist.is_finite() { min_dist } else { 1.0 };
        let score = novelty - event_penalty;
        b.novelty_score = (novelty * 1000.0).round() / 1000.0;
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, b));
        }
    }
    best.map(|(_, b)| b).unwrap_or_else(|| generate_brief(seed, variation, 0, act_count))
}

pub fn record_brief(db_path: &Path, project_id: &str, title: &str, brief: &CreativeBrief) -> Result<()> {
    let conn = Connection::open(db_path)?;
    init_tables(&conn)?;
    conn.execute(
        "INSERT OR REPLACE INTO creative_history (project_id, video_title, created_at, brief_json, vector_json)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            project_id,
            title,
            util::now_iso(),
            serde_json::to_string(brief)?,
            serde_json::to_string(&brief_vector(brief))?,
        ],
    )?;
    Ok(())
}

/// Resultado do Auditor de Originalidade.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct OriginalityReport {
    /// % do tempo de áudio cujo trecho-fonte (clipe + janela) também aparece no vídeo anterior mais parecido.
    pub max_source_reuse_pct: f64,
    pub closest_video: Option<String>,
    /// Distância criativa até a proposta anterior mais parecida (0..1).
    pub creative_distance: f64,
    #[serde(default)] pub creative_similarity: f64,
    pub approved: bool,
    pub notes: Vec<String>,
    /// Gravações desta EDL que repetem o vídeo mais parecido (o próximo take as evita).
    #[serde(skip)]
    pub repeated_clips: Vec<String>,
}

fn overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[1].min(b[1]) - a[0].max(b[0])).max(0.0)
}

/// Auditor de Originalidade: compara os trechos-fonte usados nesta EDL com os de cada vídeo anterior.
pub fn audit_originality(
    db_path: &Path,
    edl: &Edl,
    digest: &HistoryDigest,
    reuse_limit_pct: f64,
) -> Result<OriginalityReport> {
    let mut rep = OriginalityReport {
        creative_distance: 1.0,
        approved: true,
        ..Default::default()
    };
    if let Some(b) = &edl.creative_brief {
        let v = brief_vector(b);
        let d = digest
            .recent_vectors
            .iter()
            .map(|o| vec_distance(&v, o))
            .fold(f64::INFINITY, f64::min);
        if d.is_finite() {
            rep.creative_distance = d;
            rep.creative_similarity = (-10.0*d).exp();
        }
    }
    if !db_path.exists() {
        return Ok(rep);
    }
    let conn = Connection::open(db_path)?;
    uniqueness::init_tables(&conn)?;

    let identity = |id: &str, root: Option<String>, relative: Option<String>| {
        if let (Some(root), Some(relative)) = (root, relative) {
            let path = relative.replace('\\', "/");
            let (folder, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
            let normalized = crate::util::normalize_text(stem);
            let stem = normalized.trim_start_matches("(usado)").trim();
            format!("path:{}/{folder}/{stem}", root.replace('\\', "/")).to_lowercase()
        } else {
            format!("id:{id}")
        }
    };
    let mut lookup = conn.prepare("SELECT root_folder, rel_path FROM vfx_files WHERE clip_id = ?1")?;
    let mut identities = HashMap::new();
    // Agrupa WAV, MP3 e cópias marcadas como usadas quando representam o mesmo caminho-base.
    let mut mine: HashMap<String, Vec<([f64; 2], f64)>> = HashMap::new();
    let mut total_w = 0.0;
    for t in &edl.tracks {
        for s in &t.segments {
            let w = s.timeline_end_sec - s.timeline_start_sec;
            total_w += w;
            let key = if let Some(key) = identities.get(&s.source_clip_id) {
                key
            } else {
                let found = lookup.query_row([&s.source_clip_id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .optional()?;
                let (root, relative) = found.unwrap_or_default();
                identities.entry(s.source_clip_id.clone()).or_insert_with(|| identity(&s.source_clip_id, root, relative))
            };
            mine.entry(key.clone())
                .or_default()
                .push(([s.source_start_sec, s.source_end_sec], w));
        }
    }
    if total_w <= 0.0 {
        return Ok(rep);
    }
    let clip_ids: HashSet<&String> = mine.keys().collect();

    let mut prev: HashMap<String, HashMap<String, Vec<[f64; 2]>>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT u.project_id, u.source_clip_id, u.source_start_sec, u.source_end_sec, c.root_folder, c.rel_path
             FROM used_slices u LEFT JOIN vfx_files c ON c.clip_id = u.source_clip_id WHERE u.project_id != ?1",
        )?;
        let rows = stmt.query_map([&edl.project_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?, r.get(4)?, r.get(5)?))
        })?;
        for row in rows {
            let (pid, cid, s0, s1, root, relative) = row?;
            let source = identities.entry(cid.clone()).or_insert_with(|| identity(&cid, root, relative));
            if clip_ids.contains(source) {
                prev.entry(pid).or_default().entry(source.clone()).or_default().push([s0, s1]);
            }
        }
    }

    let mut titles: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT project_id, video_title FROM projects_history")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for (a, b) in rows.flatten() {
            titles.insert(a, b);
        }
    }

    for clips in prev.values_mut() {
        for windows in clips.values_mut() {
            windows.sort_by(|left, right| left[0].total_cmp(&right[0]));
            let mut disjoint: Vec<[f64; 2]> = Vec::with_capacity(windows.len());
            for &window in windows.iter() {
                if let Some(last) = disjoint.last_mut().filter(|last| window[0] <= last[1]) {
                    last[1] = last[1].max(window[1]);
                } else {
                    disjoint.push(window);
                }
            }
            *windows = disjoint;
        }
    }
    for (pid, clips) in &prev {
        let mut reused = 0.0;
        let mut repeated: HashSet<&String> = HashSet::new();
        for (cid, wins) in &mine {
            if let Some(pw) = clips.get(cid) {
                for (w, weight) in wins {
                    let len = (w[1] - w[0]).max(1e-6);
                    let ov: f64 = pw.iter().map(|p| overlap(*w, *p)).sum::<f64>().min(len);
                    reused += weight * ov / len;
                    if ov > 0.0 { repeated.insert(cid); }
                }
            }
        }
        let pct = 100.0 * reused / total_w;
        if pct > rep.max_source_reuse_pct {
            rep.max_source_reuse_pct = pct;
            rep.repeated_clips = edl.tracks.iter().flat_map(|t| &t.segments).map(|s| &s.source_clip_id)
                .filter(|id| identities.get(*id).is_some_and(|key| repeated.contains(key)))
                .collect::<HashSet<_>>().into_iter().cloned().collect();
            rep.closest_video = titles.get(pid).cloned().or_else(|| Some(pid.clone()));
        }
    }

    if rep.max_source_reuse_pct > reuse_limit_pct {
        rep.approved = false;
        rep.notes.push(format!(
            "{:.0}% do áudio-fonte repete trechos de \"{}\" (limite {:.0}%).",
            rep.max_source_reuse_pct,
            rep.closest_video.clone().unwrap_or_default(),
            reuse_limit_pct
        ));
    }
    if rep.creative_similarity > 0.35 {
        rep.approved = false;
        rep.notes.push("A direção criativa ficou parecida demais com um vídeo anterior.".into());
    }
    if rep.approved {
        rep.notes.push(format!(
            "Aprovado: reuso máximo de trechos {:.0}%, distância criativa {:.2}.",
            rep.max_source_reuse_pct, rep.creative_distance
        ));
    }
    Ok(rep)
}


/// Direção criativa decidida por uma IA (Claude, Codex, Gemini ou um host MCP).
/// Todos os campos são opcionais: o que vier substitui o sorteio do Diretor interno,
/// sempre limitado às mesmas faixas seguras.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct BriefOverride {
    #[serde(default)]
    pub loop_variety: Option<f64>,
    #[serde(default)]
    pub base_gain_db: Option<f64>,
    #[serde(default)]
    pub heavy_gain_db: Option<f64>,
    #[serde(default)]
    pub nature_gain_db: Option<f64>,
    #[serde(default)]
    pub wind_gain_db: Option<f64>,
    #[serde(default)]
    pub thunder_gain_db: Option<f64>,
    #[serde(default)]
    pub heavy_pan: Option<f64>,
    #[serde(default)]
    pub nature_pan: Option<f64>,
    #[serde(default)]
    pub wind_pan: Option<f64>,
    #[serde(default)]
    pub heavy_start_frac: Option<f64>,
    #[serde(default)]
    pub wind_window: Option<[f64; 2]>,
    #[serde(default)]
    pub thunder_density: Option<f64>,
    #[serde(default)]
    pub thunder_side_bias: Option<f64>,
    #[serde(default)]
    pub micro_event_kinds: Option<Vec<String>>,
    #[serde(default)]
    pub micro_events_per_hour: Option<f64>,
    #[serde(default)]
    pub drift_depth_db: Option<f64>,
    #[serde(default)]
    pub spatial_paths: Option<Vec<SpatialPath>>,
    /// Explicação curta da direção, mostrada no chat.
    #[serde(default)]
    pub notas: String,
    /// Quem decidiu (preenchido pelo app).
    #[serde(default)]
    pub autor: String,
}

fn clampf(v: Option<f64>, lo: f64, hi: f64) -> Option<f64> {
    v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi))
}

/// Aplica a direção da IA sobre a proposta sorteada, dentro dos limites seguros.
pub fn apply_override(b: &mut CreativeBrief, o: &BriefOverride) {
    if let Some(v) = clampf(o.loop_variety, 0.0, 1.0) { b.loop_variety = Some(v); }
    if let Some(v) = clampf(o.base_gain_db, -6.0, 0.0) { b.base_gain_db = v; }
    if let Some(v) = clampf(o.heavy_gain_db, -14.0, -1.0) { b.heavy_gain_db = v; }
    if let Some(v) = clampf(o.nature_gain_db, -18.0, -3.0) { b.nature_gain_db = v; }
    if let Some(v) = clampf(o.wind_gain_db, -18.0, -3.0) { b.wind_gain_db = v; }
    if let Some(v) = clampf(o.thunder_gain_db, -12.0, 0.0) { b.thunder_gain_db = v; }
    if let Some(v) = clampf(o.heavy_pan, -0.6, 0.6) { b.heavy_pan = v; }
    if let Some(v) = clampf(o.nature_pan, -0.6, 0.6) { b.nature_pan = v; }
    if let Some(v) = clampf(o.wind_pan, -0.6, 0.6) { b.wind_pan = v; }
    if let Some(v) = clampf(o.heavy_start_frac, 0.0, 0.5) { b.heavy_start_frac = v; }
    if let Some([a, z]) = o.wind_window {
        if a.is_finite() && z.is_finite() {
            let a = a.clamp(0.0, 0.9);
            let z = z.clamp(a + 0.05, 1.0);
            b.wind_window = [a, z];
        }
    }
    if let Some(v) = clampf(o.thunder_density, 0.0, 2.5) { b.thunder_density = v; }
    if let Some(v) = clampf(o.thunder_side_bias, -0.9, 0.9) { b.thunder_side_bias = v; }
    if let Some(k) = &o.micro_event_kinds {
        let valid: Vec<String> = k
            .iter()
            .filter(|x| MICRO_EVENT_KINDS.iter().any(|m| m.key == x.as_str()))
            .cloned()
            .collect();
        b.micro_event_kinds = valid;
    }
    if let Some(v) = clampf(o.micro_events_per_hour, 0.0, 10.0) { b.micro_events_per_hour = v; }
    if let Some(v) = clampf(o.drift_depth_db, 0.0, 4.0) { b.drift_depth_db = v; }
    if let Some(paths) = &o.spatial_paths {
        let mut clean = Vec::new();
        for p in paths.iter().take(4) {
            if !["base", "heavy", "nature", "wind"].contains(&p.layer.as_str()) {
                continue;
            }
            let mut wps: Vec<[f64; 3]> = p
                .waypoints
                .iter()
                .filter(|w| w.iter().all(|x| x.is_finite()))
                .map(|w| [w[0].clamp(0.0, 1.0), w[1].clamp(-0.9, 0.9), w[2].clamp(0.0, 0.85)])
                .collect();
            wps.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
            if wps.len() < 2 {
                continue;
            }
            wps[0][0] = 0.0;
            let last = wps.len() - 1;
            wps[last][0] = 1.0;
            clean.push(SpatialPath { layer: p.layer.clone(), waypoints: wps, story: p.story.clone() });
        }
        b.spatial_paths = clean;
    }
}

/// Prompt do "cérebro da criação": a IA decide a direção do vídeo; o motor monta o áudio.
pub fn build_director_prompt(
    title: &str,
    description: &str,
    sensation: &str,
    duration_h: f64,
    scene_summary: &str,
    history: &HistoryDigest,
    base: &CreativeBrief,
) -> String {
    let kinds: Vec<&str> = MICRO_EVENT_KINDS.iter().map(|k| k.key).collect();
    format!(
        "Você é o diretor criativo do Audion Studio, que monta vídeos de chuva de longa duração a partir das gravações licenciadas do criador.\n\
         Decida a DIREÇÃO deste vídeo. O motor do estúdio escolhe as gravações, monta, mede originalidade e QA; você decide o caráter.\n\n\
         VÍDEO\nTítulo: {title}\nDescrição do criador: {description}\nSensação: {sensation} | Duração: {duration_h:.0} h\nPlano de cena: {scene_summary}\n\n\
         VÍDEOS ANTERIORES (não repita): {history}\n\
         Histórias espaciais recentes: {stories}\n\n\
         PROPOSTA SORTEADA PELO MOTOR (ponto de partida, pode mudar o que quiser):\n{base}\n\n\
         Responda SOMENTE com um JSON com os campos que você quer definir (todos opcionais):\n\
         {{\"notas\": \"2 frases explicando a direção\",\n\
          \"base_gain_db\": -6..0, \"heavy_gain_db\": -14..-1, \"nature_gain_db\": -18..-3, \"wind_gain_db\": -18..-3, \"thunder_gain_db\": -12..0,\n\
          \"heavy_pan\": -0.6..0.6, \"nature_pan\": -0.6..0.6, \"wind_pan\": -0.6..0.6,\n\
          \"heavy_start_frac\": 0..0.5 (fração do vídeo em que a chuva densa entra),\n\
          \"wind_window\": [início, fim] em fração do vídeo,\n\
          \"thunder_density\": 0..2.5 (0 = sem trovões; respeite \"sem trovões\" da descrição), \"thunder_side_bias\": -0.9..0.9,\n\
          \"micro_event_kinds\": lista entre {kinds:?}, \"micro_events_per_hour\": 0..10,\n\
          \"drift_depth_db\": 0..4, \"loop_variety\": 0..1 (baixo = trechos mais longos e estáveis, alto = trechos mais variados por ato),\n\
          \"spatial_paths\": [{{\"layer\": \"base|heavy|nature|wind\", \"waypoints\": [[fração, pan -0.9..0.9, distância 0..0.85], ...], \"story\": \"frase curta\"}}]}}\n\
         Regras: o vídeo serve para {sensation}; nada de picos ou movimentos bruscos para dormir; preserve a perspectiva da gravação principal; ponha outras chuvas em faixas próprias. O motor escolhe as janelas dos loops de acordo com cada gravação. Seja diferente dos vídeos anteriores.",
        title = title.trim(),
        description = description.trim(),
        sensation = sensation,
        duration_h = duration_h,
        scene_summary = scene_summary.trim(),
        history = history.summary,
        stories = if history.recent_stories.is_empty() { "nenhuma".into() } else { history.recent_stories.iter().take(6).cloned().collect::<Vec<_>>().join("; ") },
        base = serde_json::to_string(base).unwrap_or_default(),
        kinds = kinds,
    )
}

/// Extrai a direção do JSON devolvido pela IA (aceita texto ou ``` em volta).
pub fn parse_brief_override(text: &str) -> anyhow::Result<BriefOverride> {
    let a = text.find('{').ok_or_else(|| anyhow::anyhow!("a IA não devolveu uma direção"))?;
    let z = text.rfind('}').ok_or_else(|| anyhow::anyhow!("a IA não devolveu uma direção"))?;
    if z <= a {
        anyhow::bail!("a IA não devolveu uma direção");
    }
    serde_json::from_str(&text[a..=z]).map_err(|e| anyhow::anyhow!("direção inválida: {}", e))
}

pub const AI_BRIEF_FILE: &str = "ai_brief.json";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn micro_event_keywords_match_whole_words_only() {
        let madeira = MICRO_EVENT_KINDS.iter().find(|k| k.key == "madeira").unwrap();
        let carro = MICRO_EVENT_KINDS.iter().find(|k| k.key == "carro").unwrap();
        let goteira = MICRO_EVENT_KINDS.iter().find(|k| k.key == "goteira").unwrap();
        assert!(!matches_keywords("telhado rain roof waves", madeira.keywords));
        assert!(!matches_keywords("lareira fireplace crackling", madeira.keywords));
        assert!(matches_keywords("madeira creak estalo", madeira.keywords));
        assert!(!matches_keywords("floresta carvalho chuva", carro.keywords));
        assert!(!matches_keywords("rain car interior loopable", carro.keywords));
        assert!(matches_keywords("transito carro passando", carro.keywords));
        assert!(matches_keywords("rain thunder birds", MICRO_EVENT_BLOCKLIST));
        assert!(matches_keywords("goteiras no balde", goteira.keywords));
        assert!(!matches_keywords("gotas na janela", goteira.keywords));
    }

    #[test]
    fn ai_override_is_clamped_and_validated() {
        let mut b = generate_brief(5, 0, 0, 4);
        let o = parse_brief_override("ok:\n{\"notas\":\"x\",\"base_gain_db\":9,\"thunder_density\":0,\"micro_event_kinds\":[\"goteira\",\"dragao\"],\"wind_window\":[0.8,0.2],\"spatial_paths\":[{\"layer\":\"wind\",\"waypoints\":[[0.5,2,1],[0,-2,-1]],\"story\":\"s\"},{\"layer\":\"xx\",\"waypoints\":[[0,0,0],[1,0,0]],\"story\":\"\"}]}").unwrap();
        apply_override(&mut b, &o);
        assert_eq!(b.base_gain_db, 0.0);
        assert_eq!(b.thunder_density, 0.0);
        assert_eq!(b.micro_event_kinds, vec!["goteira".to_string()]);
        assert!(b.wind_window[1] > b.wind_window[0]);
        assert_eq!(b.spatial_paths.len(), 1);
        let w = &b.spatial_paths[0].waypoints;
        assert_eq!(w[0][0], 0.0);
        assert_eq!(w[w.len() - 1][0], 1.0);
        assert!(w.iter().all(|x| x[1].abs() <= 0.9 && (0.0..=0.85).contains(&x[2])));
    }

    #[test]
    fn same_seed_same_brief_new_seed_differs() {
        let a = generate_brief(42, 0, 0, 5);
        let b = generate_brief(42, 0, 0, 5);
        let c = generate_brief(43, 0, 0, 5);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.act_jitter.len(), 5);
    }

    #[test]
    fn chooser_moves_away_from_history() {
        let first = choose_brief(7, 0, 4, &HistoryDigest::default(), 1);
        let digest = HistoryDigest {
            recent_vectors: vec![brief_vector(&first)],
            ..Default::default()
        };
        let next = choose_brief(7, 0, 4, &digest, 12);
        assert!(next.novelty_score > 0.05, "novidade {}", next.novelty_score);
        assert_ne!(brief_vector(&next), brief_vector(&first));
    }

    #[test]
    fn agents_have_independent_seeds() {
        assert_ne!(agent_seed(9, "curador", 0), agent_seed(9, "eventos", 0));
        assert_ne!(agent_seed(9, "curador", 0), agent_seed(9, "curador", 1));
        assert_eq!(agent_seed(9, "curador", 0), agent_seed(9, "curador", 0));
    }

    #[test]
    fn paths_are_well_formed() {
        let b = generate_brief(1234, 0, 3, 4);
        for p in &b.spatial_paths {
            assert!(p.waypoints.len() >= 3);
            assert_eq!(p.waypoints[0][0], 0.0);
            assert_eq!(p.waypoints[p.waypoints.len() - 1][0], 1.0);
            assert!(p.waypoints.iter().all(|w| (-1.0..=1.0).contains(&w[1]) && (0.0..=1.0).contains(&w[2])));
            assert!(!p.story.is_empty());
        }
    }
}
