//! Mixer streaming em blocos (`ChunkedMixer`). Mantém apenas um cache LRU pequeno das
//! fatias fonte em uso, mantendo a memória constante (< 200 MB) do 00:00:00 até 10:00:00.

use crate::catalog;
use crate::decode;
use crate::dsp::{self, AcousticBedSource, BinauralSleepLayer, HeadphoneCrossfeed, InterauralDelay, TrackProcessor, TruePeakLimiter};
use crate::edl::{DspChain, Edl, Segment, Track};
use crate::remix::{self, ResolvedSlice, SegmentJoin};
use crate::security;
use crate::util;
// Reserva margem para a reconstrução do pico entre amostras ao gravar PCM.
const TRUE_PEAK_MARGIN_DB: f64 = 0.35;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrackOverview {
    pub track_id: String,
    pub points: Vec<f32>,
}

// Quantas exportações desta thread usaram o processamento paralelo.
#[cfg(test)]
thread_local! { pub(crate) static PIPELINED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

/// Teto das gravações guardadas inteiras, somando todos os mixers do processo. Um minuto a
/// 48 kHz ocupa 22 MB. A gravação que não couber é lida em páginas de 12 s, com o limite
/// de `page_limit`. Quase todos os vídeos reais usam de 130 MB a 1 GB; um teto de 256 MB
/// mandaria a maioria reler o Google Drive a cada página.
const WHOLE_CACHE_MAX_BYTES: usize = 1024 * 1024 * 1024;
const FRAME_BYTES: usize = std::mem::size_of::<[f32; 2]>();

type ClipKey = (PathBuf, u32);

/// Gravações inteiras decodificadas, compartilhadas entre os mixers vivos do processo (a
/// exportação com cauda de loop abre dois). Referência fraca: quando o último mixer que
/// usa a gravação termina, a memória volta para o sistema.
#[derive(Default)]
struct WholeCache {
    clips: std::sync::Mutex<WholeClips>,
    loaded: std::sync::Condvar,
}

#[derive(Default)]
struct WholeClips {
    ready: HashMap<ClipKey, std::sync::Weak<Vec<[f32; 2]>>>,
    /// Em decodificação, com o espaço já reservado em bytes.
    loading: HashMap<ClipKey, usize>,
}

/// Devolve a reserva mesmo que a decodificação falhe.
struct Reservation<'a>(&'a WholeCache, ClipKey);

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.0.lock().loading.remove(&self.1);
        self.0.loaded.notify_all();
    }
}

impl WholeCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, WholeClips> {
        self.clips.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A gravação inteira na taxa pedida, se tiver menos de `max_sec` e couber em `max_bytes`.
    /// Decodifica fora da trava, para um mixer não esperar o outro.
    fn get(&self, path: &Path, sample_rate: u32, max_sec: f64, max_bytes: usize) -> Option<Arc<Vec<[f32; 2]>>> {
        let key = (path.to_path_buf(), sample_rate);
        let hit = |clips: &WholeClips| clips.ready.get(&key).and_then(std::sync::Weak::upgrade);
        if let Some(audio) = hit(&self.lock()) {
            return Some(audio);
        }
        let duration = decode::probe_metadata(path).ok()?.duration_sec;
        if duration >= max_sec - 1.0 {
            return None;
        }
        let need = ((duration + 1.0) * f64::from(sample_rate)) as usize * FRAME_BYTES;
        let mut clips = self.lock();
        while clips.loading.contains_key(&key) {
            clips = self.loaded.wait(clips).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        if let Some(audio) = hit(&clips) {
            return Some(audio);
        }
        clips.ready.retain(|_, clip| clip.strong_count() > 0);
        let used: usize = clips.ready.values().filter_map(std::sync::Weak::upgrade).map(|clip| clip.len() * FRAME_BYTES).sum();
        if used + clips.loading.values().sum::<usize>() + need > max_bytes {
            return None;
        }
        clips.loading.insert(key.clone(), need);
        drop(clips);
        let _reservation = Reservation(self, key.clone());
        let mut audio = decode::decode_window_stereo(path, 0.0, max_sec, sample_rate).ok()?;
        if audio.is_empty() || audio.len() as f64 >= (max_sec - 1.0) * sample_rate as f64 {
            return None;
        }
        audio.shrink_to_fit();
        let audio = Arc::new(audio);
        self.lock().ready.insert(key, Arc::downgrade(&audio));
        Some(audio)
    }
}

fn shared_whole(path: &Path, sample_rate: u32, max_sec: f64) -> Option<Arc<Vec<[f32; 2]>>> {
    static CACHE: std::sync::OnceLock<WholeCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(WholeCache::default).get(path, sample_rate, max_sec, WHOLE_CACHE_MAX_BYTES)
}

const MATCH_RAMP_SEC: f64 = 14.0;
const LIVE_DSP_TRANSITION_SEC: f64 = 0.03;

fn headphone_bs2b(edl: &Edl) -> bool {
    edl.headphone_binaural == Some(true) && edl.headphone_bs2b == Some(true)
}

struct TrackRenderDsp {
    chain: Option<DspChain>,
    processor: TrackProcessor,
    level: Fader,
    /// Quanto da respiração orgânica está valendo (0 a 1): ligar ou desligar tocando não estala.
    breath: f64,
    /// Atraso entre os ouvidos no modo fone BS2B.
    itd: Option<InterauralDelay>,
}

// WASAPI renders 4–6 ms blocks. A 30 ms ramp must survive several callbacks.
struct Fader {
    next: [f64; 2],
    target: [f64; 2],
    remaining: usize,
}

impl Fader {
    fn new(level: [f64; 2]) -> Self {
        Self { next: level, target: level, remaining: 0 }
    }

