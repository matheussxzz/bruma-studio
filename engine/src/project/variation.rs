//! O que uma nova versão precisa mudar em relação às anteriores e o que ela herda da mão da pessoa.
use super::{designer, narrative, ProjectInfo};
use crate::{creative::{self, agent_rng}, edl::{self, AutomationPoint, Edl, RemixMode, Track, TrackRole}, util};
use anyhow::Result;
use rand::{seq::SliceRandom, Rng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

const FILE: &str = "variation.json";
/// A mixagem como saiu do compositor: a diferença até a atual é o trabalho manual.
const COMPOSED: &str = "composed.json";
/// Distância criativa mínima até o original e até cada variação anterior.
pub(super) const MIN_NOVELTY: f64 = 0.5;

/// Um ato da nova versão e de que trecho da história original ele vem.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct Act {
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub from: [f64; 2],
    pub gain_db: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(super) struct Memory {
    /// Gravações-base das outras versões.
    pub bases: Vec<String>,
    pub vectors: Vec<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acts: Option<Vec<Act>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual: Option<Manual>,
}

/// Trabalho manual que passa para a próxima versão.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(super) struct Manual {
    tracks: Vec<Track>,
    /// Faixa e parâmetros de efeito que a pessoa mudou (nulo = desligou).
    effects: Vec<(String, serde_json::Map<String, serde_json::Value>)>,
    /// Nome editado e a posição do ato no vídeo (0..1).
    names: Vec<(f64, String)>,
    /// Efeitos do vídeo inteiro que mudaram.
    master: serde_json::Map<String, serde_json::Value>,
}

pub(super) fn load(bundle: &Path) -> Option<Memory> {
    serde_json::from_slice(&std::fs::read(bundle.join(FILE)).ok()?).ok()
}

pub(super) fn save_composed(bundle: &Path, edl: &Edl) -> Result<()> {
    util::atomic_write(&bundle.join(COMPOSED), &serde_json::to_vec(edl)?)
}

fn read_edl(path: &Path) -> Option<Edl> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Prepara a pasta `bundle` para uma versão nova: lembra as outras versões (`family`), sorteia
/// a sequência de atos e guarda o que a pessoa fez à mão em `source`.
pub(super) fn prepare(bundle: &Path, info: &mut ProjectInfo, source: &Path, family: &[std::path::PathBuf], keep_manual: bool) -> Result<()> {
    let edls: Vec<Edl> = family.iter().filter_map(|path| read_edl(&path.join("edl.json"))).collect();
    let mut memory = Memory {
        bases: edls.iter().flat_map(|edl| &edl.tracks).filter(|t| t.role == TrackRole::BaseAmbience)
            .flat_map(|t| &t.segments).map(|s| s.source_clip_id.clone()).collect::<HashSet<_>>().into_iter().collect(),
        vectors: edls.iter().filter_map(|edl| edl.creative_brief.as_ref()).map(creative::brief_vector).collect(),
        ..Default::default()
    };
    let earlier = load(bundle).unwrap_or_default();
    memory.bases.extend(earlier.bases);
    memory.vectors.extend(earlier.vectors);
    if keep_manual {
        // Projeto anterior à 3.14: a primeira versão salva, sem confundir faixa do compositor com faixa extra.
        let composed = read_edl(&source.join(COMPOSED));
        let old = composed.is_none();
        let baseline = composed.or_else(|| read_edl(&source.join("edl.history/edl_v001.json")));
        memory.manual = baseline.zip(read_edl(&source.join("edl.json"))).map(|(before, now)| manual_work(&before, &now));
        if let Some(manual) = memory.manual.as_mut().filter(|_| old) {
            manual.tracks.retain(|track| !["trk_rain_", "trk_heavy", "trk_fire", "trk_water", "trk_ocean", "trk_nature", "trk_wind", "trk_thunder", "trk_micro", "trk_narr_", "trk_designer_"]
                .iter().any(|own| track.id.starts_with(own)));
        }
    }
    let past: Vec<Vec<String>> = earlier.acts.iter().map(|acts| acts.iter().map(|act| act.name.clone()).collect())
        .chain(edls.iter().map(|edl| edl.chapter_markers.iter().map(|m| bare_name(&m.label)).collect())).collect();
    let mut rng = agent_rng(info.uniqueness_seed, "arco", 0);
    let duration = info.duration_sec as f64;
    let plan = designer::load(bundle)?;
    // Mapa de camadas feito pela IA ou protegido tem horários próprios: ali os atos ficam como estão.
    let pinned = plan.as_ref().is_some_and(|plan| plan.layer_map.is_some()
        || plan.locked_paths.iter().any(|path| path.starts_with("act_names") || path.starts_with("layer_map")));
    let description = info.description.clone().unwrap_or_default();
    if !pinned {
        if narrative::has_acts(&description) {
            if let Some((text, acts)) = narrative::reorder_acts(&description, duration, &past, &mut rng) {
                info.description = Some(text);
                memory.acts = Some(acts);
            }
        } else {
            let sensation = super::normalize_sensation(info.sensation.as_deref().unwrap_or(&info.style_preset));
            memory.acts = Some(draw_arc(&sensation, duration, &past, &mut rng));
        }
    }
    util::atomic_write(&bundle.join(FILE), &serde_json::to_vec_pretty(&memory)?)
}

