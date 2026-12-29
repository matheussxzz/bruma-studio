//! Sessão do Adobe Audition (.sesx) a partir da timeline (6.11.40).
//! Cada camada vira uma faixa do Audition; cada trecho com som vira um clipe que aponta
//! para um WAV da camada (só os trechos com som, sem silêncio, para não gastar disco).
//! Estrutura copiada de sessões salvas pelo Audition 27 (sesx version 1.9).

use crate::edl::{Edl, Track};
use crate::mixer::ChunkedMixer;
use crate::render::{estimate_calibration_gain, ExportProgress, WavRf64Writer};
use crate::util;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Trechos com som de uma camada: início e fim de cada clipe, unindo os que se tocam.
pub fn sounding_regions(track: &Track, total: f64) -> Vec<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = track.segments.iter()
        .map(|seg| {
            let end = if matches!(seg.remix_mode, crate::edl::RemixMode::Direct | crate::edl::RemixMode::OneShotEvent) {
                seg.timeline_end_sec.min(seg.timeline_start_sec + (seg.source_end_sec - seg.source_start_sec
                    - seg.playback_trim.as_ref().map_or(0.0, |t| t.offset_sec)).max(0.0))
            } else { seg.timeline_end_sec };
            (seg.timeline_start_sec.max(0.0), end.min(total))
        })
        .filter(|(a, b)| b - a > 0.001)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in spans {
        match out.last_mut() {
            Some(last) if a <= last.1 + 0.001 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn safe_name(text: &str) -> String {
    let cleaned: String = text.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    cleaned.trim().trim_end_matches('.').chars().take(60).collect()
}

fn guid() -> String { uuid::Uuid::new_v4().to_string() }

fn track_components(prefix: &str, volume: f64, mute: bool, pan: f64) -> String {
    format!(r#"          <component componentGuid="{}" componentID="Audition.Fader" id="{prefix}Fader" name="volume" powered="true">
            <parameter index="0" name="volume" parameterValue="{volume}"/>
            <parameter index="1" name="static gain" parameterValue="1"/>
          </component>
          <component componentGuid="{}" componentID="Audition.Mute" id="{prefix}Mute" name="Mute" powered="true">
            <parameter index="0" parameterValue="0"/>
            <parameter index="1" name="mute" parameterValue="{}"/>
          </component>
          <component componentGuid="{}" componentID="Audition.StereoPanner" id="{prefix}Pan" name="StereoPanner" powered="true">
            <parameter index="0" name="Deslocar" parameterValue="{pan}"/>
          </component>
"#, guid(), guid(), u8::from(mute), guid())
}

/// Monta o XML da sessão. `clips[i]` = (início, fim, posição no WAV) em amostras da camada i.
pub fn session_xml(edl: &Edl, files: &[(usize, PathBuf)], clips: &[Vec<(u64, u64, u64)>]) -> String {
    let sr = u64::from(edl.sample_rate);
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<!DOCTYPE sesx>\n<sesx version=\"1.9\">\n\n");
    xml.push_str(&format!("  <session appBuild=\"27.0.0.67\" appVersion=\"27.0\" audioChannelType=\"stereo\" bitDepth=\"32\" duration=\"{}\" sampleRate=\"{}\">\n    <tracks>\n",
        edl.total_duration_sec * sr, edl.sample_rate));
    let mut clip_id = 0u64;
    for (i, track) in edl.tracks.iter().enumerate() {
        let file = files.iter().position(|(t, _)| *t == i);
        xml.push_str(&format!("      <audioTrack automationLaneOpenState=\"false\" id=\"{}\" index=\"{}\" select=\"false\" visible=\"true\">\n        <trackParameters trackHeight=\"134\" trackHue=\"{}\" trackMinimized=\"false\">\n          <name>{}</name>\n        </trackParameters>\n",
            10001 + i, i + 1, (i * 67 + 160) % 360, esc(&format!("{} - {}", i + 1, track.name))));
        xml.push_str(&format!("        <trackAudioParameters audioChannelType=\"stereo\" automationMode=\"1\" monitoring=\"false\" recordArmed=\"false\" solo=\"{}\" soloSafe=\"false\">\n          <trackOutput outputID=\"10000\" type=\"trackID\"/>\n          <trackInput inputID=\"1\"/>\n",
            track.solo.unwrap_or(false)));
        xml.push_str(&track_components("track", util::db_to_lin(track.gain_db), track.mute.unwrap_or(false), (track.pan * 100.0).clamp(-100.0, 100.0)));
        xml.push_str("        </trackAudioParameters>\n        <editParameter parameterIndex=\"0\" slotIndex=\"4294967280\"/>\n");
        if let Some(file) = file {
            for &(start, end, source) in &clips[i] {
                xml.push_str(&format!("        <audioClip clipAutoCrossfade=\"true\" crossFadeHeadClipID=\"-1\" crossFadeTailClipID=\"-1\" endPoint=\"{end}\" fileID=\"{file}\" hue=\"-1\" id=\"{clip_id}\" lockedInTime=\"false\" looped=\"false\" name=\"{}\" offline=\"false\" select=\"false\" sourceInPoint=\"{source}\" sourceOutPoint=\"{}\" startPoint=\"{start}\" zOrder=\"{clip_id}\">\n",
                    esc(&track.name), source + (end - start)));
                xml.push_str(&track_components("clip", 1.0, false, 0.0).replace("id=\"clipFader\"", "id=\"clipGain\""));
                xml.push_str("          <channelMap>\n            <channel index=\"0\" sourceIndex=\"0\"/>\n            <channel index=\"1\" sourceIndex=\"1\"/>\n          </channelMap>\n        </audioClip>\n");
                clip_id += 1;
            }
        }
        xml.push_str("      </audioTrack>\n");
    }
    xml.push_str(&format!("      <masterTrack automationLaneOpenState=\"false\" id=\"10000\" index=\"{}\" select=\"false\" visible=\"true\">\n        <trackParameters trackHeight=\"134\" trackHue=\"-1\" trackMinimized=\"false\">\n          <name>Mixagem</name>\n        </trackParameters>\n        <trackAudioParameters audioChannelType=\"stereo\" automationMode=\"1\" monitoring=\"false\" recordArmed=\"false\" solo=\"false\" soloSafe=\"true\">\n          <trackOutput outputID=\"1\" type=\"hardwareOutput\"/>\n          <trackInput inputID=\"-1\"/>\n",
        edl.tracks.len() + 1));
    xml.push_str(&track_components("track", 1.0, false, 0.0));
    xml.push_str("        </trackAudioParameters>\n      </masterTrack>\n    </tracks>\n");
    xml.push_str("    <sessionState ctiPosition=\"0\" smpteStart=\"0\">\n      <selectionState selectionDuration=\"0\" selectionStart=\"0\"/>\n      <timeFormatState beatsPerBar=\"0\" beatsPerMinute=\"0\" customFrameRate=\"0\" linkToDefaultTimeSettings=\"false\" noteLength=\"0\" subdivisions=\"0\" timeCodeDropFrame=\"false\" timeCodeFrameRate=\"0\" timeCodeNTSC=\"false\" timeFormat=\"timeFormatDecimal\"/>\n      <mixingOptionState defaultPanModeLogarithmic=\"false\" panPower=\"-3\" playOverlappingClips=\"false\"/>\n    </sessionState>\n  </session>\n\n  <files>\n");
    for (id, (_, path)) in files.iter().enumerate() {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        xml.push_str(&format!("    <file absolutePath=\"{}\" id=\"{id}\" mediaHandler=\"AmioWav\" relativePath=\"Audio/{}\"/>\n",
            esc(&path.to_string_lossy()), esc(&name)));
    }
    xml.push_str("  </files>\n\n</sesx>\n");
    xml
}

/// Grava a sessão: `<saida>/<nome>.sesx` + `<saida>/Audio/NN - camada.wav` (24 bits).
pub fn export_sesx<F: Fn(ExportProgress)>(
    edl: &Edl, title: &str, db_path: &Path, roots: &[String], out_file: &Path,
    cancel: &AtomicBool, on_progress: F,
) -> Result<PathBuf> {
    let dir = out_file.parent().map(Path::to_path_buf).unwrap_or_default();
    crate::security::check_output_dir(&dir, roots)?;
    let audio_dir = dir.join("Audio");
    std::fs::create_dir_all(&audio_dir)?;
    let total = edl.total_duration_sec as f64;
    let sr = f64::from(edl.sample_rate);
    let regions: Vec<Vec<(f64, f64)>> = edl.tracks.iter().map(|t| sounding_regions(t, total)).collect();
    let seconds: f64 = regions.iter().flatten().map(|(a, b)| b - a).sum();
    let need = (seconds * sr * 6.0 * 1.05) as u64 + 64 * 1024 * 1024;
    let free = fs2::available_space(&dir).unwrap_or(0);
    if free < need {
        bail!("espaço livre insuficiente em {}: disponível {:.1} GB, exigido {:.1} GB", dir.display(), free as f64 / 1e9, need as f64 / 1e9);
    }

    on_progress(ExportProgress { stage: "calibrating".into(), percent: 1.0, speed_x: 0.0, eta_sec: 0.0,
        message: "Calibrando o volume da mixagem…".into() });
    let mut full = ChunkedMixer::new(edl, db_path, roots, None)?.for_offline_render();
    let cal_gain = estimate_calibration_gain(edl, &mut full)?;
    drop(full);

    // Uma camada por núcleo: cada uma tem seu próprio mixer e seu WAV (6.11.41).
    let t0 = std::time::Instant::now();
    let done_ms = std::sync::atomic::AtomicU64::new(0);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let finished = std::sync::atomic::AtomicUsize::new(0);
    let work: Vec<usize> = (0..edl.tracks.len()).filter(|&i| !regions[i].is_empty()).collect();
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let workers = work.len().min(cores.saturating_sub(2).clamp(1, 8));
    let results = std::sync::Mutex::new(Vec::<(usize, PathBuf, Vec<(u64, u64, u64)>)>::new());
    let failure = std::sync::Mutex::new(None::<anyhow::Error>);
    let render_track = |i: usize| -> Result<()> {
        let track = &edl.tracks[i];
        // A camada sozinha, antes do fader e do pan (eles vão para a faixa do Audition).
        let mut stem = edl.clone().without_sleep_layers();
        let mut solo = track.clone();
        solo.gain_db = 0.0; solo.pan = 0.0; solo.mute = Some(false); solo.solo = Some(false);
        stem.tracks = vec![solo];
        let mut mixer = ChunkedMixer::new(&stem, db_path, roots, None)?.for_offline_render();
        let path = audio_dir.join(format!("{:02} - {}.wav", i + 1, safe_name(&track.name)));
        let mut wav = WavRf64Writer::create(&path, edl.sample_rate, 24, edl.uniqueness_seed ^ i as u64)?;
        let mut cursor = 0u64;
        let mut clips = Vec::new();
        for &(a, b) in &regions[i] {
            let start = (a * sr).round() as u64;
            let end = (b * sr).round() as u64;
            let mut at = a;
            let mut written = 0u64;
            while written < end - start {
                if cancel.load(Ordering::Relaxed) { bail!("exportação cancelada pelo usuário"); }
                let win = (b - at).min(2.0);
                let mut frames = mixer.render_window(&stem, at, win, cal_gain)?;
                frames.truncate((end - start - written) as usize);
                if frames.is_empty() { break; }
                wav.write_frames(&frames)?;
                written += frames.len() as u64;
                at += win;
                done_ms.fetch_add((win * 1000.0) as u64, Ordering::Relaxed);
            }
            clips.push((start, start + written, cursor));
            cursor += written;
        }
        wav.finalize()?;
        results.lock().unwrap().push((i, path, clips));
        Ok(())
    };
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&i) = work.get(k) else { break };
                    if let Err(err) = render_track(i) {
                        cancel.store(true, Ordering::Relaxed);
                        failure.lock().unwrap().get_or_insert(err);
                        break;
                    }
                    finished.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        // Esta thread só informa o progresso somado das camadas.
        while finished.load(Ordering::Relaxed) < work.len() && failure.lock().unwrap().is_none() && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let done = done_ms.load(Ordering::Relaxed) as f64 / 1000.0;
            let speed = done / t0.elapsed().as_secs_f64().max(0.01);
            on_progress(ExportProgress { stage: "dual-sink".into(), percent: (done / seconds * 96.0).clamp(1.0, 96.0),
                speed_x: (speed * 10.0).round() / 10.0, eta_sec: ((seconds - done) / speed.max(0.1)).round(),
                message: format!("{} de {} camadas prontas ({} ao mesmo tempo) · falta ~{}", finished.load(Ordering::Relaxed), work.len(), workers,
                    util::fmt_hms((seconds - done) / speed.max(0.1))) });
        }
    });
    if let Some(err) = failure.into_inner().unwrap() { return Err(err); }
    if cancel.load(Ordering::Relaxed) { bail!("exportação cancelada pelo usuário"); }
    let mut done_tracks = results.into_inner().unwrap();
    done_tracks.sort_by_key(|item| item.0);
    let mut clips: Vec<Vec<(u64, u64, u64)>> = vec![Vec::new(); edl.tracks.len()];
    let mut files = Vec::new();
    for (i, path, track_clips) in done_tracks { clips[i] = track_clips; files.push((i, path)); }
    let xml = session_xml(edl, &files, &clips);
    let _ = title;
    std::fs::write(out_file, xml)?;
    on_progress(ExportProgress { stage: "done".into(), percent: 100.0, speed_x: 0.0, eta_sec: 0.0,
        message: format!("Sessão do Audition salva: {}", out_file.display()) });
    Ok(out_file.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_join_overlaps_and_xml_points_at_each_track_file() {
        let mut edl = crate::edl::tests::sample_edl();
        let track = &mut edl.tracks[0];
        let mut b = track.segments[0].clone();
        b.segment_id = "seg_b".into();
        b.timeline_start_sec = track.segments[0].timeline_end_sec - 5.0;
        b.timeline_end_sec = b.timeline_start_sec + 60.0;
        track.segments.push(b.clone());
        let regions = sounding_regions(&edl.tracks[0], edl.total_duration_sec as f64);
        assert_eq!(regions.len(), 1, "clipes sobrepostos viram um trecho só");
        let xml = session_xml(&edl, &[(0, PathBuf::from("C:/x/Audio/01 - a.wav"))], &[vec![(0, 480, 0)]]);
        assert!(xml.contains("<sesx version=\"1.9\">") && xml.contains("fileID=\"0\"") && xml.contains("relativePath=\"Audio/01 - a.wav\""));
        assert_eq!(xml.matches("<audioClip ").count(), 1);
    }
}

#[cfg(test)]
mod real_project {
    /// Gera um .sesx de 60 s a partir de um projeto real: SESX_EDL, SESX_DB, SESX_ROOT, SESX_OUT.
    #[test]
    #[ignore]
    fn exports_a_real_project_minute() {
        let var = |k: &str| std::env::var(k).unwrap();
        let mut edl: crate::edl::Edl = serde_json::from_str(&std::fs::read_to_string(var("SESX_EDL")).unwrap()).unwrap();
        edl.total_duration_sec = 60;
        for t in &mut edl.tracks {
            t.segments.retain(|s| s.timeline_start_sec < 59.0);
            for s in &mut t.segments { if s.timeline_end_sec > 60.0 { s.timeline_end_sec = 60.0; } }
        }
        let out = std::path::PathBuf::from(var("SESX_OUT"));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        super::export_sesx(&edl, "teste", std::path::Path::new(&var("SESX_DB")), &[var("SESX_ROOT")], &out, &cancel, |p| eprintln!("{}", p.message)).unwrap();
    }
}
