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
    /// Projeto de cada item de `recent_vectors`.
    #[serde(skip)]
    pub recent_vector_projects: Vec<String>,
    /// Outras versões deste mesmo vídeo. Enquanto rascunho, não contam como repetição.
    #[serde(skip)]
    pub family: HashSet<String>,
    /// Só os vídeos publicados: rascunho não reprova pela semelhança criativa.
    #[serde(skip)]
    pub published_vectors: Vec<Vec<f64>>,
    pub summary: String,
    /// Canal do projeto em criação. Vazio: sem comparação por canal.
    #[serde(default)]
    pub channel_id: String,
    /// clip_id -> em quantos vídeos publicados do canal apareceu.
    #[serde(default)]
    pub channel_clip_usage: HashMap<String, u32>,
    /// clip_id -> há quantos vídeos do canal tocou pela última vez (0 = no mais recente).
    #[serde(default)]
    pub last_used_ago_in_channel: HashMap<String, usize>,
}

/// Uma gravação descansa por este número de vídeos do canal.
pub const CHANNEL_COOLDOWN_VIDEOS: usize = 5;
/// Acima de qualquer uso normal (histórico + memória) e abaixo de `REJECTED_USAGE`.
const COOLDOWN_USAGE: u32 = 200;
/// Gravação que reprovou um take: vai para o fim de todas as filas.
pub const REJECTED_USAGE: u32 = 1000;
/// Na narrativa os pesos de cópias do mesmo som se somam e 100 significa "reprovada".
pub(crate) const COOLDOWN_WEIGHT: f64 = 10.0;

