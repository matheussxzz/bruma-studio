use super::{continuous_source, entry_matches_exclusion, ScenePlan};
use crate::{catalog, creative::{matches_keywords, HistoryDigest}, edl, paths::AppPaths, rain_score::{RainScore, Position}, util};
use anyhow::{ensure, Context, Result};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, fs, path::Path};

pub const FILE: &str = "designer-plan.json";

/// Seleção disponível para o Designer conforme as mesmas exclusões da composição.
pub fn eligible_recordings(db: &Path, roots: &[String], title: &str, description: &str, image_name: &str) -> Result<Vec<String>> {
    let (_, excluded) = super::parse_exclusions_and_inclusions(&util::normalize_text(
        &format!("{title}. {description}. {image_name}"),
    ));
    let conn = catalog::init_db(db)?;
    let mut query = conn.prepare("SELECT root_folder, rel_path, filename, category, tags_norm FROM current_vfx_files ORDER BY rel_path")?;
    let mut rows = query.query([])?;
    let mut paths = HashSet::new();
    while let Some(row) = rows.next()? {
        let root: String = row.get(0)?;
        if !roots.iter().any(|allowed| allowed.eq_ignore_ascii_case(&root)) { continue; }
        let relative: String = row.get(1)?;
        let filename: String = row.get(2)?;
        let category: String = row.get(3)?;
        let tags: String = row.get(4)?;
        let tags = tags.split_whitespace().take(catalog::MAX_TAGS).collect::<Vec<_>>().join(" ");
        if !super::recording_matches_exclusion(&category, &filename, &tags, &excluded) {
            paths.insert(relative.replace('\\', "/"));
        }
    }
    let mut paths: Vec<_> = paths.into_iter().collect();
    paths.sort_unstable();
    Ok(paths)
}

/// O que o motor entende do texto antes de compor: sons pedidos, sons recusados e as camadas
/// que os atos da narrativa viram. Usa o mesmo código da composição, então a prévia não mente.
pub fn preview_layers(title: &str, description: &str, duration_sec: f64) -> serde_json::Value {
    let plan = super::analyze_scene_brief(None, Some(title), Some(description), None, None);
    serde_json::json!({
        "included": plan.included_elements, "excluded": plan.excluded_elements,
        "surface": super::narrative::rain_surface(title, description).map(|surface| surface.id),
        "layer_map": super::narrative::map_from_acts(&format!("{title}\n{description}"), duration_sec, &plan.excluded_elements),
    })
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DesignerPlan {
    pub scene: serde_json::Value,
    #[serde(default)]
    pub act_names: Vec<String>,
    #[serde(default)]
    pub locked_paths: Vec<String>,
    /// Mapa de camadas da narrativa do Designer Visual (6.11.7+). Cada camada vira uma
    /// faixa com os tempos, volumes e pan pedidos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_map: Option<serde_json::Value>,
    /// Prioridades opcionais deste projeto (6.11.12+): sons obrigatórios e pastas
    /// preferidas. Vazias por padrão; não valem para outros projetos.
    #[serde(default, skip_serializing_if = "Priorities::is_empty")]
    pub priorities: Priorities,
}

/// Onde um som obrigatório entra.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PinRole {
    /// A IA escolhe a camada (contínua ou evento, pela duração da gravação).
    #[default]
    Auto,
    /// Superfície principal: a base, que toca o vídeo inteiro.
    Base,
    /// Uma camada contínua da narrativa.
    Cama,
    /// Um evento pontual (trovão, latido, carro passando...).
    Evento,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// Caminho relativo da gravação no acervo (pasta/arquivo).
    pub file: String,
    #[serde(default)]
    pub role: PinRole,
}

/// Prioridades do usuário para um projeto: o som obrigatório sempre entra; a pasta
/// preferida é procurada primeiro, sem limitar o acervo.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Priorities {
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub pinned: Vec<Pin>,
    /// Áudios do projeto: com algum aqui, a composição usa só estes (e os obrigatórios).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
}

impl Priorities {
    pub fn is_empty(&self) -> bool { self.folders.is_empty() && self.pinned.is_empty() && self.only.is_empty() }

    /// Os IDs dos áudios escolhidos. `None` sem escolha: vale o acervo inteiro.
    pub(super) fn chosen_ids(&self, paths: &AppPaths, roots: &[String]) -> Result<Option<HashSet<String>>> {
        if self.only.is_empty() { return Ok(None); }
        let indexed: HashMap<String, String> = catalog::indexed_files(&paths.catalog_db)?.into_iter().map(|(id, file)| (file, id)).collect();
        let (mut ids, mut missing) = (HashSet::new(), Vec::new());
        for file in self.only.iter().chain(self.pinned.iter().map(|pin| &pin.file)) {
            let file = file.replace('\\', "/");
            match (indexed.get(&file), catalog::find_by_relative_path(&paths.catalog_db, roots, &file)) {
                (Some(id), Ok(clip)) => { ids.insert(id.clone()); ids.insert(clip.clip_id); }
                _ => missing.push(file),
            }
        }
        ensure!(missing.is_empty(), "Áudios escolhidos que não estão mais no acervo: {}. Tire-os da lista \"Áudios do projeto\" ou confira a pasta e reindexe.", missing.join(", "));
        Ok(Some(ids))
    }

    /// A gravação está numa pasta preferida (comparação sem acento nem caixa).
    pub fn prefers(&self, category: &str) -> bool {
        let category = util::normalize_text(category);
        self.folders.iter().any(|folder| util::normalize_text(folder) == category)
    }
}

