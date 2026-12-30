//! Decodificador streaming, leitura rápida de metadados, resampler Sinc e proxy SSD Float32 (.peaks 240p)
//! usando Symphonia em modo estritamente somente-leitura.

use crate::{dsp, paths};
use anyhow::{anyhow, bail, Result};
use rayon::prelude::*;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub const SUPPORTED_EXTS: [&str; 7] = ["wav", "aiff", "aif", "flac", "mp3", "ogg", "m4a"];

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct AudioProbe {
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Lê duração, sample rate e canais rapidamente sem decodificar o arquivo inteiro.
pub fn probe_metadata(path: &Path) -> Result<AudioProbe> {
    let file = File::open(path)?;
    let file_len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| anyhow!("nenhuma faixa de áudio encontrada em {:?}", path))?;

    let params = track.codec_params.clone();
    let sample_rate = params.sample_rate.unwrap_or(44100);
    let channels = params
        .channels
        .map(|c| c.count() as u16)
        .unwrap_or(2)
        .max(1);

    let mut duration_sec = 0.0;
    if let (Some(n_frames), Some(tb)) = (params.n_frames, params.time_base) {
        let t = tb.calc_time(n_frames);
        duration_sec = t.seconds as f64 + t.frac;
    } else if let Some(n_frames) = params.n_frames {
        duration_sec = n_frames as f64 / sample_rate.max(1) as f64;
    }

    // Fallback rápido para WAV/AIFF sem n_frames ou MP3 longo sem Xing header:
    if duration_sec <= 0.05 && file_len > 128 {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "wav" || ext == "aiff" || ext == "aif" {
            let bps = params.bits_per_sample.unwrap_or(16).max(8) as u64;
            let bytes_per_sec = sample_rate as u64 * channels as u64 * (bps / 8);
            if bytes_per_sec > 0 {
                duration_sec = file_len.saturating_sub(44) as f64 / bytes_per_sec as f64;
            }
        } else {
            // Decodifica rapidamente os primeiros pacotes ou estima por duração final se seekable
            let track_id = track.id;
            let mut decoder =
                symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
            let mut total_frames = 0u64;
            while let Ok(pkt) = format.next_packet() {
                if pkt.track_id() != track_id {
                    continue;
                }
                if let Ok(buf) = decoder.decode(&pkt) {
                    total_frames += buf.frames() as u64;
                }
                if total_frames > sample_rate as u64 * 300 {
                    break;
                }
            }
            duration_sec = total_frames as f64 / sample_rate.max(1) as f64;
        }
    }

    Ok(AudioProbe {
        duration_sec: duration_sec.max(0.1),
        sample_rate,
        channels,
    })
}

