use super::*;
use std::sync::{mpsc, OnceLock};

#[derive(Clone, serde::Serialize)]
pub struct Job {
    id: usize,
    title: String,
    folder: PathBuf,
    formats: String,
    status: String,
    percent: f64,
    message: String,
    chapters: Option<String>,
    #[serde(skip)]
    cancel: Arc<AtomicBool>,
}
static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
type Work = Box<dyn FnOnce() + Send>;
static PIPE: OnceLock<mpsc::Sender<Work>> = OnceLock::new();

#[tauri::command]
pub fn encoder_jobs() -> Vec<Job> {
    JOBS.lock().unwrap().clone()
}

#[tauri::command]
pub fn encoder_cancel(id: usize) {
    if let Some(job) = JOBS.lock().unwrap().get_mut(id) {
        if job.status == "Na fila" || job.status == "Exportando" {
            job.cancel.store(true, Ordering::Relaxed);
            job.status = if job.status == "Na fila" {
                "Cancelado"
            } else {
                "Cancelando"
            }
            .into();
            job.message.clear();
        }
    }
}
fn update(id: usize, status: &str, percent: f64, message: String) {
    let mut jobs = JOBS.lock().unwrap();
    let job = &mut jobs[id];
    if job.cancel.load(Ordering::Relaxed) && status == "Exportando" {
        return;
    }
    job.status = status.into();
    job.percent = percent;
    job.message = message;
}
pub fn enqueue(
    title: String,
    folder: PathBuf,
    formats: String,
    work: impl FnOnce(usize, Arc<AtomicBool>) + Send + 'static,
) -> Result<(), String> {
    let pipe = PIPE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Work>();
        std::thread::spawn(move || {
            for task in rx {
                task()
            }
        });
        tx
    });
    let mut jobs = JOBS.lock().unwrap();
    let id = jobs.len();
    let cancel = Arc::new(AtomicBool::new(false));
    jobs.push(Job {
        id,
        title,
        folder,
        formats,
        status: "Na fila".into(),
        percent: 0.,
        message: String::new(),
        chapters: None,
        cancel: cancel.clone(),
    });
    pipe.send(Box::new(move || {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        update(id, "Exportando", 0., "Preparando mixagem".into());
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(id, cancel))).is_err() {
            update(id, "Erro", 0., "Falha no motor de exportação".into());
        }
    }))
    .map_err(|_| "Fila indisponível".to_string())
}
pub fn progress(id: usize, p: render::ExportProgress) {
    update(id, "Exportando", p.percent, p.message)
}
pub fn finish(id: usize, done: &render::ExportDone) {
    JOBS.lock().unwrap()[id].chapters=done.chapters_text.clone();
    update(
        id,
        "Concluído",
        100.,
        format!(
            "{:.1} LUFS · {:.2} dBTP · {:.1} s",
            done.integrated_lufs, done.true_peak_dbtp, done.elapsed_sec
        ),
    )
}
pub fn fail(id: usize, cancelled: bool, error: String) {
    update(id, if cancelled { "Cancelado" } else { "Erro" }, 0., error)
}