/// Nome do ato sem o horário que o compositor põe na frente ("1h20 Sono Leve").
fn bare_name(label: &str) -> String {
    let clean = label.trim();
    match clean.split_once(' ') {
        Some((time, name)) if time.starts_with(|c: char| c.is_ascii_digit()) && time.contains('h') => name.to_owned(),
        _ => clean.to_owned(),
    }
}

/// Momentos de um arco: abre, assenta, cresce, chega ao pico e se dissipa.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Beat { Open, Calm, Grow, Peak, Fade }
use Beat::*;

const ARCS: &[&[Beat]] = &[
    &[Open, Calm, Fade],
    &[Open, Grow, Calm, Fade],
    &[Open, Calm, Grow, Fade],
    &[Open, Grow, Peak, Fade],
    &[Open, Calm, Grow, Peak, Fade],
    &[Open, Grow, Peak, Calm, Fade],
    &[Open, Grow, Calm, Grow, Fade],
    &[Open, Peak, Calm, Grow, Calm, Fade],
    &[Open, Grow, Peak, Calm, Peak, Fade],
];

/// Nomes por momento, na ordem de `Beat`.
fn names(sensation: &str, beat: Beat) -> &'static [&'static str] {
    let bank: [&[&str]; 5] = match sensation {
        "tempestade" => [&["Primeiras Nuvens", "Céu Fechando", "Vento na Frente", "Ar Pesado"], &["Trégua Curta", "Olho da Tempestade", "Chuva Parelha"],
            &["Rajada Crescente", "Frente Chegando", "Chuva Engrossando"], &["Coração da Tempestade", "Céu Aberto em Água", "Ápice do Temporal"],
            &["Ecos Distantes", "Última Frente", "Depois do Temporal"]],
        "relaxar" => [&["Chegada", "Primeiro Suspiro", "Luz Baixa"], &["Colo da Chuva", "Descanso Contínuo", "Tempo Parado"],
            &["Chuva Encorpando", "Brisa Dourada", "Ritmo Morno"], &["Abraço da Chuva", "Chuva Inteira", "Aconchego Pleno"], &["Fim de Tarde", "Gotas Soltas", "Silêncio Úmido"]],
        "foco" => [&["Mesa Pronta", "Entrada no Fluxo", "Primeiro Bloco"], &["Fluxo Constante", "Mente Limpa", "Ritmo Estável"],
            &["Ganhando Ritmo", "Foco Fundo", "Segundo Bloco"], &["Imersão Total", "Bloco Principal", "Clareza Plena"], &["Fechamento", "Revisão Calma", "Último Bloco"]],
        "meditar" => [&["Chegar ao Corpo", "Primeira Respiração", "Presença"], &["Silêncio Vivo", "Espaço Aberto", "Quietude"],
            &["Maré Lenta", "Expansão", "Respiração Longa"], &["Presença Plena", "Chuva Inteira", "Centro"], &["Retorno Sereno", "Soltar", "Última Respiração"]],
        "acalmar" => [&["Aterramento", "Pés no Chão", "Primeiro Alívio"], &["Refúgio Estável", "Ombros Soltos", "Respiração Mansa"],
            &["Abraço Sonoro", "Chuva por Perto", "Calor Chegando"], &["Abrigo Inteiro", "Chuva Protetora", "Centro Calmo"], &["Horizonte Sereno", "Tudo Assenta", "Gotas Finais"]],
        _ => [&["Luz Apagada", "Indução ao Sono", "Primeiras Gotas"], &["Sono Leve", "Delta Profundo", "Noite Parada", "Corpo Pesado"],
            &["Chuva Envolvente", "Respiração Noturna", "Noite Adentro"], &["Coração da Noite", "Sono Fundo", "Chuva Cheia"], &["Alvorada Suave", "Últimas Gotas", "Antes do Dia"]],
    };
    bank[beat as usize]
}

