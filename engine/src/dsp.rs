//! Cadeia DSP de alta precisão (f64 nos filtros Biquad, Resampler Sinc/Lanczos-6,
//! Lookahead True-Peak Limiter 4x, De-Clicker estéreo independente, Reverb modulado com pre-delay,
//! Window Occlusion transparente, Tape Warmth 2x, Auto-Pan constante, TPDF Dither e QA EBU R128).

use crate::edl::{BedKind, BinauralSleep, DistancePoint, DspChain, PanPoint, TonePoint};
use crate::util;
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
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

    /// Passa-banda com ganho 1 e fase 0 no centro.
    pub fn bandpass(sr: f64, freq: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * (freq.clamp(15.0, sr * 0.45) / sr);
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        Self { b0: alpha / a0, b2: -alpha / a0, a1: -2.0 * w0.cos() / a0, a2: (1.0 - alpha) / a0, ..Self::identity() }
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

const PHASES: usize = 1024;
/// Pesos Lanczos-6 prontos para `PHASES` posições entre duas amostras.
static LANCZOS: std::sync::LazyLock<Vec<[f32; 12]>> = std::sync::LazyLock::new(|| {
    (0..=PHASES).map(|phase| {
        let frac = phase as f64 / PHASES as f64;
        let weights: [f64; 12] = std::array::from_fn(|k| {
            let x = frac + 5.0 - k as f64;
            if x.abs() < 6.0 { sinc(x) * sinc(x / 6.0) } else { 0.0 }
        });
        let sum: f64 = weights.iter().sum();
        weights.map(|w| (w / sum) as f32)
    }).collect()
});

/// O mesmo Lanczos-6 com pesos tabelados: a micro-afinação roda em horas de camadas.
#[inline]
pub(crate) fn sample_lanczos_table(buf: &[[f32; 2]], pos: f64) -> [f64; 2] {
    if buf.is_empty() { return [0.0, 0.0]; }
    let p = pos.clamp(0.0, (buf.len() - 1) as f64);
    let base = p as usize;
    let weights = &LANCZOS[((p - base as f64) * PHASES as f64).round() as usize];
    let mut sum = [0.0f32; 2];
    if base >= 5 && base + 7 <= buf.len() {
        for (s, w) in buf[base - 5..base + 7].iter().zip(weights) {
            sum[0] += s[0] * w;
            sum[1] += s[1] * w;
        }
    } else {
        for (k, w) in weights.iter().enumerate() {
            let s = buf[(base + k).saturating_sub(5).min(buf.len() - 1)];
            sum[0] += s[0] * w;
            sum[1] += s[1] * w;
        }
    }
    [sum[0] as f64, sum[1] as f64]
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

/// Reverb FDN: oito linhas de atraso de tamanhos primos que se realimentam por uma matriz de
/// Hadamard. Cada volta espalha o som por todas as linhas, então o eco fica denso e sem o
/// tom metálico de linhas que se repetem sozinhas.
#[derive(Clone, Debug)]
struct Fdn {
    lines: [FdnLine; 8],
}

#[derive(Clone, Debug)]
struct FdnLine {
    buf: Vec<f64>,
    idx: usize,
    len: f64,
    gain: f64,
    damp: f64,
    store: f64,
    /// Oscilador lento `(seno, cosseno)`, seu passo por amostra e o ponto de partida.
    lfo: [f64; 2],
    step: [f64; 2],
    start: [f64; 2],
}

impl Fdn {
    /// Atrasos em amostras a 48 kHz (21 a 46 ms).
    const LENGTHS: [f64; 8] = [1009.0, 1151.0, 1307.0, 1459.0, 1619.0, 1801.0, 1997.0, 2203.0];
    const WOBBLE: f64 = 6.0;

    fn new(sr: f64, feedback: f64, damping: f64) -> Self {
        Self { lines: std::array::from_fn(|i| {
            let len = next_prime((Self::LENGTHS[i] * sr / 48000.0).max(17.0) as usize) as f64;
            // Mesmo tempo de decaimento em todas: a linha longa perde mais por volta.
            let gain = feedback.powf(len / (1350.0 * sr / 44100.0));
            let (sin, cos) = (2.0 * PI * (0.15 + 0.30 * i as f64 / 7.0) / sr).sin_cos();
            let (s0, c0) = (2.0 * PI * i as f64 * 0.381966).sin_cos();
            FdnLine { buf: vec![0.0; len as usize + 16], idx: 0, len, gain, damp: damping * 0.65, store: 0.0,
                lfo: [s0, c0], step: [sin, cos], start: [s0, c0] }
        }) }
    }

    #[inline]
    fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let mut x: [f64; 8] = std::array::from_fn(|i| self.lines[i].read());
        // Cada ouvido ouve mais as próprias linhas e um pouco das do outro lado.
        let (a, b) = ([x[0] - x[2], x[4] - x[6]], [x[1] - x[3], x[5] - x[7]]);
        let out = (a[0] + a[1] + 0.5 * (b[0] - b[1]), b[0] + b[1] + 0.5 * (a[0] - a[1]));
        // Hadamard 8x8 em três passos de somas e diferenças.
        for half in [1, 2, 4] {
            for i in (0..8).filter(|i| i & half == 0) {
                (x[i], x[i + half]) = (x[i] + x[i + half], x[i] - x[i + half]);
            }
        }
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.write(if i % 2 == 0 { l } else { r }, x[i] * std::f64::consts::FRAC_1_SQRT_2 * 0.5);
        }
        out
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.buf.fill(0.0);
            (line.idx, line.store, line.lfo) = (0, 0.0, line.start);
        }
    }
}

impl FdnLine {
    #[inline]
    fn read(&mut self) -> f64 {
        let cap = self.buf.len();
        let delay = self.len + Fdn::WOBBLE * self.lfo[0];
        let [s, c] = self.lfo;
        self.lfo = [s * self.step[1] + c * self.step[0], c * self.step[1] - s * self.step[0]];
        let whole = delay as usize;
        let at = |back: usize| { let i = self.idx + cap - back; self.buf[if i >= cap { i - cap } else { i }] };
        let (a, b) = (at(whole), at(whole + 1));
        self.store = (a + (b - a) * (delay - whole as f64)) * (1.0 - self.damp) + self.store * self.damp;
        // Silêncio de verdade no fim da cauda, em vez de números minúsculos e lentos.
        if self.store.abs() < 1e-20 { self.store = 0.0; }
        self.store
    }

    #[inline]
    fn write(&mut self, input: f64, mixed: f64) {
        self.buf[self.idx] = input + mixed * self.gain;
        self.idx = if self.idx + 1 == self.buf.len() { 0 } else { self.idx + 1 };
    }
}

