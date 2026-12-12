use anyhow::{ensure, Result};
use std::f32::consts::TAU;
use std::sync::Arc;

pub(super) const FRAMES: usize = 512;
const SIZE: usize = FRAMES * 2;
const BINS: usize = FRAMES + 1;
const CROSSFADE: usize = 2400;
type Spectrum = [[f32; 2]; BINS];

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

pub(super) struct Kernel {
    partitions: Vec<[Spectrum; 2]>,
    pub(super) energy_db: f32,
}

impl Kernel {
    pub(super) fn new(ir: &[[f32; 2]]) -> Result<Arc<Self>> {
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

pub(super) struct Slot {
    active: Convolver,
    inactive: Convolver,
    transition: Option<usize>,
    alternate: [[f32; 2]; FRAMES],
}

impl Slot {
    pub(super) fn new(kernel: Arc<Kernel>) -> Self {
        Self::prepared(kernel, std::iter::empty())
    }

    pub(super) fn prepared<'a>(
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

    pub(super) fn replace(&mut self, kernel: Arc<Kernel>) {
        self.inactive.reset(kernel);
        self.transition = Some(0);
    }

    pub(super) fn process(&mut self, input: &[[f32; 2]; FRAMES], output: &mut [[f32; 2]; FRAMES]) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
