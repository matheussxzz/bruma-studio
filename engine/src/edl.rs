//! Contrato canônico `AudionStudioEDL` v4.0.0 (retrocompatível com v1.0.0 e v3.0.0) e validação estrita.

use anyhow::{bail, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

/// Intervalo do fader de faixa. Não altera limites da composição ou da automação.
/// Ganhos finais aceitos num projeto salvo. O teto acompanha os +36 dB de `estimate_calibration_gain`.
pub const CALIBRATION_GAIN: std::ops::RangeInclusive<f64> = 0.05..=64.0;
pub const TRACK_GAIN_MIN_DB: f64 = -48.0;
pub const TRACK_GAIN_MAX_DB: f64 = 12.0;
/// Teto da timeline. A composição automática continua em até 16 camadas.
pub const MAX_TRACKS: usize = 24;

pub fn validate_track_gain(track: &Track) -> Result<()> {
    if !(TRACK_GAIN_MIN_DB..=TRACK_GAIN_MAX_DB).contains(&track.gain_db) {
        bail!(
            "Ganho da faixa '{}' fora do intervalo de {TRACK_GAIN_MIN_DB} a +{TRACK_GAIN_MAX_DB} dB.",
            track.name
        );
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AutomationPoint {
    pub time_sec: f64,
    pub gain_db: f64,
    /// Reta até o próximo ponto. Sem ele, a curva é suave (cosseno), como sempre foi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<bool>,
}

/// Ponto de automação espacial v4: posição estéreo (-1 esquerda .. +1 direita) no tempo.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PanPoint {
    pub time_sec: f64,
    pub pan: f64,
    /// Reta até o próximo ponto. Sem ele, a curva é suave (cosseno), como sempre foi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<bool>,
}

/// Ponto de automação de distância v4: 0 = colado ao ouvinte, 1 = bem distante
/// (o motor converte em perda de agudos + atenuação suave, como um som que se afasta).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DistancePoint {
    pub time_sec: f64,
    pub distance: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TonePoint {
    pub time_sec: f64,
    /// Pares normalizados de frequência e ganho, em ordem grave, média e aguda.
    pub bands: [[f64; 2]; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum RemixMode {
    #[serde(rename = "Audition_Seamless_Remix")]
    AuditionSeamlessRemix,
    #[serde(rename = "SubSlice_Shuffle")]
    SubSliceShuffle,
    #[serde(rename = "OneShot_Event")]
    OneShotEvent,
    #[serde(rename = "Direct")]
    Direct,
    SourceLoop,
    /// Remontagem: pedaços curtos tirados de pontos sorteados da gravação inteira e
    /// costurados com crossfade, sem nunca repetir a mesma sequência. Uma gravação de
    /// 30 s vira horas de camada contínua que não é loop.
    #[serde(rename = "Texture_Weave")]
    TextureWeave,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossfadeCurve {
    #[serde(rename = "equal_power")]
    EqualPower,
    #[serde(rename = "linear")]
    Linear,
    #[serde(rename = "s_curve")]
    SCurve,
    #[serde(rename = "logarithmic")]
    Logarithmic,
}

/// O que a pessoa ajustou à mão num clipe. Sem ele, valem as rampas automáticas.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ClipEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_out_sec: Option<f64>,
    /// Curvatura das rampas: -1 = começa rápido, 0 = reta, 1 = começa devagar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in_curve: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_out_curve: Option<f64>,
    /// Emenda com o clipe anterior: curva e duração.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_curve: Option<CrossfadeCurve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join_sec: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan_points: Option<Vec<PanPoint>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlaybackTrim {
    pub origin_id: String,
    pub offset_sec: f64,
    pub duration_sec: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Segment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_trim: Option<PlaybackTrim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<ClipEdit>,
    pub segment_id: String,
    pub source_clip_id: String,
    pub source_start_sec: f64,
    pub source_end_sec: f64,
    pub timeline_start_sec: f64,
    pub timeline_end_sec: f64,
    pub remix_mode: RemixMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_slice_range_sec: Option<[f64; 2]>,
    pub crossfade_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition_in_crossfade_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crossfade_curve: Option<CrossfadeCurve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_crossing_snap_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment_seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slack_variation_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub micro_pitch_cents_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub micro_gain_db_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perlin_intensity_mod: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automation_points: Option<Vec<AutomationPoint>>,
    /// Etapa 3: trecho "casa" da gravação neste ato. A remontagem tira ~80% dos pedaços
    /// daqui e o resto da gravação inteira, para cada ato ter um caráter próprio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_window_sec: Option<[f64; 2]>,
    /// Etapa 3: largura do estéreo neste ato (1 = original, <1 mais estreito/distante).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stereo_width: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Eq3Band {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mid_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_hz: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DspChain {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highpass_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lowpass_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anti_hiss_air_shelf_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de_harsh_band_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de_harsh_cut_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downward_expander_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_3band: Option<Eq3Band>,
    // Efeitos Nativos v2.0.0 (Imersão Chuva & Natureza)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb_mix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb_room_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb_damping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_occlusion_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stereo_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_autopan_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_autopan_depth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tape_warmth_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de_clicker_enabled: Option<bool>,
    // Controles de bypass individuais & pre-delay v3.0.0
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bypass_all: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occlusion_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb_pre_delay_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stereo_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warmth_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autopan_enabled: Option<bool>,
    // Narrativa espacial & movimento lento v4.0.0 (função pura do tempo: prévia == render)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan_automation: Option<Vec<PanPoint>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_automation: Option<Vec<DistancePoint>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone_automation: Option<Vec<TonePoint>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slow_drift_enabled: Option<bool>,
    /// Profundidade máxima da inclinação espectral lenta (dB, 0..4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slow_drift_depth_db: Option<f64>,
    /// Seed das fases dos LFOs lentos (10–40 min) desta faixa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slow_drift_seed: Option<u64>,
    /// Trovão: a distância também muda o timbre (ar, reverb e calor grave), não só o nível.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunder_distance_tone: Option<bool>,
    /// Trovão seguro para dormir: arredonda estalos secos (1,2–6 kHz) e mantém o ronco grave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_safe_thunder: Option<bool>,
    /// Reverb de convolução: um espaço pronto ou o nome de um `.wav` da pasta `IRs`. Sem ele,
    /// vale o reverb natural do programa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_preset: Option<String>,
    /// O que os atos da narrativa fazem com esta faixa (somado aos ajustes fixos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_automation: Option<Vec<ScenePoint>>,
    /// Parâmetros que a pessoa mexeu: "Limpar som" não muda estes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_locked: Option<Vec<String>>,
}

/// Janela, largura e distância num instante da narrativa.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScenePoint {
    pub time_sec: f64,
    /// Pontos percentuais a mais no simulador de janela (-100..100).
    pub occlusion_pct: f64,
    /// Multiplica a largura estéreo (0..2; 1 = sem mudança).
    pub width: f64,
    /// Somado à distância (-1..1).
    pub distance: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum TrackRole {
    #[serde(rename = "base_ambience")]
    BaseAmbience,
    #[serde(rename = "secondary_texture")]
    SecondaryTexture,
    #[serde(rename = "event_drama")]
    EventDrama,
    #[serde(rename = "sub_room_tone")]
    SubRoomTone,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ColorToken {
    #[serde(rename = "rain_blue")]
    RainBlue,
    #[serde(rename = "heavy_rain_indigo")]
    HeavyRainIndigo,
    #[serde(rename = "wind_teal")]
    WindTeal,
    #[serde(rename = "thunder_amber")]
    ThunderAmber,
    #[serde(rename = "nature_sage")]
    NatureSage,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub role: TrackRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_token: Option<ColorToken>,
    pub gain_db: f64,
    pub pan: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mute: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solo: Option<bool>,
    /// Respiração orgânica: o volume deriva até ±1,5 dB em ciclos de 6 a 18 min (`dsp::meander_db`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meander: Option<bool>,
    /// Envelope de volume da faixa inteira, somado ao fader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_automation: Option<Vec<AutomationPoint>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dsp_chain: Option<DspChain>,
    pub segments: Vec<Segment>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ChapterMarker {
    pub time_sec: f64,
    pub label: String,
    pub highlight_audition: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BedKind {
    /// Rosa: -3 dB por oitava.
    Pink,
    /// Marrom: -6 dB por oitava.
    Brown,
    /// Marrom só entre 40 e 300 Hz.
    WarmSub,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct AcousticBed {
    pub kind: BedKind,
    /// Volume em relação ao alvo LUFS (-36 a -16).
    pub level_db: f64,
}

/// Dois tons puros, um em cada ouvido, só no começo do vídeo.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct BinauralSleep {
    pub enabled: bool,
    pub carrier_hz: f64,
    pub beat_hz: f64,
    /// Volume em relação ao alvo LUFS (-36 a -24).
    pub level_db: f64,
    pub duration_min: f64,
}

impl Default for BinauralSleep {
    fn default() -> Self {
        Self { enabled: false, carrier_hz: 136.1, beat_hz: 2.0, level_db: -30.0, duration_min: 40.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Edl {
    pub schema_version: String,
    pub project_id: String,
    pub uniqueness_seed: u64,
    pub total_duration_sec: u64,
    pub sample_rate: u32,
    pub target_lufs: f64,
    pub true_peak_max_dbtp: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_calibration_gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensation: Option<String>,
    /// Modo fone v4: crossfeed binaural leve (ITD + sombra de cabeça) no master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headphone_binaural: Option<bool>,
    /// Modo fone em estilo BS2B, com atraso entre os ouvidos nas camadas deslocadas. Sem ele,
    /// vale o crossfeed antigo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headphone_bs2b: Option<bool>,
    /// Cama contínua de ruído por baixo da chuva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acoustic_bed: Option<AcousticBed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binaural_sleep: Option<BinauralSleep>,
    /// Decisões criativas geradas para ESTE vídeo (nunca um template fixo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creative_brief: Option<crate::creative::CreativeBrief>,
    /// v5.1: correção suave de volume ao longo do vídeo (Nivelador), em dB no tempo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_automation: Option<Vec<AutomationPoint>>,
    /// v5.1: graves abaixo desta frequência somados em mono (segurança de fase).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass_mono_hz: Option<f64>,
    pub tracks: Vec<Track>,
    pub chapter_markers: Vec<ChapterMarker>,
    /// Marcadores de trabalho da pessoa. Não são atos: ficam fora dos capítulos e da originalidade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_markers: Option<Vec<ChapterMarker>>,
}

impl Edl {
    /// Tira cama e batida binaural: são do vídeo inteiro, não podem entrar em cada camada separada.
    pub fn without_sleep_layers(mut self) -> Self {
        (self.acoustic_bed, self.binaural_sleep) = (None, None);
        self
    }
}

fn valid_clip_id(id: &str) -> bool {
    if !id.starts_with("clip_") {
        return false;
    }
    let hex = &id[5..];
    (8..=32).contains(&hex.len()) && hex.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn valid_track_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id
            .chars()
            .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'))
}

fn valid_gain_points(points: Option<&[AutomationPoint]>) -> bool {
    points.is_none_or(|points| points.len() <= 2000
        && points.iter().all(|p| p.time_sec.is_finite() && p.time_sec >= 0.0 && (-60.0..=24.0).contains(&p.gain_db))
        && points.windows(2).all(|w| w[0].time_sec <= w[1].time_sec))
}

/// Valida o contrato estrito + invariantes semânticas de segurança/áudio.
/// Se `db_path` for informado, verifica também se todo `source_clip_id` existe no catálogo.
pub fn validate_edl(edl: &mut Edl, db_path: Option<&Path>) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    if !matches!(edl.schema_version.as_str(), "1.0.0" | "3.0.0" | "4.0.0") {
        bail!("schema_version inválido: esperado '1.0.0', '3.0.0' ou '4.0.0'");
    }
    if edl.user_markers.as_ref().is_some_and(|marks| marks.len() > 1000 || marks.iter().any(|m| !m.time_sec.is_finite() || m.time_sec < 0.0 || m.label.chars().count() > 120)) {
        bail!("Marcador inválido na timeline.");
    }
    if edl.uniqueness_seed < 1 {
        bail!("uniqueness_seed deve ser >= 1");
    }
    if !(60..=86400).contains(&edl.total_duration_sec) {
        bail!("total_duration_sec fora do limite [60..86400]");
    }
    if edl.sample_rate != 44100 && edl.sample_rate != 48000 {
        bail!("sample_rate deve ser 44100 ou 48000");
    }
    if !(-28.0..=-10.0).contains(&edl.target_lufs) {
        bail!("target_lufs deve estar entre -28.0 e -10.0");
    }
    if !(-3.0..=-0.5).contains(&edl.true_peak_max_dbtp) {
        bail!("true_peak_max_dbtp deve estar entre -3.0 e -0.5");
    }
    if let Some(g) = edl.cached_calibration_gain {
        if !g.is_finite() || !CALIBRATION_GAIN.contains(&g) {
            bail!("cached_calibration_gain fora de [0.05..64.0]");
        }
    }
    if edl.acoustic_bed.is_some_and(|bed| !(-36.0..=-16.0).contains(&bed.level_db)) {
        bail!("acoustic_bed.level_db deve estar entre -36 e -16");
    }
    if let Some(sleep) = &edl.binaural_sleep {
        if !(110.0..=180.0).contains(&sleep.carrier_hz) || !(0.25..=4.0).contains(&sleep.beat_hz)
            || !(-36.0..=-24.0).contains(&sleep.level_db) || !(5.0..=45.0).contains(&sleep.duration_min)
        {
            bail!("binaural_sleep inválido: portadora 110..180 Hz, batida 0,25..4 Hz, volume -36..-24 dB, duração 5..45 min");
        }
    }
    if edl.tracks.is_empty() || edl.tracks.len() > MAX_TRACKS {
        bail!("tracks deve ter entre 1 e {MAX_TRACKS} faixas");
    }

    let conn = match db_path {
        Some(p) if p.exists() => Some(Connection::open(p)?),
        _ => None,
    };

    for trk in &mut edl.tracks {
        if !valid_track_id(&trk.id) {
            bail!("id de faixa inválido: '{}'", trk.id);
        }
        validate_track_gain(trk)?;
        if !(-1.0..=1.0).contains(&trk.pan) {
            bail!("pan da faixa '{}' fora de [-1.0..+1.0]", trk.id);
        }
        if let Some(dsp) = &trk.dsp_chain {
            if let Some(eq) = &dsp.eq_3band {
                for (value, min, max) in [
                    (eq.low_hz, 50.0, 360.0),
                    (eq.mid_hz, 400.0, 4000.0),
                    (eq.high_hz, 4500.0, 16000.0),
                ] {
                    if value.is_some_and(|hz| !(min..=max).contains(&hz)) {
                        bail!("frequência da banda de EQ fora de [{min}..{max}] Hz");
                    }
                }
            }
            if dsp.distance_offset.is_some_and(|offset| !(-1.0..=1.0).contains(&offset)) {
                bail!("distance_offset fora de [-1..1]");
            }
            if let Some(hp) = dsp.highpass_hz {
                if !(20.0..=500.0).contains(&hp) {
                    bail!("highpass_hz fora de [20..500]");
                }
            }
            if let Some(lp) = dsp.lowpass_hz {
                if !(100.0..=20000.0).contains(&lp) {
                    bail!("lowpass_hz fora de [100..20000]");
                }
            }
            if let Some(sh) = dsp.anti_hiss_air_shelf_db {
                if !(-6.0..=0.0).contains(&sh) {
                    bail!("anti_hiss_air_shelf_db fora de [-6.0..0.0]");
                }
            }
            if let Some(v) = dsp.reverb_mix {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    bail!("reverb_mix fora de [0.0..1.0]");
                }
            }
            if let Some(v) = dsp.reverb_room_size {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    bail!("reverb_room_size fora de [0.0..1.0]");
                }
            }
            if let Some(v) = dsp.reverb_damping {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    bail!("reverb_damping fora de [0.0..1.0]");
                }
            }
            if let Some(v) = dsp.reverb_pre_delay_ms {
                if !v.is_finite() || !(0.0..=60.0).contains(&v) {
                    bail!("reverb_pre_delay_ms fora de [0.0..60.0]");
                }
            }
            if let Some(v) = dsp.window_occlusion_pct {
                if !v.is_finite() || !(0.0..=100.0).contains(&v) {
                    bail!("window_occlusion_pct fora de [0.0..100.0]");
                }
            }
            if let Some(v) = dsp.stereo_width {
                if !v.is_finite() || !(0.0..=2.0).contains(&v) {
                    bail!("stereo_width fora de [0.0..2.0]");
                }
            }
            if let Some(v) = dsp.wind_autopan_hz {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    bail!("wind_autopan_hz fora de [0.0..1.0]");
                }
            }
            if let Some(v) = dsp.wind_autopan_depth {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    bail!("wind_autopan_depth fora de [0.0..1.0]");
                }
            }
            if let Some(v) = dsp.tape_warmth_pct {
                if !v.is_finite() || !(0.0..=100.0).contains(&v) {
                    bail!("tape_warmth_pct fora de [0.0..100.0]");
                }
            }
            if let Some(v) = dsp.slow_drift_depth_db {
                if !v.is_finite() || !(0.0..=4.0).contains(&v) {
                    bail!("slow_drift_depth_db fora de [0.0..4.0]");
                }
            }
            if let Some(pts) = &dsp.pan_automation {
                if pts.len() > 512 {
                    bail!("pan_automation com mais de 512 pontos");
                }
                if pts.iter().any(|p| !p.time_sec.is_finite() || p.time_sec < 0.0 || !(-1.0..=1.0).contains(&p.pan)) {
                    bail!("pan_automation com ponto inválido (pan em [-1..1], tempo >= 0)");
                }
                if pts.windows(2).any(|w| w[1].time_sec < w[0].time_sec) {
                    bail!("pan_automation precisa estar em ordem crescente de tempo");
                }
            }
            if let Some(points) = &dsp.tone_automation {
                if points.len() > 128
                    || points.iter().any(|p| !(0.0..=edl.total_duration_sec as f64).contains(&p.time_sec)
                        || p.bands.iter().flatten().any(|v| !(0.0..=1.0).contains(v)))
                    || points.windows(2).any(|pair| pair[0].time_sec >= pair[1].time_sec)
                {
                    bail!("Automação tonal do Designer inválida.");
                }
            }
            if dsp.ir_preset.as_deref().is_some_and(|name| !crate::convolution::valid_ir_name(name)) {
                bail!("ir_preset inválido: use só o nome, sem pasta");
            }
            if let Some(points) = &dsp.scene_automation {
                if points.len() > 512
                    || points.iter().any(|p| !p.time_sec.is_finite() || p.time_sec < 0.0
                        || !(-100.0..=100.0).contains(&p.occlusion_pct) || !(0.0..=2.0).contains(&p.width)
                        || !(-1.0..=1.0).contains(&p.distance))
                    || points.windows(2).any(|w| w[1].time_sec < w[0].time_sec)
                {
                    bail!("scene_automation inválida");
                }
            }
            if let Some(pts) = &dsp.distance_automation {
                if pts.len() > 512 {
                    bail!("distance_automation com mais de 512 pontos");
                }
                if pts.iter().any(|p| !p.time_sec.is_finite() || p.time_sec < 0.0 || !(0.0..=1.0).contains(&p.distance)) {
                    bail!("distance_automation com ponto inválido (distância em [0..1], tempo >= 0)");
                }
                if pts.windows(2).any(|w| w[1].time_sec < w[0].time_sec) {
                    bail!("distance_automation precisa estar em ordem crescente de tempo");
                }
            }
        }

        if !valid_gain_points(trk.gain_automation.as_deref()) {
            bail!("Envelope de volume inválido na faixa '{}'.", trk.name);
        }
        for seg in &mut trk.segments {
            if let Some(edit) = &seg.edit {
                let span = seg.timeline_end_sec - seg.timeline_start_sec;
                let fades = edit.fade_in_sec.unwrap_or(0.0) + edit.fade_out_sec.unwrap_or(0.0);
                if [edit.fade_in_sec, edit.fade_out_sec].into_iter().flatten().any(|v| !v.is_finite() || v < 0.0) || fades > span + 0.01
                    || [edit.fade_in_curve, edit.fade_out_curve].into_iter().flatten().any(|v| !(-1.0..=1.0).contains(&v))
                    || edit.join_sec.is_some_and(|v| !(0.02..=1800.0).contains(&v))
                    || edit.pan_points.as_ref().is_some_and(|points| points.len() > 512
                        || points.iter().any(|p| !p.time_sec.is_finite() || p.time_sec < 0.0 || !(-1.0..=1.0).contains(&p.pan))
                        || points.windows(2).any(|w| w[1].time_sec < w[0].time_sec))
                {
                    bail!("Rampa, emenda ou pan inválido no clipe {}", seg.segment_id);
                }
            }
            if !valid_clip_id(&seg.source_clip_id) {
                bail!(
                    "source_clip_id inválido ou contendo path bloqueado: '{}'",
                    seg.source_clip_id
                );
            }
            if seg.source_start_sec < 0.0 || seg.source_end_sec <= seg.source_start_sec {
                bail!("janela de origem inválida no segmento {}", seg.segment_id);
            }
            if seg.timeline_start_sec < 0.0
                || seg.timeline_end_sec <= seg.timeline_start_sec
                || seg.timeline_end_sec > edl.total_duration_sec as f64 + 0.5
            {
                bail!("janela na timeline inválida no segmento {}", seg.segment_id);
            }
            if !(20..=15000).contains(&seg.crossfade_ms) {
                bail!("crossfade_ms fora de [20..15000] em {}", seg.segment_id);
            }
            if let Some([min_s, max_s]) = seg.sub_slice_range_sec {
                if !min_s.is_finite()
                    || !max_s.is_finite()
                    || min_s < 1.0
                    || max_s > 180.0
                    || min_s > max_s
                {
                    bail!(
                        "sub_slice_range_sec inválido em {} (esperado [1.0..180.0])",
                        seg.segment_id
                    );
                }
            }
            if matches!(seg.remix_mode, RemixMode::AuditionSeamlessRemix | RemixMode::SubSliceShuffle)
                && (seg.source_end_sec - seg.source_start_sec) < 8.0
            {
                bail!(
                    "segmento de remix '{}' precisa ter trecho fonte >= 8s para evitar loop mecânico",
                    seg.segment_id
                );
            }

            if let Some(trim) = &seg.playback_trim {
                if trim.origin_id.is_empty() || trim.origin_id.len() > 180
                    || !trim.offset_sec.is_finite() || !trim.duration_sec.is_finite()
                    || trim.offset_sec < 0.0 || !(0.001..=86400.5).contains(&trim.duration_sec)
                    || trim.offset_sec + seg.timeline_end_sec - seg.timeline_start_sec > trim.duration_sec + 0.002
                    || seg.remix_mode == RemixMode::Direct
                {
                    bail!("Janela de reprodução inválida no clipe cortado.");
                }
            }
            if seg.remix_mode == RemixMode::Direct {
                let src = seg.source_end_sec - seg.source_start_sec;
                let placed = seg.timeline_end_sec - seg.timeline_start_sec;
                if !src.is_finite() || !placed.is_finite() || (src - placed).abs() > 0.001 {
                    bail!("O clipe mesclado precisa manter a duração da sua janela-fonte.");
                }
                if let Some(db) = db_path {
                    let wave = crate::clip_bounce::open_project_audio(db, &edl.project_id, &seg.source_clip_id)?;
                    if seg.source_end_sec > wave.duration() + 0.001 {
                        bail!("A edição excede o fim do clipe mesclado.");
                    }
                }
                continue;
            }

            if let Some(c) = &conn {
                let dur: Option<f64> = c
                    .query_row(
                        "SELECT duration_sec FROM vfx_files WHERE clip_id = ?1",
                        [&seg.source_clip_id],
                        |row| row.get(0),
                    )
                    .ok();
                match dur {
                    None => bail!(
                        "source_clip_id '{}' não encontrado no catálogo local",
                        seg.source_clip_id
                    ),
                    Some(max_d) => {
                        if seg.source_end_sec > max_d + 0.05 {
                            if seg.source_start_sec + 8.0 <= max_d {
                                warnings.push(format!(
                                    "segmento {} ajustado source_end_sec de {:.2}s para {:.2}s",
                                    seg.segment_id, seg.source_end_sec, max_d
                                ));
                                seg.source_end_sec = max_d;
                            } else {
                                bail!(
                                    "source_end_sec ({:.2}s) excede duração do clipe {} ({:.2}s)",
                                    seg.source_end_sec,
                                    seg.source_clip_id,
                                    max_d
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(warnings)
}

pub fn compute_edl_diff(old: Option<&Edl>, new: &Edl) -> String {
    let Some(prev) = old else {
        let segs: usize = new.tracks.iter().map(|t| t.segments.len()).sum();
        return format!(
            "Nova composição: {} faixas, {} segmentos, {} marcadores, duração {}s.",
            new.tracks.len(),
            segs,
            new.chapter_markers.len(),
            new.total_duration_sec
        );
    };

    let prev_ids: HashSet<&str> = prev.tracks.iter().map(|t| t.id.as_str()).collect();
    let new_ids: HashSet<&str> = new.tracks.iter().map(|t| t.id.as_str()).collect();
    let added = new_ids.difference(&prev_ids).count();
    let removed = prev_ids.difference(&new_ids).count();
    let seg_prev: usize = prev.tracks.iter().map(|t| t.segments.len()).sum();
    let seg_new: usize = new.tracks.iter().map(|t| t.segments.len()).sum();
    format!(
        "+{} faixa(s), -{} faixa(s), segmentos: {} → {}, seed {} → {}",
        added,
        removed,
        seg_prev,
        seg_new,
        prev.uniqueness_seed,
        new.uniqueness_seed
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample_edl() -> Edl {
        Edl {
            schema_version: "1.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            uniqueness_seed: 123456,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            sensation: None,
            tracks: vec![Track {
                id: "trk_rain_window".into(),
                name: "Chuva na Janela".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: -1.5,
                pan: 0.0,
                mute: Some(false),
                solo: Some(false), meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: "seg_1".into(),
                    source_clip_id: "clip_0123456789abcdef".into(),
                    source_start_sec: 0.0,
                    source_end_sec: 30.0,
                    timeline_start_sec: 0.0,
                    timeline_end_sec: 14400.0,
                    remix_mode: RemixMode::AuditionSeamlessRemix,
                    sub_slice_range_sec: Some([5.0, 12.0]),
                    crossfade_ms: 350,
                    transition_in_crossfade_ms: None,
                    crossfade_curve: Some(CrossfadeCurve::EqualPower),
                    zero_crossing_snap_ms: Some(12),
                    segment_seed: Some(99),
                    slack_variation_pct: Some(65.0),
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: Some(true),
                    automation_points: None,
                }],
            }],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        }
    }

    /// Mesmas regras do aparar da timeline (clipEdits.ts trimClip/withDuration, 6.11.36).
    #[test]
    fn trimmed_clips_from_the_timeline_are_valid() {
        let mut e = sample_edl();
        let seg = &mut e.tracks[0].segments[0];
        // borda esquerda de som recriado: vira janela de reprodução sobre a origem
        seg.playback_trim = Some(PlaybackTrim { origin_id: "seg_1".into(), offset_sec: 600.0, duration_sec: 14400.0 });
        seg.timeline_start_sec = 600.0;
        // borda direita para trás e duração final menor
        seg.timeline_end_sec = 7200.0;
        e.total_duration_sec = 7200;
        assert!(validate_edl(&mut e, None).is_ok());
        // esticar além da origem é recusado, como o limite da interface
        e.tracks[0].segments[0].timeline_end_sec = 7200.0 + 1.0;
        e.total_duration_sec = 36000;
        e.tracks[0].segments[0].playback_trim.as_mut().unwrap().duration_sec = 6600.0;
        assert!(validate_edl(&mut e, None).is_err());

        let mut d = sample_edl();
        let seg = &mut d.tracks[0].segments[0];
        seg.remix_mode = RemixMode::Direct;
        seg.sub_slice_range_sec = None;
        seg.source_start_sec = 10.0; seg.source_end_sec = 40.0;
        seg.timeline_start_sec = 100.0; seg.timeline_end_sec = 130.0;
        // aparar a direita em 5 s move fonte e timeline juntas
        seg.source_end_sec -= 5.0; seg.timeline_end_sec -= 5.0;
        // aparar a esquerda em 3 s idem
        seg.source_start_sec += 3.0; seg.timeline_start_sec += 3.0;
        assert!(validate_edl(&mut d, None).is_ok());
    }

    #[test]
    fn old_chains_still_open_and_the_schema_lists_every_effect() {
        let old: DspChain = serde_json::from_str(r#"{"reverb_mix":0.2,"window_occlusion_pct":40,"slow_drift_seed":7}"#).unwrap();
        assert_eq!((old.ir_preset.as_ref(), old.scene_automation.as_ref()), (None, None));
        assert!(!serde_json::to_string(&old).unwrap().contains("ir_preset"));
        let new = DspChain { ir_preset: Some("vale_aberto".into()), sleep_safe_thunder: Some(true), thunder_distance_tone: Some(true),
            scene_automation: Some(vec![ScenePoint { time_sec: 0.0, occlusion_pct: 22.0, width: 0.9, distance: 0.0 }]), ..Default::default() };
        let value = serde_json::to_value(&new).unwrap();
        assert_eq!(serde_json::from_value::<DspChain>(value.clone()).unwrap(), new);
        let schema: serde_json::Value = serde_json::from_str(include_str!("../../config/edl.schema.json")).unwrap();
        let known = &schema["properties"]["tracks"]["items"]["properties"]["dsp_chain"]["properties"];
        assert!(value.as_object().unwrap().keys().all(|key| known.get(key).is_some()));
    }

    #[test]
    fn manual_track_gain_matches_the_slider_and_schema() {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../config/edl.schema.json")).unwrap();
        let gain = &schema["properties"]["tracks"]["items"]["properties"]["gain_db"];
        assert_eq!(gain["minimum"], TRACK_GAIN_MIN_DB);
        assert_eq!(gain["maximum"], TRACK_GAIN_MAX_DB);
        let mut e = sample_edl();
        for level in [-48.0, -2.0, 0.0, 6.0, 6.5, 11.9, 12.0] {
            e.tracks[0].gain_db = level;
            validate_edl(&mut e, None).unwrap();
            assert_eq!(e.tracks[0].gain_db, level);
        }
        for invalid in [-48.1, 12.1, 24.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            e.tracks[0].gain_db = invalid;
            assert!(validate_edl(&mut e, None).is_err());
        }
    }

    #[test]
    fn rejects_raw_windows_path_as_clip_id() {
        let mut e = sample_edl();
        e.tracks[0].segments[0].source_clip_id = r"C:\Windows\test.wav".into();
        assert!(validate_edl(&mut e, None).is_err());
    }

    #[test]
    fn sleep_layers_are_optional_and_bounded() {
        let mut e = sample_edl();
        let old = serde_json::to_value(&e).unwrap();
        assert!(["headphone_bs2b", "acoustic_bed", "binaural_sleep"].iter().all(|key| old.get(key).is_none()));
        let sleep: BinauralSleep = serde_json::from_str("{}").unwrap();
        assert_eq!((sleep.enabled, sleep.carrier_hz, sleep.beat_hz, sleep.level_db, sleep.duration_min), (false, 136.1, 2.0, -30.0, 40.0));
        e.headphone_bs2b = Some(true);
        e.acoustic_bed = Some(AcousticBed { kind: BedKind::WarmSub, level_db: -28.0 });
        e.binaural_sleep = Some(sleep);
        assert!(validate_edl(&mut e, None).is_ok());
        let schema: serde_json::Value = serde_json::from_str(include_str!("../../config/edl.schema.json")).unwrap();
        let value = serde_json::to_value(&e).unwrap();
        assert_eq!(value["acoustic_bed"]["kind"], "warm_sub");
        assert!(["headphone_bs2b", "acoustic_bed", "binaural_sleep"].iter().all(|key| schema["properties"].get(key).is_some()));
        for level_db in [-37.0, -15.0, f64::NAN] {
            let mut bad = e.clone();
            bad.acoustic_bed = Some(AcousticBed { kind: BedKind::Pink, level_db });
            assert!(validate_edl(&mut bad, None).is_err());
        }
        for bad_sleep in [BinauralSleep { beat_hz: 8.0, ..sleep }, BinauralSleep { level_db: -10.0, ..sleep }, BinauralSleep { duration_min: 90.0, ..sleep }] {
            let mut bad = e.clone();
            bad.binaural_sleep = Some(bad_sleep);
            assert!(validate_edl(&mut bad, None).is_err());
        }
    }

    #[test]
    fn validates_v2_dsp_and_calibration_bounds() {
        let mut e = sample_edl();
        e.cached_calibration_gain = Some(1.25);
        e.tracks[0].dsp_chain = Some(DspChain {
            reverb_mix: Some(0.25),
            reverb_room_size: Some(0.6),
            reverb_damping: Some(0.5),
            window_occlusion_pct: Some(45.0),
            stereo_width: Some(1.35),
            wind_autopan_hz: Some(0.08),
            wind_autopan_depth: Some(0.65),
            tape_warmth_pct: Some(25.0),
            de_clicker_enabled: Some(true),
            ..Default::default()
        });
        assert!(validate_edl(&mut e, None).is_ok());

        let mut bad = e.clone();
        bad.tracks[0].dsp_chain.as_mut().unwrap().window_occlusion_pct = Some(150.0);
        assert!(validate_edl(&mut bad, None).is_err());

        let mut bad2 = e;
        bad2.cached_calibration_gain = Some(f64::NAN);
        assert!(validate_edl(&mut bad2, None).is_err());
    }

    #[test]
    fn validates_v3_schema_and_pre_delay_and_sub_slice_180() {
        let mut e = sample_edl();
        e.schema_version = "3.0.0".into();
        e.sensation = Some("dormir_profundo".into());
        e.tracks[0].segments[0].sub_slice_range_sec = Some([25.0, 180.0]);
        e.tracks[0].dsp_chain = Some(DspChain {
            bypass_all: Some(false),
            eq_enabled: Some(true),
            occlusion_enabled: Some(false),
            reverb_enabled: Some(true),
            reverb_pre_delay_ms: Some(18.0),
            stereo_enabled: Some(true),
            warmth_enabled: Some(false),
            autopan_enabled: Some(false),
            ..Default::default()
        });
        assert!(validate_edl(&mut e, None).is_ok());

        let mut bad_pd = e.clone();
        bad_pd.tracks[0].dsp_chain.as_mut().unwrap().reverb_pre_delay_ms = Some(65.0);
        assert!(validate_edl(&mut bad_pd, None).is_err());

        let mut bad_sub = e;
        bad_sub.tracks[0].segments[0].sub_slice_range_sec = Some([25.0, 185.0]);
        assert!(validate_edl(&mut bad_sub, None).is_err());
    }

    #[test]
    fn deserializes_legacy_v1_edl_without_v3_fields() {
        let raw = r#"{
            "schema_version": "1.0.0",
            "project_id": "550e8400-e29b-41d4-a716-446655440042",
            "uniqueness_seed": 42,
            "total_duration_sec": 36000,
            "sample_rate": 48000,
            "target_lufs": -17.0,
            "true_peak_max_dbtp": -1.0,
            "tracks": [{
                "id": "trk_1",
                "name": "Chuva",
                "role": "base_ambience",
                "gain_db": -1.0,
                "pan": 0.0,
                "dsp_chain": { "reverb_mix": 0.2 },
                "segments": [{
                    "segment_id": "seg_1",
                    "source_clip_id": "clip_0123456789abcdef",
                    "source_start_sec": 0.0,
                    "source_end_sec": 30.0,
                    "timeline_start_sec": 0.0,
                    "timeline_end_sec": 36000.0,
                    "remix_mode": "Audition_Seamless_Remix",
                    "crossfade_ms": 300
                }]
            }],
            "chapter_markers": []
        }"#;
        let mut edl: Edl = serde_json::from_str(raw).unwrap();
        assert!(edl.sensation.is_none());
        let dsp = edl.tracks[0].dsp_chain.as_ref().unwrap();
        assert!(dsp.bypass_all.is_none());
        assert!(dsp.reverb_pre_delay_ms.is_none());
        assert!(validate_edl(&mut edl, None).is_ok());
    }
}