/// Decodifica apenas a janela `[start_sec, start_sec + duration_sec]` em estéreo `[f32; 2]`
/// na taxa `target_sr`. Mantém o consumo de RAM mínimo mesmo para fontes gigantes.
pub fn decode_window_stereo(
    path: &Path,
    start_sec: f64,
    duration_sec: f64,
    target_sr: u32,
) -> Result<Vec<[f32; 2]>> {
    if duration_sec <= 0.0 {
        return Ok(Vec::new());
    }
    crate::composition::poll()?;
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| anyhow!("nenhuma faixa de áudio em {:?}", path))?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let src_sr = params.sample_rate.unwrap_or(target_sr).max(8000);
    let tb = params.time_base;

    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;

    let seek_start = start_sec.max(0.0);
    let mut actual_start_sec = 0.0f64;

    if seek_start > 0.25 {
        let seek_secs = seek_start.floor() as u64;
        let seek_frac = seek_start - seek_secs as f64;
        match format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::new(seek_secs, seek_frac),
                track_id: Some(track_id),
            },
        ) {
            Ok(seeked) => {
                decoder.reset();
                if let Some(t) = tb {
                    let tm = t.calc_time(seeked.actual_ts);
                    actual_start_sec = tm.seconds as f64 + tm.frac;
                } else {
                    actual_start_sec = seeked.actual_ts as f64 / src_sr as f64;
                }
            }
            Err(_) => {
                // Alguns formatos não suportam seek; lê do início descartando até start_sec
                actual_start_sec = 0.0;
            }
        }
    }

    let skip_frames = if seek_start > actual_start_sec {
        ((seek_start - actual_start_sec) * src_sr as f64).round() as usize
    } else {
        0
    };
    let needed_src_frames = (duration_sec * src_sr as f64).ceil() as usize + 16;

    let mut out_src: Vec<[f32; 2]> = Vec::with_capacity(needed_src_frames.min(src_sr as usize * 120));
    let mut skipped = 0usize;
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        crate::composition::poll()?;
        if out_src.len() >= needed_src_frames {
            break;
        }
        let pkt = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if pkt.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&pkt) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let frames = decoded.frames();
        if frames == 0 {
            continue;
        }

        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(frames as u64, spec));
        if buf.capacity() < frames * ch {
            *buf = SampleBuffer::<f32>::new(frames as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();

        for f in 0..frames {
            if skipped < skip_frames {
                skipped += 1;
                continue;
            }
            let base = f * ch;
            let l = samples[base];
            let r = if ch >= 2 { samples[base + 1] } else { l };
            out_src.push([l, r]);
            if out_src.len() >= needed_src_frames {
                break;
            }
        }
    }

    if out_src.is_empty() {
        bail!("janela vazia ao decodificar {:?} em {:.2}s", path, start_sec);
    }

    if src_sr == target_sr {
        let exact = (duration_sec * target_sr as f64).round() as usize;
        if out_src.len() > exact {
            out_src.truncate(exact);
        }
        return Ok(out_src);
    }

    let max_out_len = ((out_src.len() as f64) * (target_sr as f64 / src_sr as f64)).round() as usize;
    let out_len = ((duration_sec * target_sr as f64).round() as usize).min(max_out_len);
    dsp::resample_checked(
        &out_src,
        src_sr,
        target_sr,
        Some(out_len),
        crate::composition::poll,
    )
}

pub const PROXY_SR: u32 = 48000;
pub const PROXY_MAX_SEC: f64 = 600.0;
pub const PEAKS_BUCKETS: usize = 240;

pub fn proxy_wav_path(cache_dir: &Path, clip_id: &str) -> PathBuf {
    crate::director_cache::path(cache_dir,"proxy_v3",format!("{}.wav",clip_id))
}

fn legacy_proxy_wav_path(cache_dir: &Path, clip_id: &str) -> PathBuf {
    cache_dir.join("proxy").join(format!("{}.wav", clip_id))
}

pub fn peaks_json_path(cache_dir: &Path, clip_id: &str) -> PathBuf {
    crate::director_cache::path(cache_dir,"peaks",format!("{}.json",clip_id))
}

pub(crate) fn configured_cache_max_bytes(cache_dir: &Path) -> u64 {
    let mb = cache_dir
        .parent()
        .map(|p| p.join("settings.json"))
        .and_then(|sf| std::fs::read_to_string(sf).ok())
        .and_then(|raw| serde_json::from_str::<paths::Settings>(&raw).ok())
        .and_then(|s| s.cache_max_mb)
        .unwrap_or(paths::DEFAULT_CACHE_MAX_MB);
    mb.saturating_mul(1024 * 1024)
}

