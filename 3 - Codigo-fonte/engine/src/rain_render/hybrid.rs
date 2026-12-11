use super::convolution::{Kernel, Slot, FRAMES};
use super::{db_to_lin, Biquad, Generator, StereoReverb, FRAC_PI_2, RATE, SR, TAU};
use crate::rain_score::{Position, RainControls, RainScore, SlotName, Spectral};
use crate::{acoustic_profile, decode, security};
use anyhow::{anyhow, ensure, Context, Result};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;

type Block = [[f32; 2]; FRAMES];

pub(super) struct PreparedStems {
    close: Option<(Block, f32)>,
    ambient: Option<Block>,
}

#[derive(Clone, Serialize)]
pub struct AssetUse {
    role: &'static str,
    file: String,
    ir_db_before_normalization: Option<f32>,
}

#[derive(Clone)]
struct AudioAsset {
    file: PathBuf,
    duration: f64,
}

impl AudioAsset {
    fn open(file: &str, roots: &[String]) -> Result<Self> {
        let path = roots
            .iter()
            .find_map(|root| {
                security::resolve_vault_file(root, file, roots)
                    .ok()
                    .filter(|p| p.is_file())
            })
            .with_context(|| {
                format!("Arquivo não encontrado ou inacessível no acervo configurado: {file}")
            })?;
        let duration = decode::probe_metadata(&path)?.duration_sec;
        ensure!(
            duration.is_finite() && duration >= 0.02,
            "Duração inválida para {file}"
        );
        Ok(Self {
            file: path,
            duration,
        })
    }

    fn read(&self, from: f64, seconds: f64) -> Result<Vec<[f32; 2]>> {
        let frames =
            decode::decode_window_stereo(&self.file, from, seconds.min(self.duration - from), RATE)
                .with_context(|| format!("Falha ao decodificar {}", self.file.display()))?;
        ensure!(
            !frames.is_empty(),
            "Arquivo de áudio sem amostras: {}",
            self.file.display()
        );
        Ok(frames)
    }
}

struct Grain {
    samples: Vec<[f32; 2]>,
    step: f64,
    start: u64,
    duration: u64,
}

struct Granular {
    asset: AudioAsset,
    rng: ChaCha8Rng,
    grains: [Option<Grain>; 2],
    next: u64,
    fade: u64,
    last_offset: Option<f64>,
}

impl Granular {
    fn new(asset: AudioAsset, seed: u64) -> Self {
        let fade = (asset.duration * 0.18).clamp(0.004, 0.9);
        Self {
            asset,
            rng: ChaCha8Rng::seed_from_u64(seed),
            grains: [None, None],
            next: 0,
            fade: (fade * SR) as u64,
            last_offset: None,
        }
    }

    fn fill(&mut self, frame: u64, block: &mut Block) -> Result<()> {
        for (index, sum) in block.iter_mut().enumerate() {
            let frame = frame + index as u64;
            for slot in &mut self.grains {
                if slot.as_ref().is_some_and(|g| frame >= g.start + g.duration) {
                    *slot = None;
                }
            }
            if frame >= self.next {
                let seconds = self.rng.gen_range(8.0..18.0_f64).min(self.asset.duration);
                let space = self.asset.duration - seconds;
                let mut offset = self.rng.gen_range(0.0..=space);
                if let Some(previous) = self.last_offset {
                    if space > 2.0 && (previous - offset).abs() < 1.0 {
                        offset = (offset + space * 0.5) % space;
                    }
                }
                self.last_offset = Some(offset);
                let step = self.rng.gen_range(0.988..1.012);
                let samples = self.asset.read(offset, seconds)?;
                let duration = (samples.len() as f64 / step) as u64;
                ensure!(
                    duration >= self.fade * 2,
                    "Grão demasiado curto em {}",
                    self.asset.file.display()
                );
                let free = self
                    .grains
                    .iter_mut()
                    .find(|slot| slot.is_none())
                    .ok_or_else(|| anyhow!("Sobreposição granular excedeu dois grãos"))?;
                *free = Some(Grain {
                    samples,
                    step,
                    start: frame,
                    duration,
                });
                self.next = frame + duration - self.fade;
            }
            *sum = [0.0; 2];
            for grain in self.grains.iter().flatten() {
                let age = frame - grain.start;
                let t = (age as f64 * grain.step).min((grain.samples.len() - 1) as f64);
                let i = t.floor() as usize;
                let a = grain.samples[i];
                let b = grain.samples[(i + 1).min(grain.samples.len() - 1)];
                let progress = age.min(grain.duration - age) as f64 / self.fade as f64;
                let gain = (progress.min(1.0) * FRAC_PI_2).sin() as f32;
                for channel in 0..2 {
                    sum[channel] +=
                        (a[channel] + (b[channel] - a[channel]) * (t.fract() as f32)) * gain;
                }
            }
        }
        Ok(())
    }
}