impl HistoryDigest {
    /// Ordem do Curador: virgens (uso 0), usadas em outros canais, usadas há pouco neste canal.
    pub fn apply_channel_cooldown(&mut self) {
        for (id, _) in self.last_used_ago_in_channel.iter().filter(|(_, ago)| **ago < CHANNEL_COOLDOWN_VIDEOS) {
            *self.clip_usage.entry(id.clone()).or_default() += COOLDOWN_USAGE;
            *self.clip_weight.entry(id.clone()).or_default() += COOLDOWN_WEIGHT;
        }
    }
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

/// `review_history` com o uso das gravações dentro de um canal.
pub fn review_channel_history(db_path: &Path, project_id: &str, limit: usize, channel_id: &str) -> Result<HistoryDigest> {
    let mut d = review_history(db_path, Some(project_id), limit)?;
    d.channel_id = channel_id.to_owned();
    if !db_path.exists() {
        return Ok(d);
    }
    let conn = Connection::open(db_path)?;
    let mut stmt = conn.prepare("SELECT project_id FROM projects_history
         WHERE channel_id = ?1 AND publication_status = 'published' AND project_id != ?2 ORDER BY created_at DESC")?;
    let videos = stmt.query_map([channel_id, project_id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut clips = conn.prepare("SELECT DISTINCT source_clip_id FROM used_slices WHERE channel_id = ?1 AND project_id = ?2")?;
    for (ago, video) in videos.iter().enumerate() {
        for clip in clips.query_map([channel_id, video], |r| r.get::<_, String>(0))? {
            let clip = clip?;
            *d.channel_clip_usage.entry(clip.clone()).or_default() += 1;
            d.last_used_ago_in_channel.entry(clip).or_insert(ago);
        }
    }
    Ok(d)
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
            "SELECT c.brief_json, c.vector_json, p.publication_status, c.project_id FROM creative_history c
             LEFT JOIN projects_history p ON p.project_id = c.project_id WHERE c.project_id != ?1
             ORDER BY c.created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![excl, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?))
        })?;
        for (bj, vj, status, project) in rows.flatten() {
            if let Ok(v) = serde_json::from_str::<Vec<f64>>(&vj) {
                if status.as_deref() == Some("published") {
                    d.published_vectors.push(v.clone());
                }
                d.recent_vectors.push(v);
                d.recent_vector_projects.push(project);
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

/// Receita de uma nova versão: longe de `family` (o original e as outras variações) pelo menos
/// `min`, ou o mais longe que der. A direção da IA vale para todas as candidatas.
pub fn choose_novel_brief(first: CreativeBrief, family: &[Vec<f64>], direction: Option<&BriefOverride>, min: f64) -> CreativeBrief {
    let distance = |b: &CreativeBrief| { let v = brief_vector(b); family.iter().map(|o| vec_distance(&v, o)).fold(f64::INFINITY, f64::min) };
    let (seed, variation, acts) = (first.seed, first.variation, first.act_jitter.len());
    let mut best = (distance(&first), first);
    let mut rng = agent_rng(seed, "novidade", variation);
    for candidate in 16..4000 {
        if best.0 >= min + 0.02 { break; }
        let mut b = generate_brief(seed, variation, candidate, acts);
        // Com várias versões, sorteio puro não chega ao mínimo: mistura a melhor receita com a nova.
        if candidate > 200 {
            if let (Ok(serde_json::Value::Object(mut mix)), Ok(serde_json::Value::Object(fresh))) = (serde_json::to_value(&best.1), serde_json::to_value(&b)) {
                for (key, value) in fresh { if rng.gen_bool(0.2) { mix.insert(key, value); } }
                if let Ok(mixed) = serde_json::from_value(mix.into()) { b = mixed; }
            }
        }
        if let Some(o) = direction { apply_override(&mut b, o); }
        let d = distance(&b);
        if d > best.0 { best = (d, b); }
    }
    best.1.novelty_score = (best.0.min(1.0) * 1000.0).round() / 1000.0;
    best.1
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
    uniqueness::init_tables(&conn)?;
    Ok(())
}

/// Limites do Auditor. Os dois últimos são ajustáveis em Inteligência > Originalidade.
#[derive(Clone, Debug)]
pub struct OriginalityRules {
    pub same_channel_limit_pct: f64,
    pub any_channel_limit_pct: f64,
    pub cumulative_warn_pct: f64,
    /// `None`: o acumulado no canal só avisa.
    pub cumulative_block_pct: Option<f64>,
    /// Rascunhos também bloqueiam. Desligado, eles só geram aviso.
    pub drafts_block: bool,
    /// Vídeo de até 1 h: mínimo de material distinto da base, em % da duração.
    pub base_min_pct: f64,
    /// Vídeo mais longo: mínimo de gravações diferentes na base.
    pub base_min_recordings: usize,
}

impl OriginalityRules {
    /// Material distinto (s) que a base precisa ter: o Compositor busca parceiras com a mesma conta do Auditor.
    pub fn base_needed_sec(&self, duration: f64) -> f64 {
        let hourly = crate::project::BASE_DISTINCT_MIN_PER_HOUR * 60.0 * duration / 3600.0;
        if duration <= 3600.0 { hourly.max(duration * self.base_min_pct / 100.0) } else { hourly }
    }
}

impl Default for OriginalityRules {
    fn default() -> Self {
        Self { same_channel_limit_pct: 18.0, any_channel_limit_pct: 25.0, cumulative_warn_pct: 30.0,
            cumulative_block_pct: Some(45.0), drafts_block: false, base_min_pct: 15.0, base_min_recordings: 3 }
    }
}

/// Trecho desta EDL que já saiu em outro vídeo.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RepeatedExcerpt {
    pub segment_id: String,
    pub name: String,
    pub timeline_start_sec: f64,
    pub source_start_sec: f64,
    pub source_end_sec: f64,
    /// % do trecho que repete o vídeo mais parecido.
    pub pct: f64,
    pub video_title: String,
}

/// Resultado do Auditor de Originalidade.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct OriginalityReport {
    /// % do tempo de áudio cujo trecho-fonte (clipe + janela) também aparece no vídeo anterior mais parecido.
    pub max_source_reuse_pct: f64,
    /// O mesmo, só contra vídeos do canal deste projeto.
    #[serde(default)] pub same_channel_max_reuse_pct: f64,
    /// % do áudio que já saiu em algum vídeo do canal. Um trecho usado em três vídeos conta uma vez.
    #[serde(default)] pub same_channel_cumulative_reuse_pct: f64,
    /// O mesmo, somando todos os canais.
    #[serde(default)] pub global_cumulative_reuse_pct: f64,
    /// % do áudio contínuo que volta a uma gravação já usada antes neste mesmo vídeo. Só informa.
    #[serde(default)] pub internal_reuse_pct: f64,
    /// Gravações com mais de uma entrada neste vídeo e quantas são, da mais repetida à menos.
    #[serde(default)] pub internal_repeats: Vec<(String, usize)>,
    /// Gravações que já tocaram nos últimos vídeos do canal.
    #[serde(default)] pub channel_cooldown_violations: Vec<String>,
    /// Limite do acumulado no canal quando ele bloqueia.
    #[serde(default)] pub cumulative_limit_pct: Option<f64>,
    pub closest_video: Option<String>,
    /// Distância criativa até a proposta anterior mais parecida (0..1).
    pub creative_distance: f64,
    #[serde(default)] pub creative_similarity: f64,
    /// Material distinto da base ÷ duração, em %, e quantas gravações ela usa.
    #[serde(default)] pub base_distinct_pct: f64,
    #[serde(default)] pub base_recordings: usize,
    /// Gravações que faltam no acervo para a base, por categoria.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub base_missing: Vec<(String, usize)>,
    /// Vídeos que entraram na comparação. `None` em relatórios antigos.
    #[serde(default)] pub compared_videos: Option<usize>,
    /// `aprovado`, `alerta`, `reprovado` ou `sem_historico`. Vazio em relatórios antigos.
    #[serde(default)] pub verdict: String,
    /// Só a repetição de outros vídeos segura a exportação; o alerta interno não.
    #[serde(default)] pub blocks: bool,
    pub approved: bool,
    pub notes: Vec<String>,
    /// Gravações desta EDL que causaram a repetição (o próximo take as evita).
    #[serde(skip)]
    pub repeated_clips: Vec<String>,
    /// Das repetidas, as poucas que bastam trocar para o próximo take passar do limite para baixo.
    #[serde(skip)]
    pub culprits: Vec<String>,
    /// Trechos repetidos, na ordem da timeline. Só vem preenchido quando reprova.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeated_excerpts: Vec<RepeatedExcerpt>,
}

impl OriginalityReport {
    pub fn headline(&self) -> &'static str {
        match self.verdict.as_str() {
            "alerta" => "Alerta",
            "sem_historico" => "Sem histórico publicado para comparar",
            _ if self.approved => "Aprovada",
            _ => "Reprovada",
        }
    }
}

/// Identidade de uma gravação: WAV, MP3 e a cópia marcada "(usado)" do mesmo caminho são a mesma.
pub fn canonical_clip_identity(root: &str, rel_path: &str) -> String {
    let path = rel_path.replace('\\', "/");
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let normalized = crate::util::normalize_text(stem);
    let stem = normalized.trim_start_matches("(usado)").trim();
    format!("path:{}/{folder}/{stem}", root.replace('\\', "/")).to_lowercase()
}

pub(crate) fn overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[1].min(b[1]) - a[0].max(b[0])).max(0.0)
}

/// Quais gravações trocar para tirar `excess` pontos de repetição: de preferência uma só, a menor
/// que baste. Trocar todas jogava fora gravação que sozinha caberia no limite.
fn culprits_of(shares: &HashMap<String, f64>, mut excess: f64) -> Vec<String> {
    let mut left: Vec<_> = shares.iter().collect();
    left.sort_by(|a, b| a.1.total_cmp(b.1).then_with(|| a.0.cmp(b.0)));
    let mut out = Vec::new();
    while excess > 0.0 {
        if let Some((key, _)) = left.iter().find(|(_, share)| **share >= excess) {
            out.push((*key).clone());
            break;
        }
        let Some((key, share)) = left.pop() else { break };
        out.push(key.clone());
        excess -= share;
    }
    out
}