/// Pré-decodifica até 600s (10 min) de um clipe em WAV IEEE Float32 48kHz estéreo no SSD
/// (`vault-cache/proxy_v3/<clip_id>.wav`), permitindo leitura sub-2ms sem perda de faixa dinâmica
/// e respeitando o limite LRU configurado.
pub fn ensure_proxy_wav(source_path: &Path, cache_dir: &Path, clip_id: &str) -> Result<PathBuf> {
    let dst = proxy_wav_path(cache_dir, clip_id);
    if let Ok(meta) = std::fs::metadata(&dst) {
        if meta.len() > 44 {
            if let Ok(f) = File::options().write(true).open(&dst) {
                let _ = f.set_modified(std::time::SystemTime::now());
            }
            return Ok(dst);
        }
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let frames = decode_window_stereo(source_path, 0.0, PROXY_MAX_SEC, PROXY_SR)?;
    crate::composition::check()?;
    let tmp = dst.with_extension(format!("{}.wav.tmp",uuid::Uuid::new_v4()));
    {
        let mut w = BufWriter::with_capacity(256 * 1024, File::create(&tmp)?);
        let data_bytes = (frames.len() as u64 * 8).min(u32::MAX as u64 - 36) as u32;
        let riff_size = 36 + data_bytes;
        let byte_rate = PROXY_SR * 8;
        w.write_all(b"RIFF")?;
        w.write_all(&riff_size.to_le_bytes())?;
        w.write_all(b"WAVE")?;
        w.write_all(b"fmt ")?;
        w.write_all(&16u32.to_le_bytes())?;
        w.write_all(&3u16.to_le_bytes())?; // IEEE Float32
        w.write_all(&2u16.to_le_bytes())?; // stereo
        w.write_all(&PROXY_SR.to_le_bytes())?;
        w.write_all(&byte_rate.to_le_bytes())?;
        w.write_all(&8u16.to_le_bytes())?; // block_align = 2 * 4
        w.write_all(&32u16.to_le_bytes())?; // bits_per_sample = 32
        w.write_all(b"data")?;
        w.write_all(&data_bytes.to_le_bytes())?;

        for block in frames.chunks(16384) {
            if let Err(err)=crate::composition::poll(){
                drop(w);
                let _=std::fs::remove_file(&tmp);
                return Err(err);
            }
            for s in block {
                w.write_all(&s[0].to_le_bytes())?;
                w.write_all(&s[1].to_le_bytes())?;
            }
        }
        w.flush()?;
    }
    std::fs::rename(&tmp, &dst)?;
    if crate::director_cache::current().is_none(){
        let _ = paths::enforce_cache_lru_limit(cache_dir, configured_cache_max_bytes(cache_dir));
    }
    Ok(dst)
}

#[derive(Clone, Copy)]
enum ProxySampleKind {
    Float32,
    Pcm16,
}

fn parse_proxy_header(hdr: &[u8; 44]) -> Option<(ProxySampleKind, usize)> {
    if &hdr[0..4] != b"RIFF" || &hdr[8..12] != b"WAVE" || &hdr[36..40] != b"data" {
        return None;
    }
    let audio_fmt = u16::from_le_bytes([hdr[20], hdr[21]]);
    let channels = u16::from_le_bytes([hdr[22], hdr[23]]);
    let sr = u32::from_le_bytes([hdr[24], hdr[25], hdr[26], hdr[27]]);
    let bits = u16::from_le_bytes([hdr[34], hdr[35]]);
    if channels != 2 || sr != PROXY_SR {
        return None;
    }
    let kind = match (audio_fmt, bits) {
        (3, 32) => ProxySampleKind::Float32,
        (1, 16) => ProxySampleKind::Pcm16,
        _ => return None,
    };
    let data_bytes = u32::from_le_bytes([hdr[40], hdr[41], hdr[42], hdr[43]]) as usize;
    Some((kind, data_bytes))
}

/// Lê diretamente `[offset_sec, offset_sec + duration_sec]` do proxy SSD (`< 2 ms`) se disponível e dentro do alcance.
/// Suporta `proxy_v3` (Float32) e fallback para `proxy` legado (PCM16).
pub fn try_read_proxy_window(
    cache_dir: &Path,
    clip_id: &str,
    offset_sec: f64,
    duration_sec: f64,
    target_sr: u32,
) -> Option<Vec<[f32; 2]>> {
    if offset_sec < 0.0 || duration_sec <= 0.0 {
        return None;
    }
    let v3 = proxy_wav_path(cache_dir, clip_id);
    let path = if v3.exists() {
        v3
    } else {
        let legacy = legacy_proxy_wav_path(cache_dir, clip_id);
        if legacy.exists() {
            legacy
        } else {
            return None;
        }
    };
    let mut f = File::open(path).ok()?;
    read_proxy_page(&mut f,offset_sec,duration_sec,target_sr)
}

pub(crate) fn read_proxy_page(f:&mut File,offset_sec:f64,duration_sec:f64,target_sr:u32)->Option<Vec<[f32;2]>>{
    f.seek(SeekFrom::Start(0)).ok()?;
    let mut hdr = [0u8; 44];
    f.read_exact(&mut hdr).ok()?;
    let (kind, data_bytes) = parse_proxy_header(&hdr)?;
    let frame_bytes = match kind {
        ProxySampleKind::Float32 => 8usize,
        ProxySampleKind::Pcm16 => 4usize,
    };
    let total_frames = data_bytes / frame_bytes;
    if total_frames == 0 {
        return None;
    }
    let proxy_dur_sec = total_frames as f64 / PROXY_SR as f64;
    let is_full_clip = proxy_dur_sec < PROXY_MAX_SEC - 0.5;
    if offset_sec >= proxy_dur_sec - 0.05 {
        return None;
    }
    if !is_full_clip && (offset_sec + duration_sec) > proxy_dur_sec + 0.05 {
        return None;
    }

    let start_frame =
        ((offset_sec * PROXY_SR as f64).floor() as usize).min(total_frames.saturating_sub(1));
    let req_frames = ((duration_sec * PROXY_SR as f64).ceil() as usize).max(1);
    let avail_frames = total_frames.saturating_sub(start_frame);
    let read_frames = req_frames.min(avail_frames);
    if read_frames == 0 {
        return None;
    }

    f.seek(SeekFrom::Start(44 + (start_frame as u64) * (frame_bytes as u64)))
        .ok()?;
    let mut raw = vec![0u8; read_frames * frame_bytes];
    f.read_exact(&mut raw).ok()?;

    let mut out = Vec::with_capacity(read_frames);
    match kind {
        ProxySampleKind::Float32 => {
            for ch in raw.chunks_exact(8) {
                let l = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                let r = f32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]);
                out.push([l, r]);
            }
        }
        ProxySampleKind::Pcm16 => {
            for ch in raw.chunks_exact(4) {
                let l = i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32767.0;
                let r = i16::from_le_bytes([ch[2], ch[3]]) as f32 / 32767.0;
                out.push([l, r]);
            }
        }
    }

    if target_sr == PROXY_SR {
        return Some(out);
    }

    let out_len = ((out.len() as f64) * (target_sr as f64 / PROXY_SR as f64)).round() as usize;
    Some(dsp::resample_sinc_stereo(&out, PROXY_SR, target_sr, Some(out_len)))
}