fn next_prime(from: usize) -> usize {
    (from..).find(|n| (2..).take_while(|d| d * d <= *n).all(|d| n % d != 0)).unwrap_or(from)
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

#[derive(Clone)]
pub(crate) struct StereoReverb {
    pre_delay_buf: Vec<[f64; 2]>,
    pre_delay_idx: usize,
    /// Pré-atraso variável (amostras) dentro do buffer; `None` = o buffer inteiro.
    tap: Option<f64>,
    wet_hpf: Biquad,
    wet_lpf: Biquad,
    fdn: Fdn,
    /// Resposta de um espaço real no lugar do FDN.
    convolution: Option<crate::convolution::Stream>,
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    mix: f64,
}

/// Níveis que deixam os reverbs tão altos quanto o antigo com o mesmo `mix`.
const FDN_LEVEL: f64 = 0.25;
const IR_LEVEL: f64 = 0.23;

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
            tap: None,
            wet_hpf: Biquad::highpass(sr, 140.0, 0.707),
            wet_lpf: Biquad::lowpass(sr, 7500.0, 0.707),
            fdn: Fdn::new(sr, fb, damp),
            convolution: None,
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

    /// Troca o FDN pela resposta de um espaço. A convolução atrasa `FRAMES` amostras (11 ms),
    /// descontadas do pré-atraso; abaixo disso o eco sai no mínimo possível.
    fn with_ir(mut self, kernel: std::sync::Arc<crate::convolution::Kernel>) -> Self {
        let left = self.pre_delay_buf.len().saturating_sub(crate::convolution::FRAMES);
        self.pre_delay_buf.truncate(left);
        self.convolution = Some(crate::convolution::Stream::new(kernel));
        self
    }

    #[inline]
    pub(crate) fn process_stereo(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (dl, dr) = if self.pre_delay_buf.is_empty() {
            (l, r)
        } else {
            let mut out = self.pre_delay_buf[self.pre_delay_idx];
            self.pre_delay_buf[self.pre_delay_idx] = [l, r];
            if let Some(tap) = self.tap {
                let len = self.pre_delay_buf.len();
                let tap = if self.convolution.is_some() { (tap - crate::convolution::FRAMES as f64).max(0.0) } else { tap };
                let whole = tap as usize;
                let a = self.pre_delay_buf[(self.pre_delay_idx + len - whole) % len];
                let b = self.pre_delay_buf[(self.pre_delay_idx + len - whole - 1) % len];
                let u = tap - whole as f64;
                out = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            }
            self.pre_delay_idx += 1;
            if self.pre_delay_idx >= self.pre_delay_buf.len() {
                self.pre_delay_idx = 0;
            }
            (out[0], out[1])
        };

        if let Some(space) = &mut self.convolution {
            let [wl, wr] = space.push(dl, dr);
            return (l + wl as f64 * IR_LEVEL * self.mix, r + wr as f64 * IR_LEVEL * self.mix);
        }

        let (hl, hr) = self.wet_hpf.process_stereo(dl, dr);
        let in_l = hl * 0.5 + hr * 0.12;
        let in_r = hr * 0.5 + hl * 0.12;

        let (mut wl, mut wr) = self.fdn.process(in_l, in_r);
        wl *= FDN_LEVEL;
        wr *= FDN_LEVEL;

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
        self.fdn.reset();
        if let Some(space) = &mut self.convolution { space.reset(); }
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
    warmth: Option<AnalogWarmth>,
    autopan_hz: f64,
    autopan_depth: f64,
    reverb: Option<StereoReverb>,
    spatial: Option<SpatialMotion>,
    drift: Option<SlowDrift>,
    thunder: Option<ThunderTone>,
    sleep_safe: Option<SleepSafeShaper>,
    scene: Option<SceneMotion>,
}

/// Curva cosseno entre pontos `(tempo, valor)`, com a mesma suavidade da automação de ganho.
/// Lado (-1..1) da trajetória no instante `t`.
pub(crate) fn pan_at(points: &[PanPoint], t: f64) -> f64 {
    let next = points.partition_point(|p| p.time_sec <= t);
    let near = &points[next.saturating_sub(1)..(next + 1).min(points.len())];
    let (a, b) = (&near[0], &near[near.len() - 1]);
    let (from, to) = (a.pan.clamp(-1.0, 1.0), b.pan.clamp(-1.0, 1.0));
    from + (to - from) * crate::remix::curve_position(t, a.time_sec, b.time_sec, a.linear)
}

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

/// Trovão que muda de timbre com a distância: o ar come os agudos, o som direto dá lugar
/// ao eco e o trovão a meia distância ganha um pouco de calor grave.
struct ThunderTone {
    dist: Vec<(f64, f64)>,
    offset: f64,
    last: Option<f64>,
    air: Biquad,
    warmth: Biquad,
    base_mix: f64,
    base_delay_ms: f64,
    target: (f64, f64),
}

/// `(corte do ar em Hz, calor em 55 Hz em dB, reverb a mais, pré-atraso em ms)`.
fn thunder_tone_at(d: f64, base_delay_ms: f64) -> (f64, f64, f64, f64) {
    let ramp = |a: f64, b: f64| ((d - a) / (b - a)).clamp(0.0, 1.0);
    let air = if d < 0.30 {
        18000.0 * 0.1f64.powf(ramp(0.25, 0.30))
    } else if d < 0.55 {
        1800.0 * (800.0f64 / 1800.0).powf(ramp(0.30, 0.55))
    } else {
        750.0 * (350.0f64 / 750.0).powf(ramp(0.55, 1.0))
    };
    let warmth = 1.5 * ramp(0.25, 0.30) * (1.0 - ramp(0.55, 0.60));
    let far = ramp(0.50, 0.55);
    (air, warmth, far * (0.12 + 0.08 * ramp(0.55, 1.0)),
        base_delay_ms + (30.0 + 25.0 * ramp(0.55, 1.0) - base_delay_ms) * far)
}

impl ThunderTone {
    fn update(&mut self, t: f64, sr: f64, reverb: &mut Option<StereoReverb>) {
        let d = (eval_curve(&self.dist, t, 0.0) + self.offset).clamp(0.0, 1.0);
        if self.last == Some(d) { return; }
        let (air, warmth, wet, delay_ms) = thunder_tone_at(d, self.base_delay_ms);
        self.air.retune(Biquad::lowpass(sr, air, 0.707));
        self.warmth.retune(Biquad::peaking(sr, 55.0, 0.7, warmth));
        self.target = ((self.base_mix + wet).min(1.0), delay_ms / 1000.0 * sr);
        if let (None, Some(rev)) = (self.last, reverb) {
            (rev.mix, rev.tap) = (self.target.0, Some(self.target.1));
        }
        self.last = Some(d);
    }

    /// Reverb e pré-atraso chegam ao alvo aos poucos, para a cauda do trovão anterior não estalar.
    fn glide(&self, rev: &mut StereoReverb) {
        rev.mix += (self.target.0 - rev.mix) * 0.0005;
        if let Some(tap) = &mut rev.tap { *tap += (self.target.1 - *tap).clamp(-0.02, 0.02); }
    }

    fn reset(&mut self) {
        self.last = None;
        self.air.reset();
        self.warmth.reset();
    }
}

/// Trovão seguro para dormir: compressor suave que ouve a faixa do estalo (1,2–6 kHz) e age
/// quando o ataque salta acima do próprio trovão. O corte é uma prateleira a partir de
/// 1,2 kHz, para não sobrar o chiado acima do estalo; o ronco grave passa intacto.
struct SleepSafeShaper {
    band: Biquad,
    low: [f64; 2],
    low_pole: f64,
    fast: f64,
    slow: f64,
    attack: f64,
    release: f64,
    body: f64,
}

impl SleepSafeShaper {
    const FLOOR_DB: f64 = -46.0;
    const KNEE_DB: f64 = 12.0;
    const MAX_CUT_DB: f64 = 14.0;

    fn new(sr: f64) -> Self {
        let (lo, hi) = (1200.0f64, 6000.0f64);
        let pole = |sec: f64| (-1.0 / (sec * sr)).exp();
        Self { band: Biquad::bandpass(sr, (lo * hi).sqrt(), (lo * hi).sqrt() / (hi - lo)),
            low: [0.0; 2], low_pole: (-2.0 * PI * lo / sr).exp(),
            fast: 0.0, slow: 0.0, attack: pole(0.0002), release: pole(0.120), body: pole(0.400) }
    }

    fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (bl, br) = self.band.process_stereo(l, r);
        for (low, x) in self.low.iter_mut().zip([l, r]) { *low = x + (*low - x) * self.low_pole; }
        let level = bl.abs().max(br.abs());
        let pole = if level > self.fast { self.attack } else { self.release };
        self.fast = level + (self.fast - level) * pole;
        self.slow = level + (self.slow - level) * self.body;
        // Pico de um som contínuo fica uns 9 dB acima da média: isso ainda não é estalo.
        let threshold = (util::lin_to_db(self.slow.max(1e-9)) + 9.0).max(Self::FLOOR_DB);
        let over = util::lin_to_db(self.fast.max(1e-9)) - threshold + Self::KNEE_DB * 0.5;
        if over <= 0.0 { return (l, r); }
        let excess = if over < Self::KNEE_DB { over * over / (2.0 * Self::KNEE_DB) } else { over - Self::KNEE_DB * 0.5 };
        let cut = util::db_to_lin(-(excess * 0.75).min(Self::MAX_CUT_DB)) - 1.0;
        (l + (l - self.low[0]) * cut, r + (r - self.low[1]) * cut)
    }

    fn reset(&mut self) {
        self.band.reset();
        self.low = [0.0; 2];
        (self.fast, self.slow) = (0.0, 0.0);
    }
}

/// O que os atos da narrativa fazem com a faixa: a janela que fecha e o estéreo que abre.
/// (A distância dos atos entra no `SpatialMotion`.)
struct SceneMotion {
    occlusion: Vec<(f64, f64)>,
    width: Vec<(f64, f64)>,
    /// Janela fixa da faixa (%), ou `None` com o simulador desligado.
    base_pct: Option<f64>,
    quantum: Option<u64>,
    window: [Biquad; 2],
    width_now: f64,
}

impl SceneMotion {
    fn update(&mut self, absolute_frame: u64, sr: f64) {
        let quantum = absolute_frame / 256;
        if self.quantum == Some(quantum) { return; }
        self.quantum = Some(quantum);
        let t = quantum as f64 * 256.0 / sr;
        self.width_now = eval_curve(&self.width, t, 1.0);
        if let Some(base) = self.base_pct {
            let closed = ((base + eval_curve(&self.occlusion, t, 0.0)) / 100.0).clamp(0.0, 1.0);
            // Janela aberta: o corte sai da faixa audível aos poucos, sem ligar e desligar o filtro.
            let open = 1.0 - (closed / 0.05).min(1.0);
            let cut = window_cut(closed) * (1.0 - open) + 21600.0 * open;
            self.window[0].retune(Biquad::lowpass(sr, cut, 0.707));
            self.window[1].retune(Biquad::low_shelf(sr, 220.0, 0.6 * closed));
        }
    }
}

