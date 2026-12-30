use crate::dsp;
use crate::edl::{self, Edl, RemixMode, Segment};
use crate::mixer::ChunkedMixer;
use crate::paths::AppPaths;
use crate::project::{self, ProjectInfo};
use crate::render::WavRf64Writer;
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const HEADER_BYTES: u64 = 80;
const PEAK_BUCKETS: usize = 1200;

#[derive(Clone, Debug)]
pub struct ProjectWave {
    pub path: PathBuf,
    pub sample_rate: u32,
    pub frames: u64,
}

impl ProjectWave {
    pub fn duration(&self) -> f64 {
        self.frames as f64 / self.sample_rate as f64
    }

    pub fn peaks_in(&self, start: f64, end: f64, buckets: usize) -> Result<Vec<f32>> {
        let start = start.clamp(0.0, self.duration());
        let end = end.clamp(start, self.duration());
        let count = buckets.clamp(2, 2500);
        let span = end - start;
        if span > 45.0 {
            let peaks = self.peaks().unwrap_or_default();
            if peaks.is_empty() { return Ok(peaks); }
            return Ok((0..count).map(|i| {
                let pos = start + span * (i as f64 + 0.5) / count as f64;
                let index = (pos / self.duration() * peaks.len() as f64) as usize;
                peaks[index.min(peaks.len() - 1)]
            }).collect());
        }
        let mut peaks = vec![0.0_f32; count];
        let frames = (span * self.sample_rate as f64).round() as usize;
        let mut offset = 0;
        while offset < frames {
            let at = start + offset as f64 / self.sample_rate as f64;
            let block = self.read(at, (frames - offset).min(48_000), self.sample_rate)?;
            if block.is_empty() { break; }
            for (i, [left, right]) in block.iter().enumerate() {
                let bucket = (offset + i) * count / frames;
                peaks[bucket] = peaks[bucket].max(left.abs().max(right.abs()));
            }
            offset += block.len();
        }
        Ok(peaks)
    }

    pub fn peaks(&self) -> Option<Vec<f32>> {
        let data = fs::read(self.path.with_extension("peaks.json")).ok()?;
        serde_json::from_slice(&data).ok()
    }

    pub fn read(&self, start: f64, frames: usize, target_rate: u32) -> Result<Vec<[f32; 2]>> {
        let mut file = File::open(&self.path)?;
        let source_start = start.max(0.0) * self.sample_rate as f64;
        let step = self.sample_rate as f64 / target_rate as f64;
        let resample = self.sample_rate != target_rate;
        let first = if resample {
            (source_start.floor() as u64).saturating_sub(8)
        } else {
            source_start.round() as u64
        }.min(self.frames);
        let needed = if resample { (frames as f64 * step).ceil() as usize + 18 } else { frames };
        let read = needed.min(self.frames.saturating_sub(first) as usize);
        if read == 0 { return Ok(Vec::new()); }
        file.seek(SeekFrom::Start(HEADER_BYTES + first * 8))?;
        let mut bytes = vec![0; read * 8];
        file.read_exact(&mut bytes)?;
        let pcm: Vec<_> = bytes.chunks_exact(8).map(|p| [
            f32::from_le_bytes(p[..4].try_into().unwrap()),
            f32::from_le_bytes(p[4..].try_into().unwrap()),
        ]).collect();
        if !resample { return Ok(pcm); }
        let offset = source_start - first as f64;
        Ok((0..frames).map(|i| offset + i as f64 * step)
            .take_while(|pos| *pos < pcm.len() as f64)
            .map(|pos| dsp::sample_lanczos_stereo(&pcm, pos).map(|v| v as f32))
            .collect())
    }
}

