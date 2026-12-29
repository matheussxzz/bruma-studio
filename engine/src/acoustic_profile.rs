use crate::{catalog, decode, security};
use anyhow::{ensure, Result};
use ebur128::{EbuR128, Mode};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::path::Path;

const RATE: u32 = 48_000;
const FFT_SIZE: usize = 2048;
const HOP: usize = FFT_SIZE / 2;
const REVISION: i64 = 2;

#[derive(Serialize, Deserialize)]
pub struct AcousticProfile {
    pub spectral_centroid_hz: f64,
    pub onset_density_hz: f64,
    pub sampled_lufs: Option<f64>,
    pub crest_factor_db: f64,
    pub band_rms_dbfs: [f64; 3],
    pub surface_band_rms_dbfs: Option<[f64; 3]>,
    pub distant_fir: Vec<f32>,
    pub surface_response: Option<Vec<[f32; 2]>>,
}

#[derive(Default, Serialize)]
pub struct IndexReport {
    pub analyzed: usize,
    pub reused: usize,
    pub failed: Vec<String>,
}

/// Estende o catálogo existente sem alterar registros ou IDs da biblioteca.
pub fn index_profiles(db: &Path, roots: &[String]) -> Result<IndexReport> {
    let conn = catalog::init_db(db)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS acoustic_profiles_v6 (
            clip_id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            profile_json TEXT NOT NULL
        );",
    )?;
    let mut statement = conn.prepare(
        "SELECT v.clip_id, v.root_folder, v.rel_path, v.duration_sec, a.revision
         FROM vfx_files v LEFT JOIN acoustic_profiles_v6 a ON a.clip_id = v.clip_id
         ORDER BY v.clip_id",
    )?;
    let clips = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut report = IndexReport::default();
    for (id, root, relative, duration, revision) in clips {
        if !roots.contains(&root) {
            continue;
        }
        if revision == Some(REVISION) {
            report.reused += 1;
            continue;
        }
        let profile = security::resolve_vault_file(&root, &relative, roots)
            .and_then(|file| analyze(&file, duration));
        match profile {
            Ok(profile) => {
                conn.execute(
                    "INSERT INTO acoustic_profiles_v6 (clip_id, revision, profile_json)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(clip_id) DO UPDATE SET
                         revision = excluded.revision, profile_json = excluded.profile_json",
                    params![id, REVISION, serde_json::to_string(&profile)?],
                )?;
                report.analyzed += 1;
            }
            Err(error) => report.failed.push(format!("{relative}: {error:#}")),
        }
    }
    Ok(report)
}

pub(crate) fn analyze(path: &Path, duration: f64) -> Result<AcousticProfile> {
    let mut measure = EbuR128::new(2, RATE, Mode::I)?;
    let mut spectral_power = vec![0.0; HOP + 1];
    let mut buffer = vec![[0.0; 2]; FFT_SIZE];
    let window: Vec<_> = (0..FFT_SIZE)
        .map(|n| 0.5 - 0.5 * (TAU * n as f64 / (FFT_SIZE - 1) as f64).cos())
        .collect();
    let windows: &[f64] = if duration > 12.0 {
        &[0.08, 0.46, 0.8]
    } else {
        &[0.0]
    };
    let length = if windows.len() > 1 { 4.0 } else { duration };
    let mut total = 0usize;
    let mut squares = 0.0;
    let mut band_squares = [0.0; 3];
    let mut peak = 0.0f64;
    let mut estimated_onsets = 0;
    let mut response = None;
    let mut highest_contrast = 3.0f64;
    for &offset in windows {
        let frames =
            decode::decode_window_stereo(path, (duration - length) * offset, length, RATE)?;
        if frames.is_empty() {
            continue;
        }
        measure.add_frames_f32(frames.as_flattened())?;
        for (accumulator, energy) in band_squares.iter_mut().zip(band_energies(&frames)) {
            *accumulator += energy;
        }
        for sample in frames.as_flattened().iter().map(|&x| x as f64) {
            squares += sample * sample;
            peak = peak.max(sample.abs());
        }
        total += frames.len();
        let mut average: f64 = 0.0;
        let mut last_onset = 0;
        for (index, frame) in frames.chunks(HOP).enumerate() {
            let energy = frame
                .iter()
                .map(|[l, r]| (*l as f64).powi(2) + (*r as f64).powi(2))
                .sum::<f64>()
                / (frame.len() * 2) as f64;
            let contrast = energy / average.max(1e-9f64);
            if index > 4 && index > last_onset + 2 && contrast > 3.0 && energy > 1e-7 {
                estimated_onsets += 1;
                last_onset = index;
                if contrast > highest_contrast {
                    let strongest = frame
                        .iter()
                        .enumerate()
                        .max_by(|(_, a), (_, b)| {
                            a[0].abs()
                                .max(a[1].abs())
                                .total_cmp(&b[0].abs().max(b[1].abs()))
                        })
                        .map(|(index, _)| index)
                        .unwrap_or(0);
                    let start = index * HOP + strongest;
                    let end = (start + RATE as usize / 10).min(frames.len());
                    if end - start >= RATE as usize / 20 {
                        highest_contrast = contrast;
                        response = Some(response_window(&frames[start..end]));
                    }
                }
            }
            average = 0.90 * average + 0.10 * energy;
        }

        // Welch estéreo: média da potência dos canais, sem cancelamento por soma mono.
        for start in (0..frames.len()).step_by(HOP) {
            if start > 0 && start + FFT_SIZE > frames.len() {
                break;
            }
            for channel in 0..2 {
                buffer.fill([0.0; 2]);
                for ((sample, source), weight) in
                    buffer.iter_mut().zip(&frames[start..]).zip(&window)
                {
                    sample[0] = source[channel] as f64 * weight;
                }
                fft(&mut buffer, false);
                for (power, &[real, imag]) in spectral_power.iter_mut().zip(&buffer) {
                    *power += real * real + imag * imag;
                }
            }
        }
    }
    ensure!(
        total > 0 && squares.is_finite() && squares > 1e-12,
        "Áudio vazio, silencioso ou inválido."
    );
    let bin_hz = RATE as f64 / FFT_SIZE as f64;
    let total_power = spectral_power.iter().sum::<f64>().max(1e-12);
    let centroid = spectral_power
        .iter()
        .enumerate()
        .map(|(bin, power)| bin as f64 * bin_hz * power)
        .sum::<f64>()
        / total_power;
    let lufs = measure.loudness_global()?;
    Ok(AcousticProfile {
        spectral_centroid_hz: centroid,
        onset_density_hz: estimated_onsets as f64 / (total as f64 / RATE as f64),
        sampled_lufs: lufs.is_finite().then_some(lufs),
        crest_factor_db: 20.0 * (peak / (squares / (2 * total) as f64).sqrt()).log10(),
        band_rms_dbfs: rms_dbfs(band_squares, total),
        surface_band_rms_dbfs: response
            .as_ref()
            .map(|frames| rms_dbfs(band_energies(frames), frames.len())),
        distant_fir: fir_from_spectrum(&spectral_power),
        surface_response: response,
    })
}

