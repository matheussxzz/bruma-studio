use super::Spectral;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RainEngine {
    #[default]
    Procedural,
    Hybrid,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Position {
    pub width: f64,
    pub pan: f64,
}

impl Default for Position {
    fn default() -> Self {
        Self {
            width: 1.0,
            pan: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Master {
    pub high_pass_hz: f64,
    pub low_pass_hz: f64,
    pub slope_db_oct: u8,
    pub volume_db: f64,
}

impl Default for Master {
    fn default() -> Self {
        Self {
            high_pass_hz: 24.0,
            low_pass_hz: 18_000.0,
            slope_db_oct: 12,
            volume_db: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotName {
    Close,
    Space,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrChange {
    pub at_seconds: f64,
    pub slot: SlotName,
    pub file: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HybridSettings {
    pub seed: Option<u64>,
    pub close: Position,
    pub distant: Position,
    pub space: Position,
    pub distant_spectral: Option<Spectral>,
    pub master: Master,
    pub ir_changes: Vec<IrChange>,
}

impl HybridSettings {
    pub(super) fn validate(&self, duration: f64) -> Result<()> {
        for pos in [self.close, self.distant, self.space] {
            ensure!(
                (0.0..=2.0).contains(&pos.width) && (-1.0..=1.0).contains(&pos.pan),
                "Width deve ficar entre 0 e 2 e pan entre -1 e 1."
            );
        }
        if let Some(settings) = self.distant_spectral {
            ensure!(
                settings
                    .mass
                    .into_iter()
                    .chain(settings.strength)
                    .chain(settings.presence)
                    .all(|v| (0.0..=1.0).contains(&v)),
                "Os controles espectrais de Distant devem ficar entre 0 e 1."
            );
        }
        let master = self.master;
        ensure!(
            (20.0..=2000.0).contains(&master.high_pass_hz)
                && (500.0..=20000.0).contains(&master.low_pass_hz)
                && master.high_pass_hz < master.low_pass_hz
                && matches!(master.slope_db_oct, 12 | 24)
                && (-36.0..=12.0).contains(&master.volume_db),
            "Filtros GLOBAL ou volume inválidos. HPF deve ficar abaixo de LPF e a inclinação deve ser 12 ou 24 dB/oitava."
        );
        ensure!(self.ir_changes.len() <= 8, "Use até oito trocas de IR.");
        let mut last = [-1.0; 2];
        for change in &self.ir_changes {
            let i = match change.slot {
                SlotName::Close => 0,
                SlotName::Space => 1,
            };
            ensure!(
                (0.0..duration).contains(&change.at_seconds)
                    && change.at_seconds >= last[i] + 0.1,
                "Trocas de IR por slot devem estar em ordem, dentro da partitura e separadas por 100 ms."
            );
            last[i] = change.at_seconds;
        }
        Ok(())
    }
}
