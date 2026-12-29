//! Compilador determinístico de Remixagem & Fatiamento sem repetição mecânica.
//! Converte macro-segmentos (`0..60s -> 0h..4h`) em `ResolvedSlice` determinísticos com
//! permutação tabu, ruído rosa Voss-McCartney 1/f aperiódico, micro-variações e curvas `equal_power`.

use crate::edl::{AutomationPoint, CrossfadeCurve, Edl, RemixMode, Segment};
use crate::util;
use rand::prelude::*;
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Debug)]
pub struct ResolvedSlice {
    pub source_clip_id: String,
    pub source_offset_sec: f64,
    pub timeline_start_sec: f64,
    pub timeline_end_sec: f64,
    pub fade_in_sec: f64,
    pub fade_out_sec: f64,
    pub curve: CrossfadeCurve,
    pub gain_linear: f32,
    pub pitch_ratio: f32,
}

#[derive(Clone, Debug)]
struct SubChunk {
    offset_sec: f64,
    len_sec: f64,
}

/// Gerador determinístico de ruído rosa 1/f (algoritmo Voss-McCartney de 6 oitavas)
/// para modulação orgânica aperiódica em escalas lentas de 3 a 15 minutos.
#[derive(Clone, Debug)]
pub struct Voss1fNoise {
    rng: ChaCha8Rng,
    octaves: [f64; 6],
    step: u64,
    sum: f64,
}

impl Voss1fNoise {
    pub fn new(seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x564F_5353_3146_0006);
        let mut octaves = [0.0f64; 6];
        let mut sum = 0.0f64;
        for o in &mut octaves {
            let v = rng.gen_range(-1.0..=1.0);
            *o = v;
            sum += v;
        }
        Self {
            rng,
            octaves,
            step: 0,
            sum,
        }
    }

    /// Avança 1 passo discreto e retorna amostra 1/f normalizada em `[-1.0, 1.0]`.
    pub fn next_sample(&mut self) -> f64 {
        self.step = self.step.wrapping_add(1);
        let tz = self.step.trailing_zeros() as usize;
        if tz < self.octaves.len() {
            let old = self.octaves[tz];
            let fresh = self.rng.gen_range(-1.0..=1.0);
            self.octaves[tz] = fresh;
            self.sum += fresh - old;
        }
        let white = self.rng.gen_range(-1.0..=1.0);
        ((self.sum + white) / (self.octaves.len() as f64 + 1.0)).clamp(-1.0, 1.0)
    }
}

