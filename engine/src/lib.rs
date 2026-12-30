//! Audion Studio AI — Motor de Áudio
//!
//! Camadas:
//! - `paths` / `security`: zonas de arquivos (Cofre VFX read-only, bundle do projeto, Exports) e LRU de cache
//! - `catalog` / `analysis`: indexação do acervo (SQLite) e análise acústica multibanda completa
//! - `decode`: decodificação streaming (symphonia) + resampler Sinc/Lanczos + proxy SSD Float32 + cache .peaks
//! - `edl`: contrato AudionStudioEDL v3.0.0 (retrocompatível com v1.0.0) + validação estrita
//! - `remix`: resolvedor determinístico com ruído orgânico 1/f Voss-McCartney
//! - `dsp` / `mixer`: cadeia DSP v3 (bypass individual, Sinc, Lookahead True-Peak Limiter, Stereo De-Clicker,
//!   Reverb modulado com pre-delay, Window Occlusion transparente, Tape Warmth 2x, Auto-Pan constante)
//! - `realtime`: player nativo WASAPI (`cpal`) com hot-reload live (<100ms), seleção de dispositivo e medidores RMS/Peak/LUFS
//! - `render`: preview, amostras de diagnóstico, export Dual-Sink (WAV RF64 + MP3 320k + capítulos YouTube)
//! - `project` / `uniqueness`: bundle `.audionproj`, direção criativa por sensações, chat composto, unicidade
//! - `creative` / `studio` (v4): proposta criativa inédita por vídeo, Revisor de histórico, Auditor de
//!   originalidade e agentes independentes (Espacializador, Microeventos, Movimento Lento)

pub mod acoustic_profile;
pub mod ai_models;
pub mod analysis;
pub mod catalog;
pub mod clip_bounce;
pub mod convolution;
pub mod creative;
pub mod decode;
pub mod dsp;
pub mod edl;
pub mod fingerprint;
pub mod library;
mod loop_export;
pub mod mixer;
pub mod paths;
pub mod project;
pub mod rain_render;
pub mod rain_score;
pub mod realtime;
pub mod remix;
pub mod render;
pub mod security;
pub mod sesx;
pub mod smart_gain;
pub mod sources;
pub mod smart_gain_training;
pub mod studio;
pub mod uniqueness;
pub mod util;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod composition;

mod director_cache;
pub mod director_draft;
pub mod memory;
