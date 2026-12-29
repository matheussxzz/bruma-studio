//! Impressão digital acústica da mixagem final: diz se dois vídeos soam parecidos mesmo quando
//! usam gravações diferentes. É calculada durante a exportação, sobre os blocos já mixados.
//!
//! Cada janela de 30 s vira 18 bytes: 16 bandas logarítmicas (40 Hz a 16 kHz, em dB relativos à
//! média da janela, para o volume não contar), variação temporal e correlação entre os canais.
//! Em hexadecimal são cerca de 4 KB por hora.

const WINDOW_SEC: f64 = 30.0;
/// Quadros analisados por janela. Amostrar basta para um ambiente e mantém o custo desprezível.
const FRAMES: usize = 12;
const FFT: usize = 4096;
const BANDS: usize = 16;
const ROW: usize = BANDS + 2;
/// Diferença, em bytes, a partir da qual cada medida conta como totalmente distinta:
/// 12 dB por banda, 6 dB de variação e 1,0 de correlação.
const SCALE: [f64; 3] = [24.0, 120.0, 127.0];

pub struct Fingerprinter {
    hann: Vec<f64>,
    edges: [usize; BANDS + 1],
    hop: usize,
    skip: usize,
    frame: Vec<[f32; 2]>,
    count: usize,
    power: [f64; BANDS],
    previous: Option<[f64; BANDS]>,
    flux: f64,
    /// Somas de L², R² e L·R.
    stereo: [f64; 3],
    rows: Vec<u8>,
}