pub fn compile_segment(edl: &Edl, seg: &Segment) -> Vec<ResolvedSlice> {
    let tl_dur = (seg.timeline_end_sec - seg.timeline_start_sec).max(0.0);
    let src_dur = (seg.source_end_sec - seg.source_start_sec).max(0.0);
    if tl_dur <= 0.001 || src_dur <= 0.001 {
        return Vec::new();
    }
    if seg.remix_mode == RemixMode::Direct {
        let length = src_dur.min(tl_dur);
        let edge = 0.008_f64.min(length * 0.25);
        return vec![ResolvedSlice {
            source_clip_id: seg.source_clip_id.clone(),
            source_offset_sec: seg.source_start_sec,
            timeline_start_sec: seg.timeline_start_sec,
            timeline_end_sec: seg.timeline_start_sec + length,
            fade_in_sec: edge,
            fade_out_sec: edge,
            curve: CrossfadeCurve::SCurve,
            gain_linear: 1.0,
            pitch_ratio: 1.0,
        }];
    }

    let curve = seg
        .crossfade_curve
        .clone()
        .unwrap_or(CrossfadeCurve::EqualPower);
    let fade_in_macro = 0.008_f64.min(tl_dur * 0.25);

    if seg.remix_mode == RemixMode::OneShotEvent {
        let play_dur = src_dur.min(tl_dur);
        let fade = (seg.crossfade_ms as f64 / 1000.0).min(play_dur * 0.3);
        return vec![ResolvedSlice {
            source_clip_id: seg.source_clip_id.clone(),
            source_offset_sec: seg.source_start_sec,
            timeline_start_sec: seg.timeline_start_sec,
            timeline_end_sec: seg.timeline_start_sec + play_dur,
            fade_in_sec: fade.max(0.05),
            fade_out_sec: fade.max(0.15),
            curve,
            gain_linear: 1.0,
            pitch_ratio: 1.0,
        }];
    }

    // Divide a janela fonte `[source_start_sec, source_end_sec]` em macro-fatias orgânicas
    let seed = edl.uniqueness_seed
        ^ seg.segment_seed.unwrap_or(1)
        ^ util::hash_str(&seg.segment_id);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    if seg.remix_mode == RemixMode::TextureWeave {
        return weave(seg, seed, &mut rng);
    }

    let default_range = if src_dur >= 45.0 {
        [22.0_f64.min(src_dur * 0.8), 65.0_f64.min(src_dur)]
    } else {
        [5.0, 12.0]
    };
    let [min_sub_raw, max_sub_raw] = seg.sub_slice_range_sec.unwrap_or(default_range);
    let min_sub = min_sub_raw.clamp(2.5, (src_dur * 0.8).max(2.5));
    let mut max_sub = max_sub_raw.clamp(min_sub + 0.5, src_dur.max(min_sub + 0.5));
    // Garante pelo menos 2-3 janelas sobrepostas quando a fonte comporta múltiplos cortes
    if src_dur >= 45.0 && max_sub > src_dur * 0.65 {
        max_sub = (src_dur * 0.65).max((min_sub + 2.0).min(src_dur));
    }
    let detail_cycle = seg.remix_mode == RemixMode::AuditionSeamlessRemix
        && seg.sub_slice_range_sec == Some([20.0, 30.0]) && src_dur >= 60.0;
    let mut chunks: Vec<SubChunk> = Vec::new();
    let mut cur = seg.source_start_sec;
    if detail_cycle {
        let count = if src_dur >= 80.0 { 4 } else { 3 };
        let mut room = src_dur.min(30.0 * count as f64);
        for i in 0..count {
            let max_len = (room - (count - i - 1) as f64 * 20.0).clamp(20.0, 30.0);
            let len = rng.gen_range(20.0..=max_len);
            chunks.push(SubChunk { offset_sec: cur, len_sec: len });
            cur += len;
            room -= len;
        }
        chunks.shuffle(&mut rng);
    }
    while seg.remix_mode != RemixMode::SourceLoop && !detail_cycle && cur < seg.source_end_sec - 1.5 {
        let rem = seg.source_end_sec - cur;
        if rem < min_sub && !chunks.is_empty() {
            let tail_len = rng.gen_range(min_sub..=max_sub.min(src_dur));
            let tail_off = (seg.source_end_sec - tail_len).max(seg.source_start_sec);
            let prev_off = chunks.last().map(|c: &SubChunk| c.offset_sec).unwrap_or(-999.0);
            if (tail_off - prev_off).abs() > 2.0 {
                chunks.push(SubChunk {
                    offset_sec: tail_off,
                    len_sec: (seg.source_end_sec - tail_off).clamp(min_sub.min(src_dur), max_sub),
                });
            } else if let Some(last) = chunks.last_mut() {
                last.len_sec = (seg.source_end_sec - last.offset_sec).min(max_sub.max(last.len_sec));
            }
            break;
        }
        let len = if rem <= max_sub {
            rem
        } else {
            rng.gen_range(min_sub..=max_sub)
        };
        chunks.push(SubChunk {
            offset_sec: cur,
            len_sec: len,
        });
        if cur + len >= seg.source_end_sec - 0.5 {
            break;
        }
        // Avança com leve sobreposição de catálogo para gerar opções de costura variadas
        cur += (len * rng.gen_range(0.72..=0.96)).max(2.0);
    }
    if chunks.len() == 1 && src_dur >= 16.0 {
        let split_len = (src_dur * 0.62).max(8.0).min(src_dur - 2.0);
        let alt_off = seg.source_start_sec + (src_dur - split_len).max(2.0);
        if (alt_off - chunks[0].offset_sec).abs() > 1.0 {
            chunks[0].len_sec = split_len;
            chunks.push(SubChunk {
                offset_sec: alt_off,
                len_sec: (seg.source_end_sec - alt_off).max(4.0),
            });
        }
    }
    if chunks.is_empty() {
        chunks.push(SubChunk {
            offset_sec: seg.source_start_sec,
            len_sec: src_dur,
        });
    }

    let shortest_chunk = chunks.iter().map(|ch| ch.len_sec).fold(f64::INFINITY, f64::min);
    let xfade_sec = (seg.crossfade_ms as f64 / 1000.0).clamp(3.0, 6.0).min(shortest_chunk * 0.4);
    let repeat_xfade = if detail_cycle {
        (xfade_sec + 1.0).clamp(4.0, 6.0)
    } else {
        xfade_sec
    };
    let slack = seg.slack_variation_pct.unwrap_or(65.0) / 100.0;
    let [g_min_raw, g_max_raw] = seg.micro_gain_db_range.unwrap_or([-0.8, 0.8]);
    let (g_min, g_max) = if g_min_raw <= g_max_raw {
        (g_min_raw, g_max_raw)
    } else {
        (g_max_raw, g_min_raw)
    };
    let pitch_range = seg
        .micro_pitch_cents_range
        .filter(|&[a, b]| a.abs() > 0.01 || b.abs() > 0.01);

    let mut voss = Voss1fNoise::new(seed);
    let mut voss_prev = voss.next_sample();
    let mut voss_next = voss.next_sample();
    let mut voss_step = 0usize;
    let voss_step_sec = 90.0f64; // 6 oitavas cobrem ~3..96 min com foco em 3..15 min

    let mut out = Vec::new();
    let mut t = seg.timeline_start_sec;
    let mut last_idx = usize::MAX;
    let mut prev_last_idx = usize::MAX;
    let mut first = true;
    let mut cycle_index = 0;
    let mut previous_overlap = 0.0;

    while t < seg.timeline_end_sec - 1.0e-6 {
        let mut idx = if detail_cycle { cycle_index } else { rng.gen_range(0..chunks.len()) };
        if !detail_cycle && chunks.len() > 2 {
            for _ in 0..8 {
                if idx != last_idx && idx != prev_last_idx {
                    break;
                }
                idx = rng.gen_range(0..chunks.len());
            }
        } else if chunks.len() == 2 && idx == last_idx {
            idx = 1 - last_idx;
        }
        prev_last_idx = last_idx;
        last_idx = idx;

        let ch = &chunks[idx];
        let tl_end = (t + ch.len_sec).min(seg.timeline_end_sec);
        cycle_index = (cycle_index + 1) % chunks.len();
        let next_overlap = if detail_cycle && cycle_index == 0 { repeat_xfade } else { xfade_sec };

        let micro_gain_db = if slack > 0.01 {
            rng.gen_range(g_min..=g_max) * slack
        } else {
            0.0
        };

        // Pitch estritamente neutro (1.0) por padrão para zero artefatos de reamostragem
        let pitch_ratio = if let Some([p_min_raw, p_max_raw]) = pitch_range {
            let (p_min, p_max) = if p_min_raw <= p_max_raw {
                (p_min_raw, p_max_raw)
            } else {
                (p_max_raw, p_min_raw)
            };
            let micro_cents = if slack > 0.01 {
                rng.gen_range(p_min..=p_max) * slack
            } else {
                0.0
            };
            if micro_cents.abs() > 1e-6 {
                2f64.powf(micro_cents / 1200.0) as f32
            } else {
                1.0f32
            }
        } else {
            1.0f32
        };

        // Modulação aperiódica Voss-McCartney 1/f (substitui senos/cossenos periódicos)
        let voss_db = if seg.perlin_intensity_mod.unwrap_or(true) {
            let rel_t = (t - seg.timeline_start_sec).max(0.0);
            let pos = rel_t / voss_step_sec;
            let step_idx = pos.floor() as usize;
            while voss_step < step_idx {
                voss_prev = voss_next;
                voss_next = voss.next_sample();
                voss_step += 1;
            }
            let frac = pos - step_idx as f64;
            let smooth = 0.5 * (1.0 - (frac * std::f64::consts::PI).cos());
            let val = voss_prev + (voss_next - voss_prev) * smooth;
            val * 0.85
        } else {
            0.0
        };

        let gain_linear = util::db_to_lin(micro_gain_db + voss_db) as f32;

        let fi = if first { fade_in_macro } else { previous_overlap };
        let is_end = tl_end >= seg.timeline_end_sec - 1.0e-6;
        let fo = if is_end {
            0.008_f64.min((tl_end - t) * 0.25)
        } else {
            next_overlap
        };

        out.push(ResolvedSlice {
            source_clip_id: seg.source_clip_id.clone(),
            source_offset_sec: ch.offset_sec,
            timeline_start_sec: t,
            timeline_end_sec: tl_end,
            fade_in_sec: if first { fi.min((tl_end - t) * 0.45) } else { fi },
            fade_out_sec: fo.min((tl_end - t) * 0.45),
            curve: CrossfadeCurve::EqualPower,
            gain_linear,
            pitch_ratio,
        });

        first = false;
        previous_overlap = next_overlap;
        let advance = (tl_end - t) - next_overlap;
        if advance <= 0.01 || is_end {
            break;
        }
        t += advance;
    }

    out
}

