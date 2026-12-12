//! Cancelamento cooperativo por projeto, compartilhado pelo aplicativo e pelo MCP.
//! Uma única renomeação decide entre cancelar e começar a gravar EDL/histórico.
use anyhow::{ensure, Result};
use std::{
    cell::RefCell,
    fs::{self, File},
    path::{Path, PathBuf},
    time::Instant,
};

const PENDING: &str = ".runtime/director.pending";
const STOP: &str = ".runtime/director.cancelled";
const SAVE: &str = ".runtime/director.saving";

pub fn prepare(bundle: &Path, id: &str) -> Result<()> {
    fs::create_dir_all(bundle.join(".runtime"))?;
    fs::write(bundle.join(PENDING), id)?;
    Ok(())
}
pub fn cancelled(bundle: &Path) -> bool {
    bundle.join(STOP).is_file()
}
fn guard(bundle: &Path) -> Result<File> {
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(bundle.join(".runtime/director.lock"))?)
}

pub fn cancel(bundle: &Path, id: &str) -> Result<()> {
    let marker = bundle.join(PENDING);
    if !cancelled(bundle) {
        ensure!(
            fs::read_to_string(&marker).ok().as_deref() == Some(id),
            "A composição já entrou na gravação final ou não está ativa."
        );
        fs::rename(marker, bundle.join(STOP))
            .map_err(|_| anyhow::anyhow!("O projeto já está sendo salvo. Aguarde o editor."))?;
    }
    ensure!(
        fs::read_to_string(bundle.join(STOP))? == id,
        "O projeto ativo mudou."
    );
    // Esperar o dono também garante que os workers Rayon já saíram.
    let lock = guard(bundle)?;
    lock.lock()?;
    Ok(())
}

thread_local! {
    static CURRENT: RefCell<Option<(PathBuf,Instant)>> = const { RefCell::new(None) };
}
pub(crate) fn current() -> Option<PathBuf> {
    CURRENT.with_borrow(|s| s.as_ref().map(|v| v.0.clone()))
}

pub(crate) fn scoped<T>(bundle: Option<PathBuf>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<(PathBuf, Instant)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.replace(self.0.take());
        }
    }
    let _restore = Restore(CURRENT.replace(bundle.map(|p| (p, Instant::now()))));
    work()
}

pub fn check() -> Result<()> {
    CURRENT.with_borrow(|s| {
        if let Some((p, _)) = s {
            ensure!(!cancelled(p), "Criação cancelada");
        }
        Ok(())
    })
}

// Evita uma consulta ao sistema de arquivos por pacote de áudio.
pub(crate) fn poll() -> Result<()> {
    let due = CURRENT.with_borrow_mut(|s| {
        s.as_mut().is_some_and(|(_, last)| {
            if last.elapsed().as_millis() < 20 {
                return false;
            }
            *last = Instant::now();
            true
        })
    });
    if due {
        check()?
    }
    Ok(())
}

pub struct Worker {
    _lock: Option<File>,
    bundle: Option<PathBuf>,
}
impl Worker {
    pub fn enter(bundle: &Path) -> Result<Self> {
        if current().as_deref() == Some(bundle) || !bundle.join(PENDING).exists() {
            ensure!(!cancelled(bundle), "Criação cancelada");
            return Ok(Self {
                _lock: None,
                bundle: current(),
            });
        }
        let lock = guard(bundle)?;
        lock.try_lock()
            .map_err(|_| anyhow::anyhow!("Já existe uma criação neste projeto."))?;
        ensure!(bundle.join(PENDING).exists(), "A composição já terminou.");
        Ok(Self {
            _lock: Some(lock),
            bundle: Some(bundle.to_owned()),
        })
    }
    pub fn run<T>(&self, work: impl FnOnce() -> T) -> T {
        scoped(self.bundle.clone(), work)
    }
}
pub(crate) fn begin_save(bundle: &Path) -> Result<()> {
    if current().as_deref() == Some(bundle) {
        fs::rename(bundle.join(PENDING), bundle.join(SAVE))
            .map_err(|_| anyhow::anyhow!("Criação cancelada ou pasta indisponível."))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_is_scoped_and_waits_for_worker() {
        let p = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        prepare(&p, "a").unwrap();
        let worker = Worker::enter(&p).unwrap();
        assert!(cancel(&p, "wrong").is_err());
        let path = p.clone();
        let stop = std::thread::spawn(move || cancel(&path, "a"));
        let start = Instant::now();
        while !cancelled(&p) {
            assert!(start.elapsed().as_secs() < 5);
            std::thread::yield_now()
        }
        assert!(!stop.is_finished());
        worker.run(|| {
            assert!(check().is_err());
            assert!(begin_save(&p).is_err());
        });
        assert!(check().is_ok());
        drop(worker);
        stop.join().unwrap().unwrap();
        assert!(Worker::enter(&p).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn save_excludes_cancellation() {
        let p = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        prepare(&p, "a").unwrap();
        Worker::enter(&p).unwrap().run(|| begin_save(&p)).unwrap();
        assert!(cancel(&p, "a").is_err());
        assert!(!cancelled(&p));
        fs::remove_dir_all(p).unwrap();
    }
}
