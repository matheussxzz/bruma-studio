//! Renderização de preview em tempo real, amostras diagnósticas de QA e Exportação
//! Single-Pass Dual-Sink em **WAV RF64 (> 4 GB seguro)** + **MP3 320 kbps CBR** via FFmpeg.

#[path="render_meter.rs"]
pub mod meter;
use crate::dsp::{self, QaBadge, TpdfDither};
use crate::edl::Edl;
use crate::mixer::ChunkedMixer;
use crate::loop_export::LoopPlan;
use crate::{security, util};
use anyhow::{anyhow, bail, Result};
use ebur128::{EbuR128, Mode};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PreviewResult {
    pub path: String,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportOptions {
    pub wav: bool,
    pub mp3: bool,
    #[serde(default)]
    pub m4a: bool,
    pub bit_depth: u16,
    pub sample_rate: u32,
    /// v5: pasta escolhida na janela de exportação (vazio = pasta padrão dos Ajustes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    #[serde(default)]
    pub loop_tail_seconds: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportEstimate {
    pub wav_bytes: u64,
    pub mp3_bytes: u64,
    pub m4a_bytes: u64,
    pub free_bytes: u64,
    pub required_bytes: u64,
    pub ok: bool,
    pub output_dir: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportProgress {
    pub stage: String,
    pub percent: f64,
    pub speed_x: f64,
    pub eta_sec: f64,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportFile {
    pub path: String,
    pub format: String,
    pub size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportDone {
    #[serde(default)] pub readings: Vec<meter::Reading>,
    pub files: Vec<ExportFile>,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub elapsed_sec: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapters_txt_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapters_text: Option<String>,
}

/// Escritor WAV compatível com **RF64 (EBU Tech 3306)** — obrigatório para trilhas > 4 GB (10 horas).
pub struct WavRf64Writer {
    writer: BufWriter<File>,
    sample_rate: u32,
    bit_depth: u16,
    frames_written: u64,
    data_bytes: u64,
    dither: TpdfDither,
}

impl WavRf64Writer {
    pub fn create(path: &Path, sample_rate: u32, bit_depth: u16, seed: u64) -> Result<Self> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let file = File::create(path)?;
        let mut writer = BufWriter::with_capacity(1024 * 1024, file);
        let bytes_per_sample = match bit_depth {
            16 => 2,
            24 => 3,
            32 => 4,
            _ => bail!("profundidade WAV inválida"),
        };
        let block_align = 2 * bytes_per_sample as u16;
        let byte_rate = sample_rate * block_align as u32;

        // Cabeçalho RF64 (80 bytes antes dos dados):
        // "RF64" + 0xFFFFFFFF + "WAVE" (12 bytes)
        writer.write_all(b"RF64")?;
        writer.write_all(&0xFFFF_FFFFu32.to_le_bytes())?;
        writer.write_all(b"WAVE")?;
        // Chunk "ds64" (tamanho 28 bytes + 8 header = 36 bytes)
        writer.write_all(b"ds64")?;
        writer.write_all(&28u32.to_le_bytes())?;
        writer.write_all(&0u64.to_le_bytes())?; // riffSize64 placeholder (offset 20)
        writer.write_all(&0u64.to_le_bytes())?; // dataSize64 placeholder (offset 28)
        writer.write_all(&0u64.to_le_bytes())?; // sampleCount64 placeholder (offset 36)
        writer.write_all(&0u32.to_le_bytes())?; // tableLength
        // Chunk "fmt " (16 bytes + 8 = 24 bytes)
        writer.write_all(b"fmt ")?;
        writer.write_all(&16u32.to_le_bytes())?;
        writer.write_all(&(if bit_depth == 32 { 3u16 } else { 1u16 }).to_le_bytes())?;
        writer.write_all(&2u16.to_le_bytes())?; // stereo
        writer.write_all(&sample_rate.to_le_bytes())?;
        writer.write_all(&byte_rate.to_le_bytes())?;
        writer.write_all(&block_align.to_le_bytes())?;
        writer.write_all(&bit_depth.to_le_bytes())?;
        // Chunk "data"
        writer.write_all(b"data")?;
        writer.write_all(&0xFFFF_FFFFu32.to_le_bytes())?;

        Ok(Self {
            writer,
            sample_rate,
            bit_depth,
            frames_written: 0,
            data_bytes: 0,
            dither: TpdfDither::new(seed),
        })
    }

    pub fn write_frames(&mut self, frames: &[[f32; 2]]) -> Result<()> {
        if self.bit_depth == 32 {
            let mut bytes = [0_u8; 16_384];
            for block in frames.chunks(bytes.len() / 8) {
                for (frame, out) in block.iter().zip(bytes.chunks_exact_mut(8)) {
                    out[..4].copy_from_slice(&frame[0].to_le_bytes());
                    out[4..8].copy_from_slice(&frame[1].to_le_bytes());
                }
                self.writer.write_all(&bytes[..block.len() * 8])?;
            }
            self.data_bytes += (frames.len() as u64) * 8;
        } else if self.bit_depth == 24 {
            let mut buffer = [0u8; 24576];
            for block in frames.chunks(4096) {
                for (sample, output) in block.iter().flatten().zip(buffer.chunks_exact_mut(3)) {
                    let bytes = self.dither.quantize_i24(*sample as f64).to_le_bytes();
                    output.copy_from_slice(&bytes[..3]);
                }
                self.writer.write_all(&buffer[..block.len()*6])?;
            }
            self.data_bytes += frames.len() as u64 * 6;
        } else {
            let mut buffer = [0u8; 16384];
            for block in frames.chunks(4096) {
                for (sample, output) in block.iter().flatten().zip(buffer.chunks_exact_mut(2)) {
                    output.copy_from_slice(&self.dither.quantize_i16(*sample as f64).to_le_bytes());
                }
                self.writer.write_all(&buffer[..block.len()*4])?;
            }
            self.data_bytes += frames.len() as u64 * 4;
        }
        self.frames_written += frames.len() as u64;
        Ok(())
    }

    pub fn finalize(mut self) -> Result<u64> {
        let _ = self.sample_rate;
        self.writer.flush()?;
        let mut file = self.writer.into_inner()?;
        let total_file_bytes = 80 + self.data_bytes;
        let riff_size = total_file_bytes.saturating_sub(8);

        // Atualiza campos 64-bit do ds64
        file.seek(SeekFrom::Start(20))?;
        file.write_all(&riff_size.to_le_bytes())?;
        file.write_all(&self.data_bytes.to_le_bytes())?;
        file.write_all(&self.frames_written.to_le_bytes())?;

        file.flush()?;
        Ok(total_file_bytes)
    }
}

pub fn write_standard_wav16(path: &Path, sr: u32, frames: &[[f32; 2]], seed: u64) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut w = BufWriter::new(File::create(path)?);
    let data_bytes = (frames.len() as u32) * 4;
    let riff_size = 36 + data_bytes;
    let byte_rate = sr * 4;

    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&sr.to_le_bytes())?;
    w.write_all(&byte_rate.to_le_bytes())?;
    w.write_all(&4u16.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;

    let mut dither = TpdfDither::new(seed);
    for s in frames {
        w.write_all(&dither.quantize_i16(s[0] as f64).to_le_bytes())?;
        w.write_all(&dither.quantize_i16(s[1] as f64).to_le_bytes())?;
    }
    w.flush()?;
    Ok(())
}

fn calibration_points(edl: &Edl) -> [f64; 4] {
    let dur = edl.total_duration_sec as f64;
    [
        (dur * 0.05).min(dur - 5.0).max(0.0),
        (dur * 0.38).min(dur - 5.0).max(0.0),
        (dur * 0.62).min(dur - 5.0).max(0.0),
        (dur * 0.88).min(dur - 5.0).max(0.0),
    ]
}

/// Loudness integrado dos 4 trechos de calibração com o ganho informado.
fn measure_calibration_points(edl: &Edl, mixer: &mut ChunkedMixer, gain: f64) -> Result<Option<f64>> {
    let mut ebu = EbuR128::new(2, edl.sample_rate, Mode::I)?;
    for t in calibration_points(edl) {
        let frames = mixer.render_window(edl, t, 4.0, gain)?;
        let interleaved: Vec<f32> = frames.into_iter().flatten().collect();
        if !interleaved.is_empty() {
            ebu.add_frames_f32(&interleaved)?;
        }
    }
    Ok(ebu.loudness_global().ok().filter(|value| value.is_finite()))
}

/// Trechos da calibração do ganho: muitos e curtos, espalhados pelo vídeo inteiro. Com
/// poucos trechos, um trovão que caísse em um deles baixava o vídeo todo em vários dB.
const DENSE_WINDOWS: usize = 20;
const DENSE_WINDOW_SEC: f64 = 2.0;

fn dense_calibration_points(edl: &Edl) -> Vec<f64> {
    let dur = edl.total_duration_sec as f64;
    let room = (dur - DENSE_WINDOW_SEC).max(0.0);
    (0..DENSE_WINDOWS).map(|i| room * (i as f64 + 0.5) / DENSE_WINDOWS as f64).collect()
}

/// Loudness integrado dos trechos já mixados (antes do limitador) com o ganho informado,
/// passando cada um por um limitador igual ao da saída.
fn measure_prepared(edl: &Edl, windows: &[Vec<[f64; 2]>], gain: f64) -> Result<Option<f64>> {
    let mut ebu = EbuR128::new(2, edl.sample_rate, Mode::I)?;
    for window in windows.iter().filter(|window| !window.is_empty()) {
        crate::composition::check()?;
        let mut buf: Vec<[f64; 2]> = window.iter().map(|[l, r]| [l * gain, r * gain]).collect();
        ChunkedMixer::calibration_limiter(edl).process(&mut buf);
        let interleaved: Vec<f32> = buf.iter().flat_map(|[l, r]| [*l as f32, *r as f32]).collect();
        ebu.add_frames_f32(&interleaved)?;
    }
    Ok(ebu.loudness_global().ok().filter(|value| value.is_finite()))
}

/// Calibra o ganho global para atingir `target_lufs`: mixa uma vez 20 trechos de 2 s
/// espalhados pela timeline e testa os ganhos sobre eles (só o limitador é refeito).
pub fn estimate_calibration_gain(
    edl: &Edl,
    mixer: &mut ChunkedMixer,
) -> Result<f64> {
    let windows = dense_calibration_points(edl).into_iter()
        .map(|t| mixer.render_window_pre_limiter(edl, t, DENSE_WINDOW_SEC.min(edl.total_duration_sec as f64)))
        .collect::<Result<Vec<_>>>()?;
    let Some(measured) = measure_prepared(edl, &windows, 1.0)?.filter(|value| *value >= -55.0) else {
        return Ok(1.0);
    };
    let mut gain_db = (edl.target_lufs - measured).clamp(-24.0, 25.0);
    if gain_db.abs() > 9.0 {
        // Measures the real post-limiter response at the higher gain.
        for _ in 0..4 {
            let Some(actual) = measure_prepared(edl, &windows, util::db_to_lin(gain_db))? else { break };
            let error = edl.target_lufs - actual;
            if error.abs() < 0.25 { break; }
            let next = (gain_db + error).clamp(-24.0, 25.0);
            if next == gain_db { break; }
            gain_db = next;
        }
    }
    Ok(util::db_to_lin(gain_db))
}

/// Diferença máxima aceita entre o alvo e o resultado do ganho guardado na EDL.
const CALIBRATION_TOLERANCE_DB: f64 = 1.5;

fn calibration_memo() -> &'static std::sync::Mutex<std::collections::HashMap<u64, f64>> {
    static MEMO: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<u64, f64>>> =
        std::sync::OnceLock::new();
    MEMO.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn edl_fingerprint(edl: &Edl) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let bytes = serde_json::to_vec(edl).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    crate::VERSION.hash(&mut hasher);
    Some(hasher.finish())
}

/// Ganho de calibração para prévia, reprodução e QA.
///
/// O valor guardado em `cached_calibration_gain` pode ficar velho: projetos criados
/// por versões anteriores do mixer, ou editados sem recalibrar, chegavam a tocar
/// ~11 dB abaixo do que a exportação entrega. Aqui o valor guardado só é usado se
/// ainda levar os trechos de calibração ao alvo; senão, é recalculado. O resultado
/// fica em memória por conteúdo da EDL, então a conferência roda uma vez por versão.
pub fn resolve_calibration_gain(edl: &Edl, mixer: &mut ChunkedMixer) -> Result<f64> {
    let key = edl_fingerprint(edl);
    if let Some(key) = key {
        if let Some(gain) = calibration_memo().lock().ok().and_then(|memo| memo.get(&key).copied()) {
            return Ok(gain);
        }
    }
    let gain = match edl.cached_calibration_gain {
        Some(cached) if cached.is_finite() && (0.05..=20.0).contains(&cached) => {
            match measure_calibration_points(edl, mixer, cached)? {
                Some(actual) if (actual - edl.target_lufs).abs() > CALIBRATION_TOLERANCE_DB => {
                    estimate_calibration_gain(edl, mixer)?
                }
                _ => cached,
            }
        }
        _ => estimate_calibration_gain(edl, mixer)?,
    };
    if let (Some(key), Ok(mut memo)) = (key, calibration_memo().lock()) {
        if memo.len() > 256 {
            memo.clear();
        }
        memo.insert(key, gain);
    }
    Ok(gain)
}

pub fn render_preview_wav(
    edl: &Edl,
    db_path: &Path,
    roots: &[String],
    out_wav: &Path,
    start_sec: f64,
    duration_sec: f64,
) -> Result<PreviewResult> {
    let dur = duration_sec
        .clamp(2.0, 90.0)
        .min((edl.total_duration_sec as f64 - start_sec).max(2.0));
    let mut mixer = ChunkedMixer::new(edl, db_path, roots, None)?;
    let cal_gain = resolve_calibration_gain(edl, &mut mixer)?;
    let frames = mixer.render_window(edl, start_sec, dur, cal_gain)?;
    let qa = dsp::evaluate_qa(&frames, edl.sample_rate, edl.true_peak_max_dbtp);
    write_standard_wav16(out_wav, edl.sample_rate, &frames, edl.uniqueness_seed)?;

    Ok(PreviewResult {
        path: out_wav.to_string_lossy().into_owned(),
        start_sec,
        duration_sec: dur,
        integrated_lufs: qa.integrated_lufs,
        true_peak_dbtp: qa.true_peak_dbtp,
    })
}

pub fn render_diagnostic_sample(
    edl: &Edl,
    db_path: &Path,
    roots: &[String],
    start_sec: f64,
    duration_sec: f64,
) -> Result<QaBadge> {
    let dur = duration_sec.clamp(2.0, 20.0);
    let mut mixer = ChunkedMixer::new(edl, db_path, roots, None)?;
    let cal_gain = resolve_calibration_gain(edl, &mut mixer)?;
    let frames = mixer.render_window(edl, start_sec, dur, cal_gain)?;
    let mut qa=dsp::evaluate_qa(&frames, edl.sample_rate, edl.true_peak_max_dbtp);
    audit_transitions(edl,&mut mixer,cal_gain,&mut qa)?;
    Ok(qa)
}

pub fn format_youtube_chapters(edl: &Edl, title: &str) -> String {
    let use_hms = edl.total_duration_sec >= 3600;
    let fmt_ts = |sec: f64| -> String {
        if use_hms {
            util::fmt_hms(sec)
        } else {
            util::fmt_ms(sec)
        }
    };

    let mut markers = edl.chapter_markers.clone();
    markers.retain(|m| m.time_sec.is_finite() && m.time_sec >= 0.0 && m.time_sec.round() < edl.total_duration_sec as f64);
    markers.sort_by(|a, b| {
        a.time_sec
            .partial_cmp(&b.time_sec)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut lines = Vec::new();
    let mut last_ts: Option<u64>;

    if let Some(first) = markers.first() {
        if first.time_sec <= 25.0 {
            lines.push(format!("{} {} — {}", fmt_ts(0.0), first.label, title));
            last_ts = Some(0);
            for m in markers.iter().skip(1) {
                let t = m.time_sec.max(0.0).round() as u64;
                if last_ts.map(|p| t >= p + 5).unwrap_or(true) {
                    lines.push(format!("{} {}", fmt_ts(m.time_sec), m.label));
                    last_ts = Some(t);
                }
            }
        } else {
            lines.push(format!("{} Início — {}", fmt_ts(0.0), title));
            last_ts = Some(0);
            for m in &markers {
                let t = m.time_sec.max(0.0).round() as u64;
                if last_ts.map(|p| t >= p + 5).unwrap_or(true) {
                    lines.push(format!("{} {}", fmt_ts(m.time_sec), m.label));
                    last_ts = Some(t);
                }
            }
        }
    } else {
        lines.push(format!("{} Início — {}", fmt_ts(0.0), title));
    }

    lines.join("\n")
}

struct CompressedExport {
    child: Option<std::process::Child>,
    stdin: Option<std::process::ChildStdin>,
    path: std::path::PathBuf,
    format: &'static str,
    margin: f32,
    pcm: Vec<u8>,
}

impl CompressedExport {
    fn start(
        ffmpeg: &Path,
        path: std::path::PathBuf,
        format: &'static str,
        sample_rate: u32,
        title: &str,
        cover: Option<&Path>,
    ) -> Result<Self> {
        let mut command = Command::new(ffmpeg);
        command.args(["-y", "-loglevel", "error", "-f", "f32le", "-ar"])
            .arg(sample_rate.to_string())
            .args(["-ac", "2", "-i", "pipe:0"]);
        if let Some(image) = cover.filter(|p| p.is_file()) {
            command.arg("-i").arg(image).args([
                "-map", "0:a", "-map", "1:v", "-c:v", "mjpeg", "-disposition:v", "attached_pic",
            ]);
        }
        command.args(["-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact"]);
        let margin_db = if format == "m4a" {
            command.args(["-c:a", "aac", "-b:a", "320k"]);
            -0.9
        } else {
            command.args([
                // CBR 320 kbps de verdade: "-q:a" ligaria o VBR e o arquivo sairia
                // com ~245 kbps e duração estimada errada (sem cabeçalho Xing).
                "-c:a", "libmp3lame", "-b:a", "320k",
                "-write_xing", "0", "-id3v2_version", "3",
            ]);
            -0.2
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.arg("-metadata").arg(format!("title={title}")).arg(&path)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let stdin = child.stdin.take();
        Ok(Self {
            child: Some(child), stdin, path, format,
            margin: util::db_to_lin(margin_db) as f32, pcm: Vec::new(),
        })
    }

    fn write(&mut self, interleaved: &[f32]) -> Result<()> {
        self.pcm.clear();
        self.pcm.reserve(interleaved.len() * 4);
        for sample in interleaved {
            self.pcm.extend_from_slice(&(sample * self.margin).clamp(-0.98, 0.98).to_le_bytes());
        }
        self.stdin.as_mut().ok_or_else(|| anyhow!("entrada do FFmpeg indisponível"))?
            .write_all(&self.pcm)?;
        Ok(())
    }

    fn finish(mut self) -> Result<ExportFile> {
        drop(self.stdin.take());
        let child = self.child.take().ok_or_else(|| anyhow!("FFmpeg indisponível"))?;
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&self.path);
            bail!("Falha ao exportar {}: {}", self.format.to_uppercase(), String::from_utf8_lossy(&output.stderr));
        }
        Ok(ExportFile {
            path: self.path.to_string_lossy().into_owned(),
            format: self.format.into(),
            size_bytes: std::fs::metadata(&self.path)?.len(),
        })
    }
}

impl Drop for CompressedExport {
    fn drop(&mut self) {
        drop(self.stdin.take());
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub fn estimate_export(
    edl: &Edl,
    opts: &ExportOptions,
    output_dir: &Path,
) -> Result<ExportEstimate> {
    std::fs::create_dir_all(output_dir)?;
    let dur = edl.total_duration_sec;
    let bps = if opts.bit_depth == 24 { 3 } else { 2 };
    let wav_bytes = if opts.wav {
        80 + dur * opts.sample_rate as u64 * 2 * bps
    } else {
        0
    };
    let mp3_bytes = if opts.mp3 { dur * 40_000 } else { 0 }; // 320 kbps = 40 KB/s
    let m4a_bytes = if opts.m4a { dur * 40_000 } else { 0 };
    let total = wav_bytes + mp3_bytes + m4a_bytes;
    let required_bytes = ((total as f64) * 1.15).round().max((total + 5 * 1024 * 1024 * 1024) as f64) as u64;
    let free_bytes = fs2::available_space(output_dir).unwrap_or(0);
    Ok(ExportEstimate {
        wav_bytes,
        mp3_bytes,
        m4a_bytes,
        free_bytes,
        required_bytes,
        ok: free_bytes >= required_bytes && (opts.wav || opts.mp3 || opts.m4a),
        output_dir: output_dir.to_string_lossy().into_owned(),
    })
}

struct LoopMixInput {
    mixer: ChunkedMixer,
    start: u64,
    cache: Vec<[f32; 2]>,
}

impl LoopMixInput {
    fn new(mixer: ChunkedMixer) -> Self { Self { mixer, start: 0, cache: Vec::new() } }

    fn read(&mut self, edl: &Edl, gain: f64, first: u64, count: usize) -> Result<Vec<[f32; 2]>> {
        let rate = f64::from(edl.sample_rate);
        let end = first + count as u64;
        let mut cursor = self.start + self.cache.len() as u64;
        if self.cache.is_empty() || first < self.start || first > cursor {
            cursor = first.saturating_sub(u64::from(edl.sample_rate) * 12);
            self.cache.clear();
            while cursor < first {
                let frames = (first - cursor).min(u64::from(edl.sample_rate) * 2);
                self.mixer.render_window_with_edges(edl, cursor as f64 / rate, frames as f64 / rate, gain, false)?;
                cursor += frames;
            }
        } else {
            self.cache.drain(..(first - self.start) as usize);
        }
        self.start = first;
        if cursor < end {
            let next = self.mixer.render_window_with_edges(edl, cursor as f64 / rate, (end - cursor) as f64 / rate, gain, false)?;
            self.cache.extend(next);
        }
        Ok(self.cache[..count].to_vec())
    }
}

pub fn export_project<F>(
    edl: &Edl,
    title: &str,
    slug: &str,
    cover_image: Option<&Path>,
    db_path: &Path,
    roots: &[String],
    output_dir: &Path,
    opts: &ExportOptions,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<ExportDone>
where
    F: Fn(ExportProgress),
{
    security::check_output_dir(output_dir, roots)?;
    if !opts.wav && !opts.mp3 && !opts.m4a {
        bail!("selecione WAV, MP3 ou AAC para exportar");
    }
    let est = estimate_export(edl, opts, output_dir)?;
    if !est.ok {
        bail!(
            "espaço livre insuficiente em {}: disponível {:.2} GB, exigido {:.2} GB",
            output_dir.display(),
            est.free_bytes as f64 / 1e9,
            est.required_bytes as f64 / 1e9
        );
    }

    let t0 = std::time::Instant::now();
    on_progress(ExportProgress {
        stage: "calibrating".into(),
        percent: 1.0,
        speed_x: 0.0,
        eta_sec: 0.0,
        message: "Calibrando loudness alvo (EBU R128)...".into(),
    });

    let mut render_edl = edl.clone();
    render_edl.sample_rate = opts.sample_rate;
    let mut mixer = ChunkedMixer::export_mixer(&render_edl, db_path, roots)?;
    let cal_gain = estimate_calibration_gain(&render_edl, &mut mixer)?;
    let plan = opts.loop_tail_seconds.filter(|seconds| matches!(seconds, 180 | 300))
        .map(|seconds| LoopPlan::new(edl.total_duration_sec * u64::from(opts.sample_rate), opts.sample_rate, seconds));
    let mut loop_sources = if plan.is_some() {
        Some((
            LoopMixInput::new(ChunkedMixer::export_mixer(&render_edl, db_path, roots)?),
            LoopMixInput::new(ChunkedMixer::export_mixer(&render_edl, db_path, roots)?),
        ))
    } else { None };
    let loop_suffix = opts.loop_tail_seconds.filter(|_| plan.is_some())
        .map(|seconds| format!("_loop-{}min", seconds / 60)).unwrap_or_default();

    let out_sub = output_dir.join(slug);
    std::fs::create_dir_all(&out_sub)?;
    let wav_path = out_sub.join(format!("{slug}_master{loop_suffix}.wav"));
    let ffmpeg = if opts.mp3 || opts.m4a {
        Some(util::find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg não encontrado para codificar MP3 ou AAC"))?)
    } else {
        None
    };
    let mut encoders = Vec::new();
    if let Some(ffmpeg) = ffmpeg {
        for (enabled, format) in [(opts.mp3, "mp3"), (opts.m4a, "m4a")] {
            if enabled {
                let path = out_sub.join(format!("{slug}_320kbps{loop_suffix}.{format}"));
                encoders.push(CompressedExport::start(&ffmpeg, path, format, opts.sample_rate, title, cover_image)?);
            }
        }
    }

    let wav_writer = if opts.wav {
        Some(WavRf64Writer::create(
            &wav_path,
            opts.sample_rate,
            opts.bit_depth,
            edl.uniqueness_seed,
        )?)
    } else {
        None
    };


    

    let chunk_sec = 2.0f64;
    let total_sec = edl.total_duration_sec as f64;
    let mut cur = 0.0f64;
    let mut last_report = std::time::Instant::now();

    // A mixagem fica nesta thread; WAV e o envio ao
    // FFmpeg vão para uma thread de gravação. Os blocos chegam na mesma ordem, então os
    // arquivos saem idênticos aos da exportação em uma thread só.
    let (wav_writer, encoders) = std::thread::scope(|scope| -> Result<_> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<[f32; 2]>>(3);
        let writer = scope.spawn(move || -> Result<_> {
            let mut wav_writer = wav_writer;
            let mut encoders = encoders;
            

            for frames in rx {
                if let Some(ref mut ww) = wav_writer {
                    ww.write_frames(&frames)?;
                }
                for encoder in &mut encoders {
                    encoder.write(frames.as_flattened())?;
                }
            }
            Ok((wav_writer, encoders))
        });

        let inputs=if plan.is_none(){mixer.pipeline(scope,&render_edl,chunk_sec,cancel)}else{vec![]};
        let rendered = (|| -> Result<()> {
            while cur < total_sec {
                if cancel.load(Ordering::Relaxed) {
                    bail!("exportação cancelada pelo usuário");
                }

                let win = (total_sec - cur).min(chunk_sec);
                let frames = if let (Some(plan), Some((tail, head))) = (&plan, &mut loop_sources) {
                    let rate = f64::from(opts.sample_rate);
                    plan.render((cur * rate).round() as u64, (win * rate).round() as usize,
                        util::db_to_lin(edl.true_peak_max_dbtp - 0.25),
                        |first, frames| tail.read(&render_edl, cal_gain, first, frames),
                        |first, frames| head.read(&render_edl, cal_gain, first, frames))?
                } else {
                    mixer.streamed(&render_edl, cur, win, cal_gain,&inputs)?
                };
                // A thread de gravação só fecha o canal se falhou; o erro dela vem abaixo.
                if tx.send(frames).is_err() {
                    break;
                }

                cur += win;
                if last_report.elapsed().as_millis() >= 250 || cur >= total_sec {
                    let elapsed = t0.elapsed().as_secs_f64().max(0.01);
                    let pct = ((cur / total_sec) * 96.0).clamp(1.0, 96.0);
                    let speed_x = cur / elapsed;
                    let eta_sec = (total_sec - cur) / speed_x.max(0.1) + total_sec / 285.;
                    on_progress(ExportProgress {
                        stage: "dual-sink".into(),
                        percent: pct,
                        speed_x: (speed_x * 10.0).round() / 10.0,
                        eta_sec: eta_sec.round(),
                        message: format!(
                            "Renderizando {} / {} ({:.1}x tempo real)",
                            util::fmt_hms(cur),
                            util::fmt_hms(total_sec),
                            speed_x
                        ),
                    });
                    last_report = std::time::Instant::now();
                }
            }
            Ok(())
        })();
        drop(tx);
        let written = writer.join().map_err(|_| anyhow!("a gravação da exportação falhou"))?;
        rendered?;
        written
    })?;

    on_progress(ExportProgress {
        stage: "qa-verify".into(),
        percent: 97.0,
        speed_x: 0.0,
        eta_sec: total_sec / 285.,
        message: "Finalizando os arquivos e verificando o loudness…".into(),
    });

    let mut files = Vec::new();
    if let Some(ww) = wav_writer {
        let size_bytes = ww.finalize()?;
        files.push(ExportFile {
            path: wav_path.to_string_lossy().into_owned(),
            format: "wav".into(),
            size_bytes,
        });
    }

    for encoder in encoders {
        files.push(encoder.finish()?);
    }

    
    on_progress(ExportProgress {
        stage:"measurement".into(), percent:98., speed_x:0., eta_sec:total_sec/285.,
        message:"Medindo os arquivos finais".into(),
    });
    let readings=std::thread::scope(|scope| {
        let workers:Vec<_>=files.iter().map(|file|scope.spawn(move || meter::measure(file,cancel))).collect();
        let clock=std::time::Instant::now();
        while workers.iter().any(|w|!w.is_finished()){
            let elapsed=clock.elapsed().as_secs_f64();
            let remaining=(total_sec/285.-elapsed).max(0.);
            if elapsed>=1. { on_progress(ExportProgress{stage:"measurement".into(),percent:98.+(elapsed*285./total_sec).min(1.),speed_x:0.,eta_sec:remaining,message:format!("Medindo volume e picos · {} decorridos",util::fmt_hms(elapsed))}); }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        workers.into_iter().map(|worker|worker.join().map_err(|_|anyhow!("Falha no medidor"))?).collect::<Result<Vec<_>>>()
    })?;
    let reference=readings.iter().max_by(|a,b|a.true_peak_dbtp.total_cmp(&b.true_peak_dbtp)).ok_or_else(||anyhow!("Nenhum arquivo para medir"))?;
    let chapters_text = if let Some(plan) = &plan {
        for marker in &mut render_edl.chapter_markers {
            let rate = f64::from(opts.sample_rate);
            marker.time_sec = plan.output_frame_for_source((marker.time_sec * rate).round() as u64) as f64 / rate;
        }
        format_youtube_chapters(&render_edl, title)
    } else {
        format_youtube_chapters(edl, title)
    };
    let chapters_path = out_sub.join(format!("{slug}_capitulos_youtube{loop_suffix}.txt"));
    let chapters_txt_path = match util::atomic_write(&chapters_path, chapters_text.as_bytes()) {
        Ok(()) => Some(chapters_path.to_string_lossy().into_owned()),
        Err(_) => None,
    };

    on_progress(ExportProgress {
        stage: "done".into(),
        percent: 100.0,
        speed_x: 0.0,
        eta_sec: 0.0,
        message: "Exportação e capítulos do YouTube concluídos.".into(),
    });

    Ok(ExportDone {
        files,
        integrated_lufs: reference.integrated_lufs,
        true_peak_dbtp: reference.true_peak_dbtp,
        readings,
        elapsed_sec: (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        chapters_txt_path,
        chapters_text: Some(chapters_text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::{ChapterMarker, ColorToken, CrossfadeCurve, RemixMode, Segment, Track, TrackRole};

    #[test]
    fn aac_export_streams_stereo_and_decodes() {
        let Some(ffmpeg) = util::find_ffmpeg() else { return; };
        let path = std::env::temp_dir().join(format!("audion_aac_test_{}.m4a", std::process::id()));
        let mut export = CompressedExport::start(&ffmpeg, path.clone(), "m4a", 48000, "Chuva", None).unwrap();
        let frames: Vec<f32> = (0..48000).flat_map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 48000.0;
            [(997.0 * angle).sin() * 0.24, (673.0 * angle).cos() * 0.19]
        }).collect();
        for block in frames.chunks(8192) {
            export.write(block).unwrap();
        }
        let result = export.finish().unwrap();
        assert_eq!(result.format, "m4a");
        assert!(result.size_bytes > 4096);
        let decoded = crate::decode::decode_window_stereo(&path, 0.25, 0.5, 48000).unwrap();
        assert!((23990..=24010).contains(&decoded.len()));
        assert!(decoded.iter().any(|frame| (frame[0] - frame[1]).abs() > 0.1));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn formats_youtube_chapters_starting_at_zero() {
        let edl = Edl {
            schema_version: "1.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            uniqueness_seed: 42,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: Some(1.0),
            sensation: None,
            tracks: vec![Track {
                id: "trk".into(),
                name: "Base".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: 0.0,
                pan: 0.0,
                mute: None,
                solo: None,
                dsp_chain: None,
                segments: vec![Segment {
                    home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: "seg1".into(),
                    source_clip_id: "clip_0123456789abcdef".into(),
                    source_start_sec: 0.0,
                    source_end_sec: 20.0,
                    timeline_start_sec: 0.0,
                    timeline_end_sec: 36000.0,
                    remix_mode: RemixMode::AuditionSeamlessRemix,
                    sub_slice_range_sec: None,
                    crossfade_ms: 300,
                    transition_in_crossfade_ms: None,
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: None,
                    segment_seed: None,
                    slack_variation_pct: None,
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: None,
                    automation_points: None,
                }],
            }],
            chapter_markers: vec![
                ChapterMarker { time_sec: 12.0, label: "Início".into(), highlight_audition: true },
                ChapterMarker { time_sec: 14400.0, label: "4h Tempestade".into(), highlight_audition: true },
            ],
            headphone_binaural: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };
        let txt = format_youtube_chapters(&edl, "Chuva na Janela");
        let lines: Vec<&str> = txt.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("00:00:00 "));
        assert!(lines[1].starts_with("04:00:00 "));
        let mut cut = edl.clone();
        cut.total_duration_sec = 60;
        assert_eq!(format_youtube_chapters(&cut, "Corte").lines().count(), 1);
    }
}


// Compare 1 s RMS windows up to nine seconds apart, before the master edge fades.
fn short_drop(buf:&[[f32;2]],sr:usize)->f64{
    let levels:Vec<_>=buf.chunks_exact(sr).map(|w|{
        let energy=w.iter().map(|[l,r]|(*l as f64).powi(2)+(*r as f64).powi(2)).sum::<f64>()/(2*sr) as f64;
        10.*energy.max(1e-10).log10()
    }).collect();
    let mut drop=0f64;
    for (i,a) in levels.iter().enumerate(){
        for b in &levels[i+1..levels.len().min(i+10)]{drop=drop.max((a-b).abs())}
    }
    drop
}
#[test]
fn checks_short_unplanned_drops(){
    let mut a=vec![[0.2,0.2];100];
    assert!(short_drop(&a,10)<0.001);
    a[50..60].fill([0.15,0.15]);
    assert!(short_drop(&a,10)>1.5)
}
fn audit_transitions(edl:&Edl,mixer:&mut ChunkedMixer,gain:f64,qa:&mut QaBadge)->Result<()>{
    use crate::edl::TrackRole;
    let Some(bed)=edl.tracks.iter().find(|t|t.role==TrackRole::BaseAmbience) else{return Ok(())};
    let mut points:Vec<_>=bed.segments.windows(2).filter_map(|w|crate::remix::segment_join(&w[0],&w[1]))
        .map(|j|(j.start+j.end)*0.5).collect();
    if points.is_empty() && (edl.total_duration_sec as f64)>30. {points.push((edl.total_duration_sec as f64)*0.5)}
    for t in points.into_iter().take(5){
        if t<6. || t+5.>(edl.total_duration_sec as f64) {continue}
        if edl.tracks.iter().any(|tr|tr.segments.iter().any(|s|{
            if s.timeline_start_sec>=t+5. || s.timeline_end_sec<=t-5. {return false}
            let at=|x|crate::remix::evaluate_automation_db(s.automation_points.as_ref(),x);
            tr.role==TrackRole::EventDrama || (at(t-5.)-at(t+5.)).abs()>0.3
        })){continue}
        let frames=mixer.render_window_with_edges(edl,t-6.,11.,gain,false)?;
        let drop=short_drop(&frames[edl.sample_rate as usize..],edl.sample_rate as usize);
        qa.seam_max_delta_db=qa.seam_max_delta_db.max(drop);
        if drop>1.5 {qa.approved=false;qa.failed_join_sec=Some(t)}
    }
    Ok(())
}

