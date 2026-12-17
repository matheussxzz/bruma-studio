//! Análise acústica completa (full-clip em blocos de 2s) usando `ebur128`,
//! 4 bandas espectrais reais via `dsp::Biquad`, detecção de cliques impulsivos
//! e mapeamento de `clean_zones` sem limite artificial de 120s.

use crate::dsp::Biquad;
use crate::{catalog, security, util};
use anyhow::{anyhow, Result};
use ebur128::{EbuR128, Mode};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ClipDetailedAnalysis {
    pub clip_id: String,
    pub filename: String,
    pub category: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub noise_floor_dbfs: f64,
    pub spectral_centroid_hz: f64,
    pub transient_density: f64,
    pub loop_suitability: f64,
    pub recommended_slices: Vec<[f64; 2]>,
    pub clean_for_layering: bool,
    #[serde(default)]
    pub clean_zones: Vec<[f64; 2]>,
    #[serde(default)]
    pub band_sub_db: f64,
    #[serde(default)]
    pub band_warm_db: f64,
    #[serde(default)]
    pub band_presence_db: f64,
    #[serde(default)]
    pub band_air_db: f64,
    #[serde(default)]
    pub stereo_width_est: f64,
    #[serde(default)]
    pub has_clicks: bool,
    /// Mapa por trecho de 2 s (etapa 3): nível, brilho e atividade de cada pedaço, para o
    /// motor escolher o trecho "casa" de cada ato. Só em memória; recalculado a cada composição.
    #[serde(default)]
    pub sections: Vec<SectionStat>,
}

/// Um trecho de 2 s da gravação.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SectionStat {
    pub start: f64,
    pub end: f64,
    /// Nível RMS (dBFS).
    pub level_db: f64,
    /// Presença + ar em relação ao total do trecho (dB): maior = mais brilhante/perto.
    pub bright_db: f64,
    /// Fração (0..1) dos pedaços de 200 ms com pico acima da média: gotas fortes, batidas.
    pub activity: f64,
}

#[derive(Clone, Debug)]
struct BlockStat {
    start_sec: f64,
    end_sec: f64,
    rms: f64,
    bright_rms: f64,
}

struct StreamAnalyzer {
    sr: u32,
    sr_f: f64,
    ebu: EbuR128,
    lp_sub: Biquad,
    hp_warm: Biquad,
    lp_warm: Biquad,
    hp_pres: Biquad,
    lp_pres: Biquad,
    hp_air: Biquad,
    measure_air: bool,
    sub_sq: f64,
    warm_sq: f64,
    pres_sq: f64,
    air_sq: f64,
    total_sq: f64,
    sig_sq: f64,
    mid_sq: f64,
    side_sq: f64,
    diff_sq: f64,
    prev_m: f64,
    total_frames: usize,
    env_decay: f64,
    slow_env_l: f64,
    slow_env_r: f64,
    prev2_l: f64,
    prev1_l: f64,
    prev2_r: f64,
    prev1_r: f64,
    cooldown_l: usize,
    cooldown_r: usize,
    dirty_blocks: std::collections::HashSet<usize>,
    click_count: usize,
    sub_block_frames: usize,
    sub_rms: Vec<f64>,
    sb_acc: f64,
    sb_cnt: usize,
    block_2s_frames: usize,
    b2_acc: f64,
    b2_bright: f64,
    b2_cnt: usize,
    blocks_2s: Vec<BlockStat>,
}

