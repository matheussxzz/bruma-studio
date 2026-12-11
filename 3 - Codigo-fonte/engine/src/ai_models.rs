//! Catálogo de modelos de IA e escolha de provedor + modelo por agente (v5).
//!
//! Provedores que o app executa sozinho (linha de comando instalada no PC, login próprio de cada um):
//! - **Claude Code** (`claude`): Opus, Sonnet, Haiku, Fable.
//! - **Codex** (`codex`): os modelos GPT lidos ao vivo de `~/.codex/models_cache.json`.
//! - **Gemini / Antigravity** (`gemini`): os mesmos modelos Google do Antigravity, pelo Gemini CLI.
//!
//! E um modo "só MCP": o app não chama IA; quem trabalha é o Antigravity, o app do Codex ou o
//! Claude Code, cada um com o modelo escolhido dentro dele.
//!
//! O catálogo pode ser ampliado sem recompilar com `Documents\AudionStudio\ai_models.json`
//! (lista no formato de `AiModel`; para Gemini, use `provider: "gemini"`, `runtime: "gemini_cli"`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AiModel {
    pub id: String,
    pub label: String,
    /// "claude_cli" | "codex_cli" | "gemini_cli" | "mcp_host".
    pub runtime: String,
    pub note: String,
    #[serde(default)]
    pub vision: bool,
    /// "claude" | "codex" | "gemini" | "mcp" (derivado do runtime quando ausente).
    #[serde(default)]
    pub provider: String,
}

/// Provedores na ordem em que aparecem nos Ajustes.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("interno", "Motor interno do estúdio"),
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("gemini", "Gemini (API do Google AI Studio)"),
    ("mcp", "Só via MCP (Antigravity, Codex ou Claude Code)"),
];

/// Agentes do estúdio que usam um modelo de IA, com o modelo padrão de cada um.
pub const AI_AGENT_ROLES: &[(&str, &str, &str)] = &[
    ("diretor", "Cérebro da criação", "studio-builtin"),
    ("chat", "Assistente do chat", "studio-builtin"),
    ("descritor_imagem", "Descritor da imagem", "claude-sonnet-5-5"),
];

fn provider_of_runtime(runtime: &str) -> &'static str {
    match runtime {
        "claude_cli" => "claude",
        "codex_cli" => "codex",
        "gemini_cli" => "gemini",
        "builtin" => "interno",
        _ => "mcp",
    }
}

fn claude_models() -> Vec<AiModel> {
    let m = |id: &str, label: &str, note: &str| AiModel {
        id: id.into(),
        label: label.into(),
        runtime: "claude_cli".into(),
        note: note.into(),
        vision: true,
        provider: "claude".into(),
    };
    vec![
        m("claude-opus-5-5", "Claude Opus 5.5", "Mais capaz; melhor para pedidos complexos."),
        m("claude-sonnet-5-5", "Claude Sonnet 5.5", "Equilíbrio entre qualidade e velocidade (padrão)."),
        m("claude-haiku-5-5", "Claude Haiku 5.5", "Mais rápido e econômico."),
        m("claude-fable-5-2", "Claude Fable 5.2", "Modelo Fable da Anthropic."),
    ]
}

fn codex_cache_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join(".codex").join("models_cache.json"))
}

/// Modelos do Codex lidos do cache que o próprio Codex mantém atualizado.
pub fn codex_models_from(cache: &Path) -> Vec<AiModel> {
    #[derive(Deserialize)]
    struct Entry {
        slug: String,
        #[serde(default)]
        display_name: Option<String>,
        #[serde(default)]
        description: Option<String>,
    }
    #[derive(Deserialize)]
    struct Cache {
        #[serde(default)]
        models: Vec<Entry>,
    }
    let Ok(raw) = std::fs::read_to_string(cache) else {
        return Vec::new();
    };
    let Ok(c) = serde_json::from_str::<Cache>(&raw) else {
        return Vec::new();
    };
    c.models
        .into_iter()
        .filter(|e| is_safe_model_id(&e.slug) && !e.slug.contains("review"))
        .map(|e| AiModel {
            label: e.display_name.clone().unwrap_or_else(|| e.slug.clone()),
            note: e.description.unwrap_or_default(),
            id: e.slug,
            runtime: "codex_cli".into(),
            vision: true,
            provider: "codex".into(),
        })
        .collect()
}

fn gemini_models() -> Vec<AiModel> {
    vec![AiModel {
        id: "gemini-cli-default".into(),
        label: "Gemini (modelo padrão)".into(),
        runtime: "gemini_cli".into(),
        note: "Precisa da chave de API do Google AI Studio (Ajustes → Chaves de API). Para fixar um modelo, acrescente-o em ai_models.json.".into(),
        vision: true,
        provider: "gemini".into(),
    }]
}

