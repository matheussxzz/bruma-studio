//! Agentes independentes do estúdio v4. Cada um recebe a EDL e a proposta criativa, trabalha
//! com o próprio gerador (seed derivada) e pode ser chamado sozinho pela UI, pelo chat ou via MCP:
//!
//! - **Espacializador**: aplica os caminhos de pan/distância da proposta às camadas e posiciona cada trovão.
//! - **Microeventos**: procura no acervo goteiras, madeira, pássaros, carros… e espalha eventos raros
//!   em intervalos irregulares (processo de Poisson), cada um num lugar diferente do espaço.
//! - **Movimento Lento**: liga o drift espectral de 10–40 min com seed própria por camada.

use crate::catalog::{self, CatalogEntry};
use crate::creative::{agent_rng, CreativeBrief, MICRO_EVENT_KINDS};
use crate::edl::{
    AutomationPoint, ColorToken, CrossfadeCurve, DistancePoint, DspChain, Edl, PanPoint, RemixMode, Segment,
    Track, TrackRole,
};
use crate::util;
use anyhow::Result;
use rand::Rng;
use std::path::Path;

pub const MICRO_TRACK_ID: &str = "trk_micro_events";

/// Papel criativo de uma faixa a partir do id gerado pelo estúdio.
pub fn layer_of(track: &Track) -> &'static str {
    match track.id.as_str() {
        "trk_rain_base" => "base",
        "trk_heavy_rain_ground" => "heavy",
        "trk_wind" => "wind",
        "trk_thunder" => "thunder",
        MICRO_TRACK_ID => "micro",
        _ if track.role == TrackRole::SubRoomTone => "nature",
        _ => "other",
    }
}

/// Espacializador: escreve `pan_automation`/`distance_automation` nas camadas contínuas.
/// Retorna as frases da narrativa aplicada.
pub fn apply_spatial_paths(edl: &mut Edl, brief: &CreativeBrief) -> Vec<String> {
    let dur = edl.total_duration_sec as f64;
    let mut stories = Vec::new();
    for trk in &mut edl.tracks {
        let layer = layer_of(trk);
        let Some(path) = brief.spatial_paths.iter().find(|p| p.layer == layer) else {
            continue;
        };
        let pans: Vec<PanPoint> = path
            .waypoints
            .iter()
            .map(|w| PanPoint { time_sec: (w[0] * dur).clamp(0.0, dur), pan: w[1].clamp(-1.0, 1.0), linear: None })
            .collect();
        let dists: Vec<DistancePoint> = path
            .waypoints
            .iter()
            .map(|w| DistancePoint { time_sec: (w[0] * dur).clamp(0.0, dur), distance: w[2].clamp(0.0, 1.0) })
            .collect();
        let chain = trk.dsp_chain.get_or_insert_with(DspChain::default);
        chain.pan_automation = Some(pans);
        chain.distance_automation = Some(dists);
        chain.spatial_enabled = Some(true);
        stories.push(path.story.clone());
    }
    stories
}

/// Curvas de lado e distância dos trovões (segmentos em ordem de tempo). Cada posição fica
/// pronta 1,5 s antes do evento, mas nunca invade a cauda do trovão anterior.
fn thunder_paths(segments: &[Segment], mut draw: impl FnMut() -> (f64, f64)) -> (Vec<PanPoint>, Vec<DistancePoint>) {
    let (mut pans, mut dists) = (Vec::new(), Vec::new());
    let mut prev_end = f64::NEG_INFINITY;
    for seg in segments {
        let (pan, distance) = draw();
        let from = (seg.timeline_start_sec - 1.5).max(prev_end + 0.05).max(0.0);
        // Trovão inteiro dentro da cauda do anterior: a faixa tem uma posição só, fica a dele.
        if from >= seg.timeline_end_sec { continue; }
        for time_sec in [from, seg.timeline_end_sec] {
            pans.push(PanPoint { time_sec, pan, linear: None });
            dists.push(DistancePoint { time_sec, distance });
        }
        prev_end = seg.timeline_end_sec;
    }
    pans.truncate(512);
    dists.truncate(512);
    (pans, dists)
}

/// Sensações em que um estalo seco acorda ou assusta.
pub(crate) fn needs_sleep_safe(sensation: Option<&str>) -> bool {
    matches!(sensation, Some("dormir_profundo" | "acalmar" | "meditar"))
}

/// Liga o trovão seguro para dormir em todas as faixas de trovão, inclusive as da narrativa.
pub fn soften_thunder(edl: &mut Edl) {
    let on = needs_sleep_safe(edl.sensation.as_deref()).then_some(true);
    for chain in edl.tracks.iter_mut().filter_map(|t| t.dsp_chain.as_mut()) {
        if chain.thunder_distance_tone == Some(true) { chain.sleep_safe_thunder = on; }
    }
}