impl StreamAnalyzer {
    fn new(sr: u32) -> Result<Self> {
        let sr = sr.max(8000);
        let sr_f = sr as f64;
        Ok(Self {
            sr,
            sr_f,
            ebu: EbuR128::new(2, sr, Mode::I | Mode::TRUE_PEAK)?,
            lp_sub: Biquad::lowpass(sr_f, 120.0, 0.707),
            hp_warm: Biquad::highpass(sr_f, 120.0, 0.707),
            lp_warm: Biquad::lowpass(sr_f, 1200.0, 0.707),
            hp_pres: Biquad::highpass(sr_f, 2500.0, 0.707),
            lp_pres: Biquad::lowpass(sr_f, 5500.0, 0.707),
            hp_air: Biquad::highpass(sr_f, 8000.0, 0.707),
            measure_air: sr >= 19000,
            sub_sq: 0.0,
            warm_sq: 0.0,
            pres_sq: 0.0,
            air_sq: 0.0,
            total_sq: 0.0,
            sig_sq: 0.0,
            mid_sq: 0.0,
            side_sq: 0.0,
            diff_sq: 0.0,
            prev_m: 0.0,
            total_frames: 0,
            env_decay: (-1.0 / (0.020 * sr_f)).exp(),
            slow_env_l: 0.01,
            slow_env_r: 0.01,
            prev2_l: 0.0,
            prev1_l: 0.0,
            prev2_r: 0.0,
            prev1_r: 0.0,
            cooldown_l: 0,
            cooldown_r: 0,
            dirty_blocks: Default::default(), click_count: 0,
            sub_block_frames: (sr as usize / 5).max(1),
            sub_rms: Vec::new(),
            sb_acc: 0.0,
            sb_cnt: 0,
            block_2s_frames: (sr as usize * 2).max(1),
            b2_acc: 0.0,
            b2_bright: 0.0,
            b2_cnt: 0,
            blocks_2s: Vec::new(),
        })
    }

    fn feed_stereo_block(&mut self, frames: &[[f32; 2]], inter_scratch: &mut Vec<f32>) {
        if frames.is_empty() {
            return;
        }
        inter_scratch.clear();
        inter_scratch.reserve(frames.len() * 2);

        for s in frames {
            let l_f = s[0];
            let r_f = s[1];
            inter_scratch.push(l_f);
            inter_scratch.push(r_f);

            let l = l_f as f64;
            let r = r_f as f64;
            let m = 0.5 * (l + r);
            let side = 0.5 * (l - r);

            self.total_sq += 0.5 * (l * l + r * r);
            self.sig_sq += m * m;
            self.mid_sq += m * m;
            self.side_sq += side * side;
            let d = m - self.prev_m;
            self.diff_sq += d * d;
            self.prev_m = m;

            let (sub_l, sub_r) = self.lp_sub.process_stereo(l, r);
            self.sub_sq += 0.5 * (sub_l * sub_l + sub_r * sub_r);

            let (w1_l, w1_r) = self.hp_warm.process_stereo(l, r);
            let (w2_l, w2_r) = self.lp_warm.process_stereo(w1_l, w1_r);
            self.warm_sq += 0.5 * (w2_l * w2_l + w2_r * w2_r);

            let (p1_l, p1_r) = self.hp_pres.process_stereo(l, r);
            let (p2_l, p2_r) = self.lp_pres.process_stereo(p1_l, p1_r);
            let pres = 0.5 * (p2_l * p2_l + p2_r * p2_r);
            self.pres_sq += pres;
            self.b2_bright += pres;

            if self.measure_air {
                let (a_l, a_r) = self.hp_air.process_stereo(l, r);
                let air = 0.5 * (a_l * a_l + a_r * a_r);
                self.air_sq += air;
                self.b2_bright += air;
            }

            // Detecção de cliques impulsivos isolados L / R (Laplaciano + inversão de inclinação)
            if self.total_frames >= 2 {
                if self.cooldown_l == 0 {
                    let lap_l = (self.prev1_l - 0.5 * (self.prev2_l + l)).abs();
                    let thresh_l = (self.slow_env_l * 12.0).max(0.24);
                    if lap_l > thresh_l && (self.prev1_l - self.prev2_l) * (l - self.prev1_l) < 0.0 {
                        self.dirty_blocks.insert(self.total_frames.saturating_sub(1)/self.block_2s_frames); self.click_count += 1;
                        self.cooldown_l = 12;
                    }
                } else {
                    self.cooldown_l -= 1;
                }
                if self.cooldown_r == 0 {
                    let lap_r = (self.prev1_r - 0.5 * (self.prev2_r + r)).abs();
                    let thresh_r = (self.slow_env_r * 12.0).max(0.24);
                    if lap_r > thresh_r && (self.prev1_r - self.prev2_r) * (r - self.prev1_r) < 0.0 {
                        self.dirty_blocks.insert(self.total_frames.saturating_sub(1)/self.block_2s_frames); self.click_count += 1;
                        self.cooldown_r = 12;
                    }
                } else {
                    self.cooldown_r -= 1;
                }
            }
            self.slow_env_l = self.env_decay * self.slow_env_l + (1.0 - self.env_decay) * l.abs();
            self.slow_env_r = self.env_decay * self.slow_env_r + (1.0 - self.env_decay) * r.abs();
            self.prev2_l = self.prev1_l;
            self.prev1_l = l;
            self.prev2_r = self.prev1_r;
            self.prev1_r = r;

            self.sb_acc += 0.5 * (l * l + r * r);
            self.sb_cnt += 1;
            if self.sb_cnt == self.sub_block_frames {
                self.sub_rms.push((self.sb_acc / self.sb_cnt as f64).sqrt());
                self.sb_acc = 0.0;
                self.sb_cnt = 0;
            }

            self.b2_acc += 0.5 * (l * l + r * r);
            self.b2_cnt += 1;
            if self.b2_cnt == self.block_2s_frames {
                let end_frame = self.total_frames + 1;
                let start_frame = end_frame - self.b2_cnt;
                self.blocks_2s.push(BlockStat {
                    start_sec: start_frame as f64 / self.sr_f,
                    end_sec: end_frame as f64 / self.sr_f,
                    rms: (self.b2_acc / self.b2_cnt as f64).sqrt(),
                    bright_rms: (self.b2_bright / self.b2_cnt as f64).sqrt(),
                });
                self.b2_acc = 0.0;
                self.b2_bright = 0.0;
                self.b2_cnt = 0;
            }

            self.total_frames += 1;
        }

        let _ = self.ebu.add_frames_f32(inter_scratch);
    }

