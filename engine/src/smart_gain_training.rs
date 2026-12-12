use crate::rain_render::measure_training_input;
use crate::rain_score::{Environment, RainControls, Rainfall, Spectral};
use crate::smart_gain::{
    features, rain_target, safe_training_gain, Dense, SmartGainModel, FEATURE_NAMES, HIDDEN_1,
    HIDDEN_2, INPUTS, MODEL_SCHEMA,
};
use anyhow::{ensure, Result};
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use serde::Serialize;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const SEED: u64 = 20261201;
const BATCH: usize = 128;

struct Row {
    x: [f32; INPUTS],
    y: f32,
    lufs: f64,
    peak: f64,
}

#[derive(Serialize)]
pub struct TrainingReport {
    pub seed: u64,
    pub training_rows: usize,
    pub validation_rows: usize,
    pub warmup_seconds: f64,
    pub measured_seconds: f64,
    pub epochs: usize,
    pub mae_db: f32,
    pub p99_db: f32,
    pub mean_error_db: f32,
    pub meets_targets: bool,
}

pub fn train(count: usize, epochs: usize, output: &Path) -> Result<TrainingReport> {
    ensure!(
        (500..=50_000).contains(&count) && (1..=250).contains(&epochs),
        "Use 500–50000 combinações e 1–250 épocas."
    );
    ensure!(!output.exists(), "O diretório do treino já existe.");
    let mut rng = ChaCha8Rng::seed_from_u64(SEED);
    let interior = count * 4 / 5;
    let mut design = vec![[0.0; INPUTS]; count];
    for column in 0..INPUTS {
        let mut bins: Vec<_> = (0..interior).collect();
        bins.shuffle(&mut rng);
        for (row, bin) in design[..interior].iter_mut().zip(bins) {
            row[column] = (bin as f64 + rng.gen::<f64>()) / interior as f64;
        }
    }
    for row in &mut design[interior..] {
        *row = std::array::from_fn(|_| rng.gen());
        let corners = if rng.gen() { [0, 1, 4] } else { [2, 3, 5] };
        for feature in corners {
            let edge = rng.gen_range(0.0..0.09);
            row[feature] = if rng.gen() { edge } else { 1.0 - edge };
        }
    }
    let done = AtomicUsize::new(0);
    let mut rows: Vec<Row> = design
        .into_par_iter()
        .enumerate()
        .map(|(index, row)| {
            let [density, intensity, wetness, distance, drops, blend, mx, my, sx, sy, px, py, target] = row;
            let controls = RainControls {
                rainfall: Rainfall { density, intensity, wetness, distance },
                spectral: Spectral { mass: [mx, my], strength: [sx, sy], presence: [px, py] },
                environment: Environment { blend: blend * 2.0 - 1.0, drops },
            };
            // Concentra metade do conjunto na faixa mais usada sem excluir os alvos extremos.
            let target_lufs = if index % 2 == 0 { -35.0 + 27.0 * target } else { -20.0 + 8.0 * target };
            let (lufs, peak) = measure_training_input(controls, SEED.wrapping_add(index as u64))?;
            let completed = done.fetch_add(1, Ordering::Relaxed) + 1;
            if completed.is_multiple_of(1000) || completed == count {
                eprintln!("Amostras medidas: {completed}/{count}");
            }
            Ok(Row {
                x: features(controls, target_lufs),
                y: safe_training_gain(rain_target(controls, target_lufs), lufs, peak) as f32,
                lufs,
                peak,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    rows.shuffle(&mut rng);
    let split = count * 85 / 100;
    let (training, validation) = rows.split_at(split);
    let mean =
        std::array::from_fn(|i| training.iter().map(|row| row.x[i]).sum::<f32>() / split as f32);
    let std = std::array::from_fn(|i| {
        (training
            .iter()
            .map(|row| (row.x[i] - mean[i]).powi(2))
            .sum::<f32>()
            / split as f32)
            .sqrt()
            .max(1e-6)
    });
    let mut model = SmartGainModel {
        schema: MODEL_SCHEMA.into(),
        feature_names: FEATURE_NAMES.map(str::to_owned).to_vec(),
        mean,
        std,
        layers: [(INPUTS, HIDDEN_1), (HIDDEN_1, HIDDEN_2), (HIDDEN_2, 1)].map(|(input, output)| {
            let bound = (6.0f32 / (input + output) as f32).sqrt();
            Dense {
                weights: (0..input * output)
                    .map(|_| rng.gen_range(-bound..bound))
                    .collect(),
                bias: vec![0.0; output],
            }
        }),
    };
    model.layers[2].bias[0] = training.iter().map(|row| row.y).sum::<f32>() / split as f32;
    let normalize = |row: &Row| std::array::from_fn(|i| (row.x[i] - mean[i]) / std[i]);
    let normalized: Vec<_> = training.iter().map(|row| (normalize(row), row.y)).collect();
    let mut ordering: Vec<_> = (0..training.len()).collect();
    let mut gradients = model.layers.each_ref().map(LayerGradient::new);
    let mut step = 0i32;
    for epoch in 0..epochs {
        ordering.shuffle(&mut rng);
        let lr = 0.0002
            + 0.0018 * (1.0 + (std::f32::consts::PI * epoch as f32 / epochs as f32).cos()) * 0.5;
        for batch in ordering.chunks(BATCH) {
            for &index in batch {
                let (input, expected) = &normalized[index];
                let (prediction, a, b) = model.forward(input);
                // Derivada da Huber (delta 0,5) com penalidade extra para sobrecompensação.
                let error = prediction - expected;
                let d_out = error.clamp(-0.5, 0.5) + 0.70 * error.max(0.0);
                let d2: [f32; HIDDEN_2] = std::array::from_fn(|i| {
                    model.layers[2].weights[i] * d_out * (1.0 - b[i] * b[i])
                });
                let d1: [f32; HIDDEN_1] = std::array::from_fn(|i| {
                    let gradient = d2
                        .iter()
                        .enumerate()
                        .map(|(j, delta)| model.layers[1].weights[j * HIDDEN_1 + i] * delta)
                        .sum::<f32>();
                    gradient * (1.0 - a[i] * a[i])
                });
                gradients[0].add(input, &d1);
                gradients[1].add(&a, &d2);
                gradients[2].add(&b, &[d_out]);
            }
            step += 1;
            for (gradient, layer) in gradients.iter_mut().zip(&mut model.layers) {
                gradient.apply(layer, lr, step, batch.len());
            }
        }
        if (epoch + 1).is_multiple_of(10) || epoch + 1 == epochs {
            eprintln!("Época {}/{epochs}", epoch + 1);
        }
    }

    let errors: Vec<_> = validation
        .iter()
        .map(|row| model.forward(&normalize(row)).0.clamp(-24.0, 24.0) - row.y)
        .collect();
    let mut absolute: Vec<_> = errors.iter().map(|error| error.abs()).collect();
    absolute.sort_by(f32::total_cmp);
    let mae = absolute.iter().sum::<f32>() / absolute.len() as f32;
    let p99 = absolute[(absolute.len() * 99).div_ceil(100) - 1];
    let report = TrainingReport {
        seed: SEED,
        training_rows: training.len(),
        validation_rows: validation.len(),
        warmup_seconds: 0.5,
        measured_seconds: 4.0,
        epochs,
        mae_db: mae,
        p99_db: p99,
        mean_error_db: errors.iter().sum::<f32>() / errors.len() as f32,
        meets_targets: mae < 0.45 && p99 < 1.5,
    };
    std::fs::create_dir(output)?;
    let mut dataset = BufWriter::new(std::fs::File::create(output.join("dataset.csv"))?);
    writeln!(
        dataset,
        "split,{},raw_lufs,raw_true_peak_dbtp,gain_db",
        FEATURE_NAMES.join(",")
    )?;
    for (index, row) in rows.iter().enumerate() {
        write!(
            dataset,
            "{}",
            if index < split { "train" } else { "validation" }
        )?;
        for value in row.x {
            write!(dataset, ",{value}")?;
        }
        writeln!(dataset, ",{},{},{}", row.lufs, row.peak, row.y)?;
    }
    dataset.flush()?;
    let weights = serde_json::to_string(&model)?;
    SmartGainModel::parse(&weights)?;
    std::fs::write(output.join("smart-gain-procedural.v1.json"), weights)?;
    std::fs::write(
        output.join("validation.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(report)
}

struct LayerGradient {
    weight: Adam,
    bias: Adam,
}

impl LayerGradient {
    fn new(layer: &Dense) -> Self {
        Self {
            weight: Adam::new(layer.weights.len()),
            bias: Adam::new(layer.bias.len()),
        }
    }

    fn add(&mut self, input: &[f32], deltas: &[f32]) {
        for ((row, bias), delta) in self
            .weight
            .gradient
            .chunks_exact_mut(input.len())
            .zip(&mut self.bias.gradient)
            .zip(deltas)
        {
            for (gradient, value) in row.iter_mut().zip(input) {
                *gradient += delta * value;
            }
            *bias += delta;
        }
    }

    fn apply(&mut self, layer: &mut Dense, lr: f32, step: i32, batch: usize) {
        self.weight.apply(&mut layer.weights, lr, step, batch, 1e-4);
        self.bias.apply(&mut layer.bias, lr, step, batch, 0.0);
    }
}

struct Adam {
    gradient: Vec<f32>,
    first: Vec<f32>,
    second: Vec<f32>,
}

impl Adam {
    fn new(size: usize) -> Self {
        Self {
            gradient: vec![0.0; size],
            first: vec![0.0; size],
            second: vec![0.0; size],
        }
    }

    fn apply(&mut self, params: &mut [f32], lr: f32, step: i32, batch: usize, decay: f32) {
        let c1 = 1.0 - 0.9f32.powi(step);
        let c2 = 1.0 - 0.999f32.powi(step);
        for (((parameter, gradient), m), v) in params
            .iter_mut()
            .zip(&mut self.gradient)
            .zip(&mut self.first)
            .zip(&mut self.second)
        {
            let g = *gradient / batch as f32;
            *m = 0.9 * *m + 0.1 * g;
            *v = 0.999 * *v + 0.001 * g * g;
            *parameter -= lr * (*m / c1 / ((*v / c2).sqrt() + 1e-8) + decay * *parameter);
            *gradient = 0.0;
        }
    }
}
