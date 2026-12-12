use super::*;
use anyhow::{ensure, Context, Result};

#[test]
#[ignore = "usa os provedores externos configurados e a cópia local do acervo"]
fn designer_external_pilot() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let find = |role: &str| -> Result<&AiModel> {
        let id = settings.ai_models.as_ref().and_then(|map| map.get(role)).context("Modelo da instalação não copiado.")?;
        models.iter().find(|model| &model.id == id)
            .with_context(|| format!("Modelo configurado para {role} indisponível: {id}"))
    };
    let visual = find("descritor_imagem")?;
    let director = find("diretor")?;
    ensure!(visual.vision && ai::runtime_available(visual), "O descritor externo {} não está disponível.", visual.id);
    ensure!(director.runtime != "mcp_host" && ai::runtime_available(director), "O diretor {} precisa de seu host externo.", director.id);

    let image = qa.join("barraca-piloto.png");
    let image_brief = ai::describe_image(visual, &image, "", "Lona por cima do ouvinte. Sem trovões e sem chuva forte.")
        .map_err(anyhow::Error::msg)?;
    let title = image_brief.title.as_deref().context("O descritor não retornou um título.")?;
    ensure!(image_brief.description.trim().len() > 60, "Descrição externa vazia.");
    println!("DESIGNER {} | Título: {title}", visual.id);
    println!("Descrição: {}", image_brief.description);

    let description = format!("{}\nPedidos extras: chuva natural na lona da barraca; sem trovões e sem chuva forte.", image_brief.description);
    let info = project::create_project(&paths, title, Some(&description), Some("relaxar"), None,
        Some(image.to_str().context("Caminho de imagem inválido.")?), 120, None)?;
    let bundle = Path::new(&info.bundle_path);
    let mut plan = project::designer::load(&qa.join("plano-barraca")).context("Não foi possível abrir o plano piloto.")?
        .context("Plano ausente.")?;
    plan.scene["project_title"] = json!(title);
    plan.validate(info.duration_sec)?;
    plan.save(bundle)?;
    ai_direct(&paths, bundle, director).map_err(anyhow::Error::msg)?;
    let direction = std::fs::read_to_string(bundle.join(audion_engine::creative::AI_BRIEF_FILE))?;
    let direction = audion_engine::creative::parse_brief_override(&direction)?;
    ensure!(direction.autor == director.label && !direction.notas.trim().is_empty(), "Direção externa não gravada.");
    println!("CÉREBRO {} | {}", director.id, direction.notas);
    let roots = &settings.vault_roots;
    let state = project::run_team(&paths, roots, bundle, || {})?;
    ensure!(state.info.scene_plan.as_ref().is_some_and(|plan| plan.environment_mode == "sheltered"),
        "A barraca foi classificada como ambiente aberto.");
    let edl = state.edl.context("Timeline não foi gerada.")?;
    ensure!(edl.chapter_markers.iter().map(|m| m.time_sec).eq([0.0, 42.0, 89.0]), "Atos trocados.");
    let expected = [
        ("trk_rain_base", &plan.scene["selected_assets"]["close_surface"]["file"]),
        ("trk_designer_space", &plan.scene["selected_assets"]["space_acoustics"]["ambient_stem"]),
        ("trk_designer_distant", &plan.scene["selected_assets"]["distant_bed"]["spectral_dna_source"]),
    ];
    for (id, file) in expected {
        let clip = catalog::find_by_relative_path(&paths.catalog_db, roots, file.as_str().context("Fonte ausente.")?)?;
        let track = edl.tracks.iter().find(|t| t.id == id).context("Faixa não foi criada.")?;
        ensure!(track.segments.len() == 3 && track.segments.iter().all(|s| s.source_clip_id == clip.clip_id && s.automation_points.is_some()),
            "Fontes ou ganho divergentes na faixa {id}.");
        ensure!(track.dsp_chain.as_ref().is_some_and(|dsp| {
            dsp.distance_automation.as_ref().is_some_and(|points| points.len() == 3)
                && dsp.tone_automation.as_ref().is_some_and(|points| points.len() == 3)
        }), "Curvas incompletas em {id}.");
    }
    for track in &edl.tracks {
        for clip in &track.segments {
            let file = catalog::get_clip_by_id(&paths.catalog_db, &clip.source_clip_id)?;
            ensure!(!matches!(file.entry.category.as_str(), "telhado" | "trovoadas"), "Fonte conflitante: {}", file.rel_path);
            println!("FAIXA {} | {}", track.name, file.entry.filename);
        }
    }
    let preview = qa.join("barraca-ia-externa.wav");
    let result = render::render_preview_wav(&edl, &paths.catalog_db, roots, &preview, 39.0, 15.0)?;
    ensure!(result.integrated_lufs.is_finite() && result.true_peak_dbtp.is_finite(), "Prévia inválida.");
    println!("PRÉVIA | {} | {:.1} LUFS | {:.1} dBTP", preview.display(), result.integrated_lufs, result.true_peak_dbtp);
    Ok(())
}



