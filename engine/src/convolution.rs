use anyhow::{anyhow, ensure, Result};
use rand::prelude::*;
use rand_chacha::ChaCha8Rng;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) const FRAMES: usize = 512;
const SIZE: usize = FRAMES * 2;
const BINS: usize = FRAMES + 1;
const CROSSFADE: usize = 2400;
type Spectrum = [[f32; 2]; BINS];

#[derive(Clone)]
struct Fft {
    order: [usize; SIZE],
    twiddles: [[f32; 2]; FRAMES],
}

impl Fft {
    fn new() -> Self {
        Self {
            order: std::array::from_fn(|i: usize| i.reverse_bits() >> (usize::BITS - SIZE.ilog2())),
            twiddles: std::array::from_fn(|i| {
                let (sin, cos) = (-TAU * i as f32 / SIZE as f32).sin_cos();
                [cos, sin]
            }),
        }
    }

    fn run(&self, data: &mut [[f32; 2]; SIZE], inverse: bool) {
        for (i, &j) in self.order.iter().enumerate() {
            if j > i {
                data.swap(i, j);
            }
        }
        for level in 1..=SIZE.ilog2() {
            let len = 1 << level;
            let step = SIZE / len;
            for section in data.chunks_exact_mut(len) {
                let (left, right) = section.split_at_mut(len / 2);
                for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let [wr, wi] = self.twiddles[i * step];
                    let wi = if inverse { -wi } else { wi };
                    let [br, bi] = *b;
                    let [ar, ai] = *a;
                    let real = br * wr - bi * wi;
                    let imag = br * wi + bi * wr;
                    *a = [ar + real, ai + imag];
                    *b = [ar - real, ai - imag];
                }
            }
        }
    }
}

pub(crate) struct Kernel {
    partitions: Vec<[Spectrum; 2]>,
    pub(crate) energy_db: f32,
}

impl Kernel {
    pub(crate) fn new(ir: &[[f32; 2]]) -> Result<Arc<Self>> {
        ensure!(!ir.is_empty(), "Resposta ao impulso vazia.");
        let energy = ir
            .iter()
            .map(|[l, r]| f64::from(*l).powi(2) + f64::from(*r).powi(2))
            .sum::<f64>();
        ensure!(
            energy.is_finite() && energy > 1e-12,
            "Resposta ao impulso inválida ou silenciosa."
        );
        let norm = (energy * 0.5).sqrt() as f32;
        let mut fft_buffer = [[0.0; 2]; SIZE];
        let fft = Fft::new();
        let mut partitions = Vec::with_capacity(ir.len().div_ceil(FRAMES));
        for samples in ir.chunks(FRAMES) {
            let mut channels = [[[0.0; 2]; BINS]; 2];
            for (channel, spectrum) in channels.iter_mut().enumerate() {
                fft_buffer.fill([0.0; 2]);
                for (bin, frame) in fft_buffer.iter_mut().zip(samples) {
                    bin[0] = frame[channel] / norm;
                }
                fft.run(&mut fft_buffer, false);
                spectrum.copy_from_slice(&fft_buffer[..BINS]);
            }
            partitions.push(channels);
        }
        Ok(Arc::new(Self {
            partitions,
            energy_db: 20.0 * norm.log10(),
        }))
    }
}

#[derive(Clone)]
struct Convolver {
    kernel: Arc<Kernel>,
    fft: Fft,
    history: Vec<[Spectrum; 2]>,
    overlap: [[f32; 2]; FRAMES],
    buffer: [[f32; 2]; SIZE],
    at: usize,
    blocks: usize,
}

impl Convolver {
    fn new(kernel: Arc<Kernel>, capacity: usize) -> Self {
        Self {
            kernel,
            fft: Fft::new(),
            history: vec![[[[0.0; 2]; BINS]; 2]; capacity],
            overlap: [[0.0; 2]; FRAMES],
            buffer: [[0.0; 2]; SIZE],
            at: 0,
            blocks: 0,
        }
    }

    fn reset(&mut self, kernel: Arc<Kernel>) {
        assert!(kernel.partitions.len() <= self.history.len());
        self.kernel = kernel;
        self.overlap.fill([0.0; 2]);
        self.at = 0;
        self.blocks = 0;
    }