/// Corte de agudos do simulador de janela (0 = aberta, 1 = fechada).
fn window_cut(closed: f64) -> f64 {
    18000.0 * (4200.0 / 18000.0_f64).powf(closed)
}

/// Narrativa espacial v4: a fonte se move no estéreo (pan) e se aproxima/afasta (distância).
/// Tudo é função do tempo absoluto da timeline, então prévia e render final soam idênticos.
pub struct SpatialMotion {
    pan: Vec<PanPoint>,
    dist: Vec<(f64, f64)>,
    distance_offset: f64,
    /// Distância que os atos da narrativa somam.
    scene: Vec<(f64, f64)>,
    lp_state: [f64; 2],
}

impl SpatialMotion {
    pub fn new(
        pan: Option<&Vec<PanPoint>>,
        dist: Option<&Vec<DistancePoint>>,
        distance_offset: f64,
    ) -> Option<Self> {
        let pan = pan.cloned().unwrap_or_default();
        let dist: Vec<(f64, f64)> = dist
            .map(|v| v.iter().map(|p| (p.time_sec, p.distance.clamp(0.0, 1.0))).collect())
            .unwrap_or_default();
        if pan.is_empty() && dist.is_empty() && distance_offset == 0.0 {
            return None;
        }
        Some(Self { pan, dist, distance_offset, scene: Vec::new(), lp_state: [0.0, 0.0] })
    }

    pub fn reset(&mut self) {
        self.lp_state = [0.0, 0.0];
    }

    /// Parâmetros no instante `t`: (ganho L, ganho R, coeficiente passa-baixa, ganho de distância).
    pub(crate) fn params_at(&self, t: f64, sr: f64) -> (f64, f64, f64, f64) {
        let p = if self.pan.is_empty() { 0.0 } else { pan_at(&self.pan, t) };
        let angle = (p + 1.0) * std::f64::consts::FRAC_PI_4;
        let d = (eval_curve(&self.dist, t, 0.0) + self.distance_offset + eval_curve(&self.scene, t, 0.0)).clamp(0.0, 1.0);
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
    /// Graves do próprio ouvido (só no BS2B).
    own: [f64; 2],
    /// Energia recente do centro e dos lados (só no BS2B).
    energy: [f64; 2],
    ease: f64,
    a: f64,
    amount: f64,
    bs2b: bool,
}

impl HeadphoneCrossfeed {
    /// Estilo BS2B (Bauer): cada ouvido cede parte dos próprios graves e recebe a mesma parte do
    /// outro lado, 4,5 dB abaixo. A soma em mono continua igual e o timbre não escurece.
    pub fn bs2b(sr: f64) -> Self {
        let feed = util::db_to_lin(-4.5);
        Self { amount: feed / (1.0 + feed), bs2b: true, ..Self::new(sr) }
    }

    pub fn is_bs2b(&self) -> bool { self.bs2b }

    pub fn new(sr: f64) -> Self {
        let d = ((0.00030 * sr).round() as usize).max(1);
        Self {
            delay: vec![[0.0, 0.0]; d],
            pos: 0,
            lp: [0.0, 0.0],
            own: [0.0, 0.0],
            energy: [0.0, 0.0],
            ease: 1.0 - (-1.0 / (0.3 * sr)).exp(),
            a: (-2.0 * PI * 700.0 / sr).exp(),
            amount: util::db_to_lin(-8.0),
            bs2b: false,
        }
    }

    pub fn reset(&mut self) {
        for d in &mut self.delay {
            *d = [0.0, 0.0];
        }
        self.pos = 0;
        self.lp = [0.0, 0.0];
        self.own = [0.0, 0.0];
        self.energy = [0.0, 0.0];
    }

    pub fn process(&mut self, buf: &mut [[f64; 2]]) {
        let norm = if self.bs2b { 1.0 } else { 1.0 / (1.0 + self.amount * 0.5) };
        let give = if self.bs2b { self.amount } else { 0.0 };
        for s in buf.iter_mut() {
            let delayed = self.delay[self.pos];
            self.delay[self.pos] = *s;
            self.pos = (self.pos + 1) % self.delay.len();
            self.lp[0] = (1.0 - self.a) * delayed[1] + self.a * self.lp[0];
            self.lp[1] = (1.0 - self.a) * delayed[0] + self.a * self.lp[1];
            for (own, x) in self.own.iter_mut().zip(*s) { *own = (1.0 - self.a) * x + self.a * *own; }
            let l = (s[0] + self.amount * self.lp[0] - give * self.own[0]) * norm;
            let r = (s[1] + self.amount * self.lp[1] - give * self.own[1]) * norm;
            *s = [l, r];
            if self.bs2b {
                // Lados até 1/3 da energia do centro: a correlação não desce de +0,5, e a soma em
                // mono nem percebe.
                let (mid, side) = (0.5 * (l + r), 0.5 * (l - r));
                self.energy[0] += (mid * mid - self.energy[0]) * self.ease;
                self.energy[1] += (side * side - self.energy[1]) * self.ease;
                let width = (0.31 * self.energy[0] / self.energy[1].max(1e-30)).sqrt().min(1.0);
                *s = [mid + side * width, mid - side * width];
            }
        }
    }
}

/// Atraso entre os ouvidos de uma camada deslocada: o som chega depois no ouvido oposto, até
/// 0,55 ms com a camada toda de um lado.
pub(crate) struct InterauralDelay {
    line: [[f64; 2]; 64],
    at: usize,
    delay: [f64; 2],
    ready: bool,
}

impl InterauralDelay {
    pub(crate) fn new() -> Self {
        Self { line: [[0.0; 2]; 64], at: 0, delay: [0.0; 2], ready: false }
    }

    pub(crate) fn process(&mut self, buf: &mut [[f64; 2]], sr: f64, pan_from: f64, pan_to: f64) {
        let wanted = |pan: f64| {
            let most = 0.00055 * sr * pan.clamp(-1.0, 1.0);
            [most.max(0.0), (-most).max(0.0)]
        };
        if !self.ready { (self.delay, self.ready) = (wanted(pan_from), true); }
        let target = wanted(pan_to);
        let ease = 1.0 - (-1.0 / (0.05 * sr)).exp();
        for frame in buf {
            self.line[self.at] = *frame;
            for ear in 0..2 {
                self.delay[ear] += (target[ear] - self.delay[ear]) * ease;
                let whole = self.delay[ear] as usize;
                let read = |back: usize| self.line[(self.at + 64 - back) % 64][ear];
                frame[ear] = read(whole) + (read(whole + 1) - read(whole)) * (self.delay[ear] - whole as f64);
            }
            self.at = (self.at + 1) % 64;
        }
    }
}

/// Cama contínua de ruído: duas fontes independentes, um pouco misturadas para não soar dentro
/// da cabeça, com o volume respirando devagar. Cada amostra depende só do instante, então a
/// prévia, a exportação e a volta do loop dão o mesmo som.
pub(crate) struct AcousticBedSource {
    pub(crate) kind: BedKind,
    seed: u64,
    next: Option<u64>,
    pink: [[f64; 7]; 2],
    brown: [f64; 2],
    filters: [Biquad; 2],
}

impl AcousticBedSource {
    const WARM_UP: u64 = 16_384;

    pub(crate) fn new(sr: f64, kind: BedKind, seed: u64) -> Self {
        Self {
            kind, seed, next: None, pink: [[0.0; 7]; 2], brown: [0.0; 2],
            filters: match kind {
                BedKind::Pink | BedKind::Brown => [Biquad::highpass(sr, 25.0, 0.707), Biquad::identity()],
                BedKind::WarmSub => [Biquad::highpass(sr, 40.0, 0.707), Biquad::lowpass(sr, 300.0, 0.707)],
            },
        }
    }

