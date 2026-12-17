//! Cadeia DSP de alta precisão (f64 nos filtros Biquad, Resampler Sinc/Lanczos-6,
//! Lookahead True-Peak Limiter 4x, De-Clicker estéreo independente, Reverb modulado com pre-delay,
//! Window Occlusion transparente, Tape Warmth 2x, Auto-Pan constante, TPDF Dither e QA EBU R128).

use crate::edl::{DistancePoint, DspChain, PanPoint, TonePoint};
use crate::util;
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1_l: f64,
    z2_l: f64,
    z1_r: f64,
    z2_r: f64,
}

impl Biquad {
    pub(crate) fn retune(&mut self, coefficients: Self) {
        self.b0 = coefficients.b0;
        self.b1 = coefficients.b1;
        self.b2 = coefficients.b2;
        self.a1 = coefficients.a1;
        self.a2 = coefficients.a2;
    }

    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn highpass(sr: f64, freq: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * (freq.clamp(15.0, sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.5));
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: (-(1.0 + cos_w0)) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn lowpass(sr: f64, freq: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * (freq.clamp(100.0, sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.5));
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 - cos_w0) * 0.5) / a0,
            b1: (1.0 - cos_w0) / a0,
            b2: ((1.0 - cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn low_shelf(sr: f64, freq: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(30.0, sr * 0.4) / sr);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * ((a + 1.0 / a) * (1.0 / 0.707 - 1.0) + 2.0).max(0.1).sqrt();
        let sqrt_a2_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + sqrt_a2_alpha;
        Self {
            b0: (a * ((a + 1.0) - (a - 1.0) * cos_w0 + sqrt_a2_alpha)) / a0,
            b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) - (a - 1.0) * cos_w0 - sqrt_a2_alpha)) / a0,
            a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) + (a - 1.0) * cos_w0 - sqrt_a2_alpha) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn high_shelf(sr: f64, freq: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(500.0, sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * ((a + 1.0 / a) * (1.0 / 0.707 - 1.0) + 2.0).max(0.1).sqrt();
        let sqrt_a2_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + sqrt_a2_alpha;
        Self {
            b0: (a * ((a + 1.0) + (a - 1.0) * cos_w0 + sqrt_a2_alpha)) / a0,
            b1: (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) + (a - 1.0) * cos_w0 - sqrt_a2_alpha)) / a0,
            a1: (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) - (a - 1.0) * cos_w0 - sqrt_a2_alpha) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn peaking(sr: f64, freq: f64, q: f64, gain_db: f64) -> Self {
        if gain_db.abs() < 0.05 {
            return Self::identity();
        }
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (freq.clamp(100.0, sr * 0.45) / sr);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.4));
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    #[inline]
    pub fn process_stereo(&mut self, l: f64, r: f64) -> (f64, f64) {
        let yl = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * yl;

        let yr = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * yr;
        (yl, yr)
    }

    pub fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }
}

#[inline]
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = PI * x;
        px.sin() / px
    }
}

/// Interpolador Lanczos-6 (12 taps, `f64`) para pitch shifting e upsampling de alta fidelidade.
#[inline]
pub fn sample_lanczos_stereo(buf: &[[f32; 2]], pos: f64) -> [f64; 2] {
    let len = buf.len();
    if len == 0 {
        return [0.0, 0.0];
    }
    let max_pos = (len - 1) as f64;
    let p = pos.clamp(0.0, max_pos);
    let base = p.floor() as isize;
    if (p - base as f64).abs() < 1e-12 {
        let s = buf[base as usize];
        return [s[0] as f64, s[1] as f64];
    }

    let mut sum_l = 0.0f64;
    let mut sum_r = 0.0f64;
    let mut w_sum = 0.0f64;
    let max_i = (len - 1) as isize;

    for n in (base - 5)..=(base + 6) {
        let x = p - n as f64;
        if x.abs() >= 6.0 {
            continue;
        }
        let w = sinc(x) * sinc(x / 6.0);
        let idx = n.clamp(0, max_i) as usize;
        sum_l += buf[idx][0] as f64 * w;
        sum_r += buf[idx][1] as f64 * w;
        w_sum += w;
    }

    if w_sum.abs() < 1e-12 {
        let s = buf[(base as usize).min(len - 1)];
        [s[0] as f64, s[1] as f64]
    } else {
        let inv = 1.0 / w_sum;
        [sum_l * inv, sum_r * inv]
    }
}

/// Resampler puro em Rust com janela Sinc / Lanczos-6 (`f64`) e filtro anti-aliasing
/// (`cutoff = min(1.0, target_sr / src_sr)`) em downsampling.
pub fn resample_sinc_stereo(
    input: &[[f32; 2]],
    src_sr: u32,
    target_sr: u32,
    max_out_frames: Option<usize>,
) -> Vec<[f32; 2]> {
    resample_checked(input, src_sr, target_sr, max_out_frames, || Ok(()))
        .expect("a reamostragem sem cancelamento é infalível")
}