    fn process(&mut self, input: &[[f32; 2]; FRAMES], output: &mut [[f32; 2]; FRAMES]) {
        let n = self.kernel.partitions.len();
        self.blocks = (self.blocks + 1).min(n);
        for channel in 0..2 {
            self.buffer.fill([0.0; 2]);
            for (bin, frame) in self.buffer.iter_mut().zip(input) {
                bin[0] = frame[channel];
            }
            self.fft.run(&mut self.buffer, false);
            self.history[self.at][channel].copy_from_slice(&self.buffer[..BINS]);
            self.buffer.fill([0.0; 2]);
            let mut index = self.at;
            for part in &self.kernel.partitions[..self.blocks] {
                for ((y, &[xr, xi]), &[hr, hi]) in self.buffer[..BINS]
                    .iter_mut()
                    .zip(&self.history[index][channel])
                    .zip(&part[channel])
                {
                    y[0] += xr * hr - xi * hi;
                    y[1] += xr * hi + xi * hr;
                }
                index = if index == 0 { n - 1 } else { index - 1 };
            }
            for i in 1..FRAMES {
                let [r, im] = self.buffer[i];
                self.buffer[SIZE - i] = [r, -im];
            }
            self.fft.run(&mut self.buffer, true);
            for (i, frame) in output.iter_mut().enumerate() {
                frame[channel] = self.buffer[i][0] / SIZE as f32 + self.overlap[i][channel];
                self.overlap[i][channel] = self.buffer[i + FRAMES][0] / SIZE as f32;
            }
        }
        self.at = if self.at + 1 == n { 0 } else { self.at + 1 };
    }
}

pub(crate) struct Slot {
    active: Convolver,
    inactive: Convolver,
    transition: Option<usize>,
    alternate: [[f32; 2]; FRAMES],
}

impl Slot {
    pub(crate) fn new(kernel: Arc<Kernel>) -> Self {
        Self::prepared(kernel, std::iter::empty())
    }

    pub(crate) fn prepared<'a>(
        kernel: Arc<Kernel>,
        alternatives: impl Iterator<Item = &'a Arc<Kernel>>,
    ) -> Self {
        let capacity = alternatives
            .map(|ir| ir.partitions.len())
            .fold(kernel.partitions.len(), usize::max);
        Self {
            active: Convolver::new(kernel.clone(), capacity),
            inactive: Convolver::new(kernel, capacity),
            transition: None,
            alternate: [[0.0; 2]; FRAMES],
        }
    }

    pub(crate) fn replace(&mut self, kernel: Arc<Kernel>) {
        self.inactive.reset(kernel);
        self.transition = Some(0);
    }

    pub(crate) fn process(&mut self, input: &[[f32; 2]; FRAMES], output: &mut [[f32; 2]; FRAMES]) {
        self.active.process(input, output);
        if let Some(position) = &mut self.transition {
            self.inactive.process(input, &mut self.alternate);
            for (dry, wet) in output.iter_mut().zip(&self.alternate) {
                let mix = (*position as f32 / CROSSFADE as f32).min(1.0);
                for channel in 0..2 {
                    dry[channel] += (wet[channel] - dry[channel]) * mix;
                }
                *position += 1;
            }
            if *position >= CROSSFADE {
                self.transition = None;
                std::mem::swap(&mut self.active, &mut self.inactive);
            }
        }
    }
}

/// Convolução amostra a amostra, para blocos de qualquer tamanho. O som sai `FRAMES`
/// amostras depois; quem usa desconta isso do pré-atraso.
#[derive(Clone)]
pub(crate) struct Stream {
    convolver: Box<Convolver>,
    input: [[f32; 2]; FRAMES],
    output: [[f32; 2]; FRAMES],
    at: usize,
}

impl Stream {
    pub(crate) fn new(kernel: Arc<Kernel>) -> Self {
        let capacity = kernel.partitions.len();
        Self { convolver: Box::new(Convolver::new(kernel, capacity)), input: [[0.0; 2]; FRAMES], output: [[0.0; 2]; FRAMES], at: 0 }
    }

    #[inline]
    pub(crate) fn push(&mut self, l: f64, r: f64) -> [f32; 2] {
        let out = self.output[self.at];
        self.input[self.at] = [l as f32, r as f32];
        self.at += 1;
        if self.at == FRAMES {
            self.convolver.process(&self.input, &mut self.output);
            self.at = 0;
        }
        out
    }

    pub(crate) fn reset(&mut self) {
        let kernel = self.convolver.kernel.clone();
        self.convolver.reset(kernel);
        self.output.fill([0.0; 2]);
        self.at = 0;
    }
}