/// Remontagem (`TextureWeave`): a camada é tecida com pedaços curtos sorteados de toda a
/// gravação (fora das pontas, onde costuma haver fade), cada um de um lugar diferente dos
/// últimos usados, com crossfade de potência constante, micro-variação de ganho e a
/// ondulação lenta 1/f. Não há ciclo: horas de chuva a partir de uma gravação de 20-40 s,
/// sem o "loop" que o ouvido aprende.
fn weave(seg: &Segment, seed: u64, rng: &mut ChaCha8Rng) -> Vec<ResolvedSlice> {
    let raw = (seg.source_end_sec - seg.source_start_sec).max(0.0);
    let edge = if raw >= 20.0 { (raw * 0.04).clamp(0.5, 2.0) } else { 0.0 };
    let (lo, hi) = (seg.source_start_sec + edge, seg.source_end_sec - edge);
    let span = hi - lo;
    let [want_min, want_max] = seg.sub_slice_range_sec.unwrap_or(if span < 90.0 {
        [2.5, (span * 0.22).clamp(4.0, 8.0)]
    } else {
        [6.0, (span * 0.12).clamp(10.0, 24.0)]
    });
    let max_len = want_max.min(span * 0.5).max(1.5);
    let min_len = want_min.min(max_len * 0.7).max(1.0);
    let xfade = (min_len * 0.45).clamp(0.6, 2.5);
    let slack = seg.slack_variation_pct.unwrap_or(65.0) / 100.0;
    let [g_min, g_max] = seg.micro_gain_db_range.unwrap_or([-0.8, 0.8]);
    let (g_min, g_max) = (g_min.min(g_max), g_min.max(g_max));
    // Sem faixa gravada no segmento a afinação é neutra: projetos antigos soam iguais. Os novos
    // recebem a faixa na composição (`studio::apply_micro_pitch`).
    let cents = seg.micro_pitch_cents_range
        .filter(|&[a, b]| a.abs() > 0.01 || b.abs() > 0.01)
        .map(|[a, b]| (a.min(b), a.max(b)));
    let memory = ((span / max_len) as usize / 2).clamp(1, 8);
    // Preserve the specified window, including 00:00–00:20 at the file boundary.
    let home = seg.home_window_sec
        .filter(|[a,b]|b-a>=19.999 && *a>=seg.source_start_sec && *b<=seg.source_end_sec+0.001);
    let xfade=home.map_or(xfade,|[a,b]|xfade.min((b-a)*0.16)).min(min_len*0.45);
    let mut recent: std::collections::VecDeque<f64> = std::collections::VecDeque::with_capacity(memory);
    let mut voss = Voss1fNoise::new(seed);
    let (mut voss_prev, mut voss_next, mut voss_step) = (voss.next_sample(), voss.next_sample(), 0usize);

    let mut out = Vec::new();
    let mut t = seg.timeline_start_sec;
    let mut first = true;
    while t < seg.timeline_end_sec - 1.0e-6 {
        let mut len = rng.gen_range(min_len..=max_len.max(min_len + 0.01));
        let cents = cents.map_or(0.0, |(a, b)| if b > a { rng.gen_range(a..=b) * slack } else { a });
        let ratio = 2f64.powf(cents / 1200.0);
        let (from, to) = match home {
            Some([a, b]) => {
                // Pedaço no máximo 40% da casa, para caberem pontos de partida variados.
                len = len.min((b - a) * 0.4).max(1.0);
                (a, b)
            }
            _ => (lo, hi),
        };
        let room = (to - len * ratio * 1.01).max(from);
        // Sorteia o ponto de partida longe dos últimos usados (o melhor de 16 tentativas).
        let mut offset = from;
        let mut best = f64::NEG_INFINITY;
        for _ in 0..16 {
            let candidate = if room > from { rng.gen_range(from..room) } else { from };
            let distance = recent.iter().map(|prev| (candidate - prev).abs()).fold(f64::INFINITY, f64::min);
            if distance > best {
                best = distance;
                offset = candidate;
            }
            if distance >= len * 0.8 {
                break;
            }
        }
        if recent.len() == memory {
            recent.pop_front();
        }
        recent.push_back(offset);

        let rel_t = (t - seg.timeline_start_sec).max(0.0);
        let pos = rel_t / 90.0;
        while voss_step < pos.floor() as usize {
            voss_prev = voss_next;
            voss_next = voss.next_sample();
            voss_step += 1;
        }
        let frac = pos - pos.floor();
        let voss_db = if seg.perlin_intensity_mod.unwrap_or(true) {
            (voss_prev + (voss_next - voss_prev) * 0.5 * (1.0 - (frac * std::f64::consts::PI).cos())) * 0.85
        } else {
            0.0
        };
        let gain_db = if slack > 0.01 && g_max > g_min { rng.gen_range(g_min..=g_max) * slack } else { 0.0 } + voss_db;

        let tl_end = (t + len).min(seg.timeline_end_sec);
        let is_end = tl_end >= seg.timeline_end_sec - 1.0e-6;
        out.push(ResolvedSlice {
            source_clip_id: seg.source_clip_id.clone(),
            source_offset_sec: offset,
            timeline_start_sec: t,
            timeline_end_sec: tl_end,
            fade_in_sec: if first { 0.008_f64.min((tl_end - t) * 0.25) } else { xfade.min(tl_end-t) },
            fade_out_sec: if is_end { 0.008_f64.min((tl_end - t) * 0.25) } else { xfade.min((tl_end - t) * 0.45) },
            curve: CrossfadeCurve::EqualPower,
            gain_linear: util::db_to_lin(gain_db) as f32,
            pitch_ratio: ratio as f32,
        });
        first = false;
        if is_end {
            break;
        }
        t = tl_end - xfade;
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentJoin {
    pub start: f64,
    pub end: f64,
    pub curve: CrossfadeCurve,
}

impl SegmentJoin {
    pub fn gain(self, time_sec: f64, entering: bool) -> f32 {
        fade_gain(
            &self.curve,
            (time_sec - self.start) / (self.end - self.start),
            entering,
        )
    }
}

/// Returns the intersection for clips moved on the timeline. Old continuous edits
/// with touching edges get the same overlap as a newly composed project.
pub(crate) fn playback_end(clip: &Segment) -> f64 {
    if matches!(clip.remix_mode, RemixMode::OneShotEvent | RemixMode::Direct) {
        let offset = clip.playback_trim.as_ref().map_or(0.0, |trim| trim.offset_sec);
        clip.timeline_end_sec.min(clip.timeline_start_sec + (clip.source_end_sec - clip.source_start_sec - offset).max(0.0))
    } else {
        clip.timeline_end_sec
    }
}

pub(crate) fn consecutive_trim(a: &Segment, b: &Segment) -> bool {
    a.playback_trim.as_ref().zip(b.playback_trim.as_ref()).is_some_and(|(left, right)| {
        a.source_clip_id == b.source_clip_id && left.origin_id == right.origin_id
            && (a.timeline_end_sec - b.timeline_start_sec).abs() < 1e-6
            && (left.offset_sec + a.timeline_end_sec - a.timeline_start_sec - right.offset_sec).abs() < 1e-6
    })
}

pub(crate) fn segment_join(a: &Segment, b: &Segment) -> Option<SegmentJoin> {
    if consecutive_trim(a, b) { return None; }
    let start = b.timeline_start_sec;
    let end = playback_end(a).min(playback_end(b));
    // Clips de ambiente antigos já trazem a sobreposição curta gravada na timeline.
    let requested = b.transition_in_crossfade_ms.unwrap_or(b.crossfade_ms) as f64 / 1000.0;
    let left_span = a.timeline_end_sec - a.timeline_start_sec;
    let right_span = b.timeline_end_sec - start;
    let edit = b.edit.as_ref();
    let curve = edit.and_then(|edit| edit.join_curve).unwrap_or(CrossfadeCurve::EqualPower);
    if let Some(seconds) = edit.and_then(|edit| edit.join_sec).filter(|_| end - start >= -0.001) {
        // Som pontual acaba onde a gravação acaba; camada contínua pode seguir por baixo da próxima.
        let reach = if matches!(a.remix_mode, RemixMode::OneShotEvent | RemixMode::Direct) { end - start }
            else { (end - start).max(left_span.min(right_span) * 0.5) };
        let length = seconds.min(reach);
        if length > 0.01 { return Some(SegmentJoin { start, end: start + length, curve }); }
    }
    let long_loops = matches!(a.remix_mode, RemixMode::SourceLoop | RemixMode::TextureWeave)
        && matches!(b.remix_mode, RemixMode::SourceLoop | RemixMode::TextureWeave)
        && left_span.min(right_span) >= 1800.0;
    if long_loops && playback_end(b) > playback_end(a) && end - start >= -0.001 && end - start <= 6.001 {
        let overlap = (if (180.0..=900.0).contains(&requested){requested}else{requested.clamp(900.0,1800.0)}).min(right_span * 0.5).min(left_span * 0.5);
        return Some(SegmentJoin { start, end: start + overlap, curve });
    }
    if end - start > 1e-6 {
        return Some(SegmentJoin { start, end, curve });
    }
    if matches!(a.remix_mode, RemixMode::Direct | RemixMode::OneShotEvent)
        || matches!(b.remix_mode, RemixMode::Direct | RemixMode::OneShotEvent)
        || (start - a.timeline_end_sec).abs() > 0.001
    {
        return None;
    }
    let overlap = requested.clamp(3.0, 6.0).min(
        (a.timeline_end_sec - a.timeline_start_sec).min(b.timeline_end_sec - start) * 0.4,
    );
    (overlap > 0.01).then_some(SegmentJoin { start, end: start + overlap, curve })
}
pub fn fade_gain(curve: &CrossfadeCurve, alpha: f64, is_fade_in: bool) -> f32 {
    let a = alpha.clamp(0.0, 1.0);
    let t = if is_fade_in { a } else { 1.0 - a };
    let val = match curve {
        CrossfadeCurve::EqualPower => (t * std::f64::consts::FRAC_PI_2).sin(),
        CrossfadeCurve::Linear => t,
        CrossfadeCurve::SCurve => t * t * (3.0 - 2.0 * t),
        CrossfadeCurve::Logarithmic => (1.0 + 9.0 * t).log10(),
    };
    val as f32
}

/// Ganho das rampas que a pessoa desenhou nas bordas do clipe.
pub(crate) fn edit_gain(clip: &Segment, time: f64) -> f64 {
    let Some(edit) = &clip.edit else { return 1.0 };
    let ramp = |elapsed: f64, length: Option<f64>, bend: Option<f64>| length.filter(|n| *n > 0.0)
        .map_or(1.0, |n| (elapsed / n).clamp(0.0, 1.0).powf(4f64.powf(bend.unwrap_or(0.0))));
    ramp(time - clip.timeline_start_sec, edit.fade_in_sec, edit.fade_in_curve)
        * ramp(clip.timeline_end_sec - time, edit.fade_out_sec, edit.fade_out_curve)
}

/// Quanto do caminho entre dois pontos já passou (0..1): cosseno suave ou reta.
pub(crate) fn curve_position(t: f64, from: f64, to: f64, linear: Option<bool>) -> f64 {
    let u = ((t - from) / (to - from).max(1e-6)).clamp(0.0, 1.0);
    if linear == Some(true) { u } else { 0.5 * (1.0 - (u * std::f64::consts::PI).cos()) }
}

pub fn evaluate_automation_db(points: Option<&Vec<AutomationPoint>>, t_sec: f64) -> f64 {
    let Some(pts) = points else {
        return 0.0;
    };
    if pts.is_empty() {
        return 0.0;
    }
    if t_sec <= pts[0].time_sec {
        return pts[0].gain_db;
    }
    let first = pts.partition_point(|p| p.time_sec < t_sec).saturating_sub(1);
    if let Some(w) = pts[first..].get(..2) {
        if t_sec >= w[0].time_sec && t_sec <= w[1].time_sec {
            return w[0].gain_db + (w[1].gain_db - w[0].gain_db) * curve_position(t_sec, w[0].time_sec, w[1].time_sec, w[0].linear);
        }
    }
    pts.last().map(|p| p.gain_db).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::{ColorToken, Track, TrackRole};

    #[test]
    fn equal_power_preserves_sum_energy() {
        let a = 0.5f64;
        let gi = fade_gain(&CrossfadeCurve::EqualPower, a, true) as f64;
        let go = fade_gain(&CrossfadeCurve::EqualPower, a, false) as f64;
        assert!((gi * gi + go * go - 1.0).abs() < 1e-5);
    }

    #[test]
    fn manual_joins_fades_and_straight_envelopes() {
        let point = |time_sec, gain_db, linear| AutomationPoint { time_sec, gain_db, linear };
        let curve = vec![point(0.0, 0.0, Some(true)), point(10.0, -10.0, None), point(20.0, 0.0, None)];
        assert!((evaluate_automation_db(Some(&curve), 2.0) + 2.0).abs() < 1e-9, "reta");
        assert!((evaluate_automation_db(Some(&curve), 12.0) + 9.045).abs() < 0.01, "suave como antes");

        let mut a = crate::uniqueness::tests::make_edl("p", "clip_a", 0.0, 60.0).tracks[0].segments[0].clone();
        (a.timeline_start_sec, a.timeline_end_sec, a.remix_mode) = (0.0, 100.0, RemixMode::SourceLoop);
        let mut b = a.clone();
        (b.timeline_start_sec, b.timeline_end_sec) = (100.0, 200.0);
        let auto = segment_join(&a, &b).unwrap();
        assert!(auto.end - auto.start <= 6.0 && auto.curve == CrossfadeCurve::EqualPower);
        b.edit = Some(crate::edl::ClipEdit { join_sec: Some(20.0), join_curve: Some(CrossfadeCurve::Logarithmic),
            fade_out_sec: Some(10.0), fade_out_curve: Some(1.0), ..Default::default() });
        let join = segment_join(&a, &b).unwrap();
        assert_eq!((join.end - join.start, join.curve), (20.0, CrossfadeCurve::Logarithmic));
        assert_eq!((edit_gain(&b, 150.0), edit_gain(&b, 200.0)), (1.0, 0.0));
        assert!((edit_gain(&b, 195.0) - 0.0625).abs() < 1e-9, "curvatura 1 = quarta potência");
    }

    #[test]
    fn voss_1f_is_deterministic_and_aperiodic() {
        let mut a = Voss1fNoise::new(12345);
        let mut b = Voss1fNoise::new(12345);
        let mut c = Voss1fNoise::new(99999);

        let seq_a: Vec<f64> = (0..256).map(|_| a.next_sample()).collect();
        let seq_b: Vec<f64> = (0..256).map(|_| b.next_sample()).collect();
        let seq_c: Vec<f64> = (0..256).map(|_| c.next_sample()).collect();

        assert_eq!(seq_a, seq_b, "Voss1fNoise deve ser 100% determinístico para mesma seed");
        assert_ne!(seq_a, seq_c, "Seeds distintas devem gerar curvas distintas");
        assert!(seq_a.iter().all(|v| (-1.0..=1.0).contains(v)));

        let mean = seq_a.iter().sum::<f64>() / seq_a.len() as f64;
        let var = seq_a.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / seq_a.len() as f64;
        assert!(var > 0.01, "Voss1fNoise deve variar organicamente (var={})", var);

        // Garante que nenhum lag entre 8 e 80 passos produz repetição periódica exata
        for lag in 8..80 {
            let n = seq_a.len() - lag;
            let cov: f64 = (0..n).map(|i| (seq_a[i] - mean) * (seq_a[i + lag] - mean)).sum::<f64>() / n as f64;
            let corr = cov / var.max(1e-9);
            assert!(corr < 0.92, "Correlação periódica detectada no lag {}: {}", lag, corr);
        }
    }

    #[test]
    fn compile_segment_defaults_to_unity_pitch_and_long_slices() {
        let edl = Edl {
            schema_version: "1.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            sensation: None,
            uniqueness_seed: 777,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            tracks: vec![Track {
                id: "trk".into(),
                name: "Chuva".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: 0.0,
                pan: 0.0,
                mute: None,
                solo: None, meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: "seg_long".into(),
                    source_clip_id: "clip_0123456789abcdef".into(),
                    source_start_sec: 0.0,
                    source_end_sec: 180.0,
                    timeline_start_sec: 0.0,
                    timeline_end_sec: 3600.0,
                    remix_mode: RemixMode::AuditionSeamlessRemix,
                    sub_slice_range_sec: None,
                    crossfade_ms: 1500,
                    transition_in_crossfade_ms: Some(2500),
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: Some(12),
                    segment_seed: Some(11),
                    slack_variation_pct: Some(60.0),
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: Some(true),
                    automation_points: None,
                }],
            }],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };
        let slices = compile_segment(&edl, &edl.tracks[0].segments[0]);
        assert!(slices.len() >= 40, "esperado >= 40 macro-fatias em 1h, veio {}", slices.len());
        for (i, sl) in slices.iter().enumerate() {
            assert!((sl.pitch_ratio - 1.0).abs() < 1e-6, "pitch_ratio não neutro na fatia {}: {}", i, sl.pitch_ratio);
            if i + 1 < slices.len() {
                let dur = sl.timeline_end_sec - sl.timeline_start_sec;
                assert!(
                    (22.0..=65.05).contains(&dur),
                    "macro-fatia {} fora de [22, 65]s: {:.2}s",
                    i,
                    dur
                );
            }
        }
        for w in slices.windows(2) {
            assert!((w[0].source_offset_sec - w[1].source_offset_sec).abs() > 0.01);
        }
    }

    #[test]
    fn remix_fills_10h_without_consecutive_duplicate_offsets() {
        let edl = Edl {
            schema_version: "1.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            sensation: None,
            uniqueness_seed: 777,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            tracks: vec![Track {
                id: "trk".into(),
                name: "Chuva".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: 0.0,
                pan: 0.0,
                mute: None,
                solo: None, meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: "seg1".into(),
                    source_clip_id: "clip_0123456789abcdef".into(),
                    source_start_sec: 0.0,
                    source_end_sec: 30.0,
                    timeline_start_sec: 0.0,
                    timeline_end_sec: 14400.0,
                    remix_mode: RemixMode::AuditionSeamlessRemix,
                    sub_slice_range_sec: Some([5.0, 10.0]),
                    crossfade_ms: 320,
                    transition_in_crossfade_ms: None,
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: Some(12),
                    segment_seed: Some(11),
                    slack_variation_pct: Some(70.0),
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: Some(true),
                    automation_points: None,
                }],
            }],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };
        let slices = compile_segment(&edl, &edl.tracks[0].segments[0]);
        assert!(slices.len() > 1000);
        for w in slices.windows(2) {
            assert!((w[0].source_offset_sec - w[1].source_offset_sec).abs() > 0.01);
        }
    }

    #[test]
    fn texture_weave_draws_all_pieces_from_the_home_window() {
        let seg = Segment {
            edit: None, home_window_sec: Some([60.0, 100.0]), stereo_width: Some(0.9),
            playback_trim: None, segment_id: "s".into(), source_clip_id: "c".into(),
            source_start_sec: 0.0, source_end_sec: 180.0, timeline_start_sec: 0.0, timeline_end_sec: 3600.0,
            remix_mode: RemixMode::TextureWeave, sub_slice_range_sec: None, crossfade_ms: 4000,
            transition_in_crossfade_ms: None, crossfade_curve: None, zero_crossing_snap_ms: None,
            segment_seed: Some(7), slack_variation_pct: Some(60.0), micro_pitch_cents_range: None,
            micro_gain_db_range: None, perlin_intensity_mod: Some(true), automation_points: None,
        };
        let mut slices = weave(&seg, 7, &mut ChaCha8Rng::seed_from_u64(7));
        let map:Vec<_>=(0..90).map(|i|crate::analysis::SectionStat{start:2.*i as f64,end:2.*(i+1) as f64,
            level_db:if (39..41).contains(&i){-90.}else{-24.},bright_db:-10.,activity:0.}).collect();
        steady_bed(&seg,&mut slices,&map);
        assert!(slices.iter().all(|s|s.source_offset_sec>=82. || s.source_offset_sec+(s.timeline_end_sec-s.timeline_start_sec)*s.pitch_ratio as f64<=78.001));
        let inside = slices.iter().filter(|s| s.source_offset_sec >= 60.0 && s.source_offset_sec < 100.0).count();
        let share = inside as f64 / slices.len() as f64;
        assert_eq!(share,1.);
        assert!(slices.iter().all(|s|s.source_offset_sec+(s.timeline_end_sec-s.timeline_start_sec)*s.pitch_ratio as f64<=100.001));
    }

    #[test]
    fn weave_avoids_cutting_on_transients_and_level_jumps() {
        let seg: Segment = serde_json::from_value(serde_json::json!({
            "segment_id": "s", "source_clip_id": "c", "source_start_sec": 0.0, "source_end_sec": 240.0,
            "timeline_start_sec": 0.0, "timeline_end_sec": 7200.0, "remix_mode": "Texture_Weave", "crossfade_ms": 4000,
            "sub_slice_range_sec": [8.0, 16.0], "segment_seed": 5
        })).unwrap();
        // A cada 40 s: um trecho 5 dB mais alto e, 20 s depois, um estalo que não muda o nível médio.
        let map: Vec<_> = (0..120).map(|i| crate::analysis::SectionStat { start: 2.0 * i as f64, end: 2.0 * (i + 1) as f64,
            level_db: if i % 20 == 5 { -19.0 } else { -24.0 }, bright_db: -10.0,
            activity: if i % 20 == 15 { 0.1 } else { 0.0 } }).collect();
        let bad = |slices: &[ResolvedSlice]| slices.iter().filter(|s| {
            let end = s.source_offset_sec + (s.timeline_end_sec - s.timeline_start_sec) * s.pitch_ratio as f64;
            [(s.source_offset_sec, s.source_offset_sec + s.fade_in_sec), (end - s.fade_out_sec, end)].iter().any(|&(a, b)|
                map.iter().any(|m| m.end > a && m.start < b && (m.level_db > -20.0 || m.activity > 0.0)))
        }).count();
        let mut slices = weave(&seg, 5, &mut ChaCha8Rng::seed_from_u64(5));
        let before = bad(&slices);
        steady_bed(&seg, &mut slices, &map);
        assert!(before * 10 > slices.len(), "o teste precisa de cortes ruins: {before} de {}", slices.len());
        assert_eq!(bad(&slices), 0, "de {} pedaços; antes eram {before}", slices.len());
        assert!(slices.windows(2).all(|w| (w[0].source_offset_sec - w[1].source_offset_sec).abs() > 0.99));
    }

    #[test]
    fn texture_weave_turns_37s_into_10h_without_repeating_a_sequence() {
        let mut edl: Edl = serde_json::from_value(serde_json::json!({
            "schema_version": "1.0.0", "project_id": "550e8400-e29b-41d4-a716-446655440042",
            "uniqueness_seed": 4242, "total_duration_sec": 36000, "sample_rate": 48000,
            "target_lufs": -17.0, "true_peak_max_dbtp": -1.0, "tracks": [], "chapter_markers": []
        })).unwrap();
        let seg: Segment = serde_json::from_value(serde_json::json!({
            "segment_id": "seg_poca", "source_clip_id": "clip_0c337c4f7467f001",
            "source_start_sec": 0.0, "source_end_sec": 37.6, "timeline_start_sec": 0.0,
            "timeline_end_sec": 36000.0, "remix_mode": "Texture_Weave", "crossfade_ms": 4000, "segment_seed": 9
        })).unwrap();
        edl.uniqueness_seed = 4242;
        let slices = compile_segment(&edl, &seg);
        assert!(slices.len() > 5000, "poucos pedaços: {}", slices.len());
        // Cobre a timeline inteira, com sobreposição (crossfade) e sem buraco.
        assert_eq!(slices[0].timeline_start_sec, 0.0);
        assert!((slices.last().unwrap().timeline_end_sec - 36000.0).abs() < 1e-6);
        for pair in slices.windows(2) {
            assert!(pair[1].timeline_start_sec < pair[0].timeline_end_sec, "buraco entre pedaços");
            assert!((pair[0].timeline_end_sec - pair[1].timeline_start_sec - pair[1].fade_in_sec).abs() < 1e-6
                || pair[1].timeline_end_sec >= 36000.0 - 1e-6, "crossfade desalinhado");
            // Pedaços vizinhos vêm de pontos diferentes da gravação.
            assert!((pair[0].source_offset_sec - pair[1].source_offset_sec).abs() > 1.0);
        }
        for slice in &slices {
            let used = (slice.timeline_end_sec - slice.timeline_start_sec) * slice.pitch_ratio as f64;
            // Fora das pontas da gravação (fades da própria gravação) e dentro dela.
            assert!(slice.source_offset_sec >= 0.75 && slice.source_offset_sec + used <= 37.6 - 0.75 + 1e-6);
            assert_eq!(slice.pitch_ratio, 1.0, "afinação deve ser neutra por padrão");
        }
        // Sequências de 3 pedaços (com décimo de segundo de tolerância) quase nunca voltam
        // nas 10 horas: não há ciclo para o ouvido aprender.
        let keys: Vec<i64> = slices.iter().map(|s| (s.source_offset_sec * 10.0).round() as i64).collect();
        let mut seen = std::collections::HashSet::new();
        let repeats = keys.windows(3).filter(|triple| !seen.insert(triple.to_vec())).count();
        assert!(repeats * 1000 <= keys.len(), "{repeats} sequências repetidas em {}", keys.len());
        // Mesma gravação em outro vídeo (outra semente): outra costura.
        edl.uniqueness_seed = 777;
        let other = compile_segment(&edl, &seg);
        assert_ne!(other[1].source_offset_sec, slices[1].source_offset_sec);
    }
}