    fn finish_blocks(&mut self) {
        if self.b2_cnt >= (self.sr as usize / 4).max(1) {
            let end_frame = self.total_frames;
            let start_frame = end_frame - self.b2_cnt;
            self.blocks_2s.push(BlockStat {
                start_sec: start_frame as f64 / self.sr_f,
                end_sec: end_frame as f64 / self.sr_f,
                rms: (self.b2_acc / self.b2_cnt as f64).sqrt(),
                bright_rms: (self.b2_bright / self.b2_cnt as f64).sqrt(),
            });
            self.b2_acc = 0.0;
            self.b2_bright = 0.0;
            self.b2_cnt = 0;
        }
    }
}

/// Tenta ler sequencialmente um proxy SSD completo (`proxy_v3` Float32 ou `proxy` PCM16).
fn try_analyze_full_proxy(
    cache_dir: &Path,
    clip_id: &str,
    expected_dur: f64,
) -> Option<StreamAnalyzer> {
    let candidates = [
        cache_dir.join("proxy_v3").join(format!("{}.wav", clip_id)),
        cache_dir.join("proxy").join(format!("{}.wav", clip_id)),
    ];
    for p in candidates {
        let Ok(mut f) = File::open(&p) else { continue };
        let mut riff = [0u8; 12];
        if f.read_exact(&mut riff).is_err() || &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
            continue;
        }
        let mut audio_fmt = 0u16;
        let mut channels = 0u16;
        let mut sr = 0u32;
        let mut bits = 0u16;
        let mut data_bytes = 0usize;
        let mut data_offset = 0u64;

        let mut chunk_hdr = [0u8; 8];
        while f.read_exact(&mut chunk_hdr).is_ok() {
            let id = &chunk_hdr[0..4];
            let sz = u32::from_le_bytes([chunk_hdr[4], chunk_hdr[5], chunk_hdr[6], chunk_hdr[7]]) as usize;
            if id == b"fmt " && sz >= 16 {
                let mut fmt = vec![0u8; sz];
                if f.read_exact(&mut fmt).is_err() {
                    break;
                }
                audio_fmt = u16::from_le_bytes([fmt[0], fmt[1]]);
                channels = u16::from_le_bytes([fmt[2], fmt[3]]);
                sr = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
                bits = u16::from_le_bytes([fmt[14], fmt[15]]);
            } else if id == b"data" {
                data_bytes = sz;
                data_offset = f.stream_position().unwrap_or(0);
                break;
            } else if f.seek(SeekFrom::Current(sz as i64)).is_err() {
                break;
            }
        }

        let valid_fmt = (audio_fmt == 1 && bits == 16) || (audio_fmt == 3 && bits == 32);
        if !valid_fmt || channels != 2 || sr < 16000 || data_bytes == 0 || data_offset == 0 {
            continue;
        }
        let frame_bytes = if bits == 32 { 8 } else { 4 };
        let total_frames = data_bytes / frame_bytes;
        let proxy_dur = total_frames as f64 / sr as f64;
        if proxy_dur + 0.5 < expected_dur {
            continue;
        }

        let Ok(mut analyzer) = StreamAnalyzer::new(sr) else {
            continue;
        };
        let chunk_frames = (sr as usize * 2).max(1024);
        let mut raw = vec![0u8; chunk_frames * frame_bytes];
        let mut frames_buf = Vec::with_capacity(chunk_frames);
        let mut inter_scratch = Vec::new();
        let mut rem_frames = total_frames;

        while rem_frames > 0 {
            crate::composition::poll().ok()?;
            let take = rem_frames.min(chunk_frames);
            let need_bytes = take * frame_bytes;
            if f.read_exact(&mut raw[..need_bytes]).is_err() {
                break;
            }
            frames_buf.clear();
            if bits == 32 {
                for ch in raw[..need_bytes].chunks_exact(8) {
                    let l = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                    let r = f32::from_le_bytes([ch[4], ch[5], ch[6], ch[7]]);
                    frames_buf.push([l, r]);
                }
            } else {
                for ch in raw[..need_bytes].chunks_exact(4) {
                    let l = i16::from_le_bytes([ch[0], ch[1]]) as f32 / 32767.0;
                    let r = i16::from_le_bytes([ch[2], ch[3]]) as f32 / 32767.0;
                    frames_buf.push([l, r]);
                }
            }
            analyzer.feed_stereo_block(&frames_buf, &mut inter_scratch);
            rem_frames -= take;
        }
        if analyzer.total_frames > 0 {
            analyzer.finish_blocks();
            return Some(analyzer);
        }
    }
    None
}

