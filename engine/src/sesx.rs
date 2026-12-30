//! Sessão do Adobe Audition (.sesx) a partir da timeline (6.11.40).
//! Cada camada vira uma faixa do Audition; cada trecho com som vira um clipe que aponta
//! para um WAV da camada (só os trechos com som, sem silêncio, para não gastar disco).
//! Estrutura copiada de sessões salvas pelo Audition 27 (sesx version 1.9).

use crate::edl::{Edl, Track};
use crate::mixer::ChunkedMixer;
use crate::render::{estimate_calibration_gain, resolve_calibration_gain, ExportProgress, WavRf64Writer};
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

/// Um clipe da sessão, em amostras. Fades contados a partir da borda do próprio clipe.
#[derive(Clone, Debug, Default)]
pub struct SessionClip {
    pub file: usize,
    pub start: u64,
    pub end: u64,
    pub source: u64,
    pub volume: f64,
    pub fade_in: u64,
    pub fade_out: u64,
    pub name: String,
}

pub struct SessionTrack {
    pub name: String,
    pub gain_db: f64,
    pub pan: f64,
    pub mute: bool,
    pub solo: bool,
    pub clips: Vec<SessionClip>,
}

/// Monta o XML da sessão. Clipes vizinhos que se sobrepõem saem ligados por crossfade.
pub fn session_xml(sample_rate: u32, total_sec: u64, master: f64, tracks: &[SessionTrack], files: &[PathBuf]) -> String {
    let sr = u64::from(sample_rate);
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<!DOCTYPE sesx>\n<sesx version=\"1.9\">\n\n");
    xml.push_str(&format!("  <session appBuild=\"27.0.0.67\" appVersion=\"27.0\" audioChannelType=\"stereo\" bitDepth=\"32\" duration=\"{}\" sampleRate=\"{}\">\n    <tracks>\n",
        total_sec * sr, sample_rate));
    let mut clip_id = 0i64;
    for (i, track) in tracks.iter().enumerate() {
        xml.push_str(&format!("      <audioTrack automationLaneOpenState=\"false\" id=\"{}\" index=\"{}\" select=\"false\" visible=\"true\">\n        <trackParameters trackHeight=\"134\" trackHue=\"{}\" trackMinimized=\"false\">\n          <name>{}</name>\n        </trackParameters>\n",
            10001 + i, i + 1, (i * 67 + 160) % 360, esc(&track.name)));
        xml.push_str(&format!("        <trackAudioParameters audioChannelType=\"stereo\" automationMode=\"1\" monitoring=\"false\" recordArmed=\"false\" solo=\"{}\" soloSafe=\"false\">\n          <trackOutput outputID=\"10000\" type=\"trackID\"/>\n          <trackInput inputID=\"1\"/>\n",
            track.solo));
        xml.push_str(&track_components("track", util::db_to_lin(track.gain_db), track.mute, (track.pan * 100.0).clamp(-100.0, 100.0)));
        xml.push_str("        </trackAudioParameters>\n        <editParameter parameterIndex=\"0\" slotIndex=\"4294967280\"/>\n");
        for (k, clip) in track.clips.iter().enumerate() {
            let before = k.checked_sub(1).map(|k| track.clips[k].end.saturating_sub(clip.start)).filter(|n| *n > 0);
            let after = track.clips.get(k + 1).map(|next| clip.end.saturating_sub(next.start)).filter(|n| *n > 0);
            let len = clip.end - clip.start;
            let fade_in = before.unwrap_or(clip.fade_in).min(len);
            let fade_out = after.unwrap_or(clip.fade_out).min(len - fade_in);
            let (head, tail) = (before.map_or(-1, |_| clip_id - 1), after.map_or(-1, |_| clip_id + 1));
            xml.push_str(&format!("        <audioClip clipAutoCrossfade=\"true\" crossFadeHeadClipID=\"{head}\" crossFadeTailClipID=\"{tail}\" endPoint=\"{}\" fileID=\"{}\" hue=\"-1\" id=\"{clip_id}\" lockedInTime=\"false\" looped=\"false\" name=\"{}\" offline=\"false\" select=\"false\" sourceInPoint=\"{}\" sourceOutPoint=\"{}\" startPoint=\"{}\" zOrder=\"{clip_id}\">\n",
                clip.end, clip.file, esc(&clip.name), clip.source, clip.source + len, clip.start));
            xml.push_str(&track_components("clip", clip.volume, false, 0.0).replace("id=\"clipFader\"", "id=\"clipGain\""));
            // Curvas 18 e 19: o par que o próprio Audition grava quando dois clipes se cruzam.
            xml.push_str(&format!("          <fadeIn crossFadeLinkType=\"linkedAsymmetric\" endPoint=\"{}\" shape=\"{}\" startPoint=\"0\" type=\"log\"/>\n          <fadeOut crossFadeLinkType=\"linkedAsymmetric\" endPoint=\"{len}\" shape=\"19\" startPoint=\"{}\" type=\"log\"/>\n",
                fade_in, if before.is_some() { 18 } else { 19 }, len - fade_out));
            xml.push_str("          <channelMap>\n            <channel index=\"0\" sourceIndex=\"0\"/>\n            <channel index=\"1\" sourceIndex=\"1\"/>\n          </channelMap>\n        </audioClip>\n");
            clip_id += 1;
        }
        xml.push_str("      </audioTrack>\n");
    }
    xml.push_str(&format!("      <masterTrack automationLaneOpenState=\"false\" id=\"10000\" index=\"{}\" select=\"false\" visible=\"true\">\n        <trackParameters trackHeight=\"134\" trackHue=\"-1\" trackMinimized=\"false\">\n          <name>Mixagem</name>\n        </trackParameters>\n        <trackAudioParameters audioChannelType=\"stereo\" automationMode=\"1\" monitoring=\"false\" recordArmed=\"false\" solo=\"false\" soloSafe=\"true\">\n          <trackOutput outputID=\"1\" type=\"hardwareOutput\"/>\n          <trackInput inputID=\"-1\"/>\n",
        tracks.len() + 1));
    xml.push_str(&track_components("track", master, false, 0.0));
    xml.push_str("        </trackAudioParameters>\n      </masterTrack>\n    </tracks>\n");
    xml.push_str("    <sessionState ctiPosition=\"0\" smpteStart=\"0\">\n      <selectionState selectionDuration=\"0\" selectionStart=\"0\"/>\n      <timeFormatState beatsPerBar=\"0\" beatsPerMinute=\"0\" customFrameRate=\"0\" linkToDefaultTimeSettings=\"false\" noteLength=\"0\" subdivisions=\"0\" timeCodeDropFrame=\"false\" timeCodeFrameRate=\"0\" timeCodeNTSC=\"false\" timeFormat=\"timeFormatDecimal\"/>\n      <mixingOptionState defaultPanModeLogarithmic=\"false\" panPower=\"-3\" playOverlappingClips=\"false\"/>\n    </sessionState>\n  </session>\n\n  <files>\n");
    for (id, path) in files.iter().enumerate() {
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
    let mut tracks: Vec<SessionTrack> = edl.tracks.iter().enumerate().map(|(i, t)| session_track(i, t)).collect();
    let mut files = Vec::new();
    for (i, path, spans) in done_tracks {
        tracks[i].clips = spans.into_iter().map(|(start, end, source)| SessionClip {
            file: files.len(), start, end, source, volume: 1.0, name: edl.tracks[i].name.clone(), ..Default::default() }).collect();
        files.push(path);
    }
    let xml = session_xml(edl.sample_rate, edl.total_duration_sec, 1.0, &tracks, &files);
    let _ = title;
    std::fs::write(out_file, xml)?;
    on_progress(ExportProgress { stage: "done".into(), percent: 100.0, speed_x: 0.0, eta_sec: 0.0,
        message: format!("Sessão do Audition salva: {}", out_file.display()) });
    Ok(out_file.to_path_buf())
}