    fn apply(&mut self, buffer: &mut [[f64; 2]], target: [f64; 2], frames: usize) {
        if self.target != target {
            self.target = target;
            self.remaining = frames.saturating_sub(1);
        }
        let n = buffer.len().min(self.remaining);
        if n > 0 {
            let step = [
                (target[0] - self.next[0]) / self.remaining as f64,
                (target[1] - self.next[1]) / self.remaining as f64,
            ];
            for frame in &mut buffer[..n] {
                for c in 0..2 {
                    frame[c] *= self.next[c];
                    self.next[c] += step[c];
                }
            }
            self.remaining -= n;
        }
        if self.remaining == 0 {
            self.next = target;
            apply_track_levels(&mut buffer[n..], target);
        }
    }
}

fn apply_track_levels(buffer: &mut [[f64; 2]], level: [f64; 2]) {
    for [left, right] in buffer {
        *left *= level[0];
        *right *= level[1];
    }
}

fn blend_dsp_transition(to: &mut [[f64; 2]], from: &[[f64; 2]], transition_frames: usize) {
    let last = transition_frames.saturating_sub(1).max(1) as f64;
    for (i, ([new_l, new_r], [old_l, old_r])) in to.iter_mut().zip(from).enumerate() {
        let mix = i as f64 / last;
        *new_l = *old_l + (*new_l - *old_l) * mix;
        *new_r = *old_r + (*new_r - *old_r) * mix;
    }
}

#[derive(Clone, Copy)]
struct TrackJoin {
    region: SegmentJoin,
    from: usize,
    to: usize,
    level_db: Option<f64>,
    balance: bool,
}

#[derive(Clone, Copy)]
struct JoinEnvelope {
    region: SegmentJoin,
    correction_db: f64,
    guard: f64,
    entering: bool,
}

impl JoinEnvelope {
    fn gain(self, time: f64) -> f64 {
        let edge = if self.entering { self.region.end } else { self.region.start };
        let outside = if self.entering { time - edge } else { edge - time };
        if outside >= self.guard {
            return 1.0;
        }
        let fade = self.region.gain(time, self.entering) as f64;
        if self.correction_db == 0.0 {
            return fade;
        }
        let x = (1.0 - outside / self.guard.max(0.001)).clamp(0.0, 1.0);
        let smooth = x * x * (3.0 - 2.0 * x);
        fade * util::db_to_lin(self.correction_db * smooth)
    }
}

struct SegmentPlayback {
    slices: Vec<ResolvedSlice>,
    incoming: Option<usize>,
    outgoing: Option<usize>,
    ducks: Vec<(SegmentJoin, SegmentJoin)>,
    end: f64,
    edge_start: f64,
    edge_end: f64,
    fade_in: f64,
    fade_out: f64,
}

struct TrackPlayback {
    seed: u64,
    duration_sec: u64,
    segments: Vec<Segment>,
    playback: Vec<SegmentPlayback>,
    joins: Vec<TrackJoin>,
}

impl TrackPlayback {
    #[cfg(test)]
    fn compile(edl:&Edl,track:&Track)->Self{Self::compile_checked(edl,track,&HashMap::new())}
    fn compile_checked(edl:&Edl,track:&Track,sections:&HashMap<String,Vec<crate::analysis::SectionStat>>)->Self{
        let count = track.segments.len();
        let mut order: Vec<_> = (0..count).collect();
        order.sort_by(|&a, &b| track.segments[a].timeline_start_sec
            .total_cmp(&track.segments[b].timeline_start_sec));
        let mut joins_in = vec![None; count];
        let mut joins_out = vec![None; count];
        let mut predecessor = vec![None; count];
        let mut successor = vec![None; count];
        let mut ducks = vec![Vec::new(); count];
        let mut ends: Vec<_> = track.segments.iter().map(remix::playback_end).collect();
        let mut joins = Vec::new();
        let mut previous = None;
        for &b in &order {
            let Some(a) = previous else { previous = Some(b); continue };
            let left: &Segment = &track.segments[a];
            let right = &track.segments[b];
            let Some(region) = remix::segment_join(left, right) else {
                let contiguous_source = left.remix_mode == crate::edl::RemixMode::Direct
                    && right.remix_mode == crate::edl::RemixMode::Direct
                    && left.source_clip_id == right.source_clip_id
                    && (left.source_end_sec - right.source_start_sec).abs() < 1e-6
                    && (left.timeline_end_sec - right.timeline_start_sec).abs() < 1e-6;
                if contiguous_source || remix::consecutive_trim(left, right) {
                    predecessor[b] = Some(a);
                    successor[a] = Some(b);
                }
                previous = Some(b);
                continue;
            };
            if remix::playback_end(right) < remix::playback_end(left) - 1e-6 {
                let width = ((region.end - region.start) * 0.5).min(5.0);
                let entry = SegmentJoin { end: region.start + width, ..region };
                let exit = SegmentJoin { start: region.end - width, ..region };
                ducks[a].push((entry, exit));
                joins_in[b] = Some(joins.len());
                joins.push(TrackJoin { region: entry, from: a, to: b, level_db: Some(0.0), balance: false });
                joins_out[b] = Some(joins.len());
                joins.push(TrackJoin { region: exit, from: b, to: a, level_db: Some(0.0), balance: false });
            } else {
                let generated = |clip: &Segment| matches!(clip.remix_mode,
                    crate::edl::RemixMode::SubSliceShuffle | crate::edl::RemixMode::AuditionSeamlessRemix | crate::edl::RemixMode::SourceLoop
                    | crate::edl::RemixMode::TextureWeave);
                let balance = generated(left) && generated(right) && region.end - region.start <= 6.001;
                predecessor[b] = Some(a);
                successor[a] = Some(b);
                joins_out[a] = Some(joins.len());
                joins_in[b] = Some(joins.len());
                joins.push(TrackJoin { region, from: a, to: b, level_db: None, balance });
                ends[a] = ends[a].max(region.end);
                previous = Some(b);
            }
        }

        let mut first = (0..count).collect::<Vec<_>>();
        let mut last = first.clone();
        for &i in &order {
            if let Some(before) = predecessor[i] { first[i] = first[before]; }
        }
        for &i in order.iter().rev() {
            if let Some(after) = successor[i] { last[i] = last[after]; }
        }
        let playback = track.segments.iter().enumerate().map(|(i, seg)| {
            let incoming = joins_in[i];
            let outgoing = joins_out[i];
            let mut extended = seg.clone();
            extended.timeline_end_sec = ends[i];
            if let Some(trim) = &seg.playback_trim {
                extended.segment_id = trim.origin_id.clone();
                extended.timeline_start_sec -= trim.offset_sec;
                extended.timeline_end_sec = (extended.timeline_start_sec + trim.duration_sec).max(ends[i]);
            }
            let mut slices = remix::compile_segment(edl, &extended);
            if seg.remix_mode==crate::edl::RemixMode::TextureWeave {
                if let Some(map)=sections.get(&seg.source_clip_id){remix::steady_bed(seg,&mut slices,map);}
            }
            if let Some(slice) = slices.first_mut() { slice.fade_in_sec = 0.0; }
            if let Some(slice) = slices.last_mut() { slice.fade_out_sec = 0.0; }
            let edge_start = track.segments[first[i]].timeline_start_sec;
            let edge_end = ends[last[i]];
            let (entry, exit) = if seg.remix_mode == crate::edl::RemixMode::OneShotEvent {
                (0.35_f64, 2.0_f64)
            } else if seg.segment_id.starts_with("seg_rot_") {
                // Reentradas das texturas alternadas: não gastar 15 minutos em cada ataque.
                (12.0_f64, 12.0_f64)
            } else if edge_end - edge_start >= 900.0 {
                (900.0_f64, 5.0_f64)
            } else {
                (3.0_f64, 5.0_f64)
            };
            let cap = (edge_end - edge_start).max(0.0) * 0.25;
            let entry_cap = if entry < 900.0 {
                cap
            } else {
                (edge_end - edge_start).max(0.0)
            };
            let edited = |at: usize| track.segments[at].edit.as_ref();
            let fade_in = if edited(first[i]).is_some_and(|edit| edit.fade_in_sec.is_some()) || joins_in[first[i]].is_some() || edge_start <= 1e-6 { 0.0 } else { entry.min(entry_cap) };
            let fade_out = if edited(last[i]).is_some_and(|edit| edit.fade_out_sec.is_some()) || joins_out[last[i]].is_some() || edge_end >= edl.total_duration_sec as f64 - 1e-6 { 0.0 } else { exit.min(cap) };
            SegmentPlayback {
                slices, incoming, outgoing, ducks: std::mem::take(&mut ducks[i]), end: ends[i],
                edge_start, edge_end, fade_in, fade_out,
            }
        }).collect();

        Self {
            seed: edl.uniqueness_seed,
            duration_sec: edl.total_duration_sec,
            segments: track.segments.clone(),
            playback,
            joins,
        }
    }
}

/// Um pedaço de gravação como ele toca na camada, para a sessão leve do Audition.
pub(crate) struct PlayedClip {
    pub source_clip_id: String,
    pub source_sec: f64,
    pub start: f64,
    pub end: f64,
    pub gain: f64,
    pub fade_in: f64,
    pub fade_out: f64,
}

fn slice_gain(slice: &ResolvedSlice, time: f64) -> f64 {
    let elapsed = time - slice.timeline_start_sec;
    let remaining = slice.timeline_end_sec - time;
    let mut gain = slice.gain_linear as f64;
    if slice.fade_in_sec > 0.0 && elapsed < slice.fade_in_sec {
        gain *= remix::fade_gain(&slice.curve, elapsed / slice.fade_in_sec, true) as f64;
    }
    if slice.fade_out_sec > 0.0 && remaining < slice.fade_out_sec {
        gain *= remix::fade_gain(&slice.curve, 1.0 - remaining / slice.fade_out_sec, false) as f64;
    }
    gain
}
/// Largura do estéreo por meio/lado: `w` < 1 estreita (mais distante), > 1 alarga.
fn narrow(l: f64, r: f64, width: Option<f64>) -> [f64; 2] {
    let Some(w) = width else { return [l, r] };
    let (mid, side) = (0.5 * (l + r), 0.5 * (l - r) * w);
    [mid + side, mid - side]
}

fn read_sample(audio: &[[f32; 2]], position: f64, pitch: f64) -> Option<[f64; 2]> {
    if (pitch - 1.0).abs() < 1e-6 {
        return audio.get(position.round().max(0.0) as usize).map(|s| [s[0] as f64, s[1] as f64]);
    }
    (position < audio.len() as f64).then(|| dsp::sample_lanczos_table(audio, position))
}

pub struct ChunkedMixer {
    channels: Vec<ChunkedMixer>,
    pool: Option<rayon::ThreadPool>,
    page_limit: usize,
    guard: BedGuard,
    sample_rate: u32,
    allowed_roots: Vec<String>,
    cache_dir: Option<PathBuf>,
    clip_paths: HashMap<String, PathBuf>,
    merged_audio: HashMap<String, crate::clip_bounce::ProjectWave>,
    lru_order: VecDeque<(String, u64, u64)>,
    cache: HashMap<(String, u64, u64), Arc<Vec<[f32; 2]>>>,
    cached_audio_bytes: usize,
    /// Gravações curtas decodificadas inteiras, uma vez só (`None` = longa demais). A
    /// remontagem tira milhares de pedaços da mesma gravação; sem isto cada pedaço abriria
    /// o arquivo de novo (no Google Drive, dezenas de ms por abertura).
    whole_clips: HashMap<String, Option<Arc<Vec<[f32; 2]>>>>,
    /// Maior gravação guardada inteira: ~3 min na prévia ao vivo, 10 min na exportação.
    whole_max_sec: f64,
    realtime: bool,
    handles: HashMap<String,std::fs::File>,
    warm: Arc<()>,
    proxy_ids: std::collections::HashSet<String>,
    sections: HashMap<String,Vec<crate::analysis::SectionStat>>,
    timelines: HashMap<String, TrackPlayback>,
    processors: HashMap<String, TrackRenderDsp>,
    limiter: TruePeakLimiter,
    crossfeed: Option<HeadphoneCrossfeed>,
    bed: Option<AcousticBedSource>,
    bass_lp: [f64; 2],
    last_end_sec: Option<f64>,
}

impl ChunkedMixer {
    pub fn new(
        edl: &Edl,
        db_path: &Path,
        allowed_roots: &[String],
        cache_dir: Option<&Path>,
    ) -> Result<Self> {
        let resolved_cache = cache_dir
            .map(Path::to_path_buf)
            .or_else(|| db_path.parent().map(Path::to_path_buf));
        let sr_f = edl.sample_rate as f64;
        let mut mixer = Self {
            channels: vec![], pool: None, page_limit: 72 * 1024 * 1024,
            sample_rate: edl.sample_rate,
            allowed_roots: allowed_roots.to_vec(),
            cache_dir: resolved_cache,
            clip_paths: HashMap::new(),
            merged_audio: HashMap::new(),
            lru_order: VecDeque::new(),
            cache: HashMap::new(),
            cached_audio_bytes: 0,
            whole_clips: HashMap::new(),
            guard:BedGuard::default(),whole_max_sec: 200.0, realtime:false, handles:Default::default(),warm:Arc::new(()), proxy_ids:Default::default(), sections:Default::default(),
            timelines: HashMap::new(),
            processors: HashMap::new(),
            limiter: TruePeakLimiter::new(sr_f, edl.true_peak_max_dbtp - TRUE_PEAK_MARGIN_DB),
            crossfeed: None,
            bed: None,
            bass_lp: [0.0, 0.0],
            last_end_sec: None,
        };
        mixer.sync_clip_paths(edl, db_path, allowed_roots)?;
        Ok(mixer)
    }

    /// Resolve caminhos de novos clipes adicionados em hot-reload sem recriar o mixer.
    pub fn sync_clip_paths(
        &mut self,
        edl: &Edl,
        db_path: &Path,
        allowed_roots: &[String],
    ) -> Result<()> {
        // Fader motion sends live revisions without new clips. Keep the playback
        // thread out of SQLite unless we actually need to resolve a new source.
        let analysis_db = std::cell::OnceCell::new();
        for trk in &edl.tracks {
            for seg in &trk.segments {
                if seg.remix_mode == crate::edl::RemixMode::Direct {
                    if !self.merged_audio.contains_key(&seg.source_clip_id) {
                        self.merged_audio.insert(seg.source_clip_id.clone(),
                            crate::clip_bounce::open_project_audio(db_path, &edl.project_id, &seg.source_clip_id)?);
                    }
                } else if !self.clip_paths.contains_key(&seg.source_clip_id) {
                    let rec = catalog::get_clip_by_id(db_path, &seg.source_clip_id)?;
                    let full = security::resolve_vault_file(
                        &rec.root_folder,
                        &rec.rel_path,
                        allowed_roots,
                    )?;
                    if self.cache_dir.as_ref().is_some_and(|dir|decode::proxy_wav_path(dir,&seg.source_clip_id).is_file()){
                        self.proxy_ids.insert(seg.source_clip_id.clone());
                    }
                    if let Some(db) = analysis_db.get_or_init(|| {
                        rusqlite::Connection::open_with_flags(
                            db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                        ).ok()
                    }) {
                        if let Ok(raw)=db.query_row("SELECT data FROM acoustic_v11 WHERE clip_id=?1",[&seg.source_clip_id],|r|r.get::<_,String>(0)){
                            if let Ok(a)=serde_json::from_str::<crate::analysis::ClipDetailedAnalysis>(&raw){
                                self.sections.insert(seg.source_clip_id.clone(),a.sections);
                            }
                        }
                    }
                    self.clip_paths.insert(seg.source_clip_id.clone(), full);
                }
            }
        }
        Ok(())
    }

