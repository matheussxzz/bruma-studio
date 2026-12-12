use crate::rain_score::RainControls;
use crate::util::db_to_lin;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

pub const INPUTS: usize = 13;
pub const HIDDEN_1: usize = 32;
pub const HIDDEN_2: usize = 24;
pub const MODEL_SCHEMA: &str = "audion.smart-gain.procedural.v1";

pub const FEATURE_NAMES: [&str; INPUTS] = [
    "density",
    "intensity",
    "wetness",
    "distance",
    "drops",
    "blend",
    "mass_x",
    "mass_y",
    "strength_x",
    "strength_y",
    "presence_x",
    "presence_y",
    "target_lufs",
];

#[derive(Clone, Serialize, Deserialize)]
pub struct Dense {
    pub weights: Vec<f32>,
    pub bias: Vec<f32>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SmartGainModel {
    pub schema: String,
    pub feature_names: Vec<String>,
    pub mean: [f32; INPUTS],
    pub std: [f32; INPUTS],
    pub layers: [Dense; 3],
}

impl SmartGainModel {
    pub fn parse(json: &str) -> Result<Self> {
        let model: Self = serde_json::from_str(json)?;
        ensure!(
            model.schema == MODEL_SCHEMA
                && model
                    .feature_names
                    .iter()
                    .map(String::as_str)
                    .eq(FEATURE_NAMES),
            "Pesos do Smart Gain incompatíveis com o motor procedural."
        );
        ensure!(
            model.mean.iter().all(|x| x.is_finite())
                && model.std.iter().all(|x| x.is_finite() && *x >= 1e-6),
            "Normalização do Smart Gain inválida."
        );
        for (layer, (input, output)) in
            model
                .layers
                .iter()
                .zip([(INPUTS, HIDDEN_1), (HIDDEN_1, HIDDEN_2), (HIDDEN_2, 1)])
        {
            ensure!(
                layer.weights.len() == input * output
                    && layer.bias.len() == output
                    && layer
                        .weights
                        .iter()
                        .chain(&layer.bias)
                        .all(|x| x.is_finite() && x.abs() < 100.0),
                "Camada inválida nos pesos do Smart Gain."
            );
        }
        Ok(model)
    }

    pub fn predict(&self, controls: RainControls, target_lufs: f64) -> f64 {
        let x = features(controls, target_lufs);
        let input = std::array::from_fn::<_, INPUTS, _>(|i| (x[i] - self.mean[i]) / self.std[i]);
        let (prediction, _, _) = self.forward(&input);
        f64::from(prediction).clamp(-24.0, 24.0)
    }

    pub(crate) fn forward(&self, input: &[f32; INPUTS]) -> (f32, [f32; HIDDEN_1], [f32; HIDDEN_2]) {
        let a = std::array::from_fn(|i| dot(input, &self.layers[0], i).tanh());
        let b = std::array::from_fn(|i| dot(&a, &self.layers[1], i).tanh());
        (dot(&b, &self.layers[2], 0), a, b)
    }
}

fn dot(input: &[f32], layer: &Dense, row: usize) -> f32 {
    let offset = row * input.len();
    layer.weights[offset..offset + input.len()]
        .iter()
        .zip(input)
        .fold(layer.bias[row], |sum, (weight, value)| sum + weight * value)
}

pub fn features(controls: RainControls, target_lufs: f64) -> [f32; INPUTS] {
    let rain = controls.rainfall;
    let tone = controls.spectral;
    [
        rain.density,
        rain.intensity,
        rain.wetness,
        rain.distance,
        controls.environment.drops,
        controls.environment.blend,
        tone.mass[0],
        tone.mass[1],
        tone.strength[0],
        tone.strength[1],
        tone.presence[0],
        tone.presence[1],
        target_lufs,
    ]
    .map(|value| value as f32)
}

pub fn rain_target(controls: RainControls, maximum_lufs: f64) -> f64 {
    let activity = 0.6 * controls.rainfall.density + 0.4 * controls.rainfall.intensity;
    maximum_lufs - 12.0 * (-4.5 * activity).exp()
}

pub fn safe_training_gain(target: f64, measured: f64, peak: f64) -> f64 {
    if !measured.is_finite() || measured <= -65.0 || !peak.is_finite() {
        return 0.0;
    }
    (target - measured).min(-2.0 - peak).clamp(-24.0, 24.0)
}

#[derive(Default)]
pub struct GainSmoother {
    previous_db: Option<f64>,
}

impl GainSmoother {
    pub fn block(&mut self, target_db: f64, seconds: f64) -> (f64, f64) {
        let previous = self.previous_db.unwrap_or(target_db);
        let next = previous + (target_db - previous) * (1.0 - (-seconds / 0.120).exp());
        self.previous_db = Some(next);
        (db_to_lin(previous), db_to_lin(next))
    }
}

#[derive(Default)]
pub struct MicroTrim {
    pub db: f64,
}

impl MicroTrim {
    pub fn update(&mut self, error: f64, seconds: f64, allow_boost: bool) {
        if !error.is_finite() {
            return;
        }
        let desired = (self.db + error).clamp(-2.5, if allow_boost { 2.5 } else { 0.0 });
        let limit = 0.05 * seconds;
        self.db += ((desired - self.db) * (1.0 - (-seconds / 20.0).exp())).clamp(-limit, limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooths_in_db_and_keeps_block_boundary_continuous() {
        let mut gain = GainSmoother::default();
        let (first, last) = gain.block(-12.0, 0.08);
        assert_eq!(first, last);
        let (start, end) = gain.block(12.0, 0.12);
        assert_eq!(start, last);
        assert!(end > start && end < db_to_lin(12.0));
        assert_eq!(gain.block(12.0, 0.08).0, end);
    }

    #[test]
    fn does_not_target_silence_and_caps_peaks_and_trim() {
        assert_eq!(safe_training_gain(-16.0, -75.0, -55.0), 0.0);
        assert_eq!(safe_training_gain(-16.0, -35.0, -5.0), 3.0);
        let mut trim = MicroTrim::default();
        for _ in 0..60 {
            trim.update(30.0, 1.0, false);
        }
        assert_eq!(trim.db, 0.0);
        trim.update(30.0, 1.0, true);
        assert!(trim.db > 0.0 && trim.db <= 0.05);
        for _ in 0..100 {
            trim.update(30.0, 1.0, true);
        }
        assert!(trim.db <= 2.5);
    }
}
