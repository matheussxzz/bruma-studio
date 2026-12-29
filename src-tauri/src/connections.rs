use super::*;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{process::Stdio, time::Duration};

fn cli(id: &str) -> Option<PathBuf> {
    match id {
        "claude" => ai::find_claude(),
        "codex" => ai::find_codex(),
        "gemini" => ai::find_gemini(),
        _ => None,
    }
}

fn classify(id: &str, ok: bool, out: &str, err: &str) -> &'static str {
    if id == "claude" {
        if let Some(v) = serde_json::from_str::<Value>(out.trim())
            .ok()
            .and_then(|v| v["loggedIn"].as_bool())
        {
            return if v && ok {
                "session"
            } else if !v {
                "login"
            } else {
                "unknown"
            };
        }
    }
    let status = format!("{out}\n{err}").to_lowercase();
    if status.contains("not logged in")
        || status.contains("not authenticated")
        || status.contains("login required")
    {
        return "login";
    }
    if id == "codex" && ok && status.contains("logged in") {
        return "session";
    }
    "unknown"
}

fn inspect(id: &str) -> Result<String, String> {
    if id == "antigravity" {
        let raw = std::fs::read_to_string(antigravity_mcp_config_path()).unwrap_or_default();
        let v =
            serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')).unwrap_or_default();
        let cmd = v["mcpServers"]["bruma-studio"]["command"]
            .as_str()
            .unwrap_or_default();
        return Ok(if cmd.is_empty() {
            "register"
        } else if Path::new(cmd) == find_mcp_binary() && Path::new(cmd).is_file() {
            "registered"
        } else {
            "outdated"
        }
        .into());
    }
    let Some(exe) = cli(id) else {
        return Ok("missing".into());
    };
    if keys::has(id) {
        return Ok("key".into());
    }
    let args = match id {
        "claude" => vec!["auth".into(), "status".into(), "--json".into()],
        "codex" => vec!["login".into(), "status".into()],
        "gemini" => return Ok("needs_key".into()),
        _ => return Err("Provedor inválido".into()),
    };
    let (ok, out, err) = ai::run_process(
        &exe,
        &args,
        "",
        &std::env::temp_dir(),
        Duration::from_secs(12),
        &[],
    )
    .map_err(|_| "Não foi possível verificar o login. Tente novamente.".to_owned())?;
    Ok(classify(id, ok, &out, &err).into())
}

fn sign_in(id: &str) -> Result<String, String> {
    let args = match id {
        "claude" => vec!["auth", "login"],
        "codex" => vec!["login"],
        _ => return Err("Login interativo indisponível".into()),
    };
    let exe = cli(id).ok_or("Aplicativo não encontrado")?;
    let mut command = Command::new(exe);
    command.args(args).current_dir(std::env::temp_dir());
    #[cfg(windows)]
    command.creation_flags(0x10); // console interativo para o fluxo oficial
    command
        .spawn()
        .map_err(|_| "Não consegui abrir o login oficial. Confira a instalação.")?;
    Ok("opening".into())
}

fn start_local() -> Result<String, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("Perfil indisponível")?;
    let mut roots = vec![local.join("Programs/Bruma IA Local")];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent()?.parent().map(PathBuf::from))
    {
        roots.push(dir.join("Bruma IA Local"));
    }
    if let Some(dir) = std::env::var_os("BRUMA_IA_LOCAL") {
        roots.insert(0, PathBuf::from(dir));
    }
    let mut cmd = if let Some(root) = roots
        .iter()
        .find(|p| p.join("runtime/ollama.exe").is_file() && p.join("models").is_dir())
    {
        let mut cmd = Command::new(root.join("runtime/ollama.exe"));
        cmd.env("OLLAMA_MODELS", root.join("models"))
            .env("OLLAMA_HOST", "127.0.0.1:19473")
            .env("OLLAMA_CONTEXT_LENGTH", "4096")
            .env("OLLAMA_NUM_PARALLEL", "1")
            .env("OLLAMA_MAX_LOADED_MODELS", "1")
            .env("OLLAMA_KEEP_ALIVE", "6m");
        cmd
    } else {
        let exe = local.join("Programs/Ollama/ollama.exe");
        if !exe.is_file() {
            return Err(
                "Instale o Ollama ou inicie o servidor local e verifique novamente.".into(),
            );
        }
        let mut cmd = Command::new(exe);
        cmd.env("OLLAMA_HOST", "127.0.0.1:11434");
        cmd
    };
    cmd.arg("serve")
        .env("OLLAMA_NO_CLOUD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.spawn().map_err(|_| "Falha ao iniciar Ollama")?;
    Ok("starting".into())
}

#[tauri::command]
pub async fn provider_action(
    state: State<'_, AppState>,
    provider: String,
    action: String,
) -> Result<String, String> {
    let settings = state.settings.lock().unwrap().clone();
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = provider.as_str();
        match action.as_str() {
            "status" if matches!(id, "claude" | "codex" | "gemini" | "antigravity") => inspect(id),
            "login" => sign_in(id),
            "start" if id == "qwen" => start_local(),
            "register" if id == "antigravity" => {
                if !find_mcp_binary().is_file() {
                    return Err("Bruma-MCP.exe não encontrado".into());
                }
                register_antigravity_mcp_impl(&paths, &settings)?;
                inspect(id)
            }
            "test" if matches!(id, "claude" | "codex" | "gemini") => {
                let list = ai_models::load_models(&paths.data_dir);
                let selected =
                    ai_models::model_for("descritor_imagem", settings.ai_models.as_ref(), &list);
                let model = list
                    .iter()
                    .filter(|m| m.provider == id && m.runtime != "mcp_host")
                    .min_by_key(|m| {
                        if m.id == selected {
                            0
                        } else if m.id == "claude-sonnet-5-5" || m.id == "gpt-6.2-sol" {
                            1
                        } else {
                            2
                        }
                    })
                    .ok_or("Não há modelo disponível para este provedor.")?;
                if !ai::runtime_available(model) {
                    return Err("Confira a instalação e as credenciais.".into());
                }
                let result = ai::run_model_with_system(
                    model,
                    "Responda apenas BRUMA_OK.",
                    None,
                    Duration::from_secs(90),
                    Some("Teste de conexão. Não use ferramentas nem leia arquivos."),
                )
                .map_err(|e| {
                    if ai::is_login_error(&e) || e.contains("login") {
                        "Confira o login ou a chave de API."
                    } else {
                        "Sem resposta válida. Confira rede, cota e modelo antes de trocar o login."
                    }
                })?;
                if !result.contains("BRUMA_OK") {
                    return Err("Resposta inesperada. Confira o modelo.".into());
                }
                Ok(format!("Resposta confirmada · {}", model.label))
            }
            _ => Err("Ação de conexão desconhecida.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_states() {
        assert_eq!(
            classify("codex", true, "", "Logged in using ChatGPT"),
            "session"
        );
        assert_eq!(classify("codex", false, "Not logged in", ""), "login");
        assert_eq!(
            classify("codex", false, "", "temporarily unavailable"),
            "unknown"
        );
        assert_eq!(
            classify("claude", true, r#"{"loggedIn":true}"#, ""),
            "session"
        );
        assert_eq!(
            classify("claude", false, r#"{"loggedIn":false}"#, ""),
            "login"
        );
        assert_eq!(classify("claude", true, "", ""), "unknown");
        assert!(sign_in("unknown").is_err());
    }
}