/// Espaços prontos: `(id, nome)`.
pub const IR_PRESETS: [(&str, &str); 4] = [
    ("cabana_madeira", "Cabana de Madeira"),
    ("sala_janela_vidro", "Sala com Janela de Vidro"),
    ("vale_aberto", "Vale Aberto"),
    ("floresta_umida", "Floresta Úmida"),
];
const IR_MAX_SEC: f64 = 6.0;

/// Pasta `IRs` dos dados do programa; um `.wav` ali vale pelo nome do arquivo.
static IR_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_ir_dir(dir: PathBuf) {
    *IR_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

/// Nome simples de arquivo: sem pasta, unidade nem ponto no começo.
pub fn valid_ir_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 120 && !name.starts_with('.')
        && !name.chars().any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
}

/// Os espaços prontos e os `.wav` da pasta `IRs`: `(id, nome)`.
pub fn list_irs(dir: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("wav")))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        .filter(|name| valid_ir_name(name) && !IR_PRESETS.iter().any(|(id, _)| id == name))
        .map(|name| (name.clone(), name)).collect();
    found.sort();
    IR_PRESETS.iter().map(|(id, name)| (id.to_string(), name.to_string())).chain(found).collect()
}

/// Resposta de um espaço pronto ou de um `.wav` da pasta `IRs` (que vence se tiver o mesmo nome).
pub(crate) fn preset_kernel(name: &str, sr: f64) -> Result<Arc<Kernel>> {
    type Key = (String, u32, Option<(PathBuf, std::time::SystemTime)>);
    static CACHE: Mutex<Option<HashMap<Key, Arc<Kernel>>>> = Mutex::new(None);
    ensure!(valid_ir_name(name), "Nome de resposta acústica inválido.");
    let file = IR_DIR.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|dir| dir.join(format!("{name}.wav")))
        .and_then(|path| { let time = path.metadata().ok()?.modified().ok()?; Some((path, time)) });
    let key = (name.to_owned(), sr as u32, file);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(kernel) = cache.get(&key) {
        return Ok(kernel.clone());
    }
    let ir = match &key.2 {
        Some((path, _)) => crate::decode::decode_window_stereo(path, 0.0, IR_MAX_SEC, sr as u32)?,
        None => synthetic_ir(name, sr).ok_or_else(|| anyhow!("Resposta acústica não encontrada: {name}."))?,
    };
    ensure!(ir.iter().flatten().all(|x| x.is_finite()), "Resposta acústica inválida: {name}.");
    let kernel = Kernel::new(&ir)?;
    cache.insert(key, kernel.clone());
    Ok(kernel)
}