fn session_track(i: usize, track: &Track) -> SessionTrack {
    SessionTrack { name: format!("{} - {}", i + 1, track.name), gain_db: track.gain_db, pan: track.pan,
        mute: track.mute.unwrap_or(false), solo: track.solo.unwrap_or(false), clips: vec![] }
}

/// No Audition o clipe de cima cala o de baixo, menos no crossfade entre vizinhos. O que não
/// cabe nessa regra vai para uma faixa extra da mesma camada.
fn lanes(clips: Vec<SessionClip>) -> Vec<Vec<SessionClip>> {
    let mut lanes: Vec<Vec<SessionClip>> = vec![vec![]];
    for clip in clips {
        let fits = |lane: &Vec<SessionClip>| lane.last().is_none_or(|last| clip.start >= last.end
            || (clip.start > last.start && clip.end > last.end
                && lane.iter().rev().nth(1).is_none_or(|before| clip.start >= before.end)));
        match lanes.iter().position(fits) {
            Some(i) => lanes[i].push(clip),
            None => lanes.push(vec![clip]),
        }
    }
    lanes
}

/// Converte uma gravação inteira para WAV estéreo de 24 bits na taxa da sessão.
fn convert(ffmpeg: &Path, from: &Path, to: &Path, sample_rate: u32, cancel: &AtomicBool) -> Result<()> {
    use std::process::{Command, Stdio};
    let part = to.with_extension("part");
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-loglevel", "error", "-i"]);
    // Lido em fluxo, o WAV acaba no fim do áudio; aberto pelo nome, o FFmpeg varre byte a byte
    // a sobra que alguns arquivos trazem depois dele e parece travado.
    if from.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        command.arg("pipe:0").stdin(std::fs::File::open(from)?);
    } else {
        command.arg(from).stdin(Stdio::null());
    }
    command
        .args(["-map", "0:a:0", "-ac", "2", "-ar", &sample_rate.to_string(), "-c:a", "pcm_s24le", "-rf64", "auto", "-f", "wav"]).arg(&part)
        .stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let result = loop {
        if let Some(status) = child.try_wait()? {
            break if status.success() { std::fs::rename(&part, to).map_err(Into::into) } else { Err(anyhow::anyhow!("não consegui converter {}", from.display())) };
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            break Err(anyhow::anyhow!("exportação cancelada pelo usuário"));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    if result.is_err() { let _ = std::fs::remove_file(&part); }
    result
}

/// Sessão leve: cada gravação uma vez em `Audio` e cada corte como clipe editável, sem os efeitos do Bruma.
pub fn export_light_sesx<F: Fn(ExportProgress)>(
    edl: &Edl, db_path: &Path, roots: &[String], out_file: &Path, cancel: &AtomicBool, on_progress: F,
) -> Result<PathBuf> {
    let dir = out_file.parent().map(Path::to_path_buf).unwrap_or_default();
    crate::security::check_output_dir(&dir, roots)?;
    let show = |percent: f64, message: String| on_progress(ExportProgress { stage: "light".into(), percent, speed_x: 0.0, eta_sec: 0.0, message });
    show(1.0, "Lendo os cortes da mixagem…".into());
    let mut mixer = ChunkedMixer::new(edl, db_path, roots, None)?.for_offline_render();
    let played: Vec<_> = edl.tracks.iter().map(|track| mixer.played_clips(edl, track)).collect();

    let mut sources: Vec<(String, String, PathBuf, f64)> = Vec::new();
    for (track, clips) in edl.tracks.iter().zip(&played) {
        for clip in clips {
            if sources.iter().any(|(id, ..)| *id == clip.source_clip_id) { continue; }
            let Some(segment) = track.segments.iter().find(|s| s.source_clip_id == clip.source_clip_id) else { continue };
            let (name, path) = crate::sources::locate(edl, db_path, roots, track, segment);
            let path = path.map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
            let seconds = crate::decode::probe_metadata(&path)?.duration_sec;
            sources.push((clip.source_clip_id.clone(), name, path, seconds));
        }
    }
    let audio_dir = dir.join("Audio");
    std::fs::create_dir_all(&audio_dir)?;
    let need = (sources.iter().map(|s| s.3).sum::<f64>() * f64::from(edl.sample_rate) * 6.0 * 1.05) as u64 + 64 * 1024 * 1024;
    let free = fs2::available_space(&dir)?;
    if free < need { bail!("espaço livre insuficiente em {}: disponível {:.1} GB, exigido {:.1} GB", dir.display(), free as f64 / 1e9, need as f64 / 1e9); }

    let ffmpeg = util::find_ffmpeg().ok_or_else(|| anyhow::anyhow!("FFmpeg não encontrado"))?;
    let files: Vec<PathBuf> = sources.iter().enumerate().map(|(i, (_, name, ..))| {
        let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        audio_dir.join(format!("{:02} - {}.wav", i + 1, safe_name(&stem)))
    }).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let failure = std::sync::Mutex::new(None::<anyhow::Error>);
    let failed = || failure.lock().unwrap().is_some();
    std::thread::scope(|scope| {
        for _ in 0..sources.len().min(4) {
            scope.spawn(|| while !failed() {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, _, path, _)) = sources.get(i) else { break };
                if let Err(error) = convert(&ffmpeg, path, &files[i], edl.sample_rate, cancel) {
                    failure.lock().unwrap().get_or_insert(error);
                }
                done.fetch_add(1, Ordering::Relaxed);
            });
        }
        while done.load(Ordering::Relaxed) < sources.len() && !failed() {
            let n = done.load(Ordering::Relaxed);
            show(2.0 + 88.0 * n as f64 / sources.len() as f64, format!("Copiando as gravações · {n} de {}", sources.len()));
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
    if let Some(error) = failure.into_inner().unwrap() { return Err(error); }

    show(92.0, "Ajustando o volume da sessão…".into());
    // O Bruma baixa 3 dB no centro do pan; o Audition não.
    let master = resolve_calibration_gain(edl, &mut mixer)? * std::f64::consts::FRAC_1_SQRT_2;
    if cancel.load(Ordering::Relaxed) { bail!("exportação cancelada pelo usuário"); }
    let sr = f64::from(edl.sample_rate);
    let sample = |seconds: f64| (seconds * sr).round().max(0.0) as u64;
    let lengths = files.iter().map(|f| Ok(sample(crate::decode::probe_metadata(f)?.duration_sec))).collect::<Result<Vec<_>>>()?;
    let mut tracks = Vec::new();
    for (i, (track, clips)) in edl.tracks.iter().zip(&played).enumerate() {
        let clips = clips.iter().filter_map(|clip| {
            let file = sources.iter().position(|(id, ..)| *id == clip.source_clip_id)?;
            let (start, source) = (sample(clip.start), sample(clip.source_sec));
            let end = sample(clip.end).min(start + lengths[file].saturating_sub(source));
            (end > start).then(|| SessionClip { file, start, end, source, volume: clip.gain,
                fade_in: sample(clip.fade_in), fade_out: sample(clip.fade_out),
                name: files[file].file_stem().unwrap_or_default().to_string_lossy().into_owned() })
        }).collect();
        for (lane, clips) in lanes(clips).into_iter().enumerate() {
            let mut out = session_track(i, track);
            if lane > 0 { out.name = format!("{} ({})", out.name, lane + 1); }
            out.clips = clips;
            tracks.push(out);
        }
    }
    std::fs::write(out_file, session_xml(edl.sample_rate, edl.total_duration_sec, master, &tracks, &files))?;
    on_progress(ExportProgress { stage: "done".into(), percent: 100.0, speed_x: 0.0, eta_sec: 0.0, message: "Sessão leve pronta".into() });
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
        let mut track = session_track(0, &edl.tracks[0]);
        track.clips = vec![SessionClip { end: 480, volume: 1.0, ..Default::default() }];
        let xml = session_xml(48_000, 60, 1.0, &[track], &[PathBuf::from("C:/x/Audio/01 - a.wav")]);
        assert!(xml.contains("<sesx version=\"1.9\">") && xml.contains("fileID=\"0\"") && xml.contains("relativePath=\"Audio/01 - a.wav\""));
        assert_eq!(xml.matches("<audioClip ").count(), 1);
    }

    #[test]
    fn converts_a_wav_with_leftover_zeros_after_the_audio() {
        let Some(ffmpeg) = crate::util::find_ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("bruma-sesx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("a.wav"), dir.join("b.wav"));
        let mut writer = WavRf64Writer::create(&from, 48_000, 24, 1).unwrap();
        writer.write_frames(&vec![[0.1; 2]; 48_000]).unwrap();
        writer.finalize().unwrap();
        let size = std::fs::metadata(&from).unwrap().len();
        std::fs::OpenOptions::new().write(true).open(&from).unwrap().set_len(size + 40_000_000).unwrap();
        let start = std::time::Instant::now();
        convert(&ffmpeg, &from, &to, 48_000, &AtomicBool::new(false)).unwrap();
        assert!(start.elapsed().as_secs() < 10, "o FFmpeg varreu a sobra");
        assert!((crate::decode::probe_metadata(&to).unwrap().duration_sec - 1.0).abs() < 0.01);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn light_clips_link_neighbours_and_move_the_rest_to_another_lane() {
        let clip = |start, end| SessionClip { start, end, volume: 1.0, ..Default::default() };
        // Vizinhos em crossfade, um clipe dentro do outro e um terceiro sobre a mesma emenda.
        let out = lanes(vec![clip(0, 100), clip(80, 300), clip(90, 400), clip(120, 200), clip(280, 500)]);
        let spans = |lane: &Vec<SessionClip>| lane.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>();
        assert_eq!(out.iter().map(spans).collect::<Vec<_>>(), [vec![(0, 100), (80, 300), (280, 500)], vec![(90, 400)], vec![(120, 200)]]);
        let mut track = session_track(0, &crate::edl::tests::sample_edl().tracks[0]);
        track.clips = out[0].clone();
        let xml = session_xml(48_000, 60, 1.0, &[track], &[PathBuf::from("C:/x/Audio/01 - a.wav")]);
        assert!(xml.contains("crossFadeHeadClipID=\"0\" crossFadeTailClipID=\"2\""));
        assert!(xml.contains("endPoint=\"20\" shape=\"18\"") && xml.contains("endPoint=\"100\" shape=\"19\" startPoint=\"80\""));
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
        let limit = std::env::var("SESX_SECONDS").map_or(60, |s| s.parse().unwrap());
        edl.total_duration_sec = limit;
        let limit = limit as f64;
        for t in &mut edl.tracks {
            t.segments.retain(|s| s.timeline_start_sec < limit - 1.0);
            for s in &mut t.segments { if s.timeline_end_sec > limit { s.timeline_end_sec = limit; } }
        }
        let out = std::path::PathBuf::from(var("SESX_OUT"));
        let cancel = std::sync::atomic::AtomicBool::new(false);
        if std::env::var("SESX_LIGHT").is_ok() {
            super::export_light_sesx(&edl, std::path::Path::new(&var("SESX_DB")), &[var("SESX_ROOT")], &out, &cancel, |p| eprintln!("{}", p.message)).unwrap();
            return;
        }
        super::export_sesx(&edl, "teste", std::path::Path::new(&var("SESX_DB")), &[var("SESX_ROOT")], &out, &cancel, |p| eprintln!("{}", p.message)).unwrap();
    }
}