struct Event {
    frames: Vec<[f32; 2]>,
    times: Vec<u64>,
    gain: f32,
}

impl Event {
    fn mix(&self, absolute: u64, frames: &mut Block) {
        for &time in &self.times {
            if time + self.frames.len() as u64 <= absolute || time >= absolute + FRAMES as u64 {
                continue;
            }
            let first = time.max(absolute);
            let last = (absolute + FRAMES as u64).min(time + self.frames.len() as u64);
            for position in first..last {
                let sample = self.frames[(position - time) as usize];
                let out = &mut frames[(position - absolute) as usize];
                out[0] += sample[0] * self.gain;
                out[1] += sample[1] * self.gain;
            }
        }
    }
}

#[derive(Clone)]
struct Change {
    frame: u64,
    slot: SlotName,
    kernel: Arc<Kernel>,
}

#[derive(Clone)]
pub(super) struct Prepared {
    close: Arc<Kernel>,
    space: Arc<Kernel>,
    distant: Arc<Kernel>,
    close_stem: Option<(AudioAsset, f32)>,
    ambient_stem: Option<AudioAsset>,
    changes: Vec<Change>,
    events: Arc<Vec<Event>>,
    pub(super) used: Vec<AssetUse>,
    seed: u64,
}

impl Prepared {
    pub(super) fn load(score: &RainScore, roots: &[String]) -> Result<Self> {
        let seed = score.hybrid.seed.unwrap_or_else(|| {
            let key = blake3::hash(score.project_title.trim().as_bytes());
            u64::from_le_bytes(key.as_bytes()[..8].try_into().expect("hash de oito bytes"))
        });
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x6275_735f);
        let mut used = Vec::new();
        let mut close_stem = None;
        let mut close = Kernel::new(&[[1.0, 1.0]])?;
        if let Some(surface) = &score.selected_assets.close_surface {
            let asset = AudioAsset::open(&surface.file, roots)?;
            let profile = acoustic_profile::analyze(&asset.file, asset.duration)?;
            let response = match profile.surface_response {
                Some(response) => response,
                None => surface_excerpt(&asset)?,
            };
            close = Kernel::new(&response)
                .with_context(|| format!("Perfil Close de {}", surface.file))?;
            used.push(AssetUse {
                role: "Close",
                file: surface.file.clone(),
                ir_db_before_normalization: Some(close.energy_db),
            });
            if surface.granular_mix > 0.0 {
                close_stem = Some((asset, surface.granular_mix as f32));
            }
        }
        let mut distant = Kernel::new(&[[1.0, 1.0]])?;
        if let Some(background) = &score.selected_assets.distant_bed {
            let asset = AudioAsset::open(&background.spectral_dna_source, roots)?;
            let profile = acoustic_profile::analyze(&asset.file, asset.duration)?;
            let impulse: Vec<_> = profile
                .distant_fir
                .into_iter()
                .map(|tap| [tap; 2])
                .collect();
            distant = Kernel::new(&impulse)?;
            used.push(AssetUse {
                role: "Distant",
                file: background.spectral_dna_source.clone(),
                ir_db_before_normalization: Some(distant.energy_db),
            });
        }
        let ambient_stem = score
            .selected_assets
            .space_acoustics
            .as_ref()
            .map(|acoustics| {
                let asset = AudioAsset::open(&acoustics.ambient_stem, roots)?;
                used.push(AssetUse {
                    role: "Space · ambiência",
                    file: acoustics.ambient_stem.clone(),
                    ir_db_before_normalization: None,
                });
                Ok::<_, anyhow::Error>(asset)
            })
            .transpose()?;
        let space = if let Some(file) = score
            .selected_assets
            .space_acoustics
            .as_ref()
            .and_then(|a| a.ir_file.as_deref())
        {
            let kernel = load_ir(file, 3.5, roots)?;
            used.push(AssetUse {
                role: "Space · IR",
                file: file.into(),
                ir_db_before_normalization: Some(kernel.energy_db),
            });
            kernel
        } else {
            // Resposta gerada pela reverberação nativa quando a cena não fornece uma IR.
            let mut reverb = StereoReverb::new(SR, 1.0, 0.43, 0.45, 14.0);
            let ir: Vec<_> = (0..RATE)
                .map(|i| {
                    let pulse = if i == 0 { 1.0 } else { 0.0 };
                    let (left, right) = reverb.process_stereo(pulse, pulse);
                    [(left - pulse) as f32, (right - pulse) as f32]
                })
                .collect();
            let kernel = Kernel::new(&ir)?;
            used.push(AssetUse {
                role: "Space · IR sintetizada",
                file: "Reverberação nativa do Audion".into(),
                ir_db_before_normalization: Some(kernel.energy_db),
            });
            kernel
        };
        let mut changes = Vec::new();
        for change in &score.hybrid.ir_changes {
            let (role, limit) = match change.slot {
                SlotName::Close => ("Close · troca", 0.25),
                SlotName::Space => ("Space · troca", 3.5),
            };
            let kernel = load_ir(&change.file, limit, roots)?;
            used.push(AssetUse {
                role,
                file: change.file.clone(),
                ir_db_before_normalization: Some(kernel.energy_db),
            });
            changes.push(Change {
                frame: (change.at_seconds * SR).round() as u64,
                slot: change.slot,
                kernel,
            });
        }
        changes.sort_by_key(|change| change.frame);
        let mut events = Vec::new();
        for event in &score.selected_assets.rare_events {
            if event.max_occurrences == 0 {
                continue;
            }
            let asset = AudioAsset::open(&event.file, roots)?;
            let window = event.window_seconds[1] - event.window_seconds[0];
            let length = asset.duration.min(18.0).min(window);
            let mut frames = asset.read(0.0, length)?;
            let mut filter = Biquad::lowpass(SR, event.lowpass_hz, 0.707);
            let count = frames.len();
            let fade = (count / 8).min(RATE as usize / 5).max(1);
            for (index, stereo) in frames.iter_mut().enumerate() {
                let weight = (index.min(count - index - 1) as f32 / fade as f32).min(1.0);
                let (l, r) = filter.process_stereo(stereo[0] as f64, stereo[1] as f64);
                *stereo = [l as f32 * weight, r as f32 * weight];
            }
            let max = event
                .max_occurrences
                .min(16)
                .min((window / (count as f64 / SR)).floor().max(1.0) as u32);
            let interval = window / max as f64;
            let times = (0..max)
                .map(|n| {
                    let jitter = rng.gen_range(0.0..=(interval - count as f64 / SR).max(0.0));
                    ((event.window_seconds[0] + interval * n as f64 + jitter) * SR).round() as u64
                })
                .collect();
            events.push(Event {
                frames,
                times,
                gain: db_to_lin(event.gain_db) as f32,
            });
            used.push(AssetUse {
                role: "Evento raro",
                file: event.file.clone(),
                ir_db_before_normalization: None,
            });
        }
        Ok(Self {
            close,
            space,
            distant,
            close_stem,
            ambient_stem,
            changes,
            events: Arc::new(events),
            used,
            seed,
        })
    }
}