/// Sorteia uma sequência de atos (número, ordem e nomes) que nenhuma outra versão usou.
fn draw_arc(sensation: &str, duration: f64, past: &[Vec<String>], rng: &mut ChaCha8Rng) -> Vec<Act> {
    let depth = match sensation { "tempestade" => 1.6, "foco" => 0.3, "dormir_profundo" | "acalmar" => 0.6, _ => 1.0 };
    let last = past.last().map_or(0, Vec::len);
    let mut arcs: Vec<_> = ARCS.iter().filter(|arc| arc.len() != last && duration / arc.len() as f64 >= 60.0).collect();
    if arcs.is_empty() { arcs.push(&ARCS[0]); }
    let mut best = Vec::new();
    for _ in 0..40 {
        let arc = arcs.choose(rng).unwrap();
        let mut used = HashSet::new();
        let mut weights = Vec::new();
        best = arc.iter().enumerate().map(|(index, &beat)| {
            let free: Vec<_> = names(sensation, beat).iter().filter(|name| !used.contains(*name)).collect();
            let name = free.choose(rng).map_or("Chuva", |name| **name);
            used.insert(name);
            let weight = match beat { Open => 0.16, Calm => 0.28, Grow => 0.24, Peak => 0.24, Fade => 0.15 };
            // A indução ao sono é curta e não cresce com o vídeo.
            weights.push(if index == 0 && sensation == "dormir_profundo" { 0.08 } else { weight * rng.gen_range(0.75..=1.3) });
            let level = match beat { Open => -0.4, Calm => -1.0, Grow => 0.4, Peak => 1.0, Fade => -2.0 };
            Act { name: name.to_owned(), start: 0.0, end: 0.0, from: [0.0; 2], gain_db: level * depth + rng.gen_range(-0.3..=0.3) }
        }).collect();
        let total: f64 = weights.iter().sum();
        let mut at = 0.0;
        for (act, weight) in best.iter_mut().zip(&weights) {
            act.start = at;
            at += duration * weight / total;
            act.end = at;
            act.from = [act.start, act.end];
        }
        if let Some(act) = best.last_mut() { act.end = duration; act.from[1] = duration; }
        let fresh = |old: &Vec<String>| best.iter().filter(|act| !old.contains(&act.name)).count() * 2 >= best.len();
        if past.iter().all(fresh) { break; }
    }
    best
}

fn static_effects(track: &Track) -> serde_json::Map<String, serde_json::Value> {
    let mut map = track.dsp_chain.as_ref().and_then(|chain| serde_json::to_value(chain).ok())
        .and_then(|value| value.as_object().cloned()).unwrap_or_default();
    map.retain(|key, _| !key.ends_with("_automation"));
    map
}

const MASTER: [&str; 4] = ["acoustic_bed", "headphone_binaural", "headphone_bs2b", "binaural_sleep"];

fn manual_work(before: &Edl, now: &Edl) -> Manual {
    let old = |id: &str| before.tracks.iter().find(|t| t.id == id);
    let mut work = Manual::default();
    for track in &now.tracks {
        let Some(origin) = old(&track.id) else { work.tracks.push(track.clone()); continue };
        let (was, is) = (static_effects(origin), static_effects(track));
        let changed: serde_json::Map<_, _> = was.keys().chain(is.keys()).filter(|key| was.get(*key) != is.get(*key))
            .map(|key| (key.clone(), is.get(key).cloned().unwrap_or_default())).collect();
        if !changed.is_empty() { work.effects.push((track.id.clone(), changed)); }
    }
    let was: HashSet<&str> = before.chapter_markers.iter().map(|m| m.label.as_str()).collect();
    work.names = now.chapter_markers.iter().filter(|m| !was.contains(m.label.as_str()))
        .map(|m| (m.time_sec / now.total_duration_sec.max(1) as f64, m.label.clone())).collect();
    if let (Ok(was), Ok(is)) = (serde_json::to_value(before), serde_json::to_value(now)) {
        for key in MASTER.iter().filter(|key| was[**key] != is[**key]) {
            work.master.insert((*key).into(), is[*key].clone());
        }
    }
    work
}

