use anyhow::{ensure, Context, Result};
use audion_engine::{catalog, paths::AppPaths, project, render};
use serde_json::json;
use std::path::{Path, PathBuf};

fn main() -> Result<()> {
    let root = PathBuf::from(std::env::args().nth(1).context("Informe a pasta isolada do piloto")?);
    let roots = vec![root.join("acervo").to_string_lossy().into_owned()];
    let paths = AppPaths::resolve(Some(root.join("Dados-v6")))?;
    let scan = catalog::scan_vault(&paths.catalog_db, &roots, |_| {})?;
    ensure!(scan.indexed == 6, "A cópia de teste deve conter seis gravações: {:?}", scan);
    let space = "vento/194740536-soft-wind-ambience.wav";
    let distant = "natureza/114835090-forest-tennessee-rain-light-cr.wav";
    let thunder = "trovoadas/090080245-thunder-distant-no-rain-3.wav";
    for (label, close, use_thunder) in [
        ("01-janela", "janela/088443557-rain-window.wav", false),
        ("02-telhado", "telhado/307601152-rain-roof-loop-01.wav", true),
        ("03-barraca", "barraca/312592417-gentle-rain-jungle-camp-peacef.wav", false),
    ] {
        let notes = if use_thunder { "Chuva no telhado com trovão distante." } else { "Chuva suave, sem trovões." };
        let info = project::create_project(&paths, label, Some(notes), Some("relaxar"), None, None, 120, None)?;
        let bundle = Path::new(&info.bundle_path);
        let keys = [(0, 0.2, 0.58, 0.52), (42, 0.76, 0.28, 0.80), (89, 0.28, 0.70, 0.30)];
        let timeline: Vec<_> = keys.into_iter().map(|(time, intensity, distance, color)| json!({
            "time_sec":time, "rainfall":{"density":intensity * 0.8,"intensity":intensity,"wetness":color,"distance":distance},
            "spectral":{"mass":[0.5,color],"strength":[0.5,0.65],"presence":[0.5,color]},
            "environment":{"blend":distance - 0.5,"drops":intensity}
        })).collect();
        let events = if use_thunder { vec![json!({"file":thunder,"window_seconds":[61,78],"max_occurrences":1,"lowpass_hz":450,"gain_db":-18})] } else { vec![] };
        project::designer::DesignerPlan {
            scene: json!({"project_title":label,"duration_seconds":120,"engine":"hybrid","target_lufs":-18,
                "selected_assets":{"close_surface":{"file":close,"mode":"hybrid_ir_plus_granular","granular_mix":0.3},
                "space_acoustics":{"ambient_stem":space},"distant_bed":{"spectral_dna_source":distant},"rare_events":events},
                "automation_keyframes":timeline}),
            act_names: vec!["Calma".into(),"Acúmulo".into(),"Afastamento".into()],
            locked_paths: vec!["assets.close.file".into()],
            layer_map: None, priorities: Default::default(),
        }.save(bundle)?;
        let composed = project::run_team(&paths, &roots, bundle, || {})?;
        let edl = composed.edl.context("Timeline ausente")?;
        ensure!(edl.chapter_markers.iter().map(|m| m.time_sec).eq([0.0,42.0,89.0]), "Atos divergentes");
        for (track, path) in [("trk_rain_base", close), ("trk_designer_space", space), ("trk_designer_distant", distant)] {
            let source = catalog::find_by_relative_path(&paths.catalog_db, &roots, path)?;
            let track = edl.tracks.iter().find(|item| item.id == track).context("Faixa do Designer ausente")?;
            ensure!(track.segments.len() == 3 && track.segments.iter().all(|seg| seg.source_clip_id == source.clip_id), "Fonte substituída");
            ensure!(track.segments[1].timeline_start_sec == 42.0 && track.segments[1].automation_points.as_ref().is_some_and(|p| (p[0].gain_db - p[1].gain_db).abs() > 0.1), "Ganho ausente");
            let dsp = track.dsp_chain.as_ref().context("DSP ausente")?;
            ensure!(dsp.distance_automation.as_ref().is_some_and(|p| p.len() == 3 && p[0].distance > p[1].distance), "Distância ausente");
            ensure!(dsp.tone_automation.as_ref().is_some_and(|p| p.len() == 3 && p[0].bands != p[1].bands), "Timbre ausente");
        }
        if use_thunder {
            let id = catalog::find_by_relative_path(&paths.catalog_db, &roots, thunder)?.clip_id;
            let event = edl.tracks.iter().find(|t| t.id == "trk_designer_event_0").context("Evento ausente")?;
            ensure!(event.dsp_chain.as_ref().and_then(|dsp| dsp.lowpass_hz) == Some(450.0), "Filtro do evento ignorado");
            ensure!(event.segments.len() == 1 && event.segments[0].source_clip_id == id, "Evento substituído");
            ensure!(event.segments[0].timeline_start_sec >= 61.0 && event.segments[0].timeline_end_sec <= 78.0, "Evento fora da janela");
        } else {
            ensure!(!edl.tracks.iter().any(|t| t.id == "trk_thunder" || t.id.starts_with("trk_designer_event")), "Trovão inesperado");
        }
        if label == "03-barraca" {
            for segment in edl.tracks.iter().flat_map(|track| &track.segments) {
                let source = catalog::get_clip_by_id(&paths.catalog_db, &segment.source_clip_id)?;
                ensure!(source.entry.category != "telhado", "A criação da barraca adicionou uma gravação de telhado.");
            }
        }
        let preview = root.join(format!("{label}.wav"));
        let status = render::render_preview_wav(&edl, &paths.catalog_db, &roots, &preview, if use_thunder { 60.0 } else { 39.0 }, 15.0)?;
        ensure!(status.integrated_lufs.is_finite() && status.true_peak_dbtp.is_finite(), "Prévia inválida");
        let opts = render::ExportOptions { wav: true, mp3: false, m4a: false, bit_depth: 24,
            sample_rate: 48000, output_dir: None, loop_tail_seconds: None };
        let export = render::export_project(&edl, label, label, None, &paths.catalog_db, &roots,
            &paths.default_exports_dir, &opts, &std::sync::atomic::AtomicBool::new(false), |_| {})?;
        ensure!(export.files.iter().any(|f| f.format == "wav" && f.size_bytes > 1_000_000), "Exportação WAV ausente");
        println!("{label}: fontes, atos, automação, prévia e WAV inteiro conferidos | prévia {:.1} LUFS | {:.1} dBTP", status.integrated_lufs, status.true_peak_dbtp);
    }
    Ok(())
}