pub fn load_cached_peaks(cache_dir: &Path, clip_id: &str) -> Option<Vec<f32>> {
    let p = peaks_json_path(cache_dir, clip_id);
    let raw = std::fs::read_to_string(p).ok()?;
    let vec: Vec<f32> = serde_json::from_str(&raw).ok()?;
    if vec.len() < PEAKS_BUCKETS {
        None
    } else {
        Some(vec)
    }
}

fn normalize_peaks_for_ui(mut peaks: Vec<f32>) -> Vec<f32> {
    let max_p = peaks.iter().copied().fold(0.0f32, f32::max);
    let scale = if max_p > 0.015 {
        (0.95 / max_p).min(6.0)
    } else {
        1.0
    };
    for p in &mut peaks {
        let v = (*p * scale).clamp(0.0, 1.0);
        *p = (v * 1000.0).round() / 1000.0;
    }
    peaks
}

/// Retorna 240 picos reais do clipe (`vault-cache/peaks/<clip_id>.json`), gerando e salvando no SSD se ausente.
pub fn ensure_peaks_cache(
    cache_dir: &Path,
    source_path: Option<&Path>,
    clip_id: &str,
    duration_sec: f64,
) -> Option<Vec<f32>> {
    if let Some(hit) = load_cached_peaks(cache_dir, clip_id) {
        return Some(hit);
    }

    let span = duration_sec.max(0.5);
    let proxy_v3 = proxy_wav_path(cache_dir, clip_id);
    let proxy_legacy = legacy_proxy_wav_path(cache_dir, clip_id);
    let proxy = if proxy_v3.exists() {
        Some(proxy_v3)
    } else if proxy_legacy.exists() {
        Some(proxy_legacy)
    } else {
        None
    };

    let raw_peaks = if span <= PROXY_MAX_SEC + 0.5 {
        if let Some(ref p) = proxy {
            compute_peaks_from_proxy(p, PEAKS_BUCKETS, span)
                .or_else(|| source_path.and_then(|s| compute_peaks_lod(s, PEAKS_BUCKETS, 0.0, span).ok()))
        } else {
            source_path.and_then(|s| compute_peaks_lod(s, PEAKS_BUCKETS, 0.0, span).ok())
        }
    } else {
        source_path.and_then(|s| compute_peaks_lod(s, PEAKS_BUCKETS, 0.0, span).ok())
    }?;

    let peaks = normalize_peaks_for_ui(raw_peaks);
    let dst = peaks_json_path(cache_dir, clip_id);
    if let Ok(bytes) = serde_json::to_vec(&peaks) {
        let _ = crate::util::atomic_write(&dst, &bytes);
    }
    Some(peaks)
}

