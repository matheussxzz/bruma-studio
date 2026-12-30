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
use std::path::{Path, PathBuf};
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
    /// Guarda uma cópia das gravações usadas ao lado do áudio exportado.
    #[serde(default)]
    pub copy_sources: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExportEstimate {
    pub wav_bytes: u64,
    pub mp3_bytes: u64,
    pub m4a_bytes: u64,
    pub free_bytes: u64,
    /// Gravações usadas que serão copiadas junto (zero quando a cópia está desligada).
    #[serde(default)]
    pub sources_count: usize,
    #[serde(default)]
    pub sources_bytes: u64,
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
    /// Arquivos que terminaram acima do teto de pico, mesmo depois do ajuste.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Impressão digital da mixagem (ver `fingerprint`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
}

/// Escritor WAV compatível com **RF64 (EBU Tech 3306)** — obrigatório para trilhas > 4 GB (10 horas).
///
/// Grava em `<nome>.wav.part` e só vira `.wav` em `finalize`; sem isso, o parcial é apagado.
pub struct WavRf64Writer {
    writer: Option<BufWriter<File>>,
    path: PathBuf,
    temp_path: PathBuf,
    finalized: bool,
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
        let bytes_per_sample = match bit_depth {
            16 => 2,
            24 => 3,
            32 => 4,
            _ => bail!("profundidade WAV inválida"),
        };
        // Um destino bloqueado (somente leitura ou em uso) falha aqui, não depois de 10 horas de render.
        if path.exists() {
            std::fs::OpenOptions::new().write(true).open(path)?;
        }
        let mut temp_path = path.as_os_str().to_owned();
        temp_path.push(".part");
        let temp_path = PathBuf::from(temp_path);
        let mut writer = BufWriter::with_capacity(1024 * 1024, File::create(&temp_path)?);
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
            writer: Some(writer),
            path: path.to_owned(),
            temp_path,
            finalized: false,
            sample_rate,
            bit_depth,
            frames_written: 0,
            data_bytes: 0,
            dither: TpdfDither::new(seed),
        })
    }

    pub fn write_frames(&mut self, frames: &[[f32; 2]]) -> Result<()> {
        let writer = self.writer.as_mut().ok_or_else(|| anyhow!("gravação do WAV já encerrada"))?;
        if self.bit_depth == 32 {
            let mut bytes = [0_u8; 16_384];
            for block in frames.chunks(bytes.len() / 8) {
                for (frame, out) in block.iter().zip(bytes.chunks_exact_mut(8)) {
                    out[..4].copy_from_slice(&frame[0].to_le_bytes());
                    out[4..8].copy_from_slice(&frame[1].to_le_bytes());
                }
                writer.write_all(&bytes[..block.len() * 8])?;
            }
            self.data_bytes += (frames.len() as u64) * 8;
        } else if self.bit_depth == 24 {
            let mut buffer = [0u8; 24576];
            for block in frames.chunks(4096) {
                for (sample, output) in block.iter().flatten().zip(buffer.chunks_exact_mut(3)) {
                    let bytes = self.dither.quantize_i24(*sample as f64).to_le_bytes();
                    output.copy_from_slice(&bytes[..3]);
                }
                writer.write_all(&buffer[..block.len()*6])?;
            }
            self.data_bytes += frames.len() as u64 * 6;
        } else {
            let mut buffer = [0u8; 16384];
            for block in frames.chunks(4096) {
                for (sample, output) in block.iter().flatten().zip(buffer.chunks_exact_mut(2)) {
                    output.copy_from_slice(&self.dither.quantize_i16(*sample as f64).to_le_bytes());
                }
                writer.write_all(&buffer[..block.len()*4])?;
            }
            self.data_bytes += frames.len() as u64 * 4;
        }
        self.frames_written += frames.len() as u64;
        Ok(())
    }

    pub fn finalize(mut self) -> Result<u64> {
        let _ = self.sample_rate;
        let writer = self.writer.as_mut().ok_or_else(|| anyhow!("gravação do WAV já encerrada"))?;
        writer.flush()?;
        let file = writer.get_mut();
        let total_file_bytes = 80 + self.data_bytes;
        let riff_size = total_file_bytes.saturating_sub(8);

        // Atualiza campos 64-bit do ds64
        file.seek(SeekFrom::Start(20))?;
        file.write_all(&riff_size.to_le_bytes())?;
        file.write_all(&self.data_bytes.to_le_bytes())?;
        file.write_all(&self.frames_written.to_le_bytes())?;

        file.flush()?;
        drop(self.writer.take());
        // Daqui em diante o áudio está completo: se a troca de nome falhar, ele não é apagado.
        self.finalized = true;
        std::fs::rename(&self.temp_path, &self.path).map_err(|error| {
            anyhow!("O áudio ficou pronto em {}, mas não pôde ser renomeado para .wav: {error}", self.temp_path.display())
        })?;
        Ok(total_file_bytes)
    }
}