#[test]
#[ignore = "usa o modelo visual externo e o catálogo inteiro da cópia local do acervo"]
fn visual_brain_reads_the_whole_catalogue() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    ensure!(visual.vision && ai::runtime_available(visual), "Descritor indisponível: {id}.");
    let mut recordings: Vec<String> = catalog::all_entries(&paths.catalog_db, None)?.iter()
        .filter_map(|entry| catalog::get_clip_by_id(&paths.catalog_db, &entry.clip_id).ok())
        .map(|record| record.rel_path.replace('\\', "/"))
        .collect();
    recordings.sort();
    recordings.dedup();
    let total = recordings.len();
    let request = serde_json::from_value(json!({ "durationSec": 36000, "previousTitle": "", "recordings": recordings }))?;
    let started = std::time::Instant::now();
    let brief = visual_narrative::describe(visual, &qa.join("barraca-piloto.png"), "Sem trovões.", request)
        .map_err(anyhow::Error::msg)?;
    println!("{total} gravações no catálogo | {} | {:.0} s | {}", id, started.elapsed().as_secs_f64(),
        brief.title.as_deref().unwrap_or_default());
    let map = brief.layer_map.context("Sem mapa de camadas.")?;
    for layer in map["camadas"].as_array().context("Mapa sem camadas.")? {
        println!("  {:<8} {} -> {}", layer["tipo"].as_str().unwrap_or_default(), layer["som"].as_str().unwrap_or_default(),
            layer["arquivo"].as_str().unwrap_or("(busca pelo som)"));
    }
    Ok(())
}

#[test]
#[ignore = "usa o modelo visual externo duas vezes e o histórico da cópia local do acervo"]
fn visual_brain_rotates_recent_sounds() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    ensure!(visual.vision && ai::runtime_available(visual), "Descritor indisponível: {id}.");
    let mut recordings: Vec<String> = catalog::all_entries(&paths.catalog_db, None)?.iter()
        .filter_map(|entry| catalog::get_clip_by_id(&paths.catalog_db, &entry.clip_id).ok())
        .map(|record| record.rel_path.replace('\\', "/"))
        .collect();
    recordings.sort();
    recordings.dedup();
    let recent = visual_narrative::recent_sounds(&paths.catalog_db);
    let marked = recordings.iter().filter(|file| recent.contains_key(&audion_engine::util::sound_key(file))).count();
    println!("{} de {} gravações marcadas como usadas nos últimos vídeos", marked, recordings.len());
    for with_markers in [false, true] {
        let request: visual_narrative::VisualRequest = serde_json::from_value(json!({ "durationSec": 36000, "previousTitle": "", "recordings": recordings }))?;
        let request = if with_markers { request.with_recent_files(recent.clone()) } else { request };
        let brief = visual_narrative::describe(visual, &qa.join("janela-piloto.png"), "", request).map_err(anyhow::Error::msg)?;
        let map = brief.layer_map.context("Sem mapa de camadas.")?;
        let picks: Vec<String> = map["camadas"].as_array().context("Mapa sem camadas.")?.iter()
            .filter_map(|layer| layer["arquivo"].as_str().map(str::to_owned)).collect();
        let repeated: Vec<&String> = picks.iter().filter(|file| recent.contains_key(&audion_engine::util::sound_key(file))).collect();
        println!("{} marcas: {} de {} escolhas já usadas nos últimos vídeos: {:?}",
            if with_markers { "COM" } else { "SEM" }, repeated.len(), picks.len(), repeated);
    }
    Ok(())
}

