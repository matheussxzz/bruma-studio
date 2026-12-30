//! Player nativo em tempo real (`cpal` / WASAPI no Windows) — streaming direto
//! do `ChunkedMixer` com ring buffer SPSC lock-free, hot-reload < 100 ms,
//! seleção de dispositivo de saída e medidores live Peak/RMS/Momentary LUFS.

use crate::dsp::{self, Biquad};
use crate::edl::Edl;
use crate::mixer::ChunkedMixer;
use crate::render;
use crate::render::PreviewResult;
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AudioDeviceInfo {
    #[serde(default)] pub shared_min_us: Option<u32>,
    pub name: String,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NativePlaybackState {
    #[serde(default)] pub resume_callback_us: u64,
    #[serde(default)]
    pub seek_callback_us: u64,
    #[serde(default)] pub seek_ready_us:u64,
    #[serde(default)] pub output_period_us:u64,
    #[serde(default)] pub seek_cache_hit: bool,
    #[serde(default)] pub underrun_frames: u64,
    pub is_playing: bool,
    pub position_sec: f64,
    #[serde(default)]
    pub peak_l: f32,
    #[serde(default)]
    pub peak_r: f32,
    #[serde(default)]
    pub rms_l: f32,
    #[serde(default)]
    pub rms_r: f32,
    #[serde(default)]
    pub momentary_lufs: f32,
}

// On Sonar, sub-3 ms and fractional periods can drain the queue faster
// than real time. Use a whole 3 ms for its shared project previews.
fn preview_period_frames(rate: u32, device: &str, mini: bool) -> u32 {
    let ms = if mini && device.to_ascii_lowercase().contains("steelseries sonar") { 3 } else { 1 };
    (rate * ms).div_ceil(1000)
}

pub fn list_output_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| d.name().ok());
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for dev in devices {
        let Ok(name) = dev.name() else {
            continue;
        };
        if name.trim().is_empty() {
            continue;
        }
        let cfg = dev.default_output_config().ok();
        let sample_rate = cfg.as_ref().map(|c| c.sample_rate().0).unwrap_or(48000);
        let channels = cfg.as_ref().map(|c| c.channels()).unwrap_or(2);
        let is_default = default_name.as_deref() == Some(name.as_str());
        #[cfg(target_os = "windows")]
        let shared_min_us = match dev.as_inner() {
            cpal::platform::DeviceInner::Wasapi(device) => device.shared_min_period_us(),
            #[allow(unreachable_patterns)]
            _ => None,
        };
        #[cfg(not(target_os = "windows"))]
        let shared_min_us = None;
        list.push(AudioDeviceInfo {
            shared_min_us,
            name,
            is_default,
            sample_rate,
            channels,
        });
    }
    list.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
    list
}

/// Ring buffer SPSC estéreo lock-free e sem `unsafe` (empacota `[f32; 2]` em `AtomicU64`).
struct StereoRing {
    seek_clock: Arc<SeekClock>,
    marker: AtomicU64,
    marked_at: AtomicU64,
    slots: Box<[AtomicU64]>,
    cap: usize,
    write_seq: AtomicU64,
    read_seq: AtomicU64,
}

#[derive(Debug,Default)]
struct SeekClock {
    // 0 = running, MAX = paused, otherwise timestamp of pending resume.
    transport: AtomicU64,
    resume_us: AtomicU64,
    hit:AtomicBool, underruns:AtomicU64, ready:AtomicU64, period:AtomicU64, requested: AtomicU64, elapsed: AtomicU64 }
fn micros() -> u64 {
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BASE.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}
impl SeekClock {
    fn begin_block(&self, buffered: bool) -> bool {
        let request = self.transport.load(Ordering::Acquire);
        if request == u64::MAX { return true; }
        if request != 0 && buffered && self.transport.compare_exchange(
            request, 0, Ordering::AcqRel, Ordering::Relaxed
        ).is_ok() {
            self.resume_us.store(micros().saturating_sub(request), Ordering::Release);
        }
        false
    }
}

struct PreviewGate { gain: f32, step: f32 }
impl PreviewGate {
    fn new(rate: u32) -> Self {
        Self { gain: 1.0, step: 1000.0 / rate as f32 }
    }

    #[inline]
    fn next_gain(&mut self, paused: bool) -> f32 {
        if paused { self.gain = (self.gain - self.step).max(0.0); }
        else if self.gain < 1.0 { self.gain = (self.gain + self.step).min(1.0); }
        self.gain
    }
}

impl StereoRing {
    fn new(cap: usize) -> Self {
        let cap = cap.max(1024);
        let mut v = Vec::with_capacity(cap);
        for _ in 0..cap {
            v.push(AtomicU64::new(0));
        }
        Self {
            seek_clock: Arc::default(), marker: AtomicU64::new(u64::MAX), marked_at: AtomicU64::new(0),
            slots: v.into_boxed_slice(),
            cap,
            write_seq: AtomicU64::new(0),
            read_seq: AtomicU64::new(0),
        }
    }

    #[inline]
    fn pack(l: f32, r: f32) -> u64 {
        (l.to_bits() as u64) | ((r.to_bits() as u64) << 32)
    }

    #[inline]
    fn unpack(v: u64) -> [f32; 2] {
        let l = f32::from_bits((v & 0xFFFF_FFFF) as u32);
        let r = f32::from_bits((v >> 32) as u32);
        [l, r]
    }

    fn available_read(&self) -> usize {
        let w = self.write_seq.load(Ordering::Acquire);
        let r = self.read_seq.load(Ordering::Relaxed);
        w.saturating_sub(r) as usize
    }

    fn available_write(&self) -> usize {
        let w = self.write_seq.load(Ordering::Relaxed);
        let r = self.read_seq.load(Ordering::Acquire);
        self.cap.saturating_sub(w.saturating_sub(r) as usize)
    }

    fn push_slice(&self, frames: &[[f32; 2]]) -> usize {
        let free = self.available_write();
        let n = frames.len().min(free);
        if n == 0 {
            return 0;
        }
        let w = self.write_seq.load(Ordering::Relaxed);
        for (i, s) in frames[..n].iter().enumerate() {
            let idx = ((w + i as u64) as usize) % self.cap;
            self.slots[idx].store(Self::pack(s[0], s[1]), Ordering::Relaxed);
        }
        self.write_seq.store(w + n as u64, Ordering::Release);
        n
    }