/// Micro-afinação das camadas contínuas novas: ±8 cents na base e ±12 a ±25 nas outras, com
/// a mesma semente do projeto e do canal. Camada que já tem faixa própria fica como está.
pub fn apply_micro_pitch(tracks: &mut [Track], seed: u64, channel: &str) {
    for track in tracks {
        let mut rng = agent_rng(seed ^ util::hash_str(channel), &format!("micro_afinacao:{}", track.id), 0);
        let cents = if track.role == TrackRole::BaseAmbience { 8.0 } else { rng.gen_range(12.0..=25.0) };
        for seg in &mut track.segments {
            // O motor multiplica a faixa pela folga; aqui ela já sai compensada.
            let slack = seg.slack_variation_pct.unwrap_or(65.0) / 100.0;
            if seg.remix_mode == RemixMode::TextureWeave && slack > 0.01 && seg.micro_pitch_cents_range.is_none() {
                seg.micro_pitch_cents_range = Some([-cents / slack, cents / slack]);
            }
        }
    }
}

/// Posiciona cada trovão num lugar próprio (lado + distância), puxado pelo `thunder_side_bias`.
/// `only` limita a uma faixa; as da narrativa já trazem o lugar que o texto pediu.
pub fn place_thunder_in_space(edl: &mut Edl, brief: &CreativeBrief, only: Option<&str>) {
    let mut rng = agent_rng(brief.seed, "espacializador_trovoes", brief.variation);
    for trk in &mut edl.tracks {
        if layer_of(trk) != "thunder" || only.is_some_and(|id| trk.id != id) {
            continue;
        }
        let (pans, dists) = thunder_paths(&trk.segments, || (
            (brief.thunder_side_bias + rng.gen_range(-0.45..=0.45)).clamp(-0.85, 0.85),
            rng.gen_range(0.15..=0.75),
        ));
        if pans.is_empty() {
            continue;
        }
        let chain = trk.dsp_chain.get_or_insert_with(DspChain::default);
        chain.pan_automation = Some(pans);
        chain.distance_automation = Some(dists);
        chain.spatial_enabled = Some(true);
        chain.thunder_distance_tone = Some(true);
    }
    soften_thunder(edl);
}

fn dedupe_sorted<T, F: Fn(&T) -> f64>(v: &mut Vec<T>, key: F) {
    v.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut last = f64::NEG_INFINITY;
    v.retain(|x| {
        let k = key(x);
        if k < last {
            return false;
        }
        last = k;
        true
    });
    v.truncate(512);
}

/// Movimento Lento: liga o drift espectral em todas as camadas contínuas, cada uma com seed própria.
pub fn apply_slow_drift(edl: &mut Edl, brief: &CreativeBrief) {
    for (i, trk) in edl.tracks.iter_mut().enumerate() {
        let layer = layer_of(trk);
        if layer == "thunder" || layer == "micro" {
            continue;
        }
        let depth = if layer == "base" { brief.drift_depth_db * 0.7 } else { brief.drift_depth_db };
        let chain = trk.dsp_chain.get_or_insert_with(DspChain::default);
        chain.slow_drift_enabled = Some(true);
        chain.slow_drift_depth_db = Some((depth * 100.0).round() / 100.0);
        chain.slow_drift_seed = Some(crate::creative::agent_seed(brief.seed, &format!("drift:{}", i), brief.variation));
    }
}

fn matches_kind(entry: &CatalogEntry, keywords: &[&str]) -> bool {
    let hay = util::normalize_text(&format!("{} {} {}", entry.category, entry.filename, entry.tags.join(" ")));
    crate::creative::matches_keywords(&hay, keywords)
        && !crate::creative::matches_keywords(&hay, crate::creative::MICRO_EVENT_BLOCKLIST)
}

/// Contexto que o agente de microeventos precisa da cena.
pub struct MicroEventContext<'a> {
    pub environment_mode: &'a str,
    pub sensation: &'a str,
    pub excluded: &'a [String],
}

