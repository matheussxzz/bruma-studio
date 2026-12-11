//! A/B da etapa 3 (trecho por ato): recompõe o projeto com o motor atual e grava 3 trechos
//! de atos diferentes, para comparar "antes" e "depois" na mesma seed.
//! Rode sempre numa CÓPIA da pasta Dados-v6.
//! cargo run --release -p audion-engine --example act_ab -- <Dados cópia> <raiz do acervo> <bundle> <saída> <rótulo>
use anyhow::{Context, Result};
use audion_engine::{paths::AppPaths, project, render};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let paths = AppPaths::resolve(Some(PathBuf::from(args.next().context("Dados")?)))?;
    let roots = vec![args.next().context("raiz do acervo")?];
    let bundle = PathBuf::from(args.next().context("bundle")?);
    let out = PathBuf::from(args.next().context("saída")?);
    let label = args.next().context("rótulo")?;
    std::fs::create_dir_all(&out)?;
    let edl = project::run_team(&paths, &roots, &bundle, || {})?.edl.context("Timeline ausente")?;
    let name = bundle.file_stem().unwrap().to_string_lossy().chars().take(24).collect::<String>();
    let total = edl.total_duration_sec as f64;
    for track in &edl.tracks {
        println!("{name} {label} · {}", track.name);
        for s in &track.segments {
            println!("   {:>7.0}–{:<7.0} s  fonte {:.0}–{:.0}  {:?}  pedaços {:?}  casa {:?}  estéreo {:?}",
                s.timeline_start_sec, s.timeline_end_sec, s.source_start_sec, s.source_end_sec,
                s.remix_mode, s.sub_slice_range_sec, s.home_window_sec, s.stereo_width);
        }
    }
    // "antes" = a MESMA composição sem o que a etapa 3 acrescentou (trecho casa, estéreo e
    // tamanho de pedaço por ato): assim o A/B mede só a mudança, com as mesmas gravações.
    let mut before = edl.clone();
    for s in before.tracks.iter_mut().flat_map(|t| t.segments.iter_mut()) {
        if s.home_window_sec.take().is_some() {
            s.sub_slice_range_sec = None;
        }
        s.stereo_width = None;
    }
    std::fs::write(out.join(format!("{name}.edl.json")), serde_json::to_string_pretty(&edl)?)?;
    // Três atos: começo (5%), meio (45%) e fim (90%), 60 s cada.
    for (label, edl) in [("antes", &before), (label.as_str(), &edl)] {
        for (tag, at) in [("1-inicio", 0.05), ("2-meio", 0.45), ("3-fim", 0.90)] {
            let wav = out.join(format!("{name}-{tag}-{label}.wav"));
            let status = render::render_preview_wav(edl, &paths.catalog_db, &roots, &wav, total * at, 60.0)?;
            println!("   {label} {tag}: {:.1} LUFS -> {}", status.integrated_lufs, wav.display());
        }
        // Só a camada base, começo e fim: é onde se ouve o caráter próprio de cada ato.
        let mut solo = edl.clone();
        solo.tracks.retain(|t| t.role == audion_engine::edl::TrackRole::BaseAmbience);
        for (tag, at) in [("base-solo-1-inicio", 0.05), ("base-solo-3-fim", 0.90)] {
            let wav = out.join(format!("{name}-{tag}-{label}.wav"));
            render::render_preview_wav(&solo, &paths.catalog_db, &roots, &wav, total * at, 45.0)?;
        }
        // Tempo de render de 10 min, para conferir o orçamento da exportação de 10 h.
        let clock = std::time::Instant::now();
        let wav = std::env::temp_dir().join("act_ab_tempo.wav");
        render::render_preview_wav(edl, &paths.catalog_db, &roots, &wav, total * 0.3, 600.0)?;
        let _ = std::fs::remove_file(&wav);
        println!("   {label}: 10 min renderizados em {:.1} s", clock.elapsed().as_secs_f64());
    }
    Ok(())
}