fn compute_peaks_from_proxy(proxy_path: &Path, buckets: usize, duration_sec: f64) -> Option<Vec<f32>> {
    let mut f = File::open(proxy_path).ok()?;
    let mut hdr = [0u8; 44];
    f.read_exact(&mut hdr).ok()?;
    let (kind, data_bytes) = parse_proxy_header(&hdr)?;
    let frame_bytes = match kind {
        ProxySampleKind::Float32 => 8usize,
        ProxySampleKind::Pcm16 => 4usize,
    };
    let total_frames = data_bytes / frame_bytes;
    if total_frames == 0 {
        return None;
    }
    let buckets = buckets.clamp(16, 1024);
    let mut peaks = Vec::with_capacity(buckets);
    let window_frames = (PROXY_SR as usize / 10).min(total_frames).max(64);
    let mut raw = vec![0u8; window_frames * frame_bytes];
    for b in 0..buckets {
        crate::composition::poll().ok()?;
        let frac = b as f64 / buckets as f64;
        let center_frame = ((frac * duration_sec * PROXY_SR as f64).round() as usize)
            .min(total_frames.saturating_sub(window_frames));
        f.seek(SeekFrom::Start(44 + (center_frame as u64) * (frame_bytes as u64)))
            .ok()?;
        f.read_exact(&mut raw).ok()?;
        let mut mx = 0.0f32;
        match kind {
            ProxySampleKind::Float32 => {
                for ch in raw.chunks_exact(8) {
                    let l = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]).abs();
                    let r = f32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]).abs();
                    mx = mx.max(l.max(r));
                }
            }
            ProxySampleKind::Pcm16 => {
                for ch in raw.chunks_exact(4) {
                    let l = (i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32767.0).abs();
                    let r = (i16::from_le_bytes([ch[2], ch[3]]) as f32 / 32767.0).abs();
                    mx = mx.max(l.max(r));
                }
            }
        }
        peaks.push(mx.clamp(0.0, 1.0));
    }
    Some(peaks)
}

