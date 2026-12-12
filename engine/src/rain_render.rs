mod convolution;
mod hybrid;

use crate::dsp::{Biquad, StereoReverb, TruePeakLimiter};
use crate::rain_score::{RainControls, RainEngine, RainScore};
use crate::smart_gain::{rain_target, GainSmoother, MicroTrim, SmartGainModel};
use crate::util::{db_to_lin, find_ffmpeg};
use anyhow::{ensure, Context, Result};
use ebur128::{EbuR128, Mode};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const RATE: u32 = 48_000;
const SR: f64 = RATE as f64;
const BLOCK: usize = 4096;
const SEED: u64 = 0x6175_6469_6f6e_0006;
pub const CABIN_SCORE: &str = include_str!("../../config/partitura-cabana.v6.json");

struct Droplet {
    impact: Biquad,
    envelope: f64,
    decay: f64,
    bubble: f64,
    bubble_decay: f64,
    phase: f64,
    phase_step: f64,
    chirp: f64,
    attack: f64,
    age: u32,
    life: u32,
    pan: (f64, f64),
}

impl Droplet {
    fn next(&mut self, noise: f64) -> (f64, f64) {
        let (filtered, _) = self.impact.process_stereo(noise, 0.0);
        let attack = (self.age as f64 * self.attack).min(1.0);
        let signal = attack * (filtered * self.envelope + self.bubble * self.phase.sin());
        self.envelope *= self.decay;
        self.bubble *= self.bubble_decay;
        self.phase += self.phase_step;
        self.phase_step = (self.phase_step + self.chirp).min(TAU * 0.4);
        self.age += 1;
        (signal * self.pan.0, signal * self.pan.1)
    }
}

#[derive(Default)]
struct ContinuousBedSynth {
    pink: [f64; 3],
    pulse_index: usize,
    pulse_sign: f64,
}

impl ContinuousBedSynth {
    fn next(&mut self, index: u64, rng: &mut ChaCha8Rng) -> f64 {
        let white = rng.gen::<f64>() * 2.0 - 1.0;
        let [a, b, c] = self.pink;
        self.pink = [
            0.99765 * a + white * 0.099046,
            0.96300 * b + white * 0.2965164,
            0.57000 * c + white * 1.0526913,
        ];
        let cell = (index % 24) as usize;
        if cell == 0 {
            self.pulse_index = rng.gen_range(0..24);
            self.pulse_sign = if rng.gen() { 1.0 } else { -1.0 };
        }
        let velvet = if cell == self.pulse_index {
            self.pulse_sign
        } else {
            0.0
        };
        (self.pink.iter().sum::<f64>() + white * 0.1848) * 0.11 + velvet * 0.15
    }
}

struct DropletVoicePool {
    slots: [Option<Droplet>; 128],
    active: usize,
}

impl DropletVoicePool {
    fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            active: 0,
        }
    }

    fn push(&mut self, voice: Droplet) {
        if self.active < self.slots.len() {
            self.slots[self.active] = Some(voice);
            self.active += 1;
        } else if let Some((index, _)) = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                entry
                    .as_ref()
                    .map(|voice| (index, voice.envelope.abs() + voice.bubble.abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            self.slots[index] = Some(voice);
        }
    }

    fn mix(&mut self, rng: &mut ChaCha8Rng) -> [f64; 2] {
        let mut sum = [0.0; 2];
        let mut live = 0;
        for index in 0..self.active {
            let mut voice = self.slots[index].take().expect("voz ativa");
            let (left, right) = voice.next(rng.gen::<f64>() * 2.0 - 1.0);
            sum[0] += left;
            sum[1] += right;
            if voice.age < voice.life {
                self.slots[live] = Some(voice);
                live += 1;
            }
        }
        self.active = live;
        sum
    }
}

struct Generator {
    rng: ChaCha8Rng,
    noise: [ContinuousBedSynth; 2],
    voices: DropletVoicePool,
    arrival: f64,
    frame: u64,
    space: StereoReverb,
    air: Biquad,
    shaping: [Biquad; 3],
}

