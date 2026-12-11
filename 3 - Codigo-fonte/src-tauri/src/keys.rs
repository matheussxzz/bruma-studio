//! Chaves de API opcionais (v5.2), guardadas no Gerenciador de Credenciais do Windows.
//!
//! - Claude Code: `ANTHROPIC_API_KEY` (cobra no Console da Anthropic em vez da assinatura).
//! - Codex: `CODEX_API_KEY` (vale só para as chamadas do app; o login do ChatGPT continua).
//! - Gemini: `GEMINI_API_KEY` do Google AI Studio (o app nunca reaproveita o login do Antigravity).
//!
//! A chave nunca vai para o settings.json, para logs ou para a interface: a interface só sabe se existe.

const SERVICE: &str = "bruma-studio-v1";

pub const PROVIDERS: &[&str] = &["claude", "codex", "gemini"];

fn entry(provider: &str) -> Result<keyring::Entry, String> {
    if !PROVIDERS.contains(&provider) {
        return Err(format!("provedor desconhecido: {}", provider));
    }
    keyring::Entry::new(SERVICE, &format!("api-key-{}", provider)).map_err(|e| e.to_string())
}

pub fn get(provider: &str) -> Option<String> {
    entry(provider).ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

pub fn has(provider: &str) -> bool {
    get(provider).is_some()
}

pub fn set(provider: &str, key: &str) -> Result<(), String> {
    let k = key.trim();
    if k.len() < 16 || k.len() > 400 || k.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("chave de API com formato inválido".into());
    }
    entry(provider)?.set_password(k).map_err(|e| e.to_string())
}

pub fn remove(provider: &str) -> Result<(), String> {
    match entry(provider)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Variáveis de ambiente para a linha de comando do provedor (vazio = usa o login normal).
pub fn env_for(provider: &str) -> Vec<(&'static str, String)> {
    let Some(k) = get(provider) else { return Vec::new() };
    match provider {
        "claude" => vec![("ANTHROPIC_API_KEY", k)],
        "codex" => vec![("CODEX_API_KEY", k)],
        "gemini" => vec![("GEMINI_API_KEY", k), ("GEMINI_DEFAULT_AUTH_TYPE", "gemini-api-key".into())],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_credential_store_roundtrip() {
        let e = keyring::Entry::new("audion-studio-ai-teste", "api-key-teste").unwrap();
        e.set_password("chave-falsa-1234567890").unwrap();
        assert_eq!(e.get_password().unwrap(), "chave-falsa-1234567890");
        e.delete_credential().unwrap();
        assert!(e.get_password().is_err());
    }

    #[test]
    fn rejects_bad_keys_and_unknown_providers() {
        assert!(super::set("claude", "curta").is_err());
        assert!(super::set("claude", "tem espaco no meio 1234567890").is_err());
        assert!(super::set("openai", "sk-1234567890abcdefghij").is_err());
    }
}