pub(crate) fn resample_checked(
    input: &[[f32; 2]],
    src_sr: u32,
    target_sr: u32,
    max_out_frames: Option<usize>,
    check: impl Fn() -> anyhow::Result<()>,
) -> anyhow::Result<Vec<[f32; 2]>> {
    if input.is_empty() || src_sr == 0 || target_sr == 0 {
        return Ok(Vec::new());
    }
    if src_sr == target_sr {
        let limit = max_out_frames
            .map(|m| m.min(input.len()))
            .unwrap_or(input.len());
        return Ok(input[..limit].to_vec());
    }

    let ratio = src_sr as f64 / target_sr as f64;
    let est_len = ((input.len() as f64) * (target_sr as f64 / src_sr as f64)).round() as usize;
    let out_len = max_out_frames.map(|m| m.min(est_len)).unwrap_or(est_len);
    if out_len == 0 {
        return Ok(Vec::new());
    }

    let cutoff = (target_sr as f64 / src_sr as f64).min(1.0);
    let mut out = Vec::with_capacity(out_len);

    if cutoff >= 0.999999 {
        for i in 0..out_len {
            if i % 16384 == 0 { check()?; }
            let pos = i as f64 * ratio;
            let [l, r] = sample_lanczos_stereo(input, pos);
            out.push([l as f32, r as f32]);
        }
        return Ok(out);
    }

    let radius = (6.0 / cutoff).clamp(6.0, 48.0);
    let half_taps = radius.ceil() as isize;
    let max_i = (input.len() - 1) as isize;

    for i in 0..out_len {
        if i % 16384 == 0 { check()?; }
        let pos = (i as f64 * ratio).clamp(0.0, max_i as f64);
        let base = pos.floor() as isize;
        let mut sum_l = 0.0f64;
        let mut sum_r = 0.0f64;
        let mut w_sum = 0.0f64;

        for n in (base - half_taps + 1)..=(base + half_taps) {
            let x = pos - n as f64;
            if x.abs() >= radius {
                continue;
            }
            let w = sinc(cutoff * x) * sinc(x / radius);
            let idx = n.clamp(0, max_i) as usize;
            sum_l += input[idx][0] as f64 * w;
            sum_r += input[idx][1] as f64 * w;
            w_sum += w;
        }

        if w_sum.abs() < 1e-12 {
            let s = input[(base as usize).min(input.len() - 1)];
            out.push(s);
        } else {
            let inv = 1.0 / w_sum;
            out.push([(sum_l * inv) as f32, (sum_r * inv) as f32]);
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct CombFilter {
    buf: Vec<f64>,
    idx: usize,
    base_len: usize,
    filter_store: f64,
    feedback: f64,
    damp1: f64,
    damp2: f64,
    lfo_phase: f64,
    lfo_init_phase: f64,
    lfo_inc: f64,
}

impl CombFilter {
    fn new(len: usize, feedback: f64, damping: f64, sr: f64, lfo_hz: f64, init_phase: f64) -> Self {
        let damp1 = (damping.clamp(0.0, 1.0)) * 0.65;
        let base_len = len.max(16);
        // Margem para modulação ±6 amostras + interpolação sem colidir com ponteiro de escrita
        let cap = base_len + 16;
        Self {
            buf: vec![0.0; cap],
            idx: 0,
            base_len,
            filter_store: 0.0,
            feedback: feedback.clamp(0.1, 0.94),
            damp1,
            damp2: 1.0 - damp1,
            lfo_phase: init_phase,
            lfo_init_phase: init_phase,
            lfo_inc: 2.0 * PI * lfo_hz / sr.max(8000.0),
        }
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        let cap = self.buf.len();
        let mod_samples = 6.0 * self.lfo_phase.sin();
        self.lfo_phase += self.lfo_inc;
        if self.lfo_phase >= 2.0 * PI {
            self.lfo_phase -= 2.0 * PI;
        }
        let delay = (self.base_len as f64 + mod_samples).clamp(8.0, (cap - 2) as f64);
        let mut r_pos = self.idx as f64 - delay;
        if r_pos < 0.0 {
            r_pos += cap as f64;
        }
        let i0 = (r_pos.floor() as usize) % cap;
        let i1 = (i0 + 1) % cap;
        let frac = r_pos - r_pos.floor();
        let out = self.buf[i0] + (self.buf[i1] - self.buf[i0]) * frac;

        self.filter_store = out * self.damp2 + self.filter_store * self.damp1;
        self.buf[self.idx] = input + self.filter_store * self.feedback;
        self.idx += 1;
        if self.idx >= cap {
            self.idx = 0;
        }
        out
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.filter_store = 0.0;
        self.lfo_phase = self.lfo_init_phase;
    }
}

#[derive(Clone, Debug)]
struct AllpassFilter {
    buf: Vec<f64>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        let v_delayed = self.buf[self.idx];
        let v = input + 0.5 * v_delayed;
        let out = v_delayed - 0.5 * v;
        self.buf[self.idx] = v;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StereoReverb {
    pre_delay_buf: Vec<[f64; 2]>,
    pre_delay_idx: usize,
    wet_hpf: Biquad,
    wet_lpf: Biquad,
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    mix: f64,
}

impl StereoReverb {
    pub(crate) fn new(sr: f64, mix: f64, room_size: f64, damping: f64, pre_delay_ms: f64) -> Self {
        let scale = (sr / 44100.0).max(0.25);
        let scaled = |n: usize| ((n as f64) * scale).round().max(16.0) as usize;
        let fb = 0.68 + room_size.clamp(0.0, 1.0) * 0.25;
        let damp = damping.clamp(0.0, 1.0);
        let pd_samples = ((pre_delay_ms.clamp(0.0, 60.0) / 1000.0) * sr).round() as usize;
        Self {
            pre_delay_buf: vec![[0.0, 0.0]; pd_samples],
            pre_delay_idx: 0,
            wet_hpf: Biquad::highpass(sr, 140.0, 0.707),
            wet_lpf: Biquad::lowpass(sr, 7500.0, 0.707),
            combs_l: [
                CombFilter::new(scaled(1116), fb, damp, sr, 0.31, 0.0),
                CombFilter::new(scaled(1277), fb, damp, sr, 0.31, PI * 0.5),
                CombFilter::new(scaled(1422), fb, damp, sr, 0.31, PI),
                CombFilter::new(scaled(1557), fb, damp, sr, 0.31, PI * 1.5),
            ],
            combs_r: [
                CombFilter::new(scaled(1139), fb, damp, sr, 0.43, PI * 0.25),
                CombFilter::new(scaled(1300), fb, damp, sr, 0.43, PI * 0.75),
                CombFilter::new(scaled(1445), fb, damp, sr, 0.43, PI * 1.25),
                CombFilter::new(scaled(1580), fb, damp, sr, 0.43, PI * 1.75),
            ],
            allpass_l: [
                AllpassFilter::new(scaled(556)),
                AllpassFilter::new(scaled(441)),
            ],
            allpass_r: [
                AllpassFilter::new(scaled(579)),
                AllpassFilter::new(scaled(464)),
            ],
            mix: mix.clamp(0.0, 1.0),
        }
    }

    #[inline]
    pub(crate) fn process_stereo(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (dl, dr) = if self.pre_delay_buf.is_empty() {
            (l, r)
        } else {
            let out = self.pre_delay_buf[self.pre_delay_idx];
            self.pre_delay_buf[self.pre_delay_idx] = [l, r];
            self.pre_delay_idx += 1;
            if self.pre_delay_idx >= self.pre_delay_buf.len() {
                self.pre_delay_idx = 0;
            }
            (out[0], out[1])
        };

        let (hl, hr) = self.wet_hpf.process_stereo(dl, dr);
        let in_l = hl * 0.5 + hr * 0.12;
        let in_r = hr * 0.5 + hl * 0.12;

        let mut wl = 0.0;
        let mut wr = 0.0;
        for c in &mut self.combs_l {
            wl += c.process(in_l);
        }
        for c in &mut self.combs_r {
            wr += c.process(in_r);
        }
        wl *= 0.25;
        wr *= 0.25;

        for ap in &mut self.allpass_l {
            wl = ap.process(wl);
        }
        for ap in &mut self.allpass_r {
            wr = ap.process(wr);
        }

        // Crosstalk espacial suave + LPF 7500 Hz na cauda wet; dry fixo em 1.0 (mix paralelo)
        let wet_raw_l = 0.85 * wl + 0.15 * wr;
        let wet_raw_r = 0.85 * wr + 0.15 * wl;
        let (wet_l, wet_r) = self.wet_lpf.process_stereo(wet_raw_l, wet_raw_r);
        (l + wet_l * self.mix, r + wet_r * self.mix)
    }

    fn reset(&mut self) {
        self.pre_delay_buf.fill([0.0, 0.0]);
        self.pre_delay_idx = 0;
        self.wet_hpf.reset();
        self.wet_lpf.reset();
        for c in &mut self.combs_l {
            c.reset();
        }
        for c in &mut self.combs_r {
            c.reset();
        }
        for ap in &mut self.allpass_l {
            ap.reset();
        }
        for ap in &mut self.allpass_r {
            ap.reset();
        }
    }
}

#[derive(Clone, Debug)]
struct DeClickChannel {
    slow_rms_sq: f64,
    prev: f64,
    rms_alpha: f64,
}

impl DeClickChannel {
    fn new(sr: f64) -> Self {
        Self {
            slow_rms_sq: 0.0,
            prev: 0.0,
            rms_alpha: (-1.0 / (0.020 * sr.max(8000.0))).exp(),
        }
    }

    fn reset(&mut self) {
        self.slow_rms_sq = 0.0;
        self.prev = 0.0;
    }

    fn process_buffer_col(&mut self, buf: &mut [[f64; 2]], ch: usize) {
        let n = buf.len();
        if n == 0 {
            return;
        }
        let mut i = 0usize;
        while i < n {
            let x0 = buf[i][ch];
            let slow_env = self.slow_rms_sq.sqrt();
            let thresh = (10.0 * slow_env).max(0.18);
            let d_in = x0 - self.prev;

            let mut cleaned_span = 0usize;
            if d_in.abs() > thresh && i + 1 < n {
                // Detecta glitch impulsivo isolado de 1..=3 amostras com reversão de inclinação
                for w in 1..=3 {
                    if i + w >= n {
                        break;
                    }
                    let x_after = buf[i + w][ch];
                    let mut peak_dev = 0.0f64;
                    let mut all_same_dir = true;
                    for k in 0..w {
                        let dk = buf[i + k][ch] - self.prev;
                        if dk * d_in <= 0.0 {
                            all_same_dir = false;
                            break;
                        }
                        peak_dev = peak_dev.max(dk.abs());
                    }
                    if !all_same_dir || peak_dev <= thresh {
                        continue;
                    }
                    let x_last = buf[i + w - 1][ch];
                    let d_out = x_after - x_last;
                    let returns_to_base = (x_after - self.prev).abs() < 0.45 * peak_dev;
                    let slope_reverses = d_in * d_out < 0.0;
                    // Evita apagar oscilações reais de alta frequência onde o próximo ponto volta a oscilar
                    let after_stable = if i + w + 1 < n {
                        (buf[i + w + 1][ch] - self.prev).abs() < 0.55 * peak_dev
                    } else {
                        true
                    };

                    if returns_to_base && slope_reverses && after_stable {
                        let span = (w + 1) as f64;
                        for k in 0..w {
                            let alpha = (k + 1) as f64 / span;
                            let interp = self.prev + (x_after - self.prev) * alpha;
                            buf[i + k][ch] = interp;
                            self.slow_rms_sq =
                                self.rms_alpha * self.slow_rms_sq + (1.0 - self.rms_alpha) * (interp * interp);
                            self.prev = interp;
                        }
                        cleaned_span = w;
                        break;
                    }
                }
            }

            if cleaned_span > 0 {
                i += cleaned_span;
            } else {
                self.slow_rms_sq =
                    self.rms_alpha * self.slow_rms_sq + (1.0 - self.rms_alpha) * (x0 * x0);
                self.prev = x0;
                i += 1;
            }
        }
    }
}

#[derive(Clone, Debug)]
struct DeClickerState {
    left: DeClickChannel,
    right: DeClickChannel,
}

impl DeClickerState {
    fn new(sr: f64) -> Self {
        Self {
            left: DeClickChannel::new(sr),
            right: DeClickChannel::new(sr),
        }
    }

    fn process_buffer(&mut self, buf: &mut [[f64; 2]]) {
        self.left.process_buffer_col(buf, 0);
        self.right.process_buffer_col(buf, 1);
    }

    fn reset(&mut self) {
        self.left.reset();
        self.right.reset();
    }
}

pub struct TrackProcessor {
    bypass_all: bool,
    filters: Vec<Biquad>,
    designer_tone: Option<DesignerTone>,
    expander_enabled: bool,
    expander_env: f64,
    expander_gain: f64,
    de_clicker: Option<DeClickerState>,
    stereo_width: f64,
    tape_warmth_pct: f64,
    warmth_prev1: [f64; 2],
    warmth_prev2: [f64; 2],
    autopan_hz: f64,
    autopan_depth: f64,
    reverb: Option<StereoReverb>,
    spatial: Option<SpatialMotion>,
    drift: Option<SlowDrift>,
}

/// Curva cosseno entre pontos `(tempo, valor)`, com a mesma suavidade da automação de ganho.
fn eval_curve(points: &[(f64, f64)], t: f64, default: f64) -> f64 {
    if points.is_empty() {
        return default;
    }
    if t <= points[0].0 {
        return points[0].1;
    }
    let idx = points.partition_point(|p| p.0 <= t);
    if idx >= points.len() {
        return points[points.len() - 1].1;
    }
    let (t0, v0) = points[idx - 1];
    let (t1, v1) = points[idx];
    let u = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
    let smooth = 0.5 * (1.0 - (u * PI).cos());
    v0 + (v1 - v0) * smooth
}

/// Narrativa espacial v4: a fonte se move no estéreo (pan) e se aproxima/afasta (distância).
/// Tudo é função do tempo absoluto da timeline, então prévia e render final soam idênticos.
pub struct SpatialMotion {
    pan: Vec<(f64, f64)>,
    dist: Vec<(f64, f64)>,
    distance_offset: f64,
    lp_state: [f64; 2],
}

impl SpatialMotion {
    pub fn new(
        pan: Option<&Vec<PanPoint>>,
        dist: Option<&Vec<DistancePoint>>,
        distance_offset: f64,
    ) -> Option<Self> {
        let pan: Vec<(f64, f64)> = pan
            .map(|v| v.iter().map(|p| (p.time_sec, p.pan.clamp(-1.0, 1.0))).collect())
            .unwrap_or_default();
        let dist: Vec<(f64, f64)> = dist
            .map(|v| v.iter().map(|p| (p.time_sec, p.distance.clamp(0.0, 1.0))).collect())
            .unwrap_or_default();
        if pan.is_empty() && dist.is_empty() && distance_offset == 0.0 {
            return None;
        }
        Some(Self { pan, dist, distance_offset, lp_state: [0.0, 0.0] })
    }

    pub fn reset(&mut self) {
        self.lp_state = [0.0, 0.0];
    }

    /// Parâmetros no instante `t`: (ganho L, ganho R, coeficiente passa-baixa, ganho de distância).
    fn params_at(&self, t: f64, sr: f64) -> (f64, f64, f64, f64) {
        let p = eval_curve(&self.pan, t, 0.0);
        let angle = (p + 1.0) * std::f64::consts::FRAC_PI_4;
        let d = (eval_curve(&self.dist, t, 0.0) + self.distance_offset).clamp(0.0, 1.0);
        // Distância: os agudos somem primeiro (o ar absorve) e o nível cai suavemente.
        let fc = 18000.0 * (1400.0_f64 / 18000.0).powf(d);
        let a = (-2.0 * PI * fc / sr).exp();
        let g = util::db_to_lin(-9.0 * d);
        (
            angle.cos() * std::f64::consts::SQRT_2,
            angle.sin() * std::f64::consts::SQRT_2,
            a,
            g,
        )
    }

    pub fn process(&mut self, buf: &mut [[f64; 2]], sr: f64, start_time_sec: f64) {
        const BLOCK: usize = 256;
        let mut i = 0;
        while i < buf.len() {
            let end = (i + BLOCK).min(buf.len());
            let t0 = start_time_sec + i as f64 / sr;
            let t1 = start_time_sec + end as f64 / sr;
            let (l0, r0, a0, g0) = self.params_at(t0, sr);
            let (l1, r1, a1, g1) = self.params_at(t1, sr);
            let n = (end - i) as f64;
            for (k, s) in buf[i..end].iter_mut().enumerate() {
                let u = k as f64 / n;
                let gl = l0 + (l1 - l0) * u;
                let gr = r0 + (r1 - r0) * u;
                let a = a0 + (a1 - a0) * u;
                let g = g0 + (g1 - g0) * u;
                self.lp_state[0] = (1.0 - a) * s[0] + a * self.lp_state[0];
                self.lp_state[1] = (1.0 - a) * s[1] + a * self.lp_state[1];
                s[0] = self.lp_state[0] * g * gl;
                s[1] = self.lp_state[1] * g * gr;
            }
            i = end;
        }
    }
}

/// Movimento espectral lento v4: inclina graves/agudos com 3 LFOs de 10 a 40 min em fases
/// sorteadas pela seed. Evita a sensação de "loop" depois de horas sem mudar o caráter do áudio.
pub struct SlowDrift {
    depth_db: f64,
    periods_sec: [f64; 3],
    phases: [f64; 3],
    lp_state: [f64; 2],
    a: f64,
}

impl SlowDrift {
    pub fn new(sr: f64, depth_db: f64, seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5D1F_7A11);
        let periods_sec = [
            rng.gen_range(600.0..=1100.0),
            rng.gen_range(1200.0..=1800.0),
            rng.gen_range(1900.0..=2400.0),
        ];
        let phases = [
            rng.gen_range(0.0..2.0 * PI),
            rng.gen_range(0.0..2.0 * PI),
            rng.gen_range(0.0..2.0 * PI),
        ];
        Self {
            depth_db: depth_db.clamp(0.0, 4.0),
            periods_sec,
            phases,
            lp_state: [0.0, 0.0],
            a: (-2.0 * PI * 900.0 / sr).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.lp_state = [0.0, 0.0];
    }

    /// Inclinação em dB no instante `t` (positivo = mais brilho).
    pub fn tilt_db_at(&self, t: f64) -> f64 {
        let w = [0.5, 0.3, 0.2];
        let mut v = 0.0;
        for k in 0..3 {
            v += w[k] * (2.0 * PI * t / self.periods_sec[k] + self.phases[k]).sin();
        }
        v * self.depth_db
    }

    pub fn process(&mut self, buf: &mut [[f64; 2]], sr: f64, start_time_sec: f64) {
        if self.depth_db < 0.01 {
            return;
        }
        const BLOCK: usize = 1024;
        let mut i = 0;
        while i < buf.len() {
            let end = (i + BLOCK).min(buf.len());
            let tilt = self.tilt_db_at(start_time_sec + i as f64 / sr);
            let g_lo = util::db_to_lin(-tilt * 0.5);
            let g_hi = util::db_to_lin(tilt * 0.5);
            for s in &mut buf[i..end] {
                for ch in 0..2 {
                    self.lp_state[ch] = (1.0 - self.a) * s[ch] + self.a * self.lp_state[ch];
                    let lo = self.lp_state[ch];
                    let hi = s[ch] - lo;
                    s[ch] = lo * g_lo + hi * g_hi;
                }
            }
            i = end;
        }
    }
}

/// Modo fone v4: crossfeed binaural (atraso interaural ~0,3 ms + sombra de cabeça em 700 Hz).
/// Tira a sensação de "som dentro da cabeça" em fones, sem colorir a escuta em caixas de som.
pub struct HeadphoneCrossfeed {
    delay: Vec<[f64; 2]>,
    pos: usize,
    lp: [f64; 2],
    a: f64,
    amount: f64,
}

impl HeadphoneCrossfeed {
    pub fn new(sr: f64) -> Self {
        let d = ((0.00030 * sr).round() as usize).max(1);
        Self {
            delay: vec![[0.0, 0.0]; d],
            pos: 0,
            lp: [0.0, 0.0],
            a: (-2.0 * PI * 700.0 / sr).exp(),
            amount: util::db_to_lin(-8.0),
        }
    }

    pub fn reset(&mut self) {
        for d in &mut self.delay {
            *d = [0.0, 0.0];
        }
        self.pos = 0;
        self.lp = [0.0, 0.0];
    }

    pub fn process(&mut self, buf: &mut [[f64; 2]]) {
        let norm = 1.0 / (1.0 + self.amount * 0.5);
        for s in buf.iter_mut() {
            let delayed = self.delay[self.pos];
            self.delay[self.pos] = *s;
            self.pos = (self.pos + 1) % self.delay.len();
            self.lp[0] = (1.0 - self.a) * delayed[1] + self.a * self.lp[0];
            self.lp[1] = (1.0 - self.a) * delayed[0] + self.a * self.lp[1];
            let l = (s[0] + self.amount * self.lp[0]) * norm;
            let r = (s[1] + self.amount * self.lp[1]) * norm;
            s[0] = l;
            s[1] = r;
        }
    }
}

struct DesignerTone {
    points: Vec<TonePoint>,
    filters: [Biquad; 3],
    quantum: Option<u64>,
}

impl DesignerTone {
    fn process(&mut self, frame: [f64; 2], absolute_frame: u64, sr: f64) -> (f64, f64) {
        let quantum = absolute_frame / 256;
        if self.quantum != Some(quantum) {
            self.quantum = Some(quantum);
            let time = quantum as f64 * 256.0 / sr;
            let next = self.points.partition_point(|point| point.time_sec <= time);
            let before = &self.points[next.saturating_sub(1)];
            let after = &self.points[next.min(self.points.len() - 1)];
            let u = ((time - before.time_sec) / (after.time_sec - before.time_sec).max(1e-6)).clamp(0.0, 1.0);
            let w = u * u * (3.0 - 2.0 * u);
            let band = |i: usize, j: usize| before.bands[i][j] + w * (after.bands[i][j] - before.bands[i][j]);
            let coefficients = [
                Biquad::low_shelf(sr, 50.0 * 7.2f64.powf(band(0, 0)), 8.0 * (band(0, 1) - 18.0 / 26.0)),
                Biquad::peaking(sr, 400.0 * 10.0f64.powf(band(1, 0)), 0.9, 8.0 * (band(1, 1) - 0.75)),
                Biquad::high_shelf(sr, 4500.0 * (16000.0f64 / 4500.0).powf(band(2, 0)), 8.0 * (band(2, 1) - 20.0 / 26.0)),
            ];
            for (filter, next) in self.filters.iter_mut().zip(coefficients) {
                filter.retune(next);
            }
        }
        self.filters.iter_mut().fold((frame[0], frame[1]), |(l, r), filter| filter.process_stereo(l, r))
    }
}

impl TrackProcessor {
    pub fn from_chain(sr: f64, chain: Option<&DspChain>) -> Self {
        let mut bypass_all = false;
        let mut filters = Vec::new();
        let mut expander_enabled = false;
        let mut de_clicker = None;
        let mut stereo_width = 1.0;
        let mut tape_warmth_pct = 0.0;
        let mut autopan_hz = 0.0;
        let mut autopan_depth = 0.0;
        let mut reverb = None;
        let mut spatial = None;
        let mut drift = None;

        if let Some(c) = chain {
            bypass_all = c.bypass_all.unwrap_or(false);
            if !bypass_all {
                if c.de_clicker_enabled.unwrap_or(false) {
                    de_clicker = Some(DeClickerState::new(sr));
                }

                let eq_on = c.eq_enabled != Some(false);
                if eq_on {
                    if let Some(hp) = c.highpass_hz {
                        filters.push(Biquad::highpass(sr, hp, 0.707));
                    }
                    if let Some(lp) = c.lowpass_hz {
                        filters.push(Biquad::lowpass(sr, lp, 0.707));
                    }
                    if let Some(sh) = c.anti_hiss_air_shelf_db {
                        filters.push(Biquad::high_shelf(sr, 10000.0, sh));
                    }
                    if let (Some(f), Some(cut)) = (c.de_harsh_band_hz, c.de_harsh_cut_db) {
                        filters.push(Biquad::peaking(sr, f, 1.4, cut));
                    }
                    if let Some(eq) = &c.eq_3band {
                        if let Some(low) = eq.low_db {
                            filters.push(Biquad::low_shelf(sr, eq.low_hz.unwrap_or(140.0), low));
                        }
                        if let Some(mid) = eq.mid_db {
                            filters.push(Biquad::peaking(sr, eq.mid_hz.unwrap_or(1200.0), 0.9, mid));
                        }
                        if let Some(hi) = eq.high_db {
                            filters.push(Biquad::high_shelf(sr, eq.high_hz.unwrap_or(7500.0), hi));
                        }
                    }
                }

                let occ_on = c.occlusion_enabled != Some(false);
                if occ_on {
                    if let Some(occ) = c.window_occlusion_pct {
                        if occ > 0.5 {
                            let t = (occ / 100.0).clamp(0.0, 1.0);
                            let occ_lpf = 18000.0 * (4200.0 / 18000.0_f64).powf(t);
                            filters.push(Biquad::lowpass(sr, occ_lpf, 0.707));
                            filters.push(Biquad::low_shelf(sr, 220.0, 0.6 * t));
                        }
                    }
                }

                expander_enabled = c.downward_expander_enabled.unwrap_or(false);

                let stereo_on = c.stereo_enabled != Some(false);
                if stereo_on {
                    stereo_width = c.stereo_width.unwrap_or(1.0).clamp(0.0, 2.0);
                }

                let warmth_on = c.warmth_enabled != Some(false);
                if warmth_on {
                    tape_warmth_pct = c.tape_warmth_pct.unwrap_or(0.0).clamp(0.0, 100.0);
                }

                let autopan_on = c.autopan_enabled != Some(false);
                if autopan_on {
                    autopan_hz = c.wind_autopan_hz.unwrap_or(0.0).clamp(0.0, 1.0);
                    autopan_depth = c.wind_autopan_depth.unwrap_or(0.0).clamp(0.0, 1.0);
                }

                let reverb_on = c.reverb_enabled != Some(false);
                if reverb_on {
                    let r_mix = c.reverb_mix.unwrap_or(0.0).clamp(0.0, 1.0);
                    if r_mix > 0.002 {
                        let r_room = c.reverb_room_size.unwrap_or(0.55).clamp(0.0, 1.0);
                        let r_damp = c.reverb_damping.unwrap_or(0.50).clamp(0.0, 1.0);
                        let pre_delay_ms = c.reverb_pre_delay_ms.unwrap_or(18.0).clamp(0.0, 60.0);
                        reverb = Some(StereoReverb::new(sr, r_mix, r_room, r_damp, pre_delay_ms));
                    }
                }

                if c.spatial_enabled != Some(false) {
                    spatial = SpatialMotion::new(
                        c.pan_automation.as_ref(),
                        c.distance_automation.as_ref(),
                        c.distance_offset.unwrap_or(0.0),
                    );
                }
                if c.slow_drift_enabled.unwrap_or(false) {
                    let depth = c.slow_drift_depth_db.unwrap_or(1.2);
                    if depth > 0.01 {
                        drift = Some(SlowDrift::new(sr, depth, c.slow_drift_seed.unwrap_or(1)));
                    }
                }
            }
        }
        Self {
            bypass_all,
            filters,
            designer_tone: chain.filter(|c| c.eq_enabled != Some(false))
                .and_then(|c| c.tone_automation.as_ref()).filter(|points| !points.is_empty())
                .map(|points| DesignerTone {
                    points: points.clone(), filters: std::array::from_fn(|_| Biquad::identity()), quantum: None,
                }),
            expander_enabled,
            expander_env: 0.0,
            expander_gain: 1.0,
            de_clicker,
            stereo_width,
            tape_warmth_pct,
            warmth_prev1: [0.0, 0.0],
            warmth_prev2: [0.0, 0.0],
            autopan_hz,
            autopan_depth,
            reverb,
            spatial,
            drift,
        }
    }

    pub fn reset(&mut self) {
        for f in &mut self.filters {
            f.reset();
        }
        if let Some(tone) = &mut self.designer_tone {
            for filter in &mut tone.filters { filter.reset(); }
            tone.quantum = None;
        }
        self.expander_env = 0.0;
        self.expander_gain = 1.0;
        self.warmth_prev1 = [0.0, 0.0];
        self.warmth_prev2 = [0.0, 0.0];
        if let Some(ref mut dc) = self.de_clicker {
            dc.reset();
        }
        if let Some(ref mut rev) = self.reverb {
            rev.reset();
        }
        if let Some(ref mut sp) = self.spatial {
            sp.reset();
        }
        if let Some(ref mut dr) = self.drift {
            dr.reset();
        }
    }

    pub fn process_buffer(&mut self, buf: &mut [[f64; 2]], sr: f64) {
        self.process_buffer_at(buf, sr, 0.0);
    }

    pub fn process_buffer_at(&mut self, buf: &mut [[f64; 2]], sr: f64, start_time_sec: f64) {
        if self.bypass_all || buf.is_empty() {
            return;
        }

        if let Some(ref mut dc) = self.de_clicker {
            dc.process_buffer(buf);
        }

        let thresh = util::db_to_lin(-46.0);
        let atk = (-1.0 / (0.015 * sr)).exp();
        let rel = (-1.0 / (0.350 * sr)).exp();
        let use_warmth = self.tape_warmth_pct > 0.5;
        let warmth_mix = (self.tape_warmth_pct / 100.0).clamp(0.0, 1.0);
        let drive = 0.3 + warmth_mix * 1.1;
        let inv_drive = 1.0 / drive;
        let use_width = (self.stereo_width - 1.0).abs() > 0.01;
        let use_autopan = self.autopan_hz > 0.0001 && self.autopan_depth > 0.0001;

        let absolute_start = (start_time_sec * sr).round().max(0.0) as u64;
        for (idx, s) in buf.iter_mut().enumerate() {
            let mut l = s[0];
            let mut r = s[1];

            for f in &mut self.filters {
                let (nl, nr) = f.process_stereo(l, r);
                l = nl;
                r = nr;
            }

            if let Some(tone) = &mut self.designer_tone {
                (l, r) = tone.process([l, r], absolute_start + idx as u64, sr);
            }

            if self.expander_enabled {
                let lvl = l.abs().max(r.abs());
                let coeff = if lvl > self.expander_env { atk } else { rel };
                self.expander_env = coeff * self.expander_env + (1.0 - coeff) * lvl;
                let target_g = if self.expander_env < thresh {
                    (self.expander_env / thresh).powi(2).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                self.expander_gain = 0.995 * self.expander_gain + 0.005 * target_g;
                l *= self.expander_gain;
                r *= self.expander_gain;
            }

            if use_warmth {
                // TapeWarmth 2x oversampled: Hermite midpoint -> tanh(drive*x)/drive -> average downsample -> dry/wet
                let mid_l = -0.125 * self.warmth_prev2[0] + 0.75 * self.warmth_prev1[0] + 0.375 * l;
                let mid_r = -0.125 * self.warmth_prev2[1] + 0.75 * self.warmth_prev1[1] + 0.375 * r;
                self.warmth_prev2 = self.warmth_prev1;
                self.warmth_prev1 = [l, r];

                let wet_l = 0.5 * ((drive * mid_l).tanh() * inv_drive + (drive * l).tanh() * inv_drive);
                let wet_r = 0.5 * ((drive * mid_r).tanh() * inv_drive + (drive * r).tanh() * inv_drive);
                l = l * (1.0 - warmth_mix) + wet_l * warmth_mix;
                r = r * (1.0 - warmth_mix) + wet_r * warmth_mix;
            }

            if use_width {
                let mid = 0.5 * (l + r);
                let side = 0.5 * (l - r) * self.stereo_width;
                l = mid + side;
                r = mid - side;
            }

            if use_autopan {
                let t = start_time_sec + (idx as f64 / sr);
                let lfo = (2.0 * PI * self.autopan_hz * t).sin();
                // Rotação de balanço constante em potência (±0.35 * depth), preservando correlação de fase >= 0.45
                let pan = (lfo * self.autopan_depth * 0.35).clamp(-0.35, 0.35);
                let angle = (pan + 1.0) * std::f64::consts::FRAC_PI_4;
                l *= angle.cos() * std::f64::consts::SQRT_2;
                r *= angle.sin() * std::f64::consts::SQRT_2;
            }

            if let Some(ref mut rev) = self.reverb {
                let (nl, nr) = rev.process_stereo(l, r);
                l = nl;
                r = nr;
            }

            s[0] = l;
            s[1] = r;
        }

        // v4: movimento lento e depois o espaço (pan + distância no tempo).
        if let Some(ref mut dr) = self.drift {
            dr.process(buf, sr, start_time_sec);
        }
        if let Some(ref mut sp) = self.spatial {
            sp.process(buf, sr, start_time_sec);
        }
    }
}

pub struct TruePeakLimiter {
    sr: f64,
    ceil: f64,
    gain: f64,
    gr_activity: f64,
    in_hist: [[f64; 2]; 8],
    delay_buf: Vec<[f64; 2]>,
    req_buf: Vec<f64>,
    idx: usize,
    pending_peaks: usize,
    lanczos_weights: [[f64; 8]; 3],
}

impl TruePeakLimiter {
    pub fn new(sr: f64, ceiling_dbtp: f64) -> Self {
        let sr = sr.max(8000.0);
        let lookahead_total = ((0.004 * sr).round() as usize).clamp(16, 1024);
        let delay_len = lookahead_total.saturating_sub(4).max(8);
        Self {
            sr,
            ceil: util::db_to_lin(ceiling_dbtp),
            gain: 1.0,
            gr_activity: 0.0,
            in_hist: [[0.0, 0.0]; 8],
            delay_buf: vec![[0.0, 0.0]; delay_len],
            req_buf: vec![1.0; delay_len],
            idx: 0,
            pending_peaks: 0,
            lanczos_weights: [0.25, 0.50, 0.75].map(|phase| {
                let weights = std::array::from_fn(|index| {
                    let x = 3.0 + phase - index as f64;
                    sinc(x) * sinc(x / 4.0)
                });
                let sum = weights.iter().sum::<f64>();
                weights.map(|weight| weight / sum)
            }),
        }
    }

    #[inline]
    fn intersample_peak_4x(&self, h: &[[f64; 2]; 8]) -> f64 {
        let mut mx = h[3][0].abs().max(h[3][1].abs());
        const PHASES: [f64; 3] = [0.25, 0.50, 0.75];
        for ch in 0..2 {
            let y0 = h[2][ch];
            let y1 = h[3][ch];
            let y2 = h[4][ch];
            let y3 = h[5][ch];
            let m1 = 0.5 * (y2 - y0);
            let m2 = 0.5 * (y3 - y1);

            for (&t, weights) in PHASES.iter().zip(&self.lanczos_weights) {
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                let h11 = t3 - t2;
                let hermite = (h00 * y1 + h10 * m1 + h01 * y2 + h11 * m2).abs();

                // Complemento Lanczos-4 (8 taps) para não subestimar inter-sample peaks próximos a fs/4
                let lanczos = h.iter().zip(weights).map(|(frame, weight)| frame[ch] * weight).sum::<f64>().abs();
                mx = mx.max(hermite).max(lanczos);
            }
        }
        mx
    }

    pub fn process(&mut self, buf: &mut [[f64; 2]]) {
        let len = self.delay_buf.len();
        let act_coeff = (-1.0 / (0.150 * self.sr)).exp();

        // Hermite absolute coefficient sum <= 1.25. Only bypass peak calculation
        // when the entire block plus the previous history is provably below ceiling.
        let limit=self.ceil/self.lanczos_weights.iter().map(|w|w.iter().map(|x|x.abs()).sum::<f64>()).fold(1.26,f64::max)*0.999;
        for block in buf.chunks_mut(128){
        let quiet=self.in_hist.iter().chain(block.iter()).all(|s|s[0].abs()<limit && s[1].abs()<limit);
        for s in block.iter_mut() {
            self.in_hist.copy_within(1..8, 0);
            self.in_hist[7] = *s;

            let s_enter = self.in_hist[3];
            let peak_4x = if quiet{0.}else{self.intersample_peak_4x(&self.in_hist)};
            let req_g = if peak_4x > self.ceil {
                (self.ceil / peak_4x.max(1e-12)).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let delayed = self.delay_buf[self.idx];
            let req_cur = self.req_buf[self.idx];
            self.delay_buf[self.idx] = s_enter;
            self.req_buf[self.idx] = req_g;
            self.pending_peaks += usize::from(req_g < 1.0);
            self.pending_peaks -= usize::from(req_cur < 1.0);

            // Rampa de ataque lookahead suave sem degrau de 1 amostra
            let mut step_target = f64::INFINITY;
            let mut min_future = 1.0f64;
            if self.pending_peaks != 0 {
                for d in 1..=len {
                    let j = (self.idx + d) % len;
                    let rg = self.req_buf[j];
                    if rg < min_future {
                        min_future = rg;
                    }
                    if rg < self.gain {
                        let candidate = self.gain + (rg - self.gain) / (d as f64);
                        if candidate < step_target {
                            step_target = candidate;
                        }
                    }
                }
            }
            if step_target < self.gain {
                self.gain = step_target.min(req_cur);
            } else {
                // Recuperação adaptativa de 35 a 95 ms para que picos breves não abaixem a cama por vários blocos.
                let load = (self.gr_activity * 4.0).clamp(0.0, 1.0);
                let rel_ms = 35.0 + load * (95.0 - 35.0);
                let rel_coeff = (-1.0 / ((rel_ms / 1000.0) * self.sr)).exp();
                let next_g = rel_coeff * self.gain + (1.0 - rel_coeff) * min_future;
                self.gain = next_g.min(req_cur).clamp(0.0, 1.0);
            }

            let gr = (1.0 - self.gain).max(0.0);
            self.gr_activity = act_coeff * self.gr_activity + (1.0 - act_coeff) * gr;

            s[0] = (delayed[0] * self.gain).clamp(-self.ceil, self.ceil);
            s[1] = (delayed[1] * self.gain).clamp(-self.ceil, self.ceil);

            self.idx += 1;
            if self.idx >= len {
                self.idx = 0;
            }
        }
        }
    }
}

pub struct TpdfDither {
    rng: ChaCha8Rng,
}

impl TpdfDither {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    #[inline]
    pub fn quantize_i16(&mut self, x: f64) -> i16 {
        let step = 1.0 / 32767.0;
        let d = (self.rng.gen::<f64>() - self.rng.gen::<f64>()) * step;
        ((x + d) * 32767.0).round().clamp(-32768.0, 32767.0) as i16
    }

    #[inline]
    pub fn quantize_i24(&mut self, x: f64) -> i32 {
        let scale = 8388607.0;
        let step = 1.0 / scale;
        let d = (self.rng.gen::<f64>() - self.rng.gen::<f64>()) * step;
        ((x + d) * scale).round().clamp(-8388608.0, 8388607.0) as i32
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct QaBadge {
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub noise_floor_dbfs: f64,
    pub hiss_ratio_db: f64,
    pub phase_correlation: f64,
    pub seam_max_delta_db: f64,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub failed_join_sec: Option<f64>,
    pub approved: bool,
}

/// Calcula métricas objetivas de QA (anti-chiado 8–16 kHz, fase estéreo, saltos de costura).
pub fn evaluate_qa(buf: &[[f32; 2]], sr: u32, max_tp_dbtp: f64) -> QaBadge {
    if buf.is_empty() {
        return QaBadge {
            integrated_lufs: -60.0,
            true_peak_dbtp: -60.0,
            noise_floor_dbfs: -90.0,
            hiss_ratio_db: -24.0,
            phase_correlation: 0.5,
            seam_max_delta_db: 0.0, failed_join_sec:None,
            approved: false,
        };
    }

    let sr_f = sr as f64;
    let mut bp_mid_hp = Biquad::highpass(sr_f, 500.0, 0.707);
    let mut bp_mid_lp = Biquad::lowpass(sr_f, 2500.0, 0.707);
    let mut hp_hiss = Biquad::highpass(sr_f, 8000.0, 0.707);

    let mut sum_mid_sq = 0.0f64;
    let mut sum_hiss_sq = 0.0f64;
    let mut sum_lr = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut sum_r2 = 0.0f64;
    let mut peak = 0.0f64;

    let block_len = (sr as usize / 5).max(1); // 200 ms
    let mut block_rms = Vec::new();
    let mut b_acc = 0.0f64;
    let mut b_cnt = 0usize;

    for s in buf {
        let l = s[0] as f64;
        let r = s[1] as f64;
        let p = l.abs().max(r.abs());
        if p > peak {
            peak = p;
        }
        sum_lr += l * r;
        sum_l2 += l * l;
        sum_r2 += r * r;

        let (ml, mr) = bp_mid_hp.process_stereo(l, r);
        let (ml2, mr2) = bp_mid_lp.process_stereo(ml, mr);
        let mid_m = 0.5 * (ml2 + mr2);
        sum_mid_sq += mid_m * mid_m;

        let (hl, hr) = hp_hiss.process_stereo(l, r);
        let hiss_m = 0.5 * (hl + hr);
        sum_hiss_sq += hiss_m * hiss_m;

        let m = 0.5 * (l + r);
        b_acc += m * m;
        b_cnt += 1;
        if b_cnt == block_len {
            block_rms.push((b_acc / block_len as f64).sqrt().max(1e-9));
            b_acc = 0.0;
            b_cnt = 0;
        }
    }

    let mut ebu = ebur128::EbuR128::new(2, sr, ebur128::Mode::I | ebur128::Mode::TRUE_PEAK).ok();
    let (lufs, true_peak_lin) = if let Some(ref mut e) = ebu {
        let mut inter = Vec::with_capacity(buf.len() * 2);
        for s in buf {
            inter.push(s[0]);
            inter.push(s[1]);
        }
        let _ = e.add_frames_f32(&inter);
        let l = e.loudness_global().unwrap_or(-20.0).clamp(-60.0, -3.0);
        let tp0 = e.true_peak(0).unwrap_or(peak);
        let tp1 = e.true_peak(1).unwrap_or(peak);
        (l, tp0.max(tp1).max(peak))
    } else {
        (-20.0, peak)
    };

    let tp_db = util::lin_to_db(true_peak_lin.max(1e-9)).clamp(-60.0, 6.0);
    let mid_rms = (sum_mid_sq / buf.len() as f64).sqrt().max(1e-9);
    let hiss_rms = (sum_hiss_sq / buf.len() as f64).sqrt().max(1e-9);
    let hiss_ratio_db = util::lin_to_db(hiss_rms / mid_rms);

    let phase_corr = if sum_l2 > 1e-12 && sum_r2 > 1e-12 {
        (sum_lr / (sum_l2 * sum_r2).sqrt()).clamp(-1.0, 1.0)
    } else {
        1.0
    };

    let mut seam_max_delta_db = 0.0f64;
    for w in block_rms.windows(2) {
        let d = (util::lin_to_db(w[1]) - util::lin_to_db(w[0])).abs();
        if d > seam_max_delta_db {
            seam_max_delta_db = d;
        }
    }

    block_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let nf = block_rms
        .get(block_rms.len() / 10)
        .copied()
        .unwrap_or(1e-4);
    let noise_floor_dbfs = util::lin_to_db(nf).clamp(-96.0, -5.0);

    let approved = tp_db <= max_tp_dbtp + 0.15 && phase_corr >= 0.10 && hiss_ratio_db < 4.5;

    QaBadge {
        integrated_lufs: (lufs * 10.0).round() / 10.0,
        true_peak_dbtp: (tp_db * 10.0).round() / 10.0,
        noise_floor_dbfs: (noise_floor_dbfs * 10.0).round() / 10.0,
        hiss_ratio_db: (hiss_ratio_db * 10.0).round() / 10.0,
        phase_correlation: (phase_corr * 100.0).round() / 100.0,
        failed_join_sec:None,
        seam_max_delta_db: (seam_max_delta_db * 10.0).round() / 10.0,
        approved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_mix_pads_change_processed_audio() {
        use crate::edl::Eq3Band;

        const SR: f64 = 48_000.0;
        let input: Vec<[f64; 2]> = (0..4800)
            .map(|i| {
                let sample = 0.2 * (2.0 * PI * 3000.0 * i as f64 / SR).sin();
                [sample, sample]
            })
            .collect();
        let rms = |chain: &DspChain| {
            let mut buffer = input.clone();
            TrackProcessor::from_chain(SR, Some(chain)).process_buffer(&mut buffer, SR);
            (buffer[2400..].iter().map(|s| s[0] * s[0]).sum::<f64>() / 2400.0).sqrt()
        };
        let default_freq = DspChain {
            eq_3band: Some(Eq3Band { mid_db: Some(6.0), ..Default::default() }),
            ..Default::default()
        };
        let moved_freq = DspChain {
            eq_3band: Some(Eq3Band { mid_db: Some(6.0), mid_hz: Some(3000.0), ..Default::default() }),
            ..Default::default()
        };
        let shifted_distance = DspChain { distance_offset: Some(0.75), ..Default::default() };
        assert!(rms(&moved_freq) > 1.4 * rms(&default_freq));
        assert!(rms(&shifted_distance) < 0.6 * rms(&DspChain::default()));
    }

    #[test]
    fn declicker_attenuates_isolated_impulse() {
        let chain = DspChain {
            de_clicker_enabled: Some(true),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let mut buf = vec![[0.02, 0.02]; 64];
        buf[20] = [0.95, -0.92];
        proc.process_buffer(&mut buf, 48000.0);
        assert!(buf[20][0].abs() < 0.25);
        assert!(buf[20][1].abs() < 0.25);
    }

    #[test]
    fn window_occlusion_attenuates_high_frequencies() {
        let chain = DspChain {
            window_occlusion_pct: Some(85.0),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let mut buf: Vec<[f64; 2]> = (0..4800)
            .map(|i| {
                let s = 0.4 * (2.0 * PI * 10000.0 * (i as f64 / 48000.0)).sin();
                [s, s]
            })
            .collect();
        proc.process_buffer(&mut buf, 48000.0);
        let tail_rms = (buf[2400..].iter().map(|s| s[0] * s[0]).sum::<f64>() / 2400.0).sqrt();
        assert!(tail_rms < 0.08, "10kHz tail RMS was {}", tail_rms);
    }

    #[test]
    fn stereo_reverb_creates_decay_tail() {
        let chain = DspChain {
            reverb_mix: Some(0.45),
            reverb_room_size: Some(0.75),
            reverb_damping: Some(0.4),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let mut buf = vec![[0.0, 0.0]; 12000];
        buf[0] = [0.8, 0.4];
        proc.process_buffer(&mut buf, 48000.0);
        let tail_energy: f64 = buf[1200..6000].iter().map(|s| s[0].abs() + s[1].abs()).sum();
        assert!(tail_energy > 0.5, "reverb tail energy too small: {}", tail_energy);
    }

    #[test]
    fn mid_side_widener_mono_and_wide() {
        let mono_chain = DspChain {
            stereo_width: Some(0.0),
            ..Default::default()
        };
        let mut proc_m = TrackProcessor::from_chain(48000.0, Some(&mono_chain));
        let mut buf_m = vec![[0.6, -0.2]; 8];
        proc_m.process_buffer(&mut buf_m, 48000.0);
        assert!((buf_m[0][0] - buf_m[0][1]).abs() < 1e-9);

        let wide_chain = DspChain {
            stereo_width: Some(1.6),
            ..Default::default()
        };
        let mut proc_w = TrackProcessor::from_chain(48000.0, Some(&wide_chain));
        let mut buf_w = vec![[0.4, 0.1]; 8];
        proc_w.process_buffer(&mut buf_w, 48000.0);
        assert!((buf_w[0][0] - buf_w[0][1]).abs() > 0.3 * 1.5);
    }

    #[test]
    fn autopan_lfo_phase_is_continuous_across_chunks() {
        let chain = DspChain {
            wind_autopan_hz: Some(0.25),
            wind_autopan_depth: Some(0.8),
            ..Default::default()
        };
        let sr = 48000.0;
        let mut proc_full = TrackProcessor::from_chain(sr, Some(&chain));
        let mut full = vec![[0.5, 0.5]; 24000];
        proc_full.process_buffer_at(&mut full, sr, 10.0);

        let mut proc_chunk = TrackProcessor::from_chain(sr, Some(&chain));
        let mut c1 = vec![[0.5, 0.5]; 12000];
        let mut c2 = vec![[0.5, 0.5]; 12000];
        proc_chunk.process_buffer_at(&mut c1, sr, 10.0);
        proc_chunk.process_buffer_at(&mut c2, sr, 10.0 + 12000.0 / sr);

        for i in 0..12000 {
            assert!((full[i][0] - c1[i][0]).abs() < 1e-12);
            assert!((full[12000 + i][0] - c2[i][0]).abs() < 1e-12);
            assert!((full[12000 + i][1] - c2[i][1]).abs() < 1e-12);
        }
    }

    #[test]
    fn tape_warmth_saturates_without_clipping() {
        let chain = DspChain {
            tape_warmth_pct: Some(75.0),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let mut buf_hi = vec![[0.9, -0.9]; 8];
        proc.process_buffer(&mut buf_hi, 48000.0);
        assert!(buf_hi[4][0] < 0.9 && buf_hi[4][0] > 0.25);
        assert!((buf_hi[4][0] + buf_hi[4][1]).abs() < 1e-9);

        proc.reset();
        let mut buf_lo = vec![[0.05, -0.05]; 8];
        proc.process_buffer(&mut buf_lo, 48000.0);
        assert!(buf_lo[4][0] > 0.04 && buf_lo[4][0] < 0.06);
    }

    #[test]
    fn resample_sinc_preserves_14khz_flatness() {
        let sr_in = 44100u32;
        let sr_out = 48000u32;
        let input: Vec<[f32; 2]> = (0..sr_in as usize)
            .map(|i| {
                let v = (0.5 * (2.0 * PI * 14000.0 * (i as f64 / sr_in as f64)).sin()) as f32;
                [v, -v]
            })
            .collect();
        let out = resample_sinc_stereo(&input, sr_in, sr_out, None);
        assert_eq!(out.len(), sr_out as usize);

        let in_rms = (input[4410..39690]
            .iter()
            .map(|s| (s[0] as f64).powi(2))
            .sum::<f64>()
            / 35280.0)
            .sqrt();
        let out_rms = (out[4800..43200]
            .iter()
            .map(|s| (s[0] as f64).powi(2))
            .sum::<f64>()
            / 38400.0)
            .sqrt();
        let diff_db = util::lin_to_db(out_rms / in_rms).abs();
        assert!(diff_db < 0.15, "14kHz attenuation was {:.3} dB", diff_db);
    }

    #[test]
    fn lookahead_limiter_caps_inter_sample_peak_smoothly() {
        let sr = 48000u32;
        let mut lim = TruePeakLimiter::new(sr as f64, -1.0);
        // Tom de 12 kHz (fs/4) deslocado em pi/4 com true peak > +2.0 dBTP
        let mut buf: Vec<[f64; 2]> = (0..9600)
            .map(|i| {
                let phase = 2.0 * PI * 12000.0 * (i as f64 / sr as f64) + std::f64::consts::FRAC_PI_4;
                let env = if i < 2400 { 0.3 } else if i < 6000 { 1.35 } else { 0.2 };
                let s = env * phase.sin();
                [s, s]
            })
            .collect();
        lim.process(&mut buf);

        let f32_buf: Vec<[f32; 2]> = buf.iter().map(|s| [s[0] as f32, s[1] as f32]).collect();
        let qa = evaluate_qa(&f32_buf, sr, -1.0);
        assert!(
            qa.true_peak_dbtp <= -0.95,
            "true_peak_dbtp {} exceeded -1.0 dBTP",
            qa.true_peak_dbtp
        );
        // Checa região antes da transição para garantir ausência de clique abrupto de ganho
        for s in &buf[500..2300] {
            assert!(s[0].abs() <= 0.32);
        }
    }

    #[test]
    fn declicker_stereo_independent_and_preserves_natural_transient() {
        let chain = DspChain {
            de_clicker_enabled: Some(true),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let mut buf = vec![[0.02, 0.02]; 128];
        // Canal L recebe glitch digital isolado de 1 amostra
        buf[40][0] = 0.95;
        // Canal R recebe transiente acústico natural de gota/fogo (subida e decaimento em ~40 amostras)
        for k in 0..40 {
            let env = if k < 4 {
                (k + 1) as f64 / 4.0
            } else {
                (-(k as f64 - 3.0) / 14.0).exp()
            };
            buf[40 + k][1] = 0.02 + 0.45 * env;
        }
        let orig_r: Vec<f64> = buf.iter().map(|s| s[1]).collect();

        proc.process_buffer(&mut buf, 48000.0);
        // L teve o clique removido
        assert!(buf[40][0].abs() < 0.15, "left click remained: {}", buf[40][0]);
        // R manteve o transiente natural intacto (canal independente)
        for i in 0..buf.len() {
            assert!(
                (buf[i][1] - orig_r[i]).abs() < 1e-9,
                "natural right transient altered at {}: {} vs {}",
                i,
                buf[i][1],
                orig_r[i]
            );
        }
    }

    #[test]
    fn reverb_respects_pre_delay_hpf_and_unity_dry() {
        let sr = 48000.0;
        let chain = DspChain {
            reverb_enabled: Some(true),
            reverb_mix: Some(0.5),
            reverb_room_size: Some(0.75),
            reverb_damping: Some(0.4),
            reverb_pre_delay_ms: Some(25.0),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(sr, Some(&chain));
        let mut buf = vec![[0.0, 0.0]; 12000];
        buf[0] = [0.8, 0.4];
        proc.process_buffer(&mut buf, sr);

        // Dry = 1.0 fixo na amostra 0
        assert!((buf[0][0] - 0.8).abs() < 1e-9);
        assert!((buf[0][1] - 0.4).abs() < 1e-9);

        // 25 ms @ 48 kHz = 1200 amostras de pre-delay silencioso antes da cauda
        for i in 1..1200 {
            assert!(
                buf[i][0].abs() < 1e-9 && buf[i][1].abs() < 1e-9,
                "wet leaked before pre-delay at {}",
                i
            );
        }
        let tail_energy: f64 = buf[1200..8000].iter().map(|s| s[0].abs() + s[1].abs()).sum();
        assert!(tail_energy > 0.5, "reverb tail too weak: {}", tail_energy);

        // Verifica HPF 140 Hz no wet com senoide grave de 45 Hz (dry permanece intacto)
        proc.reset();
        let mut low = vec![[0.0, 0.0]; 24000];
        for (i, s) in low.iter_mut().enumerate() {
            let v = 0.5 * (2.0 * PI * 45.0 * (i as f64 / sr)).sin();
            *s = [v, v];
        }
        let dry_tail = low[12000..].to_vec();
        proc.process_buffer(&mut low, sr);
        let diff_rms = (low[12000..]
            .iter()
            .zip(dry_tail.iter())
            .map(|(o, d)| (o[0] - d[0]).powi(2))
            .sum::<f64>()
            / 12000.0)
            .sqrt();
        assert!(diff_rms < 0.05, "45Hz wet should be attenuated by HPF 140Hz, got {}", diff_rms);
    }

    #[test]
    fn bypass_all_is_bit_transparent() {
        let chain = DspChain {
            bypass_all: Some(true),
            highpass_hz: Some(320.0),
            lowpass_hz: Some(4000.0),
            window_occlusion_pct: Some(90.0),
            reverb_mix: Some(0.75),
            reverb_pre_delay_ms: Some(25.0),
            stereo_width: Some(0.2),
            tape_warmth_pct: Some(85.0),
            wind_autopan_hz: Some(0.25),
            wind_autopan_depth: Some(0.9),
            de_clicker_enabled: Some(true),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let orig: Vec<[f64; 2]> = (0..512)
            .map(|i| [(i as f64 * 0.017).sin() * 0.6, (i as f64 * 0.031).cos() * 0.4])
            .collect();
        let mut buf = orig.clone();
        proc.process_buffer(&mut buf, 48000.0);
        for (a, b) in buf.iter().zip(orig.iter()) {
            assert_eq!(a[0].to_bits(), b[0].to_bits());
            assert_eq!(a[1].to_bits(), b[1].to_bits());
        }
    }

    #[test]
    fn individual_module_bypass_disables_while_keeping_params() {
        let chain = DspChain {
            occlusion_enabled: Some(false),
            window_occlusion_pct: Some(95.0),
            reverb_enabled: Some(false),
            reverb_mix: Some(0.8),
            stereo_enabled: Some(false),
            stereo_width: Some(0.0),
            warmth_enabled: Some(false),
            tape_warmth_pct: Some(95.0),
            autopan_enabled: Some(false),
            wind_autopan_hz: Some(0.4),
            wind_autopan_depth: Some(1.0),
            ..Default::default()
        };
        let mut proc = TrackProcessor::from_chain(48000.0, Some(&chain));
        let orig = vec![[0.6, -0.2], [0.4, 0.1], [-0.3, 0.5], [0.0, 0.0]];
        let mut buf = orig.clone();
        proc.process_buffer(&mut buf, 48000.0);
        for (a, b) in buf.iter().zip(orig.iter()) {
            assert_eq!(a[0].to_bits(), b[0].to_bits());
            assert_eq!(a[1].to_bits(), b[1].to_bits());
        }
    }

    #[test]
    fn autopan_preserves_phase_correlation_above_045() {
        let chain = DspChain {
            autopan_enabled: Some(true),
            wind_autopan_hz: Some(0.5),
            wind_autopan_depth: Some(1.0),
            ..Default::default()
        };
        let sr = 48000u32;
        let mut proc = TrackProcessor::from_chain(sr as f64, Some(&chain));
        let mut buf: Vec<[f64; 2]> = (0..sr as usize * 2)
            .map(|i| {
                let l = 0.35 * (2.0 * PI * 320.0 * (i as f64 / sr as f64)).sin();
                let r = 0.35 * (2.0 * PI * 320.0 * (i as f64 / sr as f64) + 0.4).sin();
                [l, r]
            })
            .collect();
        proc.process_buffer(&mut buf, sr as f64);
        let f32_buf: Vec<[f32; 2]> = buf.iter().map(|s| [s[0] as f32, s[1] as f32]).collect();
        let qa = evaluate_qa(&f32_buf, sr, -1.0);
        assert!(
            qa.phase_correlation >= 0.45,
            "autopan phase correlation dropped to {}",
            qa.phase_correlation
        );
    }

    #[test]
    fn v4_spatial_and_drift_are_chunk_invariant() {
        use crate::edl::{DistancePoint, DspChain, PanPoint};
        let sr = 48000.0;
        let chain = DspChain {
            pan_automation: Some(vec![
                PanPoint { time_sec: 0.0, pan: -0.6 },
                PanPoint { time_sec: 2.0, pan: 0.7 },
            ]),
            distance_automation: Some(vec![
                DistancePoint { time_sec: 0.0, distance: 0.0 },
                DistancePoint { time_sec: 2.0, distance: 0.8 },
            ]),
            slow_drift_enabled: Some(true),
            slow_drift_depth_db: Some(2.0),
            slow_drift_seed: Some(99),
            ..Default::default()
        };
        let n = (sr * 2.0) as usize;
        let src: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let x = ((i as f64) * 0.013).sin() * 0.3;
                [x, -x * 0.8]
            })
            .collect();
        let mut whole = src.clone();
        TrackProcessor::from_chain(sr, Some(&chain)).process_buffer_at(&mut whole, sr, 0.0);
        let mut chunked = src.clone();
        let mut p = TrackProcessor::from_chain(sr, Some(&chain));
        let mut off = 0;
        for size in [4800usize, 333, 20000, 17].iter().cycle() {
            if off >= n {
                break;
            }
            let end = (off + size).min(n);
            p.process_buffer_at(&mut chunked[off..end], sr, off as f64 / sr);
            off = end;
        }
        let max_diff = whole
            .iter()
            .zip(chunked.iter())
            .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
            .fold(0.0, f64::max);
        assert!(max_diff < 2e-3, "prévia em blocos diverge do render: {}", max_diff);
        assert!(whole.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
        // No fim a fonte foi para a direita: o canal L deve estar mais baixo que o R.
        let tail = &whole[n - 4800..];
        let el: f64 = tail.iter().map(|s| s[0] * s[0]).sum();
        let er: f64 = tail.iter().map(|s| s[1] * s[1]).sum();
        assert!(er > el, "pan automation não moveu a fonte para a direita");
    }

    #[test]
    fn v4_headphone_crossfeed_keeps_level_sane() {
        let mut cf = HeadphoneCrossfeed::new(48000.0);
        let mut buf: Vec<[f64; 2]> = (0..48000).map(|i| [((i as f64) * 0.05).sin() * 0.5, 0.0]).collect();
        cf.process(&mut buf);
        let peak = buf.iter().map(|s| s[0].abs().max(s[1].abs())).fold(0.0, f64::max);
        let right: f64 = buf.iter().map(|s| s[1].abs()).sum();
        assert!(peak <= 0.55 && right > 0.0, "crossfeed: pico {} / sangria {}", peak, right);
    }

}