fn mcp_models() -> Vec<AiModel> {
    let m = |id: &str, label: &str, note: &str| AiModel {
        id: id.into(),
        label: label.into(),
        runtime: "mcp_host".into(),
        note: note.into(),
        vision: false,
        provider: "mcp".into(),
    };
    vec![
        m("mcp-antigravity", "Antigravity", "O Antigravity conversa com o estúdio pelo MCP; o modelo é o escolhido lá."),
        m("mcp-codex-app", "Codex (app)", "Peça pelo app do Codex; o modelo é o escolhido lá."),
        m("mcp-claude-code", "Claude Code (terminal ou app)", "Peça pelo Claude Code; o modelo é o escolhido lá."),
        // Compatibilidade com os ajustes da v4.
        m("mcp-host", "Antigravity / Codex / Claude Code (via MCP)", "O app não chama IA; o chat usa o intérprete local."),
    ]
}

pub fn builtin_models() -> Vec<AiModel> {
    let mut v = vec![AiModel {
        id: "studio-builtin".into(),
        label: "Motor interno (Diretor + Revisor do estúdio)".into(),
        runtime: "builtin".into(),
        note: "Sorteia 16 direções e escolhe a mais diferente dos vídeos anteriores. Não usa IA externa.".into(),
        vision: false,
        provider: "interno".into(),
    }];
    v.extend(claude_models());
    if let Some(p) = codex_cache_path() {
        v.extend(codex_models_from(&p));
    }
    v.extend(gemini_models());
    v.extend(mcp_models());
    v
}

/// Catálogo final: modelos embutidos + os do `ai_models.json` do usuário (sem duplicar ids).
pub fn load_models(data_dir: &Path) -> Vec<AiModel> {
    let mut list = builtin_models();
    if let Ok(raw) = std::fs::read_to_string(data_dir.join("ai_models.json")) {
        if let Ok(extra) = serde_json::from_str::<Vec<AiModel>>(&raw) {
            for mut e in extra {
                if e.id.trim().is_empty() || !is_safe_model_id(&e.id) {
                    continue;
                }
                if e.provider.is_empty() {
                    e.provider = provider_of_runtime(&e.runtime).into();
                }
                if let Some(slot) = list.iter_mut().find(|m| m.id == e.id) {
                    *slot = e;
                } else {
                    list.push(e);
                }
            }
        }
    }
    for m in &mut list {
        if m.provider.is_empty() {
            m.provider = provider_of_runtime(&m.runtime).into();
        }
    }
    list
}

/// Modelo efetivo de um agente: escolha do usuário (se existir no catálogo) ou o padrão.
pub fn model_for(role: &str, chosen: Option<&HashMap<String, String>>, catalog: &[AiModel]) -> String {
    if let Some(id) = chosen.and_then(|m| m.get(role)) {
        if catalog.iter().any(|c| &c.id == id) {
            return id.clone();
        }
    }
    AI_AGENT_ROLES
        .iter()
        .find(|(r, _, _)| *r == role)
        .map(|(_, _, d)| d.to_string())
        .unwrap_or_else(|| "claude-sonnet-5-5".into())
}

/// Aceita só ids simples (evita injeção de argumentos na linha de comando).
pub fn is_safe_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '[' | ']'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_overrides() {
        let cat = builtin_models();
        assert_eq!(model_for("chat", None, &cat), "studio-builtin");
        let mut m = HashMap::new();
        m.insert("chat".to_string(), "claude-opus-5-5".to_string());
        assert_eq!(model_for("chat", Some(&m), &cat), "claude-opus-5-5");
        m.insert("chat".to_string(), "inexistente".to_string());
        assert_eq!(model_for("chat", Some(&m), &cat), "studio-builtin");
        // v4 guardava "mcp-host": continua válido.
        m.insert("chat".to_string(), "mcp-host".to_string());
        assert_eq!(model_for("chat", Some(&m), &cat), "mcp-host");
    }

    #[test]
    fn model_ids_are_sanitized() {
        assert!(is_safe_model_id("claude-opus-5-5"));
        assert!(!is_safe_model_id("--dangerously-skip-permissions"));
        assert!(!is_safe_model_id("a b"));
    }

    #[test]
    fn codex_cache_is_read_and_filtered() {
        let dir = std::env::temp_dir().join(format!("audion_codex_cache_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("models_cache.json");
        std::fs::write(
            &p,
            r#"{"models":[{"slug":"gpt-6.2-sol","display_name":"GPT-6.2-Sol"},{"slug":"codex-auto-review"},{"slug":"--bad"}]}"#,
        )
        .unwrap();
        let v = codex_models_from(&p);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, "gpt-6.2-sol");
        assert_eq!(v[0].provider, "codex");
        assert!(codex_models_from(&dir.join("nao_existe.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