    /// Ruído branco (-1..1) do quadro `frame`, sem guardar estado.
    fn white(&self, frame: u64, side: u64) -> f64 {
        let mut z = (frame * 2 + side).wrapping_add(self.seed.rotate_left(17)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as f64 / (u64::MAX as f64 * 0.5) - 1.0
    }

    #[inline]
    fn sample(&mut self, frame: u64, sr: f64) -> (f64, f64) {
        let raw: [f64; 2] = std::array::from_fn(|side| {
            let x = self.white(frame, side as u64);
            if self.kind == BedKind::Pink {
                // Filtro de Paul Kellet: -3 dB por oitava, com erro de décimos de dB.
                let b = &mut self.pink[side];
                b[0] = 0.99886 * b[0] + x * 0.0555179;
                b[1] = 0.99332 * b[1] + x * 0.0750759;
                b[2] = 0.96900 * b[2] + x * 0.1538520;
                b[3] = 0.86650 * b[3] + x * 0.3104856;
                b[4] = 0.55000 * b[4] + x * 0.5329522;
                b[5] = -0.7616 * b[5] - x * 0.0168980;
                let out = b[..6].iter().sum::<f64>() + b[6] + x * 0.5362;
                b[6] = x * 0.115926;
                out
            } else {
                let a = (-2.0 * PI * 8.0 / sr).exp();
                self.brown[side] = a * self.brown[side] + (1.0 - a) * x;
                self.brown[side]
            }
        });
        let (l, r) = self.filters.iter_mut().fold((raw[0], raw[1]), |(l, r), filter| filter.process_stereo(l, r));
        (l + 0.2 * r, r + 0.2 * l)
    }

    /// Soma a cama em `buf`. `level_lufs` é o volume final dela.
    pub(crate) fn add(&mut self, buf: &mut [[f64; 2]], sr: f64, start_sec: f64, level_lufs: f64) {
        let start = (start_sec * sr).round().max(0.0) as u64;
        let mut frame = match self.next {
            Some(next) if next.abs_diff(start) as f64 <= 0.05 * sr => next,
            _ => {
                (self.pink, self.brown) = ([[0.0; 7]; 2], [0.0; 2]);
                self.filters.iter_mut().for_each(Biquad::reset);
                for frame in start.saturating_sub(Self::WARM_UP)..start { self.sample(frame, sr); }
                start
            }
        };
        // LUFS de cada ruído com ganho 1, medido com `evaluate_qa`.
        let gain = util::db_to_lin(level_lufs - match self.kind {
            BedKind::Pink => 7.7,
            BedKind::Brown => -45.2,
            BedKind::WarmSub => -47.1,
        });
        for part in buf.chunks_mut(256) {
            // Até ±1,5 dB em ciclos longos que nunca coincidem, um pouco diferentes em cada ouvido.
            let t = frame as f64 / sr;
            let wave = |period: f64, phase: f64| (2.0 * PI * t / period + phase).sin();
            let breath = 0.9 * wave(47.0, 0.0) + 0.4 * wave(113.0, 1.3);
            let gains = [breath + 0.2 * wave(31.0, 0.0), breath - 0.2 * wave(31.0, 0.0)].map(|db| gain * util::db_to_lin(db));
            for out in part {
                let (l, r) = self.sample(frame, sr);
                out[0] += l * gains[0];
                out[1] += r * gains[1];
                frame += 1;
            }
        }
        self.next = Some(frame);
    }
}

/// Camada binaural opcional: um tom em cada ouvido, com `beat_hz` de diferença, só na indução
/// ao sono. Entra em 60 s, sai em 180 s e vale exatamente zero depois de `duration_min`.
pub(crate) struct BinauralSleepLayer;

impl BinauralSleepLayer {
    fn envelope(t: f64, end: f64) -> f64 {
        let (rise, fall) = (60.0f64.min(end / 4.0), 180.0f64.min(end / 2.0));
        let u = (t / rise).min((end - t) / fall).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    }

    pub(crate) fn add(buf: &mut [[f64; 2]], sr: f64, start_sec: f64, total_sec: f64, target_lufs: f64, sleep: &BinauralSleep) {
        let end = (sleep.duration_min * 60.0).min(total_sec);
        if !sleep.enabled || start_sec >= end { return; }
        let gain = util::db_to_lin(target_lufs + sleep.level_db);
        let tones = [sleep.carrier_hz - sleep.beat_hz * 0.5, sleep.carrier_hz + sleep.beat_hz * 0.5];
        let start = (start_sec * sr).round();
        for (i, out) in buf.iter_mut().enumerate() {
            let t = (start + i as f64) / sr;
            let level = gain * Self::envelope(t, end);
            for (sample, hz) in out.iter_mut().zip(tones) {
                *sample += level * (2.0 * PI * (hz * t).fract()).sin();
            }
        }
    }
}

/// Calor analógico: só os graves e médios-graves (< 600 Hz) passam por um saturador suave e
/// assimétrico, que cria a 2ª harmônica. Os agudos da chuva seguem intactos.
struct AnalogWarmth {
    mix: f64,
    drive: f64,
    low: Biquad,
    smooth: Biquad,
    no_dc: Biquad,
}

impl AnalogWarmth {
    /// Desvio que torna a curva assimétrica.
    const BIAS: f64 = 0.4;

    fn new(sr: f64, mix: f64) -> Self {
        Self {
            mix, drive: 0.6 + 2.4 * mix,
            low: Biquad::lowpass(sr, 600.0, 0.707),
            smooth: Biquad::lowpass(sr, 1800.0, 0.707),
            no_dc: Biquad::highpass(sr, 15.0, 0.707),
        }
    }

    #[inline]
    fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let rest = Self::BIAS.tanh();
        // Só a diferença criada pela saturação é somada: sem sinal grave, nada muda.
        let added = |x: f64| ((self.drive * x + Self::BIAS).tanh() - rest) / (self.drive * (1.0 - rest * rest)) - x;
        let (low_l, low_r) = self.low.process_stereo(l, r);
        let (dl, dr) = (added(low_l), added(low_r));
        let (dl, dr) = self.smooth.process_stereo(dl, dr);
        let (dl, dr) = self.no_dc.process_stereo(dl, dr);
        (l + dl * self.mix, r + dr * self.mix)
    }