impl Generator {
    fn new(start_frame: u64, seed: u64) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
            noise: Default::default(),
            voices: DropletVoicePool::new(),
            arrival: 1.0,
            frame: start_frame,
            space: StereoReverb::new(SR, 1.0, 0.55, 0.38, 14.0),
            air: Biquad::identity(),
            shaping: std::array::from_fn(|_| Biquad::identity()),
        }
    }

    fn droplet(&mut self, controls: RainControls) {
        let rain = controls.rainfall;
        let lambda = 4.1 * (1.0 + 80.0 * rain.intensity.powf(2.2)).powf(-0.21);
        let diameter = (0.5 - self.rng.gen::<f64>().max(1e-12).ln() / lambda).min(5.5);
        let center = 4500.0 / diameter;
        let amplitude = 0.005 * diameter.powf(2.5) * controls.environment.drops;
        let wet = rain.wetness;
        let bubble_hz = (3260.0 / (0.25 * diameter)).min(SR * 0.4);
        let phase_step = TAU * bubble_hz / SR;
        let spread = 1.0 - 0.65 * rain.distance;
        let position = (0.5 + spread * self.rng.gen_range(-0.5..0.5)) * FRAC_PI_2;
        let (right, left) = position.sin_cos();
        self.voices.push(Droplet {
            impact: Biquad::peaking(SR, center, 1.8, 16.0),
            envelope: amplitude * (1.0 - 0.55 * wet),
            decay: (-1.0 / (SR * (0.001 + diameter * 0.0015))).exp(),
            bubble: amplitude * 0.42 * wet.powf(1.6),
            bubble_decay: (-1.0 / (SR * (0.005 + 0.024 * wet))).exp(),
            phase: 0.0,
            phase_step,
            chirp: phase_step * self.rng.gen_range(10.0..40.0) / SR,
            attack: 1.0 / (SR * (0.0002 + 0.0148 * rain.distance)),
            age: 0,
            life: (SR * (0.024 + 0.048 * wet)) as u32,
            pan: (left, right),
        });
    }

    fn excite(
        &mut self,
        controls: RainControls,
        event_chance: f64,
        bed_gain: f64,
    ) -> ([f64; 2], [f64; 2]) {
        self.arrival -= event_chance;
        while self.arrival <= 0.0 {
            self.arrival -= self.rng.gen::<f64>().max(1e-12).ln();
            self.droplet(controls);
        }
        let bed_l = self.noise[0].next(self.frame, &mut self.rng) * bed_gain;
        let bed_r = self.noise[1].next(self.frame, &mut self.rng) * bed_gain;
        ([bed_l, bed_r], self.voices.mix(&mut self.rng))
    }

    fn process(&mut self, controls: RainControls, output: &mut [[f64; 2]]) {
        let time = self.frame as f64 / SR;
        let rain = controls.rainfall;
        let speed = 0.5 * 10f64.powf(3.3 * rain.density);
        let event_chance = speed.min(180.0) / SR;
        let bed_gain = 0.12 + 0.28 * rain.density + 0.2 * (speed / 1000.0);
        let flutter_db = 1.25 * (TAU * 0.031 * time).sin()
            + 0.8 * (TAU * 0.079 * time + 0.8).sin()
            + 0.45 * (TAU * 0.193 * time + 2.0).sin();
        let bed_gain = bed_gain * db_to_lin(flutter_db);
        let close_gain = (1.0 - rain.distance).powf(1.8);
        let send = 0.15 + 0.85 * rain.distance.powf(0.8);
        let (space_gain, distant_gain) =
            ((controls.environment.blend + 1.0) * 0.5 * FRAC_PI_2).sin_cos();
        self.air.retune(Biquad::lowpass(
            SR,
            19000.0 * 0.09f64.powf(rain.distance),
            0.707,
        ));
        for (filter, next) in self
            .shaping
            .iter_mut()
            .zip(hybrid::spectral_filters(controls.spectral))
        {
            filter.retune(next);
        }

        for frame in output {
            let ([bed_l, bed_r], [drop_l, drop_r]) = self.excite(controls, event_chance, bed_gain);
            let diffuse_l = (bed_l + drop_l * 0.5) * send;
            let diffuse_r = (bed_r + drop_r * 0.5) * send;
            let (reflected_l, reflected_r) = self.space.process_stereo(diffuse_l, diffuse_r);
            let (mut l, mut r) = self.air.process_stereo(
                (bed_l * 0.5 + drop_l) * close_gain
                    + bed_l * distant_gain
                    + (reflected_l - diffuse_l) * space_gain,
                (bed_r * 0.5 + drop_r) * close_gain
                    + bed_r * distant_gain
                    + (reflected_r - diffuse_r) * space_gain,
            );
            for filter in &mut self.shaping {
                (l, r) = filter.process_stereo(l, r);
            }
            *frame = [l, r];
            self.frame += 1;
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFormat {
    Flac,
    M4a,
    Mp3,
}

impl AudioFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Mp3 => "mp3",
        }
    }

    fn encoder(self) -> &'static [&'static str] {
        match self {
            Self::Flac => &["-c:a", "flac"],
            Self::M4a => &["-c:a", "aac", "-b:a", "320k"],
            Self::Mp3 => &["-c:a", "libmp3lame", "-b:a", "320k"],
        }
    }
}