impl DesignerPlan {
    pub fn validate(&self, duration: u64) -> Result<RainScore> {
        let score = RainScore::parse(&serde_json::to_string(&self.scene)?)?;
        ensure!((score.duration_seconds - duration as f64).abs() <= 0.5,
            "A duração do plano do Designer difere da duração do projeto.");
        ensure!((-28.0..=-10.0).contains(&score.target_lufs), "Na timeline, use um alvo entre -28 e -10 LUFS.");
        ensure!(score.keyframe_times().len() <= 128, "O Designer aceita até 128 pontos de automação.");
        ensure!(self.act_names.len() <= 128 && self.act_names.iter().all(|name| name.chars().count() <= 120)
            && self.locked_paths.len() <= 128 && self.locked_paths.iter().all(|path| path.len() <= 160),
            "Os nomes de atos ou as proteções do Designer excedem o tamanho permitido.");
        ensure!(self.layer_map.as_ref().is_none_or(|map| map.to_string().len() <= 256 * 1024),
            "O mapa de camadas do Designer excede o tamanho permitido.");
        ensure!(self.priorities.folders.len() <= 64 && self.priorities.folders.iter().all(|folder| folder.chars().count() <= 160)
            && self.priorities.pinned.len() <= 12 && self.priorities.pinned.iter().all(|pin| pin.file.len() <= 512),
            "Use até 12 sons obrigatórios e 64 pastas preferidas.");
        ensure!(self.priorities.only.len() <= 1200 && self.priorities.only.iter().all(|file| file.len() <= 512),
            "Escolha até 1200 áudios para o projeto.");
        ensure!(self.priorities.pinned.iter().filter(|pin| pin.role == PinRole::Base).count() <= 1,
            "Só um som obrigatório pode ser a superfície principal.");
        if let Some(map)=&self.layer_map{super::narrative::validate_direction(map,duration as f64)?;}
        Ok(score)
    }

    pub fn save(&self, bundle: &Path) -> Result<()> {
        util::atomic_write(&bundle.join(FILE), &serde_json::to_vec_pretty(self)?)
    }

    pub(super) fn resolve(self, paths: &AppPaths, roots: &[String], brief: &ScenePlan, duration: u64,
        description: &str, history: &HistoryDigest, rng: &mut ChaCha8Rng, take: u32, stale: &HashSet<String>) -> Result<Prepared> {
        let score = self.validate(duration)?;
        let resolve = |path: &str| -> Result<catalog::CatalogEntry> {
            let clip = catalog::find_by_relative_path(&paths.catalog_db, roots, path)
                .with_context(|| format!("Gravação do Designer indisponível: {path}. Confira o acervo e reindexe."))?;
            if let Some(excluded) = brief.excluded_elements.iter()
                .find(|element| entry_matches_exclusion(&clip, std::slice::from_ref(*element))) {
                anyhow::bail!("A gravação escolhida ({path}) conflita com a exclusão '{excluded}'. Revise a descrição ou troque a gravação.");
            }
            Ok(clip)
        };
        let assets = &score.selected_assets;
        // Uma gravação que a interface escolheu sozinha e a cena recusa não derruba a composição:
        // o curador escolhe outra. Só a protegida pelo usuário continua dando erro.
        let mut swapped = Vec::new();
        let (headline, rest) = description.split_once('\n').unwrap_or((description, ""));
        let surface = super::narrative::rain_surface(headline, rest);
        // Título de garoa com gravação pesada (ou o contrário): se não foi protegida, o curador troca.
        let strength = super::narrative::asked_strength(description);
        let off = |clip: &catalog::CatalogEntry| match strength {
            Some(false) => super::narrative::is_heavy(clip), Some(true) => super::narrative::is_light(clip), None => false };
        let mut resolve_slot = |slot: &str, path: &str| -> Result<Option<catalog::CatalogEntry>> {
            // Plano feito antes da escolha dos áudios: o que ficou fora dela não entra.
            if catalog::find_by_relative_path(&paths.catalog_db, roots, path).is_ok_and(|clip| !catalog::allows(&clip.clip_id)) { return Ok(None); }
            let locked = format!("assets.{slot}");
            let keep = self.locked_paths.iter().any(|item| item == "assets" || item == &locked || item.starts_with(&format!("{locked}.")));
            if !keep && catalog::find_by_relative_path(&paths.catalog_db, roots, path).is_ok_and(|clip| entry_matches_exclusion(&clip, &brief.excluded_elements)
                || slot == "close_surface" && (off(&clip) || surface.is_some_and(|wanted| super::narrative::wrong_surface(wanted, &clip)))) {
                swapped.push(format!("{path} não combina com a cena e foi trocada pelo curador."));
                return Ok(None);
            }
            resolve(path).map(Some)
        };
        let pins = self.priorities.pinned.iter()
            // A mensagem inteira numa linha só: a interface mostra só o texto do erro.
            .map(|pin| resolve(&pin.file).map(|clip| (pin.role, clip))
                .map_err(|error| anyhow::anyhow!("Som obrigatório não pôde entrar: {error:#}")))
            .collect::<Result<Vec<_>>>()?;
        let pinned_ids: HashSet<String> = pins.iter().map(|(_, clip)| clip.clip_id.clone()).collect();
        let base_pin = pins.iter().find(|(role, _)| *role == PinRole::Base).map(|(_, clip)| clip.clone());
        let close = match base_pin.clone() {
            Some(clip) => Some(clip),
            None => assets.close_surface.as_ref().map(|asset| resolve_slot("close_surface", &asset.file)).transpose()?.flatten(),
        };
        let space = assets.space_acoustics.as_ref().map(|asset| resolve_slot("space_acoustics", &asset.ambient_stem)).transpose()?.flatten();
        let distant = assets.distant_bed.as_ref().map(|asset| resolve_slot("distant_bed", &asset.spectral_dna_source)).transpose()?.flatten();
        let (close, space, distant) = if take > 0 {
            let mut chosen: HashSet<String> = [&close, &space, &distant].into_iter().filter_map(|item| {
                item.as_ref().map(|clip| clip.clip_id.clone())
            }).chain(stale.iter().cloned()).collect();
            let mut pick = |original: Option<catalog::CatalogEntry>, slot: &str| -> Result<Option<catalog::CatalogEntry>> {
                let Some(original) = original else { return Ok(None); };
                let locked = format!("assets.{slot}");
                let keep = pinned_ids.contains(&original.clip_id)
                    || self.locked_paths.iter().any(|path| path == "assets" || path == &locked || path.starts_with(&format!("{locked}.")));
                let selected = if keep { original } else {
                    find_alternative(paths, roots, brief, history, rng, &chosen, slot, original, &off)?
                };
                chosen.insert(selected.clip_id.clone());
                Ok(Some(selected))
            };
            (pick(close, "close_surface")?, pick(space, "space_acoustics")?, pick(distant, "distant_bed")?)
        } else { (close, space, distant) };
        let events = assets.rare_events.iter().filter(|event| event.max_occurrences > 0)
            .filter(|event| !catalog::find_by_relative_path(&paths.catalog_db, roots, &event.file).is_ok_and(|clip| !catalog::allows(&clip.clip_id)))
            .map(|event| Ok((event.window_seconds, event.max_occurrences, event.lowpass_hz, event.gain_db, resolve(&event.file)?)))
            .collect::<Result<Vec<_>>>()?;
        let duration_sec = score.duration_seconds;
        let car = surface.is_some_and(|surface| surface.id == "carro");
        let reserved: HashSet<String> = close.iter().map(|clip| clip.clip_id.clone()).collect();
        let wishes = super::narrative::Wishes {
            priorities: &self.priorities,
            retry: if catalog::is_limited() || self.locked_paths.iter().any(|p| p.starts_with("layer_map")) { 0 } else { take },
            pins: pins.iter().filter(|(role, _)| *role != PinRole::Base).cloned().collect(),
            recent_weight: &history.clip_weight,
            sleep: matches!(brief.suggested_sensation.as_str(), "dormir_profundo" | "acalmar" | "meditar"),
            car,
        };
        // Sem o mapa da IA (etapa opcional), os atos escritos na narrativa viram as camadas.
        let map = self.layer_map.clone().or_else(|| super::narrative::map_from_acts(description, duration_sec, &brief.excluded_elements));
        let mut narrative = super::narrative::resolve(paths, roots, brief, duration_sec, map.as_ref(), &reserved, &wishes);
        narrative.priority_notes.extend(swapped);
        super::narrative::validate_sources(&narrative)?;
        Ok(Prepared { acts: None, score, act_names: self.act_names, close, space, distant, events, narrative, base_pinned: base_pin.is_some() })
    }
}