fn load_ir(file: &str, max: f64, roots: &[String]) -> Result<Arc<Kernel>> {
    let asset = AudioAsset::open(file, roots)?;
    ensure!(
        asset.duration <= max + 0.002,
        "A IR {file} deve ter até {max:.2} s."
    );
    Kernel::new(&asset.read(0.0, max)?)
}

fn surface_excerpt(asset: &AudioAsset) -> Result<Vec<[f32; 2]>> {
    let data = asset.read(0.0, 2.0)?;
    let max = data
        .iter()
        .take(data.len().saturating_sub(1).max(1))
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            a[0].abs()
                .max(a[1].abs())
                .total_cmp(&b[0].abs().max(b[1].abs()))
        })
        .map_or(0, |(index, _)| index);
    let start = max.min(data.len().saturating_sub((SR * 0.05) as usize));
    let frames = &data[start..(start + (SR * 0.1) as usize).min(data.len())];
    Ok(frames
        .iter()
        .enumerate()
        .map(|(index, [l, r])| {
            let taper = 0.5
                + 0.5 * (std::f32::consts::PI * index as f32 / frames.len().max(2) as f32).cos();
            [l * taper, r * taper]
        })
        .collect())
}

struct Spatial {
    width: f32,
    left: f32,
    right: f32,
}