type Windows = HashMap<String, Vec<[f64; 2]>>;

/// Junta janelas que se cruzam, para nenhum trecho contar duas vezes.
pub(crate) fn merge(windows: &mut Vec<[f64; 2]>) {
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

fn merge_windows(clips: &mut Windows) {
    clips.values_mut().for_each(merge);
}

const INTERNAL_WARN_PCT: f64 = 30.0;
/// Daqui para cima o vídeo não sai como aprovado.
const INTERNAL_ALERT_PCT: f64 = 60.0;

/// Reuso dentro do próprio vídeo: a primeira entrada de cada gravação é livre, as outras contam.
/// Sons pontuais ficam de fora, e um clipe só cortado em dois continua sendo uma entrada.
fn internal_reuse(edl: &Edl, identities: &HashMap<String, String>) -> (f64, Vec<(String, usize)>) {
    let mut entries: HashMap<&String, Vec<(&str, &crate::edl::Segment)>> = HashMap::new();
    let mut total = 0.0;
    for track in &edl.tracks {
        for s in track.segments.iter().filter(|s| s.remix_mode != crate::edl::RemixMode::OneShotEvent) {
            total += s.timeline_end_sec - s.timeline_start_sec;
            if let Some(key) = identities.get(&s.source_clip_id) {
                entries.entry(key).or_default().push((&track.id, s));
            }
        }
    }
    let (mut repeated, mut found) = (0.0, Vec::new());
    for (key, mut segments) in entries {
        segments.sort_by(|a, b| a.1.timeline_start_sec.total_cmp(&b.1.timeline_start_sec));
        let mut count = 1;
        for i in 1..segments.len() {
            let (track, s) = segments[i];
            let cut = segments[..i].iter().any(|(other, before)| *other == track
                && (before.timeline_end_sec - s.timeline_start_sec).abs() < 0.05
                && (before.source_end_sec - s.source_start_sec).abs() < 0.05);
            if !cut {
                count += 1;
                repeated += s.timeline_end_sec - s.timeline_start_sec;
            }
        }
        if count > 1 { found.push((key.clone(), count)); }
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    (if total > 0.0 { 100.0 * repeated / total } else { 0.0 }, found)
}

/// Confere se a base tem gravações diferentes o bastante para a duração. Devolve o que falta, em texto.
fn check_base(rep: &mut OriginalityReport, edl: &Edl, rules: &OriginalityRules, identities: &HashMap<String, String>, conn: Option<&Connection>) -> Result<Vec<String>> {
    let segments: Vec<_> = edl.tracks.iter().filter(|t| t.role == crate::edl::TrackRole::BaseAmbience).flat_map(|t| &t.segments).collect();
    if segments.is_empty() { return Ok(Vec::new()); }
    let key = |s: &crate::edl::Segment| identities.get(&s.source_clip_id).cloned().unwrap_or_else(|| s.source_clip_id.clone());
    let mut windows = Windows::new();
    for s in &segments { windows.entry(key(s)).or_default().push([s.source_start_sec, s.source_end_sec]); }
    merge_windows(&mut windows);
    let duration = edl.total_duration_sec as f64;
    let distinct: f64 = windows.values().flatten().map(|w| w[1] - w[0]).sum();
    rep.base_recordings = windows.len();
    rep.base_distinct_pct = 100.0 * distinct / duration.max(1.0);
    let (mut problems, mut lacking) = (Vec::new(), 0);
    if duration <= 3600.0 {
        let needed = duration * rules.base_min_pct / 100.0;
        if distinct + 0.5 < needed {
            lacking = ((needed - distinct) / (distinct / windows.len() as f64).max(30.0)).ceil() as usize;
            problems.push(format!("A base tem {:.1} min de material diferente para {:.0} min de vídeo ({:.1}%, mínimo {:.0}%).",
                distinct / 60.0, duration / 60.0, rep.base_distinct_pct, rules.base_min_pct));
        }
    } else {
        if windows.len() < rules.base_min_recordings {
            lacking = rules.base_min_recordings - windows.len();
            problems.push(format!("A base usa {} {} em {:.0} h de vídeo (mínimo {}).", windows.len(),
                if windows.len() == 1 { "gravação" } else { "gravações diferentes" }, duration / 3600.0, rules.base_min_recordings));
        }
        let starts: Vec<f64> = edl.chapter_markers.iter().map(|m| m.time_sec).collect();
        let in_act = |i: usize| -> HashSet<String> {
            let (from, to) = (starts[i], starts.get(i + 1).copied().unwrap_or(duration));
            // O começo do ato ainda traz a emenda com o anterior.
            let from = from + ((to - from) * 0.5).min(1800.0);
            segments.iter().filter(|s| s.timeline_start_sec < to - 1.0 && s.timeline_end_sec > from).map(|s| key(s)).collect()
        };
        let still = (1..starts.len()).filter(|i| { let now = in_act(*i); !now.is_empty() && now == in_act(i - 1) }).count();
        if still > 0 {
            problems.push(format!("{still} {} sem trocar a gravação da base.", if still == 1 { "ato começa" } else { "atos começam" }));
        }
    }
    if let (Some(conn), true) = (conn, lacking > 0) {
        // Livres são as gravações das mesmas categorias da base que este vídeo não usa.
        let categories: HashSet<String> = segments.iter().filter_map(|s| conn.query_row(
            "SELECT category FROM vfx_files WHERE clip_id = ?1", [&s.source_clip_id], |r| r.get(0)).ok()).collect();
        let mut stmt = conn.prepare("SELECT category, root_folder, rel_path FROM current_vfx_files")?;
        let free: HashSet<String> = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?,
                canonical_clip_identity(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?))))?
            .collect::<rusqlite::Result<Vec<_>>>()?.into_iter()
            .filter(|(category, key)| categories.contains(category) && !windows.contains_key(key)).map(|(_, key)| key).collect();
        let gap = lacking.saturating_sub(free.len());
        let mut names: Vec<_> = categories.into_iter().collect();
        names.sort();
        if gap > 0 && !names.is_empty() {
            problems.push(format!("Faltam no acervo pelo menos {gap} {} em {}.", if gap == 1 { "gravação" } else { "gravações" },
                names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(" ou ")));
            rep.base_missing = vec![(names.join(" ou "), gap)];
        } else if !names.is_empty() {
            problems.push("O acervo tem outras gravações dessas categorias: uma nova variação pode usá-las.".into());
        }
    }
    Ok(problems)
}