    fn reset(&mut self) {
        for filter in [&mut self.low, &mut self.smooth, &mut self.no_dc] { filter.reset(); }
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
        let mut thunder = None;
        let mut sleep_safe = None;
        let mut scene = None;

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
                let acts = c.scene_automation.as_ref().filter(|points| !points.is_empty());
                if let Some(points) = acts {
                    let curve = |value: fn(&crate::edl::ScenePoint) -> f64| points.iter().map(|p| (p.time_sec, value(p))).collect();
                    scene = Some(SceneMotion {
                        occlusion: curve(|p| p.occlusion_pct),
                        width: if c.stereo_enabled != Some(false) { curve(|p| p.width) } else { Vec::new() },
                        base_pct: occ_on.then(|| c.window_occlusion_pct.unwrap_or(0.0)),
                        quantum: None, window: [Biquad::identity(), Biquad::identity()], width_now: 1.0,
                    });
                } else if occ_on {
                    if let Some(occ) = c.window_occlusion_pct {
                        if occ > 0.5 {
                            let t = (occ / 100.0).clamp(0.0, 1.0);
                            let occ_lpf = window_cut(t);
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

                sleep_safe = (c.sleep_safe_thunder == Some(true)).then(|| SleepSafeShaper::new(sr));
                let distance_tone = c.thunder_distance_tone == Some(true) && c.spatial_enabled != Some(false);

                let reverb_on = c.reverb_enabled != Some(false);
                if reverb_on {
                    let r_mix = c.reverb_mix.unwrap_or(0.0).clamp(0.0, 1.0);
                    if r_mix > 0.002 || distance_tone {
                        let r_room = c.reverb_room_size.unwrap_or(0.55).clamp(0.0, 1.0);
                        let r_damp = c.reverb_damping.unwrap_or(0.50).clamp(0.0, 1.0);
                        let pre_delay_ms = c.reverb_pre_delay_ms.unwrap_or(18.0).clamp(0.0, 60.0);
                        reverb = Some(StereoReverb::new(sr, r_mix, r_room, r_damp, if distance_tone { 60.0 } else { pre_delay_ms }));
                        if let Some(name) = &c.ir_preset {
                            match crate::convolution::preset_kernel(name, sr) {
                                Ok(kernel) => reverb = reverb.map(|rev| rev.with_ir(kernel)),
                                Err(error) => eprintln!("Reverb natural no lugar de \"{name}\": {error:#}"),
                            }
                        }
                    }
                }
                if distance_tone {
                    thunder = Some(ThunderTone {
                        dist: c.distance_automation.iter().flatten().map(|p| (p.time_sec, p.distance)).collect(),
                        offset: c.distance_offset.unwrap_or(0.0),
                        last: None, air: Biquad::identity(), warmth: Biquad::identity(),
                        base_mix: c.reverb_mix.unwrap_or(0.0).clamp(0.0, 1.0),
                        // O buffer tem 60 ms e a leitura interpolada usa a amostra vizinha.
                        base_delay_ms: c.reverb_pre_delay_ms.unwrap_or(18.0).clamp(0.0, 58.0),
                        target: (0.0, 0.0),
                    });
                }

                if c.spatial_enabled != Some(false) {
                    spatial = SpatialMotion::new(
                        c.pan_automation.as_ref(),
                        c.distance_automation.as_ref(),
                        c.distance_offset.unwrap_or(0.0),
                    );
                    if let Some(points) = acts.filter(|points| points.iter().any(|p| p.distance != 0.0)) {
                        let motion = spatial.get_or_insert(SpatialMotion {
                            pan: Vec::new(), dist: Vec::new(), distance_offset: 0.0, scene: Vec::new(), lp_state: [0.0; 2] });
                        motion.scene = points.iter().map(|p| (p.time_sec, p.distance)).collect();
                    }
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
            warmth: (tape_warmth_pct > 0.5).then(|| AnalogWarmth::new(sr, tape_warmth_pct / 100.0)),
            autopan_hz,
            autopan_depth,
            reverb,
            spatial,
            drift,
            thunder,
            sleep_safe,
            scene,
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
        if let Some(warmth) = &mut self.warmth { warmth.reset(); }
        if let Some(ref mut dc) = self.de_clicker {
            dc.reset();
        }
        if let Some(ref mut rev) = self.reverb {
            rev.reset();
        }
        if let Some(ref mut sp) = self.spatial {
            sp.reset();
        }
        if let Some(th) = &mut self.thunder { th.reset(); }
        if let Some(shaper) = &mut self.sleep_safe { shaper.reset(); }
        if let Some(scene) = &mut self.scene {
            for filter in &mut scene.window { filter.reset(); }
            scene.quantum = None;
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
        let use_width = (self.stereo_width - 1.0).abs() > 0.01 || self.scene.is_some();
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

            let mut width = self.stereo_width;
            if let Some(scene) = &mut self.scene {
                scene.update(absolute_start + idx as u64, sr);
                width *= scene.width_now;
                if scene.base_pct.is_some() {
                    (l, r) = scene.window.iter_mut().fold((l, r), |(l, r), filter| filter.process_stereo(l, r));
                }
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

            if let Some(warmth) = &mut self.warmth {
                (l, r) = warmth.process(l, r);
            }

            if use_width {
                let mid = 0.5 * (l + r);
                let side = 0.5 * (l - r) * width;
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

            if let Some(shaper) = &mut self.sleep_safe {
                (l, r) = shaper.process(l, r);
            }

            if let Some(th) = &mut self.thunder {
                if idx % 256 == 0 { th.update(start_time_sec + idx as f64 / sr, sr, &mut self.reverb); }
                if let Some(rev) = &mut self.reverb { th.glide(rev); }
            }

            if let Some(ref mut rev) = self.reverb {
                let (nl, nr) = rev.process_stereo(l, r);
                l = nl;
                r = nr;
            }

            if let Some(th) = &mut self.thunder {
                (l, r) = th.air.process_stereo(l, r);
                (l, r) = th.warmth.process_stereo(l, r);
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
    /// Mínimo da janela já com a recuperação aplicada, antes da média que forma a rampa.
    envelope: f64,
    gr_activity: f64,
    in_hist: [[f64; 2]; 8],
    delay_buf: Vec<[f64; 2]>,
    req_buf: Vec<f64>,
    idx: usize,
    /// Ganhos exigidos na janela, só os que ainda podem ser o mínimo: (instante, ganho), em
    /// ordem crescente de ganho. O primeiro é sempre o menor.
    minima: VecDeque<(usize, f64)>,
    now: usize,
    ramp_buf: Vec<f64>,
    ramp_idx: usize,
    ramp_sum: f64,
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
            envelope: 1.0,
            gr_activity: 0.0,
            in_hist: [[0.0, 0.0]; 8],
            delay_buf: vec![[0.0, 0.0]; delay_len],
            req_buf: vec![1.0; delay_len],
            idx: 0,
            minima: VecDeque::with_capacity(delay_len + 2),
            now: 0,
            ramp_buf: vec![1.0; delay_len + 1],
            ramp_idx: 0,
            ramp_sum: (delay_len + 1) as f64,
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

    /// Atraso, em quadros, entre a entrada e a saída.
    pub fn latency(&self) -> usize {
        self.delay_buf.len() + 4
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
        // Recuperação adaptativa de 35 a 95 ms para que picos breves não abaixem a cama por vários blocos.
        let release_sec = 0.035 + 0.060 * (self.gr_activity * 4.0).clamp(0.0, 1.0);
        let rel_coeff = (-1.0 / (release_sec * self.sr)).exp();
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

            // Menor ganho exigido desde o quadro que sai agora até o que acabou de entrar.
            while self.minima.back().is_some_and(|&(_, gain)| gain >= req_g) {
                self.minima.pop_back();
            }
            self.minima.push_back((self.now, req_g));
            if self.minima.front().is_some_and(|&(at, _)| at + len < self.now) {
                self.minima.pop_front();
            }
            self.now += 1;
            let held = self.minima.front().map_or(1.0, |&(_, gain)| gain);
            self.envelope = held.min(rel_coeff * self.envelope + (1.0 - rel_coeff) * held);

            // A média dos últimos `len + 1` valores vira uma rampa sem degrau. Quando o pico sai do
            // atraso, todos eles já respeitam o ganho que ele exige.
            self.ramp_sum += self.envelope - self.ramp_buf[self.ramp_idx];
            self.ramp_buf[self.ramp_idx] = self.envelope;
            self.ramp_idx += 1;
            if self.ramp_idx > len {
                self.ramp_idx = 0;
                // Refeita a cada volta para o arredondamento não se acumular por horas.
                self.ramp_sum = self.ramp_buf.iter().sum();
            }
            let ramp = self.ramp_sum / (len + 1) as f64;
            debug_assert!(ramp <= req_cur + 1e-9, "a rampa passou do ganho exigido: {ramp} > {req_cur}");
            let gain = ramp.min(req_cur);

            let gr = (1.0 - gain).max(0.0);
            self.gr_activity = act_coeff * self.gr_activity + (1.0 - act_coeff) * gr;

            s[0] = (delayed[0] * gain).clamp(-self.ceil, self.ceil);
            s[1] = (delayed[1] * gain).clamp(-self.ceil, self.ceil);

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

/// Respiração orgânica de uma faixa, em dB (nunca passa de ±1,5): dois ciclos lentos, de 6 a 11 e
/// de 11 a 18 min, com fase própria de cada faixa e projeto. Função pura do tempo: prévia == render.
/// A timeline desenha a mesma conta em `ui/src/components/timeline/meander.ts`.
pub fn meander_db(project_id: &str, track_id: &str, time_sec: f64) -> f64 {
    let hash = project_id.bytes().chain([b':']).chain(track_id.bytes())
        .fold(2166136261u32, |h, byte| (h ^ byte as u32).wrapping_mul(16777619));
    let (a, b) = ((hash & 0xffff) as f64 / 65536.0, (hash >> 16) as f64 / 65536.0);
    0.9 * (2.0 * PI * (time_sec / (360.0 + 300.0 * a) + b)).sin()
        + 0.6 * (2.0 * PI * (time_sec / (660.0 + 420.0 * b) + a)).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RMS de `buf` depois de um filtro.
    fn band_rms(buf: &[[f64; 2]], mut filters: Vec<Biquad>) -> f64 {
        let sum: f64 = buf.iter().map(|s| {
            let x = filters.iter_mut().fold(s[0], |x, f| f.process_stereo(x, x).0);
            x * x
        }).sum();
        (sum / buf.len() as f64).sqrt()
    }

    #[test]
    fn fdn_decays_smoothly_without_metallic_peaks_and_stays_finite() {
        let sr = 48000.0;
        for room in [0.0, 0.42, 0.76, 1.0] {
            let mut rev = StereoReverb::new(sr, 1.0, room, 0.5, 0.0);
            let ir: Vec<f64> = (0..96000).map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                rev.process_stereo(x, x).0 - x
            }).collect();
            // Decaimento: cada janela de 50 ms fica abaixo da anterior.
            let levels: Vec<f64> = ir[2400..24000].chunks(2400)
                .map(|w| 10.0 * (w.iter().map(|x| x * x).sum::<f64>() / 2400.0).log10()).collect();
            assert!(levels.windows(2).all(|w| w[1] < w[0] + 0.5), "{levels:?}");
            // Densidade: a cauda se comporta como ruído (1,0), não como ecos separados (o antigo dava 0,49).
            let tail = &ir[9600 - 480..9600 + 480];
            let sigma = (tail.iter().map(|x| x * x).sum::<f64>() / 960.0).sqrt();
            let density = tail.iter().filter(|x| x.abs() > sigma).count() as f64 / 960.0 / 0.3173;
            assert!(density > 0.8, "sala {room}: densidade {density:.2}");
            // Ressonância: maior pico do espectro da cauda contra a vizinhança (o antigo chegava a 14 dB;
            // ruído puro dá uns 10 dB).
            let slope = levels[0] - levels[8];
            let spectrum: Vec<f64> = (0..1500usize).map(|k| {
                let c = 2.0 * (2.0 * PI * (200.0 + k as f64 * 2.0) / sr).cos();
                let (mut s1, mut s2) = (0.0, 0.0);
                for (i, x) in ir[9600..33600].iter().enumerate() {
                    let window = 0.5 - 0.5 * (2.0 * PI * i as f64 / 24000.0).cos();
                    let s0 = x * window * 10f64.powf(slope / 20.0 * i as f64 / 19200.0) + c * s1 - s2;
                    (s2, s1) = (s1, s0);
                }
                s1 * s1 + s2 * s2 - c * s1 * s2
            }).collect();
            let peak = (0..1500usize).map(|k| {
                let near = &spectrum[k.saturating_sub(75)..(k + 75).min(1500)];
                10.0 * (spectrum[k] * near.len() as f64 / near.iter().sum::<f64>()).log10()
            }).fold(0.0, f64::max);
            assert!(peak < 11.3, "sala {room}: pico de {peak:.1} dB");
        }
        // 1 milhão de amostras de ruído forte na maior sala, com e sem amortecimento.
        let mut rng = ChaCha8Rng::seed_from_u64(9);
        for damping in [0.0, 1.0] {
            let mut rev = StereoReverb::new(sr, 1.0, 1.0, damping, 18.0);
            let mut peak = 0.0f64;
            for _ in 0..1_000_000 {
                let (l, r) = rev.process_stereo(rng.gen_range(-1.0..1.0), rng.gen_range(-1.0..1.0));
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(peak < 6.0, "pico {peak}");
            for _ in 0..1_000_000 { rev.process_stereo(0.0, 0.0); }
            let (l, r) = rev.process_stereo(0.0, 0.0);
            assert!(l.abs() < 1e-6 && r.abs() < 1e-6, "a cauda não morre: {l} {r}");
        }
    }

    #[test]
    fn convolution_is_exact_and_has_no_seam_between_two_second_blocks() {
        let sr = 48000.0;
        let name = "sala_janela_vidro";
        let ir = crate::convolution::synthetic_ir(name, sr).unwrap();
        let norm = (ir.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>() * 0.5).sqrt();
        let chain = DspChain { ir_preset: Some(name.into()), reverb_mix: Some(0.5), reverb_pre_delay_ms: Some(18.0), ..Default::default() };
        // Impulsos diferentes em cada ouvido, um deles colado na emenda dos 2 segundos.
        let hits = [(100usize, 0.8, 0.2), (95_990, -0.5, 0.6), (96_000, 0.3, 0.3), (150_001, 0.1, -0.9)];
        let mut input = vec![[0.0f64; 2]; 48000 * 5];
        for (at, l, r) in hits { input[at] = [l, r]; }
        let mut expected = input.clone();
        for (at, l, r) in hits {
            for (i, [a, b]) in ir.iter().enumerate() {
                if let Some(out) = expected.get_mut(at + 864 + i) {
                    out[0] += l * *a as f64 / norm * IR_LEVEL * 0.5;
                    out[1] += r * *b as f64 / norm * IR_LEVEL * 0.5;
                }
            }
        }
        for block in [96_000, 48_000 * 5, 1_237] {
            let mut out = input.clone();
            let mut p = TrackProcessor::from_chain(sr, Some(&chain));
            for (n, part) in out.chunks_mut(block).enumerate() { p.process_buffer_at(part, sr, (n * block) as f64 / sr); }
            let error = out.iter().zip(&expected).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0, f64::max);
            assert!(error < 1e-5, "blocos de {block}: erro {error}");
        }
        // Os espaços prontos soam tão altos quanto o reverb natural, e um nome que não existe volta para ele.
        let mut rng = ChaCha8Rng::seed_from_u64(4);
        let mut low = 0.0;
        let noise: Vec<[f64; 2]> = (0..48000 * 5).map(|_| { low += (rng.gen_range(-1.0..1.0) - low) * 0.12; [low, low] }).collect();
        let wet = |ir_preset: Option<String>| {
            let chain = DspChain { ir_preset, reverb_mix: Some(1.0), ..Default::default() };
            let mut out = noise.clone();
            TrackProcessor::from_chain(sr, Some(&chain)).process_buffer(&mut out, sr);
            (out[96_000..].iter().zip(&noise[96_000..]).map(|(a, b)| (a[0] - b[0]).powi(2)).sum::<f64>()).sqrt()
        };
        let natural = wet(None);
        for (id, _) in crate::convolution::IR_PRESETS {
            let gap = util::lin_to_db(wet(Some(id.into())) / natural);
            println!("{id}: {gap:+.1} dB");
            assert!(gap.abs() < 3.0, "{id}: {gap:.1} dB do reverb natural");
        }
        assert_eq!(wet(Some("nao_existe".into())), natural);
    }

    #[test]
    fn acts_close_the_window_and_open_the_stereo_without_clicks() {
        use crate::edl::ScenePoint;
        let sr = 48000.0;
        let point = |time_sec, occlusion_pct, width, distance| ScenePoint { time_sec, occlusion_pct, width, distance };
        let chain = DspChain {
            window_occlusion_pct: Some(10.0),
            scene_automation: Some(vec![point(0.0, 0.0, 1.0, 0.0), point(2.0, 0.0, 1.0, 0.0), point(4.0, 90.0, 0.5, 0.0), point(6.0, 90.0, 0.5, 0.0)]),
            ..Default::default()
        };
        let mut rng = ChaCha8Rng::seed_from_u64(2);
        let input: Vec<[f64; 2]> = (0..48000 * 6).map(|_| [rng.gen_range(-0.1..0.1), rng.gen_range(-0.1..0.1)]).collect();
        let mut out = input.clone();
        TrackProcessor::from_chain(sr, Some(&chain)).process_buffer_at(&mut out, sr, 0.0);
        let high = |buf: &[[f64; 2]]| band_rms(buf, vec![Biquad::highpass(sr, 8000.0, 0.707)]);
        assert!(high(&out[200_000..280_000]) < 0.4 * high(&out[9_000..90_000]));
        let side = |buf: &[[f64; 2]]| {
            let part = |sign: f64| buf.iter().map(|s| (s[0] + sign * s[1]).powi(2)).sum::<f64>();
            (part(-1.0) / part(1.0)).sqrt()
        };
        assert!((side(&out[200_000..280_000]) - 0.5).abs() < 0.05 && (side(&out[9_000..90_000]) - 1.0).abs() < 0.05);
        // Blocos de outro tamanho dão o mesmo som, e um tom puro atravessa a mudança sem estalo.
        let mut parts = input;
        let mut p = TrackProcessor::from_chain(sr, Some(&chain));
        let mut at = 0;
        for part in parts.chunks_mut(7_001) { p.process_buffer_at(part, sr, at as f64 / sr); at += part.len(); }
        assert!(out.iter().zip(&parts).all(|(a, b)| (a[0] - b[0]).abs() < 1e-9));
        let mut tone: Vec<[f64; 2]> = (0..48000 * 6).map(|i| [0.2 * (2.0 * PI * 200.0 * i as f64 / sr).sin(); 2]).collect();
        // Uma passagem de ato dura até 10 minutos; aqui, o meio dela.
        let slow = DspChain { scene_automation: Some(vec![point(0.0, 0.0, 1.0, 0.0), point(600.0, 30.0, 0.9, 0.2)]), ..Default::default() };
        TrackProcessor::from_chain(sr, Some(&slow)).process_buffer_at(&mut tone, sr, 297.0);
        let bend = tone.windows(3).map(|w| (w[2][0] - 2.0 * w[1][0] + w[0][0]).abs()).skip(4800).fold(0.0, f64::max);
        assert!(bend < 0.2 * (2.0 * PI * 200.0 / sr).powi(2) * 1.3, "estalo: {bend}");
    }

    #[test]
    fn sleep_safe_thunder_rounds_the_crack_and_keeps_the_rumble() {
        let sr = 48000.0;
        let mut rng = ChaCha8Rng::seed_from_u64(8);
        // Ronco de 45, 70 e 120 Hz com três estalos secos de ruído.
        let dry: Vec<[f64; 2]> = (0..48000 * 6).map(|i| {
            let t = i as f64 / sr;
            let rumble: f64 = [45.0, 70.0, 120.0].iter().map(|f| 0.08 * (2.0 * PI * f * t).sin()).sum();
            let since = (t - 1.0).rem_euclid(1.8);
            let crack = if t >= 1.0 { rng.gen_range(-0.6..0.6) * (-since / 0.02).exp() } else { 0.0 };
            [rumble + crack, rumble + crack]
        }).collect();
        let mut wet = dry.clone();
        let chain = DspChain { sleep_safe_thunder: Some(true), ..Default::default() };
        TrackProcessor::from_chain(sr, Some(&chain)).process_buffer(&mut wet, sr);
        let crest = |buf: &[[f64; 2]]| {
            let mut hp = [Biquad::highpass(sr, 1500.0, 0.707), Biquad::highpass(sr, 1500.0, 0.707)];
            util::lin_to_db(buf.iter().map(|s| hp.iter_mut().fold(s[0], |x, f| f.process_stereo(x, x).0).abs()).fold(0.0, f64::max))
        };
        let drop = crest(&dry) - crest(&wet);
        assert!(drop >= 4.0, "crista só caiu {drop:.2} dB");
        let low = || vec![Biquad::highpass(sr, 40.0, 0.707), Biquad::lowpass(sr, 150.0, 0.707), Biquad::lowpass(sr, 150.0, 0.707)];
        let change = util::lin_to_db(band_rms(&wet, low()) / band_rms(&dry, low()));
        assert!(change.abs() < 0.3, "graves mudaram {change:.2} dB");
        println!("crista -{drop:.2} dB, graves {change:+.3} dB");
    }

    #[test]
    fn thunder_tone_follows_the_distance() {
        for (d, air, warm, wet, delay) in [
            (0.15, 18000.0..=18000.0, 0.0..=0.0, 0.0..=0.0, 26.0..=26.0),
            (0.30, 800.0..=1800.1, 1.49..=1.5, 0.0..=0.0, 26.0..=26.0),
            (0.54, 800.0..=1800.0, 1.49..=1.5, 0.0..=0.12, 26.0..=30.0),
            (0.55, 350.0..=750.0, 1.49..=1.5, 0.119..=0.2, 30.0..=55.0),
            (1.00, 349.9..=750.0, 0.0..=0.0, 0.199..=0.201, 54.9..=55.1),
        ] {
            let got = thunder_tone_at(d, 26.0);
            assert!(air.contains(&got.0) && warm.contains(&got.1) && wet.contains(&got.2) && delay.contains(&got.3), "{d}: {got:?}");
        }
        // Dois trovões com distâncias bem diferentes: o de longe perde os agudos e nada estala na troca.
        let sr = 48000.0;
        let chain = DspChain {
            thunder_distance_tone: Some(true), reverb_mix: Some(0.2), reverb_pre_delay_ms: Some(26.0),
            distance_automation: Some([(0.0, 0.15), (2.0, 0.15), (2.05, 0.75), (4.0, 0.75)]
                .map(|(time_sec, distance)| DistancePoint { time_sec, distance }).to_vec()),
            ..Default::default()
        };
        let input: Vec<[f64; 2]> = (0..48000 * 4).map(|i| {
            let t = i as f64 / sr;
            let x = 0.1 * (2.0 * PI * 80.0 * t).sin() + 0.1 * (2.0 * PI * 3000.0 * t).sin();
            [x, x]
        }).collect();
        let mut whole = input.clone();
        TrackProcessor::from_chain(sr, Some(&chain)).process_buffer_at(&mut whole, sr, 0.0);
        let high = |r: std::ops::Range<usize>| band_rms(&whole[r], vec![Biquad::highpass(sr, 1500.0, 0.707)]);
        assert!(util::lin_to_db(high(48000..90000) / high(150000..190000)) > 20.0);
        let step = whole.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f64::max);
        assert!(step < 0.08, "degrau de {step}");
        // Blocos de outro tamanho dão o mesmo resultado (blocos múltiplos de 256).
        let mut parts = input;
        let mut p = TrackProcessor::from_chain(sr, Some(&chain));
        for (n, part) in parts.chunks_mut(2560).enumerate() { p.process_buffer_at(part, sr, n as f64 * 2560.0 / sr); }
        assert!(whole.iter().zip(&parts).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6));
    }

    #[test]
    fn tabled_lanczos_matches_the_exact_one() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let buf: Vec<[f32; 2]> = (0..4000).map(|i| {
            let x = (i as f32 * 0.9).sin() * 0.4 + rng.gen_range(-0.1..0.1);
            [x, -x]
        }).collect();
        for _ in 0..20000 {
            let pos = rng.gen_range(0.0..3999.0);
            let (a, b) = (sample_lanczos_stereo(&buf, pos), sample_lanczos_table(&buf, pos));
            assert!((a[0] - b[0]).abs() < 2e-3 && (a[1] - b[1]).abs() < 2e-3, "{pos}: {a:?} {b:?}");
        }
    }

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

    /// Nível da frequência `hz` em `x` (Goertzel, em dB).
    fn tone_db(x: &[f64], hz: f64, sr: f64) -> f64 {
        let c = 2.0 * (2.0 * PI * hz / sr).cos();
        let (mut s1, mut s2) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let window = 0.5 - 0.5 * (2.0 * PI * i as f64 / x.len() as f64).cos();
            (s2, s1) = (s1, v * window + c * s1 - s2);
        }
        10.0 * ((s1 * s1 + s2 * s2 - c * s1 * s2).max(1e-30) * 16.0 / (x.len() as f64).powi(2)).log10()
    }

    #[test]
    fn warmth_adds_the_second_harmonic_and_leaves_the_highs_alone() {
        let sr = 48000.0;
        let chain = DspChain { tape_warmth_pct: Some(75.0), ..Default::default() };
        let run = |x: Vec<f64>| -> Vec<f64> {
            let mut buf: Vec<[f64; 2]> = x.into_iter().map(|v| [v, -v]).collect();
            TrackProcessor::from_chain(sr, Some(&chain)).process_buffer(&mut buf, sr);
            assert!(buf.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.0));
            buf[48_000..].iter().map(|v| v[0]).collect()
        };
        let sine = |hz: f64, level: f64| (0..96_000).map(|i| level * (2.0 * PI * hz * i as f64 / sr).sin()).collect::<Vec<_>>();
        let low = run(sine(150.0, 0.5));
        let (first, second, third) = (tone_db(&low, 150.0, sr), tone_db(&low, 300.0, sr), tone_db(&low, 450.0, sr));
        assert!((-30.0..-12.0).contains(&(second - first)) && second > third, "{first:.1} {second:.1} {third:.1}");
        assert!(low.iter().sum::<f64>().abs() / 48_000.0 < 1e-3, "sobrou corrente contínua");
        // Agudo sozinho: mesmo nível e nenhuma harmônica.
        let high = run(sine(6000.0, 0.5));
        let dry = sine(6000.0, 0.5);
        assert!((tone_db(&high, 6000.0, sr) - tone_db(&dry[48_000..], 6000.0, sr)).abs() < 0.05);
        assert!(tone_db(&high, 12_000.0, sr) < -80.0);
    }

    /// Inclinação média do espectro, em dB por oitava, de `from` até `from * 2^octaves`.
    fn slope(kind: BedKind, from: f64, octaves: i32) -> Vec<f64> {
        let sr = 48000.0;
        let mut buf = vec![[0.0; 2]; 48000 * 40];
        AcousticBedSource::new(sr, kind, 7).add(&mut buf, sr, 100.0, -20.0);
        let levels: Vec<f64> = (0..=octaves).map(|o| {
            // Densidade: banda de uma oitava dividida pela própria largura.
            let hz = from * 2f64.powi(o);
            let filters = vec![Biquad::bandpass(sr, hz, 4.0), Biquad::bandpass(sr, hz, 4.0)];
            util::lin_to_db(band_rms(&buf, filters)) - 10.0 * hz.log10()
        }).collect();
        levels.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn acoustic_bed_has_the_right_colour_level_and_width() {
        let pink = slope(BedKind::Pink, 62.5, 7);
        let brown = slope(BedKind::Brown, 62.5, 7);
        println!("rosa {pink:.2?} marrom {brown:.2?}");
        assert!(pink.iter().all(|db| (db + 3.0).abs() < 1.5));
        assert!(brown.iter().all(|db| (db + 6.0).abs() < 1.5));
        let warm = slope(BedKind::WarmSub, 600.0, 2);
        assert!(warm.iter().all(|db| *db < -14.0), "Warm Sub passa de 300 Hz: {warm:?}");
        let sr = 48000.0;
        let mut loud = Vec::new();
        for kind in [BedKind::Pink, BedKind::Brown, BedKind::WarmSub] {
            let mut whole = vec![[0.0; 2]; 48000 * 120];
            AcousticBedSource::new(sr, kind, 7).add(&mut whole, sr, 30.0, -40.0);
            let float: Vec<[f32; 2]> = whole.iter().map(|s| s.map(|v| v as f32 * 10.0)).collect();
            let qa = evaluate_qa(&float, 48000, -1.0);
            println!("{kind:?}: {:.1} LUFS, correlação {:.2}", qa.integrated_lufs - 20.0, qa.phase_correlation);
            loud.push(qa.integrated_lufs);
            assert!((0.2..0.6).contains(&qa.phase_correlation));
            // Pular para o meio dá o mesmo som de quem veio tocando desde antes.
            let mut jump = vec![[0.0; 2]; 48000];
            AcousticBedSource::new(sr, kind, 7).add(&mut jump, sr, 60.0, -40.0);
            let error = jump.iter().zip(&whole[48000 * 30..]).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f64::max);
            assert!(error < 1e-4, "{kind:?}: {error}");
        }
        assert!(loud.iter().all(|lufs| (lufs + 20.0).abs() < 0.7), "{loud:?}");
    }

    #[test]
    fn binaural_sleep_fades_to_exact_silence() {
        let sr = 48000.0;
        let sleep = BinauralSleep { enabled: true, ..Default::default() };
        let at = |start: f64, sleep: &BinauralSleep, total: f64| {
            let mut buf = vec![[0.0; 2]; 48000 * 4];
            BinauralSleepLayer::add(&mut buf, sr, start, total, -19.0, sleep);
            buf
        };
        let peak = |buf: &[[f64; 2]]| buf.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
        let full = at(600.0, &sleep, 36000.0);
        assert!((util::lin_to_db(peak(&full)) + 49.0).abs() < 0.1);
        let ear = |side: usize| full.iter().map(|s| s[side]).collect::<Vec<_>>();
        for (side, hz) in [(0, 135.1), (1, 137.1)] {
            assert!(tone_db(&ear(side), hz, sr) > tone_db(&ear(side), 272.2 - hz, sr) + 20.0);
        }
        assert!(peak(&at(0.0, &sleep, 36000.0)[..48]) < 1e-6);
        assert!(peak(&at(2300.0, &sleep, 36000.0)) < 0.6 * peak(&full));
        // O bloco cruza os 40 minutos: depois deles é zero exato, sem degrau.
        let edge = at(2398.0, &sleep, 36000.0);
        assert!(edge[96_000..].iter().flatten().all(|v| *v == 0.0) && peak(&edge[..96_000]) < 1e-5);
        assert!(at(2400.0, &sleep, 36000.0).iter().flatten().all(|v| *v == 0.0));
        // Vídeo mais curto: termina com ele. Desligada: nada.
        assert!(peak(&at(596.0, &sleep, 600.0)[47_990 * 4..]) < 1e-9);
        assert!(at(600.0, &BinauralSleep { enabled: false, ..sleep }, 36000.0).iter().flatten().all(|v| *v == 0.0));
    }

    #[test]
    fn headphone_mode_keeps_mono_safe_and_the_bass_whole() {
        let sr = 48000.0;
        // Chuva larga no centro (fontes diferentes em cada ouvido) e uma camada toda à esquerda ou à direita.
        let mut rain = vec![[0.0; 2]; 48000 * 20];
        AcousticBedSource::new(sr, BedKind::Pink, 1).add(&mut rain, sr, 0.0, -20.0);
        for pan in [-1.0, -0.4, 0.6, 1.0] {
            let mut layer = vec![[0.0; 2]; rain.len()];
            AcousticBedSource::new(sr, BedKind::Pink, 2).add(&mut layer, sr, 0.0, -26.0);
            for s in &mut layer { let mono = 0.7 * (s[0] + s[1]); *s = [mono * (1.0 - pan * 0.5), mono * (1.0 + pan * 0.5)]; }
            let dry: Vec<[f64; 2]> = rain.iter().zip(&layer).map(|(a, b)| [a[0] + b[0], a[1] + b[1]]).collect();
            for block in layer.chunks_mut(4096).scan(InterauralDelay::new(), |itd, block| { itd.process(block, sr, pan, pan); Some(block) }) { let _ = block; }
            let mut wet: Vec<[f64; 2]> = rain.iter().zip(&layer).map(|(a, b)| [a[0] + b[0], a[1] + b[1]]).collect();
            HeadphoneCrossfeed::bs2b(sr).process(&mut wet);
            let corr = evaluate_qa(&wet.iter().map(|s| s.map(|v| v as f32)).collect::<Vec<_>>(), 48000, -1.0).phase_correlation;
            let mono = |buf: &[[f64; 2]]| buf.iter().map(|s| [0.5 * (s[0] + s[1]); 2]).collect::<Vec<_>>();
            let bass = |buf: &[[f64; 2]]| util::lin_to_db(band_rms(&mono(buf), vec![Biquad::lowpass(sr, 150.0, 0.707)]));
            let kept = bass(&wet) - bass(&dry);
            println!("pan {pan}: correlação {corr:.2}, graves em mono {kept:+.2} dB");
            assert!(corr >= 0.5 && kept.abs() < 0.5);
        }
        // O atraso chega a 0,55 ms no ouvido oposto, e nenhum no do lado do som.
        let mut hit = vec![[0.0; 2]; 200];
        hit[10] = [1.0, 1.0];
        InterauralDelay::new().process(&mut hit, sr, 1.0, 1.0);
        assert_eq!(hit[10][1], 1.0);
        assert!((hit[36][0] - 0.6).abs() < 0.01 && (hit[37][0] - 0.4).abs() < 0.01);
        // Som sem lado passa intacto pelo BS2B: o timbre não muda.
        let mut centre: Vec<[f64; 2]> = (0..48000).map(|i| [0.3 * (2.0 * PI * 100.0 * i as f64 / sr).sin(); 2]).collect();
        let before = band_rms(&centre, vec![]);
        HeadphoneCrossfeed::bs2b(sr).process(&mut centre);
        assert!(util::lin_to_db(band_rms(&centre, vec![]) / before).abs() < 0.2);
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

    /// 60 s de chuva alta com picos o tempo todo.
    fn storm() -> Vec<[f64; 2]> {
        let mut rng = ChaCha8Rng::seed_from_u64(5);
        (0..48000 * 60).map(|_| [(); 2].map(|_| rng.gen_range(-1.6..1.6))).collect()
    }

    /// O laço que o limitador percorria a cada amostra, para comparar o tempo.
    fn old_window_scan(required: &[f64], idx: usize, gain: f64) -> f64 {
        let (mut target, mut lowest) = (f64::INFINITY, 1.0f64);
        for d in 1..=required.len() {
            let wanted = required[(idx + d) % required.len()];
            lowest = lowest.min(wanted);
            if wanted < gain { target = target.min(gain + (wanted - gain) / d as f64); }
        }
        target.min(lowest)
    }

    #[test]
    fn limiter_is_twice_as_fast_and_never_overshoots() {
        let mut limiter = TruePeakLimiter::new(48000.0, -1.0);
        let mut audio = storm();
        let capacity = limiter.minima.capacity();
        let clock = std::time::Instant::now();
        audio.chunks_mut(96000).for_each(|block| limiter.process(block));
        let now = clock.elapsed().as_secs_f64();
        assert_eq!(limiter.minima.capacity(), capacity, "process não pode alocar");
        let ceiling = util::db_to_lin(-1.0);
        assert!(audio.iter().flatten().all(|v| v.abs() <= ceiling));
        // Só o laço antigo, sem o resto do processamento, já precisa custar mais que o dobro.
        let required: Vec<f64> = (0..188).map(|i| 0.5 + 0.4 * (i as f64 * 0.7).sin().abs()).collect();
        let clock = std::time::Instant::now();
        let mut sum = 0.0;
        for i in 0..audio.len() / 10 { sum += old_window_scan(&required, i % 188, 0.6 + (i % 7) as f64 * 0.05); }
        let old = clock.elapsed().as_secs_f64() * 10.0;
        std::hint::black_box(sum);
        println!("limitador: {:.0} ms; só o laço antigo: {:.0} ms", now * 1000.0, old * 1000.0);
        assert!(old >= 2.0 * now, "{old} {now}");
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
                PanPoint { time_sec: 0.0, pan: -0.6, linear: None },
                PanPoint { time_sec: 2.0, pan: 0.7, linear: None },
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

    #[test]
    fn meander_stays_within_range_and_matches_the_timeline() {
        let curve: Vec<f64> = (0..36_000).map(|t| meander_db("proj_a", "trk_base", t as f64)).collect();
        let peak = curve.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!((1.0..=1.5).contains(&peak), "{peak}");
        let step = curve.windows(2).fold(0.0f64, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(step < 0.03, "deriva lenta demais para se notar: {step}");
        assert_ne!(curve[100], meander_db("proj_a", "trk_wind", 100.0));
        // Os mesmos valores do teste `ui/tests/meander.test.mjs`.
        for (time, db) in [(0.0, -0.44368079905959745), (600.0, -0.2273689603482949), (7200.5, 0.9591271588905478)] {
            assert!((meander_db("proj_a", "trk_base", time) - db).abs() < 1e-9, "{time}: {}", meander_db("proj_a", "trk_base", time));
        }
    }
}