#[derive(Serialize)]
pub struct RainSample {
    pub path: PathBuf,
    pub start_seconds: f64,
    pub duration_seconds: f64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub smart_gain: bool,
    pub engine: RainEngine,
    pub assets_used: Vec<hybrid::AssetUse>,
    pub peak_dbfs: [f32; 2],
    pub rms_dbfs: [f32; 2],
}

pub fn previews(score: &RainScore, destination: &Path) -> Result<Vec<RainSample>> {
    previews_with_library(score, destination, &[])
}

pub fn previews_with_library(
    score: &RainScore,
    destination: &Path,
    roots: &[String],
) -> Result<Vec<RainSample>> {
    let scene = prepare(score, roots)?;
    std::fs::create_dir_all(destination)?;
    let length = (score.duration_seconds / 3.0).min(15.0);
    let latest = score.duration_seconds - length;
    [
        0.0,
        (score.duration_seconds * 0.1)
            .max(length)
            .min(latest - length),
        (score.duration_seconds * 0.5).max(length * 2.0).min(latest),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, start)| {
        render_prepared(
            score,
            &destination.join(format!("previa-{}.flac", index + 1)),
            start,
            length,
            AudioFormat::Flac,
            scene.as_ref(),
            None,
            &mut |_| Ok(()),
        )
    })
    .collect()
}

pub fn render(
    score: &RainScore,
    output: &Path,
    start: f64,
    seconds: f64,
    format: AudioFormat,
) -> Result<RainSample> {
    render_with_library(score, output, start, seconds, format, &[])
}

pub fn render_with_library(
    score: &RainScore,
    output: &Path,
    start: f64,
    seconds: f64,
    format: AudioFormat,
    roots: &[String],
) -> Result<RainSample> {
    render_library_progress(score, output, start, seconds, format, roots, |_| Ok(()))
}

pub fn render_library_progress(
    score: &RainScore,
    output: &Path,
    start: f64,
    seconds: f64,
    format: AudioFormat,
    roots: &[String],
    mut progress: impl FnMut(f64) -> Result<()>,
) -> Result<RainSample> {
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    crate::security::check_output_dir(&std::fs::canonicalize(parent)?, roots)?;
    progress(0.0)?;
    let scene = prepare(score, roots)?;
    render_prepared(
        score,
        output,
        start,
        seconds,
        format,
        scene.as_ref(),
        None,
        &mut progress,
    )
}

pub fn render_looped_library_progress(
    score: &RainScore,
    output: &Path,
    roots: &[String],
    tail_seconds: u32,
    mut progress: impl FnMut(f64) -> Result<()>,
) -> Result<RainSample> {
    ensure!(matches!(tail_seconds, 180 | 300), "Escolha 3 ou 5 minutos para o loop.");
    let parent = output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    crate::security::check_output_dir(&std::fs::canonicalize(parent)?, roots)?;
    progress(0.0)?;
    let scene = prepare(score, roots)?;
    render_prepared(score, output, 0.0, score.duration_seconds, AudioFormat::Flac, scene.as_ref(),
        Some(tail_seconds), &mut progress)
}

fn prepare(score: &RainScore, roots: &[String]) -> Result<Option<hybrid::Prepared>> {
    if score.engine == RainEngine::Hybrid {
        ensure!(
            !roots.is_empty() || score.selected_assets.paths().is_empty(),
            "Configure uma pasta de acervo para a partitura híbrida."
        );
        Ok(Some(hybrid::Prepared::load(score, roots)?))
    } else {
        Ok(None)
    }
}

