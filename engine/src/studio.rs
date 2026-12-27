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
            .map(|w| PanPoint { time_sec: (w[0] * dur).clamp(0.0, dur), pan: w[1].clamp(-1.0, 1.0) })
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

/// Posiciona cada trovão num lugar próprio (lado + distância), puxado pelo `thunder_side_bias`.
pub fn place_thunder_in_space(edl: &mut Edl, brief: &CreativeBrief) {
    let mut rng = agent_rng(brief.seed, "espacializador_trovoes", brief.variation);
    for trk in &mut edl.tracks {
        if layer_of(trk) != "thunder" {
            continue;
        }
        let mut pans = Vec::new();
        let mut dists = Vec::new();
        for seg in &trk.segments {
            let p = (brief.thunder_side_bias + rng.gen_range(-0.45..=0.45)).clamp(-0.85, 0.85);
            let d = rng.gen_range(0.15..=0.75);
            // Ponto um pouco antes do evento: a posição já está pronta quando o trovão começa.
            let t = (seg.timeline_start_sec - 1.5).max(0.0);
            pans.push(PanPoint { time_sec: t, pan: p });
            pans.push(PanPoint { time_sec: seg.timeline_end_sec, pan: p });
            dists.push(DistancePoint { time_sec: t, distance: d });
            dists.push(DistancePoint { time_sec: seg.timeline_end_sec, distance: d });
        }
        if pans.is_empty() {
            continue;
        }
        dedupe_sorted(&mut pans, |p| p.time_sec);
        dedupe_sorted(&mut dists, |p| p.time_sec);
        let chain = trk.dsp_chain.get_or_insert_with(DspChain::default);
        chain.pan_automation = Some(pans);
        chain.distance_automation = Some(dists);
        chain.spatial_enabled = Some(true);
    }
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
            home_window_sec: None, stereo_width: None,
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
                AutomationPoint { time_sec: t, gain_db: gain },
                AutomationPoint { time_sec: end, gain_db: gain },
            ]),
        });
        let p = rng.gen_range(-0.8..=0.8);
        let d = rng.gen_range(0.1..=0.8);
        let tp = (t - 1.0).max(0.0);
        pans.push(PanPoint { time_sec: tp, pan: p });
        pans.push(PanPoint { time_sec: end, pan: p });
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
        solo: Some(false),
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
    let mut rng = agent_rng(seed, "chat_trovoes", (edl.tracks.len() as u32) * 31 + start as u32);
    let span = end - start;
    let n = count_hint
        .unwrap_or(((span / 1500.0).round() as usize).max(1))
        .clamp(1, 60);
    let avg_gap = span / n as f64;
    let base_idx = edl
        .tracks
        .iter()
        .find(|t| t.id == "trk_thunder")
        .map(|t| t.segments.len())
        .unwrap_or(0);
    let mut segs = Vec::new();
    let mut t = start + rng.gen_range(0.05..0.5) * avg_gap.min(600.0);
    while t < end - 20.0 && segs.len() < n {
        let clip = &pool[rng.gen_range(0..pool.len())];
        let len = clip.duration_sec.min(40.0).max(1.0);
        let e = (t + len).min(dur - 1.0);
        segs.push(Segment {
            home_window_sec: None, stereo_width: None,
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
                AutomationPoint { time_sec: t, gain_db: rng.gen_range(-6.0..=0.0) },
                AutomationPoint { time_sec: e, gain_db: rng.gen_range(-6.0..=0.0) },
            ]),
        });
        t = e + (avg_gap * rng.gen_range(0.5..=1.5)).max(len + 60.0);
    }
    let added = segs.len();
    if let Some(trk) = edl.tracks.iter_mut().find(|t| t.id == "trk_thunder") {
        trk.segments.extend(segs);
        trk.segments.sort_by(|a, b| {
            a.timeline_start_sec
                .partial_cmp(&b.timeline_start_sec)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        trk.mute = Some(false);
    } else {
        if edl.tracks.len() >= 16 {
            anyhow::bail!("o projeto já tem 16 camadas");
        }
        edl.tracks.push(Track {
            id: "trk_thunder".into(),
            name: "Trovões Distantes".into(),
            role: TrackRole::EventDrama,
            color_token: Some(ColorToken::ThunderAmber),
            gain_db: -3.0,
            pan: 0.0,
            mute: Some(false),
            solo: Some(false),
            dsp_chain: Some(DspChain {
                highpass_hz: Some(30.0),
                occlusion_enabled: Some(false),
                ..Default::default()
            }),
            segments: segs,
        });
    }
    // Lado e distância próprios para cada trovão.
    let mut pans: Vec<PanPoint> = Vec::new();
    let mut dists: Vec<DistancePoint> = Vec::new();
    if let Some(trk) = edl.tracks.iter().find(|t| t.id == "trk_thunder") {
        for seg in &trk.segments {
            let p = rng.gen_range(-0.75..=0.75);
            let d = rng.gen_range(0.15..=0.75);
            let tp = (seg.timeline_start_sec - 1.5).max(0.0);
            pans.push(PanPoint { time_sec: tp, pan: p });
            pans.push(PanPoint { time_sec: seg.timeline_end_sec, pan: p });
            dists.push(DistancePoint { time_sec: tp, distance: d });
            dists.push(DistancePoint { time_sec: seg.timeline_end_sec, distance: d });
        }
    }
    dedupe_sorted(&mut pans, |p| p.time_sec);
    dedupe_sorted(&mut dists, |p| p.time_sec);
    if let Some(trk) = edl.tracks.iter_mut().find(|t| t.id == "trk_thunder") {
        let c = trk.dsp_chain.get_or_insert_with(DspChain::default);
        c.pan_automation = Some(pans);
        c.distance_automation = Some(dists);
        c.spatial_enabled = Some(true);
    }
    Ok(format!(
        "{} trovões espalhados entre {} e {}",
        added,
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
) -> Result<LevelingResult> {
    let mut probe_edl = edl.clone();
    probe_edl.master_automation = None;
    probe_edl.bass_mono_hz = None;
    probe_edl.headphone_binaural = None;
    let dur = edl.total_duration_sec as f64;
    let step = if dur > 7200.0 { 900.0 } else { (dur / 8.0).max(60.0) };
    let first = 20.0_f64.min(dur * 0.05);
    let times: Vec<f64> = (0..).map(|n| first + step * n as f64).take_while(|t| *t < dur - 6.0).collect();
    // As janelas não dependem umas das outras: poucos mixers dividem a noite em blocos vizinhos,
    // que usam as mesmas gravações. Quatro limitam a memória dos clipes abertos.
    let (job, cache) = (crate::composition::current(), crate::director_cache::current());
    let measure = |times: &[f64]| -> Result<Vec<(f64, f64, f64)>> {
        let mut mixer = crate::mixer::ChunkedMixer::new(&probe_edl, db_path, roots, cache_dir)?;
        times.iter().map(|&t| {
            let fr = mixer.render_window(&probe_edl, t, 4.0, 1.0)?;
            let q = crate::dsp::evaluate_qa(&fr, probe_edl.sample_rate, probe_edl.true_peak_max_dbtp);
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
        pts.push(AutomationPoint { time_sec: 0.0, gain_db: smooth[0] });
        for (p, g) in probes.iter().zip(smooth.iter()) {
            pts.push(AutomationPoint { time_sec: p.0, gain_db: (*g * 10.0).round() / 10.0 });
        }
        pts.push(AutomationPoint { time_sec: dur, gain_db: *smooth.last().unwrap() });
    }
    let corrected: Vec<(f64, f64)> = probes
        .iter()
        .zip(smooth.iter())
        .filter(|(_, g)| g.abs() > 0.05)
        .map(|(p, g)| (p.0, *g))
        .collect();
    edl.master_automation = if pts.is_empty() { None } else { Some(pts) };

    let min_phase = probes.iter().map(|p| p.2).fold(1.0_f64, f64::min);
    let mut phase_note = String::new();
    if min_phase < 0.2 {
        edl.bass_mono_hz = Some(150.0);
        phase_note = format!(" Fase mínima {:+.2}: graves abaixo de 150 Hz em mono, para não sumir em celular e caixa mono.", min_phase);
    }
    let summary = if corrected.is_empty() {
        format!(
            "Volume estável ao longo do vídeo (mediana {:.1} LUFS, {} medidas); nada a nivelar.{}",
            median,
            probes.len(),
            phase_note
        )
    } else {
        let first = corrected.first().map(|c| c.0).unwrap_or(0.0);
        let last = corrected.last().map(|c| c.0).unwrap_or(0.0);
        format!(
            "Nivelei {} de {} trechos entre {} e {} (correção de até {:.1} dB em volta de {:.1} LUFS).{}",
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
            solo: None,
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
            headphone_binaural: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
            tracks,
            chapter_markers: vec![],
        }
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