    /// Limita o cache pelo tamanho do PCM, mesmo com gravações e cortes longos.
    /// Prioriza o cache SSD Proxy (`vault-cache/proxy/<clip_id>.wav`, leitura < 2 ms).
    fn get_slice_audio(
        &mut self,
        clip_id: &str,
        offset_sec: f64,
        dur_sec: f64,
    ) -> Result<Arc<Vec<[f32; 2]>>> {
        let sample_rate = self.sample_rate as f64;
        let key = (clip_id.to_string(), (offset_sec * sample_rate).round() as u64,
            (dur_sec * sample_rate).round() as u64);
        if let Some(hit) = self.cache.get(&key) {
            self.lru_order.retain(|entry| entry != &key);
            self.lru_order.push_back(key);
            return Ok(Arc::clone(hit));
        }
        if let Some(whole) = if self.proxy_ids.contains(clip_id){None}else{self.whole_clip(clip_id)} {
            let from = ((offset_sec * sample_rate).round().max(0.0) as usize).min(whole.len());
            let to = (from + ((dur_sec + 0.025).max(0.05) * sample_rate).ceil() as usize).min(whole.len());
            return Ok(Arc::new(whole[from..to].to_vec()));
        }

        let req_dur = (dur_sec + 0.025).max(0.05);
        let decoded = if let Some(ref cdir) = self.cache_dir {
            if let Some(proxy_audio) =
                if let Some(f)=self.handles.get_mut(clip_id){decode::read_proxy_page(f,offset_sec,req_dur,self.sample_rate)}else{decode::try_read_proxy_window(cdir, clip_id, offset_sec, req_dur, self.sample_rate)}
            {
                proxy_audio
            } else {
                let path = self
                    .clip_paths
                    .get(clip_id)
                    .ok_or_else(|| anyhow::anyhow!("clip_id sem caminho resolvido: {}", clip_id))?;
                decode::decode_window_stereo(path, offset_sec, req_dur, self.sample_rate)?
            }
        } else {
            let path = self
                .clip_paths
                .get(clip_id)
                .ok_or_else(|| anyhow::anyhow!("clip_id sem caminho resolvido: {}", clip_id))?;
            decode::decode_window_stereo(path, offset_sec, req_dur, self.sample_rate)?
        };
        let arc = Arc::new(decoded);

        let page_limit = self.page_limit;
        let bytes = arc.capacity() * std::mem::size_of::<[f32; 2]>();
        if bytes <= page_limit {
            while self.cached_audio_bytes + bytes > page_limit || self.lru_order.len() >= 128 {
                let Some(old_key) = self.lru_order.pop_front() else { break };
                if let Some(old) = self.cache.remove(&old_key) {
                    self.cached_audio_bytes -= old.capacity() * std::mem::size_of::<[f32; 2]>();
                }
            }
            self.cached_audio_bytes += bytes;
            self.lru_order.push_back(key.clone());
            self.cache.insert(key, Arc::clone(&arc));
        }
        Ok(arc)
    }

    /// Exportação e calibração (fora do tempo real): guarda na memória gravações de até
    /// 10 min, não só as de até ~3 min. Ler pedaço a pedaço do Google Drive é lento
    /// (AIFF chega a ~1 s por pedaço); decodificar a gravação inteira uma vez leva poucos
    /// segundos. A prévia ao vivo fica com o limite menor para não atrasar o play.
    pub(crate) fn for_realtime(mut self) -> Self {
        self.realtime=true;
        if let Some(dir)=&self.cache_dir {
            let mut files=Vec::new();
            for id in &self.proxy_ids{
                let path=decode::proxy_wav_path(dir,id);
                if let Ok(file)=std::fs::File::open(&path){
                    self.handles.insert(id.clone(),file);
                    files.push(path);
                }
            }
            // Let Windows reclaim warmed pages when needed, with one bounded scratch buffer.
            let alive=Arc::downgrade(&self.warm);
            std::thread::spawn(move||{
                use std::io::Read;
                let mut buf=vec![0u8;512*1024];
                files.sort_by_key(|path|path.metadata().map_or(u64::MAX,|m|m.len()));
                let mut budget=2048usize*1024*1024;
                for path in files {
                    let Ok(mut f)=std::fs::File::open(path) else {continue};
                    while alive.strong_count()>0 && budget>=buf.len(){
                        match f.read(&mut buf){Ok(0)|Err(_)=>break,Ok(n)=>{budget-=n;if budget%(4*1024*1024)==0{std::thread::sleep(std::time::Duration::from_millis(4))}}}
                    }
                    if alive.strong_count()==0||budget<buf.len(){break}
                }
            });
        }
        self
    }

    pub fn for_offline_render(mut self) -> Self {
        self.whole_max_sec = 610.0;
        self
    }

    /// A gravação inteira na memória, se for curta (até `whole_max_sec`). Decide uma vez por
    /// gravação; o áudio decodificado é compartilhado entre mixers (`shared_whole`).
    fn whole_clip(&mut self, clip_id: &str) -> Option<Arc<Vec<[f32; 2]>>> {
        if let Some(known) = self.whole_clips.get(clip_id) {
            return known.clone();
        }
        let max_sec = self.whole_max_sec;
        let path = self.clip_paths.get(clip_id).cloned();
        let sample_rate = self.sample_rate;
        let found = path.as_deref().and_then(|path| {
            let size = std::fs::metadata(path).ok()?.len();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            // ~10 min de WAV 24 bit / 48 kHz estéreo = 173 MB; MP3 de 10 min a 320 kbps = 24 MB.
            let mb = if max_sec > 300.0 { 1.0 } else { 0.3 };
            let small = match ext.as_str() {
                "wav" | "wave" | "flac" | "aif" | "aiff" => size as f64 <= 160.0 * mb * 1024.0 * 1024.0,
                _ => size as f64 <= 25.0 * mb * 1024.0 * 1024.0,
            };
            if !small {
                return None;
            }
            shared_whole(path, sample_rate, max_sec)
        });
        self.whole_clips.insert(clip_id.to_string(), found.clone());
        found
    }

    /// Renders the actual clip sum before the track fader, pan, DSP and master.
    /// The timeline player and bounce share this exact path.
    /// Os pedaços da camada na ordem em que tocam. Um clipe tem um volume só: as rampas que
    /// começam ou acabam nele viram fade; as mais longas viram degraus que as emendas suavizam.
    pub(crate) fn played_clips(&self, edl: &Edl, track: &Track) -> Vec<PlayedClip> {
        let plan = TrackPlayback::compile_checked(edl, track, &self.sections);
        let mut out = Vec::new();
        for (segment, playback) in plan.segments.iter().zip(&plan.playback) {
            let envelope = |index: Option<usize>, entering: bool| index.map(|i| JoinEnvelope {
                region: plan.joins[i].region, entering, correction_db: 0.0, guard: 0.0 });
            let (incoming, outgoing) = (envelope(playback.incoming, true), envelope(playback.outgoing, false));
            let outer = |time: f64| {
                let mut gain = util::db_to_lin(remix::evaluate_automation_db(segment.automation_points.as_ref(), time)
                    + remix::evaluate_automation_db(track.gain_automation.as_ref(), time));
                for join in [incoming, outgoing].into_iter().flatten() { gain *= join.gain(time); }
                for (entry, exit) in &playback.ducks {
                    if time >= entry.start && time < exit.end {
                        gain *= if time < entry.end { entry.gain(time, false) } else { exit.gain(time, true) } as f64;
                    }
                }
                if playback.fade_in > 0.0 { gain *= ((time - playback.edge_start) / playback.fade_in).clamp(0.0, 1.0); }
                if playback.fade_out > 0.0 { gain *= ((playback.edge_end - time) / playback.fade_out).clamp(0.0, 1.0); }
                if segment.edit.is_some() && (outgoing.is_none() || time < segment.timeline_end_sec) { gain *= remix::edit_gain(segment, time); }
                gain
            };
            for slice in &playback.slices {
                let start = slice.timeline_start_sec.max(segment.timeline_start_sec).max(0.0);
                let end = slice.timeline_end_sec.min(playback.end).min(edl.total_duration_sec as f64);
                if end - start < 0.01 { continue; }
                const STEPS: usize = 200;
                let at = |i: usize| start + (end - start) * i as f64 / STEPS as f64;
                let gains: Vec<f64> = (0..=STEPS).map(|i| outer(at(i))).collect();
                let top = gains.iter().copied().fold(0.0, f64::max);
                if top < 1e-4 { continue; }
                let rises = gains[0] < top * 0.5;
                let falls = gains[STEPS] < top * 0.5;
                let full = |gain: &f64| *gain >= top * 0.99;
                let mut rise = if rises { at(gains.iter().position(full).unwrap_or(0)) - start } else { 0.0 };
                let mut fall = if falls { end - at(gains.iter().rposition(full).unwrap_or(STEPS)) } else { 0.0 };
                // As bordas do vídeo têm o mesmo fade da mixagem.
                if start <= 1e-6 { rise = rise.max(3.0); }
                if end >= edl.total_duration_sec as f64 - 1e-6 { fall = fall.max(5.0); }
                out.push(PlayedClip {
                    source_clip_id: slice.source_clip_id.clone(),
                    source_sec: slice.source_offset_sec + (start - slice.timeline_start_sec),
                    start, end,
                    gain: slice.gain_linear as f64 * if rises || falls { top } else { gains[STEPS / 2] },
                    fade_in: rise.max(slice.fade_in_sec), fade_out: fall.max(slice.fade_out_sec),
                });
            }
        }
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        out
    }

    pub(crate) fn render_track_clips(
        &mut self,
        edl: &Edl,
        track: &Track,
        start: f64,
        frames: usize,
        bounce_edges: Option<(f64, f64)>,
    ) -> Result<Vec<[f64; 2]>> {
        let sr = self.sample_rate as f64;
        let end = start + frames as f64 / sr;
        let mut plan = self.timelines.remove(&track.id)
            .filter(|plan| plan.seed == edl.uniqueness_seed
                && plan.duration_sec == edl.total_duration_sec && plan.segments == track.segments)
            .unwrap_or_else(|| TrackPlayback::compile_checked(edl, track,&self.sections));
        let result = self.render_clip_plan(&mut plan, start, end, frames, bounce_edges);
        self.timelines.insert(track.id.clone(), plan);
        result
    }