/// Espaços sintetizados: primeiras reflexões e uma cauda de ruído cujos agudos morrem antes.
pub(crate) fn synthetic_ir(name: &str, sr: f64) -> Option<Vec<[f32; 2]>> {
    // (RT60 s, ataque da cauda s, corte inicial Hz, corte final Hz, nível da cauda, reflexões [ms, ganho])
    let (rt, attack, bright, dark, tail, taps): (f64, f64, f64, f64, f64, &[(f64, f64)]) = match name {
        "cabana_madeira" => (0.38, 0.004, 5200.0, 1100.0, 0.10,
            &[(0.0, 0.5), (3.1, 0.62), (5.3, -0.5), (7.9, 0.44), (11.7, 0.36), (16.3, -0.28), (22.1, 0.2)]),
        "sala_janela_vidro" => (0.75, 0.008, 9500.0, 2600.0, 0.08,
            &[(0.0, 0.4), (4.7, 0.6), (9.1, 0.5), (14.9, -0.42), (21.3, 0.34), (29.9, 0.26), (41.3, -0.18)]),
        "vale_aberto" => (2.8, 0.180, 3200.0, 700.0, 0.05,
            &[(0.0, 0.35), (173.0, 0.30), (317.0, -0.24), (541.0, 0.18), (853.0, 0.11)]),
        "floresta_umida" => (1.3, 0.045, 4200.0, 900.0, 0.07,
            &[(0.0, 0.3), (13.7, 0.26), (27.1, -0.24), (46.9, 0.22), (71.3, 0.17), (103.9, -0.13), (149.0, 0.09)]),
        _ => return None,
    };
    let mut rng = ChaCha8Rng::seed_from_u64(crate::util::hash_str(name));
    let frames = ((rt * 1.15).min(IR_MAX_SEC) * sr) as usize;
    let mut ir = vec![[0.0f64; 2]; frames];
    for &(ms, gain) in taps {
        // Cada reflexão chega um pouco espalhada e um pouco diferente em cada ouvido.
        for channel in 0..2 {
            let at = (ms / 1000.0 * sr) as usize + if ms > 0.0 { rng.gen_range(0..(sr * 0.0006) as usize) } else { 0 };
            for k in 0..24 {
                if let Some(frame) = ir.get_mut(at + k) {
                    frame[channel] += gain * 0.25 * (-(k as f64) / 7.0).exp() * if k == 0 { 1.6 } else { rng.gen_range(-1.0..1.0) };
                }
            }
        }
    }
    let mut low = [0.0f64; 2];
    for (i, frame) in ir.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let cut = bright * (dark / bright).powf((t / (rt * 0.7)).min(1.0));
        let a = (-std::f64::consts::TAU * cut / sr).exp();
        let end = ((frames - i) as f64 / (0.05 * sr)).min(1.0);
        let level = tail * (1.0 - (-t / attack).exp()) * 10f64.powf(-3.0 * t / rt) * end;
        for channel in 0..2 {
            low[channel] = rng.gen_range(-1.0..1.0) * (1.0 - a) + low[channel] * a;
            // Devolve a energia que o filtro tira, para a cauda decair só pelo RT60.
            frame[channel] += low[channel] * level / ((1.0 - a) / (1.0 + a)).sqrt();
        }
    }
    Some(ir.into_iter().map(|[l, r]| [l as f32, r as f32]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_user_files_load_and_bad_names_do_not() {
        for (name, _) in IR_PRESETS {
            let ir = synthetic_ir(name, 48000.0).unwrap();
            assert!(ir.iter().flatten().all(|x| x.is_finite()));
            let energy = |part: &[[f32; 2]]| part.iter().flatten().map(|x| (*x as f64).powi(2)).sum::<f64>();
            assert!(energy(&ir[ir.len() * 9 / 10..]) < 1e-3 * energy(&ir), "{name}: a cauda não termina");
            assert!(preset_kernel(name, 48000.0).unwrap().partitions.len() * FRAMES >= ir.len());
        }
        for bad in ["", "../segredo", r"C:\x", "a/b", ".oculto"] {
            assert!(!valid_ir_name(bad) && preset_kernel(bad, 48000.0).is_err());
        }
        assert!(preset_kernel("nao_existe", 48000.0).is_err());
        assert_eq!(list_irs(Path::new("pasta-que-nao-existe")).len(), 4);
    }

    #[test]
    fn preserves_zero_block_latency_and_partition_tail() {
        let mut ir = vec![[0.0; 2]; FRAMES + 9];
        ir[0] = [1.0, 0.5];
        ir[FRAMES + 8] = [0.25, -0.5];
        let kernel = Kernel::new(&ir).unwrap();
        let norm = 10.0f32.powf(kernel.energy_db / 20.0);
        let mut slot = Slot::new(kernel);
        let mut input = [[0.0; 2]; FRAMES];
        let mut output = input;
        input[FRAMES - 1] = [1.0, 1.0];
        slot.process(&input, &mut output);
        assert!((output[FRAMES - 1][0] * norm - 1.0).abs() < 1e-5);
        input.fill([0.0; 2]);
        slot.process(&input, &mut output);
        assert!(output.iter().flatten().all(|x| x.abs() < 1e-5));
        slot.process(&input, &mut output);
        assert!((output[7][0] * norm - 0.25).abs() < 1e-5);
        assert!((output[7][1] * norm + 0.5).abs() < 1e-5);
    }

    #[test]
    fn replacement_has_no_discontinuous_jump() {
        let mut slot = Slot::new(Kernel::new(&[[1.0, 1.0]]).unwrap());
        let input = [[0.5, 0.5]; FRAMES];
        let mut output = [[0.0; 2]; FRAMES];
        slot.process(&input, &mut output);
        slot.replace(Kernel::new(&[[-1.0, -1.0]]).unwrap());
        let mut prev = 0.5;
        for _ in 0..9 {
            slot.process(&input, &mut output);
            for frame in output {
                assert!((frame[0] - prev).abs() < 0.001);
                prev = frame[0];
            }
        }
        assert!((prev + 0.5).abs() < 1e-6);
    }
}