fn render_prepared(
    score: &RainScore,
    output: &Path,
    start: f64,
    seconds: f64,
    format: AudioFormat,
    scene: Option<&hybrid::Prepared>,
    loop_tail_seconds: Option<u32>,
    progress: &mut dyn FnMut(f64) -> Result<()>,
) -> Result<RainSample> {
    ensure!(
        start >= 0.0 && seconds > 0.0 && start + seconds <= score.duration_seconds + 1e-9,
        "Intervalo fora da partitura."
    );
    ensure!(!output.exists(), "Já existe um arquivo com esse nome.");
    let extension = format.extension();
    ensure!(
        output.extension().and_then(|ext| ext.to_str()) == Some(extension),
        "Use a extensão .{extension}."
    );
    let temp = output.with_file_name(format!(".audion-{}.{}", uuid::Uuid::new_v4(), extension));
    let ffmpeg = find_ffmpeg().context("FFmpeg não encontrado.")?;
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-n",
            "-f",
            "f32le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-i",
            "pipe:0",
        ])
        .args(format.encoder())
        .arg(&temp)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("Falha ao abrir o FFmpeg")?;
    let stdin = child.stdin.take().expect("pipe do FFmpeg");
    let mut writer = BufWriter::with_capacity(BLOCK * 8, stdin);
    let mut bytes = Vec::with_capacity(BLOCK * 8);
    let result = if let Some(tail_seconds) = loop_tail_seconds {
        let tail_path = temp.with_extension("tail.f32");
        let result = write_looped_stream(score, scene, seconds, tail_seconds, &tail_path, progress,
            |frames| write_float_frames(&mut writer, &mut bytes, frames));
        let _ = std::fs::remove_file(tail_path);
        result
    } else {
        write_stream(score, start, seconds, scene, None, true, progress,
            |frames| write_float_frames(&mut writer, &mut bytes, frames))
    }.and_then(|metrics| { writer.flush()?; Ok(metrics) });
    drop(writer);
    if result.is_err() {
        let _ = child.kill();
    }
    let finish = (|| -> Result<RainSample> {
        let status = child.wait_with_output()?;
        if !status.status.success()
            && !status.stderr.is_empty()
            && result
                .as_ref()
                .err()
                .is_none_or(|error| error.downcast_ref::<std::io::Error>().is_some())
        {
            anyhow::bail!("FFmpeg: {}", String::from_utf8_lossy(&status.stderr).trim());
        }
        let (integrated_lufs, true_peak_dbtp, peak_dbfs, rms_dbfs) = result?;
        ensure!(status.status.success(), "FFmpeg terminou com erro.");
        // O link publica o arquivo pronto e falha se outro render já usou o nome.
        std::fs::hard_link(&temp, output)
            .context("Não foi possível publicar o áudio no destino")?;
        Ok(RainSample {
            path: output.to_path_buf(),
            start_seconds: start,
            duration_seconds: seconds,
            integrated_lufs,
            true_peak_dbtp,
            smart_gain: score.smart_gain,
            engine: score.engine,
            assets_used: scene.map(|x| x.used.clone()).unwrap_or_default(),
            peak_dbfs,
            rms_dbfs,
        })
    })();
    let _ = std::fs::remove_file(&temp);
    finish
}

type StreamMetrics = (f64, f64, [f32; 2], [f32; 2]);

#[cfg(test)]
#[test]
fn procedural_loop_preserves_actual_samples_across_the_wrap() -> Result<()> {
    let mut score = RainScore::parse(CABIN_SCORE)?;
    score.engine = RainEngine::Procedural;
    score.smart_gain = false;
    score.duration_seconds = 6.3;
    let total = (score.duration_seconds * SR).round() as u64;
    let plan = crate::loop_export::LoopPlan::new(total, RATE, 180);
    let mut source = Vec::new();
    write_stream(&score, 0.0, score.duration_seconds, None, None, false, &mut |_| Ok(()), |frames| {
        source.extend_from_slice(frames); Ok(())
    })?;
    let path = std::env::temp_dir().join(format!("audion-test-loop-{}.f32", uuid::Uuid::new_v4()));
    let mut result = Vec::new();
    let rendered = write_looped_stream(&score, None, score.duration_seconds, 180, &path, &mut |_| Ok(()), |frames| {
        result.extend_from_slice(frames); Ok(())
    });
    let _ = std::fs::remove_file(&path);
    rendered?;
    assert_eq!(result.len(), total as usize);
    assert_eq!(result.first(), source.get(plan.cut as usize));
    assert_eq!(&result[result.len() - 128..], &source[plan.cut as usize - 128..plan.cut as usize]);
    Ok(())
}