// Check the source envelope before artistic automation, so requested rests stay intact.
pub(crate) fn steady_bed(seg:&Segment, slices:&mut [ResolvedSlice],map:&[crate::analysis::SectionStat]){
    let [lo,hi]=seg.home_window_sec.unwrap_or([seg.source_start_sec,seg.source_end_sec]);
    let mut levels:Vec<f64>=map.iter().filter(|b|b.start>=lo && b.end<=hi && b.level_db.is_finite() && b.level_db > -65.).map(|b|b.level_db).collect();
    if levels.len()<2{return}
    levels.sort_by(f64::total_cmp);
    let target=levels[levels.len()/2];
    let floor=(target-12.).max(-52.);
    let mut runs:Vec<(f64,f64)>=Vec::new();
    for b in map.iter().filter(|b|b.end>lo && b.start<hi){
        if b.level_db<floor || !b.level_db.is_finite(){continue}
        let (a,z)=(b.start.max(lo),b.end.min(hi));
        if let Some(prev)=runs.last_mut().filter(|p|p.1>=a){prev.1=z}else{runs.push((a,z))}
    }
    let blocks=|a:f64,b:f64|{
        let i=map.partition_point(|p|p.end<=a);
        let j=map.partition_point(|p|p.start<b);
        &map[i..j.max(i)]
    };
    let mut previous=f64::NEG_INFINITY;
    for (n,s) in slices.iter_mut().enumerate(){
        let len=(s.timeline_end_sec-s.timeline_start_sec)*s.pitch_ratio as f64;
        let score=|a:f64|{
            let part=blocks(a,a+len);
            if part.is_empty(){return (f64::INFINITY,target)}
            let avg=part.iter().map(|p|p.level_db).sum::<f64>()/part.len() as f64;
            if part.iter().any(|p|p.level_db<floor || !p.level_db.is_finite()){return (1e6,target)}
            let worst=part.iter().map(|p|(p.level_db-target).abs()).fold(0.,f64::max);
            // Perto demais do pedaço anterior soaria como eco na emenda.
            let echo=if (a-previous).abs()<1. {4.} else {0.};
            (worst+(avg-target).abs()+echo+rough_edge(blocks(a-1.,a+s.fade_in_sec+1.))
                +rough_edge(blocks(a+len-s.fade_out_sec-1.,a+len+1.)),avg)
        };
        let mut best=score(s.source_offset_sec);
        if best.0>1.5 && hi-lo>len {
            for k in 0..32 {
                let a=lo+(hi-lo-len)*(((n*37+k*61)%257) as f64/257.);
                let test=score(a);
                if test.0<best.0 {best=test;s.source_offset_sec=a;}
                if best.0<=1.5 {break}
            }
        }
        if best.0>=1e6{
            if let Some((a,z))=runs.iter().filter(|(a,z)|z-a>=len).max_by(|x,y|(x.1-x.0).total_cmp(&(y.1-y.0))){
                s.source_offset_sec=a+(z-a-len)*(((n*97)%251) as f64/251.);
                best=score(s.source_offset_sec);
            }
        }
        let correction=(target-best.1).clamp(-4.,4.);
        s.gain_linear*=util::db_to_lin(correction) as f32;
        previous=s.source_offset_sec;
    }
}

/// Quanto evitar um corte neste ponto da gravação: salto de nível acima de 3 dB entre trechos
/// vizinhos, ou um ataque isolado (estalo, trovão, buzina) no meio de um trecho calmo.
fn rough_edge(blocks:&[crate::analysis::SectionStat])->f64{
    let jumps:f64=blocks.windows(2).map(|w|(w[1].level_db-w[0].level_db).abs())
        .filter(|jump|*jump>3.).map(|jump|jump-1.).sum();
    let transient=blocks.iter().any(|b|b.activity>0. && b.activity<=0.5);
    jumps+if transient {2.} else {0.}
}