/// Microeventos: cria (ou recria) a faixa de eventos raros. Retorna `None` se o acervo
/// não tiver nenhum clipe dos tipos escolhidos.
pub fn build_micro_events_track(
    db_path: &Path,
    edl: &Edl,
    brief: &CreativeBrief,
    ctx: &MicroEventContext,
) -> Result<Option<(Track, Vec<String>)>> {
    let mut rng = agent_rng(brief.seed, "microeventos", brief.variation);
    let dur = edl.total_duration_sec as f64;
    // Gravações já usadas como camada contínua nunca viram microevento.
    let used_elsewhere: std::collections::HashSet<&str> = edl
        .tracks
        .iter()
        .filter(|t| t.id != MICRO_TRACK_ID)
        .flat_map(|t| t.segments.iter().map(|s| s.source_clip_id.as_str()))
        .collect();
    let mut pools: Vec<(&'static str, &'static str, bool, Vec<CatalogEntry>)> = Vec::new();
    for key in &brief.micro_event_kinds {
        let Some(kind) = MICRO_EVENT_KINDS.iter().find(|k| k.key == key) else { continue };
        if ctx.excluded.iter().any(|e| e == kind.key) {
            continue;
        }
        if kind.outdoor_only && ctx.environment_mode == "indoor" {
            continue;
        }
        let found = catalog::search_library(db_path, kind.query, &[], Some(0.4), Some(90.0), 24)?;
        let ok: Vec<CatalogEntry> = found
            .into_iter()
            .filter(|c| matches_kind(c, kind.keywords))
            .filter(|c| !used_elsewhere.contains(c.clip_id.as_str()))
            .filter(|c| !crate::project::entry_matches_exclusion(c, ctx.excluded))
            .collect();
        if !ok.is_empty() {
            pools.push((kind.key, kind.label, kind.late_bias, ok));
        }
    }
    if pools.is_empty() {
        return Ok(None);
    }

    // Sensações calmas recebem menos eventos; tempestade recebe mais.
    let sens_mul = match ctx.sensation {
        "dormir_profundo" => 0.45,
        "meditar" => 0.6,
        "foco" => 0.7,
        "tempestade" => 1.3,
        _ => 1.0,
    };
    let rate_per_sec = (brief.micro_events_per_hour * sens_mul / 3600.0).max(1e-5);

    let mut segs = Vec::new();
    let mut pans = Vec::new();
    let mut dists = Vec::new();
    let mut t = dur * rng.gen_range(0.03..=0.10);
    let mut used_labels: Vec<String> = Vec::new();
    let mut idx = 0usize;
    while t < dur - 20.0 && segs.len() < 400 {
        let frac = t / dur;
        // Escolhe o tipo: os de "fim de tempestade" ganham peso no último terço.
        let weights: Vec<f64> = pools
            .iter()
            .map(|(_, _, late, _)| if *late { if frac > 0.66 { 3.0 } else { 0.35 } } else { 1.0 })
            .collect();
        let total: f64 = weights.iter().sum();
        let mut pick = rng.gen_range(0.0..total);
        let mut k = 0;
        for (i, w) in weights.iter().enumerate() {
            if pick < *w {
                k = i;
                break;
            }
            pick -= w;
        }
        let (key, label, _, pool) = &pools[k];
        let clip = &pool[rng.gen_range(0..pool.len())];
        let max_len = if *key == "carro" { 14.0 } else { 9.0 };
        let len = clip.duration_sec.min(max_len).max(0.4);
        let src_start = if clip.duration_sec > len + 1.0 {
            rng.gen_range(0.0..(clip.duration_sec - len))
        } else {
            0.0
        };
        let end = (t + len).min(dur - 1.0);
        let gain = rng.gen_range(-9.0..=-2.0);
        idx += 1;
        segs.push(Segment {
            edit: None, home_window_sec: None, stereo_width: None,
            playback_trim: None,
            segment_id: format!("seg_micro_{:03}", idx),
            source_clip_id: clip.clip_id.clone(),
            source_start_sec: src_start,
            source_end_sec: src_start + (end - t),
            timeline_start_sec: t,
            timeline_end_sec: end,
            remix_mode: RemixMode::OneShotEvent,
            sub_slice_range_sec: None,
            crossfade_ms: 300,
            transition_in_crossfade_ms: Some(250),
            crossfade_curve: Some(CrossfadeCurve::SCurve),
            zero_crossing_snap_ms: None,
            segment_seed: None,
            slack_variation_pct: None,
            micro_pitch_cents_range: None,
            micro_gain_db_range: None,
            perlin_intensity_mod: Some(false),
            automation_points: Some(vec![
                AutomationPoint { time_sec: t, gain_db: gain, linear: None },
                AutomationPoint { time_sec: end, gain_db: gain, linear: None },
            ]),
        });
        let p = rng.gen_range(-0.8..=0.8);
        let d = rng.gen_range(0.1..=0.8);
        let tp = (t - 1.0).max(0.0);
        pans.push(PanPoint { time_sec: tp, pan: p, linear: None });
        pans.push(PanPoint { time_sec: end, pan: p, linear: None });
        dists.push(DistancePoint { time_sec: tp, distance: d });
        dists.push(DistancePoint { time_sec: end, distance: d });
        if !used_labels.iter().any(|l| l == label) {
            used_labels.push(label.to_string());
        }
        // Intervalo exponencial (Poisson): sem padrão perceptível; mínimo de 40 s entre eventos.
        let u: f64 = rng.gen_range(1e-6..1.0);
        t = end + (-u.ln() / rate_per_sec).max(40.0);
    }
    if segs.is_empty() {
        return Ok(None);
    }
    dedupe_sorted(&mut pans, |p| p.time_sec);
    dedupe_sorted(&mut dists, |p| p.time_sec);
    let track = Track {
        id: MICRO_TRACK_ID.into(),
        name: "Microeventos".into(),
        role: TrackRole::EventDrama,
        color_token: Some(ColorToken::NatureSage),
        gain_db: -4.0,
        pan: 0.0,
        mute: Some(false),
        solo: Some(false), meander: None, gain_automation: None,
        dsp_chain: Some(DspChain {
            highpass_hz: Some(60.0),
            // A distância de cada evento já faz o papel do abafamento; nunca oclusão de janela aqui.
            occlusion_enabled: Some(false),
            spatial_enabled: Some(true),
            pan_automation: Some(pans),
            distance_automation: Some(dists),
            ..Default::default()
        }),
        segments: segs,
    };
    Ok(Some((track, used_labels)))
}