fn asset_dir(db: &Path, project_id: &str, create: bool) -> Result<PathBuf> {
    let project = Uuid::parse_str(project_id)?.to_string();
    let data_root = db.parent().and_then(Path::parent)
        .ok_or_else(|| anyhow!("Pasta de dados do projeto indisponível."))?.canonicalize()?;
    let mut parent = data_root;
    for name in ["project-audio", project.as_str()] {
        let child = parent.join(name);
        if create {
            match fs::create_dir(&child) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        let resolved = child.canonicalize()?;
        ensure!(resolved == child, "Pasta de áudio do projeto redirecionada.");
        parent = resolved;
    }
    Ok(parent)
}

pub fn open_project_audio(db: &Path, project: &str, clip: &str) -> Result<ProjectWave> {
    let id = clip.strip_prefix("clip_").ok_or_else(|| anyhow!("Identificador do clipe inválido."))?;
    ensure!(id.len() == 32 && id.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')),
        "Identificador do clipe mesclado inválido.");
    let dir = asset_dir(db, project, false).context("Pasta do clipe mesclado indisponível.")?;
    let path = dir.join(format!("{clip}.wav"));
    ensure!(path.canonicalize()? == path, "Arquivo do clipe redirecionado.");
    let mut file = File::open(&path)?;
    let mut header = [0; HEADER_BYTES as usize];
    file.read_exact(&mut header)?;
    let u16_at = |at| u16::from_le_bytes(header[at..at + 2].try_into().unwrap());
    let u32_at = |at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    let u64_at = |at| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
    let sample_rate = u32_at(60);
    let frames = u64_at(36);
    ensure!(&header[..4] == b"RF64" && &header[8..16] == b"WAVEds64" && &header[48..52] == b"fmt "
        && &header[72..76] == b"data" && u16_at(56) == 3 && u16_at(58) == 2
        && u16_at(70) == 32 && (8000..=192000).contains(&sample_rate)
        && u64_at(28) == frames.saturating_mul(8)
        && file.metadata()?.len() == HEADER_BYTES.saturating_add(frames.saturating_mul(8)),
        "Clipe mesclado está incompleto ou tem formato inválido.");
    Ok(ProjectWave { path, sample_rate, frames })
}

struct PendingWave {
    wave: PathBuf,
    keep: bool,
}

impl Drop for PendingWave {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.wave);
            let _ = fs::remove_file(self.wave.with_extension("peaks.json"));
        }
    }
}

