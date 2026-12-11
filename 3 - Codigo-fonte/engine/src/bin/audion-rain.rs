use anyhow::{bail, Context, Result};
use audion_engine::rain_render::{self, AudioFormat};
use audion_engine::rain_score::RainScore;
use std::path::Path;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, output, count, epochs] if command == "treinar-smart-gain" => {
            let report = audion_engine::smart_gain_training::train(count.parse()?, epochs.parse()?, Path::new(output))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        [command, db, roots @ ..] if command == "indexar" && !roots.is_empty() => {
            let db = Path::new(db);
            let parent = db.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
            anyhow::ensure!(parent.is_dir(), "A pasta do banco deve existir.");
            let roots = roots.iter().map(|root| {
                let path = std::fs::canonicalize(root).with_context(|| format!("Acervo inacessível: {root}"))?;
                anyhow::ensure!(path.is_dir(), "O acervo deve ser uma pasta: {root}");
                Ok(path.to_string_lossy().into_owned())
            }).collect::<Result<Vec<_>>>()?;
            audion_engine::security::check_output_dir(&std::fs::canonicalize(parent)?, &roots)?;
            if db.exists() {
                audion_engine::security::check_output_dir(&std::fs::canonicalize(db)?, &roots)?;
            }
            let scan = audion_engine::catalog::scan_vault(db, &roots, |_| {})?;
            let profiles = audion_engine::acoustic_profile::index_profiles(db, &roots)?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({"catalogo": scan, "perfis": profiles}))?);
        }
        [command, file] if command == "validar" => {
            let score = read_score(file)?;
            println!("{}", serde_json::to_string_pretty(&score.summary())?);
        }
        [command, file, output, roots @ ..] if command == "previas" => {
            let score = read_score(file)?;
            let samples = rain_render::previews_with_library(&score, Path::new(output), roots)?;
            println!("{}", serde_json::to_string_pretty(&samples)?);
        }
        [command, file, output, roots @ ..] if command == "render-procedural" || command == "render-hibrido" => {
            let score = read_score(file)?;
            let output = Path::new(output);
            let format = match output.extension().and_then(|ext| ext.to_str()) {
                Some("flac") => AudioFormat::Flac,
                Some("m4a") => AudioFormat::M4a,
                Some("mp3") => AudioFormat::Mp3,
                _ => bail!("Use .flac, .m4a ou .mp3."),
            };
            let is_hybrid = score.engine == audion_engine::rain_score::RainEngine::Hybrid;
            anyhow::ensure!(is_hybrid == (command == "render-hibrido"), "O comando precisa corresponder ao campo engine da partitura.");
            let result = rain_render::render_with_library(&score, output, 0.0, score.duration_seconds, format, roots)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        _ => bail!("Uso: audion-rain validar PARTITURA.json | previas PARTITURA.json PASTA [ACERVO...] | render-procedural PARTITURA.json SAÍDA | render-hibrido PARTITURA.json SAÍDA ACERVO [ACERVO...] | indexar BANCO.sqlite PASTA [PASTA...] | treinar-smart-gain PASTA N EPOCAS"),
    }
    Ok(())
}

fn read_score(path: &str) -> Result<RainScore> {
    let text = std::fs::read_to_string(path).with_context(|| format!("Falha ao ler {path}"))?;
    RainScore::parse(&text)
}
