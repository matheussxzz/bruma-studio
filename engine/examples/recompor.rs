//! Recompõe cópias de projetos reais e resume o resultado, para comparar versões.
//! Uso: recompor <Dados-v1 copiado> <raiz do acervo> cenas | <bundle>...
use audion_engine::{edl, paths::AppPaths, project};
use std::{path::{Path, PathBuf}, time::Instant};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths = AppPaths::resolve(Some(PathBuf::from(&args[0])))?;
    if args[2] == "cenas" {
        for info in project::list_projects(&paths)? {
            let plan = project::analyze_scene_brief(info.image_path.as_deref(), Some(&info.title), info.description.as_deref(),
                info.sensation.as_deref(), info.intensity.as_deref());
            println!("{}\n   chuva em {} | {} | inc {:?} | exc {:?}", info.title, project::designer::preview_layers(&info.title, info.description.as_deref().unwrap_or(""), 3600.0)["surface"], plan.environment_mode, plan.included_elements, plan.excluded_elements);
        }
        return Ok(());
    }
    if args[2] == "sugerir" {
        for bundle in &args[3..] {
            let bundle = Path::new(bundle);
            println!("\n### {}", project::load_project_state(&paths, bundle)?.info.title);
            // PEDIDO=arquivo grava o pedido à IA; RESPOSTA=arquivo lê a resposta dela.
            if let Some(file) = std::env::var_os("PEDIDO") {
                let (prompt, options, usage) = project::suggest::ai_request(&paths, &args[1..2], bundle, &[])?;
                match std::env::var_os("RESPOSTA") {
                    Some(reply) => for s in project::suggest::read_ai_reply(&std::fs::read_to_string(reply)?, &options, &usage)? {
                        println!("   {} · {} · {}/h · {} dB · {}", s.name, s.filename, s.per_hour, s.level_db, s.why);
                    },
                    None => std::fs::write(file, prompt)?,
                }
                return Ok(());
            }
            let found = project::suggest::suggest_layers(&paths, &args[1..2], bundle, &[])?;
            for s in &found { println!("   {:<24} {:>4.0} dB · {} usos · {}", s.name, s.level_db, s.used_in, s.filename); }
            for s in found.iter().take(2) {
                let id = project::suggest::add_suggested_layer(&paths, &args[1..2], bundle, &s.clip_id, &s.name, s.per_hour, s.level_db, s.pan)?;
                let edl = project::load_project_state(&paths, bundle)?.edl.unwrap();
                let t = edl.tracks.iter().find(|t| t.id == id).unwrap();
                println!("   + {} · {:.1} dB · {} clipes até {:.0} s", t.name, t.gain_db, t.segments.len(), t.segments.last().unwrap().timeline_end_sec);
            }
            println!("   pedido à IA: {} caracteres", project::suggest::ai_request(&paths, &args[1..2], bundle, &[])?.0.len());
        }
        for surface in ["telhado", "barraca", "janela", "carro", "asfalto", "folhas", "aberta"] {
            let list = project::suggest::surface_recordings(&paths, &args[1..2], surface)?;
            println!("{surface}: {} · {}", list.len(), list.iter().take(4).map(|r| r.filename.as_str()).collect::<Vec<_>>().join(" | "));
        }
        return Ok(());
    }
    for bundle in &args[2..] {
        let bundle = Path::new(bundle);
        // O plano de cena salvo é da versão que criou o projeto: refaz com a atual.
        let manifest = bundle.join("manifest.json");
        let mut info: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest)?)?;
        info["scene_plan"] = serde_json::Value::Null;
        std::fs::write(&manifest, serde_json::to_vec(&info)?)?;
        let _ = std::fs::remove_file(bundle.join("chat_transcript.jsonl"));
        let start = Instant::now();
        let result = project::run_builtin_sound_design_team(&paths, &args[1..2], bundle, || if std::env::var_os("TEMPO").is_some() {
            let last = project::load_chat(bundle).pop().map(|line| line.agent_role + ": " + &line.message.chars().take(50).collect::<String>());
            println!("   {:>6.1} s {}", start.elapsed().as_secs_f64(), last.unwrap_or_default());
        });
        println!("\n### {} — {:.1} s", info["title"].as_str().unwrap_or(""), start.elapsed().as_secs_f64());
        if let Err(error) = &result { println!("   ERRO: {error:#}"); }
        for line in project::load_chat(bundle) {
            if line.agent_role == "auditor_originalidade" || line.message.starts_with("Camadas da narrativa") { println!("   > {}", line.message); }
        }
        let Ok(raw) = std::fs::read(bundle.join("edl.json")) else { continue };
        let edl: edl::Edl = serde_json::from_slice(&raw)?;
        for t in &edl.tracks {
            // Nível médio que a faixa entrega: gravação + faixa + automação, ponderado pelo tempo.
            let (mut power, mut time, mut sources) = (0.0, 0.0, std::collections::HashSet::new());
            for s in &t.segments {
                let lufs = audion_engine::catalog::get_clip_by_id(&paths.catalog_db, &s.source_clip_id)?.entry.integrated_lufs;
                let (a, len) = (s.timeline_start_sec, s.timeline_end_sec - s.timeline_start_sec);
                for i in 0..20 {
                    let db = lufs + t.gain_db + audion_engine::remix::evaluate_automation_db(s.automation_points.as_ref(), a + len * (i as f64 + 0.5) / 20.0);
                    power += 10f64.powf(db / 10.0) * len / 20.0;
                }
                time += len;
                sources.insert(&s.source_clip_id);
            }
            println!("   {:<28} {:<42} {:>6.1} dB pan {:+.2} · {} clipes de {} gravações · nível {:.1} LUFS", t.id, t.name, t.gain_db, t.pan,
                t.segments.len(), sources.len(), 10.0 * (power / f64::max(time, 1.0)).log10());
        }
        if let Ok(report) = std::fs::read(bundle.join("report.json")) {
            let report: serde_json::Value = serde_json::from_slice(&report)?;
            println!("   QA {}", report["qa_badge"]);
        }
    }
    Ok(())
}