impl From<Position> for Spatial {
    fn from(position: Position) -> Self {
        let (right, left) = ((position.pan + 1.0) * 0.5 * FRAC_PI_2).sin_cos();
        Self {
            width: position.width as f32,
            left: (left * 2.0_f64.sqrt()) as f32,
            right: (right * 2.0_f64.sqrt()) as f32,
        }
    }
}

impl Spatial {
    fn apply(&self, frame: [f32; 2]) -> [f32; 2] {
        let mid = (frame[0] + frame[1]) * 0.5;
        let side = (frame[0] - frame[1]) * 0.5 * self.width;
        [(mid + side) * self.left, (mid - side) * self.right]
    }
}

pub(super) fn spectral_filters(tone: Spectral) -> [Biquad; 3] {
    let [mx, my] = tone.mass;
    let [sx, sy] = tone.strength;
    let [px, py] = tone.presence;
    [
        Biquad::low_shelf(SR, 70.0 * 5.5f64.powf(mx), -18.0 + 26.0 * my),
        Biquad::peaking(
            SR,
            400.0 * 8.5f64.powf(sx),
            0.6 + 1.2 * (1.0 - (2.0 * sx - 1.0).abs()),
            -18.0 + 24.0 * sy,
        ),
        Biquad::high_shelf(SR, 3500.0 * 4.5f64.powf(px), -20.0 + 26.0 * py),
    ]
}

fn filtered(mut x: [f32; 2], filters: &mut [Biquad]) -> [f32; 2] {
    for filter in filters {
        let (l, r) = filter.process_stereo(x[0] as f64, x[1] as f64);
        x = [l as f32, r as f32];
    }
    x
}

pub(super) struct Pipeline {
    scene: Prepared,
    close: Slot,
    distant: Slot,
    space: Slot,
    close_stem: Option<(Granular, f32)>,
    ambient: Option<Granular>,
    close_source: Generator,
    rain_source: Generator,
    distant_rng: ChaCha8Rng,
    close_position: Spatial,
    distant_position: Spatial,
    space_position: Spatial,
    shape: [Biquad; 3],
    distant_shape: [Biquad; 3],
    air: Biquad,
    master: Vec<Biquad>,
    change_index: usize,
    previous: Option<RainControls>,
    start: u64,
    position: u64,
}