    /// Descarta o que ainda não tocou (pulo de posição). Seguro com o consumidor ativo:
    /// o `pop_one` usa compare_exchange e relê a posição.
    #[cfg(test)]
    fn clear(&self) {
        let w = self.write_seq.load(Ordering::Acquire);
        self.read_seq.store(w, Ordering::Release);
    }

    #[inline]
    fn pop_one(&self) -> Option<[f32; 2]> {
        loop {
            let r = self.read_seq.load(Ordering::Acquire);
            let w = self.write_seq.load(Ordering::Acquire);
            if r >= w {
                return None;
            }
            let idx = (r as usize) % self.cap;
            let v = self.slots[idx].load(Ordering::Relaxed);
            if self
                .read_seq
                .compare_exchange_weak(r, r + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                if self.marker.load(Ordering::Acquire)==r {
                    self.seek_clock.elapsed.store(micros().saturating_sub(self.marked_at.load(Ordering::Relaxed)), Ordering::Release);
                }
                return Some(Self::unpack(v));
            }
        }
    }
}

struct LiveMeterTracker {
    sr: f64,
    peak_l: f64,
    peak_r: f64,
    m_power_ema: f64,
    k_shelf: Biquad,
    k_hp: Biquad,
    peak_l_bits: Arc<AtomicU32>,
    peak_r_bits: Arc<AtomicU32>,
    rms_l_bits: Arc<AtomicU32>,
    rms_r_bits: Arc<AtomicU32>,
    lufs_bits: Arc<AtomicU32>,
}

impl LiveMeterTracker {
    fn new(
        sr: f64,
        peak_l_bits: Arc<AtomicU32>,
        peak_r_bits: Arc<AtomicU32>,
        rms_l_bits: Arc<AtomicU32>,
        rms_r_bits: Arc<AtomicU32>,
        lufs_bits: Arc<AtomicU32>,
    ) -> Self {
        let sr = sr.max(8000.0);
        Self {
            sr,
            peak_l: 0.0,
            peak_r: 0.0,
            m_power_ema: 0.0,
            k_shelf: Biquad::high_shelf(sr, 1681.0, 4.0),
            k_hp: Biquad::highpass(sr, 38.0, 0.5),
            peak_l_bits,
            peak_r_bits,
            rms_l_bits,
            rms_r_bits,
            lufs_bits,
        }
    }

    fn update_block(&mut self, samples: &[[f32; 2]]) {
        if samples.is_empty() {
            return;
        }
        let n = samples.len() as f64;
        let dt = n / self.sr;
        let peak_decay = (-dt / 0.140).exp();
        let lufs_alpha = (-dt / 0.400).exp();

        let mut max_l = 0.0f64;
        let mut max_r = 0.0f64;
        let mut sum_l2 = 0.0f64;
        let mut sum_r2 = 0.0f64;
        let mut sum_k2 = 0.0f64;

        for s in samples {
            let l = s[0] as f64;
            let r = s[1] as f64;
            max_l = max_l.max(l.abs());
            max_r = max_r.max(r.abs());
            sum_l2 += l * l;
            sum_r2 += r * r;
            let (sl, sr_v) = self.k_shelf.process_stereo(l, r);
            let (kl, kr) = self.k_hp.process_stereo(sl, sr_v);
            sum_k2 += kl * kl + kr * kr;
        }

        self.peak_l = max_l.max(self.peak_l * peak_decay);
        self.peak_r = max_r.max(self.peak_r * peak_decay);
        let rms_l = (sum_l2 / n).sqrt();
        let rms_r = (sum_r2 / n).sqrt();
        let mean_k_power = sum_k2 / n;
        self.m_power_ema = lufs_alpha * self.m_power_ema + (1.0 - lufs_alpha) * mean_k_power;
        let m_lufs = if self.m_power_ema > 1e-12 {
            (-0.691 + 10.0 * self.m_power_ema.log10()).clamp(-70.0, 0.0)
        } else {
            -70.0
        };

        self.peak_l_bits
            .store((self.peak_l as f32).to_bits(), Ordering::Relaxed);
        self.peak_r_bits
            .store((self.peak_r as f32).to_bits(), Ordering::Relaxed);
        self.rms_l_bits
            .store((rms_l as f32).to_bits(), Ordering::Relaxed);
        self.rms_r_bits
            .store((rms_r as f32).to_bits(), Ordering::Relaxed);
        self.lufs_bits
            .store((m_lufs as f32).to_bits(), Ordering::Relaxed);
    }

    fn finish_callback(
        &mut self,
        samples: &[[f32; 2]],
        played_now: u64,
        dev_sr: u32,
        total_dur_cb: &AtomicU64,
        pos_cb: &AtomicU64,
    ) {
        self.update_block(samples);
        if played_now > 0 {
            let td = f64::from_bits(total_dur_cb.load(Ordering::Relaxed));
            let prev = f64::from_bits(pos_cb.load(Ordering::Acquire));
            let next_pos = (prev + (played_now as f64 / dev_sr as f64)).min(td);
            pos_cb.store(next_pos.to_bits(), Ordering::Release);
        }
    }
}

fn empty_edl() -> Edl {
    Edl {
        schema_version: "3.0.0".into(),
        project_id: String::new(),
        uniqueness_seed: 1,
        total_duration_sec: 60,
        sample_rate: 48000,
        target_lufs: -17.0,
        true_peak_max_dbtp: -1.0,
        cached_calibration_gain: None,
        sensation: None,
        tracks: Vec::new(),
        chapter_markers: Vec::new(),
        headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
        creative_brief: None,
        master_automation: None,
        bass_mono_hz: None,
    }
}

/// Mixer guardado entre um play e outro: as gravações já lidas (no Google Drive cada uma
/// custa dezenas de ms) ficam na memória e o play seguinte começa na hora.
struct Parked {
    project_id: String,
    sample_rate: u32,
    mixer: ChunkedMixer,
}

const NO_SEEK: u64 = u64::MAX;

fn pick_device(preferred: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    match preferred.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pref) => host
            .output_devices()
            .ok()
            .and_then(|mut devs| devs.find(|d| d.name().map(|n| n.eq_ignore_ascii_case(pref)).unwrap_or(false)))
            .or_else(|| host.default_output_device()),
        None => host.default_output_device(),
    }
}

/// Ganho de calibração sem atraso: o salvo no EDL vale para ouvir (a exportação confere
/// de novo); sem ele, mede (e a medida fica memorizada para os próximos plays).
fn quick_calibration_gain(edl: &Edl, mixer: &mut ChunkedMixer) -> Result<f64> {
    match edl.cached_calibration_gain {
        Some(cached) if cached.is_finite() && crate::edl::CALIBRATION_GAIN.contains(&cached) => Ok(cached),
        _ => render::resolve_calibration_gain(edl, mixer),
    }
}