    fn render_clip_plan(
        &mut self,
        plan: &mut TrackPlayback,
        start: f64,
        end: f64,
        frames: usize,
        bounce_edges: Option<(f64, f64)>,
    ) -> Result<Vec<[f64; 2]>> {
        let sr = self.sample_rate as f64;
        let mut output = vec![[0.0; 2]; frames];
        for join_index in 0..plan.joins.len() {
            let join = plan.joins[join_index];
            if join.level_db.is_some() || !join.balance
                || start >= join.region.end + MATCH_RAMP_SEC || end <= join.region.start - MATCH_RAMP_SEC
            {
                continue;
            }
            // Avoid reading minutes of audio on the playback thread when seeking into a long join.
            // For realtime, estimate from three short windows. Offline keeps the full measurement.
            let mut a=0.;let mut b=0.;
            if self.realtime && join.region.end-join.region.start>2. {
                for ratio in [0.18,0.50,0.82] {
                    let start=join.region.start+ratio*(join.region.end-join.region.start);
                    let part=SegmentJoin{start,end:start+0.1,..join.region};
                    a+=self.join_power(plan,join.from,part)?;
                    b+=self.join_power(plan,join.to,part)?;
                }
            }else{
                a=self.join_power(plan,join.from,join.region)?;
                b=self.join_power(plan,join.to,join.region)?;
            }
            let difference = if a > 1e-9 && b > 1e-9 { 10.0 * (b / a).log10() } else { 0.0 };
            plan.joins[join_index].level_db = Some(if difference.abs() < 0.75 {
                0.0
            } else {
                (difference * 0.5).clamp(-6.0, 6.0)
            });
        }
        for (segment, playback) in plan.segments.iter().zip(&plan.playback) {
            let clipped_start = start.max(segment.timeline_start_sec);
            let clipped_end = end.min(playback.end);
            if clipped_start >= clipped_end { continue; }
            let first = playback.slices.partition_point(|sl| sl.timeline_end_sec <= clipped_start);
            // O clipe mesclado recebe suas rampas externas quando volta à faixa.
            let entry = playback.fade_in > 0.0 && clipped_start < playback.edge_start + playback.fade_in
                && bounce_edges.is_none_or(|(start, _)| (playback.edge_start - start).abs() > 1e-6);
            let exit = playback.fade_out > 0.0 && clipped_end > playback.edge_end - playback.fade_out
                && bounce_edges.is_none_or(|(_, end)| (playback.edge_end - end).abs() > 1e-6);
            let incoming = playback.incoming.map(|i| {
                let join = plan.joins[i];
                JoinEnvelope { region: join.region, entering: true,
                    correction_db: -join.level_db.unwrap_or(0.0),
                    guard: (segment.timeline_end_sec - join.region.end).clamp(0.0, MATCH_RAMP_SEC) }
            });
            let outgoing = playback.outgoing.map(|i| {
                let join = plan.joins[i];
                JoinEnvelope { region: join.region, entering: false,
                    correction_db: join.level_db.unwrap_or(0.0),
                    guard: (join.region.start - segment.timeline_start_sec).clamp(0.0, MATCH_RAMP_SEC) }
            });
            // Etapa 3: largura do estéreo do ato (meio/lado), sem estado: troca suave nas emendas.
            let side = segment.stereo_width.filter(|w| (w - 1.0).abs() > 1e-3);
            for sl in playback.slices[first..].iter().take_while(|sl| sl.timeline_start_sec < clipped_end) {
                let f0 = ((sl.timeline_start_sec.max(segment.timeline_start_sec) - start) * sr - 1e-6).ceil().max(0.0) as usize;
                let f1 = (((sl.timeline_end_sec.min(playback.end) - start) * sr - 1e-6).ceil() as usize).min(frames);
                if f1 <= f0 { continue; }
                let ratio = sl.pitch_ratio as f64;
                let direct = segment.remix_mode == crate::edl::RemixMode::Direct;
                let skip = if direct {
                    ((start + f0 as f64 / sr - sl.timeline_start_sec) * sr).round().max(0.0)
                } else { 0.0 };
                let (audio, page_offset) = if direct {
                    let file = self.merged_audio.get(&sl.source_clip_id)
                        .ok_or_else(|| anyhow::anyhow!("Clipe mesclado indisponível."))?;
                    (Arc::new(file.read(sl.source_offset_sec + skip / sr, f1 - f0, self.sample_rate)?), 0.0)
                } else {
                    self.read_audio_page(sl, start + f0 as f64 / sr, start + f1 as f64 / sr)?
                };
                let edited = segment.edit.is_some();
                let clip_pan = segment.edit.as_ref().and_then(|edit| edit.pan_points.as_ref()).filter(|points| !points.is_empty());
                let side_gain = |time: f64| clip_pan.map_or([1.0; 2], |points| {
                    let (right, left) = ((dsp::pan_at(points, time) + 1.0) * std::f64::consts::FRAC_PI_4).sin_cos();
                    [left, right].map(|gain| gain * std::f64::consts::SQRT_2)
                });
                let mut placed = [1.0; 2];
                for (offset, mixed) in output[f0..f1].iter_mut().enumerate() {
                    let time = start + (f0 + offset) as f64 / sr;
                    if clip_pan.is_some() && offset % 64 == 0 { placed = side_gain(time); }
                    let src_pos = (time - sl.timeline_start_sec) * sr * ratio;
                    let sample = if direct {
                        audio.get(offset).map(|s| [s[0] as f64, s[1] as f64])
                    } else {
                        read_sample(&audio, src_pos - page_offset * sr, ratio)
                    };
                    let Some([l, r]) = sample else { continue };
                    let [l, r] = narrow(l, r, side);
                    let mut gain = slice_gain(sl, time)
                        * util::db_to_lin(remix::evaluate_automation_db(segment.automation_points.as_ref(), time));
                    if let Some(incoming) = incoming { gain *= incoming.gain(time); }
                    if let Some(outgoing) = outgoing { gain *= outgoing.gain(time); }
                    for (entry, exit) in &playback.ducks {
                        if time >= entry.start && time < exit.end {
                            gain *= if time < entry.end {
                                entry.gain(time, false) as f64
                            } else {
                                exit.gain(time, true) as f64
                            };
                        }
                    }
                    if entry { gain *= ((time - playback.edge_start) / playback.fade_in).clamp(0.0, 1.0); }
                    if exit { gain *= ((playback.edge_end - time) / playback.fade_out).clamp(0.0, 1.0); }
                    // Numa emenda o clipe segue além da borda: aí quem manda é o crossfade.
                    if edited && (outgoing.is_none() || time < segment.timeline_end_sec) { gain *= remix::edit_gain(segment, time); }
                    mixed[0] += l * gain * placed[0];
                    mixed[1] += r * gain * placed[1];
                }
            }
        }
        Ok(output)
    }

    fn read_audio_page(&mut self, slice: &ResolvedSlice, from: f64, to: f64) -> Result<(Arc<Vec<[f32; 2]>>, f64)> {
        let ratio = slice.pitch_ratio as f64;
        let duration = (slice.timeline_end_sec - slice.timeline_start_sec) * ratio;
        let relative = |time: f64| ((time - slice.timeline_start_sec) * ratio).clamp(0.0, duration);
        if self.realtime {
            // Share decoded PCM instead of allocating and copying an entire page per audio block.
            if let Some(audio) = if self.proxy_ids.contains(&slice.source_clip_id){None}else{self.whole_clip(&slice.source_clip_id)} {
                let frame = (slice.source_offset_sec * self.sample_rate as f64).round();
                return Ok((audio, -frame / self.sample_rate as f64));
            }
            // Short aligned reads on the local proxy for random access to long files.
            if self.proxy_ids.contains(&slice.source_clip_id) {
                let page=((relative(from)-0.001).max(0.0)*16.0).floor()*0.0625;
                let until=(((relative(to)+0.002)*16.0).ceil()*0.0625).min(duration);
                let audio=self.get_slice_audio(&slice.source_clip_id,slice.source_offset_sec+page,until-page)?;
                return Ok((audio,page));
            }
        }
        // Frame-aligned pages keep long recordings out of the realtime working set.
        let page = if duration > 24.0 { ((relative(from) - 0.001).max(0.0) / 12.0).floor() * 12.0 } else { 0.0 };
        let until = if duration > 24.0 { (((relative(to) + 0.002) / 12.0).ceil() * 12.0).min(duration) } else { duration };
        let audio = self.get_slice_audio(&slice.source_clip_id, slice.source_offset_sec + page, until - page)?;
        Ok((audio, page))
    }

    fn join_power(&mut self, plan: &TrackPlayback, index: usize, region: SegmentJoin) -> Result<f64> {
        // Probe the actual excerpt at the join, including its sub-slices and automation.
        let sr = self.sample_rate as f64;
        let step = 37.0 / sr;
        let segments = &plan.playback[index].slices;
        let mut meter = vec![[0.0; 2]; ((region.end - region.start) / step).ceil() as usize];
        for slice in segments.iter().filter(|s| s.timeline_end_sec > region.start && s.timeline_start_sec < region.end) {
            let ratio = slice.pitch_ratio as f64;
            let (source, page) = self.read_audio_page(slice, region.start, region.end)?;
            for (i, frame) in meter.iter_mut().enumerate() {
                let t = region.start + i as f64 * step;
                if t < slice.timeline_start_sec || t >= slice.timeline_end_sec
                    || t < plan.segments[index].timeline_start_sec || t >= plan.playback[index].end
                { continue; }
                let offset = ((t - slice.timeline_start_sec) * ratio - page) * sr;
                if let Some([l, r]) = read_sample(&source, offset, ratio) {
                    let [l, r] = narrow(l, r, plan.segments[index].stereo_width.filter(|w| (w - 1.0).abs() > 1e-3));
                    let gain = slice_gain(slice, t) * util::db_to_lin(remix::evaluate_automation_db(
                        plan.segments[index].automation_points.as_ref(), t));
                    frame[0] += l * gain;
                    frame[1] += r * gain;
                }
            }
        }
        Ok(meter.iter().map(|[l, r]| l * l + r * r).sum::<f64>() / (2 * meter.len().max(1)) as f64)
    }

    pub(crate) fn reset_seek(&mut self){ self.last_end_sec=None; }

    pub fn render_window(
        &mut self, edl: &Edl, start_sec: f64, duration_sec: f64, master_gain_lin: f64,
    ) -> Result<Vec<[f32; 2]>> {
        self.render_window_with_edges(edl, start_sec, duration_sec, master_gain_lin, true)
    }

    pub(crate) fn render_window_with_edges(
        &mut self,
        edl: &Edl,
        start_sec: f64,
        duration_sec: f64,
        master_gain_lin: f64,
        fade_master_edges: bool,
    ) -> Result<Vec<[f32; 2]>> {
        let mut master = self.mix_window(edl, start_sec, duration_sec, master_gain_lin, fade_master_edges)?;
        self.limiter.process(&mut master);
        Ok(master
            .into_iter()
            .map(|s| [s[0] as f32, s[1] as f32])
            .collect())
    }

    /// O trecho mixado com ganho 1, antes do limitador final. Tudo entre o ganho geral e
    /// o limitador é linear, então a calibração renderiza cada trecho uma vez e testa
    /// ganhos só passando o limitador de novo (`calibration_limiter`).
    /// As camadas de sono ficam fora: o volume delas já é absoluto e não segue o ganho testado.
    pub fn render_window_pre_limiter(&mut self, edl: &Edl, start_sec: f64, duration_sec: f64) -> Result<Vec<[f64; 2]>> {
        self.mix_inner(edl, start_sec, duration_sec, 1.0, true, &[], false)
    }

    /// Limitador igual ao da saída, novo (sem estado), para medir um trecho de calibração.
    pub fn calibration_limiter(edl: &Edl) -> TruePeakLimiter {
        TruePeakLimiter::new(edl.sample_rate as f64, edl.true_peak_max_dbtp - TRUE_PEAK_MARGIN_DB)
    }