fn write_float_frames(writer: &mut impl Write, bytes: &mut Vec<u8>, frames: &[[f32; 2]]) -> Result<()> {
    bytes.clear();
    for sample in frames.as_flattened() { bytes.extend_from_slice(&sample.to_le_bytes()); }
    writer.write_all(bytes)?;
    Ok(())
}

fn write_looped_stream(
    score: &RainScore, scene: Option<&hybrid::Prepared>, seconds: f64, tail_seconds: u32,
    tail_path: &Path, progress: &mut dyn FnMut(f64) -> Result<()>,
    mut emit: impl FnMut(&[[f32; 2]]) -> Result<()>,
) -> Result<StreamMetrics> {
    use crate::loop_export::LoopPlan;
    let plan = LoopPlan::new((seconds * SR).round() as u64, RATE, tail_seconds);
    let origin = plan.cut.saturating_sub(5);
    let mut file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(tail_path)?;
    let mut cursor = 0_u64;
    let mut bytes = Vec::with_capacity(BLOCK * 8);
    write_stream(score, 0.0, seconds, scene, None, false, &mut |part| progress(part * 0.5), |frames| {
        let skip = origin.saturating_sub(cursor).min(frames.len() as u64) as usize;
        cursor += frames.len() as u64;
        if skip < frames.len() { write_float_frames(&mut file, &mut bytes, &frames[skip..])?; }
        Ok(())
    })?;
    let mut read_tail = |first: u64, count: usize| -> Result<Vec<[f32; 2]>> {
        ensure!(first >= origin, "Posição da cauda fora do arquivo temporário.");
        file.seek(SeekFrom::Start((first - origin) * 8))?;
        bytes.resize(count * 8, 0);
        file.read_exact(&mut bytes)?;
        let sample = |word: &[u8]| f32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        Ok(bytes.chunks_exact(8).map(|frame| [sample(&frame[..4]), sample(&frame[4..])]).collect())
    };
    let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::HISTOGRAM | Mode::TRUE_PEAK)?;
    let mut energy = [0.0; 2];
    let mut output = |frames: &[[f32; 2]]| -> Result<()> {
        emit(frames)?;
        meter.add_frames_f32(frames.as_flattened())?;
        for frame in frames {
            for (accumulator, sample) in energy.iter_mut().zip(frame) {
                *accumulator += f64::from(*sample).powi(2);
            }
        }
        Ok(())
    };
    let ceiling = db_to_lin(-1.25);
    let mut position = 0_u64;
    while position < plan.tail {
        progress(0.5 + position as f64 / plan.tail as f64 * 0.02)?;
        let count = (plan.tail - position).min(BLOCK as u64) as usize;
        output(&plan.render(position, count, ceiling, &mut read_tail, |_, _| unreachable!())?)?;
        position += count as u64;
    }
    let mut head_at = 0_u64;
    write_stream(score, 0.0, seconds, scene, Some(plan.cut), false, &mut |part| progress(0.52 + part * 0.48), |frames| {
        if head_at < plan.overlap {
            let blended = plan.render(plan.tail + head_at, frames.len(), ceiling, &mut read_tail, |_, count| {
                Ok(frames[..count].to_vec())
            })?;
            output(&blended)?;
        } else {
            output(frames)?;
        }
        head_at += frames.len() as u64;
        Ok(())
    })?;
    let peak = [meter.true_peak(0)?, meter.true_peak(1)?];
    let peaks = peak.map(|value| 20.0 * value.max(1e-6).log10());
    let rms = energy.map(|value| (10.0 * (value / plan.total as f64).max(1e-12).log10()) as f32);
    Ok((meter.loudness_global()?.max(-120.0), peaks[0].max(peaks[1]), peaks.map(|value| value as f32), rms))
}