fn mixer_for(parked: &Mutex<Option<Parked>>, edl: &Edl, db_path: &PathBuf, roots: &[String], cache_dir: &PathBuf) -> Result<ChunkedMixer> {
    let reused = parked.lock().ok().and_then(|mut slot| slot.take())
        .filter(|p| p.project_id == edl.project_id && p.sample_rate == edl.sample_rate);
    match reused {
        Some(p) => {
            let mut mixer = p.mixer;
            mixer.sync_clip_paths(edl, db_path, roots)?;
            Ok(mixer)
        }
        None => ChunkedMixer::new(edl, db_path, roots, Some(cache_dir)).map(ChunkedMixer::for_realtime),
    }
}

struct PlayerSession {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaySpan { pub start: f64, pub end: f64, pub repeat: bool }

impl PlaySpan {
    /// O que se ouve acabou de cruzar o fim do trecho. Quem pulou para depois dele continua livre.
    fn finished(&self, before: f64, now: f64) -> bool { before < self.end && now >= self.end }
}

pub struct NativePlayer {
    playing: Arc<AtomicBool>,
    position_bits: Arc<AtomicU64>,
    live_edl: Arc<RwLock<Edl>>,
    edl_rev: Arc<AtomicU64>,
    peak_l_bits: Arc<AtomicU32>,
    peak_r_bits: Arc<AtomicU32>,
    rms_l_bits: Arc<AtomicU32>,
    rms_r_bits: Arc<AtomicU32>,
    momentary_lufs_bits: Arc<AtomicU32>,
    session: Mutex<Option<PlayerSession>>,
    /// Pedido de pulo para o play em andamento (`NO_SEEK` = nenhum).
    seek_bits: Arc<AtomicU64>,
    seek_clock: Arc<SeekClock>,
    /// Trecho em escuta: no fim ele volta ao começo (`repeat`) ou para sozinho.
    span: Arc<Mutex<Option<PlaySpan>>>,
    /// Volume de escuta (0–1). Só a prévia: não muda a mixagem nem a exportação.
    volume_bits: Arc<AtomicU32>,
    parked: Arc<Mutex<Option<Parked>>>,
    /// Muda a cada stop: um play que ainda estava preparando o som descobre que foi
    /// cancelado e não começa a tocar (antes ele tocava sem ter como parar).
    generation: AtomicU64,
    /// Um play por vez: dois plays juntos deixavam um som órfão tocando.
    play_lock: Mutex<()>,
}

impl Default for NativePlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl NativePlayer {
    pub fn new() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)),
            position_bits: Arc::new(AtomicU64::new(0.0f64.to_bits())),
            live_edl: Arc::new(RwLock::new(empty_edl())),
            edl_rev: Arc::new(AtomicU64::new(0)),
            peak_l_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            peak_r_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            rms_l_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            rms_r_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            momentary_lufs_bits: Arc::new(AtomicU32::new((-70.0f32).to_bits())),
            session: Mutex::new(None),
            seek_clock: Arc::default(),
            span: Arc::default(),
            seek_bits: Arc::new(AtomicU64::new(NO_SEEK)),
            volume_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            parked: Arc::new(Mutex::new(None)),
            generation: AtomicU64::new(0),
            play_lock: Mutex::new(()),
        }
    }

    fn reset_meters(&self) {
        self.peak_l_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.peak_r_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.rms_l_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.rms_r_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.momentary_lufs_bits
            .store((-70.0f32).to_bits(), Ordering::Relaxed);
    }

    pub fn update_edl(&self, edl: Edl) {
        if let Ok(mut guard) = self.live_edl.write() {
            *guard = edl;
        }
        self.edl_rev.fetch_add(1, Ordering::AcqRel);
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        let old = self.session.lock().unwrap().take();
        self.playing.store(false, Ordering::Release);
        if let Some(mut sess) = old {
            sess.stop.store(true, Ordering::Release);
            if let Some(h) = sess.handle.take() {
                h.thread().unpark();
                let _ = h.join();
            }
        }
        self.seek_clock.transport.store(0, Ordering::Release);
        self.seek_clock.resume_us.store(0, Ordering::Release);
        self.reset_meters();
    }

    pub fn preview_pause(&self, paused: bool) -> bool {
        let Ok(session) = self.session.lock() else { return false };
        if session.is_none() || !self.playing.load(Ordering::Acquire) { return false; }
        let clock = &self.seek_clock;
        if paused {
            clock.transport.store(u64::MAX, Ordering::Release);
        } else if clock.transport.load(Ordering::Acquire) == u64::MAX {
            clock.resume_us.store(0, Ordering::Release);
            clock.transport.store(micros().max(1), Ordering::Release);
        }
        true
    }

    /// `None` volta à escuta normal. Vale para o que já toca e para o próximo play.
    pub fn set_span(&self, span: Option<PlaySpan>) {
        *self.span.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            span.filter(|s| s.start.is_finite() && s.end.is_finite() && s.start >= 0.0 && s.end - s.start >= 0.05);
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume_bits.store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Pula para outra posição sem reiniciar o som (arrastar a agulha, voltar, capítulos).
    /// Devolve falso quando nada está tocando.
    pub fn seek(&self, sec: f64) -> bool {
        if !sec.is_finite() || !self.playing.load(Ordering::Acquire) { return false; }
        let Ok(session) = self.session.lock() else { return false };
        let Some(handle) = session.as_ref().and_then(|s| s.handle.as_ref()) else { return false };
        let sec = sec.max(0.0);
        self.position_bits.store(sec.to_bits(), Ordering::Release);
        self.seek_clock.requested.store(micros(),Ordering::Release);
        self.seek_clock.ready.store(0,Ordering::Release);
        self.seek_clock.elapsed.store(0,Ordering::Release);
        self.seek_bits.store(sec.to_bits(), Ordering::Release);
        handle.thread().unpark();
        true
    }

    /// Deixa o mixer pronto (gravações lidas e volume calculado) antes do primeiro play.
    pub fn prepare(&self, edl: Edl, db_path: PathBuf, roots: Vec<String>, cache_dir: PathBuf, start_sec: f64, preferred_device: Option<String>) {
        if self.session.lock().map(|s| s.is_some()).unwrap_or(true) {
            return;
        }
        let parked = Arc::clone(&self.parked);
        thread::spawn(move || {
            let Some(device) = pick_device(preferred_device.as_deref()) else { return };
            let Ok(config) = device.default_output_config() else { return };
            let mut edl = edl;
            let dev_sr = config.sample_rate().0;
            if dev_sr == 44100 || dev_sr == 48000 {
                edl.sample_rate = dev_sr;
            }
            let Ok(mut mixer) = mixer_for(&parked, &edl, &db_path, &roots, &cache_dir) else { return };
            let Ok(gain) = quick_calibration_gain(&edl, &mut mixer) else { return };
            let start = start_sec.clamp(0.0, (edl.total_duration_sec as f64 - 0.2).max(0.0));
            if mixer.render_window(&edl, start, 0.10, gain).is_err() {
                return;
            }
            if let Ok(mut slot) = parked.lock() {
                if slot.is_none() {
                    *slot = Some(Parked { project_id: edl.project_id.clone(), sample_rate: edl.sample_rate, mixer });
                }
            }
        });
    }

    pub fn position(&self) -> NativePlaybackState {
        let is_playing = self.playing.load(Ordering::Acquire);
        if !is_playing || self.seek_clock.transport.load(Ordering::Acquire) == u64::MAX {
            return NativePlaybackState {
                resume_callback_us: 0,
                seek_callback_us: 0, seek_ready_us:0, output_period_us:0, seek_cache_hit:false, underrun_frames:self.seek_clock.underruns.load(Ordering::Relaxed),
                is_playing: false,
                position_sec: f64::from_bits(self.position_bits.load(Ordering::Acquire)),
                peak_l: 0.0,
                peak_r: 0.0,
                rms_l: 0.0,
                rms_r: 0.0,
                momentary_lufs: -70.0,
            };
        }
        NativePlaybackState {
            resume_callback_us: self.seek_clock.resume_us.load(Ordering::Acquire),
            seek_callback_us: self.seek_clock.elapsed.load(Ordering::Acquire),
            seek_ready_us:self.seek_clock.ready.load(Ordering::Acquire), output_period_us:self.seek_clock.period.load(Ordering::Relaxed),
            seek_cache_hit:self.seek_clock.hit.load(Ordering::Acquire), underrun_frames:self.seek_clock.underruns.load(Ordering::Relaxed),
            is_playing: true,
            position_sec: f64::from_bits(self.position_bits.load(Ordering::Acquire)),
            peak_l: f32::from_bits(self.peak_l_bits.load(Ordering::Relaxed)),
            peak_r: f32::from_bits(self.peak_r_bits.load(Ordering::Relaxed)),
            rms_l: f32::from_bits(self.rms_l_bits.load(Ordering::Relaxed)),
            rms_r: f32::from_bits(self.rms_r_bits.load(Ordering::Relaxed)),
            momentary_lufs: f32::from_bits(self.momentary_lufs_bits.load(Ordering::Relaxed)),
        }
    }

    pub fn play(
        &self,
        edl: Edl,
        db_path: PathBuf,
        roots: Vec<String>,
        cache_dir: PathBuf,
        start_sec: f64,
        preferred_device: Option<String>, exclusive:bool, mini: bool,
    ) -> Result<PreviewResult> {
        let _one_at_a_time = self.play_lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.stop();
        let generation = self.generation.load(Ordering::Acquire);

        let total_dur = (edl.total_duration_sec as f64).max(1.0);
        let start = start_sec.clamp(0.0, (total_dur - 0.1).max(0.0));
        self.position_bits.store(start.to_bits(), Ordering::Release);

        if let Ok(mut guard) = self.live_edl.write() {
            *guard = edl.clone();
        }
        let initial_rev = self.edl_rev.load(Ordering::Acquire);

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let playing_bg = Arc::clone(&self.playing);
        let pos_bg = Arc::clone(&self.position_bits);
        let live_edl_bg = Arc::clone(&self.live_edl);
        let edl_rev_bg = Arc::clone(&self.edl_rev);
        let peak_l_bg = Arc::clone(&self.peak_l_bits);
        let peak_r_bg = Arc::clone(&self.peak_r_bits);
        let rms_l_bg = Arc::clone(&self.rms_l_bits);
        let rms_r_bg = Arc::clone(&self.rms_r_bits);
        let lufs_bg = Arc::clone(&self.momentary_lufs_bits);
        let clock = self.seek_clock.clone();
        clock.underruns.store(0, Ordering::Relaxed);
        let seek_bg = Arc::clone(&self.seek_bits);
        let span_bg = Arc::clone(&self.span);
        let volume_bg = Arc::clone(&self.volume_bits);
        let parked_bg = Arc::clone(&self.parked);
        self.seek_bits.store(NO_SEEK, Ordering::Release);

        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        let edl_ret_lufs = edl.target_lufs;
        let edl_ret_tp = edl.true_peak_max_dbtp;

        let handle = thread::spawn(move || {
            let setup = || -> Result<(
                cpal::Stream,
                Arc<StereoRing>,
                Arc<AtomicBool>,
                Arc<AtomicU64>,
                ChunkedMixer,
                Edl,
                f64,
                u32,
                f64,
            )> {
                let device = pick_device(preferred_device.as_deref())
                .ok_or_else(|| anyhow!("nenhum dispositivo de saída de áudio encontrado"))?;
                let supported = device.default_output_config()?;
                let sample_format = if exclusive {SampleFormat::I16} else {supported.sample_format()};
                let dev_sr = supported.sample_rate().0.max(8000);
                let dev_ch = supported.channels().max(1) as usize;
                let mut stream_config: StreamConfig = supported.clone().into();
                // The shared Windows engine negotiates the actual supported period.
                // `Exclusive` só existe no cpal do Windows: precisa ser `cfg`, não `cfg!`.
                #[cfg(windows)]
                { stream_config.buffer_size=if exclusive {cpal::BufferSize::Exclusive} else {cpal::BufferSize::Fixed(preview_period_frames(dev_sr, &device.name().unwrap_or_default(), mini))}; }

                let mut mix_edl = edl;
                if dev_sr == 44100 || dev_sr == 48000 {
                    mix_edl.sample_rate = dev_sr;
                }

                let mut mixer = mixer_for(&parked_bg, &mix_edl, &db_path, &roots, &cache_dir)?;
                let cal_gain = quick_calibration_gain(&mix_edl, &mut mixer)?;

                let mut queue=StereoRing::new((dev_sr as usize * 3).max(48000));
                queue.seek_clock=clock.clone();
                let ring=Arc::new(queue);
                let eof_flag = Arc::new(AtomicBool::new(false));
                let total_dur_bits = Arc::new(AtomicU64::new(total_dur.to_bits()));

                // Pré-aquece primeiros 0.10s para partida instantânea e responsividade em hot-reload
                let first_win = (total_dur - start).min(0.10).max(0.02);
                let mut first_chunk = render_resampled_chunk(
                    &mut mixer,
                    &mix_edl,
                    start,
                    first_win,
                    cal_gain,
                    dev_sr,
                )?;
                apply_smooth_fade_in(&mut first_chunk, dev_sr, 12.0);
                let mut pushed = 0;
                while pushed < first_chunk.len() {
                    pushed += ring.push_slice(&first_chunk[pushed..]);
                    if pushed < first_chunk.len() {
                        break;
                    }
                }
                let next_mix_sec = start + first_win;
                if next_mix_sec >= total_dur {
                    eof_flag.store(true, Ordering::Release);
                }

                let ring_cb = Arc::clone(&ring);
                let eof_cb = Arc::clone(&eof_flag);
                let playing_cb = Arc::clone(&playing_bg);
                let pos_cb = Arc::clone(&pos_bg);
                let stop_cb = Arc::clone(&stop_bg);
                let vol_cb = Arc::clone(&volume_bg);
                let total_dur_cb = Arc::clone(&total_dur_bits);
                let mut meter = LiveMeterTracker::new(
                    dev_sr as f64,
                    peak_l_bg,
                    peak_r_bg,
                    rms_l_bg,
                    rms_r_bg,
                    lufs_bg,
                );
                let mut cb_samples: Vec<[f32; 2]> = Vec::with_capacity(4096);

                let mut gate = PreviewGate::new(dev_sr);
                let stream = match sample_format {
                    SampleFormat::F32 => device.build_output_stream(
                        &stream_config,
                        move |out: &mut [f32], _| {
                            if stop_cb.load(Ordering::Acquire) {
                                out.fill(0.0);
                                return;
                            }
                            let paused = ring_cb.seek_clock.begin_block(ring_cb.available_read() > 0);
                            if paused && gate.gain == 0.0 {
                                out.fill(0.0);
                                return;
                            }
                            ring_cb.seek_clock.period.store((out.len()/dev_ch) as u64*1_000_000/dev_sr as u64, Ordering::Relaxed);
                            cb_samples.clear();
                            let vol = f32::from_bits(vol_cb.load(Ordering::Relaxed));
                            let mut played_now = 0u64;
                            for frame in out.chunks_mut(dev_ch) {
                                if paused && gate.gain == 0.0 {
                                    frame.fill(0.0);
                                    continue;
                                }
                                let vol = vol * gate.next_gain(paused);
                                if let Some([l, r]) = ring_cb.pop_one().map(|[l, r]| [l * vol, r * vol]) {
                                    write_frame_f32(frame, l, r);
                                    cb_samples.push([l, r]);
                                    played_now += 1;
                                } else {
                                    frame.fill(0.0);
                                    cb_samples.push([0.0, 0.0]);
                                    if eof_cb.load(Ordering::Acquire) {
                                        playing_cb.store(false, Ordering::Release);
                                    }
                                }
                            }
                            if played_now < cb_samples.len() as u64 && !eof_cb.load(Ordering::Acquire) {
                                ring_cb.seek_clock.underruns.fetch_add(cb_samples.len() as u64 - played_now, Ordering::Relaxed);
                            }
                            meter.finish_callback(
                                &cb_samples,
                                played_now,
                                dev_sr,
                                &total_dur_cb,
                                &pos_cb,
                            );
                        },
                        |_| {},
                        None,
                    )?,
                    SampleFormat::I16 => device.build_output_stream(
                        &stream_config,
                        move |out: &mut [i16], _| {
                            if stop_cb.load(Ordering::Acquire) {
                                out.fill(0);
                                return;
                            }
                            let paused = ring_cb.seek_clock.begin_block(ring_cb.available_read() > 0);
                            if paused && gate.gain == 0.0 {
                                out.fill(0);
                                return;
                            }
                            ring_cb.seek_clock.period.store((out.len()/dev_ch) as u64*1_000_000/dev_sr as u64, Ordering::Relaxed);
                            cb_samples.clear();
                            let vol = f32::from_bits(vol_cb.load(Ordering::Relaxed));
                            let mut played_now = 0u64;
                            for frame in out.chunks_mut(dev_ch) {
                                if paused && gate.gain == 0.0 {
                                    frame.fill(0);
                                    continue;
                                }
                                let vol = vol * gate.next_gain(paused);
                                if let Some([l, r]) = ring_cb.pop_one().map(|[l, r]| [l * vol, r * vol]) {
                                    let li = (l.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                                    let ri = (r.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                                    if frame.len() == 1 {
                                        frame[0] = ((li as i32 + ri as i32) / 2) as i16;
                                    } else {
                                        frame[0] = li;
                                        frame[1] = ri;
                                        for extra in &mut frame[2..] {
                                            *extra = 0;
                                        }
                                    }
                                    cb_samples.push([l, r]);
                                    played_now += 1;
                                } else {
                                    frame.fill(0);
                                    cb_samples.push([0.0, 0.0]);
                                    if eof_cb.load(Ordering::Acquire) {
                                        playing_cb.store(false, Ordering::Release);
                                    }
                                }
                            }
                            if played_now < cb_samples.len() as u64 && !eof_cb.load(Ordering::Acquire) {
                                ring_cb.seek_clock.underruns.fetch_add(cb_samples.len() as u64 - played_now, Ordering::Relaxed);
                            }
                            meter.finish_callback(
                                &cb_samples,
                                played_now,
                                dev_sr,
                                &total_dur_cb,
                                &pos_cb,
                            );
                        },
                        |_| {},
                        None,
                    )?,
                    SampleFormat::U16 => device.build_output_stream(
                        &stream_config,
                        move |out: &mut [u16], _| {
                            if stop_cb.load(Ordering::Acquire) {
                                out.fill(32768);
                                return;
                            }
                            let paused = ring_cb.seek_clock.begin_block(ring_cb.available_read() > 0);
                            if paused && gate.gain == 0.0 {
                                out.fill(32768);
                                return;
                            }
                            ring_cb.seek_clock.period.store((out.len()/dev_ch) as u64*1_000_000/dev_sr as u64, Ordering::Relaxed);
                            cb_samples.clear();
                            let vol = f32::from_bits(vol_cb.load(Ordering::Relaxed));
                            let mut played_now = 0u64;
                            for frame in out.chunks_mut(dev_ch) {
                                if paused && gate.gain == 0.0 {
                                    frame.fill(32768);
                                    continue;
                                }
                                let vol = vol * gate.next_gain(paused);
                                if let Some([l, r]) = ring_cb.pop_one().map(|[l, r]| [l * vol, r * vol]) {
                                    let lu = ((l.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0).round() as u16;
                                    let ru = ((r.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0).round() as u16;
                                    if frame.len() == 1 {
                                        frame[0] = ((lu as u32 + ru as u32) / 2) as u16;
                                    } else {
                                        frame[0] = lu;
                                        frame[1] = ru;
                                        for extra in &mut frame[2..] {
                                            *extra = 32768;
                                        }
                                    }
                                    cb_samples.push([l, r]);
                                    played_now += 1;
                                } else {
                                    frame.fill(32768);
                                    cb_samples.push([0.0, 0.0]);
                                    if eof_cb.load(Ordering::Acquire) {
                                        playing_cb.store(false, Ordering::Release);
                                    }
                                }
                            }
                            if played_now < cb_samples.len() as u64 && !eof_cb.load(Ordering::Acquire) {
                                ring_cb.seek_clock.underruns.fetch_add(cb_samples.len() as u64 - played_now, Ordering::Relaxed);
                            }
                            meter.finish_callback(
                                &cb_samples,
                                played_now,
                                dev_sr,
                                &total_dur_cb,
                                &pos_cb,
                            );
                        },
                        |_| {},
                        None,
                    )?,
                    other => return Err(anyhow!("formato de amostra não suportado: {:?}", other)),
                };

                stream.play()?;
                Ok((
                    stream,
                    ring,
                    eof_flag,
                    total_dur_bits,
                    mixer,
                    mix_edl,
                    cal_gain,
                    dev_sr,
                    next_mix_sec,
                ))
            };

            let (
                stream,
                ring,
                eof_flag,
                total_dur_bits,
                mut mixer,
                mut mix_edl,
                mut cal_gain,
                dev_sr,
                mut cur_sec,
            ) = match setup() {
                Ok(res) => {
                    playing_bg.store(true, Ordering::Release);
                    let _ = ready_tx.send(Ok(()));
                    res
                }
                Err(e) => {
                    playing_bg.store(false, Ordering::Release);
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };

            let mut seen_rev = initial_rev;
            let mut total_dur_cur = total_dur;
            let target_fill = ((dev_sr as f64 * 0.22).round() as usize).min(ring.cap - 1024);

            let mut fade_next = false;
            let mut request_time=0;
            // Cache only the first audible block. Re-render in parallel with its playback
            // to reproduce the exact filter and limiter state for the next block.
            let mut heads: std::collections::VecDeque<(u64,Vec<[f32;2]>)> = Default::default();
            let publish = |frames: &[[f32;2]], at:u64, hit:bool| {
                let first=ring.write_seq.load(Ordering::Acquire);
                ring.marked_at.store(at,Ordering::Relaxed);
                ring.marker.store(first,Ordering::Release);
                let written=ring.push_slice(frames);
                debug_assert_eq!(written,frames.len());
                clock.hit.store(hit,Ordering::Release);
                clock.ready.store(micros().saturating_sub(at),Ordering::Release);
                ring.read_seq.fetch_max(first,Ordering::AcqRel);
            };
            let mut heard = start;
            while !stop_bg.load(Ordering::Acquire) {
                // Pela posição audível, não pela renderizada: o anel guarda 0,2 s à frente.
                let now = f64::from_bits(pos_bg.load(Ordering::Acquire));
                let before = std::mem::replace(&mut heard, now);
                {
                    let mut span = span_bg.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if let Some(done) = span.filter(|s| s.finished(before, now) && now - before < 1.0) {
                        if !done.repeat { *span = None; break; }
                        clock.requested.store(micros(), Ordering::Release);
                        // Um pulo da pessoa no mesmo instante vence.
                        let _ = seek_bg.compare_exchange(NO_SEEK, done.start.to_bits(), Ordering::AcqRel, Ordering::Relaxed);
                    }
                }
                let target = seek_bg.swap(NO_SEEK, Ordering::AcqRel);
                if target != NO_SEEK {
                    request_time=clock.requested.load(Ordering::Acquire);
                    // Preserve o áudio disponível até o primeiro bloco do novo ponto ficar pronto.
                    let to = f64::from_bits(target).clamp(0.0, (total_dur_cur - 0.05).max(0.0));
                    cur_sec = to;
                    pos_bg.store(to.to_bits(), Ordering::Release);
                    heard = to;
                    eof_flag.store(false, Ordering::Release);
                    playing_bg.store(true, Ordering::Release);
                    fade_next = true;
                }
                let rev_now = edl_rev_bg.load(Ordering::Acquire);
                if rev_now != seen_rev {
                    seen_rev = rev_now;
                    heads.clear();
                    if let Ok(guard) = live_edl_bg.read() {
                        let mut next_edl = guard.clone();
                        if dev_sr == 44100 || dev_sr == 48000 {
                            next_edl.sample_rate = dev_sr;
                        }
                        if let Some(g) = next_edl.cached_calibration_gain {
                            if g.is_finite() && crate::edl::CALIBRATION_GAIN.contains(&g) {
                                cal_gain = g;
                            }
                        }
                        mix_edl = next_edl;
                        total_dur_cur = (mix_edl.total_duration_sec as f64).max(1.0);
                        total_dur_bits.store(total_dur_cur.to_bits(), Ordering::Release);
                    }
                    let _ = mixer.sync_clip_paths(&mix_edl, &db_path, &roots);

                    // Os frames já enfileirados continuam tocando. A revisão entra
                    // no próximo bloco, no mesmo relógio de renderização.
                    eof_flag.store(cur_sec >= total_dur_cur, Ordering::Release);
                }

                if cur_sec >= total_dur_cur {
                    eof_flag.store(true, Ordering::Release);
                    if ring.available_read() == 0 || !playing_bg.load(Ordering::Acquire) {
                        break;
                    }
                    thread::park_timeout(Duration::from_millis(12));
                    continue;
                }

                if fade_next || ring.available_read() < target_fill {
                    let key=cur_sec.to_bits();
                    let period_us=clock.period.load(Ordering::Relaxed).clamp(2000,40000);
                    // Cover at least one full device callback after dropping limiter priming.
                    // Do not publish a tiny head on a fast device: a decoder page fault
                    // during the following block would otherwise starve the callback.
                    let first_len=(0.005 + period_us as f64/1e6).max(0.020);
                    let win = (total_dur_cur - cur_sec).min(if fade_next { first_len } else if ring.available_read() > dev_sr as usize / 20 { 0.004 } else { 0.006 });
                    if win <= 0.0001 {
                        cur_sec = total_dur_cur;
                        continue;
                    }
                    let cached=fade_next && heads.iter().any(|(time,frames)|{
                        if *time!=key || frames.len()!=(win*dev_sr as f64).round() as usize-(0.004*dev_sr as f64).round() as usize{return false}
                        publish(frames,request_time,true);
                        true
                    });
                    if fade_next {mixer.reset_seek();}
                    match render_resampled_chunk(&mut mixer, &mix_edl, cur_sec, win, cal_gain, dev_sr)
                    {
                        Ok(mut chunk) => {
                            // O usuário pode ter arrastado novamente durante a leitura.
                            if seek_bg.load(Ordering::Acquire) != NO_SEEK && ring.available_read() > dev_sr as usize / 125 { continue; }
                            if fade_next {
                                // A reset clears the true peak limiter's lookahead. Do not enqueue its priming zeros.
                                let delay=(0.004*dev_sr as f64).round() as usize;
                                if chunk.len()>delay{chunk.drain(..delay);}
                                apply_smooth_fade_in(&mut chunk, dev_sr, 0.8);
                                if !cached {
                                    publish(&chunk,request_time,false);
                                    if heads.len()>=128 {heads.pop_front();}
                                    heads.push_back((key,std::mem::take(&mut chunk)));
                                } else {
                                    chunk.clear();
                                }
                                pos_bg.store(cur_sec.to_bits(), Ordering::Release);
                                fade_next = false;
                            }
                            let mut off = 0;
                            while off < chunk.len() && !stop_bg.load(Ordering::Acquire) {

                                let n = ring.push_slice(&chunk[off..]);
                                off += n;
                                if off < chunk.len() {
                                    thread::park_timeout(Duration::from_millis(4));
                                }
                            }
                            cur_sec += win;
                        }
                        Err(_) => {
                            eof_flag.store(true, Ordering::Release);
                            break;
                        }
                    }
                } else {
                    thread::park_timeout(Duration::from_millis(6));
                }
            }

            playing_bg.store(false, Ordering::Release);
            drop(stream);
            if let Ok(mut slot) = parked_bg.lock() {
                *slot = Some(Parked { project_id: mix_edl.project_id.clone(), sample_rate: mix_edl.sample_rate, mixer });
            }
        });

        match ready_rx.recv() {
            Ok(Ok(())) => {
                let mut session = self.session.lock().unwrap();
                if self.generation.load(Ordering::Acquire) != generation {
                    // Pausaram enquanto o som carregava: este não toca.
                    drop(session);
                    stop.store(true, Ordering::Release);
                    let _ = handle.join();
                    self.playing.store(false, Ordering::Release);
                    return Err(anyhow!("reprodução cancelada"));
                }
                if let Some(mut old) = session.take() {
                    old.stop.store(true, Ordering::Release);
                    if let Some(h) = old.handle.take() { let _ = h.join(); }
                }
                *session = Some(PlayerSession {
                    stop,
                    handle: Some(handle),
                });
                drop(session);
                Ok(PreviewResult {
                    path: String::new(),
                    start_sec: start,
                    duration_sec: (total_dur - start).max(0.0),
                    integrated_lufs: edl_ret_lufs,
                    true_peak_dbtp: edl_ret_tp,
                })
            }
            Ok(Err(msg)) => {
                let _ = handle.join();
                Err(anyhow!(msg))
            }
            Err(_) => {
                let _ = handle.join();
                Err(anyhow!("falha ao inicializar thread de reprodução WASAPI"))
            }
        }
    }
}

impl Drop for NativePlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn apply_smooth_fade_in(buf: &mut [[f32; 2]], sr: u32, fade_ms: f64) {
    let n = (((fade_ms / 1000.0) * sr as f64).round() as usize).min(buf.len());
    if n <= 1 {
        return;
    }
    for (i, s) in buf[..n].iter_mut().enumerate() {
        let u = i as f64 / n as f64;
        let g = (0.5 * (1.0 - (u * std::f64::consts::PI).cos())) as f32;
        s[0] *= g;
        s[1] *= g;
    }
}

#[inline]
fn write_frame_f32(frame: &mut [f32], l: f32, r: f32) {
    if frame.len() == 1 {
        frame[0] = 0.5 * (l + r);
    } else {
        frame[0] = l;
        frame[1] = r;
        for extra in &mut frame[2..] {
            *extra = 0.0;
        }
    }
}

fn render_resampled_chunk(
    mixer: &mut ChunkedMixer,
    edl: &Edl,
    start_sec: f64,
    dur_sec: f64,
    cal_gain: f64,
    target_sr: u32,
) -> Result<Vec<[f32; 2]>> {
    let frames = mixer.render_window(edl, start_sec, dur_sec, cal_gain)?;
    if edl.sample_rate == target_sr || frames.is_empty() {
        return Ok(frames);
    }
    let out_len = ((frames.len() as f64) * (target_sr as f64 / edl.sample_rate as f64)).round() as usize;
    Ok(dsp::resample_sinc_stereo(
        &frames,
        edl.sample_rate,
        target_sr,
        Some(out_len),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::edl::{ColorToken, CrossfadeCurve, RemixMode, Segment, Track, TrackRole};
    use std::fs::File;
    use std::io::{BufWriter, Write};

    #[test]
    fn whole_period_for_virtual_preview_only() {
        assert_eq!(preview_period_frames(96000, "SteelSeries Sonar - Gaming", true), 288);
        assert_eq!(preview_period_frames(48000, "SteelSeries Sonar - Chat", true), 144);
        assert_eq!(preview_period_frames(96000, "SteelSeries Sonar - Gaming", false), 96);
        assert_eq!(preview_period_frames(48000, "USB", true), 48);
    }

    #[test]
    fn a_span_ends_only_when_playback_crosses_its_end() {
        let span = PlaySpan { start: 3.0, end: 9.0, repeat: true };
        assert!(span.finished(8.99, 9.0) && !span.finished(8.0, 8.99) && !span.finished(12.0, 12.01));
        let player = NativePlayer::new();
        player.set_span(Some(span));
        assert_eq!(*player.span.lock().unwrap(), Some(span));
        player.set_span(Some(PlaySpan { end: 3.0, ..span }));
        assert_eq!(*player.span.lock().unwrap(), None);
    }

    #[test]
    fn preview_gate_returns_to_unity_without_overshoot() {
        for rate in [44100, 48000, 96000] {
            let mut gate = PreviewGate::new(rate);
            for _ in 0..rate / 1000 + 2 {
                let last = gate.gain;
                assert!((0.0..=last).contains(&gate.next_gain(true)));
            }
            assert_eq!(gate.gain, 0.0);
            for _ in 0..rate / 1000 + 2 {
                let last = gate.gain;
                assert!((last..=1.0).contains(&gate.next_gain(false)));
            }
            assert_eq!(gate.next_gain(false), 1.0);
        }
    }

    #[test]
    fn preview_waits_for_buffer_and_keeps_paused_samples() {
        let ring = StereoRing::new(1024);
        let clock = &ring.seek_clock;
        clock.transport.store(u64::MAX, Ordering::Release);
        ring.push_slice(&[[0.33, -0.17]]);
        for _ in 0..100 {
            assert!(clock.begin_block(true));
        }
        clock.transport.store(1, Ordering::Release);
        assert!(!clock.begin_block(false));
        assert_eq!(clock.transport.load(Ordering::Acquire), 1);
        assert!(!clock.begin_block(true));
        assert_eq!(clock.transport.load(Ordering::Acquire), 0);
        assert_eq!(ring.pop_one(), Some([0.33, -0.17]));
    }

    #[test]
    fn stereo_ring_preserves_order_and_samples() {
        let ring = StereoRing::new(16);
        let src = vec![[0.25, -0.5], [0.75, 0.125], [-0.9, 0.9]];
        assert_eq!(ring.push_slice(&src), 3);
        assert_eq!(ring.available_read(), 3);
        assert_eq!(ring.pop_one(), Some([0.25, -0.5]));
        assert_eq!(ring.pop_one(), Some([0.75, 0.125]));
        assert_eq!(ring.pop_one(), Some([-0.9, 0.9]));
        assert_eq!(ring.pop_one(), None);
    }

    #[test]
    fn stereo_ring_clear_empties_unread_frames() {
        let ring = StereoRing::new(16);
        let src = vec![[0.1, -0.1]; 12];
        assert_eq!(ring.push_slice(&src), 12);
        assert_eq!(ring.available_read(), 12);
        ring.clear();
        assert_eq!(ring.available_read(), 0);
        assert_eq!(ring.pop_one(), None);

        let next = vec![[0.8, -0.8]; 4];
        assert_eq!(ring.push_slice(&next), 4);
        assert_eq!(ring.pop_one(), Some([0.8, -0.8]));
    }

    #[test]
    fn native_player_update_edl_stores_and_increments_rev() {
        let player = NativePlayer::new();
        assert_eq!(player.edl_rev.load(Ordering::Acquire), 0);
        let st = player.position();
        assert!(!st.is_playing);
        assert_eq!(st.peak_l, 0.0);
        assert_eq!(st.momentary_lufs, -70.0);

        let mut edl = empty_edl();
        edl.sensation = Some("foco".into());
        edl.target_lufs = -16.0;
        player.update_edl(edl);

        assert_eq!(player.edl_rev.load(Ordering::Acquire), 1);
        let stored = player.live_edl.read().unwrap();
        assert_eq!(stored.sensation.as_deref(), Some("foco"));
        assert_eq!(stored.target_lufs, -16.0);
    }

    #[test]
    fn render_resampled_chunk_uses_sinc_to_target_sr() {
        let base = std::env::temp_dir().join(format!("audion_rt_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let cat = vault.join("rain");
        std::fs::create_dir_all(&cat).unwrap();
        let db_path = base.join("catalog.sqlite");
        let wav = cat.join("tone_44k.wav");
        let sr = 44100u32;
        let frames = sr as usize * 3;
        {
            let mut w = BufWriter::new(File::create(&wav).unwrap());
            let data_bytes = (frames * 4) as u32;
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
            for i in 0..frames {
                let s = ((2.0 * std::f64::consts::PI * 1000.0 * (i as f64 / sr as f64)).sin() * 14000.0) as i16;
                w.write_all(&s.to_le_bytes()).unwrap();
                w.write_all(&s.to_le_bytes()).unwrap();
            }
            w.flush().unwrap();
        }
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&db_path, &roots, |_| {}).unwrap();
        let clips = catalog::search_library(&db_path, "", &[], None, None, 4).unwrap();
        let cid = clips[0].clip_id.clone();

        let edl = Edl {
            schema_version: "3.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            uniqueness_seed: 7,
            total_duration_sec: 60,
            sample_rate: 44100,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: Some(1.0),
            sensation: None,
            tracks: vec![Track {
                id: "trk".into(),
                name: "Tone".into(),
                role: TrackRole::BaseAmbience,
                color_token: Some(ColorToken::RainBlue),
                gain_db: 0.0,
                pan: 0.0,
                mute: Some(false),
                solo: Some(false), meander: None, gain_automation: None,
                dsp_chain: None,
                segments: vec![Segment {
                    edit: None, home_window_sec: None, stereo_width: None,
                    playback_trim: None,
                    segment_id: "seg".into(),
                    source_clip_id: cid,
                    source_start_sec: 0.0,
                    source_end_sec: 2.5,
                    timeline_start_sec: 4.0,
                    timeline_end_sec: 10.0,
                    remix_mode: RemixMode::OneShotEvent,
                    sub_slice_range_sec: None,
                    crossfade_ms: 30,
                    transition_in_crossfade_ms: None,
                    crossfade_curve: Some(CrossfadeCurve::Linear),
                    zero_crossing_snap_ms: None,
                    segment_seed: None,
                    slack_variation_pct: None,
                    micro_pitch_cents_range: None,
                    micro_gain_db_range: None,
                    perlin_intensity_mod: None,
                    automation_points: None,
                }],
            }],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };

        let mut mixer = ChunkedMixer::new(&edl, &db_path, &roots, None).unwrap();
        let out = render_resampled_chunk(&mut mixer, &edl, 4.5, 0.10, 1.0, 48000).unwrap();
        assert_eq!(out.len(), 4800);
        let rms = (out[500..4300].iter().map(|s| s[0] * s[0]).sum::<f32>() / 3800.0).sqrt();
        assert!(rms > 0.2, "resampled tone RMS too low: {}", rms);

        let _ = std::fs::remove_dir_all(&base);
    }
}