/// Substitui (ou adiciona) a faixa de microeventos numa EDL existente.
pub fn upsert_micro_track(edl: &mut Edl, track: Option<Track>) {
    edl.tracks.retain(|t| t.id != MICRO_TRACK_ID);
    if let Some(t) = track {
        if edl.tracks.len() < 16 {
            edl.tracks.push(t);
        }
    }
}


const THUNDER_WORDS: &[&str] = &["thunder", "thunders", "trovao", "trovoes", "trovoada", "trovoadas", "thunderclap", "rumble"];

/// Trovões pontuais para o chat: espalha eventos curtos entre `start` e `end` (segundos),
/// com intervalos irregulares, cada um num lugar diferente do espaço. Nunca estica um clipe
/// sobre horas, e evita camas de chuva longas que só têm "thunder" no nome (loops).
pub fn add_thunder_events(
    db_path: &Path,
    edl: &mut Edl,
    start: f64,
    end: f64,
    count_hint: Option<usize>,
    seed: u64,
) -> Result<String> {
    let dur = edl.total_duration_sec as f64;
    let start = start.clamp(0.0, (dur - 30.0).max(0.0));
    let end = end.clamp(start + 30.0, dur);
    let is_thunder = |c: &CatalogEntry| {
        let hay = util::normalize_text(&format!("{} {} {}", c.category, c.filename, c.tags.join(" ")));
        crate::creative::matches_keywords(&hay, THUNDER_WORDS)
    };
    let found = catalog::search_library(db_path, "trovoada thunder trovoes trovao", &[], Some(2.0), Some(75.0), 40)?;
    let mut pool: Vec<CatalogEntry> = found
        .iter()
        .filter(|c| is_thunder(c) && !util::normalize_text(&c.filename).contains("loop"))
        .cloned()
        .collect();
    if pool.is_empty() {
        pool = found.into_iter().filter(|c| is_thunder(c)).collect();
    }
    if pool.is_empty() {
        anyhow::bail!("não encontrei gravações de trovão no acervo");
    }
    let gentle = |c: &CatalogEntry| !crate::project::close_thunder(c);
    if needs_sleep_safe(edl.sensation.as_deref()) {
        pool.retain(gentle);
        anyhow::ensure!(!pool.is_empty(), "o acervo só tem trovões de estalo, que assustam quem dorme. Adicione gravações de trovão distante (distant, rumble)");
    } else if edl.sensation.as_deref() != Some("tempestade") && pool.iter().any(gentle) {
        pool.retain(gentle);
    }
    let name = if pool.iter().all(gentle) { "Trovões Distantes" } else { "Trovões da Tempestade" };
    let mut rng = agent_rng(seed, "chat_trovoes", (edl.tracks.len() as u32) * 31 + start as u32);
    let span = end - start;
    // Um a cada 25 min nos vídeos longos; nos curtos, até quatro, com uns 3 min para cada.
    let usual = (span / 1500.0).max((span / 170.0).min(4.0)).round() as usize;
    let fits = ((span / 45.0) as usize).clamp(1, 60);
    let n = count_hint.unwrap_or(usual).clamp(1, fits);
    let avg_gap = span / n as f64;
    let taken: Vec<(f64, f64)> = edl.tracks.iter().filter(|t| t.id == "trk_thunder").flat_map(|t| &t.segments)
        .map(|s| (s.timeline_start_sec, s.timeline_end_sec)).collect();
    let base_idx = edl
        .tracks
        .iter()
        .find(|t| t.id == "trk_thunder")
        .map(|t| t.segments.len())
        .unwrap_or(0);
    let mut segs = Vec::new();
    let mut free_from = start;
    for i in 0..n {
        let clip = &pool[rng.gen_range(0..pool.len())];
        let len = clip.duration_sec.min(40.0).max(1.0);
        // Cada trovão tem a sua fatia do intervalo, em hora sorteada, e desvia dos que já tocam.
        let mut t = (start + (i as f64 + rng.gen_range(0.1..0.6)) * avg_gap).max(free_from);
        while let Some((_, busy_until)) = taken.iter().find(|(a, b)| t < b + 5.0 && t + len + 5.0 > *a) {
            t = busy_until + 5.1;
        }
        if t >= end - 20.0 { break; }
        let e = (t + len).min(dur - 1.0);
        segs.push(Segment {
            edit: None, home_window_sec: None, stereo_width: None,
            playback_trim: None,
            segment_id: format!("seg_thunder_chat_{:03}", base_idx + segs.len() + 1),
            source_clip_id: clip.clip_id.clone(),
            source_start_sec: 0.0,
            source_end_sec: e - t,
            timeline_start_sec: t,
            timeline_end_sec: e,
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
            automation_points: Some(vec![
                AutomationPoint { time_sec: t, gain_db: rng.gen_range(-6.0..=0.0), linear: None },
                AutomationPoint { time_sec: e, gain_db: rng.gen_range(-6.0..=0.0), linear: None },
            ]),
        });
        free_from = e + 5.0;
    }
    anyhow::ensure!(!segs.is_empty(), "não há espaço livre para mais trovões nesse intervalo");
    // O volume da faixa é fixo; quem segue a chuva daquele instante é cada trovão.
    let gain_db = edl.tracks.iter().find(|t| t.id == "trk_thunder").map_or(-3.0, |t| t.gain_db);
    let lufs = |id: &str| catalog::get_clip_by_id(db_path, id).ok().map(|c| c.entry.integrated_lufs)
        .filter(|v| (-70.0..0.0).contains(v)).unwrap_or(-23.0);
    crate::project::keep_below_base(&crate::project::base_beds(edl), &lufs, gain_db, &mut segs);
    let added = segs.len();
    if let Some(trk) = edl.tracks.iter_mut().find(|t| t.id == "trk_thunder") {
        trk.segments.extend(segs);
        trk.segments.sort_by(|a, b| {
            a.timeline_start_sec
                .partial_cmp(&b.timeline_start_sec)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        trk.mute = Some(false);
        if name != "Trovões Distantes" && trk.name == "Trovões Distantes" { trk.name = name.into(); }
    } else {
        if edl.tracks.len() >= crate::edl::MAX_TRACKS {
            anyhow::bail!("o projeto já tem {} camadas", crate::edl::MAX_TRACKS);
        }
        edl.tracks.push(Track {
            id: "trk_thunder".into(),
            name: name.into(),
            role: TrackRole::EventDrama,
            color_token: Some(ColorToken::ThunderAmber),
            gain_db: -3.0,
            pan: 0.0,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: Some(DspChain {
                highpass_hz: Some(30.0),
                occlusion_enabled: Some(false),
                ..Default::default()
            }),
            segments: segs,
        });
    }
    // Lado e distância próprios para cada trovão.
    if let Some(trk) = edl.tracks.iter_mut().find(|t| t.id == "trk_thunder") {
        let (pans, dists) = thunder_paths(&trk.segments, || (rng.gen_range(-0.75..=0.75), rng.gen_range(0.15..=0.75)));
        let c = trk.dsp_chain.get_or_insert_with(DspChain::default);
        c.pan_automation = Some(pans);
        c.distance_automation = Some(dists);
        c.spatial_enabled = Some(true);
        c.thunder_distance_tone = Some(true);
    }
    soften_thunder(edl);
    Ok(format!(
        "{} entre {} e {}",
        if added == 1 { "1 trovão".to_string() } else { format!("{added} trovões espalhados") },
        util::fmt_hms(start),
        util::fmt_hms(end)
    ))
}


/// Resultado do Nivelador.
pub struct LevelingResult {
    pub summary: String,
    pub probes: Vec<(f64, f64, f64)>, // (tempo, LUFS, correlação de fase)
    pub max_correction_db: f64,
}

/// Nivelador v5.1: mede trechos de 4 s a cada 15 min (sem correção anterior), acha o volume típico
/// (mediana) e cria uma automação suave no master que traz de volta o que passar de ±2 LU.
/// Diferenças pequenas (a curva desenhada da sensação) ficam intactas. Se algum trecho tiver
/// fase muito baixa, liga os graves em mono abaixo de 150 Hz.
pub fn level_loudness(
    edl: &mut Edl,
    db_path: &Path,
    roots: &[String],
    cache_dir: Option<&Path>,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<LevelingResult> {
    let done = std::sync::atomic::AtomicUsize::new(0);
    let mut probe_edl = edl.clone().without_sleep_layers();
    probe_edl.master_automation = None;
    probe_edl.bass_mono_hz = None;
    probe_edl.headphone_binaural = None;
    let dur = edl.total_duration_sec as f64;
    let step = if dur > 7200.0 { 900.0 } else { (dur / 8.0).max(60.0) };
    let first = 20.0_f64.min(dur * 0.05);
    let times: Vec<f64> = (0..).map(|n| first + step * n as f64).take_while(|t| *t < dur - 6.0).collect();
    let total = times.len();
    progress(0, total);
    // As janelas não dependem umas das outras: poucos mixers dividem a noite em blocos vizinhos,
    // que usam as mesmas gravações. Quatro limitam a memória dos clipes abertos.
    let (job, cache) = (crate::composition::current(), crate::director_cache::current());
    let measure = |times: &[f64]| -> Result<Vec<(f64, f64, f64)>> {
        let mut mixer = crate::mixer::ChunkedMixer::new(&probe_edl, db_path, roots, cache_dir)?;
        times.iter().map(|&t| {
            let fr = mixer.render_window(&probe_edl, t, 4.0, 1.0)?;
            let q = crate::dsp::evaluate_qa(&fr, probe_edl.sample_rate, probe_edl.true_peak_max_dbtp);
            progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, total);
            Ok((t + 2.0, q.integrated_lufs, q.phase_correlation))
        }).collect()
    };
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4));
    let blocks: Vec<Result<Vec<_>>> = std::thread::scope(|scope| {
        let running: Vec<_> = times.chunks(times.len().div_ceil(workers).max(1)).map(|block| {
            let (job, cache, measure) = (job.clone(), cache.clone(), &measure);
            scope.spawn(move || crate::director_cache::scoped(cache, || crate::composition::scoped(job, || measure(block))))
        }).collect();
        running.into_iter().map(|worker| worker.join().unwrap_or_else(|_| Err(anyhow::anyhow!("a medição de volume parou")))).collect()
    });
    let mut probes = blocks.into_iter().collect::<Result<Vec<_>>>()?.concat();
    probes.retain(|probe| probe.1.is_finite() && probe.1 > -70.0);
    if probes.len() < 3 {
        edl.master_automation = None;
        return Ok(LevelingResult { summary: "Vídeo curto demais para nivelar.".into(), probes, max_correction_db: 0.0 });
    }
    let mut sorted: Vec<f64> = probes.iter().map(|p| p.1).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2];
    const TOL: f64 = 2.0;
    let raw: Vec<f64> = probes
        .iter()
        .map(|p| {
            let dev = p.1 - median;
            if dev.abs() > TOL {
                -(dev - dev.signum() * TOL).clamp(-10.0, 10.0)
            } else {
                0.0
            }
        })
        .collect();
    // Mediana de 3 vizinhos: um pico isolado (um trovão na janela de medida) não vira correção.
    let smooth: Vec<f64> = (0..raw.len())
        .map(|i| {
            let mut w = vec![raw[i.saturating_sub(1)], raw[i], raw[(i + 1).min(raw.len() - 1)]];
            w.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            w[1]
        })
        .collect();
    let max_corr = smooth.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let mut pts: Vec<AutomationPoint> = Vec::new();
    if max_corr > 0.05 {
        pts.push(AutomationPoint { time_sec: 0.0, gain_db: smooth[0], linear: None });
        for (p, g) in probes.iter().zip(smooth.iter()) {
            pts.push(AutomationPoint { time_sec: p.0, gain_db: (*g * 10.0).round() / 10.0, linear: None });
        }
        pts.push(AutomationPoint { time_sec: dur, gain_db: *smooth.last().unwrap(), linear: None });
    }
    let corrected: Vec<(f64, f64)> = probes
        .iter()
        .zip(smooth.iter())
        .filter(|(_, g)| g.abs() > 0.05)
        .map(|(p, g)| (p.0, *g))
        .collect();
    let had_curve = edl.master_automation.is_some();
    edl.master_automation = if pts.is_empty() { None } else { Some(pts) };

    let min_phase = probes.iter().map(|p| p.2).fold(1.0_f64, f64::min);
    let mut phase_note = String::new();
    if min_phase < 0.2 {
        edl.bass_mono_hz = Some(150.0);
        phase_note = format!(" Fase mínima {:+.2}: graves abaixo de 150 Hz em mono, para não sumir em celular e caixa mono.", min_phase);
    }
    let summary = if corrected.is_empty() {
        format!(
            "Volume estável ao longo do vídeo ({} medidas, mediana {:.1} LUFS antes da calibração final): {}.{}",
            probes.len(),
            median,
            if had_curve { "tirei a curva de correção antiga" } else { "a curva geral não precisou mudar" },
            phase_note
        )
    } else {
        let first = corrected.first().map(|c| c.0).unwrap_or(0.0);
        let last = corrected.last().map(|c| c.0).unwrap_or(0.0);
        format!(
            "Nivelei {} de {} trechos entre {} e {} (correção de até {:.1} dB em volta de {:.1} LUFS, medidos antes da calibração final).{}",
            corrected.len(),
            probes.len(),
            util::fmt_hms(first),
            util::fmt_hms(last),
            max_corr,
            median,
            phase_note
        )
    };
    Ok(LevelingResult { summary, probes, max_correction_db: max_corr })
}