impl Drop for WavRf64Writer {
    fn drop(&mut self) {
        if !self.finalized {
            // O Windows só apaga depois que o arquivo é fechado.
            drop(self.writer.take());
            let _ = std::fs::remove_file(&self.temp_path);
        }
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

/// Gravações captadas muito baixas (chuva dentro do carro) pedem perto de 30 dB.
const MAX_CALIBRATION_DB: f64 = 36.0;
/// Acima disto o chiado da gravação pode aparecer: a composição avisa.
pub const NOISY_CALIBRATION_DB: f64 = 25.0;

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
    let mut gain_db = (edl.target_lufs - measured).clamp(-24.0, MAX_CALIBRATION_DB);
    if gain_db.abs() > 9.0 {
        // Measures the real post-limiter response at the higher gain.
        for _ in 0..4 {
            let Some(actual) = measure_prepared(edl, &windows, util::db_to_lin(gain_db))? else { break };
            let error = edl.target_lufs - actual;
            if error.abs() < 0.25 { break; }
            let next = (gain_db + error).clamp(-24.0, MAX_CALIBRATION_DB);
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
        Some(cached) if cached.is_finite() && crate::edl::CALIBRATION_GAIN.contains(&cached) => {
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
    limiter: dsp::TruePeakLimiter,
    /// Quadros do atraso do limitador ainda a descartar, para o arquivo ficar alinhado ao WAV.
    skip: usize,
    pcm: Vec<u8>,
}

fn codec_args(format: &str) -> &'static [&'static str] {
    if format == "m4a" {
        &["-c:a", "aac", "-b:a", "320k"]
    } else {
        // CBR 320 kbps de verdade: "-q:a" ligaria o VBR e o arquivo sairia
        // com ~245 kbps e duração estimada errada (sem cabeçalho Xing).
        &["-c:a", "libmp3lame", "-b:a", "320k", "-write_xing", "0", "-id3v2_version", "3"]
    }
}

/// Folga abaixo do teto para o pico que o codec acrescenta ao comprimir.
fn codec_headroom_db(format: &str) -> f64 {
    if format == "m4a" { 0.9 } else { 0.7 }
}

const PEAK_TOLERANCE_DB: f64 = 0.05;

const PEAK_ATTEMPTS: usize = 3;

/// Regrava o arquivo comprimido mais baixo até o pico caber no teto. Cada tentativa parte do
/// arquivo original, e ele só é trocado por um de pico menor.
fn contain_peak(file: &mut ExportFile, reading: &mut meter::Reading, ceiling: f64, cancel: &AtomicBool) -> Result<()> {
    let path = PathBuf::from(&file.path);
    let temp = path.with_extension(format!("ajuste.{}", file.format));
    let result = (|| -> Result<()> {
        let mut drop_db = 0.0;
        let mut peak = reading.true_peak_dbtp;
        for attempt in 1..=PEAK_ATTEMPTS {
            // O codec refaz o pico a cada passe: o quanto baixar só se confirma medindo.
            drop_db += peak - ceiling + 0.3;
            lower_compressed(file, &temp, drop_db, cancel)?;
            let lowered = ExportFile { path: temp.to_string_lossy().into_owned(), format: file.format.clone(), size_bytes: std::fs::metadata(&temp)?.len() };
            let measured = meter::measure(&lowered, cancel)?;
            peak = measured.true_peak_dbtp;
            let fits = peak <= ceiling + PEAK_TOLERANCE_DB;
            if fits || (attempt == PEAK_ATTEMPTS && peak < reading.true_peak_dbtp) {
                std::fs::rename(&temp, &path)?;
                file.size_bytes = lowered.size_bytes;
                *reading = measured;
                break;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

fn lower_compressed(file: &ExportFile, temp: &Path, db: f64, cancel: &AtomicBool) -> Result<()> {
    let ffmpeg = util::find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg indisponível"))?;
    // Sem cabeçalho Xing, o decodificador entrega o atraso do LAME; sem o corte ele dobraria.
    let trim = if file.format == "mp3" { "atrim=start_sample=1105,asetpts=PTS-STARTPTS," } else { "" };
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-nostdin", "-loglevel", "error", "-i"]).arg(&file.path)
        .args(["-map", "0", "-c:v", "copy", "-fflags", "+bitexact", "-flags:a", "+bitexact", "-af"])
        .arg(format!("{trim}volume=-{db:.2}dB"))
        .args(codec_args(&file.format)).arg(temp)
        .stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? { break status; }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Ajuste de pico cancelado. Arquivos já gravados.");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    if !status.success() { bail!("o FFmpeg não concluiu o ajuste de pico"); }
    Ok(())
}

impl CompressedExport {
    fn start(
        ffmpeg: &Path,
        path: std::path::PathBuf,
        format: &'static str,
        sample_rate: u32,
        title: &str,
        cover: Option<&Path>,
        true_peak_max_dbtp: f64,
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
        command.args(codec_args(format));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.arg("-metadata").arg(format!("title={title}")).arg(&path)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let stdin = child.stdin.take();
        let limiter = dsp::TruePeakLimiter::new(f64::from(sample_rate), true_peak_max_dbtp - codec_headroom_db(format));
        Ok(Self {
            child: Some(child), stdin, path, format, skip: limiter.latency(), limiter, pcm: Vec::new(),
        })
    }

    fn write(&mut self, frames: &[[f32; 2]]) -> Result<()> {
        let mut block: Vec<[f64; 2]> = frames.iter().map(|frame| frame.map(f64::from)).collect();
        self.limiter.process(&mut block);
        let skipped = self.skip.min(block.len());
        self.skip -= skipped;
        self.pcm.clear();
        self.pcm.reserve(block.len() * 8);
        for sample in block[skipped..].iter().flatten() {
            self.pcm.extend_from_slice(&(*sample as f32).to_le_bytes());
        }
        self.stdin.as_mut().ok_or_else(|| anyhow!("entrada do FFmpeg indisponível"))?
            .write_all(&self.pcm)?;
        Ok(())
    }

    fn finish(mut self) -> Result<ExportFile> {
        // Empurra para fora o que ainda está no atraso do limitador.
        self.write(&vec![[0.0; 2]; self.limiter.latency()])?;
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
        sources_count: 0,
        sources_bytes: 0,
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
    // A cauda abre o vídeo e tem um mixer só para ela, fechado assim que termina. O resto
    // é uma passada contínua desde o início, que usa o processamento paralelo.
    let mut loop_tail = if plan.is_some() {
        Some(LoopMixInput::new(ChunkedMixer::export_mixer(&render_edl, db_path, roots)?))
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
                encoders.push(CompressedExport::start(&ffmpeg, path, format, opts.sample_rate, title, cover_image, edl.true_peak_max_dbtp)?);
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
    let (wav_writer, encoders, fingerprint) = std::thread::scope(|scope| -> Result<_> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<[f32; 2]>>(3);
        let writer = scope.spawn(move || -> Result<_> {
            let mut wav_writer = wav_writer;
            let mut encoders = encoders;
            let mut fingerprint = crate::fingerprint::Fingerprinter::new(opts.sample_rate);
            for frames in rx {
                fingerprint.push(&frames);
                if let Some(ref mut ww) = wav_writer {
                    ww.write_frames(&frames)?;
                }
                for encoder in &mut encoders {
                    encoder.write(&frames)?;
                }
            }
            Ok((wav_writer, encoders, fingerprint.finish()))
        });

        let inputs = mixer.pipeline(scope, &render_edl, chunk_sec, cancel);
        let (mut head, mut head_sec) = (Vec::new(), 0.0f64);
        let rendered = (|| -> Result<()> {
            while cur < total_sec {
                if cancel.load(Ordering::Relaxed) {
                    bail!("exportação cancelada pelo usuário");
                }

                let win = (total_sec - cur).min(chunk_sec);
                let frames = if let Some(plan) = &plan {
                    let rate = f64::from(opts.sample_rate);
                    let first_frame = (cur * rate).round() as u64;
                    if first_frame >= plan.tail + plan.overlap {
                        loop_tail = None;
                    }
                    plan.render(first_frame, (win * rate).round() as usize,
                        util::db_to_lin(edl.true_peak_max_dbtp - 0.25),
                        |first, frames| loop_tail.as_mut().ok_or_else(|| anyhow!("a cauda do loop já terminou"))?
                            .read(&render_edl, cal_gain, first, frames),
                        // Pedidos em sequência desde o quadro 0; os blocos do mixer têm outro alinhamento.
                        |_, frames| {
                            while head.len() < frames {
                                let step = (total_sec - head_sec).min(chunk_sec);
                                head.extend(mixer.streamed(&render_edl, head_sec, step, cal_gain, false, &inputs)?);
                                head_sec += step;
                            }
                            Ok(head.drain(..frames).collect())
                        })?
                } else {
                    mixer.streamed(&render_edl, cur, win, cal_gain, true, &inputs)?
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
    let mut readings=std::thread::scope(|scope| {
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
    let mut warnings = Vec::new();
    for (file, reading) in files.iter_mut().zip(&mut readings) {
        let limit = edl.true_peak_max_dbtp + PEAK_TOLERANCE_DB;
        let mut failure = None;
        if reading.true_peak_dbtp > limit && file.format != "wav" {
            on_progress(ExportProgress {
                stage: "measurement".into(), percent: 99., speed_x: 0., eta_sec: total_sec / 100.,
                message: format!("Ajustando o pico do {}", file.format.to_uppercase()),
            });
            match contain_peak(file, reading, edl.true_peak_max_dbtp, cancel) {
                Ok(()) => {}
                Err(error) if cancel.load(Ordering::Relaxed) => return Err(error),
                Err(error) => failure = Some(error),
            }
        }
        if reading.true_peak_dbtp > limit {
            let reason = failure.map(|error| format!(" O ajuste automático falhou: {error}")).unwrap_or_default();
            warnings.push(format!("{} com pico de {:.2} dBTP, acima do teto de {:.1}.{reason}",
                file.format.to_uppercase(), reading.true_peak_dbtp, edl.true_peak_max_dbtp));
        }
    }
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
        warnings,
        fingerprint,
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
        let mut export = CompressedExport::start(&ffmpeg, path.clone(), "m4a", 48000, "Chuva", None, -1.0).unwrap();
        let frames: Vec<[f32; 2]> = (0..48000).map(|i| {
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

    fn wavs_in(dir: &Path) -> Vec<String> {
        walkdir::WalkDir::new(dir).into_iter().flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".wav") || name.ends_with(".part")).collect()
    }

    /// Exporta 60 s de `sound` nos três formatos e devolve as medições finais.
    fn export_all(name: &str, target_lufs: f64, sound: &[[f32; 2]]) -> Option<ExportDone> {
        util::find_ffmpeg()?;
        let dir = crate::uniqueness::tests::tempfile_dir(name);
        let vault = dir.join("acervo");
        write_standard_wav16(&vault.join("chuva/rain.wav"), 48000, sound, 1).unwrap();
        let roots = [vault.to_string_lossy().into_owned()];
        let db = dir.join("catalog.sqlite");
        crate::catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let clip: String = rusqlite::Connection::open(&db).unwrap()
            .query_row("SELECT clip_id FROM vfx_files", [], |row| row.get(0)).unwrap();
        let mut edl = crate::uniqueness::tests::make_edl(name, &clip, 0.0, 60.0);
        edl.total_duration_sec = 60;
        edl.target_lufs = target_lufs;
        let opts = ExportOptions { wav: true, mp3: true, m4a: true, bit_depth: 24, sample_rate: 48000, output_dir: None, loop_tail_seconds: None, copy_sources: false };
        let done = export_project(&edl, "Título", name, None, &db, &roots, &dir.join("saida"), &opts, &AtomicBool::new(false), |_| {}).unwrap();
        println!("{name}: {:?} {:?}", done.readings, done.warnings);
        assert_eq!(done.readings.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
        Some(done)
    }

    fn noise(seconds: u32) -> Vec<[f32; 2]> {
        use rand::{Rng, SeedableRng};
        let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(9);
        // Ruído escurecido, como a chuva: ruído branco perde volume no corte de 20 kHz do MP3.
        let mut low = [0.0f32; 2];
        (0..48000 * seconds).map(|_| {
            low = low.map(|v| v + 0.25 * (rng.gen_range(-0.4f32..0.4) - v));
            low
        }).collect()
    }

    /// Pior caso para a proporção: uma camada só, sem MP3. Um vídeo real mistura várias.
    #[test]
    fn fingerprint_costs_under_one_percent_of_the_export() {
        let dir = crate::uniqueness::tests::tempfile_dir("custo");
        let vault = dir.join("acervo");
        let sound = noise(60);
        write_standard_wav16(&vault.join("chuva/rain.wav"), 48000, &sound, 1).unwrap();
        let roots = [vault.to_string_lossy().into_owned()];
        let db = dir.join("catalog.sqlite");
        crate::catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let clip: String = rusqlite::Connection::open(&db).unwrap()
            .query_row("SELECT clip_id FROM vfx_files", [], |row| row.get(0)).unwrap();
        let mut edl = crate::uniqueness::tests::make_edl("custo", &clip, 0.0, 60.0);
        edl.total_duration_sec = 1200;
        let opts = ExportOptions { wav: true, mp3: false, m4a: false, bit_depth: 24, sample_rate: 48000, output_dir: None, loop_tail_seconds: None, copy_sources: false };
        let done = export_project(&edl, "Custo", "custo", None, &db, &roots, &dir.join("saida"), &opts, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(done.fingerprint.len(), 40 * 36);
        let clock = std::time::Instant::now();
        let mut maker = crate::fingerprint::Fingerprinter::new(48000);
        for _ in 0..20 { sound.chunks(96000).for_each(|part| maker.push(part)); }
        assert_eq!(maker.finish().len(), done.fingerprint.len());
        let cost = clock.elapsed().as_secs_f64() / done.elapsed_sec;
        println!("impressão digital: {:.3}% de {} s", cost * 100.0, done.elapsed_sec);
        assert!(cost < 0.01, "{cost}");

        // O relatório mostra o vídeo exportado mais parecido.
        let bundle = dir.join("projeto");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("edl.json"), serde_json::to_vec(&edl).unwrap()).unwrap();
        std::fs::write(bundle.join("report.json"), r#"{"summary_md":"","layers_breakdown":[],"qa_badge":null,"audition_bookmarks":[]}"#).unwrap();
        let twin = crate::uniqueness::tests::make_edl("gemeo", &clip, 0.0, 60.0);
        crate::uniqueness::record_publication(&db, "Vídeo gêmeo", &twin, "canal").unwrap();
        crate::uniqueness::set_acoustic_fingerprint(&db, "gemeo", &done.fingerprint).unwrap();
        assert!(crate::project::record_export_measurement(&bundle, &edl, &done, &db, &roots).unwrap());
        let report = std::fs::read_to_string(bundle.join("report.md")).unwrap();
        assert!(report.contains("Similaridade acústica final: 100.0% (vs Vídeo gêmeo)"), "{report}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn calm_audio_keeps_its_loudness_in_every_format() {
        let Some(done) = export_all("calmo", -19.5, &noise(60)) else { return };
        for r in &done.readings {
            assert!((r.integrated_lufs + 19.5).abs() <= 0.2 && r.true_peak_dbtp < -6.0, "{r:?}");
        }
        assert!(done.warnings.is_empty());
    }

    #[test]
    fn loud_thunder_stays_under_the_ceiling_in_every_format() {
        let mut sound = noise(60);
        for clap in (0..12).map(|i| (3 + i * 4) * 48000) {
            for (i, frame) in sound[clap..clap + 48000].iter_mut().enumerate() {
                let decay = (-(i as f32) / 9000.0).exp();
                *frame = frame.map(|v| (v * (1.0 + 30.0 * decay) + 0.6 * decay * (i as f32 * 0.011).sin()).clamp(-0.99, 0.99));
            }
        }
        let Some(done) = export_all("trovao", -15.5, &sound) else { return };
        for r in &done.readings {
            assert!((-3.0..=-1.0).contains(&r.true_peak_dbtp), "{r:?}");
        }
        assert!(done.warnings.is_empty());
    }

    /// Ruído branco cortado: o pior caso para o AAC, que passa muito do pico original.
    #[test]
    fn harsh_audio_is_brought_under_the_ceiling() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(3);
        let sound: Vec<[f32; 2]> = (0..48000 * 60).map(|i| {
            let gain = if i / 24000 % 8 == 5 { 6.0 } else { 0.2 };
            [(); 2].map(|_| (gain * rng.gen_range(-1.0f32..1.0)).clamp(-0.99, 0.99))
        }).collect();
        let Some(done) = export_all("aspero", -15.5, &sound) else { return };
        assert!(done.warnings.is_empty() && done.readings.iter().all(|r| r.true_peak_dbtp <= -1.0), "{:?}", done.readings);
    }

    #[test]
    fn lowering_a_compressed_file_keeps_length_title_and_cover() {
        let Some(ffmpeg) = util::find_ffmpeg() else { return };
        let dir = crate::uniqueness::tests::tempfile_dir("ajuste");
        let cover = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/public/bruma.png");
        for format in ["mp3", "m4a"] {
            let path = dir.join(format!("a.{format}"));
            let mut export = CompressedExport::start(&ffmpeg, path.clone(), format, 48000, "Chuva", Some(&cover), -1.0).unwrap();
            let mut sound = vec![[0.0; 2]; 48000];
            for (i, frame) in sound[24000..].iter_mut().enumerate() { *frame = [(i as f32 * 0.13).sin() * 0.5; 2]; }
            export.write(&sound).unwrap();
            let mut file = export.finish().unwrap();
            let read = || crate::decode::decode_window_stereo(&path, 0.0, 2.0, 48000).unwrap();
            let onset = |audio: &[[f32; 2]]| audio.iter().position(|f| f[0].abs() > 0.05).unwrap() as i64;
            let probe = || {
                let out = Command::new(&ffmpeg).args(["-hide_banner", "-i"]).arg(&path).output().unwrap();
                String::from_utf8_lossy(&out.stderr).into_owned()
            };
            let cancel = AtomicBool::new(false);
            let before = (read(), meter::measure(&file, &cancel).unwrap());
            let ceiling = before.1.true_peak_dbtp - 1.0;
            let mut reading = before.1.clone();
            contain_peak(&mut file, &mut reading, ceiling, &cancel).unwrap();
            let after = (read(), meter::measure(&file, &cancel).unwrap());
            assert_eq!(after.1.true_peak_dbtp, reading.true_peak_dbtp);
            assert!((ceiling - 0.6..=ceiling + 0.05).contains(&reading.true_peak_dbtp), "{format} {:?} {reading:?}", before.1);
            assert!((onset(&before.0) - onset(&after.0)).abs() < 60, "{format}: {} -> {}", onset(&before.0), onset(&after.0));
            assert!((before.0.len() as i64 - after.0.len() as i64).abs() <= 2304, "{format}: {} -> {}", before.0.len(), after.0.len());
            let info = probe();
            assert!(info.contains("Chuva") && info.contains("attached pic"), "{info}");
            assert_eq!(file.size_bytes, std::fs::metadata(&path).unwrap().len());
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Tons lisos: qualquer estalo aparece como um salto entre amostras vizinhas.
    #[test]
    fn loop_export_is_seamless_and_uses_the_parallel_pipeline() {
        let dir = crate::uniqueness::tests::tempfile_dir("loop");
        let vault = dir.join("acervo");
        let tone: Vec<[f32; 2]> = (0..48000 * 60).map(|i| {
            let t = i as f32 / 48000.0 * std::f32::consts::TAU;
            [(t * 110.0).sin() * 0.1, (t * 165.0).sin() * 0.1]
        }).collect();
        write_standard_wav16(&vault.join("chuva/rain.wav"), 48000, &tone, 1).unwrap();
        let roots = [vault.to_string_lossy().into_owned()];
        let db = dir.join("catalog.sqlite");
        crate::catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let clip: String = rusqlite::Connection::open(&db).unwrap()
            .query_row("SELECT clip_id FROM vfx_files", [], |row| row.get(0)).unwrap();
        let mut edl = crate::uniqueness::tests::make_edl("loop", &clip, 0.0, 60.0);
        edl.total_duration_sec = 600;
        for id in ["trk_b", "trk_c"] {
            edl.tracks.push(crate::uniqueness::tests::make_track(id, TrackRole::SecondaryTexture, &clip, 0.0, 60.0));
        }
        let opts = ExportOptions { wav: true, mp3: false, m4a: false, bit_depth: 24, sample_rate: 48000, output_dir: None, loop_tail_seconds: Some(180), copy_sources: false };
        let done = export_project(&edl, "Loop", "loop", None, &db, &roots, &dir.join("saida"), &opts, &AtomicBool::new(false), |_| {}).unwrap();
        println!("loop: {} s", done.elapsed_sec);
        assert_eq!(crate::mixer::PIPELINED.get(), 1, "o início do vídeo precisa sair pelo processamento paralelo");
        // PCM de 24 bits no fim do arquivo, depois do cabeçalho RF64.
        let bytes = std::fs::read(&done.files[0].path).unwrap();
        let header = bytes.len() - 600 * 48000 * 6;
        assert!(header < 4096);
        let sample = |b: &[u8]| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.0;
        let audio: Vec<[f32; 2]> = bytes[header..].chunks_exact(6).map(|f| [sample(&f[..3]), sample(&f[3..])]).collect();
        let step = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        let biggest = |part: &[[f32; 2]]| part.windows(2).map(|w| step(w[0], w[1])).fold(0.0, f32::max);
        let usual = biggest(&audio[300 * 48000..360 * 48000]);
        assert!(usual > 0.0005, "o áudio de teste ficou mudo: {usual}");
        // A volta do fim para o começo e a emenda da cauda com o início. Na emenda, dois tons em
        // fase somam até 1,41 vez; um estalo daria um salto várias vezes maior.
        let wrap = step(audio[audio.len() - 1], audio[0]);
        let splice = biggest(&audio[179 * 48000..184 * 48000]);
        assert!(wrap <= usual * 1.2 && splice <= usual * 1.7, "comum {usual}, volta {wrap}, emenda {splice}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancelled_export_leaves_no_wav_behind() {
        let dir = crate::uniqueness::tests::tempfile_dir("cancelar");
        let vault = dir.join("acervo");
        let noise: Vec<[f32; 2]> = (0..48000 * 30u32)
            .map(|i| { let v = (i.wrapping_mul(2654435761) >> 16) as f32 / 65536.0 - 0.5; [v * 0.3, v * 0.2] }).collect();
        write_standard_wav16(&vault.join("chuva/rain.wav"), 48000, &noise, 1).unwrap();
        let roots = [vault.to_string_lossy().into_owned()];
        let db = dir.join("catalog.sqlite");
        crate::catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let clip: String = rusqlite::Connection::open(&db).unwrap()
            .query_row("SELECT clip_id FROM vfx_files", [], |row| row.get(0)).unwrap();
        let mut edl = crate::uniqueness::tests::make_edl("cancelado", &clip, 0.0, 30.0);
        edl.total_duration_sec = 1800;
        let opts = ExportOptions { wav: true, mp3: false, m4a: false, bit_depth: 24, sample_rate: 48000, output_dir: None, loop_tail_seconds: None, copy_sources: false };
        let out = dir.join("saida");
        let cancel = AtomicBool::new(false);
        let during = std::cell::RefCell::new(Vec::new());
        let error = export_project(&edl, "Cancelado", "cancelado", None, &db, &roots, &out, &opts, &cancel, |p| {
            if p.stage == "dual-sink" && !cancel.swap(true, Ordering::Relaxed) {
                assert!(p.percent < 96.0, "o cancelamento precisa cair no meio da renderização");
                *during.borrow_mut() = wavs_in(&out);
            }
        }).err().expect("a exportação deveria ser cancelada");
        assert!(error.to_string().contains("cancelada"), "{error:#}");
        assert_eq!(*during.borrow(), ["cancelado_master.wav.part"]);
        assert!(wavs_in(&out).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unfinished_wav_never_replaces_the_previous_one() {
        let dir = crate::uniqueness::tests::tempfile_dir("wav-parcial");
        let path = dir.join("a.wav");
        let write = |frames: usize| {
            let mut wav = WavRf64Writer::create(&path, 48000, 16, 1).unwrap();
            wav.write_frames(&vec![[0.1, 0.1]; frames]).unwrap();
            wav
        };
        assert_eq!(write(1000).finalize().unwrap(), std::fs::metadata(&path).unwrap().len());
        let before = std::fs::read(&path).unwrap();
        drop(write(500));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(wavs_in(&dir), ["a.wav"]);
        write(2000).finalize().unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > before.len() as u64);
        assert!(WavRf64Writer::create(&dir.join("b.wav"), 48000, 12, 1).is_err());
        assert_eq!(wavs_in(&dir), ["a.wav"]);
        let _ = std::fs::remove_dir_all(dir);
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
                solo: None, meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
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
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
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