impl Manual {
    /// Põe o trabalho manual na mixagem nova. Devolve quantas coisas voltaram.
    pub(super) fn apply(&self, edl: &mut Edl) -> Result<usize> {
        let mut count = 0;
        for (id, patch) in &self.effects {
            let Some(track) = edl.tracks.iter_mut().find(|t| &t.id == id) else { continue };
            let mut chain = serde_json::to_value(track.dsp_chain.clone().unwrap_or_default())?;
            for (key, value) in patch { chain[key] = value.clone(); }
            track.dsp_chain = Some(serde_json::from_value(chain)?);
            count += 1;
        }
        for (at, name) in &self.names {
            let time = at * edl.total_duration_sec as f64;
            if let Some(marker) = edl.chapter_markers.iter_mut().min_by(|a, b| (a.time_sec - time).abs().total_cmp(&(b.time_sec - time).abs())) {
                marker.label.clone_from(name);
                count += 1;
            }
        }
        for track in &self.tracks {
            if edl.tracks.len() < edl::MAX_TRACKS && !edl.tracks.iter().any(|t| t.id == track.id) {
                edl.tracks.push(track.clone());
                count += 1;
            }
        }
        if !self.master.is_empty() {
            let mut whole = serde_json::to_value(&*edl)?;
            for (key, value) in &self.master { whole[key] = value.clone(); }
            *edl = serde_json::from_value(whole)?;
            count += 1;
        }
        Ok(count)
    }
}

/// Horários dos trovões: pelo menos um por ato quando há trovões para isso, o resto conforme o
/// arco (cresce, chega ao pico e se dissipa), com folga entre eles e sorteio dentro de cada vaga.
pub(super) fn thunder_times(count: usize, acts: &[(f64, f64)], total: f64, rng: &mut ChaCha8Rng) -> Vec<f64> {
    let acts: Vec<_> = acts.iter().copied().filter(|(a, b)| b - a >= 30.0).collect();
    if acts.is_empty() || count == 0 { return Vec::new(); }
    let n = acts.len();
    let weight = |i: usize| (acts[i].1 - acts[i].0) * (0.35 + (std::f64::consts::PI * (i as f64 + 0.6) / (n as f64 + 0.3)).sin().max(0.0));
    let mut slots = vec![0usize; n];
    for _ in 0..count {
        // Cada trovão vai para o ato mais carente em relação ao próprio peso; vazios primeiro.
        let next = (0..n).max_by(|&a, &b| {
            let need = |i: usize| if slots[i] == 0 { 1e9 + weight(i) } else { weight(i) / (slots[i] as f64 + 0.5) };
            need(a).total_cmp(&need(b))
        }).unwrap();
        slots[next] += 1;
    }
    let gap = (total / count as f64 * 0.25).clamp(20.0, 300.0);
    let mut times: Vec<f64> = Vec::new();
    for (&(start, end), &k) in acts.iter().zip(&slots) {
        let width = (end - start) / k.max(1) as f64;
        for slot in 0..k {
            let at = start + width * (slot as f64 + rng.gen_range(0.2..=0.75));
            let floor = times.last().map_or(0.0, |last| last + gap.min(width * 0.8));
            times.push(at.max(floor).min(end - 8.0));
        }
    }
    times
}

