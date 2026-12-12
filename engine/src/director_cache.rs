//! Arquivos de áudio novos ficam privados até a composição confirmar a gravação.
//! O cache compartilhado anterior nunca participa da limpeza de uma tentativa.
use anyhow::Result;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug)]
pub(crate) struct Scratch {
    dir: PathBuf,
    shared: PathBuf,
}
thread_local! {
    static ACTIVE:RefCell<Option<Arc<Scratch>>> = const { RefCell::new(None) };
}

pub(crate) fn current() -> Option<Arc<Scratch>> {
    ACTIVE.with_borrow(Clone::clone)
}
pub(crate) fn scoped<T>(session: Option<Arc<Scratch>>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<Scratch>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    let _restore = Restore(ACTIVE.replace(session));
    work()
}

pub(crate) fn during<T>(cache: &Path, work: impl FnOnce() -> Result<T>) -> Result<T> {
    if crate::composition::current().is_none() || current().is_some() {
        return work();
    }
    let dir = cache.join(format!(".director-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    let session = Arc::new(Scratch {
        dir,
        shared: cache.to_owned(),
    });
    scoped(Some(session), work)
}

// A leitura dá preferência ao cache válido. A escrita nunca substitui outra sessão.
pub(crate) fn path(cache: &Path, category: &str, name: String) -> PathBuf {
    let shared = cache.join(category).join(&name);
    ACTIVE.with_borrow(|active| {
        if let Some(s) = active.as_ref().filter(|s| s.shared == cache) {
            let private = s.dir.join(category).join(&name);
            if private.exists() || !shared.is_file() {
                return private;
            }
        }
        shared
    })
}

pub(crate) fn publish() {
    if let Some(session) = ACTIVE.take() {
        for (folder, ext) in [("proxy_v3", "wav"), ("peaks", "json")] {
            let dest = session.shared.join(folder);
            let Ok(entries) = fs::read_dir(session.dir.join(folder)) else {
                continue;
            };
            if fs::create_dir_all(&dest).is_err() {
                continue;
            }
            for file in entries.flatten() {
                let path = file.path();
                if path.extension().and_then(|v| v.to_str()) != Some(ext)
                    || !file.file_type().is_ok_and(|t| t.is_file())
                {
                    continue;
                }
                let target = dest.join(file.file_name());
                if !target.exists() {
                    let _ = fs::rename(path, target);
                }
            }
        }
        let _ = crate::paths::enforce_cache_lru_limit(
            &session.shared,
            crate::decode::configured_cache_max_bytes(&session.shared),
        );
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        // Diretório exclusivo criado por create_dir com UUID local, nunca um caminho da UI.
        if self.dir.parent() != Some(self.shared.as_path()) {
            return;
        }
        for ms in [0, 30, 90, 180] {
            if ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(ms))
            }
            match fs::remove_dir_all(&self.dir) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(e) if ms == 180 => eprintln!("Limpeza do cache do Diretor: {e}"),
                _ => {}
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_is_private_until_commit_and_abort_preserves_shared() {
        let base = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(base.join("proxy_v3")).unwrap();
        let existing = base.join("proxy_v3/existing.wav");
        fs::write(&existing, b"original").unwrap();
        for save in [false, true] {
            crate::composition::scoped(Some(base.clone()), || {
                during(&base, || {
                    assert_eq!(path(&base, "proxy_v3", "existing.wav".into()), existing);
                    let temp = path(&base, "proxy_v3", "new.wav".into());
                    fs::create_dir_all(temp.parent().unwrap())?;
                    fs::write(&temp, b"new")?;
                    fs::write(temp.with_extension("wav.tmp"), b"partial")?;
                    assert!(!base.join("proxy_v3/new.wav").exists());
                    if save {
                        publish()
                    }
                    Ok(())
                })
            })
            .unwrap();
            assert_eq!(base.join("proxy_v3/new.wav").exists(), save);
            assert_eq!(fs::read(&existing).unwrap(), b"original");
            assert!(fs::read_dir(&base)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().starts_with(".director-")));
        }
        fs::remove_dir_all(base).unwrap()
    }
}