    fn mix_channel(&mut self, edl: &Edl, channel: usize, start_sec: f64, total_frames: usize, is_contiguous: bool) -> Result<Vec<[f64;2]>> {
        let track = &edl.tracks[channel];
        let sr_f = self.sample_rate as f64;
        let mut track_buf = self.render_track_clips(edl, track, start_sec, total_frames, None)?;
        if let Some(points) = track.gain_automation.as_ref().filter(|points| !points.is_empty()) {
            let gain = |time: f64| util::db_to_lin(remix::evaluate_automation_db(Some(points), time));
            for (index, part) in track_buf.chunks_mut(256).enumerate() {
                let time = start_sec + (index * 256) as f64 / sr_f;
                let n = part.len() as f64;
                let (g0, g1) = (gain(time), gain(time + n / sr_f));
                for (k, frame) in part.iter_mut().enumerate() {
                    let g = g0 + (g1 - g0) * (k as f64 / n);
                    frame[0] *= g;
                    frame[1] *= g;
                }
            }
        }
        let gain = util::db_to_lin(track.gain_db);
        let angle = (track.pan.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
        let (pan_r, pan_l) = angle.sin_cos();
        let level = [gain * pan_l, gain * pan_r];
        let dsp = self.processors.entry(track.id.clone()).or_insert_with(|| TrackRenderDsp {
            processor: TrackProcessor::from_chain(sr_f, track.dsp_chain.as_ref()),
            chain: track.dsp_chain.clone(),
            level: Fader::new(level),
            breath: 0.0,
            itd: None,
        });
        let transition_frames = (sr_f * LIVE_DSP_TRANSITION_SEC).round() as usize;
        let prefix_len = track_buf.len().min(transition_frames);
        if !is_contiguous {
            dsp.level = Fader::new(level);
        }
        dsp.level.apply(&mut track_buf, level, transition_frames);
        let previous = if dsp.chain != track.dsp_chain {
            let old_output = (is_contiguous && prefix_len > 1).then(|| {
                let mut previous = track_buf[..prefix_len].to_vec();
                dsp.processor.process_buffer_at(&mut previous, sr_f, start_sec);
                previous
            });
            dsp.chain = track.dsp_chain.clone();
            dsp.processor = TrackProcessor::from_chain(sr_f, dsp.chain.as_ref());
            old_output
        } else {
            None
        };
        dsp.processor.process_buffer_at(&mut track_buf, sr_f, start_sec);
        if let Some(previous) = previous {
            blend_dsp_transition(&mut track_buf, &previous, prefix_len);
        }
        let breath = if track.meander == Some(true) { 1.0 } else { 0.0 };
        if !is_contiguous { dsp.breath = breath; }
        if breath > 0.0 || dsp.breath > 0.0 {
            const BLOCK: usize = 1024;
            let gain = |time: f64, amount: f64| util::db_to_lin(amount * dsp::meander_db(&edl.project_id, &track.id, time));
            for (index, part) in track_buf.chunks_mut(BLOCK).enumerate() {
                let time = start_sec + (index * BLOCK) as f64 / sr_f;
                let step = part.len() as f64 / transition_frames as f64;
                let next = if breath > dsp.breath { (dsp.breath + step).min(breath) } else { (dsp.breath - step).max(breath) };
                let (g0, g1) = (gain(time, dsp.breath), gain(time + part.len() as f64 / sr_f, next));
                let n = part.len() as f64;
                for (k, frame) in part.iter_mut().enumerate() {
                    let g = g0 + (g1 - g0) * (k as f64 / n);
                    frame[0] *= g;
                    frame[1] *= g;
                }
                dsp.breath = next;
            }
        }
        if !is_contiguous || !headphone_bs2b(edl) { dsp.itd = None; }
        if headphone_bs2b(edl) {
            let path = track.dsp_chain.as_ref()
                .filter(|chain| chain.spatial_enabled != Some(false) && chain.bypass_all != Some(true))
                .and_then(|chain| chain.pan_automation.as_ref()).filter(|points| !points.is_empty());
            if track.pan != 0.0 || path.is_some() {
                let pan = |time: f64| track.pan + path.map_or(0.0, |points| dsp::pan_at(points, time));
                let itd = dsp.itd.get_or_insert_with(InterauralDelay::new);
                for (index, part) in track_buf.chunks_mut(1024).enumerate() {
                    let time = start_sec + (index * 1024) as f64 / sr_f;
                    itd.process(part, sr_f, pan(time), pan(time + part.len() as f64 / sr_f));
                }
            }
        }
        if self.realtime && channel<PEAKS.len(){
            let mut peaks=[0.0f32;2];
            for sample in &track_buf{for c in 0..2{peaks[c]=peaks[c].max(sample[c].abs() as f32);}}
            for c in 0..2{PEAKS[channel][c].fetch_max(peaks[c].to_bits(),std::sync::atomic::Ordering::Relaxed);}
        }
        Ok(track_buf)
    }

    // A fixed export snapshot gives each track its own decoder and DSP state.
    // Never split a filter's history across time windows.
    pub(crate) fn export_mixer(edl:&Edl, db:&Path, roots:&[String]) -> Result<Self> {
        let mut mixer = Self::new(edl,db,roots,None)?.for_offline_render();
        let count = edl.tracks.len();
        let threads = std::thread::available_parallelism().map_or(1,usize::from).saturating_sub(2).min(8).min(count);
        if threads >= 2 && count <= 32 {
            mixer.pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().ok();
            if mixer.pool.is_some() {
                let mut single = edl.clone();
                for track in &edl.tracks {
                    single.tracks = vec![track.clone()];
                    let mut worker = Self::new(&single,db,roots,None)?.for_offline_render();
                    worker.page_limit = (144 / count).clamp(12,72) * 1024 * 1024;
                    mixer.channels.push(worker);
                }
            }
        }
        Ok(mixer)
    }

    // Bounded, independent FIFOs retain all filter state and the exact summation order.
    pub(crate) fn pipeline<'a,'env:'a>(&mut self, scope:&'a std::thread::Scope<'a,'env>,edl:&'a Edl,step:f64,cancel:&'a std::sync::atomic::AtomicBool)->Vec<std::sync::mpsc::Receiver<Result<Vec<[f64;2]>>>> {
        if self.pool.is_none()||self.channels.len()>8||self.channels.len()+2>std::thread::available_parallelism().map_or(1,usize::from){return vec![]}
        #[cfg(test)]
        PIPELINED.set(PIPELINED.get()+1);
        let solo=edl.tracks.iter().any(|t|t.solo==Some(true));
        let contiguous=self.last_end_sec.is_some_and(|t|t.abs()<=0.05);
        self.pool.take();
        std::mem::take(&mut self.channels).into_iter().enumerate().filter_map(|(i,mut w)|{
            let t=&edl.tracks[i];
            if t.mute==Some(true)||solo&&t.solo!=Some(true){return None}
            let (tx,rx)=std::sync::mpsc::sync_channel(2);
            scope.spawn(move||{
                if !contiguous{for p in w.processors.values_mut(){p.processor.reset();}}
                let mut start=0.;
                while start<edl.total_duration_sec as f64&&!cancel.load(std::sync::atomic::Ordering::Relaxed){
                    let win=(edl.total_duration_sec as f64-start).min(step);
                    let n=(win*w.sample_rate as f64).round() as usize;
                    let r=w.mix_channel(edl,i,start,n,start>0.||contiguous);
                    let failed=r.is_err();
                    if tx.send(r).is_err()||failed{break}
                    start+=win;
                }
            });
            Some(rx)
        }).collect()
    }
    pub(crate) fn streamed(&mut self,e:&Edl,t:f64,d:f64,g:f64,fade:bool,inputs:&[std::sync::mpsc::Receiver<Result<Vec<[f64;2]>>>])->Result<Vec<[f32;2]>>{
        let mut master=self.mix_inner(e,t,d,g,fade,inputs,true)?;
        self.limiter.process(&mut master);
        Ok(master.into_iter().map(|f|[f[0] as f32,f[1] as f32]).collect())
    }
    fn mix_window(&mut self,e:&Edl,t:f64,d:f64,g:f64,fade:bool)->Result<Vec<[f64;2]>>{
        self.mix_inner(e,t,d,g,fade,&[],true)
    }
    fn mix_inner(
        &mut self,
        edl: &Edl,
        start_sec: f64,
        duration_sec: f64,
        master_gain_lin: f64,
        fade_master_edges: bool,
        inputs:&[std::sync::mpsc::Receiver<Result<Vec<[f64;2]>>>],
        sleep_layers: bool,
    ) -> Result<Vec<[f64; 2]>> {
        crate::composition::check()?;
        let _ = &self.allowed_roots;
        let total_frames = (duration_sec * self.sample_rate as f64).round() as usize;
        if total_frames == 0 {
            return Ok(Vec::new());
        }
        let end_sec = start_sec + duration_sec;
        let sr_f = self.sample_rate as f64;
        let any_solo = edl.tracks.iter().any(|t| t.solo.unwrap_or(false));

        let is_contiguous = self
            .last_end_sec
            .map(|e| (start_sec - e).abs() <= 0.05)
            .unwrap_or(false);
        if !is_contiguous {
            for proc in self.processors.values_mut() {
                proc.processor.reset();
            }
            self.limiter = TruePeakLimiter::new(sr_f, edl.true_peak_max_dbtp - TRUE_PEAK_MARGIN_DB);
            if let Some(cf) = self.crossfeed.as_mut() {
                cf.reset();
            }
            self.bass_lp = [0.0, 0.0]; self.guard=BedGuard::default();
        }
        // Modo fone v4 (liga/desliga ao vivo sem recriar o mixer)
        if edl.headphone_binaural.unwrap_or(false) {
            let bs2b = headphone_bs2b(edl);
            if self.crossfeed.as_ref().is_none_or(|crossfeed| crossfeed.is_bs2b() != bs2b) {
                self.crossfeed = Some(if bs2b { HeadphoneCrossfeed::bs2b(sr_f) } else { HeadphoneCrossfeed::new(sr_f) });
            }
        } else {
            self.crossfeed = None;
        }

        self.timelines.retain(|id, _| edl.tracks.iter().any(|track| &track.id == id));
        let mut master = vec![[0.0f64; 2]; total_frames];
        if !inputs.is_empty(){
            for rx in inputs{
                let buffer=rx.recv().map_err(|_|anyhow::anyhow!("Processamento da faixa interrompido"))??;
                anyhow::ensure!(buffer.len()==total_frames,"Bloco incompleto");
                for (m,x) in master.iter_mut().zip(buffer){m[0]+=x[0];m[1]+=x[1];}
            }
        }else if let Some(pool) = &self.pool {
            use rayon::prelude::*;
            let buffers = pool.install(|| self.channels.par_iter_mut().enumerate().map(|(index,worker)| {
                let track = &edl.tracks[index];
                if track.mute.unwrap_or(false) || (any_solo && !track.solo.unwrap_or(false)) {
                    return Ok(Vec::new());
                }
                if !is_contiguous {
                    for proc in worker.processors.values_mut() { proc.processor.reset(); }
                }
                worker.mix_channel(edl,index,start_sec,total_frames,is_contiguous)
            }).collect::<Result<Vec<_>>>())?;
            // Recombine in timeline order so floating point sums stay reproducible.
            for buffer in buffers {
                for (mixed,sample) in master.iter_mut().zip(buffer) {
                    mixed[0] += sample[0];
                    mixed[1] += sample[1];
                }
            }
        } else {
        for (channel,track) in edl.tracks.iter().enumerate() {
            crate::composition::poll()?;
            if track.mute.unwrap_or(false) || (any_solo && !track.solo.unwrap_or(false)) {
                continue;
            }
            let track_buf = self.mix_channel(edl, channel, start_sec, total_frames, is_contiguous)?;
            for (mixed, sample) in master.iter_mut().zip(track_buf) {
                mixed[0] += sample[0];
                mixed[1] += sample[1];
            }
        }
        }
        if (master_gain_lin - 1.0).abs() > 1e-4 {
            for m in &mut master {
                m[0] *= master_gain_lin;
                m[1] *= master_gain_lin;
            }
        }

        // v5.1 Nivelador: correção de volume suave no tempo (função pura do tempo: prévia == render).
        if let Some(pts) = edl.master_automation.as_ref().filter(|p| !p.is_empty()) {
            const BLOCK: usize = 1024;
            let mut i = 0;
            while i < master.len() {
                let end = (i + BLOCK).min(master.len());
                let g0 = util::db_to_lin(remix::evaluate_automation_db(Some(pts), start_sec + i as f64 / sr_f));
                let g1 = util::db_to_lin(remix::evaluate_automation_db(Some(pts), start_sec + end as f64 / sr_f));
                let n = (end - i) as f64;
                for (k, m) in master[i..end].iter_mut().enumerate() {
                    let g = g0 + (g1 - g0) * (k as f64 / n);
                    m[0] *= g;
                    m[1] *= g;
                }
                i = end;
            }
        }
        // v5.1: graves em mono (complemento exato de um passa-baixa de 1ª ordem: sem perda de energia).
        if let Some(hz) = edl.bass_mono_hz.filter(|h| *h > 20.0 && *h <= 300.0) {
            let a = (-2.0 * std::f64::consts::PI * hz / sr_f).exp();
            for m in master.iter_mut() {
                self.bass_lp[0] = (1.0 - a) * m[0] + a * self.bass_lp[0];
                self.bass_lp[1] = (1.0 - a) * m[1] + a * self.bass_lp[1];
                let mono = 0.5 * (self.bass_lp[0] + self.bass_lp[1]);
                m[0] = m[0] - self.bass_lp[0] + mono;
                m[1] = m[1] - self.bass_lp[1] + mono;
            }
        }
        if let Some(cf) = self.crossfeed.as_mut() {
            cf.process(&mut master);
        }
        if !any_solo && edl.tracks.iter().any(|t|t.role==crate::edl::TrackRole::BaseAmbience && t.mute!=Some(true) && t.segments.iter().any(|s|matches!(s.remix_mode,crate::edl::RemixMode::SourceLoop|crate::edl::RemixMode::TextureWeave))) {self.guard.process(&mut master,sr_f);}
        let duration = edl.total_duration_sec as f64;
        if sleep_layers && !any_solo {
            // Depois do modo fone: a cama já é larga, e os tons não podem se misturar entre os ouvidos.
            if let Some(bed) = &edl.acoustic_bed {
                if self.bed.as_ref().is_none_or(|source| source.kind != bed.kind) {
                    self.bed = Some(AcousticBedSource::new(sr_f, bed.kind, edl.uniqueness_seed));
                }
                if let Some(source) = &mut self.bed { source.add(&mut master, sr_f, start_sec, edl.target_lufs + bed.level_db); }
            }
            if let Some(sleep) = &edl.binaural_sleep {
                BinauralSleepLayer::add(&mut master, sr_f, start_sec, duration, edl.target_lufs, sleep);
            }
        }
        if fade_master_edges && (start_sec < 3.0 || end_sec > duration - 5.0) {
            for (i, frame) in master.iter_mut().enumerate() {
                let t = start_sec + i as f64 / sr_f;
                let u = (t / 3.0).min((duration - t) / 5.0).clamp(0.0, 1.0);
                let gain = u * u * (3.0 - 2.0 * u);
                frame[0] *= gain;
                frame[1] *= gain;
            }
        }
        self.last_end_sec = Some(end_sec);
        Ok(master)
    }
}

/// Gera envelope visual `0..1` de cada pista para desenhar na timeline/minimap sem abrir arquivos.
pub fn compute_track_overviews(edl: &Edl, points: usize) -> Vec<TrackOverview> {
    let points = points.clamp(64, 4000);
    let dur = (edl.total_duration_sec as f64).max(1.0);
    edl.tracks
        .iter()
        .map(|trk| {
            let mut pts = vec![0.0f32; points];
            let base = util::db_to_lin(trk.gain_db);
            for (i, slot) in pts.iter_mut().enumerate() {
                let t = (i as f64 + 0.5) / points as f64 * dur;
                let mut amp = 0.0f64;
                for seg in &trk.segments {
                    if t >= seg.timeline_start_sec && t <= seg.timeline_end_sec {
                        let auto = util::db_to_lin(remix::evaluate_automation_db(
                            seg.automation_points.as_ref(),
                            t,
                        ));
                        let micro = 0.85 + 0.15 * (t * 0.031).sin().abs();
                        amp = amp.max((base * auto * micro).clamp(0.05, 1.0));
                    }
                }
                *slot = amp as f32;
            }
            TrackOverview {
                track_id: trk.id.clone(),
                points: pts,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::{ColorToken, CrossfadeCurve, RemixMode, TrackRole};
    use std::fs::File;
    use std::io::{BufWriter, Write};

    fn write_test_wav(path: &Path, sr: u32, secs: usize, l_val: i16, r_val: i16) {
        let frames = sr as usize * secs;
        let mut w = BufWriter::new(File::create(path).unwrap());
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
        for _ in 0..frames {
            w.write_all(&l_val.to_le_bytes()).unwrap();
            w.write_all(&r_val.to_le_bytes()).unwrap();
        }
        w.flush().unwrap();
    }

    #[test]
    fn whole_recordings_never_pass_the_memory_ceiling() {
        let dir = std::env::temp_dir().join(format!("bruma_teto_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = ["a", "b", "c"].map(|name| dir.join(format!("{name}.wav")));
        for path in &paths { write_test_wav(path, 48000, 10, 1000, 1000); }
        let (cache, ceiling) = (WholeCache::default(), 25 * 48000 * FRAME_BYTES);
        let get = |path: &Path| cache.get(path, 48000, 610.0, ceiling);
        let (first, second) = std::thread::scope(|scope| {
            let twin = scope.spawn(|| get(&paths[0]));
            (get(&paths[0]).unwrap(), twin.join().unwrap().unwrap())
        });
        assert!(Arc::ptr_eq(&first, &second), "a mesma gravação só ocupa espaço uma vez");
        let other = get(&paths[1]).unwrap();
        assert!(get(&paths[2]).is_none(), "a terceira passaria do teto");
        drop(other);
        assert!(get(&paths[2]).is_some(), "o espaço liberado volta a servir");
        assert!(cache.lock().loading.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn live_dsp_blend_preserves_first_frame_and_reaches_new_output() {
        let mut updated = [[1.0, -1.0]; 5];
        let previous = [[0.25, 0.5]; 4];
        blend_dsp_transition(&mut updated, &previous, 4);
        assert_eq!(updated[0], previous[0]);
        assert!((updated[1][0] - 0.5).abs() < 1e-12);
        assert_eq!(updated[3], [1.0, -1.0]);
        assert_eq!(updated[4], [1.0, -1.0]);
    }

    #[test]
    fn fader_ramp_is_continuous_across_blocks_and_drag_reversals() {
        let frames = 1440; // 30 ms at 48 kHz
        let mut fader = Fader::new([1.0, 1.0]);
        let mut blocks = vec![[1.0; 2]; 1920];
        for block in blocks.chunks_mut(192) {
            fader.apply(block, [3.0, 0.0], frames);
        }
        for (i, [l, r]) in blocks.into_iter().enumerate() {
            let t = (i as f64 / 1439.0).min(1.0);
            assert!((l - (1.0 + 2.0 * t)).abs() < 1e-10, "left at {i}");
            assert!((r - (1.0 - t)).abs() < 1e-10, "right at {i}");
        }
        let mut down = [[1.0; 2]; 288];
        fader.apply(&mut down, [1.0, 1.0], frames);
        let mut up = [[1.0; 2]; 1440];
        fader.apply(&mut up, [3.0, 0.0], frames);
        assert!((up[0][0] - down[287][0]).abs() < 0.002);
        assert_eq!(up[1439], [3.0, 0.0]);
    }

    #[test]
    fn fader_boost_survives_calibrated_playback_save_undo_redo_and_offline_mix() {
        use crate::{edl, project};
        let base = std::env::temp_dir().join(format!("bruma_fader_{}", uuid::Uuid::new_v4()));
        let vault = base.join("vault");
        let db = base.join("catalog.sqlite");
        std::fs::create_dir_all(vault.join("rain")).unwrap();
        write_test_wav(&vault.join("rain/quiet.wav"), 48000, 10, 2000, 2000);
        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&db, &roots, |_| {}).unwrap();
        let clip = catalog::search_library(&db, "", &[], None, None, 1).unwrap().remove(0);
        let mut edl = edl::tests::sample_edl();
        edl.total_duration_sec = 60;
        edl.cached_calibration_gain = Some(1.5);
        edl.tracks[0].gain_db = 6.0;
        let seg = &mut edl.tracks[0].segments[0];
        seg.source_clip_id = clip.clip_id;
        seg.source_end_sec = 9.0;
        seg.timeline_end_sec = 9.0;
        seg.remix_mode = RemixMode::OneShotEvent;
        seg.perlin_intensity_mod = None;
        seg.sub_slice_range_sec = None;
        edl::validate_edl(&mut edl, Some(&db)).unwrap();
        project::save_edl_versioned(&base, &edl).unwrap();
        let master = edl.cached_calibration_gain.unwrap();
        let mut live = ChunkedMixer::new(&edl, &db, &roots, None).unwrap().for_realtime();
        let before = live.render_window(&edl, 4.0, 0.1, master).unwrap();
        edl.tracks[0].gain_db = 12.0;
        edl::validate_edl(&mut edl, Some(&db)).unwrap();
        project::save_edl_versioned(&base, &edl).unwrap();
        let mut after = vec![];
        for i in 0..15 {
            after.extend(live.render_window(&edl, 4.1 + 0.004 * i as f64, 0.004, master).unwrap());
        }
        let ratio = after.last().unwrap()[0] / before.last().unwrap()[0];
        assert!((20.0 * ratio.log10() - 6.0).abs() < 0.01, "ratio {ratio}");
        assert!(after.windows(2).all(|p| (p[1][0] - p[0][0]).abs() < 0.001));
        assert_eq!(project::undo_edl(&base).unwrap().tracks[0].gain_db, 6.0);
        let restored = project::redo_edl(&base).unwrap();
        assert_eq!(restored.tracks[0].gain_db, 12.0);
        let mut offline = ChunkedMixer::new(&restored, &db, &roots, None).unwrap().for_offline_render();
        let output = offline.render_window(&restored, 4.1, 0.06, master).unwrap();
        assert!((output.last().unwrap()[0] - after.last().unwrap()[0]).abs() < 1e-5);
        drop((live, offline));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn mute_solo_hot_reload_and_continuous_stereo_join() {
        let base = std::env::temp_dir().join(format!("audion_mixer_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vault = base.join("vault");
        let cat = vault.join("rain");
        std::fs::create_dir_all(&cat).unwrap();
        let db_path = base.join("catalog.sqlite");

        // Faixa A: sinal puramente Mid (+12000, +12000) -> L - R == 0
        // Faixa B: sinal puramente Side (+10000, -10000) -> L + R == 0
        // Faixa C: para testar sync_clip_paths em hot-reload
        let wav_a = cat.join("mid_rain.wav");
        let wav_b = cat.join("side_wind.wav");
        let wav_c = cat.join("extra_fire.wav");
        write_test_wav(&wav_a, 48000, 10, 12000, 12000);
        write_test_wav(&wav_b, 48000, 10, 10000, -10000);
        write_test_wav(&wav_c, 48000, 10, 8000, 8000);

        let roots = vec![vault.to_string_lossy().into_owned()];
        catalog::scan_vault(&db_path, &roots, |_| {}).unwrap();
        let clips = catalog::search_library(&db_path, "", &[], None, None, 10).unwrap();
        let id_a = clips.iter().find(|c| c.filename == "mid_rain.wav").unwrap().clip_id.clone();
        let id_b = clips.iter().find(|c| c.filename == "side_wind.wav").unwrap().clip_id.clone();
        let id_c = clips.iter().find(|c| c.filename == "extra_fire.wav").unwrap().clip_id.clone();

        let mk_seg = |sid: &str, cid: &str| Segment {
            edit: None, home_window_sec: None, stereo_width: None,
            playback_trim: None,
            segment_id: sid.into(),
            source_clip_id: cid.into(),
            source_start_sec: 0.0,
            source_end_sec: 9.0,
            timeline_start_sec: 0.0,
            timeline_end_sec: 10.0,
            remix_mode: RemixMode::OneShotEvent,
            sub_slice_range_sec: None,
            crossfade_ms: 50,
            transition_in_crossfade_ms: None,
            crossfade_curve: Some(CrossfadeCurve::Linear),
            zero_crossing_snap_ms: None,
            segment_seed: None,
            slack_variation_pct: None,
            micro_pitch_cents_range: None,
            micro_gain_db_range: None,
            perlin_intensity_mod: None,
            automation_points: None,
        };

        let mut edl = Edl {
            schema_version: "3.0.0".into(),
            project_id: "550e8400-e29b-41d4-a716-446655440042".into(),
            uniqueness_seed: 1,
            total_duration_sec: 60,
            sample_rate: 48000,
            target_lufs: -17.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            sensation: Some("relaxar".into()),
            tracks: vec![
                Track {
                    id: "trk_a".into(),
                    name: "Mid".into(),
                    role: TrackRole::BaseAmbience,
                    color_token: Some(ColorToken::RainBlue),
                    gain_db: 0.0,
                    pan: 0.0,
                    mute: Some(false),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: None,
                    segments: vec![mk_seg("seg_a", &id_a)],
                },
                Track {
                    id: "trk_b".into(),
                    name: "Side".into(),
                    role: TrackRole::SecondaryTexture,
                    color_token: Some(ColorToken::WindTeal),
                    gain_db: 0.0,
                    pan: 0.0,
                    mute: Some(false),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: None,
                    segments: vec![mk_seg("seg_b", &id_b)],
                },
            ],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };

        let mut mixer = ChunkedMixer::new(&edl, &db_path, &roots, None).unwrap();

        let mut parallel = ChunkedMixer::export_mixer(&edl,&db_path,&roots).unwrap();
        let mut reference = ChunkedMixer::new(&edl,&db_path,&roots,None).unwrap().for_offline_render();
        for start in [0.,0.25,0.5,4.,4.25] {
            assert_eq!(parallel.render_window(&edl,start,0.25,0.9).unwrap(),
                       reference.render_window(&edl,start,0.25,0.9).unwrap());
        }
        drop((parallel,reference));

        // Respiração orgânica: o ganho é a curva da timeline, igual em bloco pequeno e na exportação paralela.
        let mut breathing = edl.clone();
        breathing.tracks[0].meander = Some(true);
        breathing.tracks[1].mute = Some(true);
        let still = { let mut e = breathing.clone(); e.tracks[0].meander = None; e };
        let render = |e: &Edl, blocks: usize| {
            let mut mixer = if blocks == 1 { ChunkedMixer::export_mixer(e, &db_path, &roots).unwrap() } else { ChunkedMixer::new(e, &db_path, &roots, None).unwrap() };
            let mut out = Vec::new();
            for i in 0..blocks { out.extend(mixer.render_window_pre_limiter(e, 4.0 + i as f64 / blocks as f64, 1.0 / blocks as f64).unwrap()); }
            out
        };
        let (plain, whole, small) = (render(&still, 1), render(&breathing, 1), render(&breathing, 100));
        for i in (0..48_000).step_by(997).filter(|i| plain[*i][0].abs() > 1e-4) {
            let expected = dsp::meander_db(&edl.project_id, "trk_a", 4.0 + i as f64 / 48_000.0);
            assert!((util::lin_to_db(whole[i][0] / plain[i][0]) - expected).abs() < 1e-3, "{i}");
            assert!((whole[i][0] - small[i][0]).abs() < 1e-6, "{i}");
        }
        // Ligar com o som tocando entra em rampa, sem degrau.
        let mut live = ChunkedMixer::new(&still, &db_path, &roots, None).unwrap();
        let before = live.render_window_pre_limiter(&still, 4.0, 0.01).unwrap();
        let after = live.render_window_pre_limiter(&breathing, 4.01, 0.05).unwrap();
        assert!((after[0][0] - before.last().unwrap()[0]).abs() < 1e-3);

        // Recursos de sono: iguais na prévia em blocos pequenos e na exportação paralela, fora da
        // calibração e fora de uma camada em solo.
        let mut night = edl.clone();
        night.tracks[1].pan = -0.8;
        (night.headphone_binaural, night.headphone_bs2b) = (Some(true), Some(true));
        let plain = night.clone();
        night.acoustic_bed = Some(crate::edl::AcousticBed { kind: crate::edl::BedKind::Brown, level_db: -16.0 });
        night.binaural_sleep = Some(crate::edl::BinauralSleep { enabled: true, level_db: -24.0, ..Default::default() });
        let open = |edl: &Edl| ChunkedMixer::new(edl, &db_path, &roots, None).unwrap().for_offline_render();
        let whole = open(&night).render_window(&night, 0.0, 4.0, 0.5).unwrap();
        let mut live = open(&night);
        let small: Vec<_> = (0..40).flat_map(|i| live.render_window(&night, i as f64 * 0.1, 0.1, 0.5).unwrap()).collect();
        assert!(whole.iter().zip(&small).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3));
        let mut exported = ChunkedMixer::export_mixer(&night, &db_path, &roots).unwrap();
        let mut offline = open(&night);
        let never = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let inputs = exported.pipeline(scope, &night, 0.25, &never);
            for i in 0..8 {
                let start = i as f64 * 0.25;
                assert_eq!(exported.streamed(&night, start, 0.25, 0.9, true, &inputs).unwrap(), offline.render_window(&night, start, 0.25, 0.9).unwrap());
            }
        });
        let dry = open(&plain).render_window(&plain, 0.0, 4.0, 0.5).unwrap();
        assert!(whole.iter().zip(&dry).skip(96_000).any(|(a, b)| (a[0] - b[0]).abs() > 1e-3));
        assert_eq!(open(&night).render_window_pre_limiter(&night, 1.0, 1.0).unwrap(), open(&plain).render_window_pre_limiter(&plain, 1.0, 1.0).unwrap());
        night.tracks[0].solo = Some(true);
        let mut solo = plain.clone();
        solo.tracks[0].solo = Some(true);
        assert_eq!(open(&night).render_window(&night, 1.0, 1.0, 0.5).unwrap(), open(&solo).render_window(&solo, 1.0, 1.0, 0.5).unwrap());

        let mut piped=ChunkedMixer::export_mixer(&edl,&db_path,&roots).unwrap();
        let mut baseline=ChunkedMixer::new(&edl,&db_path,&roots,None).unwrap().for_offline_render();
        let cancel=std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope|{
            let inputs=piped.pipeline(scope,&edl,0.25,&cancel);
            for i in 0..8{
                let start=i as f64*0.25;
                assert_eq!(piped.streamed(&edl,start,0.25,0.9,true,&inputs).unwrap(),baseline.render_window(&edl,start,0.25,0.9).unwrap());
            }
        });

        // 1. Mute na faixa A -> apenas energia Side (L + R ~ 0, |L - R| > 0)
        edl.tracks[0].mute = Some(true);
        let out_mute = mixer.render_window(&edl, 4.0, 0.5, 1.0).unwrap();
        let mid_rms = (out_mute[1000..].iter().map(|s| ((s[0] + s[1]) * 0.5).powi(2)).sum::<f32>()
            / (out_mute.len() - 1000) as f32)
            .sqrt();
        let side_rms = (out_mute[1000..].iter().map(|s| ((s[0] - s[1]) * 0.5).powi(2)).sum::<f32>()
            / (out_mute.len() - 1000) as f32)
            .sqrt();
        assert!(mid_rms < 1e-4, "muted Mid track leaked: {}", mid_rms);
        assert!(side_rms > 0.1, "unmuted Side track missing: {}", side_rms);

        // 2. Solo na faixa A (sem mute) -> apenas energia Mid (|L - R| ~ 0, |L + R| > 0)
        edl.tracks[0].mute = Some(false);
        edl.tracks[0].solo = Some(true);
        let out_solo = mixer.render_window(&edl, 5.0, 0.5, 1.0).unwrap();
        let mid_rms_s = (out_solo[1000..].iter().map(|s| ((s[0] + s[1]) * 0.5).powi(2)).sum::<f32>()
            / (out_solo.len() - 1000) as f32)
            .sqrt();
        let side_rms_s = (out_solo[1000..].iter().map(|s| ((s[0] - s[1]) * 0.5).powi(2)).sum::<f32>()
            / (out_solo.len() - 1000) as f32)
            .sqrt();
        assert!(side_rms_s < 1e-4, "non-solo Side track leaked: {}", side_rms_s);
        assert!(mid_rms_s > 0.1, "solo Mid track missing: {}", mid_rms_s);

        // 3. Hot-reload: adiciona faixa C e sincroniza caminhos
        edl.tracks[0].solo = Some(false);
        edl.tracks.push(Track {
            id: "trk_c".into(),
            name: "Extra".into(),
            role: TrackRole::SecondaryTexture,
            color_token: Some(ColorToken::NatureSage),
            gain_db: 0.0,
            pan: 0.0,
            mute: Some(false),
            solo: Some(true), meander: None, gain_automation: None,
            dsp_chain: None,
            segments: vec![mk_seg("seg_c", &id_c)],
        });
        mixer.sync_clip_paths(&edl, &db_path, &roots).unwrap();
        let out_c = mixer.render_window(&edl, 3.0, 0.5, 1.0).unwrap();
        let c_rms = (out_c[1000..].iter().map(|s| s[0] * s[0]).sum::<f32>()
            / (out_c.len() - 1000) as f32)
            .sqrt();
        assert!(c_rms > 0.1, "hot-reloaded track C should render after sync_clip_paths");

        // Sinais ortogonais permitem identificar as duas fontes no meio da emenda.
        edl.tracks.truncate(1);
        let mut a = mk_seg("outgoing", &id_a);
        a.timeline_end_sec = 12.0;
        a.remix_mode = RemixMode::SubSliceShuffle;
        a.crossfade_curve = Some(CrossfadeCurve::EqualPower);
        a.slack_variation_pct = Some(0.0);
        a.perlin_intensity_mod = Some(false);
        let mut b = a.clone();
        b.segment_id = "incoming".into();
        b.source_clip_id = id_b;
        b.timeline_start_sec = 12.0;
        b.timeline_end_sec = 60.0;
        b.transition_in_crossfade_ms = Some(4000);
        edl.tracks[0].segments = vec![a, b];
        let mut long = edl.clone();
        long.total_duration_sec = 12_000;
        let segments = &mut long.tracks[0].segments;
        segments[0].timeline_start_sec = 100.0;
        segments[0].timeline_end_sec = 5004.0;
        segments[0].remix_mode = RemixMode::SourceLoop;
        segments[1].timeline_start_sec = 5000.0;
        segments[1].timeline_end_sec = 12000.0;
        segments[1].remix_mode = RemixMode::SourceLoop;
        let legacy = TrackPlayback::compile(&long, &long.tracks[0]);
        assert_eq!(legacy.joins[0].region.end, 5900.0);
        assert_eq!(legacy.playback[0].fade_in, 900.0);
        assert_eq!(legacy.playback[1].edge_start, 100.0);
        long.tracks[0].segments[1].transition_in_crossfade_ms = Some(1_800_000);
        let extended = TrackPlayback::compile(&long, &long.tracks[0]);
        assert_eq!(extended.joins[0].region.end, 6800.0);

        let joined = mixer.render_window(&edl, 11.8, 4.5, 1.0).unwrap();
        let at = |seconds: f64| joined[((seconds - 11.8) * 48000.0) as usize];
        let [left, right] = at(14.0);
        assert!((left + right).abs() > 0.22 && (left - right).abs() > 0.18,
            "both sources must be audible in the same frame");
        for seconds in [11.9, 12.0, 12.03, 13.1, 14.0, 15.2, 16.0] {
            let [l, r] = at(seconds);
            assert!((l * l + r * r).sqrt() >= 0.28, "energy dip at {seconds}s");
        }

        let opening = mixer.render_window(&edl, 0.0, 3.2, 1.0).unwrap();
        let ending = mixer.render_window(&edl, 54.9, 5.1, 1.0).unwrap();
        assert!(opening[4800][0].abs() < 0.003);
        assert!(opening.last().unwrap()[0].abs() > 0.19);
        assert!(ending[960][0].abs() > 0.18);
        assert!(ending.last().unwrap()[0].abs() < 0.003);

        let track = &mut edl.tracks[0];
        track.segments.truncate(1);
        track.segments[0].remix_mode = RemixMode::SourceLoop;
        let reference = mixer.render_track_clips(&edl, &edl.tracks[0], 5.9, 9600, None).unwrap();

        let track = &mut edl.tracks[0];
        let left = &mut track.segments[0];
        let mut right = left.clone();
        let origin = crate::edl::PlaybackTrim {
            origin_id: left.segment_id.clone(),
            offset_sec: 0.0,
            duration_sec: 12.0,
        };
        left.timeline_end_sec = 6.0;
        left.playback_trim = Some(origin.clone());
        right.segment_id = "outgoing_right".into();
        right.timeline_start_sec = 6.0;
        right.playback_trim = Some(crate::edl::PlaybackTrim { offset_sec: 6.0, ..origin });
        track.segments.push(right);
        let cut = mixer.render_track_clips(&edl, &edl.tracks[0], 5.9, 9600, None).unwrap();
        assert_eq!(reference, cut, "splitting a loop must keep its phase and gain");

        let mut isolated = mk_seg("isolated", &id_a);
        isolated.remix_mode = RemixMode::OneShotEvent;
        isolated.timeline_start_sec = 20.0;
        isolated.timeline_end_sec = 29.0;
        edl.tracks[0].segments = vec![isolated];
        let level = |mixer: &mut ChunkedMixer, time| {
            mixer.render_track_clips(&edl, &edl.tracks[0], time, 1, None).unwrap()[0][0]
        };
        let full = level(&mut mixer, 24.5);
        assert!(full > 0.25);
        for (time, gain) in [(20.0, 0.0), (20.0875, 0.25), (20.175, 0.5), (20.2625, 0.75),
            (27.5, 0.75), (28.0, 0.5), (28.5, 0.25), (29.0, 0.0)] {
            assert!((level(&mut mixer, time) - gain * full).abs() < 1e-6, "envelope at {time}s");
        }

        let mut ambient = mk_seg("isolated_ambient", &id_a);
        ambient.remix_mode = RemixMode::SourceLoop;
        ambient.timeline_start_sec = 20.0;
        ambient.timeline_end_sec = 40.0;
        ambient.slack_variation_pct = Some(0.0);
        ambient.perlin_intensity_mod = Some(false);
        edl.tracks[0].segments = vec![ambient.clone()];
        let at = |mixer: &mut ChunkedMixer, state: &Edl, time| {
            mixer.render_track_clips(state, &state.tracks[0], time, 1, None).unwrap()[0][0]
        };
        assert!((at(&mut mixer, &edl, 21.5) - 0.5 * full).abs() < 1e-6);
        assert!((at(&mut mixer, &edl, 37.5) - 0.5 * full).abs() < 1e-6);
        let reference = mixer.render_track_clips(&edl, &edl.tracks[0], 20.9, 9600, None).unwrap();
        let mut left = ambient.clone();
        let origin = crate::edl::PlaybackTrim { origin_id: ambient.segment_id.clone(), offset_sec: 0.0, duration_sec: 20.0 };
        left.timeline_end_sec = 21.0;
        left.playback_trim = Some(origin.clone());
        ambient.segment_id.push_str("_right");
        ambient.timeline_start_sec = 21.0;
        ambient.playback_trim = Some(crate::edl::PlaybackTrim { offset_sec: 1.0, ..origin });
        edl.tracks[0].segments = vec![left, ambient];
        let cut = mixer.render_track_clips(&edl, &edl.tracks[0], 20.9, 9600, None).unwrap();
        assert_eq!(reference, cut, "a cut inside a fade must preserve the original ramp");

        let _ = std::fs::remove_dir_all(&base);
    }
}

// Continuous stereo energy tracker. Work in short fixed blocks, independent of render window.
// The long reference follows intentional ramps. Silence and large transients get no makeup.
#[derive(Default)]
struct BedGuard {
    m:f64, s:f64, fast:f64, slow:f64, width:f64, level:f64, ticks:usize, count:usize, sums:[f64;2], residual:f64, base:f64, trim:f64, power:f64
}
impl BedGuard {
 fn process(&mut self, frames:&mut [[f64;2]], sr:f64){
    if self.width==0. {self.width=1.; self.level=1.;self.trim=1.;}
    let n=(sr*0.005).round().max(1.) as usize;
    let mut rest=frames;
    while !rest.is_empty(){
        let (chunk,next)=rest.split_at_mut((n-self.count).min(rest.len()));
        rest=next;
        let width=if self.s>1e-12 && self.m>1e-12 {(0.65*self.m/self.s).sqrt().clamp(0.48,1.)}else{1.};
        let norm=if self.m+self.s>1e-12 {((self.m+self.s)/(self.m+self.s*width*width)).sqrt().min(1.22)}else{1.};
        let ratio=self.slow/self.fast.max(1e-14);
        let g=if self.fast>1e-8 && self.ticks>=12 {ratio.powf(0.405).clamp(0.70,1.36)}else{1.};
        // Measure the corrected signal independently. Keep the final trim within ~1 dB.
        let adjust=if self.residual>1e-8 && self.ticks>=12 {(self.base/self.residual).powf(0.22).clamp(0.88,1.14)}else{1.};
        let dt=(adjust-self.trim)/(sr*0.03);
        let dw=(width-self.width)/(sr*0.055);
        let dg=(norm*g-self.level)/(sr*0.019);
        for f in chunk.iter_mut(){
            let mid=(f[0]+f[1])*0.5;
            let side=(f[0]-f[1])*0.5;
            self.sums[0]+=mid*mid;self.sums[1]+=side*side;
            self.width+=dw;self.level+=dg;
            self.trim+=dt;
            let side=side*self.width;
            self.power+=(mid*mid+side*side)*self.level*self.level;
            let gain=self.level*self.trim;
            *f=[(mid+side)*gain,(mid-side)*gain];
        }
        self.count+=chunk.len();
        if self.count==n{
            let [m,s]=self.sums.map(|x|x/n as f64);
            self.sums=[0.;2];self.count=0;
            self.m+=0.023*(m-self.m); self.s+=0.023*(s-self.s);
            self.fast+=0.16*(m+s-self.fast);
            self.ticks+=1;
            let smoothing=if self.ticks<=100 {1./self.ticks as f64}else{0.00045};
            self.slow+=smoothing*(m+s-self.slow);
            let corrected=self.power/n as f64;
            self.residual+=0.05*(corrected-self.residual);
            self.base+=(if self.ticks<=100 {smoothing}else{0.001})*(corrected-self.base);
            self.power=0.;
        }
    }
 }
}
#[test]
fn bed_guard_improves_mono_without_erasing_stereo(){
 let mut a:Vec<_>=(0..144000).map(|i|[(i as f64*0.1).sin()*0.1,(i as f64*0.19).cos()*0.1]).collect();
 BedGuard::default().process(&mut a,48000.);
 let corr=crate::dsp::evaluate_qa(&a.iter().map(|x|[x[0] as f32,x[1] as f32]).collect::<Vec<_>>(),48000,-1.).phase_correlation;
 assert!(corr>=0.1 && corr<0.5,"{corr}");
}


static PEAKS:[[std::sync::atomic::AtomicU32;2];128]=[const{[const{std::sync::atomic::AtomicU32::new(0)};2]};128];
pub fn take_peaks()->Vec<[f32;2]>{
 PEAKS.iter().map(|p|std::array::from_fn(|i|f32::from_bits(p[i].swap(0,std::sync::atomic::Ordering::Relaxed)))).collect()
}