/// Leva os trovões do compositor aos atos definitivos da timeline.
pub(super) fn spread_thunder(edl: &mut Edl, rng: &mut ChaCha8Rng) {
    let total = edl.total_duration_sec as f64;
    let mut starts: Vec<f64> = edl.chapter_markers.iter().map(|m| m.time_sec).collect();
    if let Some(first) = starts.first_mut() { *first = 0.0; } else { starts.push(0.0); }
    let acts: Vec<_> = starts.iter().enumerate().map(|(i, &at)| (at, starts.get(i + 1).copied().unwrap_or(total - 10.0))).collect();
    let Some(track) = edl.tracks.iter_mut().find(|t| t.id == "trk_thunder") else { return };
    let times = thunder_times(track.segments.len(), &acts, total, rng);
    let mut segments = std::mem::take(&mut track.segments).into_iter();
    let mut busy = 0.0_f64;
    for at in times {
        let Some(mut seg) = segments.next() else { break };
        let at = at.max(busy);
        let length = (seg.source_end_sec - seg.source_start_sec).min(total - 2.0 - at);
        if length < 1.0 { break; }
        let shift = at - seg.timeline_start_sec;
        (seg.timeline_start_sec, seg.timeline_end_sec) = (at, at + length);
        for point in seg.automation_points.iter_mut().flatten() { point.time_sec = (point.time_sec + shift).min(at + length); }
        busy = at + length + 6.0;
        track.segments.push(seg);
    }
}

