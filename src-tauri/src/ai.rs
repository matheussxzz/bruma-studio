//! Ponte v5 com as IAs instaladas no PC: Claude Code (`claude`), Codex (`codex`) e Gemini CLI (`gemini`).
//!
//! - **Descritor da imagem**: o modelo olha a imagem e devolve título + descrição sonora (editáveis).
//! - **Chat do estúdio**: o modelo recebe um resumo curto da mistura e devolve um plano de ações em JSON;
//!   quem aplica as ações é o motor do app. Nenhuma IA ganha terminal, arquivos ou ferramentas.
//!
//! O prompt vai pelo stdin (sem limite de tamanho nem problemas de aspas) e o id do modelo é validado.

use audion_engine::ai_models::{self, AiModel};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in names {
                let p = dir.join(name);
                if dir.is_absolute() && p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

pub fn find_claude() -> Option<PathBuf> {
    find_in_path(&["claude.exe", "claude.cmd"]).or_else(|| {
        let p = home().join(".local").join("bin").join("claude.exe");
        p.exists().then_some(p)
    })
}

pub fn find_codex() -> Option<PathBuf> {
    find_in_path(&["codex.exe"]).or_else(||find_in_path(&["codex.cmd"])).or_else(|| {
        let p = home().join("AppData").join("Roaming").join("npm").join("codex.cmd");
        p.exists().then_some(p)
    }).or_else(|| {
        // O instalador do Codex também usa uma pasta por build, fora do PATH do Explorer.
        let root = home().join("AppData/Local/OpenAI/Codex/bin");
        std::fs::read_dir(root).ok()?.flatten()
            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
            .map(|entry| entry.path().join("codex.exe"))
            .filter(|p| p.is_file())
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
    })
}

pub fn find_gemini() -> Option<PathBuf> {
    find_in_path(&["gemini.cmd", "gemini.exe"]).or_else(|| {
        let p = home().join("AppData").join("Roaming").join("npm").join("gemini.cmd");
        p.exists().then_some(p)
    })
}

/// Quais linhas de comando existem neste PC (para os Ajustes).
pub fn available_runtimes() -> Vec<(&'static str, bool)> {
    vec![
        ("interno", true),
        ("claude", find_claude().is_some()),
        ("codex", find_codex().is_some()),
        // Gemini só roda de dentro do app com chave oficial do Google AI Studio.
        ("gemini", find_gemini().is_some() && crate::keys::has("gemini")),
    ]
}

pub fn runtime_available(model: &AiModel) -> bool {
    match model.runtime.as_str() {
        "claude_cli" => find_claude().is_some(),
        "codex_cli" => find_codex().is_some(),
        "gemini_cli" => find_gemini().is_some() && crate::keys::has("gemini"),
        _ => false,
    }
}

/// Executa um processo com o prompt no stdin e devolve (código ok, stdout, stderr).
pub(crate) fn run_process(exe: &Path, args: &[String], stdin_text: &str, cwd: &Path, timeout: Duration, envs: &[(&str, String)]) -> Result<(bool, String, String), String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GEMINI_CLI_TRUST_WORKSPACE", "true");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    audion_engine::composition::check().map_err(|e|e.to_string())?;
    let mut child = cmd.spawn().map_err(|e| format!("falha ao iniciar {}: {}", exe.display(), e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_text.as_bytes());
    }
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let out_t = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if audion_engine::composition::check().is_err() {
                    // Encerrar apenas a árvore da CLI iniciada para esta composição.
                    #[cfg(windows)]
                    if let Some(root)=std::env::var_os("SystemRoot"){
                        let _=Command::new(PathBuf::from(root).join("System32/taskkill.exe"))
                            .args(["/PID",&child.id().to_string(),"/T","/F"])
                            .creation_flags(CREATE_NO_WINDOW).output();
                    }
                    let _=child.kill();
                    let _=child.wait();
                    return Err("Criação cancelada".into());
                }
                if start.elapsed() > timeout {
                    // Encerrar apenas a árvore da CLI iniciada para esta composição.
                    #[cfg(windows)]
                    if let Some(root)=std::env::var_os("SystemRoot"){
                        let _=Command::new(PathBuf::from(root).join("System32/taskkill.exe"))
                            .args(["/PID",&child.id().to_string(),"/T","/F"])
                            .creation_flags(CREATE_NO_WINDOW).output();
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "a IA não respondeu em {} s; tente de novo ou escolha um modelo mais rápido.",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    Ok((status.success(), out_t.join().unwrap_or_default(), err_t.join().unwrap_or_default()))
}

/// Mensagem amigável quando a linha de comando não está logada.
pub fn login_hint(provider: &str) -> String {
    match provider {
        "codex" => "O Codex não está logado (ou a chave foi recusada). Rode `codex login` uma vez no terminal, ou confira a chave em Ajustes → Chaves de API.".into(),
        "gemini" => "A chave de API do Gemini foi recusada. Confira a chave do Google AI Studio em Ajustes → Chaves de API.".into(),
        _ => "O Claude Code não está logado (ou a chave foi recusada). Rode `claude` uma vez no terminal, ou confira a chave em Ajustes → Chaves de API.".into(),
    }
}

pub fn is_login_error(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("not logged in")
        || t.contains("please run /login")
        || t.contains("invalid api key")
        || t.contains("codex login")
        || t.contains("not authenticated")
        || t.contains("unauthorized")
        || t.contains("login required")
}

const STUDIO_SYSTEM: &str = "Você é um assistente do Audion Studio, um estúdio de áudio de vídeos de chuva. \
Responda exatamente no formato pedido, em português do Brasil.";

/// Executa um modelo (qualquer provedor) e devolve a resposta em texto.
pub fn run_model(model: &AiModel, prompt: &str, image: Option<&Path>, timeout: Duration) -> Result<String, String> {
    run_model_with_system(model, prompt, image, timeout, None)
}

pub(crate) fn run_model_with_system(model: &AiModel, prompt: &str, image: Option<&Path>, timeout: Duration, system: Option<&str>) -> Result<String, String> {
    run_with_schema(model,prompt,image,timeout,system,None)
}

pub(crate) fn run_with_schema(model:&AiModel,prompt:&str,image:Option<&Path>,timeout:Duration,system:Option<&str>,schema:Option<&serde_json::Value>)->Result<String,String>{
    if !ai_models::is_safe_model_id(&model.id) {
        return Err(format!("modelo inválido: {}", model.id));
    }
    let work = std::env::temp_dir().join("audion_ai");
    let _ = std::fs::create_dir_all(&work);
    let img_dir = image.and_then(|p| p.parent()).map(Path::to_path_buf);
    let cwd = img_dir.clone().unwrap_or_else(|| work.clone());

    let contextual_prompt = match system {
        Some(instructions) if model.runtime != "claude_cli" => format!("{instructions}\n\n{prompt}"),
        _ => prompt.to_owned(),
    };
    let prompt = contextual_prompt.as_str();

    let (exe, args, stdin_text, out_file): (PathBuf, Vec<String>, String, Option<PathBuf>) = match model.runtime.as_str() {
        "claude_cli" => {
            let exe = find_claude().ok_or_else(|| "Claude Code não encontrado neste PC.".to_string())?;
            let mut a: Vec<String> = vec![
                "-p".into(),
                "--model".into(),
                model.id.clone(),
                "--output-format".into(),
                "text".into(),
                // Isola do CLAUDE.md, das skills e dos MCPs pessoais do usuário.
                "--setting-sources".into(),
                "local".into(),
                "--system-prompt".into(),
                system.unwrap_or(STUDIO_SYSTEM).into(),
                "--strict-mcp-config".into(),
                "--no-session-persistence".into(),
                "--permission-mode".into(),
                "dontAsk".into(),
            ];
            let mut text = prompt.to_string();
            match (image, &img_dir) {
                (Some(img), Some(dir)) => {
                    a.extend(["--tools".into(), "Read".into(), "--allowedTools".into(), "Read".into(), "--add-dir".into(), dir.to_string_lossy().into_owned()]);
                    text = format!("Abra a imagem `{}` com a ferramenta Read antes de responder.\n\n{}", img.display(), prompt);
                }
                _ => a.extend(["--tools".into(), "".into()]),
            }
            (exe, a, text, None)
        }
        "codex_cli" => {
            let exe = find_codex().ok_or_else(|| "Codex CLI não encontrado neste PC.".to_string())?;
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let out = work.join(format!("codex_out_{}_{}.txt", std::process::id(), nanos));
            let mut a: Vec<String> = vec![
                "exec".into(),
                // Não sobe os MCPs pessoais do usuário (Blender, etc.) nas chamadas do app.
                "-c".into(),
                "mcp_servers={}".into(),
                "-m".into(),
                model.id.clone(),
                "-s".into(),
                "read-only".into(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "-C".into(),
                cwd.to_string_lossy().into_owned(),
                "-o".into(),
                out.to_string_lossy().into_owned(),
            ];
            if let Some(img) = image {
                a.extend(["-c".into(), "model_reasoning_effort=\"medium\"".into(), "-i".into(), img.to_string_lossy().into_owned()]);
            }
            if let Some(schema)=schema {
                let path=out.with_extension("schema.json");
                let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&path)
                    .map_err(|e| format!("Não foi possível preparar o formato da narrativa: {e}"))?;
                serde_json::to_writer(&mut file,schema).map_err(|e|e.to_string())?;
                a.extend(["--output-schema".into(),path.to_string_lossy().into_owned()]);
            }
            a.push("-".into());
            (exe, a, prompt.to_string(), Some(out))
        }
        "gemini_cli" => {
            let exe = find_gemini().ok_or_else(|| "Gemini CLI não encontrado neste PC.".to_string())?;
            let head = match image {
                Some(img) => format!("@{} Siga as instruções recebidas pela entrada padrão.", img.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
                None => "Siga as instruções recebidas pela entrada padrão.".into(),
            };
            let mut a: Vec<String> = vec!["--skip-trust".into(), "-o".into(), "text".into(), "-p".into(), head];
            if model.id != "gemini-cli-default" {
                a.extend(["-m".into(), model.id.clone()]);
            }
            (exe, a, prompt.to_string(), None)
        }
        _ => return Err("este modelo roda só pelo MCP (Antigravity, Codex app ou Claude Code), não de dentro do app.".into()),
    };

    let envs = crate::keys::env_for(&model.provider);
    let response = run_process(&exe, &args, &stdin_text, &cwd, timeout, &envs);
    let output = out_file.map(|path| {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if schema.is_some(){let _=std::fs::remove_file(path.with_extension("schema.json"));}
        let _ = std::fs::remove_file(path);
        text
    });
    let (ok, stdout, stderr) = response?;
    let combined = format!("{}\n{}", stdout, stderr);
    if (!ok || output.as_deref().unwrap_or(&stdout).trim().is_empty()) && is_login_error(&combined) {
        return Err(login_hint(&model.provider));
    }
    let text = output.filter(|s| !s.trim().is_empty()).unwrap_or(stdout);
    if !ok && text.trim().is_empty() {
        let msg = stderr
            .lines()
            .chain(combined.lines())
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("erro desconhecido")
            .trim()
            .to_string();
        return Err(format!("{} retornou erro: {}", model.label, msg));
    }
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(format!("{} não devolveu texto.", model.label));
    }
    Ok(text)
}

/// Título + descrição sonora sugeridos a partir da imagem.
pub struct ImageBrief {
    pub title: Option<String>,
    pub description: String,
    pub layer_map: Option<serde_json::Value>,
    pub act_starts: Vec<u64>,
}

pub fn describe_image(model: &AiModel, image_path: &Path, title_hint: &str, notes: &str) -> Result<ImageBrief, String> {
    if !image_path.is_file() {
        return Err("imagem não encontrada".into());
    }
    let prompt = format!(
        "Você é o diretor de som de um canal de vídeos longos de chuva para dormir, relaxar e focar.\n\
         Olhe a imagem com atenção.{hint}{notes}\n\n\
         Devolva SOMENTE um JSON: {{\"titulo\": \"...\", \"descricao\": \"...\"}}\n\n\
         titulo: título de vídeo do YouTube em português do Brasil, no estilo \"Som de Chuva na Janela com Vista para a Floresta\", \
         até 90 caracteres. Só inclua a duração se o usuário a tiver informado.\n\
         descricao: uma descrição sonora em texto corrido, de 110 a 200 palavras, dizendo:\n\
         - onde o ouvinte está (ao ar livre, dentro de casa, abrigado: barraca, varanda, carro, cabana);\n\
         - em que superfícies a chuva cai (telhado de zinco, folhas, vidro, madeira, lona, poças, rua);\n\
         - o que incluir, usando estes nomes: vento, trovões, lareira, riacho, mar, grilos, floresta, chuva forte;\n\
         - o que evitar: repita somente os elementos que o criador pediu explicitamente para excluir nas observações. Escreva \"sem X\" para cada exclusão solicitada; não adicione proibições por conta própria.\n\
         - o clima geral da noite (calma, constante, crescendo), sem marcar horários;\n\
         - a sensação final (dormir profundo, relaxar, acalmar, foco, meditar ou tempestade).",
        hint = if title_hint.trim().is_empty() { String::new() } else { format!(" Título atual (pode melhorar): \"{}\".", title_hint.trim()) },
        notes = if notes.trim().is_empty() { String::new() } else { format!(" Observações do criador: {}", notes.trim()) },
    );
    let text = run_model(model, &prompt, Some(image_path), Duration::from_secs(180))?;
    Ok(parse_image_brief(&text))
}

pub fn parse_image_brief(text: &str) -> ImageBrief {
    #[derive(serde::Deserialize)]
    struct B {
        #[serde(default)]
        titulo: Option<String>,
        #[serde(default)]
        descricao: Option<String>,
    }
    if let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) {
        if b > a {
            if let Ok(v) = serde_json::from_str::<B>(&text[a..=b]) {
                if let Some(d) = v.descricao.filter(|d| !d.trim().is_empty()) {
                    return ImageBrief {
                        title: v.titulo.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
                        description: d.trim().to_string(),
                        layer_map: None,
                        act_starts: Vec::new(),
                    };
                }
            }
        }
    }
    ImageBrief { title: None, description: text.trim().to_string(), layer_map: None, act_starts: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_brief_parses_json_and_falls_back_to_text() {
        let b = parse_image_brief("```json\n{\"titulo\":\"Chuva na Cabana (10 Horas)\",\"descricao\":\"Chuva no telhado.\"}\n```");
        assert_eq!(b.title.as_deref(), Some("Chuva na Cabana (10 Horas)"));
        assert_eq!(b.description, "Chuva no telhado.");
        let c = parse_image_brief("Só texto corrido.");
        assert!(c.title.is_none());
        assert_eq!(c.description, "Só texto corrido.");
    }

    #[test]
    fn login_errors_are_detected() {
        assert!(is_login_error("Not logged in · Please run /login"));
        assert!(!is_login_error("Chuva constante no vidro."));
    }
}