fn find_alternative(paths: &AppPaths, roots: &[String], scene: &ScenePlan, history: &HistoryDigest,
    rng: &mut ChaCha8Rng, chosen: &HashSet<String>, slot: &str, original: catalog::CatalogEntry,
    off: &dyn Fn(&catalog::CatalogEntry) -> bool) -> Result<catalog::CatalogEntry> {
    const CAR: &[&str] = &["car", "carro", "windshield"];
    const CANVAS: &[&str] = &["tent", "barraca", "canvas", "tarp", "lona"];
    const GLASS: &[&str] = &["janela", "window", "windows", "glass", "vidro", "raininteriorwindow*"];
    const ROOF: &[&str] = &["telhado", "roof", "rooftop", "concrete", "concreto", "tile", "zinco"];
    let name = util::normalize_text(&original.filename);
    let (query, wanted) = match slot {
        "close_surface" if matches_keywords(&name, CAR) => ("car carro windshield", CAR),
        "close_surface" if matches_keywords(&name, CANVAS) => ("barraca canvas tarp tent lona", CANVAS),
        "close_surface" if matches_keywords(&name, GLASS) => ("janela window glass vidro", GLASS),
        // Outra superfície (telhado, folhas, rua...): vale uma gravação que toque os mesmos assuntos.
        "close_surface" => ("chuva rain", &[][..]),
        _ => ("chuva rain gentle floresta forest ambiente nature", &[][..]),
    };
    let family = |clip: &catalog::CatalogEntry| util::normalize_text(Path::new(clip.filename.trim().trim_start_matches("(USADO)").trim()).file_stem()
        .and_then(|stem| stem.to_str()).unwrap_or(&clip.filename));
    let frequency = |clip: &catalog::CatalogEntry| history.clip_usage.get(&clip.clip_id).copied().unwrap_or(0);
    let mut pool = catalog::search_library(&paths.catalog_db, query, &[], Some(20.0), None, 50)?;
    if slot == "close_surface" && wanted.is_empty() {
        pool.extend(catalog::all_entries(&paths.catalog_db, Some(20.0))?);
        let mut seen = HashSet::new();
        pool.retain(|clip| seen.insert(clip.clip_id.clone()) && super::narrative::names_rain(clip)
            && super::narrative::shares_subjects(&original, clip) && super::narrative::shares_subjects(clip, &original));
    }
    let roof = matches_keywords(&name, ROOF);
    pool.retain(|clip| {
        let file = util::normalize_text(&clip.filename);
        let label = util::normalize_text(&format!("{} {}", clip.category, clip.filename));
        !chosen.contains(&clip.clip_id) && !entry_matches_exclusion(clip, &scene.excluded_elements)
            && (!matches_keywords(&label, super::SIRENS) || matches_keywords(&name, super::SIRENS))
            && (roof || !matches_keywords(&label, ROOF)) && family(clip) != family(&original)
            && if wanted.is_empty() { !matches_keywords(&label, CANVAS) && !matches_keywords(&label, GLASS)
                && !matches_keywords(&label, &["trovao", "thunder", "mar", "ocean", "lareira", "fireplace", "hail", "granizo"])
                && matches_keywords(&label, &["chuva", "rain", "rainfall", "raining", "floresta", "forest"])
            } else { matches_keywords(&file, wanted) && matches_keywords(&file, &["chuva", "garoa", "drizzle", "rain", "rainfall", "raining", "raindrops", "raininteriorwindow*"])
                && !matches_keywords(&file, &["driving", "highway", "bird", "open", "ledge", "sill", "umbrella", "thunder", "storm"]) }
    });
    if slot == "close_surface" { super::narrative::keep_fitting(&mut pool, |clip| !off(clip)); }
    pool.sort_by_key(|clip| frequency(clip));
    let preferred = pool.first().map(frequency);
    let available: Vec<_> = pool.into_iter().take_while(|clip| Some(frequency(clip)) == preferred).take(8).collect();
    if available.is_empty() { return Ok(original); }
    let offset = rng.gen_range(0..available.len());
    for clip in available.iter().cycle().skip(offset).take(available.len()) {
        let record = catalog::get_clip_by_id(&paths.catalog_db, &clip.clip_id)?;
        if crate::security::resolve_vault_file(&record.root_folder, &record.rel_path, roots).is_ok() {
            return Ok(clip.clone());
        }
    }
    Ok(original)
}