/// Uma faixa no ponto em que o Nivelador mais mexeu nela.
pub struct LevelChange { pub name: String, pub time_sec: f64, pub before_db: f64, pub after_db: f64 }

/// Ganho com que cada faixa sai no arquivo, antes e depois do Nivelador. Os botões de volume
/// não mudam: a correção está na curva geral e na calibração final.
pub fn level_changes(before: &Edl, after: &Edl) -> Vec<LevelChange> {
    let old = before.cached_calibration_gain.or(after.cached_calibration_gain);
    let output = |edl: &Edl, track: &Track, calibration: Option<f64>, time: f64| track.gain_db
        + calibration.map_or(0.0, |gain| 20.0 * gain.max(1e-6).log10())
        + crate::remix::evaluate_automation_db(edl.master_automation.as_ref(), time);
    after.tracks.iter().filter_map(|track| {
        // A curva é reta entre os pontos: o maior desvio está num ponto dela ou na borda de um clipe.
        let points = [before, after].into_iter().flat_map(|edl| edl.master_automation.iter().flatten().map(|p| p.time_sec));
        let inside = points.filter(|t| track.segments.iter().any(|s| s.timeline_start_sec <= *t && *t <= s.timeline_end_sec));
        let edges = track.segments.iter().flat_map(|s| [s.timeline_start_sec, s.timeline_end_sec]);
        edges.chain(inside).map(|time| LevelChange { name: track.name.clone(), time_sec: time,
            before_db: output(before, track, old, time), after_db: output(after, track, after.cached_calibration_gain, time) })
            .max_by(|a, b| (a.after_db - a.before_db).abs().total_cmp(&(b.after_db - b.before_db).abs()))
    }).collect()
}