/// Extrai `buckets` picos normalizados (0.0..1.0) no intervalo `[start_sec, end_sec]`
/// para desenhar waveforms na timeline com leitura leve de janelas.
pub fn compute_peaks_lod(
    path: &Path,
    buckets: usize,
    start_sec: f64,
    end_sec: f64,
) -> Result<Vec<f32>> {
    let buckets = buckets.clamp(16, 4096);
    let span = (end_sec - start_sec).max(0.2);
    // Para manter a UI instantânea (<30ms), se a janela for > 20s fazemos amostragem esparsa
    if span <= 20.0 {
        let audio = decode_window_stereo(path, start_sec, span, 16000)?;
        let step = (audio.len() as f64 / buckets as f64).max(1.0);
        let mut peaks = Vec::with_capacity(buckets);
        for b in 0..buckets {
            let i0 = (b as f64 * step) as usize;
            let i1 = (((b + 1) as f64 * step) as usize).min(audio.len()).max(i0 + 1);
            let mut mx = 0.0f32;
            for s in &audio[i0.min(audio.len())..i1.min(audio.len())] {
                let v = s[0].abs().max(s[1].abs());
                if v > mx {
                    mx = v;
                }
            }
            peaks.push(mx.clamp(0.0, 1.0));
        }
        return Ok(peaks);
    }

    let sample_points = buckets.min(240);
    let mut peaks = vec![0.0f32; buckets];
    // Em paralelo: num acervo na nuvem, cada ponto ainda não baixado custa cerca de um segundo.
    let job = crate::composition::current();
    let sampled = (0..sample_points).into_par_iter().map(|p| crate::composition::scoped(job.clone(), || {
        crate::composition::check()?;
        let t = start_sec + (p as f64 / sample_points as f64) * span;
        Ok(match decode_window_stereo(path, t, 0.12, 8000) {
            Ok(w) => w.iter().fold(0.0f32, |m, s| m.max(s[0].abs().max(s[1].abs()))),
            Err(_) => 0.2,
        })
    })).collect::<Result<Vec<f32>>>()?;
    for (p, peak) in sampled.into_iter().enumerate() {
        let b0 = p * buckets / sample_points;
        let b1 = ((p + 1) * buckets / sample_points).max(b0 + 1).min(buckets);
        for slot in &mut peaks[b0..b1] {
            *slot = peak.clamp(0.0, 1.0);
        }
    }
    Ok(peaks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssd_proxy_and_peaks_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!("audion_decode_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let src_wav = dir.join("src.wav");
        let total_frames = 48000 * 3usize;
        {
            let mut w = BufWriter::new(File::create(&src_wav).unwrap());
            let data_bytes = (total_frames * 4) as u32;
            w.write_all(b"RIFF").unwrap();
            w.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
            w.write_all(b"WAVEfmt ").unwrap();
            w.write_all(&16u32.to_le_bytes()).unwrap();
            w.write_all(&1u16.to_le_bytes()).unwrap();
            w.write_all(&2u16.to_le_bytes()).unwrap();
            w.write_all(&48000u32.to_le_bytes()).unwrap();
            w.write_all(&(48000u32 * 4).to_le_bytes()).unwrap();
            w.write_all(&4u16.to_le_bytes()).unwrap();
            w.write_all(&16u16.to_le_bytes()).unwrap();
            w.write_all(b"data").unwrap();
            w.write_all(&data_bytes.to_le_bytes()).unwrap();
            for i in 0..total_frames {
                let s = ((2.0 * std::f64::consts::PI * 440.0 * (i as f64 / 48000.0)).sin() * 12000.0) as i16;
                w.write_all(&s.to_le_bytes()).unwrap();
                w.write_all(&(-s).to_le_bytes()).unwrap();
            }
            w.flush().unwrap();
        }

        let cache_dir = dir.join("vault-cache");
        let clip_id = "clip_deadbeef01234567";
        let proxy = ensure_proxy_wav(&src_wav, &cache_dir, clip_id).unwrap();
        assert!(proxy.exists());
        assert!(proxy.to_string_lossy().contains("proxy_v3"));

        let mut hdr = [0u8; 44];
        File::open(&proxy).unwrap().read_exact(&mut hdr).unwrap();
        assert_eq!(u16::from_le_bytes([hdr[20], hdr[21]]), 3); // IEEE Float32
        assert_eq!(u16::from_le_bytes([hdr[34], hdr[35]]), 32);

        let slice = try_read_proxy_window(&cache_dir, clip_id, 1.0, 0.5, 48000).unwrap();
        assert_eq!(slice.len(), 24000);
        assert!(slice[100][0].abs() > 0.01);

        let slice_44 = try_read_proxy_window(&cache_dir, clip_id, 1.0, 0.5, 44100).unwrap();
        assert_eq!(slice_44.len(), 22050);

        let peaks = ensure_peaks_cache(&cache_dir, Some(&src_wav), clip_id, 3.0).unwrap();
        assert_eq!(peaks.len(), 240);
        assert!(peaks_json_path(&cache_dir, clip_id).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_peaks_keep_time_order() {
        let path = std::env::temp_dir().join(format!("audion_peaks_order_{}.wav", std::process::id()));
        let frames = 8000u32 * 48;
        let mut raw = Vec::from(*b"RIFF");
        raw.extend((36 + frames * 2).to_le_bytes());
        raw.extend(b"WAVEfmt ");
        raw.extend(16u32.to_le_bytes());
        for v in [1u16, 1] { raw.extend(v.to_le_bytes()); }
        raw.extend(8000u32.to_le_bytes());
        raw.extend(16000u32.to_le_bytes());
        for v in [2u16, 16] { raw.extend(v.to_le_bytes()); }
        raw.extend(b"data");
        raw.extend((frames * 2).to_le_bytes());
        // Onda quadrada que sobe um degrau a cada 0,2 s, o espaço entre dois pontos.
        for i in 0..frames { raw.extend(((i / 1600 + 1) as i16 * if i % 2 == 0 { 120 } else { -120 }).to_le_bytes()); }
        std::fs::write(&path, raw).unwrap();
        let peaks = compute_peaks_lod(&path, 240, 0.0, 48.0).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(peaks.len(), 240);
        assert!(peaks.windows(2).all(|w| w[0] <= w[1] + 0.002) && peaks[239] > peaks[0] + 0.8, "{peaks:?}");
    }

    #[test]
    fn float32_proxy_supports_over_120s_and_lru_eviction() {
        let dir = std::env::temp_dir().join(format!("audion_decode_v3_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Gera WAV fonte de 126s a 8 kHz para testar leitura > 120s em proxy Float32 48 kHz
        let src_wav = dir.join("long_126s.wav");
        let sr = 8000u32;
        let total_frames = sr as usize * 126;
        {
            let mut w = BufWriter::with_capacity(256 * 1024, File::create(&src_wav).unwrap());
            let data_bytes = (total_frames * 4) as u32;
            w.write_all(b"RIFF").unwrap();
            w.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
            w.write_all(b"WAVEfmt ").unwrap();
            w.write_all(&16u32.to_le_bytes()).unwrap();
            w.write_all(&1u16.to_le_bytes()).unwrap();
            w.write_all(&2u16.to_le_bytes()).unwrap();
            w.write_all(&sr.to_le_bytes()).unwrap();
            w.write_all(&(sr * 4).to_le_bytes()).unwrap();
            w.write_all(&4u16.to_le_bytes()).unwrap();
            w.write_all(&16u16.to_le_bytes()).unwrap();
            w.write_all(b"data").unwrap();
            w.write_all(&data_bytes.to_le_bytes()).unwrap();
            for i in 0..total_frames {
                let s = ((2.0 * std::f64::consts::PI * 330.0 * (i as f64 / sr as f64)).sin() * 14000.0) as i16;
                w.write_all(&s.to_le_bytes()).unwrap();
                w.write_all(&s.to_le_bytes()).unwrap();
            }
            w.flush().unwrap();
        }

        let cache_dir = dir.join("vault-cache");
        let clip_long = "clip_1111222233334444";
        let proxy = ensure_proxy_wav(&src_wav, &cache_dir, clip_long).unwrap();
        assert!(proxy.exists());

        // Lê em 122.0s (além do antigo limite de 120.0s!)
        let tail = try_read_proxy_window(&cache_dir, clip_long, 122.0, 1.5, 48000)
            .expect("should read > 120s from v3 proxy");
        assert_eq!(tail.len(), 72000);
        let rms = (tail.iter().map(|s| s[0] * s[0]).sum::<f32>() / tail.len() as f32).sqrt();
        assert!(rms > 0.2, "tail RMS too low: {}", rms);

        // Testa LRU eviction: adiciona 3 arquivos fictícios de proxy com timestamps distintos
        let p_dir = cache_dir.join("proxy_v3");
        let _ = std::fs::remove_file(&proxy);
        let now = std::time::SystemTime::now();
        let make_dummy = |name: &str, size: usize, age_secs: u64| {
            let p = p_dir.join(name);
            std::fs::write(&p, vec![0u8; size]).unwrap();
            let f = File::options().write(true).open(&p).unwrap();
            let t = now - std::time::Duration::from_secs(age_secs);
            let _ = f.set_times(std::fs::FileTimes::new().set_modified(t).set_accessed(t));
            p
        };
        let old_p = make_dummy("clip_aaaa000000000001.wav", 300_000, 300);
        let mid_p = make_dummy("clip_aaaa000000000002.wav", 300_000, 120);
        let new_p = make_dummy("clip_aaaa000000000003.wav", 300_000, 10);

        let freed = paths::enforce_cache_lru_limit(&cache_dir, 650_000).unwrap();
        assert!(freed >= 300_000);
        assert!(!old_p.exists(), "oldest proxy should be evicted");
        assert!(mid_p.exists(), "newer proxy should remain");
        assert!(new_p.exists(), "newest proxy should remain");

        let stats = paths::get_cache_stats(&cache_dir, 1);
        assert_eq!(stats.proxy_count, 2);
        assert_eq!(stats.proxy_bytes, 600_000);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Two independent peak envelopes with a common scale. Never duplicate mono data.
pub fn stereo_envelope(cache: &Path, id: &str, seconds: f64) -> Option<[Vec<f32>; 2]> {
    let path = peaks_json_path(cache,id).with_extension("lr.json");
    if let Some(data) = std::fs::read(&path).ok().and_then(|b|serde_json::from_slice(&b).ok()) { return Some(data) }
    let mut file=File::open(proxy_wav_path(cache,id)).ok()?;
    let mut hdr=[0;44];
    file.read_exact(&mut hdr).ok()?;
    let (ProxySampleKind::Float32,bytes)=parse_proxy_header(&hdr)? else{return None};
    let frames=bytes/8;
    if frames<16 || frames as f64 / (PROXY_SR as f64)+0.5<seconds {return None}
    let n=frames.min(2048);
    let mut pair=[vec![0f32;n],vec![0f32;n]];
    let mut buf=vec![0;8*8192];
    let mut max=0.000001f32;
    for start in (0..frames).step_by(8192){
        let len=(frames-start).min(8192)*8;
        file.read_exact(&mut buf[..len]).ok()?;
        for (i,frame) in buf[..len].chunks_exact(8).enumerate(){
            let k=(start+i)*n/frames;
            for ch in 0..2 {
                let sample=f32::from_le_bytes(frame[4*ch..4*ch+4].try_into().ok()?).abs();
                pair[ch][k]=pair[ch][k].max(sample);
                max=max.max(sample);
            }
        }
    }
    for x in pair.iter_mut().flatten(){*x/=max;}
    let _=crate::util::atomic_write(&path,&serde_json::to_vec(&pair).ok()?);
    Some(pair)
}