impl Pipeline {
    pub(super) fn new(mut scene: Prepared, score: &RainScore, start: u64) -> Self {
        let phase_seed = scene.seed ^ start;
        let (mut close, mut space) = (scene.close.clone(), scene.space.clone());
        let mut change_index = 0;
        for change in scene.changes.iter().take_while(|c| c.frame < start) {
            match change.slot {
                SlotName::Close => close = change.kernel.clone(),
                SlotName::Space => space = change.kernel.clone(),
            }
            change_index += 1;
        }
        let settings = &score.hybrid;
        let master = settings.master;
        let q: &[f64] = if master.slope_db_oct == 24 {
            &[0.5411961, 1.306563]
        } else {
            &[0.7071068]
        };
        let global = q
            .iter()
            .map(|q| Biquad::highpass(SR, master.high_pass_hz, *q))
            .chain(
                q.iter()
                    .map(|q| Biquad::lowpass(SR, master.low_pass_hz, *q)),
            )
            .collect();
        Self {
            close: Slot::prepared(
                close,
                scene
                    .changes
                    .iter()
                    .filter(|c| c.slot == SlotName::Close)
                    .map(|c| &c.kernel),
            ),
            space: Slot::prepared(
                space,
                scene
                    .changes
                    .iter()
                    .filter(|c| c.slot == SlotName::Space)
                    .map(|c| &c.kernel),
            ),
            distant: Slot::new(scene.distant.clone()),
            close_stem: scene
                .close_stem
                .take()
                .map(|(asset, mix)| (Granular::new(asset, phase_seed ^ 0xc105e), mix)),
            ambient: scene
                .ambient_stem
                .take()
                .map(|asset| Granular::new(asset, phase_seed ^ 0xa8be)),
            close_source: Generator::new(start, phase_seed ^ 0xc105e0),
            rain_source: Generator::new(start, phase_seed ^ 0xae17),
            distant_rng: ChaCha8Rng::seed_from_u64(phase_seed ^ 0xd157a),
            close_position: settings.close.into(),
            distant_position: settings.distant.into(),
            space_position: settings.space.into(),
            shape: std::array::from_fn(|_| Biquad::identity()),
            distant_shape: settings
                .distant_spectral
                .map(spectral_filters)
                .unwrap_or_else(|| std::array::from_fn(|_| Biquad::identity())),
            air: Biquad::identity(),
            master: global,
            change_index,
            previous: None,
            start,
            position: 0,
            scene,
        }
    }

    pub(super) fn prepare_stems(&mut self) -> Result<PreparedStems> {
        let close = if let Some((stem, mix)) = &mut self.close_stem {
            let mut frames = [[0.0; 2]; FRAMES];
            stem.fill(self.position, &mut frames)?;
            Some((frames, *mix))
        } else {
            None
        };
        let ambient = if let Some(stem) = &mut self.ambient {
            let mut frames = [[0.0; 2]; FRAMES];
            stem.fill(self.position, &mut frames)?;
            Some(frames)
        } else {
            None
        };
        Ok(PreparedStems { close, ambient })
    }

