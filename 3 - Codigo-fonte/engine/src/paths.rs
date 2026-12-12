use crate::util;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DEFAULT_CACHE_MAX_MB: u64 = 6144;

/// Zonas de arquivos do Audion Studio AI.
/// - Zona A: Cofre VFX (somente leitura) — definido em `Settings::vault_roots`
/// - Zona B: `projects/<slug>.audionproj/`
/// - Zona C: `Exports/` (escrita exclusiva do motor DSP)
#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub projects_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub catalog_db: PathBuf,
    pub default_exports_dir: PathBuf,
    pub settings_file: PathBuf,
    pub active_file: PathBuf,
}

impl AppPaths {
    pub fn resolve(override_dir: Option<PathBuf>) -> Result<Self> {
        let data_dir = match override_dir {
            Some(d) => d,
            None => match std::env::var_os("BRUMA_DATA_DIR") {
                Some(d) => PathBuf::from(d),
                None => std::env::current_exe()?.with_file_name("Dados-v1"),
            },
        };
        let p = Self {
            projects_dir: data_dir.join("projects"),
            cache_dir: data_dir.join("vault-cache"),
            catalog_db: data_dir.join("vault-cache").join("catalog.sqlite"),
            default_exports_dir: data_dir.join("Exports"),
            settings_file: data_dir.join("settings.json"),
            active_file: data_dir.join("active_project.json"),
            data_dir,
        };
        for d in [&p.data_dir, &p.projects_dir, &p.cache_dir, &p.default_exports_dir] {
            std::fs::create_dir_all(d)?;
        }
        Ok(p)
    }
}

fn default_documents() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    pub vault_roots: Vec<String>,
    pub exports_dir: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_max_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_output_device: Option<String>,
    #[serde(default)] pub exclusive_preview: bool,
    /// v4: modelo de IA escolhido por agente (ex.: {"chat": "claude-opus-5-5"}).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_models: Option<std::collections::HashMap<String, String>>,
}

impl Settings {
    pub fn load(paths: &AppPaths) -> Settings {
        let mut s = std::fs::read_to_string(&paths.settings_file)
            .ok()
            .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
            .unwrap_or_else(|| Settings {
                vault_roots: vec![],
                exports_dir: paths.default_exports_dir.to_string_lossy().into_owned(),
                provider: "interno".into(),
                cache_max_mb: Some(DEFAULT_CACHE_MAX_MB),
                audio_output_device: None, exclusive_preview:false,
                ai_models: None,
            });
        if s.vault_roots.is_empty() {
            let default_pond5 = PathBuf::from(r"D:\Meu Drive\MEU NEGÓCIO\CANAIS\EDIÇÃO\SFX\pond5");
            if default_pond5.exists() {
                s.vault_roots.push(default_pond5.to_string_lossy().into_owned());
            }
        }
        if s.exports_dir.trim().is_empty() {
            s.exports_dir = paths.default_exports_dir.to_string_lossy().into_owned();
        }
        if s.provider.trim().is_empty() {
            s.provider = "interno".into();
        }
        if s.cache_max_mb.is_none() {
            s.cache_max_mb = Some(DEFAULT_CACHE_MAX_MB);
        }
        if let Some(ref dev) = s.audio_output_device {
            if dev.trim().is_empty() {
                s.audio_output_device = None;
            }
        }
        s
    }

    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        util::atomic_write(&paths.settings_file, serde_json::to_string_pretty(self)?.as_bytes())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CacheStats {
    pub proxy_bytes: u64,
    pub peaks_bytes: u64,
    pub total_bytes: u64,
    pub proxy_count: usize,
    pub max_bytes: u64,
}

#[derive(Clone, Debug)]
struct CachedFileInfo {
    path: PathBuf,
    bytes: u64,
    lru_time: SystemTime,
    is_v3: bool,
}

fn collect_cache_files(dir: &Path, is_v3: bool) -> Vec<CachedFileInfo> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("tmp") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let accessed = meta.accessed().unwrap_or(modified);
                out.push(CachedFileInfo {
                    path: p,
                    bytes: meta.len(),
                    lru_time: accessed.max(modified),
                    is_v3,
                });
            }
        }
    }
    out
}

pub fn get_cache_stats(cache_dir: &Path, max_mb: u64) -> CacheStats {
    let mut proxies = collect_cache_files(&cache_dir.join("proxy_v3"), true);
    proxies.extend(collect_cache_files(&cache_dir.join("proxy"), false));
    let peaks = collect_cache_files(&cache_dir.join("peaks"), true);

    let proxy_bytes: u64 = proxies.iter().map(|f| f.bytes).sum();
    let peaks_bytes: u64 = peaks.iter().map(|f| f.bytes).sum();
    let total_bytes = proxy_bytes.saturating_add(peaks_bytes);
    let max_bytes = max_mb.saturating_mul(1024 * 1024);

    CacheStats {
        proxy_bytes,
        peaks_bytes,
        total_bytes,
        proxy_count: proxies.len(),
        max_bytes,
    }
}

/// Remove proxies mais antigos (LRU) até que `proxy_bytes + peaks_bytes <= max_bytes`.
/// Retorna o total de bytes liberados.
pub fn enforce_cache_lru_limit(cache_dir: &Path, max_bytes: u64) -> Result<u64> {
    let mut proxies = collect_cache_files(&cache_dir.join("proxy_v3"), true);
    proxies.extend(collect_cache_files(&cache_dir.join("proxy"), false));
    let peaks = collect_cache_files(&cache_dir.join("peaks"), true);

    let proxy_bytes: u64 = proxies.iter().map(|f| f.bytes).sum();
    let peaks_bytes: u64 = peaks.iter().map(|f| f.bytes).sum();
    let mut total = proxy_bytes.saturating_add(peaks_bytes);
    if total <= max_bytes {
        return Ok(0);
    }

    // Mais antigo primeiro; em empate de timestamp, remove proxies legados v2 antes dos v3.
    proxies.sort_by(|a, b| {
        a.lru_time
            .cmp(&b.lru_time)
            .then_with(|| a.is_v3.cmp(&b.is_v3))
            .then_with(|| a.path.cmp(&b.path))
    });

    let mut freed = 0u64;
    for f in proxies {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&f.path).is_ok() {
            total = total.saturating_sub(f.bytes);
            freed = freed.saturating_add(f.bytes);
        }
    }
    Ok(freed)
}

pub fn clear_proxy_cache(cache_dir: &Path) -> Result<CacheStats> {
    for sub in ["proxy_v3", "proxy"] {
        for f in collect_cache_files(&cache_dir.join(sub), sub == "proxy_v3") {
            let _ = std::fs::remove_file(&f.path);
        }
    }
    let max_mb = cache_dir
        .parent()
        .map(|p| p.join("settings.json"))
        .and_then(|sf| std::fs::read_to_string(sf).ok())
        .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
        .and_then(|s| s.cache_max_mb)
        .unwrap_or(DEFAULT_CACHE_MAX_MB);
    Ok(get_cache_stats(cache_dir, max_mb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_loads_legacy_and_defaults_cache_max_mb() {
        let dir = std::env::temp_dir().join(format!("audion_paths_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = AppPaths::resolve(Some(dir.clone())).unwrap();
        let legacy = r#"{"vault_roots":[],"exports_dir":"","provider":"claude-code"}"#;
        std::fs::write(&paths.settings_file, legacy).unwrap();
        let loaded = Settings::load(&paths);
        assert_eq!(loaded.cache_max_mb, Some(6144));
        assert_eq!(loaded.audio_output_device, None);
        assert_eq!(loaded.provider, "claude-code");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