/// Creates a new media file in project storage and commits a single undoable edit.
/// The fader, pan and effects stay live on the original track.
pub fn merge_clips(
    paths: &AppPaths,
    roots: &[String],
    bundle: &Path,
    track_id: &str,
    segment_ids: &[String],
    expected_version: usize,
    gate: &std::sync::Mutex<()>,
) -> Result<(Edl, String)> {
    let edl_path = bundle.join("edl.json");
    let original = fs::read(&edl_path)?;
    let mut edl: Edl = serde_json::from_slice(&original)?;
    let info: ProjectInfo = serde_json::from_slice(&fs::read(bundle.join("manifest.json"))?)?;
    ensure!(info.project_id == edl.project_id, "A identidade do projeto mudou.");
    ensure!(project::count_history(bundle) == expected_version,
        "A timeline mudou. Selecione os clipes novamente.");
    let track = edl.tracks.iter().find(|track| track.id == track_id)
        .ok_or_else(|| anyhow!("Selecione uma faixa da timeline."))?;
    let selected: HashSet<_> = segment_ids.iter().map(String::as_str).collect();
    let mut source_track = track.clone();
    if !selected.is_empty() {
        source_track.segments.retain(|seg| selected.contains(seg.segment_id.as_str()));
        ensure!(source_track.segments.len() == selected.len(), "Um dos clipes selecionados mudou.");
    }
    ensure!(source_track.segments.len() >= 2, "Selecione dois clipes ou uma faixa com pelo menos dois clipes.");
    let sample_rate = edl.sample_rate;
    let sr = sample_rate as f64;
    let start = source_track.segments.iter().map(|s| s.timeline_start_sec).fold(f64::INFINITY, f64::min);
    let end = source_track.segments.iter().map(crate::remix::playback_end).fold(f64::NEG_INFINITY, f64::max);
    let frames = ((end - start) * sr).round() as u64;
    ensure!(frames > 0, "A seleção não contém áudio.");
    let mut render_edl = edl.clone();
    render_edl.tracks = vec![source_track.clone()];
    let mut mixer = ChunkedMixer::new(&render_edl, &paths.catalog_db, roots, Some(&paths.cache_dir))?;

    let dir = asset_dir(&paths.catalog_db, &edl.project_id, true)?;
    ensure!(fs2::available_space(&dir)? > HEADER_BYTES + frames * 8 + 1024 * 1024,
        "Espaço insuficiente para mesclar os clipes em WAV de 32 bits.");
    let clip_id = format!("clip_{}", Uuid::new_v4().simple());
    let mut pending = PendingWave { wave: dir.join(format!("{clip_id}.wav")), keep: false };
    let mut writer = WavRf64Writer::create(&pending.wave, sample_rate, 32, edl.uniqueness_seed)?;
    let mut peaks = vec![0.0_f32; PEAK_BUCKETS];
    let mut cursor = 0;
    while cursor < frames {
        let count = (frames - cursor).min(sample_rate as u64 * 2) as usize;
        let rendered = mixer.render_track_clips(&render_edl, &source_track, start + cursor as f64 / sr, count, Some((start, end)))?;
        let block: Vec<_> = rendered.into_iter().enumerate().map(|(index, frame)| {
            let frame = frame.map(|v| v as f32);
            let bucket = ((cursor + index as u64) * PEAK_BUCKETS as u64 / frames) as usize;
            peaks[bucket] = peaks[bucket].max(frame[0].abs().max(frame[1].abs()));
            frame
        }).collect();
        writer.write_frames(&block)?;
        cursor += count as u64;
    }
    writer.finalize()?;
    crate::util::atomic_write(&pending.wave.with_extension("peaks.json"), &serde_json::to_vec(&peaks)?)?;

    let merged_id = format!("seg_{}", Uuid::new_v4().simple());
    let track = edl.tracks.iter_mut().find(|track| track.id == track_id).unwrap();
    let replaced: HashSet<_> = source_track.segments.iter().map(|s| s.segment_id.as_str()).collect();
    let mut merged = source_track.segments[0].clone();
    merged.segment_id = merged_id.clone();
    merged.source_clip_id = clip_id;
    merged.source_start_sec = 0.0;
    merged.source_end_sec = frames as f64 / sr;
    merged.timeline_start_sec = start;
    merged.timeline_end_sec = start + merged.source_end_sec;
    merged.remix_mode = RemixMode::Direct;
    merged.playback_trim = None;
    merged.edit = None;
    merged.crossfade_ms = 4000;
    merged.transition_in_crossfade_ms = None;
    merged.crossfade_curve = Some(edl::CrossfadeCurve::EqualPower);
    merged.sub_slice_range_sec = None;
    merged.automation_points = None;
    merged.micro_gain_db_range = None;
    merged.micro_pitch_cents_range = None;
    merged.perlin_intensity_mod = None;
    merged.segment_seed = None;
    merged.zero_crossing_snap_ms = None;
    merged.slack_variation_pct = None;
    track.segments.retain(|s: &Segment| !replaced.contains(s.segment_id.as_str()));
    track.segments.push(merged);
    track.segments.sort_by(|a, b| a.timeline_start_sec.total_cmp(&b.timeline_start_sec));

    edl::validate_edl(&mut edl, Some(&paths.catalog_db))?;
    let _write = gate.lock().map_err(|_| anyhow!("A timeline está indisponível."))?;
    if fs::read(&edl_path)? != original || project::count_history(bundle) != expected_version {
        bail!("A timeline mudou durante a mesclagem. Revise a seleção e tente novamente.");
    }
    project::save_edl_versioned(bundle, &edl)?;
    pending.keep = true;
    Ok((edl, merged_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::{CrossfadeCurve, Track, TrackRole};

    #[test]
    fn merge_writes_exact_float_clip_and_preserves_the_track_and_undo() -> Result<()> {
        let root = std::env::temp_dir().join(format!("audion-bounce-{}", Uuid::new_v4()));
        let paths = AppPaths::resolve(Some(root.clone()))?;
        let info = project::create_project(&paths, "Mesclar clipes", None, None, None, None, 60, None)?;
        let bundle = PathBuf::from(&info.bundle_path);
        let dir = asset_dir(&paths.catalog_db, &info.project_id, true)?;
        let sr = 48000;
        let length = 12.0;
        let make_clip = |id: &str, at: f64, frame: [f32; 2]| -> Result<Segment> {
            let cid = format!("clip_{}", Uuid::new_v4().simple());
            let mut wave = WavRf64Writer::create(&dir.join(format!("{cid}.wav")), sr, 32, 0)?;
            let second = vec![frame; sr as usize];
            for _ in 0..12 { wave.write_frames(&second)?; }
            wave.finalize()?;
            Ok(Segment {
                edit: None, home_window_sec: None, stereo_width: None,
                playback_trim: None,
                segment_id: id.into(), source_clip_id: cid, source_start_sec: 0.0, source_end_sec: length,
                timeline_start_sec: at, timeline_end_sec: at + length,
                remix_mode: RemixMode::Direct, sub_slice_range_sec: None, crossfade_ms: 4000,
                transition_in_crossfade_ms: None, crossfade_curve: Some(CrossfadeCurve::EqualPower),
                zero_crossing_snap_ms: None, segment_seed: None, slack_variation_pct: None,
                micro_pitch_cents_range: None, micro_gain_db_range: None, perlin_intensity_mod: None,
                automation_points: None,
            })
        };
        let a = make_clip("outgoing", 1.25, [0.3, 0.0])?;
        let b = make_clip("incoming", 9.25, [0.0, 0.3])?;
        let track = Track {
            id: "test_rain".into(), name: "Chuva".into(), role: TrackRole::BaseAmbience, color_token: None,
            gain_db: -7.0, pan: 0.21, mute: None, solo: None, meander: None, gain_automation: None, dsp_chain: None, segments: vec![a.clone(), b.clone()],
        };
        let edl = Edl {
            schema_version: "4.0.0".into(), project_id: info.project_id.clone(), uniqueness_seed: 23,
            total_duration_sec: 60, sample_rate: sr, target_lufs: -16.0, true_peak_max_dbtp: -1.0,
            cached_calibration_gain: Some(1.0), sensation: None, headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None, master_automation: None, bass_mono_hz: None, tracks: vec![track.clone()],
            chapter_markers: vec![],
        };
        assert_eq!(project::save_edl_versioned(&bundle, &edl)?, 1);
        let mut original = ChunkedMixer::new(&edl, &paths.catalog_db, &[], None)?;
        let dry = original.render_track_clips(&edl, &track, 11.25, 4096, None)?;
        assert!((dry[0][0] - 0.3 / 2.0f64.sqrt()).abs() < 1e-6);
        assert!((dry[0][1] - 0.3 / 2.0f64.sqrt()).abs() < 1e-6);

        let gate = std::sync::Mutex::new(());
        let (merged_edl, id) = merge_clips(&paths, &[], &bundle, &track.id,
            &["outgoing".into(), "incoming".into()], 1, &gate)?;
        let track = &merged_edl.tracks[0];
        assert_eq!(track.segments.len(), 1);
        assert_eq!(track.gain_db, -7.0);
        assert_eq!(track.pan, 0.21);
        let segment = &track.segments[0];
        assert_eq!(segment.segment_id, id);
        assert_eq!(segment.timeline_start_sec, 1.25);
        assert_eq!(segment.timeline_end_sec, 21.25);
        let file = open_project_audio(&paths.catalog_db, &info.project_id, &segment.source_clip_id)?;
        assert_eq!(file.frames, 20 * sr as u64);
        assert_eq!(file.sample_rate, sr);
        let persisted = file.read(10.0, 4096, sr)?;
        assert_eq!(persisted.len(), dry.len());
        for (original, bounced) in dry.iter().zip(persisted) {
            assert_eq!(original.map(|v| v as f32), bounced);
        }
        let mut reopened = ChunkedMixer::new(&merged_edl, &paths.catalog_db, &[], None)?;
        let played = reopened.render_track_clips(&merged_edl, track, 11.25, 4096, None)?;
        for (original, output) in dry.iter().zip(played) {
            assert_eq!(original.map(|v| v as f32), output.map(|v| v as f32));
        }
        let restored = project::undo_edl(&bundle)?;
        assert_eq!(restored.tracks[0].segments, vec![a, b]);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}

pub fn import_recording(paths:&AppPaths,bundle:&Path,file:&Path,at:f64,gate:&std::sync::Mutex<()>)->Result<()>{
    let path=bundle.join("edl.json");
    let original=fs::read(&path)?;
    let mut edl:Edl=serde_json::from_slice(&original)?;
    let ext=file.extension().and_then(|e|e.to_str()).unwrap_or("").to_lowercase();
    ensure!(file.is_absolute() && file.is_file() && ["wav","flac","mp3","m4a","aac","ogg","aif","aiff"].contains(&ext.as_str()),"Escolha um arquivo de áudio local.");
    let probe=crate::decode::probe_metadata(file)?;
    let sr=edl.sample_rate;
    let duration=probe.duration_sec.min(edl.total_duration_sec as f64-at);
    ensure!(at>=0. && duration>0.02,"Não há espaço na timeline.");
    let frames=(duration*sr as f64).round() as u64;
    let dir=asset_dir(&paths.catalog_db,&edl.project_id,true)?;
    ensure!(fs2::available_space(&dir)?>frames*8+1048576,"Espaço insuficiente.");
    let id=format!("clip_{}",Uuid::new_v4().simple());
    let mut pending=PendingWave{wave:dir.join(format!("{id}.wav")),keep:false};
    let mut writer=WavRf64Writer::create(&pending.wave,sr,32,edl.uniqueness_seed)?;
    let mut peaks=vec![0f32;PEAK_BUCKETS];
    let mut pos=0u64;
    while pos<frames{
        let count=(frames-pos).min(sr as u64*20);
        let mut block=crate::decode::decode_window_stereo(file,pos as f64/sr as f64,count as f64/sr as f64,sr)?;
        block.truncate(count as usize);
        if block.is_empty(){break}
        for (i,f) in block.iter().enumerate(){
            let j=((pos+i as u64)*PEAK_BUCKETS as u64/frames) as usize;
            peaks[j]=peaks[j].max(f[0].abs()).max(f[1].abs());
        }
        writer.write_frames(&block)?;
        pos+=block.len() as u64;
    }
    ensure!(pos>0 && frames-pos<sr as u64,"A leitura do arquivo ficou incompleta.");
    writer.finalize()?;
    crate::util::atomic_write(&pending.wave.with_extension("peaks.json"),&serde_json::to_vec(&peaks)?)?;
    let mut clip=edl.tracks.iter().flat_map(|t|&t.segments).next().ok_or_else(||anyhow!("Abra uma mixagem primeiro."))?.clone();
    clip.segment_id=format!("seg_{}",Uuid::new_v4().simple());
    clip.source_clip_id=id;
    clip.source_start_sec=0.;clip.source_end_sec=pos as f64/sr as f64;
    clip.timeline_start_sec=at;clip.timeline_end_sec=at+clip.source_end_sec;
    clip.remix_mode=RemixMode::Direct;clip.playback_trim=None;clip.automation_points=None;
    clip.home_window_sec=None;clip.stereo_width=None;clip.sub_slice_range_sec=None;
    clip.transition_in_crossfade_ms=None;clip.perlin_intensity_mod=None;
    clip.micro_gain_db_range=None;clip.micro_pitch_cents_range=None;clip.segment_seed=None;
    edl.tracks.push(edl::Track{id:format!("trk_{}",Uuid::new_v4().simple()),name:file.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        role:edl::TrackRole::SecondaryTexture,color_token:None,gain_db:0.,pan:0.,mute:None,solo:None, meander: None, gain_automation: None,dsp_chain:None,segments:vec![clip]});
    edl.cached_calibration_gain=None;
    edl::validate_edl(&mut edl,Some(&paths.catalog_db))?;
    let _hold=gate.lock().map_err(|_|anyhow!("Timeline indisponível"))?;
    ensure!(fs::read(path)?==original,"A timeline mudou. Repita a importação.");
    project::save_edl_versioned(bundle,&edl)?;
    pending.keep=true;
    Ok(())
}
