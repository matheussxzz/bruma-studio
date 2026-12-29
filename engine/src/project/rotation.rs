//! Revezamento apenas na composição inicial. Todos os tempos são da timeline original.
use crate::edl::{AutomationPoint, Edl, PlaybackTrim, RemixMode, Segment, TrackRole};
use crate::remix::evaluate_automation_db;

const TARGET: usize = 6;
type Window = (f64, f64);
pub(super) struct Stats {
    pub rotated: usize,
    pub peak: usize,
}

fn append(v: &mut Vec<Window>, a: f64, b: f64) {
    if b <= a {
        return;
    }
    if let Some(last) = v.last_mut().filter(|x| x.1 >= a) {
        last.1 = last.1.max(b)
    } else {
        v.push((a, b))
    }
}

// Conta faixas, não segmentos sobrepostos no crossfade da mesma faixa.
fn spans(segments: &[Segment]) -> Vec<Window> {
    let mut times: Vec<_> = segments
        .iter()
        .map(|s| (s.timeline_start_sec, s.timeline_end_sec))
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![];
    for (a, b) in times {
        append(&mut out, a, b)
    }
    out
}

fn peak(edl: &Edl) -> usize {
    let mut edges = vec![];
    for t in &edl.tracks {
        for (a, b) in spans(&t.segments) {
            edges.extend([(a, 1i32), (b, -1)])
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut active = 0;
    edges
        .iter()
        .map(|(_, d)| {
            active += d;
            active
        })
        .max()
        .unwrap_or(0) as usize
}

fn cut(s: &Segment, a: f64, b: f64, id: String) -> Segment {
    let mut part = s.clone();
    part.segment_id = id;
    part.timeline_start_sec = a;
    part.timeline_end_sec = b;
    let trim = part.playback_trim.get_or_insert_with(|| PlaybackTrim {
        origin_id: s.segment_id.clone(),
        offset_sec: 0.,
        duration_sec: s.timeline_end_sec - s.timeline_start_sec,
    });
    trim.offset_sec += a - s.timeline_start_sec;
    if let Some(points) = &mut part.automation_points {
        let value = |t| AutomationPoint {
            time_sec: t,
            gain_db: evaluate_automation_db(s.automation_points.as_ref(), t), linear: None
        };
        points.retain(|p| p.time_sec > a && p.time_sec < b);
        points.insert(0, value(a));
        points.push(value(b));
    }
    part
}

pub(super) fn arrange(edl: &mut Edl, fixed: &[String]) -> Stats {
    let original = peak(edl);
    if original <= TARGET {
        return Stats {
            rotated: 0,
            peak: original,
        };
    }
    let n = edl.tracks.len();
    let protected: Vec<_> = edl
        .tracks
        .iter()
        .map(|t| {
            matches!(t.role, TrackRole::BaseAmbience | TrackRole::EventDrama)
                || fixed.contains(&t.id)
                || t.segments
                    .iter()
                    .any(|s| matches!(s.remix_mode, RemixMode::Direct | RemixMode::OneShotEvent))
        })
        .collect();
    let mut edges = vec![];
    for (i, t) in edl.tracks.iter().enumerate() {
        for (a, b) in spans(&t.segments) {
            // Um pingo curto pode passar do alvo sem interromper minutos de chuva.
            if protected[i] && b - a < 30. && t.role == TrackRole::EventDrama {
                continue;
            }
            edges.extend([(a, i, true), (b, i, false)]);
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut active = vec![false; n];
    let mut windows = vec![vec![]; n];
    let mut cursor = 0usize;
    for w in edges.windows(2) {
        let (a, i, on) = w[0];
        active[i] = on;
        let b = w[1].0;
        if b <= a {
            continue;
        }
        let locked = (0..n).filter(|&j| active[j] && protected[j]).count();
        let mut flex: Vec<_> = (0..n).filter(|&j| active[j] && !protected[j]).collect();
        // Se todas as vagas estão reservadas, uma vaga extra atende às texturas livres.
        let room = TARGET.saturating_sub(locked).max(1);
        if flex.len() <= room {
            for j in flex {
                append(&mut windows[j], a, b)
            }
            continue;
        }
        // Revezar uma posição por vez evita trocar toda a paisagem de uma vez.
        // Um ciclo completo dá a cada faixa o mesmo tempo dentro desta janela.
        let count = flex.len();
        flex.rotate_left(cursor % count);
        let cycles = ((b - a) / (900. * count as f64)).ceil().max(1.) as usize;
        let steps = cycles * count;
        let point = |k: usize| {
            if k == steps {
                b
            } else {
                a + (b - a) * k as f64 / steps as f64
            }
        };
        for k in 0..steps {
            for j in 0..room {
                append(&mut windows[flex[(k + j) % count]], point(k), point(k + 1))
            }
        }
        cursor += 1;
    }
    let mut rotated = 0;
    for (i, t) in edl.tracks.iter_mut().enumerate() {
        if protected[i] {
            continue;
        }
        let mut next = vec![];
        let mut changed = false;
        for (j, s) in t.segments.iter().enumerate() {
            let mut pieces = vec![];
            for &(lo, hi) in &windows[i] {
                let a = lo.max(s.timeline_start_sec);
                let b = hi.min(s.timeline_end_sec);
                if b > a {
                    pieces.push((a, b))
                }
            }
            // Nunca apagar um trecho narrativo nem criar fragmentos fugazes.
            let whole = pieces.as_slice() == [(s.timeline_start_sec, s.timeline_end_sec)];
            pieces.retain(|(a, b)| b - a >= 30.);
            if whole || pieces.is_empty() {
                next.push(s.clone());
                continue;
            }
            changed = true;
            for (k, (a, b)) in pieces.into_iter().enumerate() {
                next.push(cut(s, a, b, format!("seg_rot_{i}_{j}_{k}")));
            }
        }
        if changed {
            next.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));
            t.segments = next;
            rotated += 1;
        }
    }
    Stats {
        rotated,
        peak: peak(edl),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(count: usize) -> Edl {
        let mut e = crate::edl::tests::sample_edl();
        e.tracks[0].segments[0].timeline_end_sec = 36000.;
        for i in 1..count {
            let mut t = e.tracks[0].clone();
            t.role = TrackRole::SecondaryTexture;
            t.id = format!("trk_narr_{i}");
            t.segments[0].segment_id = format!("seg_narr_{i}");
            t.segments[0].automation_points = Some(vec![
                AutomationPoint {
                    time_sec: 0.,
                    gain_db: -10., linear: None
                },
                AutomationPoint {
                    time_sec: 36000.,
                    gain_db: 0., linear: None
                },
            ]);
            e.tracks.push(t);
        }
        e
    }
    #[test]
    fn ten_hours_fair_and_deterministic() {
        for n in 7..=16 {
            let mut e = scene(n);
            let mut copy = e.clone();
            let pins = vec![e.tracks[1].id.clone()];
            let stats = arrange(&mut e, &pins);
            assert_eq!(stats.peak, 6);
            assert_eq!(stats.rotated, n - 2);
            assert_eq!(
                serde_json::to_vec(&e.tracks[..2]).unwrap(),
                serde_json::to_vec(&copy.tracks[..2]).unwrap()
            );
            arrange(&mut copy, &pins);
            assert_eq!(
                serde_json::to_vec(&e).unwrap(),
                serde_json::to_vec(&copy).unwrap()
            );
            let mut ids = std::collections::HashSet::new();
            for t in &e.tracks[2..] {
                let duration: f64 = t
                    .segments
                    .iter()
                    .map(|s| s.timeline_end_sec - s.timeline_start_sec)
                    .sum();
                assert!((duration - 36000. * 4. / (n - 2) as f64).abs() < 0.001);
                for s in &t.segments {
                    assert!(ids.insert(&s.segment_id));
                    let trim = s.playback_trim.as_ref().unwrap();
                    assert_eq!(trim.offset_sec, s.timeline_start_sec);
                    assert_eq!(trim.duration_sec, 36000.);
                    assert!(
                        (s.automation_points.as_ref().unwrap()[0].gain_db
                            - (-5.
                                - 5. * (std::f64::consts::PI * s.timeline_start_sec / 36000.)
                                    .cos()))
                        .abs()
                            < 0.0001
                    );
                }
            }
            crate::edl::validate_edl(&mut e, None).unwrap();
        }
    }
    #[test]
    fn preserve_mandatory_and_brief_events() {
        let mut e = scene(9);
        e.tracks[8].role = TrackRole::EventDrama;
        e.tracks[8].segments[0].timeline_start_sec = 35994.;
        let before = e.clone();
        let pins: Vec<_> = e.tracks[1..6].iter().map(|t| t.id.clone()).collect();
        let stats = arrange(&mut e, &pins);
        assert_eq!(stats.peak, 8);
        assert_eq!(stats.rotated, 2);
        for i in [0, 1, 2, 3, 4, 5, 8] {
            assert_eq!(
                serde_json::to_vec(&e.tracks[i]).unwrap(),
                serde_json::to_vec(&before.tracks[i]).unwrap()
            )
        }
    }
    #[test]
    fn touching_windows_and_crossfades_do_not_count_twice() {
        let mut e = scene(7);
        e.tracks[1].segments[0].timeline_end_sec = 18000.;
        e.tracks[2].segments[0].timeline_start_sec = 18000.;
        let dup = e.tracks[3].segments[0].clone();
        e.tracks[3].segments.push(dup);
        let stats = arrange(&mut e, &[]);
        assert_eq!((stats.peak, stats.rotated), (6, 0));
    }
    #[test]
    fn rain_runoff_stays_in_story() {
        let mut e = scene(8);
        let s = &mut e.tracks[7].segments[0];
        s.timeline_start_sec = 10800.;
        s.timeline_end_sec = 18000.;
        assert_eq!(arrange(&mut e, &[]).peak, 6);
        assert!(e.tracks[7].segments.len() > 1);
        assert!(e.tracks[7]
            .segments
            .iter()
            .all(|s| s.timeline_start_sec >= 10800. && s.timeline_end_sec <= 18000.));
    }
}
