mod hybrid;
mod scene_serializer;

pub use hybrid::{HybridSettings, Position, RainEngine, SlotName};

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RainScore {
    #[serde(default)]
    pub engine: RainEngine,
    #[serde(default)]
    pub hybrid: HybridSettings,
    pub project_title: String,
    pub duration_seconds: f64,
    pub target_lufs: f64,
    #[serde(default)]
    pub smart_gain: bool,
    #[serde(default)]
    pub selected_assets: Assets,
    automation_keyframes: Vec<Keyframe>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assets {
    pub close_surface: Option<CloseSurface>,
    pub space_acoustics: Option<SpaceAcoustics>,
    pub distant_bed: Option<DistantBed>,
    #[serde(default)]
    pub rare_events: Vec<RareEvent>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseSurface {
    pub file: String,
    pub mode: SurfaceMode,
    pub granular_mix: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceMode {
    HybridIrPlusGranular,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceAcoustics {
    pub ir_file: Option<String>,
    pub ambient_stem: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistantBed {
    pub spectral_dna_source: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RareEvent {
    pub file: String,
    pub window_seconds: [f64; 2],
    pub max_occurrences: u32,
    pub lowpass_hz: f64,
    pub gain_db: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rainfall {
    pub density: f64,
    pub intensity: f64,
    pub wetness: f64,
    pub distance: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spectral {
    pub mass: [f64; 2],
    pub strength: [f64; 2],
    pub presence: [f64; 2],
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub blend: f64,
    pub drops: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Keyframe {
    time_sec: f64,
    rainfall: Rainfall,
    spectral: Spectral,
    environment: Environment,
}

#[derive(Debug, Clone, Copy)]
pub struct RainControls {
    pub rainfall: Rainfall,
    pub spectral: Spectral,
    pub environment: Environment,
}

#[derive(Serialize)]
pub struct ScoreSummary<'a> {
    engine: RainEngine,
    project_title: &'a str,
    duration_seconds: f64,
    target_lufs: f64,
    smart_gain: bool,
    keyframes: usize,
    referenced_assets: usize,
}

impl Assets {
    pub fn paths(&self) -> Vec<&str> {
        let mut paths = Vec::new();
        if let Some(close) = &self.close_surface {
            paths.push(close.file.as_str());
        }
        if let Some(space) = &self.space_acoustics {
            paths.extend(space.ir_file.as_deref());
            paths.push(space.ambient_stem.as_str());
        }
        if let Some(distant) = &self.distant_bed {
            paths.push(distant.spectral_dna_source.as_str());
        }
        paths.extend(self.rare_events.iter().map(|event| event.file.as_str()));
        paths
    }
}

impl RainScore {
    pub fn engine_document(json: &str) -> Result<serde_json::Value> {
        ensure!(json.len() <= 1024 * 1024, "Partitura acima de 1 MiB.");
        let document: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .context("Partitura JSON inválida")?;
        Ok(scene_serializer::engine_document(&document)?.unwrap_or(document))
    }

    pub fn parse(json: &str) -> Result<Self> {
        let score: Self = serde_json::from_value(Self::engine_document(json)?)
            .context("Campos inválidos na partitura")?;
        ensure!(
            !score.project_title.trim().is_empty(),
            "Informe project_title."
        );
        ensure!(
            (1.0..=86400.0).contains(&score.duration_seconds),
            "Duração de 1 segundo a 24 horas."
        );
        ensure!(
            (-35.0..=-8.0).contains(&score.target_lufs),
            "target_lufs deve ficar entre -35 e -8."
        );
        let keys = &score.automation_keyframes;
        ensure!(
            matches!(keys.first(), Some(key) if key.time_sec == 0.0),
            "O primeiro keyframe deve começar em 0."
        );
        for (index, key) in keys.iter().enumerate() {
            ensure!(
                key.time_sec <= score.duration_seconds
                    && (index == 0 || key.time_sec > keys[index - 1].time_sec),
                "Keyframe {} fora da duração ou com tempo fora de ordem.",
                index + 1
            );
            ensure!(
                key.values()[..11]
                    .iter()
                    .all(|value| (0.0..=1.0).contains(value))
                    && (-1.0..=1.0).contains(&key.environment.blend),
                "Keyframe {}: blend deve estar entre -1 e 1 e os demais parâmetros entre 0 e 1.",
                index + 1
            );
        }
        if score.engine == RainEngine::Hybrid {
            score.hybrid.validate(score.duration_seconds)?;
            ensure!(
                score.selected_assets.rare_events.len() <= 8,
                "Use até oito fontes de eventos raros."
            );
        }
        for path in score.selected_assets.paths().into_iter().chain(
            score
                .hybrid
                .ir_changes
                .iter()
                .map(|change| change.file.as_str()),
        ) {
            ensure!(
                !path.contains(':')
                    && !path.contains('\0')
                    && path
                        .split(['/', '\\'])
                        .all(|part| !matches!(part, "" | "." | "..")),
                "Use caminhos relativos ao acervo para os arquivos: {path}"
            );
        }
        if let Some(close) = &score.selected_assets.close_surface {
            ensure!(
                (0.0..=1.0).contains(&close.granular_mix),
                "granular_mix deve estar entre 0 e 1."
            );
        }
        for event in &score.selected_assets.rare_events {
            let [start, end] = event.window_seconds;
            ensure!(
                0.0 <= start
                    && start < end
                    && end <= score.duration_seconds
                    && (20.0..=20000.0).contains(&event.lowpass_hz)
                    && (-80.0..=0.0).contains(&event.gain_db),
                "Janela, frequência ou ganho inválido para {}.",
                event.file
            );
        }
        Ok(score)
    }

    pub fn summary(&self) -> ScoreSummary<'_> {
        ScoreSummary {
            engine: self.engine,
            project_title: &self.project_title,
            duration_seconds: self.duration_seconds,
            target_lufs: self.target_lufs,
            smart_gain: self.smart_gain,
            keyframes: self.automation_keyframes.len(),
            referenced_assets: self.selected_assets.paths().len(),
        }
    }

    pub fn keyframe_times(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        self.automation_keyframes.iter().map(|key| key.time_sec)
    }

    pub fn controls_at(&self, seconds: f64) -> RainControls {
        let keys = &self.automation_keyframes;
        let next = keys.partition_point(|key| key.time_sec <= seconds);
        let left = &keys[next.saturating_sub(1)];
        let mut values = left.values();
        if next > 0 && next < keys.len() {
            let right = &keys[next];
            let t = (seconds - left.time_sec) / (right.time_sec - left.time_sec);
            // Hermite cúbica com tangentes nulas. Respeita os limites dos pads sem overshoot.
            let weight = t * t * (3.0 - 2.0 * t);
            for (value, goal) in values.iter_mut().zip(right.values()) {
                *value += (goal - *value) * weight;
            }
        }
        let [density, intensity, wetness, distance, mx, my, sx, sy, px, py, drops, blend] = values;
        RainControls {
            rainfall: Rainfall {
                density,
                intensity,
                wetness,
                distance,
            },
            spectral: Spectral {
                mass: [mx, my],
                strength: [sx, sy],
                presence: [px, py],
            },
            environment: Environment { drops, blend },
        }
    }
}

impl Keyframe {
    fn values(self) -> [f64; 12] {
        let Rainfall {
            density,
            intensity,
            wetness,
            distance,
        } = self.rainfall;
        let Spectral {
            mass: [mx, my],
            strength: [sx, sy],
            presence: [px, py],
        } = self.spectral;
        [
            density,
            intensity,
            wetness,
            distance,
            mx,
            my,
            sx,
            sy,
            px,
            py,
            self.environment.drops,
            self.environment.blend,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabana_e_automacao_sem_overshoot() {
        let json = include_str!("../../config/partitura-cabana.v6.json");
        let score = RainScore::parse(json).unwrap();
        assert_eq!(score.duration_seconds, 36000.0);
        assert_eq!(score.selected_assets.paths().len(), 5);
        assert!((score.controls_at(1800.0).rainfall.density - 0.5).abs() < 1e-9);
        assert_eq!(score.controls_at(3600.0).rainfall.density, 0.78);
        assert_eq!(score.controls_at(36000.0).rainfall.density, 0.18);
        assert!(RainScore::parse(&json.replace("pastas/telhados/", "../")).is_err());
        assert!(RainScore::parse(&json.replace("\"time_sec\": 3600", "\"time_sec\": 0")).is_err());
    }
}