/// Uma linha por faixa: "Chuva: −3,0 → −3,8 dB (às 01:20:00)".
pub fn describe_level_changes(before: &Edl, after: &Edl) -> String {
    let db = |value: f64| format!("{value:.1}").replace("-0.0", "0.0").replace('.', ",").replace('-', "−");
    let lines: Vec<_> = level_changes(before, after).iter().map(|c| if (c.after_db - c.before_db).abs() < 0.05 {
        format!("{}: {} dB, sem mudança", c.name, db(c.after_db))
    } else {
        format!("{}: {} → {} dB (às {})", c.name, db(c.before_db), db(c.after_db), util::fmt_hms(c.time_sec))
    }).collect();
    // Sem a calibração, o número medido parece longe do alvo; com ela, os dois batem.
    let gain = |edl: &Edl| edl.cached_calibration_gain.map(|gain| 20.0 * gain.max(1e-6).log10());
    let calibration = gain(after).map(|now| {
        let step = now - gain(before).unwrap_or(now);
        let change = if step.abs() < 0.05 { String::new() }
            else { format!(" Ela mudou {} dB agora, igual em todas as faixas.", db(step)) };
        format!("Calibração final: {} dB na mixagem inteira, para chegar ao alvo de {} LUFS.{change}\n", db(now), db(after.target_lufs))
    }).unwrap_or_default();
    format!("{calibration}Volume de saída de cada faixa, no ponto que mais mudou (os botões de volume ficam iguais):\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creative::generate_brief;

    fn track(id: &str, role: TrackRole) -> Track {
        Track {
            id: id.into(),
            name: id.into(),
            role,
            color_token: None,
            gain_db: 0.0,
            pan: 0.0,
            mute: None,
            solo: None, meander: None, gain_automation: None,
            dsp_chain: None,
            segments: vec![],
        }
    }

    fn edl_with(tracks: Vec<Track>) -> Edl {
        Edl {
            schema_version: "4.0.0".into(),
            project_id: "p".into(),
            uniqueness_seed: 1,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -23.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            sensation: None,
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
            tracks,
            chapter_markers: vec![],
        }
    }

    #[test]
    fn leveling_reports_what_each_track_outputs() {
        let mut chuva = track("Chuva", TrackRole::BaseAmbience);
        chuva.gain_db = -3.0;
        chuva.segments = vec![serde_json::from_value(serde_json::json!({
            "segment_id": "a", "source_clip_id": "c", "source_start_sec": 0.0, "source_end_sec": 60.0,
            "timeline_start_sec": 0.0, "timeline_end_sec": 36000.0, "remix_mode": "SourceLoop", "crossfade_ms": 400
        })).unwrap()];
        let before = edl_with(vec![chuva]);
        assert!(describe_level_changes(&before, &before).ends_with("Chuva: −3,0 dB, sem mudança"));
        let mut after = before.clone();
        after.master_automation = Some(vec![AutomationPoint { time_sec: 0.0, gain_db: -2.0, linear: None }, AutomationPoint { time_sec: 36000.0, gain_db: 0.0, linear: None }]);
        assert!(describe_level_changes(&before, &after).ends_with("Chuva: −3,0 → −5,0 dB (às 00:00:00)"), "{}", describe_level_changes(&before, &after));
        // Só a calibração mudou: a mensagem diz isso, em vez de "nada a nivelar" ao lado de +1 dB.
        let (mut old, mut new) = (before.clone(), before.clone());
        (old.cached_calibration_gain, new.cached_calibration_gain, new.target_lufs) = (Some(5.0), Some(5.6101), -18.0);
        let text = describe_level_changes(&old, &new);
        assert!(text.contains("Calibração final: 15,0 dB na mixagem inteira, para chegar ao alvo de −18,0 LUFS. Ela mudou 1,0 dB agora, igual em todas as faixas."), "{text}");
    }

    #[test]
    fn close_thunders_never_disturb_each_other() {
        use crate::dsp::SpatialMotion;
        // (início, fim): colados, a 0,5 s, sobrepostos, um dentro do outro e um distante.
        let times = [(10.0, 40.0), (40.0, 60.0), (60.5, 90.0), (85.0, 110.0), (90.0, 105.0), (300.0, 330.0)];
        let segments: Vec<Segment> = times.iter().map(|(a, b)| serde_json::from_value(serde_json::json!({
            "segment_id": format!("t{a}"), "source_clip_id": "c", "source_start_sec": 0.0, "source_end_sec": b - a,
            "timeline_start_sec": a, "timeline_end_sec": b, "remix_mode": "OneShot_Event", "crossfade_ms": 400
        })).unwrap()).collect();
        for seed in 0..50 {
            let mut thunder = track("trk_thunder", TrackRole::EventDrama);
            thunder.segments = segments.clone();
            let mut edl = edl_with(vec![thunder]);
            edl.sensation = Some("dormir_profundo".into());
            place_thunder_in_space(&mut edl, &generate_brief(seed, 0, 0, 4), None);
            let chain = edl.tracks[0].dsp_chain.as_ref().unwrap();
            assert_eq!((chain.thunder_distance_tone, chain.sleep_safe_thunder), (Some(true), Some(true)));
            let (pans, dists) = (chain.pan_automation.as_ref().unwrap(), chain.distance_automation.as_ref().unwrap());
            assert!(pans.windows(2).all(|w| w[0].time_sec < w[1].time_sec));
            assert_eq!(pans.len(), dists.len());
            // Do início do som até o fim da cauda, cada trovão ouve só a própria posição.
            let mut prev_end = 0.0f64;
            let motion = SpatialMotion::new(Some(pans), Some(dists), 0.0).unwrap();
            for &(start, end) in &times {
                let from = f64::max(start, prev_end + 0.05);
                if from >= end { continue; }
                let at_end = motion.params_at(end, 48000.0);
                for k in 0..=100 {
                    let now = motion.params_at(from + (end - from) * k as f64 / 100.0, 48000.0);
                    assert!((now.0 - at_end.0).abs() < 1e-9 && (now.3 - at_end.3).abs() < 1e-9, "trovão de {start}: {now:?} {at_end:?}");
                }
                prev_end = end;
            }
        }
        let mut storm = edl_with(vec![track("trk_thunder", TrackRole::EventDrama)]);
        storm.tracks[0].segments = segments;
        storm.sensation = Some("tempestade".into());
        place_thunder_in_space(&mut storm, &generate_brief(1, 0, 0, 4), None);
        assert_eq!(storm.tracks[0].dsp_chain.as_ref().unwrap().sleep_safe_thunder, None);
    }

    #[test]
    fn micro_pitch_follows_project_and_channel() {
        let make = |seed, channel: &str| {
            let mut tracks = vec![track("trk_rain_base", TrackRole::BaseAmbience), track("trk_wind", TrackRole::SecondaryTexture)];
            for t in &mut tracks {
                t.segments = vec![serde_json::from_value(serde_json::json!({
                    "segment_id": "s", "source_clip_id": "c", "source_start_sec": 0.0, "source_end_sec": 60.0,
                    "timeline_start_sec": 0.0, "timeline_end_sec": 600.0, "remix_mode": "Texture_Weave", "crossfade_ms": 4000,
                    "slack_variation_pct": 50.0
                })).unwrap()];
            }
            apply_micro_pitch(&mut tracks, seed, channel);
            [0, 1].map(|i: usize| tracks[i].segments[0].micro_pitch_cents_range.unwrap()[1] * 0.5)
        };
        let [base, wind] = make(1, "a");
        assert!((base - 8.0).abs() < 1e-9 && (12.0..=25.0).contains(&wind));
        assert_eq!(make(1, "a"), make(1, "a"));
        assert_ne!(make(1, "a")[1], make(2, "a")[1]);
        assert_ne!(make(1, "a")[1], make(1, "b")[1]);
    }

    #[test]
    fn spatial_and_drift_are_applied_per_layer() {
        let brief = generate_brief(77, 0, 0, 4);
        let mut edl = edl_with(vec![
            track("trk_rain_base", TrackRole::BaseAmbience),
            track("trk_heavy_rain_ground", TrackRole::SecondaryTexture),
            track("trk_wind", TrackRole::SecondaryTexture),
            track("trk_nature", TrackRole::SubRoomTone),
        ]);
        let stories = apply_spatial_paths(&mut edl, &brief);
        assert_eq!(stories.len(), brief.spatial_paths.len());
        apply_slow_drift(&mut edl, &brief);
        let seeds: Vec<u64> = edl
            .tracks
            .iter()
            .map(|t| t.dsp_chain.as_ref().unwrap().slow_drift_seed.unwrap())
            .collect();
        assert!(seeds.windows(2).all(|w| w[0] != w[1]), "cada camada tem drift próprio");
    }
}