fn analyze_via_symphonia_streaming(full_path: &Path, hint_sr: u32) -> Result<StreamAnalyzer> {
    let file = File::open(full_path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = full_path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| anyhow!("nenhuma faixa de áudio encontrada em {:?}", full_path))?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let sr = params.sample_rate.unwrap_or(hint_sr.max(16000)).max(8000);
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;

    let mut analyzer = StreamAnalyzer::new(sr)?;
    let chunk_cap = (sr as usize * 2).max(1024);
    let mut frames_buf: Vec<[f32; 2]> = Vec::with_capacity(chunk_cap);
    let mut inter_scratch = Vec::with_capacity(chunk_cap * 2);
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        crate::composition::poll()?;
        let pkt = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if pkt.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&pkt) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let frames = decoded.frames();
        if frames == 0 {
            continue;
        }

        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(frames as u64, spec));
        if buf.capacity() < frames * ch {
            *buf = SampleBuffer::<f32>::new(frames as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();

        for f in 0..frames {
            let base = f * ch;
            let l = samples[base];
            let r = if ch >= 2 { samples[base + 1] } else { l };
            frames_buf.push([l, r]);
            if frames_buf.len() >= chunk_cap {
                analyzer.feed_stereo_block(&frames_buf, &mut inter_scratch);
                frames_buf.clear();
            }
        }
    }

    if !frames_buf.is_empty() {
        analyzer.feed_stereo_block(&frames_buf, &mut inter_scratch);
    }
    analyzer.finish_blocks();
    Ok(analyzer)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn build_recommended_slices(clean_zones: &[[f64; 2]], dur: f64) -> Vec<[f64; 2]> {
    let mut slices = Vec::new();
    for &[za, zb] in clean_zones {
        let span = zb - za;
        if span >= 90.0 {
            let half = (span * 0.5).floor();
            slices.push([round2(za), round2(za + half)]);
            slices.push([round2((za + half - 4.0).max(za)), round2(zb)]);
        } else if span >= 8.0 {
            slices.push([round2(za), round2(zb)]);
        }
        if slices.len() >= 6 {
            break;
        }
    }
    if slices.is_empty() {
        slices.push([0.0, round2(dur)]);
    }
    slices
}

pub fn analyze_clip_detailed(
    db_path: &Path,
    allowed_roots: &[String],
    clip_id: &str,
) -> Result<ClipDetailedAnalysis> {
    analyze_impl(db_path,allowed_roots,clip_id,true)
}

pub(crate) fn analyze_impl(db_path:&Path,allowed_roots:&[String],clip_id:&str,persist:bool)->Result<ClipDetailedAnalysis>{
    let rec = catalog::get_clip_by_id(db_path, clip_id)?;
    let full_path = security::resolve_vault_file(&rec.root_folder, &rec.rel_path, allowed_roots)?;
    let dur = rec.entry.duration_sec;
    let cache = Connection::open(db_path)?;
    if persist { cache.execute_batch("CREATE TABLE IF NOT EXISTS acoustic_v11 (clip_id TEXT PRIMARY KEY, data TEXT NOT NULL)")?; }
    if let Ok(json) = cache.query_row("SELECT data FROM acoustic_v11 WHERE clip_id=?1",[clip_id], |row|row.get::<_,String>(0)) { if let Ok(mut parsed)=serde_json::from_str::<ClipDetailedAnalysis>(&json){parsed.filename=rec.entry.filename.clone();parsed.category=rec.entry.category.clone();return Ok(parsed)} }


    let mut analyzer = db_path
        .parent()
        .and_then(|cache_dir| try_analyze_full_proxy(cache_dir, clip_id, dur))
        .map(Ok).unwrap_or_else(||analyze_via_symphonia_streaming(&full_path, rec.entry.sample_rate))?;
    anyhow::ensure!(analyzer.total_frames>0,"Não foi possível ler o áudio");

    let actual_dur = if analyzer.total_frames > 0 {
        (analyzer.total_frames as f64 / analyzer.sr_f).max(dur)
    } else {
        dur
    };

    let lufs_raw = analyzer
        .ebu
        .loudness_global()
        .unwrap_or(rec.entry.integrated_lufs);
    let lufs = if lufs_raw.is_finite() {
        lufs_raw.clamp(-60.0, -3.0)
    } else {
        rec.entry.integrated_lufs.clamp(-60.0, -3.0)
    };
    let tp0 = analyzer.ebu.true_peak(0).unwrap_or(0.0);
    let tp1 = analyzer.ebu.true_peak(1).unwrap_or(0.0);
    let tp_db = util::lin_to_db(tp0.max(tp1).max(1e-9)).clamp(-60.0, 0.0);

    let sections = section_map(&analyzer.blocks_2s, &analyzer.sub_rms);
    analyzer
        .sub_rms
        .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p10 = analyzer
        .sub_rms
        .get(analyzer.sub_rms.len() / 10)
        .copied()
        .unwrap_or(0.002)
        .max(1e-9);
    let noise_floor = util::lin_to_db(p10).clamp(-90.0, -10.0);

    let n = analyzer.total_frames.max(1) as f64;
    let total_rms = (analyzer.total_sq / n).sqrt().max(1e-9);
    let rms_all = (analyzer.sig_sq / n).sqrt().max(1e-9);
    let deriv_all = (analyzer.diff_sq / n).sqrt();
    let centroid = ((deriv_all / rms_all).clamp(0.05, 1.8) * 3200.0).clamp(180.0, 9500.0);

    let sub_rms = (analyzer.sub_sq / n).sqrt().max(1e-12);
    let warm_rms = (analyzer.warm_sq / n).sqrt().max(1e-12);
    let pres_rms = (analyzer.pres_sq / n).sqrt().max(1e-12);
    let air_rms = (analyzer.air_sq / n).sqrt().max(1e-12);

    let band_sub_db = round2(util::lin_to_db(sub_rms / total_rms).clamp(-60.0, 6.0));
    let band_warm_db = round2(util::lin_to_db(warm_rms / total_rms).clamp(-60.0, 6.0));
    let band_presence_db = round2(util::lin_to_db(pres_rms / total_rms).clamp(-60.0, 6.0));
    let band_air_db = if analyzer.measure_air {
        round2(util::lin_to_db(air_rms / total_rms).clamp(-60.0, 6.0))
    } else {
        -60.0
    };

    let mid_rms = (analyzer.mid_sq / n).sqrt().max(1e-9);
    let side_rms = (analyzer.side_sq / n).sqrt();
    let stereo_width_est = ((side_rms / mid_rms).clamp(0.0, 2.0) * 1000.0).round() / 1000.0;
    let has_clicks = analyzer.click_count >= 1;

    let mean_b = if analyzer.sub_rms.is_empty() {
        rms_all
    } else {
        analyzer.sub_rms.iter().sum::<f64>() / analyzer.sub_rms.len() as f64
    };
    let spikes = analyzer
        .sub_rms
        .iter()
        .filter(|&&r| r > mean_b * 1.75)
        .count();
    let analyzed_sec = (n / analyzer.sr_f).max(1.0);
    let transient_density = (spikes as f64 / analyzed_sec) * 60.0;

    // Zonas limpas ao longo de TODA a duração em blocos de 2s
    let silence_thresh_lin = util::db_to_lin(-52.0);
    let mut active_rms: Vec<f64> = analyzer
        .blocks_2s
        .iter()
        .map(|b| b.rms)
        .filter(|&r| r >= silence_thresh_lin)
        .collect();
    active_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_rms = if active_rms.is_empty() {
        0.0
    } else {
        active_rms[active_rms.len() / 2]
    };

    let cat_l = util::normalize_text(&rec.entry.category);
    let name_l = util::normalize_text(&rec.entry.filename);
    let is_thunder_like = cat_l.contains("trovo")
        || cat_l.contains("thunder")
        || name_l.contains("thunder")
        || name_l.contains("trovo");
    let is_continuous_bed = !is_thunder_like && actual_dur >= 10.0 && median_rms > silence_thresh_lin;

    let mut raw_spans: Vec<[f64; 2]> = Vec::new();
    let mut cur_start: Option<f64> = None;
    let mut cur_end = 0.0f64;
    for (idx,b) in analyzer.blocks_2s.iter().enumerate() {
        let silent = b.rms < silence_thresh_lin;
        let spike = is_continuous_bed && b.rms > median_rms * 2.4;
        if !silent && !spike && !analyzer.dirty_blocks.contains(&idx) {
            if cur_start.is_none() {
                cur_start = Some(b.start_sec);
            }
            cur_end = b.end_sec;
        } else if let Some(s) = cur_start.take() {
            raw_spans.push([round2(s), round2(cur_end.min(actual_dur))]);
        }
    }
    if let Some(s) = cur_start {
        raw_spans.push([round2(s), round2(cur_end.min(actual_dur))]);
    }

    let long_spans: Vec<[f64; 2]> = raw_spans
        .iter()
        .copied()
        .filter(|[a, b]| (b - a) >= 20.0)
        .collect();
    let clean_zones = if !long_spans.is_empty() {
        long_spans
    } else {
        let med_spans: Vec<[f64; 2]> = raw_spans
            .iter()
            .copied()
            .filter(|[a, b]| (b - a) >= 8.0)
            .collect();
        if !med_spans.is_empty() {
            med_spans
        } else {
            let short_spans: Vec<[f64; 2]> = raw_spans
                .into_iter()
                .filter(|[a, b]| (b - a) >= 1.0)
                .collect();
            if !short_spans.is_empty() {
                short_spans
            } else {
                Vec::new()
            }
        }
    };

    let longest_clean = clean_zones
        .iter()
        .map(|[a, b]| b - a)
        .fold(0.0f64, f64::max);
    let loop_suitability = if longest_clean >= 25.0 && transient_density < 28.0 {
        0.95
    } else if longest_clean >= 12.0 {
        0.75
    } else {
        0.25
    };

    let recommended_slices = build_recommended_slices(&clean_zones, actual_dur);
    if persist {
    let clean_zones_json = serde_json::to_string(&clean_zones)?;

    let conn = Connection::open(db_path)?;
    catalog::ensure_vfx_columns(&conn)?;
    conn.execute(
        "UPDATE vfx_files SET integrated_lufs=?1, true_peak_dbtp=?2, noise_floor_dbfs=?3,
         spectral_centroid_hz=?4, transient_density=?5, loop_suitability=?6,
         clean_zones_json=?7, band_sub_db=?8, band_warm_db=?9, band_presence_db=?10,
         band_air_db=?11, stereo_width_est=?12, has_clicks=?13, analyzed=1
         WHERE clip_id=?14",
        params![
            lufs,
            tp_db,
            noise_floor,
            centroid,
            transient_density,
            loop_suitability,
            clean_zones_json,
            band_sub_db,
            band_warm_db,
            band_presence_db,
            band_air_db,
            stereo_width_est,
            if has_clicks { 1i64 } else { 0i64 },
            clip_id
        ],
    )?;

    }
    let details=ClipDetailedAnalysis {
        clip_id: rec.entry.clip_id,
        filename: rec.entry.filename,
        category: rec.entry.category,
        duration_sec: dur,
        sample_rate: rec.entry.sample_rate,
        channels: rec.entry.channels,
        integrated_lufs: lufs,
        true_peak_dbtp: tp_db,
        noise_floor_dbfs: noise_floor,
        spectral_centroid_hz: centroid,
        transient_density,
        loop_suitability,
        recommended_slices,
        clean_for_layering: noise_floor < -28.0,
        clean_zones,
        band_sub_db,
        band_warm_db,
        band_presence_db,
        band_air_db,
        stereo_width_est,
        has_clicks,
        sections,
    };
    if persist {cache.execute("INSERT OR REPLACE INTO acoustic_v11 VALUES (?1,?2)",rusqlite::params![clip_id,serde_json::to_string(&details)?])?;}
    Ok(details)
}

/// Mapa por trecho: cada bloco de 2 s com nível, brilho relativo e atividade (pedaços de
/// 200 ms acima de 1,75× a média da gravação, a mesma régua de `transient_density`).
fn section_map(blocks: &[BlockStat], sub_rms: &[f64]) -> Vec<SectionStat> {
    let mean = if sub_rms.is_empty() { 0.0 } else { sub_rms.iter().sum::<f64>() / sub_rms.len() as f64 };
    blocks.iter().enumerate().map(|(i, b)| {
        let subs = sub_rms.get(i * 10..((i + 1) * 10).min(sub_rms.len())).unwrap_or(&[]);
        let spikes = subs.iter().filter(|&&r| r > mean * 1.75).count();
        SectionStat {
            start: round2(b.start_sec),
            end: round2(b.end_sec),
            level_db: round2(util::lin_to_db(b.rms.max(1e-9))),
            bright_db: round2(util::lin_to_db((b.bright_rms / b.rms.max(1e-9)).max(1e-6)).clamp(-60.0, 6.0)),
            activity: if subs.is_empty() { 0.0 } else { spikes as f64 / subs.len() as f64 },
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufWriter;
    use std::io::Write;

    #[test]
    fn full_clip_analysis_detects_clean_zones_beyond_120s_and_skips_silence_and_spike() {
        let dir = std::env::temp_dir().join(format!("audion_ana_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        let cat_dir = vault.join("chuva");
        std::fs::create_dir_all(&cat_dir).unwrap();
        let wav_path = cat_dir.join("long_rain_with_anomalies.wav");

        // 156 segundos a 24 kHz estéreo (~15 MB em disco, decodifica em <0.1s)
        // 0..44s: normal (amp 0.16, 320 Hz)
        // 44..52s: silêncio (amp 0.0)
        // 52..100s: normal (amp 0.16)
        // 100..106s: pico anômalo alto (amp 0.78 -> ~4.8x mediana)
        // 106..156s: normal (amp 0.16, continua além de 120s!)
        let sr = 24000u32;
        let total_sec = 156usize;
        let total_frames = sr as usize * total_sec;
        {
            let mut w = BufWriter::with_capacity(256 * 1024, File::create(&wav_path).unwrap());
            let data_bytes = (total_frames * 4) as u32;
            w.write_all(b"RIFF").unwrap();
            w.write_all(&(36 + data_bytes).to_le_bytes()).unwrap();
            w.write_all(b"WAVEfmt ").unwrap();
            w.write_all(&16u32.to_le_bytes()).unwrap();
            w.write_all(&1u16.to_le_bytes()).unwrap();
            w.write_all(&2u16.to_le_bytes()).unwrap();
            w.write_all(&sr.to_le_bytes()).unwrap();
            w.write_all(&(sr * 4).to_le_bytes()).unwrap();
            w.write_all(&4u16.to_le_bytes()).unwrap();
            w.write_all(&16u16.to_le_bytes()).unwrap();
            w.write_all(b"data").unwrap();
            w.write_all(&data_bytes.to_le_bytes()).unwrap();

            for i in 0..total_frames {
                let t = i as f64 / sr as f64;
                let amp = if (44.0..52.0).contains(&t) {
                    0.0
                } else if (100.0..106.0).contains(&t) {
                    0.78
                } else {
                    0.16
                };
                let l = (amp * (2.0 * std::f64::consts::PI * 320.0 * t).sin() * 32767.0) as i16;
                let r = (amp * (2.0 * std::f64::consts::PI * 335.0 * t).sin() * 32767.0) as i16;
                w.write_all(&l.to_le_bytes()).unwrap();
                w.write_all(&r.to_le_bytes()).unwrap();
            }
            w.flush().unwrap();
        }

        let db_path = dir.join("vault-cache").join("catalog.sqlite");
        let roots = vec![vault.to_string_lossy().into_owned()];
        let scan = catalog::scan_vault(&db_path, &roots, |_| {}).unwrap();
        assert_eq!(scan.indexed, 1);

        let clips = catalog::search_library(&db_path, "chuva", &[], None, None, 10).unwrap();
        let cid = clips[0].clip_id.clone();

        let detailed = analyze_clip_detailed(&db_path, &roots, &cid).unwrap();
        assert!(
            detailed.clean_zones.len() >= 3,
            "esperava 3 zonas limpas separadas por silêncio e pico, veio {:?}",
            detailed.clean_zones
        );

        // Nenhuma clean_zone pode invadir [44, 52] (silêncio) nem [100, 106] (pico anômalo)
        for [a, b] in &detailed.clean_zones {
            assert!(
                *b <= 44.5 || *a >= 51.5,
                "clean_zone [{}, {}] invadiu silêncio [44, 52]",
                a,
                b
            );
            assert!(
                *b <= 100.5 || *a >= 105.5,
                "clean_zone [{}, {}] invadiu pico anômalo [100, 106]",
                a,
                b
            );
        }

        // Deve cobrir além de 120s (sem truncar!)
        let max_end = detailed
            .clean_zones
            .iter()
            .map(|z| z[1])
            .fold(0.0f64, f64::max);
        assert!(
            max_end >= 150.0,
            "esperado escaneamento completo > 120s (até ~156s), max_end={}",
            max_end
        );
        assert!(detailed.stereo_width_est > 0.1);
        assert!(!detailed.has_clicks);
        // Mapa por trecho: um bloco de 2 s por vez, o pico anômalo (100..106 s) mais alto.
        assert!(detailed.sections.len() >= 77, "mapa por trecho curto: {}", detailed.sections.len());
        let loud = detailed.sections.iter().find(|x| x.start >= 101.0 && x.end <= 105.0).unwrap();
        let calm = detailed.sections.iter().find(|x| x.start >= 20.0 && x.end <= 24.0).unwrap();
        assert!(loud.level_db > calm.level_db + 10.0, "{loud:?} {calm:?}");

        // Confirma persistência no SQLite e leitura via get_clip_by_id
        let stored = catalog::get_clip_by_id(&db_path, &cid).unwrap();
        assert_eq!(stored.entry.clean_zones, Some(detailed.clean_zones));
        assert_eq!(stored.entry.band_warm_db, Some(detailed.band_warm_db));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