/// Quantas gravações novas faltam, por categoria, para trocar as que repetem demais.
/// `avoid` são as que já reprovaram. Vazio: ainda há gravações livres nessas categorias.
pub fn missing_recordings(db_path: &Path, avoid: &[String], digest: &HistoryDigest) -> Result<Vec<(String, usize)>> {
    let conn = Connection::open(db_path)?;
    let mut stmt = conn.prepare("SELECT clip_id, category, root_folder, rel_path FROM current_vfx_files")?;
    let entries = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
        canonical_clip_identity(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?))))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let rejected: HashSet<&String> = entries.iter().filter(|(id, ..)| avoid.contains(id)).map(|(.., key)| key).collect();
    let used: HashSet<&String> = entries.iter().filter(|(id, ..)| digest.channel_clip_usage.contains_key(id)).map(|(.., key)| key).collect();
    let (mut needed, mut free): (HashMap<&String, HashSet<&String>>, HashMap<&String, HashSet<&String>>) = Default::default();
    for (_, category, key) in &entries {
        if rejected.contains(key) {
            needed.entry(category).or_default().insert(key);
        } else if !used.contains(key) {
            free.entry(category).or_default().insert(key);
        }
    }
    let mut missing: Vec<_> = needed.into_iter().filter_map(|(category, keys)| {
        let gap = keys.len().saturating_sub(free.get(category).map_or(0, HashSet::len));
        (gap > 0).then(|| (category.clone(), gap))
    }).collect();
    missing.sort();
    Ok(missing)
}

/// Fecha o veredito. `approved` chega falso só quando a repetição com outros vídeos passou do limite.
fn conclude(rep: &mut OriginalityReport, mut problems: Vec<String>, compared: usize) {
    rep.compared_videos = Some(compared);
    rep.blocks = !rep.approved;
    if rep.internal_reuse_pct > INTERNAL_ALERT_PCT {
        problems.push(format!("{:.1}% do áudio volta a gravações já usadas neste mesmo vídeo.", rep.internal_reuse_pct));
    }
    let alert = !problems.is_empty();
    if alert {
        rep.approved = false;
        rep.notes.push(format!("Alerta: repetição dentro do próprio vídeo. {}", problems.join(" ")));
    }
    if compared == 0 {
        rep.notes.push("Sem histórico publicado para comparar. Rascunhos não contam: para incluí-los, ligue \"Rascunhos também bloqueiam\" em Inteligência > Originalidade.".into());
    }
    rep.verdict = if rep.blocks { "reprovado" } else if alert { "alerta" } else if compared == 0 { "sem_historico" } else { "aprovado" }.into();
}

#[derive(Default)]
struct PastVideo { title: String, channel: String, created_at: String, published: bool, clips: Windows }