pub fn load(bundle: &Path) -> Result<Option<DesignerPlan>> {
    match fs::read(bundle.join(FILE)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).context("Plano do Designer inválido")?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn copy_plan(source: &Path, destination: &Path) -> Result<()> {
    if let Some(plan) = load(source)? {
        plan.save(destination)?;
    }
    Ok(())
}

type Event = ([f64; 2], u32, f64, f64, catalog::CatalogEntry);

pub(super) struct Prepared {
    score: RainScore,
    /// Sequência de atos de uma variação: troca os nomes e os tempos do plano copiado.
    pub(super) acts: Option<Vec<super::variation::Act>>,
    act_names: Vec<String>,
    close: Option<catalog::CatalogEntry>,
    space: Option<catalog::CatalogEntry>,
    distant: Option<catalog::CatalogEntry>,
    events: Vec<Event>,
    narrative: super::narrative::Narrative,
    /// A base é um som obrigatório do usuário: toca sozinha, sem parceiras.
    base_pinned: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role { Close, Space, Distant }

impl Prepared {
    fn times(&self) -> Vec<f64> {
        self.acts.as_ref().map_or_else(|| self.score.keyframe_times().collect(), |acts| acts.iter().map(|act| act.start).collect())
    }
    /// O momento do plano original que toca em `time` (`at` diz de qual ato, nas fronteiras).
    fn origin(&self, time: f64, at: f64) -> f64 {
        self.acts.iter().flatten().find(|act| at >= act.start && at < act.end)
            .map_or(time, |act| act.from[0] + (act.from[1] - act.from[0]) * ((time - act.start) / (act.end - act.start)).clamp(0.0, 1.0))
    }
    pub(super) fn close(&self) -> Option<&catalog::CatalogEntry> { self.close.as_ref() }

    pub(super) fn base_pinned(&self) -> bool { self.base_pinned }

    /// Com poucos áudios escolhidos, a base pode ser a gravação de uma camada: a camada passa a
    /// ser a própria base, para o mesmo som não tocar duas vezes ao mesmo tempo.
    pub(super) fn take_as_base(&mut self, clip: &catalog::CatalogEntry) {
        let same = |other: &catalog::CatalogEntry| other.clip_id == clip.clip_id;
        self.space.take_if(|other| same(other));
        self.distant.take_if(|other| same(other));
        for layer in &mut self.narrative.layers { layer.partners.retain(|other| !same(other)); }
        if self.close.is_none() && self.narrative.layers.iter().any(|layer| same(&layer.clip)) { self.close = Some(clip.clone()); }
    }

    /// Gravações de Espaço, Fundo e eventos do plano.
    pub(super) fn slot_clip_ids(&self) -> impl Iterator<Item = &str> {
        self.space.iter().chain(&self.distant).chain(self.events.iter().map(|event| &event.4)).map(|clip| clip.clip_id.as_str())
    }
    /// A narrativa já descreve a cena (duas camadas contínuas ou mais e eventos próprios):
    /// os microeventos genéricos (respingos, madeira, pássaros, carros) ficam de fora, para
    /// não tocar o que a cena não tem. Sem evento na narrativa, eles continuam.
    pub(super) fn covers_scene(&self) -> bool {
        let beds = self.narrative.layers.iter().filter(|layer| !layer.event).count();
        beds >= 2 && self.narrative.layers.iter().any(|layer| layer.event)
    }

    /// Prioridades cumpridas e as que não puderam ser (para o chat e o relatório).
    pub(super) fn priority_notes(&self) -> Vec<String> { self.narrative.priority_notes.clone() }

    // A mesma gravação pode aparecer em faixas diferentes. Protegemos a faixa fixada
    // pelo usuário e as janelas com origem manual. A base é protegida pelo próprio papel.
    pub(super) fn fixed_tracks(&self) -> Vec<String> {
        self.narrative.layers.iter().enumerate()
            .filter(|(_, layer)| layer.fixed_time())
            .map(|(i, _)| format!("trk_narr_{i}"))
            .collect()
    }

    /// Troca o volume rápido da indexação pelo da análise completa.
    pub(super) fn use_measured_loudness(&mut self, analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>) {
        self.close.iter_mut().chain(&mut self.space).chain(&mut self.distant)
            .chain(self.narrative.layers.iter_mut().flat_map(|layer| std::iter::once(&mut layer.clip).chain(&mut layer.partners)))
            .for_each(|clip| super::use_measured_loudness(clip, analyses));
    }

    /// Gravações que as camadas da narrativa vão usar (para a base não repeti-las).
    pub(super) fn narrative_clip_ids(&self) -> impl Iterator<Item = &str> {
        self.narrative.layers.iter().flat_map(|layer| std::iter::once(&layer.clip).chain(&layer.partners)).map(|clip| clip.clip_id.as_str())
    }

    /// Linhas para o chat: cada camada da narrativa com a gravação escolhida, e as lacunas.
    pub(super) fn narrative_notes(&self) -> Vec<String> {
        let mut notes: Vec<String> = self.narrative.layers.iter().map(|layer| format!("{} → {}{}",
            layer.som, std::iter::once(&layer.clip).chain(&layer.partners).map(|clip| clip.filename.as_str()).collect::<Vec<_>>().join(" + "), if layer.pinned { " (obrigatório)" } else if layer.from_ai { "" } else { " (busca)" })).collect();
        notes.extend(self.narrative.gaps.iter().map(|gap| format!("{gap} → sem gravação adequada no acervo")));
        notes
    }

    /// Confere a timeline final contra o mapa de camadas (`None` sem mapa).
    pub(super) fn audit_map(&self) -> (&super::narrative::Narrative, Option<&str>) { (&self.narrative, self.close.as_ref().map(|clip|clip.clip_id.as_str())) }
    pub(super) fn narrative_check(&self, edl: &edl::Edl) -> Option<super::NarrativeCheck> {
        if self.narrative.layers.is_empty() && self.narrative.gaps.is_empty() {
            return None;
        }
        Some(super::narrative::check(&self.narrative, self.close.as_ref().map(|clip| clip.clip_id.as_str()), edl))
    }

    /// Quantos atos o plano do Designer tem dentro da duração (os intervalos de `apply`).
    pub(super) fn act_count(&self, duration: f64) -> usize {
        self.times().iter().filter(|at| **at < duration).count().max(1)
    }

    pub(super) fn has_tent_surface(&self) -> bool {
        self.close.as_ref().is_some_and(|close| {
            let text = util::normalize_text(&format!("{} {}", close.category, close.filename));
            crate::creative::matches_keywords(&text, &["barraca", "tent", "camp", "lona", "tarp", "umbrella"])
        })
    }

    pub(super) fn allows_automatic_texture(&self, clip: &catalog::CatalogEntry) -> bool {
        let tent = self.has_tent_surface();
        let glass = !tent && self.close.as_ref().is_some_and(|close| {
            let name = util::normalize_text(&format!("{} {}", close.category, close.filename));
            crate::creative::matches_keywords(&name, &["janela", "vidro", "window", "windows", "glass"])
                || name.contains("raininteriorwindow")
        });
        if !tent && !glass { return true; }
        let candidate = util::normalize_text(&format!("{} {}", clip.category, clip.filename));
        let hard_roof = crate::creative::matches_keywords(&candidate, &[
            "telhado", "telha", "roof", "rooftop", "concreto", "concrete", "zinco", "metal", "tile",
        ]);
        let other_surface = if tent {
            crate::creative::matches_keywords(&candidate, &["janela", "vidro", "window", "windows", "glass"])
        } else {
            crate::creative::matches_keywords(&candidate, &["barraca", "tent", "tarp", "lona"])
        };
        !hard_roof && !other_surface
    }

    /// `close_partners`: gravações da mesma perspectiva que dividem os atos com a gravação
    /// próxima quando ela sozinha não alcança a meta de material distinto.
    pub(super) fn apply(
        &self, edl: &mut edl::Edl, analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>, rng: &mut ChaCha8Rng,
        close_partners: &[catalog::CatalogEntry], asked_thunder: bool,
    ) -> Result<()> {
        let duration = edl.total_duration_sec as f64;
        let starts: Vec<_> = self.times().into_iter().filter(|at| *at < duration).collect();
        let ends: Vec<_> = starts.iter().copied().skip(1).chain([duration]).collect();
        let intervals: Vec<_> = starts.iter().copied().zip(ends).collect();
        let automation_times = self.times();
        edl.target_lufs = self.score.target_lufs;
        edl.chapter_markers = starts.iter().enumerate().map(|(index, &time_sec)| edl::ChapterMarker {
            time_sec,
            label: self.acts.as_ref().and_then(|acts| acts.get(index)).map(|act| &act.name).or(self.act_names.get(index)).filter(|name| !name.trim().is_empty()).cloned()
                .unwrap_or_else(|| format!("Ato {}", index + 1)),
            highlight_audition: true,
        }).collect();

        let chosen: HashSet<&str> = [&self.close, &self.space, &self.distant].into_iter()
            .filter_map(|clip| clip.as_ref().map(|clip| clip.clip_id.as_str())).collect();
        let base = edl.tracks.iter_mut().find(|track| track.role == edl::TrackRole::BaseAmbience)
            .context("Composição sem camada base.")?;
        if let Some(clip) = &self.close {
            let chain: Vec<catalog::CatalogEntry> = std::iter::once(clip.clone())
                .chain(close_partners.iter().filter(|partner| partner.clip_id != clip.clip_id).cloned())
                .collect();
            base.segments = self.layers_chain("close", &chain, &intervals, analyses, rng, Role::Close);
            self.configure(base, Role::Close, self.score.hybrid.close, &automation_times);
        } else {
            for segment in &mut base.segments {
                let start = segment.timeline_start_sec;
                let end = segment.timeline_end_sec;
                segment.automation_points = Some(self.gain_curve(Role::Close, start, end));
            }
            self.configure_automation(base, Role::Close, &automation_times);
        }

        edl.tracks.retain_mut(|track| {
            if track.role == edl::TrackRole::BaseAmbience { return true; }
            if (self.space.is_some() && matches!(track.id.as_str(), "trk_wind" | "trk_nature"))
                || (self.distant.is_some() && track.id == "trk_rain_fill")
                || (!self.score.selected_assets.rare_events.is_empty() && track.id == "trk_thunder")
            {
                return false;
            }
            track.segments.retain(|seg| !chosen.contains(seg.source_clip_id.as_str()));
            !track.segments.is_empty()
        });
        for (clip, role, pos, id, name, gain, color) in [
            (&self.space, Role::Space, self.score.hybrid.space, "space", "Espaço do Designer", -13.0, edl::ColorToken::WindTeal),
            (&self.distant, Role::Distant, self.score.hybrid.distant, "distant", "Fundo do Designer", -11.0, edl::ColorToken::NatureSage),
        ] {
            if let Some(clip) = clip {
                let mut track = edl::Track {
                    id: format!("trk_designer_{id}"), name: name.into(), role: edl::TrackRole::SecondaryTexture,
                    color_token: Some(color), gain_db: gain, pan: pos.pan, mute: None, solo: None, meander: None, gain_automation: None,
                    dsp_chain: None, segments: self.layers(id, clip, &intervals, analyses, rng, role),
                };
                self.configure(&mut track, role, pos, &automation_times);
                edl.tracks.push(track);
            }
        }

        for (i, &([start, end], count, lowpass, gain, ref clip)) in self.events.iter().enumerate() {
            let length = clip.duration_sec.min(end - start);
            ensure!(length > 0.001, "O evento do Designer é curto demais para o intervalo escolhido.");
            let span = (end - start - length).max(0.0);
            let safe_count = count.min(((end - start) / length).floor() as u32).min(16);
            let segments = (0..safe_count).map(|n| {
                let at = start + span * (n as f64 + 0.5) / safe_count as f64;
                make_segment(format!("seg_designer_event_{i}_{n}"), clip, [0.0, length],
                    [at, at + length], edl::RemixMode::OneShotEvent, rng.gen(), None)
            }).collect();
            edl.tracks.push(edl::Track {
                id: format!("trk_designer_event_{i}"), name: format!("Evento · {}", clip.filename),
                role: edl::TrackRole::EventDrama, color_token: Some(edl::ColorToken::ThunderAmber),
                gain_db: gain.clamp(-48.0, 6.0), pan: 0.0, mute: None, solo: None, meander: None, gain_automation: None,
                dsp_chain: Some(edl::DspChain { lowpass_hz: Some(lowpass.clamp(100.0, 20000.0)), ..Default::default() }),
                segments,
            });
        }
        self.apply_narrative(edl, analyses, rng, asked_thunder);
        Ok(())
    }

    /// Camadas da narrativa viram faixas. A camada que usa a gravação da base fica
    /// representada pela base; a que usa a gravação do Espaço ou do Fundo substitui essa
    /// faixa (que tocaria a noite toda). Com duas ou mais camadas contínuas, a narrativa
    /// já descreve a cama inteira e as faixas genéricas do modelo saem.
    fn apply_narrative(&self, edl: &mut edl::Edl, analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>, rng: &mut ChaCha8Rng,
        asked_thunder: bool) {
        let close_id = self.close.as_ref().map(|clip| clip.clip_id.as_str());
        // Índices no mapa inteiro: a faixa de cada camada é `trk_narr_{índice}`, e a
        // conferência final acha cada camada por ele.
        let indices: Vec<usize> = self.narrative.layers.iter().enumerate()
            .filter(|(_, layer)| Some(layer.clip.clip_id.as_str()) != close_id).map(|(index, _)| index).collect();
        let layers: Vec<_> = indices.iter().map(|&index| self.narrative.layers[index].clone()).collect();
        if layers.is_empty() {
            return;
        }
        let narrative_ids: HashSet<&str> = layers.iter().map(|layer| layer.clip.clip_id.as_str()).collect();
        let beds = layers.iter().filter(|layer| !layer.event).count();
        edl.tracks.retain(|track| {
            if track.role == edl::TrackRole::BaseAmbience { return true; }
            if let Some(slot) = [("trk_designer_space", &self.space), ("trk_designer_distant", &self.distant)].iter()
                .find(|(id, _)| track.id == *id) {
                // Com a cama descrita pela narrativa, Espaço e Fundo genéricos também saem.
                return beds < 2 && slot.1.as_ref().is_none_or(|clip| !narrative_ids.contains(clip.clip_id.as_str()));
            }
            // Trovão pedido no texto que a narrativa não transformou em evento próprio.
            let thunder = asked_thunder && track.id == "trk_thunder" && !layers.iter().any(|layer| layer.event);
            track.id.starts_with("trk_designer_") || beds < 2 || thunder
                // Um mapa local curto ainda precisa do corpo e do preenchimento da chuva.
                || (self.narrative.base_db.is_some() && beds < 4 && track.id.starts_with("trk_rain_"))
        });
        // No mapa local, ou sem gravação Close, a base tem várias gravações: vale o nível médio que
        // ela entrega, porque a primeira pode ser bem mais baixa que as outras.
        let reference = self.close.as_ref().filter(|_| self.narrative.base_db.is_none()).map(|clip| clip.integrated_lufs)
            .or_else(|| edl.tracks.iter().find(|track| track.role == edl::TrackRole::BaseAmbience)
                .and_then(|track| delivered_level(track, analyses)))
            .filter(|lufs| lufs.is_finite() && *lufs > -70.0 && *lufs < 0.0);
        // Os volumes do mapa são relativos entre si: a cama mais alta da narrativa fica no
        // nível em que a base estava, e as outras camadas (inclusive a própria base, quando
        // ela é uma camada do mapa) ficam abaixo dela pela diferença pedida.
        let top_bed = self.narrative.layers.iter().filter(|layer| !layer.event)
            .map(|layer| layer.volume_db).fold(self.narrative.base_db.unwrap_or(f64::NEG_INFINITY), f64::max);
        let base_layer = self.narrative.layers.iter()
            .find(|layer| Some(layer.clip.clip_id.as_str()) == close_id).map(|layer| layer.volume_db);
        let mut offset = 0.0;
        if let Some(base) = edl.tracks.iter_mut().find(|track| track.role == edl::TrackRole::BaseAmbience) {
            if top_bed.is_finite() {
                offset = base.gain_db - top_bed;
                if let Some(volume) = base_layer {
                    base.gain_db = (base.gain_db - (top_bed - volume)).clamp(-48.0, 6.0);
                }
            }
        }
        // Aproveite as vagas da timeline antes de alternar as texturas.
        // Com áudios escolhidos, sobram três vagas para os que nenhuma camada usou.
        let room = (if catalog::is_limited() { 13usize } else { 16 }).saturating_sub(edl.tracks.len());
        for index in super::narrative::select(&layers, room) {
            if let Some(track) = super::narrative::track(indices[index], &layers[index], reference, offset, analyses, rng) {
                edl.tracks.push(track);
            }
        }
    }

    fn configure(&self, track: &mut edl::Track, role: Role, pos: Position, starts: &[f64]) {
        track.pan = pos.pan;
        let dsp = track.dsp_chain.get_or_insert_with(Default::default);
        dsp.stereo_width = Some(pos.width);
        dsp.stereo_enabled = Some(true);
        self.configure_automation(track, role, starts);
    }

    fn configure_automation(&self, track: &mut edl::Track, role: Role, starts: &[f64]) {
        let dsp = track.dsp_chain.get_or_insert_with(Default::default);
        dsp.distance_automation = Some(starts.iter().map(|&time_sec| {
            let distance = self.score.controls_at(self.origin(time_sec, time_sec)).rainfall.distance;
            let distance = match role {
                Role::Close => distance,
                Role::Space => 0.22 + 0.68 * distance,
                Role::Distant => 0.45 + 0.50 * distance,
            };
            edl::DistancePoint { time_sec, distance }
        }).collect());
        dsp.distance_offset = None;
        dsp.spatial_enabled = Some(true);
        dsp.eq_enabled = Some(true);
        dsp.tone_automation = Some(starts.iter().map(|&time_sec| {
            let tone = self.score.controls_at(self.origin(time_sec, time_sec)).spectral;
            let tone = if role == Role::Distant { self.score.hybrid.distant_spectral.unwrap_or(tone) } else { tone };
            edl::TonePoint { time_sec, bands: [tone.mass, tone.strength, tone.presence] }
        }).collect());
    }

    fn gain_curve(&self, role: Role, start: f64, end: f64) -> Vec<edl::AutomationPoint> {
        let middle = (start + end) / 2.0;
        std::iter::once(start).chain(self.times().into_iter().filter(|time| *time > start && *time < end))
            .chain(std::iter::once(end)).map(|time_sec| {
                let value = self.score.controls_at(self.origin(time_sec, middle));
                let rainfall = value.rainfall;
                let env = value.environment;
                let common = 8.0 * (rainfall.intensity - 0.5) + 5.0 * (rainfall.density - 0.5);
                let role_gain = match role {
                    Role::Close => 5.0 * (env.drops - 0.5) - 3.0 * (rainfall.wetness - 0.5),
                    Role::Space => 6.0 * env.blend + 5.0 * (rainfall.wetness - 0.5),
                    Role::Distant => -6.0 * env.blend + 2.0 * (rainfall.wetness - 0.5),
                };
                edl::AutomationPoint { time_sec, gain_db: common + role_gain, linear: None }
            }).collect()
    }

    /// Como `layers`, mas reparte os atos em blocos contíguos entre várias gravações. Cada
    /// gravação divide o próprio comprimento só entre os atos que ocupa, e as parceiras
    /// entram no nível da primeira.
    fn layers_chain(&self, id: &str, clips: &[catalog::CatalogEntry], intervals: &[(f64, f64)],
        analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>, rng: &mut ChaCha8Rng, role: Role) -> Vec<edl::Segment> {
        if clips.len() <= 1 {
            return clips.first().map(|clip| self.layers(id, clip, intervals, analyses, rng, role)).unwrap_or_default();
        }
        let count = intervals.len().max(1);
        let assign = super::act_owners(clips, count);
        let reference = Some(clips[0].integrated_lufs);
        let targets = self.act_targets(role, intervals);
        let mut taken: HashMap<String, Vec<[f64; 2]>> = HashMap::new();
        intervals.iter().enumerate().map(|(index, &(start, end))| {
            let clip_idx = assign[index].min(clips.len() - 1);
            let clip = &clips[clip_idx];
            let local_acts = assign.iter().filter(|&&idx| idx == clip_idx).count();
            let local_act = assign[..index].iter().filter(|&&idx| idx == clip_idx).count();
            let target = targets[index];
            let (source, mode, pieces, home) = continuous_source(clip, analyses.get(&clip.clip_id), local_act, local_acts,
                target, taken.entry(clip.clip_id.clone()).or_default(), rng);
            let mut curve = self.gain_curve(role, start, end);
            if clip_idx > 0 {
                curve = super::match_clip_loudness(curve, clip, reference);
            }
            let mut segment = make_segment(format!("seg_designer_{id}_{index}"), clip, source, [start, end],
                mode, rng.gen(), Some(curve));
            segment.sub_slice_range_sec = pieces;
            segment.home_window_sec = home;
            segment.stereo_width = home.map(|_| target.stereo_width());
            segment
        }).collect()
    }

    /// Etapa 3: o que cada intervalo pede da camada (energia pela curva de ganho do mapa,
    /// brilho pelo papel: perto mais brilhante, distante mais abafado).
    fn act_targets(&self, role: Role, intervals: &[(f64, f64)]) -> Vec<super::ActTarget> {
        let levels: Vec<f64> = intervals.iter().map(|&(start, end)| {
            let curve = self.gain_curve(role, start, end);
            curve.iter().map(|p| p.gain_db).sum::<f64>() / curve.len().max(1) as f64
        }).collect();
        let bright = match role { Role::Close => Some(0.8), Role::Distant => Some(0.2), Role::Space => None };
        super::act_energies(&levels).into_iter().map(|energy| super::ActTarget { energy, bright }).collect()
    }

    fn layers(&self, id: &str, clip: &catalog::CatalogEntry, intervals: &[(f64, f64)],
        analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>, rng: &mut ChaCha8Rng, role: Role) -> Vec<edl::Segment> {
        let targets = self.act_targets(role, intervals);
        let mut taken = Vec::new();
        intervals.iter().enumerate().map(|(index, &(start, end))| {
            let target = targets[index];
            let (source, mode, pieces, home) = continuous_source(clip, analyses.get(&clip.clip_id), index, intervals.len(),
                target, &mut taken, rng);
            let mut segment = make_segment(format!("seg_designer_{id}_{index}"), clip, source, [start, end],
                mode, rng.gen(), Some(self.gain_curve(role, start, end)));
            segment.sub_slice_range_sec = pieces;
            segment.home_window_sec = home;
            segment.stereo_width = home.map(|_| target.stereo_width());
            segment
        }).collect()
    }
}

/// Nível médio de uma faixa antes do ganho dela: gravação + automação, ponderado pelo tempo.
pub(super) fn delivered_level(track: &edl::Track, analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>) -> Option<f64> {
    const POINTS: usize = 8;
    let (power, time) = track.segments.iter().filter_map(|segment| Some((segment, analyses.get(&segment.source_clip_id)?.integrated_lufs)))
        .filter(|(_, lufs)| lufs.is_finite() && *lufs > -70.0)
        .fold((0.0, 0.0), |(power, time), (segment, lufs)| {
            let length = segment.timeline_end_sec - segment.timeline_start_sec;
            let mean = (0..POINTS).map(|n| {
                let at = segment.timeline_start_sec + length * (n as f64 + 0.5) / POINTS as f64;
                10f64.powf((lufs + crate::remix::evaluate_automation_db(segment.automation_points.as_ref(), at)) / 10.0)
            }).sum::<f64>() / POINTS as f64;
            (power + mean * length, time + length)
        });
    (time > 0.0).then(|| 10.0 * (power / time).log10())
}

fn make_segment(id: String, clip: &catalog::CatalogEntry, [source_start_sec, source_end_sec]: [f64; 2],
    [timeline_start_sec, timeline_end_sec]: [f64; 2], remix_mode: edl::RemixMode, seed: u64,
    automation_points: Option<Vec<edl::AutomationPoint>>) -> edl::Segment {
    // Num evento o fade curto preserva o ataque do trovão ou da gota.
    let crossfade_ms = if remix_mode == edl::RemixMode::OneShotEvent { 400 } else { 4000 };
    edl::Segment {
        edit: None, home_window_sec: None, stereo_width: None,
        segment_id: id, source_clip_id: clip.clip_id.clone(), source_start_sec, source_end_sec,
        timeline_start_sec, timeline_end_sec, remix_mode, playback_trim: None, sub_slice_range_sec: None,
        crossfade_ms, transition_in_crossfade_ms: Some(900_000),
        crossfade_curve: Some(edl::CrossfadeCurve::EqualPower), zero_crossing_snap_ms: Some(12),
        segment_seed: Some(seed), slack_variation_pct: None, micro_pitch_cents_range: None,
        micro_gain_db_range: None, perlin_intensity_mod: None, automation_points,
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    #[test]
    fn designer_plan_reads_the_interface_priorities() {
        // O mesmo formato que a interface manda em designerPlan.
        let plan: DesignerPlan = serde_json::from_value(serde_json::json!({
            "scene": {}, "act_names": [], "locked_paths": [], "layer_map": { "camadas": [] },
            "priorities": { "folders": ["chuva com agua"], "pinned": [
                { "file": "chuva com agua/229769248-rain-drops-mud-wet-puddle-11.wav", "role": "cama" },
                { "file": "janela/089689538-rain-falling-window.wav", "role": "base" },
                { "file": "vento/194740536-soft-wind-ambience.wav", "role": "auto" },
                { "file": "trovao/thunder.wav", "role": "evento" } ] },
        })).unwrap();
        let roles: Vec<_> = plan.priorities.pinned.iter().map(|pin| pin.role).collect();
        assert_eq!(roles, [PinRole::Cama, PinRole::Base, PinRole::Auto, PinRole::Evento]);
        assert!(plan.priorities.prefers("Chuva com Água"));
        // Sem prioridades: o campo nem aparece no plano salvo.
        let empty: DesignerPlan = serde_json::from_value(serde_json::json!({ "scene": {}, "act_names": [], "locked_paths": [] })).unwrap();
        assert!(empty.priorities.is_empty());
        assert!(!serde_json::to_string(&empty).unwrap().contains("priorities"));
        // Papel desconhecido é recusado em vez de virar outra coisa.
        assert!(serde_json::from_value::<DesignerPlan>(serde_json::json!({ "scene": {}, "act_names": [], "locked_paths": [],
            "priorities": { "folders": [], "pinned": [{ "file": "a.wav", "role": "fundo" }] } })).is_err());
    }

    #[test]
    fn designer_catalog_filters_excluded_presets_without_hiding_compatible_recordings() {
        let db = std::env::temp_dir().join(format!("pluvora_designer_eligible_{}.sqlite", std::process::id()));
        let root = "qa-vault".to_string();
        let conn = catalog::init_db(&db).unwrap();
        for (id, path, name, category) in [
            ("clip_1111111111111111", r"floresta\043037774-heavy-rain-forest.wav", "043037774-heavy-rain-forest.wav", "floresta"),
            ("clip_2222222222222222", r"vento\194740536-soft-wind.wav", "194740536-soft-wind.wav", "vento"),
            ("clip_3333333333333333", r"janela\light-rain-on-window.wav", "light-rain-on-window.wav", "janela"),
            ("clip_5555555555555555", r"janela\rain-car-window.wav", "rain-car-window.wav", "janela"),
            ("clip_4444444444444444", r"barraca\gentle-rain-on-tent.wav", "gentle-rain-on-tent.wav", "barraca"),
        ] {
            conn.execute(
                "INSERT INTO vfx_files (clip_id, blake3_hash, root_folder, rel_path, filename, category,
                 duration_sec, sample_rate, channels, file_size, integrated_lufs, true_peak_dbtp,
                 noise_floor_dbfs, spectral_centroid_hz, transient_density, loop_suitability, tags_norm, indexed_at)
                 VALUES (?1, ?1, ?2, ?3, ?4, ?5, 60, 48000, 2, 320, -18, -3, -55, 1200, 1, .8, ?6, '2026-01-01T00:00:00Z')",
                params![id, root, path, name, category, if name == "light-rain-on-window.wav" { "rainstorm ventania vento" } else { "" }],
            ).unwrap();
        }
        drop(conn);
        let roots = [root];
        let eligible = eligible_recordings(&db, &roots, "Chuva leve", "Sem chuva forte. Sem vento. Sem carros.", "piloto.png").unwrap();
        assert_eq!(eligible, ["barraca/gentle-rain-on-tent.wav", "janela/light-rain-on-window.wav"]);
        let _ = fs::remove_file(db);
    }
}