impl Fingerprinter {
    pub fn new(sample_rate: u32) -> Self {
        let bin = f64::from(sample_rate) / FFT as f64;
        Self {
            hann: (0..FFT).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / FFT as f64).cos()).collect(),
            edges: std::array::from_fn(|i| (40.0 * 400f64.powf(i as f64 / BANDS as f64) / bin).round() as usize),
            hop: (WINDOW_SEC / FRAMES as f64 * f64::from(sample_rate)) as usize,
            skip: 0,
            frame: Vec::with_capacity(FFT),
            count: 0,
            power: [0.0; BANDS],
            previous: None,
            flux: 0.0,
            stereo: [0.0; 3],
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, mut audio: &[[f32; 2]]) {
        while !audio.is_empty() {
            if self.skip > 0 {
                let n = self.skip.min(audio.len());
                self.skip -= n;
                audio = &audio[n..];
                continue;
            }
            let n = (FFT - self.frame.len()).min(audio.len());
            self.frame.extend_from_slice(&audio[..n]);
            audio = &audio[n..];
            if self.frame.len() == FFT {
                self.analyze();
                self.frame.clear();
                self.skip = self.hop - FFT;
            }
        }
    }

    fn analyze(&mut self) {
        let mut spectrum: Vec<[f64; 2]> = Vec::with_capacity(FFT);
        for (frame, hann) in self.frame.iter().zip(&self.hann) {
            let [l, r] = frame.map(f64::from);
            self.stereo[0] += l * l;
            self.stereo[1] += r * r;
            self.stereo[2] += l * r;
            spectrum.push([(l + r) * 0.5 * hann, 0.0]);
        }
        crate::acoustic_profile::fft(&mut spectrum, false);
        let power: [f64; BANDS] = std::array::from_fn(|band| {
            let bins = &spectrum[self.edges[band]..self.edges[band + 1]];
            bins.iter().map(|[re, im]| re * re + im * im).sum::<f64>() / bins.len() as f64
        });
        let level = power.map(decibels);
        if let Some(previous) = self.previous.replace(level) {
            self.flux += level.iter().zip(previous).map(|(a, b)| (a - b).abs()).sum::<f64>() / BANDS as f64;
        }
        for (sum, value) in self.power.iter_mut().zip(power) {
            *sum += value;
        }
        self.count += 1;
        if self.count == FRAMES {
            self.close_window();
        }
    }

    fn close_window(&mut self) {
        let level = self.power.map(|sum| decibels(sum / self.count as f64));
        let mean = level.iter().sum::<f64>() / BANDS as f64;
        self.rows.extend(level.map(|db| (128.0 + 2.0 * (db - mean)).round() as u8));
        self.rows.push((self.flux / self.count as f64 * 20.0).round() as u8);
        let [l, r, lr] = self.stereo;
        let correlation = if l * r > 0.0 { lr / (l * r).sqrt() } else { 1.0 };
        self.rows.push(((correlation + 1.0) * 127.0).round() as u8);
        self.count = 0;
        self.power = [0.0; BANDS];
        self.flux = 0.0;
        self.stereo = [0.0; 3];
    }

    /// A impressão em hexadecimal. A sobra do fim só vira janela se tiver ao menos metade dela,
    /// ou se o áudio inteiro for menor que isso.
    pub fn finish(mut self) -> String {
        if self.count >= FRAMES / 2 || (self.rows.is_empty() && self.count > 0) {
            self.close_window();
        }
        self.rows.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

fn decibels(power: f64) -> f64 {
    10.0 * (power + 1e-9).log10()
}

fn rows(fingerprint: &str) -> Vec<u8> {
    (0..fingerprint.len() / 2)
        .map_while(|i| u8::from_str_radix(fingerprint.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect()
}

/// Semelhança de 0 a 1, janela a janela, no trecho que os dois áudios têm em comum. É a
/// distância de Hamming dos níveis de cada medida, limitada por `SCALE`.
pub fn compare_fingerprints(a: &str, b: &str) -> f64 {
    let (a, b) = (rows(a), rows(b));
    let windows = a.len().min(b.len()) / ROW;
    if windows == 0 {
        return 0.0;
    }
    let distance: f64 = a.iter().zip(&b).take(windows * ROW).enumerate().map(|(i, (a, b))| {
        let scale = SCALE[(i % ROW + 1).saturating_sub(BANDS)];
        (f64::from(a.abs_diff(*b)) / scale).min(1.0)
    }).sum();
    1.0 - distance / (windows * ROW) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{Rng, SeedableRng};

    /// Chuva sintética: `color` escurece o ruído, `width` separa os canais e `claps` põe trovões.
    fn rain(seed: u64, color: f32, width: f32, claps: bool, seconds: usize) -> Vec<[f32; 2]> {
        let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(seed);
        let (mut low, mut rumble) = ([0.0f32; 2], 0.0f32);
        (0..48000 * seconds).map(|i| {
            let mid = rng.gen_range(-0.3f32..0.3);
            low = low.map(|v| v + color * (mid * (1.0 - width) + rng.gen_range(-0.3f32..0.3) * width - v));
            rumble += 0.01 * (rng.gen_range(-1.0f32..1.0) - rumble);
            let clap = if claps { 8.0 * rumble * (-((i % 480_000) as f32) / 90_000.0).exp() } else { 0.0 };
            low.map(|v| v + clap)
        }).collect()
    }

    fn print(audio: &[[f32; 2]], chunk: usize) -> String {
        let mut maker = Fingerprinter::new(48000);
        audio.chunks(chunk).for_each(|part| maker.push(part));
        maker.finish()
    }

    #[test]
    fn same_mix_matches_and_different_mixes_do_not() {
        let base = rain(1, 0.9, 0.2, false, 90);
        let original = print(&base, 96000);
        assert_eq!(original.len(), 3 * ROW * 2);
        assert_eq!(original, print(&base, 7001), "o tamanho dos blocos não pode mudar a impressão");
        assert!(compare_fingerprints(&original, &original) > 0.98);
        let quieter: Vec<_> = base.iter().map(|f| f.map(|v| v * 0.5)).collect();
        assert!(compare_fingerprints(&original, &print(&quieter, 96000)) > 0.98);
        let other = print(&rain(2, 0.03, 0.9, true, 90), 96000);
        let similarity = compare_fingerprints(&original, &other);
        assert!(similarity < 0.70, "{similarity}");
        // Mesma receita com outro sorteio soa igual: gravação diferente não basta.
        let twin = compare_fingerprints(&original, &print(&rain(3, 0.9, 0.2, false, 90), 96000));
        assert!(twin > 0.9, "{twin}");
    }

    #[test]
    fn short_silent_and_broken_prints_are_safe() {
        let silence = print(&vec![[0.0; 2]; 48000 * 5], 96000);
        assert_eq!(silence.len(), ROW * 2);
        assert_eq!(compare_fingerprints(&silence, &silence), 1.0);
        assert_eq!(compare_fingerprints(&silence, ""), 0.0);
        assert_eq!(compare_fingerprints("çç", "zz"), 0.0);
    }
}