/// Auditor de Originalidade: compara os trechos-fonte desta EDL com cada vídeo anterior, com
/// tudo o que já saiu no canal (`digest.channel_id`) e com tudo o que já saiu em qualquer canal.
pub fn audit_originality(
    db_path: &Path,
    edl: &Edl,
    digest: &HistoryDigest,
    rules: &OriginalityRules,
) -> Result<OriginalityReport> {
    let mut rep = OriginalityReport {
        creative_distance: 1.0,
        approved: true,
        cumulative_limit_pct: rules.cumulative_block_pct,
        ..Default::default()
    };
    if let Some(b) = &edl.creative_brief {
        let v = brief_vector(b);
        let drafts = digest.recent_vectors.iter().enumerate().filter(|(i, _)| rules.drafts_block
            && !digest.recent_vector_projects.get(*i).is_some_and(|id| digest.family.contains(id)));
        let d = digest.published_vectors.iter().chain(drafts.map(|(_, vector)| vector))
            .map(|o| vec_distance(&v, o))
            .fold(f64::INFINITY, f64::min);
        if d.is_finite() {
            rep.creative_distance = d;
            rep.creative_similarity = (-10.0*d).exp();
        }
    }
    if !db_path.exists() {
        let ids: HashMap<String, String> = edl.tracks.iter().flat_map(|t| &t.segments)
            .map(|s| (s.source_clip_id.clone(), s.source_clip_id.clone())).collect();
        (rep.internal_reuse_pct, rep.internal_repeats) = internal_reuse(edl, &ids);
        let problems = check_base(&mut rep, edl, rules, &ids, None)?;
        conclude(&mut rep, problems, 0);
        return Ok(rep);
    }
    let conn = Connection::open(db_path)?;
    uniqueness::init_tables(&conn)?;

    let identity = |id: &str, root: Option<String>, relative: Option<String>| {
        match (root, relative) {
            (Some(root), Some(relative)) => canonical_clip_identity(&root, &relative),
            _ => format!("id:{id}"),
        }
    };
    let mut lookup = conn.prepare("SELECT root_folder, rel_path FROM vfx_files WHERE clip_id = ?1")?;
    let mut identities = HashMap::new();
    // Agrupa WAV, MP3 e cópias marcadas como usadas quando representam o mesmo caminho-base.
    let mut mine: HashMap<String, Vec<([f64; 2], f64)>> = HashMap::new();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut total_w = 0.0;
    for t in &edl.tracks {
        for s in &t.segments {
            let w = s.timeline_end_sec - s.timeline_start_sec;
            total_w += w;
            let key = if let Some(key) = identities.get(&s.source_clip_id) {
                key
            } else {
                let found: Option<(Option<String>, Option<String>)> = lookup
                    .query_row([&s.source_clip_id], |row| Ok((row.get(0)?, row.get(1)?)))
                    .optional()?;
                let (root, relative) = found.unwrap_or_default();
                let name = relative.as_deref().map_or(s.source_clip_id.as_str(), |path| path.rsplit(['/', '\\']).next().unwrap_or(path)).to_owned();
                let key = identity(&s.source_clip_id, root, relative);
                names.insert(key.clone(), name);
                identities.entry(s.source_clip_id.clone()).or_insert(key)
            };
            mine.entry(key.clone())
                .or_default()
                .push(([s.source_start_sec, s.source_end_sec], w));
        }
    }
    if total_w <= 0.0 {
        conclude(&mut rep, Vec::new(), 0);
        return Ok(rep);
    }

    let (internal_pct, repeats) = internal_reuse(edl, &identities);
    rep.internal_reuse_pct = internal_pct;
    rep.internal_repeats = repeats.into_iter().map(|(key, count)| (names.get(&key).cloned().unwrap_or(key), count)).collect();

    let mut past: HashMap<String, PastVideo> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT project_id, video_title, COALESCE(channel_id, ''), created_at, publication_status
             FROM projects_history WHERE project_id != ?1")?;
        let rows = stmt.query_map([&edl.project_id], |r| {
            Ok((r.get::<_, String>(0)?, PastVideo { title: r.get(1)?, channel: r.get(2)?, created_at: r.get(3)?,
                published: r.get::<_, Option<String>>(4)?.as_deref() == Some("published"), clips: Windows::new() }))
        })?;
        for row in rows {
            let (id, video) = row?;
            past.insert(id, video);
        }
        // A origem de uma variação e as outras versões dela só contam depois de publicadas.
        let own_draft = |id: &str, past: &HashMap<String, PastVideo>|
            digest.family.contains(id) && !past.get(id).is_some_and(|video| video.published);
        let mut stmt = conn.prepare(
            "SELECT u.project_id, u.source_clip_id, u.source_start_sec, u.source_end_sec, c.root_folder, c.rel_path
             FROM used_slices u LEFT JOIN vfx_files c ON c.clip_id = u.source_clip_id WHERE u.project_id != ?1",
        )?;
        let rows = stmt.query_map([&edl.project_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?, r.get(4)?, r.get(5)?))
        })?;
        for row in rows {
            let (pid, cid, s0, s1, root, relative) = row?;
            if own_draft(&pid, &past) { continue; }
            let source = identities.entry(cid.clone()).or_insert_with(|| identity(&cid, root, relative));
            if mine.contains_key(source) {
                past.entry(pid.clone()).or_insert_with(|| PastVideo { title: pid, ..Default::default() })
                    .clips.entry(source.clone()).or_default().push([s0, s1]);
            }
        }
    }

    // % do áudio novo que cai nas janelas dadas, e quais gravações repetem.
    let reuse = |clips: &Windows| -> (f64, HashMap<String, f64>) {
        let (mut reused, mut repeated) = (0.0, HashMap::new());
        for (key, wins) in &mine {
            let Some(previous) = clips.get(key) else { continue };
            for (w, weight) in wins {
                let len = (w[1] - w[0]).max(1e-6);
                let ov: f64 = previous.iter().map(|p| overlap(*w, *p)).sum::<f64>().min(len);
                reused += weight * ov / len;
                if ov > 0.0 { *repeated.entry(key.clone()).or_default() += 100.0 * weight * ov / len / total_w; }
            }
        }
        (100.0 * reused / total_w, repeated)
    };
    // Folga para o arredondamento: 45,0% exatos ainda passam.
    let above = |pct: f64, limit: f64| pct > limit + 1e-6;

    let mut videos: Vec<PastVideo> = past.into_values().collect();
    videos.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let (mut in_channel, mut everywhere) = (Windows::new(), Windows::new());
    let mut avoid: HashSet<String> = HashSet::new();
    let mut culprits: HashSet<String> = HashSet::new();
    let mut closest: HashMap<String, f64> = HashMap::new();
    let mut same_title = String::new();
    let mut draft = (0.0, String::new());
    let mut channel_videos = 0;
    let compared = videos.iter().filter(|video| video.published || rules.drafts_block).count();
    let mut cooling: HashSet<String> = HashSet::new();
    for video in &mut videos {
        merge_windows(&mut video.clips);
        let (pct, repeated) = reuse(&video.clips);
        if !video.published && !rules.drafts_block {
            if pct > draft.0 { draft = (pct, video.title.clone()); }
            continue;
        }
        let same = !digest.channel_id.is_empty() && video.channel == digest.channel_id;
        for (key, windows) in &video.clips {
            everywhere.entry(key.clone()).or_default().extend(windows);
            if same { in_channel.entry(key.clone()).or_default().extend(windows); }
        }
        if same {
            if channel_videos < CHANNEL_COOLDOWN_VIDEOS { cooling.extend(video.clips.keys().cloned()); }
            channel_videos += 1;
            if pct > rep.same_channel_max_reuse_pct {
                rep.same_channel_max_reuse_pct = pct;
                same_title = video.title.clone();
            }
        }
        if above(pct, rules.any_channel_limit_pct) || same && above(pct, rules.same_channel_limit_pct) {
            avoid.extend(repeated.keys().cloned());
            let limit = if same { rules.same_channel_limit_pct.min(rules.any_channel_limit_pct) } else { rules.any_channel_limit_pct };
            culprits.extend(culprits_of(&repeated, pct - limit));
        }
        if pct > rep.max_source_reuse_pct {
            rep.max_source_reuse_pct = pct;
            rep.closest_video = Some(video.title.clone());
            closest = repeated;
        }
    }
    avoid.extend(closest.into_keys());
    merge_windows(&mut in_channel);
    merge_windows(&mut everywhere);
    let (channel_pct, channel_repeated) = reuse(&in_channel);
    rep.same_channel_cumulative_reuse_pct = channel_pct;
    rep.global_cumulative_reuse_pct = reuse(&everywhere).0;
    rep.channel_cooldown_violations = cooling.iter().filter_map(|key| names.get(key).cloned()).collect();
    rep.channel_cooldown_violations.sort();

    let mut warnings = Vec::new();
    if above(rep.max_source_reuse_pct, rules.any_channel_limit_pct) {
        rep.approved = false;
        rep.notes.push(format!(
            "{:.2}% do áudio-fonte repete trechos de \"{}\" (limite {:.1}%).",
            rep.max_source_reuse_pct,
            rep.closest_video.as_deref().unwrap_or_default(),
            rules.any_channel_limit_pct
        ));
    }
    if above(rep.same_channel_max_reuse_pct, rules.same_channel_limit_pct) {
        rep.approved = false;
        rep.notes.push(format!("{:.2}% repete \"{same_title}\", do mesmo canal (limite {:.1}%).",
            rep.same_channel_max_reuse_pct, rules.same_channel_limit_pct));
    }
    if let Some(limit) = rules.cumulative_block_pct.filter(|limit| above(channel_pct, *limit)) {
        rep.approved = false;
        culprits.extend(channel_repeated.keys().cloned());
        avoid.extend(channel_repeated.into_keys());
        rep.notes.push(format!("{channel_pct:.2}% do áudio já saiu em vídeos deste canal (limite {limit:.1}%, ajustável em Inteligência > Originalidade)."));
    } else if above(channel_pct, rules.cumulative_warn_pct) {
        warnings.push(format!("Aviso: {channel_pct:.1}% do áudio já saiu em vídeos deste canal."));
    }
    if above(draft.0, rules.same_channel_limit_pct) {
        warnings.push(format!("Aviso: {:.1}% repete o rascunho \"{}\", que não bloqueia.", draft.0, draft.1));
    }
    if !rep.channel_cooldown_violations.is_empty() {
        warnings.push(format!("Aviso: {} gravação(ões) já tocaram nos últimos {CHANNEL_COOLDOWN_VIDEOS} vídeos do canal.",
            rep.channel_cooldown_violations.len()));
    }
    if above(rep.internal_reuse_pct, INTERNAL_WARN_PCT) {
        warnings.push(format!("Aviso: {:.1}% do áudio volta a gravações já usadas neste mesmo vídeo ({}).", rep.internal_reuse_pct,
            rep.internal_repeats.iter().take(3).map(|(name, count)| format!("{name}: {count}×")).collect::<Vec<_>>().join(", ")));
    }
    if rep.creative_similarity > 0.35 {
        rep.approved = false;
        rep.notes.push("A direção criativa ficou parecida demais com um vídeo anterior.".into());
    }
    let problems = check_base(&mut rep, edl, rules, &identities, Some(&conn))?;
    conclude(&mut rep, problems, compared);
    if rep.verdict == "aprovado" {
        rep.notes.push(format!(
            "Aprovado: reuso máximo de trechos {:.1}%, acumulado no canal {channel_pct:.1}%, acumulado geral {:.1}%, distância criativa {:.2}.",
            rep.max_source_reuse_pct, rep.global_cumulative_reuse_pct, rep.creative_distance
        ));
    }
    rep.notes.extend(warnings);
    let clips_in = |keys: &HashSet<String>| -> Vec<String> {
        edl.tracks.iter().flat_map(|t| &t.segments).map(|s| &s.source_clip_id)
            .filter(|id| identities.get(*id).is_some_and(|key| keys.contains(key)))
            .collect::<HashSet<_>>().into_iter().cloned().collect()
    };
    rep.repeated_clips = clips_in(&avoid);
    rep.culprits = clips_in(if culprits.is_empty() { &avoid } else { &culprits });
    if rep.blocks {
        for s in edl.tracks.iter().flat_map(|t| &t.segments) {
            let Some(key) = identities.get(&s.source_clip_id).filter(|key| avoid.contains(*key)) else { continue };
            let window = [s.source_start_sec, s.source_end_sec];
            let len = (window[1] - window[0]).max(1e-6);
            let worst = videos.iter().filter(|v| v.published || rules.drafts_block)
                .filter_map(|v| Some((v.clips.get(key)?.iter().map(|p| overlap(window, *p)).sum::<f64>().min(len) / len, &v.title)))
                .filter(|(share, _)| *share > 0.0)
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((share, title)) = worst {
                rep.repeated_excerpts.push(RepeatedExcerpt {
                    segment_id: s.segment_id.clone(),
                    name: names.get(key).cloned().unwrap_or_else(|| s.source_clip_id.clone()),
                    timeline_start_sec: s.timeline_start_sec,
                    source_start_sec: window[0],
                    source_end_sec: window[1],
                    pct: 100.0 * share,
                    video_title: title.clone(),
                });
            }
        }
        rep.repeated_excerpts.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));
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

    use crate::uniqueness::{mark_project_published, record_project_edl, record_publication, tests::{make_edl, tempfile_dir}};

    fn audit(db: &Path, edl: &Edl, channel: &str) -> OriginalityReport {
        let digest = review_channel_history(db, &edl.project_id, 40, channel).unwrap();
        audit_originality(db, edl, &digest, &OriginalityRules::default()).unwrap()
    }

    #[test]
    fn reuse_accumulates_across_the_channel() {
        let dir = tempfile_dir("acumulado");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        for (i, from) in [0.0, 15.0, 30.0].into_iter().enumerate() {
            record_publication(&db, "Anterior", &make_edl(&format!("v{i}"), "clip", from, from + 15.0), "chuva").unwrap();
        }
        // Um quarto vídeo com o mesmo trecho não conta de novo na união; o de outro canal só entra no geral.
        record_publication(&db, "Repetido", &make_edl("v3", "clip", 0.0, 15.0), "chuva").unwrap();
        record_publication(&db, "Outro canal", &make_edl("v4", "clip", 45.0, 65.0), "outro").unwrap();
        let new = make_edl("novo", "clip", 0.0, 100.0);
        let rep = audit(&db, &new, "chuva");
        assert!((rep.same_channel_max_reuse_pct - 15.0).abs() < 1e-6);
        assert!((rep.same_channel_cumulative_reuse_pct - 45.0).abs() < 1e-6, "{rep:?}");
        assert!((rep.global_cumulative_reuse_pct - 65.0).abs() < 1e-6);
        assert!((rep.max_source_reuse_pct - 20.0).abs() < 1e-6);
        assert!(!rep.blocks, "45,0% exatos só avisam: {:?}", rep.notes);
        assert_eq!(rep.channel_cooldown_violations, ["clip"]);

        record_publication(&db, "A gota", &make_edl("v5", "clip", 90.0, 91.0), "chuva").unwrap();
        let rep = audit(&db, &new, "chuva");
        assert!(!rep.approved && rep.notes[0].contains("46.00%"), "{:?}", rep.notes);
        assert_eq!(rep.repeated_clips, ["clip"]);
        assert_eq!(rep.culprits, ["clip"]);
        // 40,4% num limite de 25%: basta trocar a de 17,4%; a de 23% cabe sozinha.
        let shares = HashMap::from([("gotas".to_owned(), 23.0), ("base".to_owned(), 17.4)]);
        assert_eq!(culprits_of(&shares, 15.4), ["base"]);
        assert_eq!(culprits_of(&shares, 20.0), ["gotas"]);
        assert_eq!(culprits_of(&shares, 30.0), ["gotas", "base"]);
        assert_eq!(rep.repeated_excerpts.len(), 1);
        assert!(rep.repeated_excerpts[0].video_title == "Outro canal" && (rep.repeated_excerpts[0].pct - 20.0).abs() < 1e-6);
        let digest = review_channel_history(&db, "novo", 40, "chuva").unwrap();
        let only_warn = OriginalityRules { cumulative_block_pct: None, ..Default::default() };
        assert!(!audit_originality(&db, &new, &digest, &only_warn).unwrap().blocks);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn three_videos_of_fifteen_percent_make_forty_five() {
        let dir = tempfile_dir("criterio-a");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        for (i, from) in [0.0, 15.0, 30.0].into_iter().enumerate() {
            record_publication(&db, "Anterior", &make_edl(&format!("v{i}"), "clip", from, from + 15.0), "chuva").unwrap();
        }
        let rep = audit(&db, &make_edl("novo", "clip", 0.0, 100.0), "chuva");
        assert_eq!(format!("{:.1} {:.1}", rep.max_source_reuse_pct, rep.same_channel_cumulative_reuse_pct), "15.0 45.0");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn same_channel_is_stricter_than_the_others() {
        let dir = tempfile_dir("canais");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        record_publication(&db, "Anterior", &make_edl("v", "clip", 0.0, 20.0), "chuva").unwrap();
        let new = make_edl("novo", "clip", 0.0, 100.0);
        assert!(audit(&db, &new, "chuva").blocks);
        assert!(!audit(&db, &new, "outro").blocks);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_variation_ignores_its_own_drafts_but_not_a_published_origin() {
        let dir = tempfile_dir("familia");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        let mut origin = make_edl("origem", "clip", 0.0, 100.0);
        origin.creative_brief = Some(generate_brief(7, 0, 0, 4));
        record_project_edl(&db, "Origem", &origin).unwrap();
        record_brief(&db, "origem", "Origem", origin.creative_brief.as_ref().unwrap()).unwrap();
        let variation = Edl { project_id: "variacao".into(), ..origin.clone() };
        let run = |drafts_block| {
            let mut digest = review_channel_history(&db, "variacao", 40, "chuva").unwrap();
            digest.family = ["origem".to_string()].into();
            audit_originality(&db, &variation, &digest, &OriginalityRules { drafts_block, ..Default::default() }).unwrap()
        };
        for drafts_block in [false, true] {
            let rep = run(drafts_block);
            assert!(!rep.blocks && rep.max_source_reuse_pct == 0.0 && rep.creative_similarity == 0.0, "{rep:?}");
            assert!(!rep.notes.iter().any(|note| note.contains("Origem")), "{:?}", rep.notes);
        }
        mark_project_published(&Connection::open(&db).unwrap(), "origem", "chuva").unwrap();
        for drafts_block in [false, true] {
            assert!(run(drafts_block).blocks, "a origem publicada continua contando");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reuse_inside_the_video_is_counted_without_blocking() {
        let dir = tempfile_dir("interno");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        let mut edl = make_edl("novo", "clip", 0.0, 100.0);
        let first = edl.tracks[0].segments[0].clone();
        let at = |start: f64, source: f64| crate::edl::Segment { segment_id: format!("s{start}"), timeline_start_sec: start,
            timeline_end_sec: start + 100.0, source_start_sec: source, source_end_sec: source + 100.0, ..first.clone() };
        // Cortado em dois, continua uma entrada só.
        edl.tracks[0].segments = vec![at(0.0, 0.0), at(100.0, 100.0)];
        assert_eq!(audit(&db, &edl, "chuva").internal_reuse_pct, 0.0);
        // Três entradas da mesma gravação, mesmo em trechos diferentes dela.
        edl.tracks[0].segments = vec![at(0.0, 0.0), at(200.0, 300.0), at(400.0, 600.0)];
        let rep = audit(&db, &edl, "chuva");
        assert!((rep.internal_reuse_pct - 200.0 / 3.0).abs() < 1e-6 && !rep.blocks && !rep.approved && rep.verdict == "alerta", "{rep:?}");
        assert_eq!(rep.internal_repeats[0].1, 3);
        assert!(rep.notes.iter().any(|note| note.contains("neste mesmo vídeo")), "{:?}", rep.notes);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ninety_percent_repeated_inside_is_never_approved() {
        let dir = tempfile_dir("noventa");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        let mut edl = make_edl("novo", "clip", 0.0, 60.0);
        edl.total_duration_sec = 600;
        let run = |edl: &Edl| audit(&db, edl, "chuva");
        // Dez minutos de base com material próprio de sobra e nada publicado: não é "aprovado".
        let first = edl.tracks[0].segments[0].clone();
        let at = |start: f64, clip: &str| crate::edl::Segment { segment_id: format!("s{start}"), source_clip_id: clip.into(), timeline_start_sec: start,
            timeline_end_sec: start + 60.0, source_start_sec: 0.0, source_end_sec: 60.0, ..first.clone() };
        edl.tracks[0].segments = (0..10).map(|i| at(i as f64 * 60.0, &format!("clip{i}"))).collect();
        let rep = run(&edl);
        assert_eq!((rep.verdict.as_str(), rep.compared_videos, rep.blocks), ("sem_historico", Some(0), false), "{rep:?}");
        assert!(rep.headline().contains("Sem histórico publicado"), "{}", rep.headline());
        record_publication(&db, "Outro", &make_edl("v", "longe", 0.0, 60.0), "chuva").unwrap();
        assert_eq!(run(&edl).verdict, "aprovado");
        // A mesma gravação volta dez vezes, separada por outra camada: 90% repetido.
        edl.tracks[0].segments = (0..10).map(|i| at(i as f64 * 60.0 + if i % 2 == 0 { 0.0 } else { 0.5 }, "clip0")).map(|mut s| { s.timeline_end_sec = s.timeline_start_sec + 59.0; s.source_end_sec = 59.0; s }).collect();
        let rep = run(&edl);
        assert!(rep.internal_reuse_pct > 85.0 && !rep.approved && rep.verdict == "alerta" && !rep.headline().contains("Aprovad"), "{rep:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drafts_only_warn_until_published() {
        let dir = tempfile_dir("rascunho");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        let mut old = make_edl("teste", "clip", 0.0, 100.0);
        old.creative_brief = Some(generate_brief(7, 0, 0, 4));
        record_project_edl(&db, "Teste", &old).unwrap();
        record_brief(&db, "teste", "Teste", old.creative_brief.as_ref().unwrap()).unwrap();
        let new = Edl { project_id: "novo".into(), ..old.clone() };
        let rep = audit(&db, &new, "chuva");
        assert!(!rep.blocks && rep.max_source_reuse_pct == 0.0, "{rep:?}");
        assert!(rep.notes.iter().any(|note| note.contains("rascunho \"Teste\"")));
        let digest = review_channel_history(&db, "novo", 40, "chuva").unwrap();
        let strict = OriginalityRules { drafts_block: true, ..Default::default() };
        assert!(audit_originality(&db, &new, &digest, &strict).unwrap().blocks);

        mark_project_published(&Connection::open(&db).unwrap(), "teste", "chuva").unwrap();
        let rep = audit(&db, &new, "chuva");
        assert!(!rep.approved && rep.same_channel_max_reuse_pct > 99.9 && rep.creative_similarity > 0.35);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unused_recordings_win_and_recent_ones_rest() {
        let dir = tempfile_dir("virgens");
        let db = dir.join("catalog.sqlite");
        crate::catalog::init_db(&db).unwrap();
        record_publication(&db, "Canal", &make_edl("v1", "recente", 0.0, 60.0), "chuva").unwrap();
        for i in 0..3 {
            record_publication(&db, "Outro", &make_edl(&format!("o{i}"), "outro_canal", 0.0, 60.0), "outro").unwrap();
        }
        let mut digest = review_channel_history(&db, "novo", 40, "chuva").unwrap();
        assert_eq!(digest.last_used_ago_in_channel["recente"], 0);
        digest.apply_channel_cooldown();
        // As usadas têm qualidade melhor: só o uso pode decidir a ordem.
        let clip = |id: &str, loop_suitability: f64| crate::catalog::CatalogEntry {
            clip_id: id.into(), filename: format!("{id} rain.wav"), category: "Chuva".into(), duration_sec: 90.0, sample_rate: 48000,
            channels: 2, integrated_lufs: -20.0, true_peak_dbtp: -3.0, noise_floor_dbfs: -70.0, spectral_centroid_hz: 2000.0,
            transient_density: 0.1, loop_suitability, tags: vec![], clean_zones: None, band_sub_db: None, band_warm_db: None,
            band_presence_db: None, band_air_db: None, stereo_width_est: None, has_clicks: None,
        };
        let pool = [clip("recente", 1.0), clip("outro_canal", 0.9), clip("virgem", 0.1)];
        for seed in 0..20 {
            let order: Vec<String> = crate::project::pick_ranked_clips(&pool, &HashSet::new(), &[], 3, &mut ChaCha8Rng::seed_from_u64(seed), &digest.clip_usage)
                .into_iter().map(|c| c.clip_id).collect();
            assert_eq!(order, ["virgem", "outro_canal", "recente"]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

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