#[test]
#[ignore = "usa o modelo visual externo e o catálogo inteiro da cópia local do acervo"]
fn visual_brain_honors_priorities() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    ensure!(visual.vision && ai::runtime_available(visual), "Descritor indisponível: {id}.");
    let mut recordings: Vec<String> = catalog::all_entries(&paths.catalog_db, None)?.iter()
        .filter_map(|entry| catalog::get_clip_by_id(&paths.catalog_db, &entry.clip_id).ok())
        .map(|record| record.rel_path.replace('\\', "/"))
        .collect();
    recordings.sort();
    recordings.dedup();
    let pins = ["chuva com agua/229769248-rain-drops-mud-wet-puddle-11.wav", "vento/194740536-soft-wind-ambience.wav"];
    // Os obrigatórios fora da lista mandada: o app precisa recolocá-los no catálogo.
    recordings.retain(|file| !pins.contains(&file.as_str()));
    let request = serde_json::from_value(json!({ "durationSec": 36000, "previousTitle": "", "recordings": recordings,
        "priorities": { "folders": ["barraca"], "pinned": [{ "file": pins[0], "role": "cama" }, { "file": pins[1], "role": "auto" }] } }))?;
    let started = std::time::Instant::now();
    let brief = visual_narrative::describe(visual, &qa.join("barraca-piloto.png"), "Sem trovões.", request)
        .map_err(anyhow::Error::msg)?;
    println!("{id} | {:.0} s | {}", started.elapsed().as_secs_f64(), brief.title.as_deref().unwrap_or_default());
    let map = brief.layer_map.context("Sem mapa de camadas.")?;
    let layers = map["camadas"].as_array().context("Mapa sem camadas.")?;
    for layer in layers {
        println!("  {:<8} {} -> {}", layer["tipo"].as_str().unwrap_or_default(), layer["som"].as_str().unwrap_or_default(),
            layer["arquivo"].as_str().unwrap_or("(busca pelo som)"));
    }
    for pin in pins {
        ensure!(layers.iter().any(|layer| layer["arquivo"].as_str() == Some(pin)), "A IA não usou o som obrigatório {pin}.");
    }
    Ok(())
}

#[test]
#[ignore = "usa o modelo visual externo já configurado e duas imagens sintéticas"]
fn visual_brain_two_images() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    ensure!(visual.vision && ai::runtime_available(visual), "Descritor indisponível: {id}.");
    let recordings = [
        "barraca/312592417-gentle-rain-jungle-camp-peacef.wav",
        "janela/088443557-rain-window.wav",
        "natureza/114835090-forest-tennessee-rain-light-cr.wav",
        "vento/194740536-soft-wind-ambience.wav",
    ];
    let mut previous_title = String::new();
    for (file, anchors) in [
        ("barraca-piloto.png", ["barraca", "lona"]),
        ("janela-piloto.png", ["janela", "vidro"]),
    ] {
        let request = serde_json::from_value(json!({
            "durationSec": 3600, "previousTitle": previous_title, "recordings": recordings
        }))?;
        let brief = visual_narrative::describe(visual, &qa.join(file), "Sem trovões.", request)
            .map_err(anyhow::Error::msg)?;
        let title = brief.title.context("Título ausente.")?;
        ensure!(title.chars().count() <= 100 && title != previous_title, "Título repetido ou acima de 100 caracteres.");
        let text = audion_engine::util::normalize_text(&format!("{title} {}", brief.description));
        ensure!(anchors.iter().any(|anchor| text.contains(anchor)), "Cena esperada não apareceu: {title}");
        ensure!(brief.act_starts.len() >= 2 && brief.layer_map.is_some(), "A resposta não contém atos e mapa.");
        println!("{file} | {id} | {} caracteres | {title}\n{}", title.chars().count(), brief.description.lines().nth(1).unwrap_or_default());
        previous_title = title;
    }
    Ok(())
}