/// Dá a cada camada contínua uma respiração só dela (fase, tamanho e ritmo), somada ao arco dos
/// atos. É função do tempo do vídeo, então não cria degrau nas emendas.
pub(super) fn individual_curves(edl: &mut Edl) {
    let seed = edl.uniqueness_seed;
    let total = edl.total_duration_sec as f64;
    for track in edl.tracks.iter_mut().filter(|t| t.role != TrackRole::EventDrama) {
        let mut rng = agent_rng(seed, &format!("curva:{}", track.id), 0);
        let base = track.role == TrackRole::BaseAmbience;
        let depth: f64 = if base { rng.gen_range(0.35..=0.7) } else { rng.gen_range(0.9..=1.9) };
        let slow: f64 = (total / rng.gen_range(1.6..=3.6)).min(rng.gen_range(5400.0..=9000.0));
        let fast: f64 = (total / rng.gen_range(4.3..=7.7)).min(rng.gen_range(1500.0..=3300.0));
        let (a, b): (f64, f64) = (rng.gen(), rng.gen());
        let wave = |t: f64| depth * (0.65 * (std::f64::consts::TAU * (t / slow + a)).sin() + 0.35 * (std::f64::consts::TAU * (t / fast + b)).sin());
        for seg in track.segments.iter_mut().filter(|s| !matches!(s.remix_mode, RemixMode::OneShotEvent | RemixMode::Direct)) {
            let (start, end) = (seg.timeline_start_sec, seg.timeline_end_sec);
            let old = seg.automation_points.clone();
            let steps = ((end - start) / (fast / 6.0)).ceil().clamp(1.0, 256.0) as usize;
            let mut times: Vec<f64> = (0..=steps).map(|i| start + (end - start) * i as f64 / steps as f64)
                .chain(old.iter().flatten().map(|p| p.time_sec)).collect();
            times.sort_by(f64::total_cmp);
            times.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            seg.automation_points = Some(times.into_iter().map(|time_sec| AutomationPoint {
                time_sec, gain_db: crate::remix::evaluate_automation_db(old.as_ref(), time_sec) + wave(time_sec), linear: None,
            }).collect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_variations_in_a_row_never_repeat_the_arc() {
        for sensation in ["dormir_profundo", "tempestade", "foco", "relaxar", "acalmar", "meditar"] {
            let mut past: Vec<Vec<String>> = vec![super::super::build_sensation_profile(sensation, "").act_labels];
            for seed in 1..4 {
                let acts = draw_arc(sensation, 36000.0, &past, &mut agent_rng(seed, "arco", 0));
                let names: Vec<String> = acts.iter().map(|a| a.name.clone()).collect();
                assert!(!past.contains(&names) && names.len() != past.last().unwrap().len(), "{sensation}: {names:?}");
                assert!(acts[0].start == 0.0 && acts.last().unwrap().end == 36000.0 && acts.windows(2).all(|w| w[0].end == w[1].start && w[0].end - w[0].start > 60.0));
                past.push(names);
            }
        }
    }

    #[test]
    fn thunder_reaches_every_act_with_room_between() {
        let acts = [(0.0, 150.0), (150.0, 300.0), (300.0, 550.0), (550.0, 720.0), (720.0, 900.0)];
        for seed in 0..60 {
            for count in [5, 6, 9] {
                let times = thunder_times(count, &acts, 900.0, &mut agent_rng(seed, "t", 0));
                assert_eq!(times.len(), count);
                assert!(acts.iter().all(|(a, b)| times.iter().any(|t| t >= a && t < b)), "{times:?}");
                assert!(times.windows(2).all(|w| w[1] - w[0] >= 8.0), "{times:?}");
            }
        }
    }

    #[test]
    fn layers_follow_the_arc_without_sharing_a_curve() {
        let mut edl = crate::uniqueness::tests::make_edl("p", "clip_a", 0.0, 100.0);
        let mut one = edl.tracks[0].segments[0].clone();
        (one.timeline_start_sec, one.timeline_end_sec, one.remix_mode) = (0.0, 18000.0, RemixMode::TextureWeave);
        one.automation_points = Some(vec![AutomationPoint { time_sec: 0.0, gain_db: -6.0, linear: None }, AutomationPoint { time_sec: 18000.0, gain_db: 0.0, linear: None }]);
        let mut two = one.clone();
        (two.timeline_start_sec, two.timeline_end_sec) = (18000.0, 36000.0);
        two.automation_points = Some(vec![AutomationPoint { time_sec: 18000.0, gain_db: 0.0, linear: None }, AutomationPoint { time_sec: 36000.0, gain_db: -6.0, linear: None }]);
        edl.tracks[0].segments = vec![one, two];
        edl.tracks[0].role = TrackRole::SecondaryTexture;
        for id in ["b", "c"] { let mut t = edl.tracks[0].clone(); t.id = id.into(); edl.tracks.push(t); }
        individual_curves(&mut edl);
        let at = |t: usize, time: f64| { let seg = edl.tracks[t].segments.iter().find(|s| s.timeline_end_sec >= time).unwrap();
            crate::remix::evaluate_automation_db(seg.automation_points.as_ref(), time) };
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let gap = (0..36).map(|i| (at(a, i as f64 * 1000.0) - at(b, i as f64 * 1000.0)).abs()).fold(0.0, f64::max);
            assert!(gap > 0.5 && gap < 4.0, "{gap}");
        }
        for track in &edl.tracks {
            let edge = |i: usize, last: bool| { let p = track.segments[i].automation_points.as_ref().unwrap(); if last { p[p.len() - 1].gain_db } else { p[0].gain_db } };
            assert!((edge(0, true) - edge(1, false)).abs() < 1e-9, "sem degrau na emenda");
        }
        assert!((0..3).all(|t| at(t, 18000.0) > at(t, 10.0)), "todas seguem o arco");
    }

    #[test]
    fn manual_work_survives_a_new_version() {
        let before = crate::uniqueness::tests::make_edl("p", "clip_a", 0.0, 100.0);
        let mut now = before.clone();
        now.tracks[0].dsp_chain = Some(edl::DspChain { reverb_mix: Some(0.33), ..Default::default() });
        now.tracks.push(crate::uniqueness::tests::make_track("trk_user_drops", TrackRole::SecondaryTexture, "gotas", 0.0, 30.0));
        now.chapter_markers.push(edl::ChapterMarker { time_sec: 18000.0, label: "Meu ato".into(), highlight_audition: true });
        now.headphone_binaural = Some(true);
        let mut next = crate::uniqueness::tests::make_edl("q", "clip_b", 0.0, 100.0);
        next.tracks[0].dsp_chain = Some(edl::DspChain { reverb_mix: Some(0.1), tape_warmth_pct: Some(5.0), ..Default::default() });
        next.chapter_markers = [0.0, 17000.0].map(|time_sec| edl::ChapterMarker { time_sec, label: "Novo".into(), highlight_audition: true }).into();
        assert_eq!(manual_work(&before, &now).apply(&mut next).unwrap(), 4);
        let chain = next.tracks[0].dsp_chain.as_ref().unwrap();
        assert_eq!((chain.reverb_mix, chain.tape_warmth_pct), (Some(0.33), Some(5.0)));
        assert_eq!((next.tracks.len(), next.chapter_markers[1].label.as_str(), next.headphone_binaural), (2, "Meu ato", Some(true)));
        assert_eq!(manual_work(&before, &before).apply(&mut next).unwrap(), 0);
    }
}