    pub(super) fn process(
        &mut self,
        mut controls: RainControls,
        stems: &PreparedStems,
        output: &mut [[f64; 2]],
    ) {
        // Etapa 1: interpolação da partitura no chamador e suavização das macros aqui.
        let prior = self.previous.unwrap_or(controls);
        let alpha = 1.0 - (-(FRAMES as f64 / SR) / 0.045).exp();
        let ease = |a: f64, b: f64| a + (b - a) * alpha;
        controls.rainfall.distance = ease(prior.rainfall.distance, controls.rainfall.distance);
        controls.rainfall.wetness = ease(prior.rainfall.wetness, controls.rainfall.wetness);
        controls.environment.drops = ease(prior.environment.drops, controls.environment.drops);
        controls.environment.blend = ease(prior.environment.blend, controls.environment.blend);
        self.previous = Some(controls);
        let absolute = self.start + self.position;
        while let Some(change) = self
            .scene
            .changes
            .get(self.change_index)
            .filter(|c| c.frame <= absolute)
        {
            match change.slot {
                SlotName::Close => self.close.replace(change.kernel.clone()),
                SlotName::Space => self.space.replace(change.kernel.clone()),
            }
            self.change_index += 1;
        }
        let rain = controls.rainfall;
        let distance = rain.distance;
        let flutter = db_to_lin(
            1.1 * (TAU * 0.031 * (absolute as f64 / SR)).sin()
                + 0.6 * (TAU * 0.079 * absolute as f64 / SR).sin(),
        );
        let speed = 0.5 * 10.0_f64.powf(3.3 * rain.density);
        let bed_gain = (0.12 + 0.28 * rain.density + 0.0002 * speed) * flutter;
        let mut excitation = controls;
        excitation.environment.drops = 1.0;
        let mut input = [[0.0; 2]; FRAMES];
        let mut close = [[0.0; 2]; FRAMES];
        let mut rain_pre_air = [[0.0; 2]; FRAMES];
        let mut distant = [[0.0; 2]; FRAMES];
        let mut space = [[0.0; 2]; FRAMES];

        // Etapa 2: superfície próxima. Drops é aplicado depois da textura/convolução.
        for x in &mut input {
            let (bed, drops) =
                self.close_source
                    .excite(excitation, speed.min(180.0) / SR, bed_gain);
            self.close_source.frame += 1;
            *x = std::array::from_fn(|c| (0.28 * bed[c] + drops[c]) as f32);
        }
        self.close.process(&input, &mut close);
        if let Some((stem, mix)) = &stems.close {
            for (x, grain) in close.iter_mut().zip(stem) {
                for c in 0..2 {
                    x[c] += (grain[c] * 0.36 - x[c]) * *mix;
                }
            }
        }
        for (index, x) in close.iter_mut().enumerate() {
            let amount = prior.environment.drops
                + (controls.environment.drops - prior.environment.drops) * index as f64
                    / FRAMES as f64;
            for value in x {
                *value *= (1.5 * amount) as f32;
            }
        }

        // Etapa 3: a chuva principal tem gerador independente e envio pré-absorção.
        for (current, next) in self
            .shape
            .iter_mut()
            .zip(spectral_filters(controls.spectral))
        {
            current.retune(next);
        }
        for x in &mut rain_pre_air {
            let (bed, drops) =
                self.rain_source
                    .excite(excitation, speed.min(180.0) * 0.62 / SR, bed_gain);
            self.rain_source.frame += 1;
            *x = filtered(
                std::array::from_fn(|c| (bed[c] + 0.38 * drops[c]) as f32),
                &mut self.shape,
            );
        }
        self.air.retune(Biquad::lowpass(
            SR,
            19000.0 * 0.09_f64.powf(distance),
            0.707,
        ));

        // Etapa 4: textura espectral sem repetir a gravação fonte.
        for x in &mut input {
            *x = std::array::from_fn(|_| {
                (self.distant_rng.gen::<f32>() * 2.0 - 1.0) * bed_gain as f32 * 0.36
            });
        }
        self.distant.process(&input, &mut distant);
        for x in &mut distant {
            *x = self
                .distant_position
                .apply(filtered(*x, &mut self.distant_shape));
        }

        // Etapa 5: somente o bus recebe a IR de espaço e o ambiente gravado.
        let send_close = (0.15 + 0.65 * distance) as f32;
        let send_rain = (0.20 + 0.80 * distance) as f32;
        for (index, x) in input.iter_mut().enumerate() {
            *x = std::array::from_fn(|c| {
                send_close * close[index][c] + send_rain * rain_pre_air[index][c]
            });
        }
        self.space.process(&input, &mut space);
        if let Some(stem) = &stems.ambient {
            for (x, grain) in space.iter_mut().zip(stem) {
                for c in 0..2 {
                    x[c] += grain[c] * 0.32;
                }
            }
        }

        // Etapa 6: panorama, soma direta, Blend bipolar e eventos agendados.
        let close_direct = (1.0 - distance).powf(1.8) as f32;
        let rain_direct = (1.0 - 0.55 * distance) as f32;
        let (space_gain, distant_gain) =
            ((controls.environment.blend + 1.0) * 0.5 * FRAC_PI_2).sin_cos();
        for (index, x) in input.iter_mut().enumerate() {
            let near = self.close_position.apply(close[index]);
            let room = self.space_position.apply(space[index]);
            let rain = filtered(rain_pre_air[index], std::slice::from_mut(&mut self.air));
            *x = std::array::from_fn(|c| {
                near[c] * close_direct
                    + rain[c] * rain_direct
                    + distant[index][c] * distant_gain as f32
                    + room[c] * space_gain as f32
            });
        }
        for event in self.scene.events.iter() {
            event.mix(absolute, &mut input);
        }

        // Etapa 7: filtros globais; ganho, limitador e medição ficam no gravador.
        for (out, raw) in output.iter_mut().zip(input) {
            *out = filtered(raw.map(|x| x * 0.5), &mut self.master).map(f64::from);
        }
        self.position += FRAMES as u64;
    }
}