#[test]
#[ignore = "usa o modelo visual externo nas imagens de PLUVORA_IMAGENS (separadas por |)"]
fn visual_brain_scene_coherence() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let images = std::env::var("PLUVORA_IMAGENS").context("Imagens não informadas.")?;
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    ensure!(visual.vision && ai::runtime_available(visual), "Descritor indisponível: {id}.");
    let mut recordings: Vec<String> = catalog::all_entries(&paths.catalog_db, None)?.iter()
        .filter_map(|entry| catalog::get_clip_by_id(&paths.catalog_db, &entry.clip_id).ok())
        .map(|record| record.rel_path.replace('\\', "/"))
        .collect();
    recordings.sort();
    recordings.dedup();
    let durations = visual_narrative::sound_durations(&paths.catalog_db);
    let recent = visual_narrative::recent_sounds(&paths.catalog_db);
    for image in images.split('|') {
        let request: visual_narrative::VisualRequest = serde_json::from_value(json!({ "durationSec": 36000, "previousTitle": "", "recordings": recordings }))?;
        let request = request.with_recent_files(recent.clone()).with_durations(durations.clone());
        let brief = match visual_narrative::describe(visual, std::path::Path::new(image), "", request) {
            Ok(brief) => brief,
            Err(error) => { println!("
=== {image} | ERRO: {error}"); continue; }
        };
        let map = brief.layer_map.context("Sem mapa de camadas.")?;
        println!("\n=== {} | {}", image, brief.title.as_deref().unwrap_or_default());
        println!("ouvinte: {}", map["posicao_ouvinte"].as_str().unwrap_or_default());
        for layer in map["camadas"].as_array().context("Mapa sem camadas.")? {
            let file = layer["arquivo"].as_str();
            let seconds = file.and_then(|file| durations.get(&audion_engine::util::sound_key(file))).copied().unwrap_or(0.0);
            println!("  {:<8} {} -> {} ({:.0}s)", layer["tipo"].as_str().unwrap_or_default(), layer["som"].as_str().unwrap_or_default(),
                file.unwrap_or("(lacuna/busca)"), seconds);
        }
    }
    Ok(())
}

#[test]
#[ignore = "usa o modelo visual externo nas imagens de PLUVORA_IMAGENS (separadas por |)"]
fn visual_quick_preview_timing() -> Result<()> {
    let qa = PathBuf::from(std::env::var_os("PLUVORA_EXTERNAL_QA").context("Pasta piloto não informada.")?);
    let images = std::env::var("PLUVORA_IMAGENS").context("Imagens não informadas.")?;
    let paths = AppPaths::resolve(Some(qa.join("Dados-v1")))?;
    let settings = Settings::load(&paths);
    let models = ai_models::load_models(&paths.data_dir);
    let id = ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &models);
    let visual = models.iter().find(|model| model.id == id).context("Descritor não configurado.")?;
    for image in images.split('|') {
        let started = std::time::Instant::now();
        let quick = visual_narrative::describe_quick(visual, std::path::Path::new(image), "", "").map_err(anyhow::Error::msg)?;
        println!("{:.0} s | {} ({} caracteres)\n   {}", started.elapsed().as_secs_f64(), quick.title, quick.title.chars().count(), quick.text);
    }
    Ok(())
}