fn band_energies(frames: &[[f32; 2]]) -> [f64; 3] {
    use crate::dsp::Biquad;
    let sr = RATE as f64;
    let mut low = Biquad::lowpass(sr, 400.0, 0.707);
    let mut mid_hp = Biquad::highpass(sr, 400.0, 0.707);
    let mut mid_lp = Biquad::lowpass(sr, 3500.0, 0.707);
    let mut high = Biquad::highpass(sr, 3500.0, 0.707);
    let mut energy = [0.0; 3];
    for &[left, right] in frames {
        let (left, right) = (left as f64, right as f64);
        let (ml, mr) = mid_hp.process_stereo(left, right);
        for (sum, (l, r)) in energy.iter_mut().zip([
            low.process_stereo(left, right),
            mid_lp.process_stereo(ml, mr),
            high.process_stereo(left, right),
        ]) {
            *sum += l * l + r * r;
        }
    }
    energy
}

fn rms_dbfs(energy: [f64; 3], frames: usize) -> [f64; 3] {
    energy.map(|sum| 10.0 * (sum / (2 * frames).max(1) as f64).max(1e-12).log10())
}

fn response_window(source: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let energy = source
        .as_flattened()
        .iter()
        .map(|&x| x * x)
        .sum::<f32>()
        .sqrt()
        .max(1e-6);
    source
        .iter()
        .enumerate()
        .map(|(index, frame)| {
            let fade =
                0.5 + 0.5 * (std::f32::consts::PI * index as f32 / (source.len() - 1) as f32).cos();
            [frame[0] * fade / energy, frame[1] * fade / energy]
        })
        .collect()
}

fn fir_from_spectrum(power: &[f64]) -> Vec<f32> {
    let mut spectrum = vec![[0.0; 2]; FFT_SIZE];
    let edge = 2.0f64.powf(1.0 / 6.0);
    for bin in 1..=HOP {
        let start = (bin as f64 / edge).floor().max(1.0) as usize;
        let end = ((bin as f64 * edge).ceil() as usize).min(HOP);
        let gain = (power[start..=end].iter().sum::<f64>() / (end - start + 1) as f64).sqrt();
        spectrum[bin][0] = gain;
        spectrum[FFT_SIZE - bin][0] = gain;
    }
    fft(&mut spectrum, true);
    spectrum.rotate_right(HOP);
    let mut fir: Vec<f32> = spectrum
        .iter()
        .enumerate()
        .map(|(index, [sample, _])| {
            let taper = 0.5 - 0.5 * (TAU * index as f64 / (FFT_SIZE - 1) as f64).cos();
            (sample * taper) as f32
        })
        .collect();
    let gain = fir
        .iter()
        .map(|sample| sample * sample)
        .sum::<f32>()
        .sqrt()
        .max(1e-6);
    for sample in &mut fir {
        *sample /= gain;
    }
    fir
}

pub(crate) fn fft(buffer: &mut [[f64; 2]], inverse: bool) {
    let size = buffer.len();
    let mut reversed = 0;
    for index in 1..size {
        let mut bit = size / 2;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if index < reversed {
            buffer.swap(index, reversed);
        }
    }
    for width in (1..=size.trailing_zeros()).map(|power| 1 << power) {
        let angle = if inverse { TAU } else { -TAU } / width as f64;
        let (step_i, step_r) = angle.sin_cos();
        for group in buffer.chunks_exact_mut(width) {
            let (left, right) = group.split_at_mut(width / 2);
            let (mut real, mut imag) = (1.0, 0.0);
            for (l, r) in left.iter_mut().zip(right) {
                let a = *l;
                let b = [r[0] * real - r[1] * imag, r[0] * imag + r[1] * real];
                *l = [a[0] + b[0], a[1] + b[1]];
                *r = [a[0] - b[0], a[1] - b[1]];
                (real, imag) = (real * step_r - imag * step_i, real * step_i + imag * step_r);
            }
        }
    }
    if inverse {
        for sample in buffer {
            sample[0] /= size as f64;
            sample[1] /= size as f64;
        }
    }
}
