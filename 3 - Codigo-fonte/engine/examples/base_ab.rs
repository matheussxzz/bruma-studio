//! A/B da camada base (etapa 3): compara a EDL salva (antes) com a recomposição pelo motor
//! atual (depois), na mesma seed. Rode sempre numa CÓPIA da pasta Dados-v6.
//! cargo run --release -p audion-engine --example base_ab -- <Dados-v6 cópia> <raiz do acervo> <bundle> <saída>
use anyhow::{Context, Result};
use audion_engine::{edl::Edl, paths::AppPaths, project, render};
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let paths = AppPaths::resolve(Some(PathBuf::from(args.next().context("Dados-v6")?)))?;
    let roots = vec![args.next().context("raiz do acervo")?];
    let bundle = PathBuf::from(args.next().context("bundle")?);
    let out = PathBuf::from(args.next().context("saída")?);
    std::fs::create_dir_all(&out)?;
    let before: Edl = serde_json::from_str(&std::fs::read_to_string(bundle.join("edl.json"))?)?;
    let after = project::run_team(&paths, &roots, &bundle, || {})?.edl.context("Timeline ausente")?;
    let name = bundle.file_stem().unwrap().to_string_lossy().chars().take(24).collect::<String>();
    for (label, edl) in [("antes", &before), ("depois", &after)] {
        let base = edl.tracks.iter().find(|t| t.id == "trk_rain_base").context("sem base")?;
        let hours = edl.tracks.iter().flat_map(|t| &t.segments).map(|s| s.timeline_end_sec).fold(0.0, f64::max) / 3600.0;
        let clips: std::collections::HashSet<_> = base.segments.iter().map(|s| &s.source_clip_id).collect();
        let minutes = project::distinct_source_minutes(base);
        println!("{name} {label}: base {:.1} min distintos ({:.1} min/h) em {} gravações, {} blocos",
            minutes, minutes / hours, clips.len(), base.segments.len());
        // Mesmo trecho nos dois: 2 min no meio da segunda hora, onde a base já está em loop.
        let wav = out.join(format!("{name}-{label}.wav"));
        let status = render::render_preview_wav(edl, &paths.catalog_db, &roots, &wav, 5400.0, 120.0)?;
        println!("   trecho 1:30:00–1:32:00 {:.1} LUFS {:.1} dBTP -> {}", status.integrated_lufs, status.true_peak_dbtp, wav.display());
    }
    Ok(())
}