fn write_stream(
    score: &RainScore,
    start: f64,
    seconds: f64,
    scene: Option<&hybrid::Prepared>,
    limit: Option<u64>,
    fade_edges: bool,
    progress: &mut dyn FnMut(f64) -> Result<()>,
    mut emit: impl FnMut(&[[f32; 2]]) -> Result<()>,
) -> Result<StreamMetrics> {
    let start_frame = (start * SR).round() as u64;
    let frames = (seconds * SR).round() as u64;
    let stop = limit.unwrap_or(frames).min(frames);
    let mut buffer = vec![[0.0; 2]; BLOCK];
    let mut samples = vec![0.0f32; BLOCK * 2];
    let mut generator = Generator::new(start_frame, SEED ^ start_frame);
    let mut pipeline = scene
        .cloned()
        .map(|x| hybrid::Pipeline::new(x, score, start_frame));
    let block_size = if pipeline.is_some() {
        convolution::FRAMES
    } else {
        BLOCK
    };
    let model = if score.smart_gain {
        Some(
            SmartGainModel::parse(include_str!("../../config/smart-gain-procedural.v1.json"))
                .context("Falha ao carregar o Smart Gain procedural")?,
        )
    } else {
        None
    };
    let mut smoother = GainSmoother::default();
    let mut trim = MicroTrim::default();
    let mut legacy_gain_db = 0.0;
    let mut hybrid_gain = 0.0;
    let first = score.controls_at(start);
    let mut model_reference = 0.0;
    if let (Some(model), Some(scene)) = (&model, scene) {
        let mut calibration = hybrid::Pipeline::new(scene.clone(), score, start_frame);
        let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK)?;
        for _ in 0..((RATE as usize * 2).div_ceil(block_size)) {
            let stems = calibration.prepare_stems()?;
            calibration.process(first, &stems, &mut buffer[..block_size]);
            meter.add_frames_f64(buffer[..block_size].as_flattened())?;
        }
        let peak_db = 20.0
            * meter
                .true_peak(0)?
                .max(meter.true_peak(1)?)
                .max(1e-9)
                .log10();
        hybrid_gain = crate::smart_gain::safe_training_gain(
            rain_target(first, score.target_lufs),
            meter.loudness_global()?,
            peak_db,
        );
        model_reference = model.predict(first, score.target_lufs);
    }
    let master = if scene.is_some() {
        db_to_lin(score.hybrid.master.volume_db)
    } else {
        1.0
    };
    let mut peak_display = [-36.0_f32; 2];
    let mut rms_display = [-36.0_f32; 2];
    if model.is_none() && scene.is_none() {
        let mut calibration = Generator::new(start_frame, SEED ^ start_frame);
        let mut reference = EbuR128::new(2, RATE, Mode::I)?;
        for _ in 0..(RATE as usize * 3).div_ceil(BLOCK) {
            let controls = score.controls_at((calibration.frame as f64 + BLOCK as f64 * 0.5) / SR);
            calibration.process(controls, &mut buffer);
            reference.add_frames_f64(buffer.as_flattened())?;
        }
        let measured = reference.loudness_global()?;
        if measured.is_finite() {
            legacy_gain_db = (score.target_lufs - measured).clamp(-30.0, 36.0);
        }
    }
    let mut feedback = EbuR128::new(2, RATE, Mode::M)?;
    feedback.set_max_window(10_000)?;
    let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::HISTOGRAM | Mode::TRUE_PEAK)?;
    let mut limiter = TruePeakLimiter::new(
        SR,
        if score.smart_gain || scene.is_some() {
            -1.15
        } else {
            -1.0
        },
    );
    let mut position = 0;
    let mut next_progress = 0;
    while position < stop {
        if position >= next_progress {
            progress(position as f64 / stop as f64)?;
            next_progress = position + RATE as u64;
        }
        let count = ((frames - position).min(block_size as u64)) as usize;
        let emit_count = ((stop - position).min(count as u64)) as usize;
        let controls =
            score.controls_at((start_frame as f64 + position as f64 + count as f64 * 0.5) / SR);
        let dt = count as f64 / SR;
        let measured = if position >= RATE as u64 * 10 {
            Some(feedback.loudness_window(10_000)?)
        } else {
            None
        };
        let (gain_start, gain_end) = if let Some(model) = &model {
            let target = rain_target(controls, score.target_lufs);
            if let Some(measured) = measured {
                let activity = 0.6 * controls.rainfall.density + 0.4 * controls.rainfall.intensity;
                trim.update(
                    target - measured,
                    dt,
                    activity >= 0.14 && measured > -50.0 && measured > target - 14.0,
                );
            }
            let prediction = model.predict(controls, score.target_lufs);
            let gain = if scene.is_some() {
                hybrid_gain + (prediction - model_reference).clamp(-6.0, 6.0)
            } else {
                prediction
            };
            smoother.block((gain + trim.db).clamp(-24.0, 24.0), dt)
        } else if scene.is_some() {
            (1.0, 1.0)
        } else {
            let previous = legacy_gain_db;
            if let Some(measured) = measured.filter(|value| value.is_finite()) {
                let step = 0.05 * dt;
                let error = score.target_lufs - measured;
                legacy_gain_db =
                    (legacy_gain_db + (error * 0.1).clamp(-step, step)).clamp(-30.0, 36.0);
            }
            (db_to_lin(previous), db_to_lin(legacy_gain_db))
        };
        if let Some(pipeline) = &mut pipeline {
            let stems = pipeline.prepare_stems()?;
            pipeline.process(controls, &stems, &mut buffer[..count]);
        } else {
            generator.process(controls, &mut buffer[..count]);
        }
        let chunk = &mut buffer[..count];
        for (index, frame) in chunk.iter_mut().enumerate() {
            let i = position + index as u64;
            let fade = if fade_edges { (i.min(frames - i - 1) as f64 / (0.12 * SR)).min(1.0) } else { 1.0 };
            let gain = (gain_start + (gain_end - gain_start) * index as f64 / count as f64)
                * master
                * fade;
            frame[0] *= gain;
            frame[1] *= gain;
        }
        limiter.process(chunk);
        let mut peak = [0.0_f64; 2];
        let mut energy = [0.0_f64; 2];
        for frame in chunk.iter() {
            for c in 0..2 {
                peak[c] = peak[c].max(frame[c].abs());
                energy[c] += frame[c] * frame[c];
            }
        }
        for c in 0..2 {
            let peak_db = (20.0 * peak[c].max(1e-8).log10()) as f32;
            let rms_db = (10.0 * (energy[c] / count as f64).max(1e-16).log10()) as f32;
            peak_display[c] = peak_db
                .max(peak_display[c] - 20.0 * dt as f32)
                .clamp(-36.0, 0.0);
            let blend = 1.0 - (-dt / 0.14).exp() as f32;
            rms_display[c] = (rms_display[c] + (rms_db - rms_display[c]) * blend).clamp(-36.0, 0.0);
        }
        let samples = &mut samples[..count * 2];
        for (sample, value) in samples.iter_mut().zip(chunk.as_flattened()) {
            *sample = *value as f32;
        }
        feedback.add_frames_f32(samples)?;
        meter.add_frames_f32(samples)?;
        emit(&samples.as_chunks::<2>().0[..emit_count])?;
        position += count as u64;
    }
    progress(1.0)?;
    let peak = meter.true_peak(0)?.max(meter.true_peak(1)?);
    Ok((
        meter.loudness_global()?.max(-120.0),
        20.0 * peak.max(1e-6).log10(),
        peak_display,
        rms_display,
    ))
}

/// Mede o gerador bruto, com os filtros e a ambiência do mesmo motor da exportação.
pub(crate) fn measure_training_input(controls: RainControls, seed: u64) -> Result<(f64, f64)> {
    let mut generator = Generator::new(0, seed);
    let mut meter = EbuR128::new(2, RATE, Mode::I | Mode::TRUE_PEAK)?;
    let mut buffer = vec![[0.0; 2]; BLOCK];
    for (length, measure) in [(RATE as usize / 2, false), (RATE as usize * 4, true)] {
        let mut remaining = length;
        while remaining > 0 {
            let count = remaining.min(BLOCK);
            let chunk = &mut buffer[..count];
            generator.process(controls, chunk);
            if measure {
                meter.add_frames_f64(chunk.as_flattened())?;
            }
            remaining -= count;
        }
    }
    let peak = meter.true_peak(0)?.max(meter.true_peak(1)?);
    Ok((meter.loudness_global()?, 20.0 * peak.max(1e-9).log10()))
}
