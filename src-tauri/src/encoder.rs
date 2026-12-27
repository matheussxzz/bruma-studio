use super::*;
use std::{
    fs,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize)]
pub struct Request {
    #[serde(default)] pub channel:String,
    #[serde(default)] pub narrative:String,
    pub title: String,
    pub slug: String,
    pub formats: String,
    pub edl: Edl,
    pub opts: ExportOptions,
    pub roots: Vec<String>,
    pub out_dir: PathBuf,
    pub cover: Option<PathBuf>,
    pub bundle: PathBuf,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    title: String,
    pub folder: PathBuf,
    formats: String,
    pub status: String,
    pub percent: f64,
    pub message: String,
    pub chapters: Option<String>,
    speed: f64,
    eta: f64,
}
struct Queue {
    dir: PathBuf,
    jobs: Mutex<Vec<Job>>,
    cancel: Mutex<Option<(String, Arc<AtomicBool>)>>,
}
fn directory(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join("Encoder")
}

pub fn standalone() -> bool {
    std::env::args().any(|v| v == "--encoder")
        || std::env::current_exe()
            .ok()
            .and_then(|p| {
                p.file_stem()
                    .map(|v| v.to_string_lossy().eq_ignore_ascii_case("Bruma Encoder"))
            })
            .unwrap_or(false)
}
/// `quiet`: não traz a janela do Encoder para a frente (fila alimentada pelo modo agente).
fn launch(paths: &AppPaths, quiet: bool) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let encoder = exe.with_file_name("Bruma Encoder.exe");
    let dir = directory(paths);
    fs::create_dir_all(&dir)?;
    if !quiet {
        fs::write(dir.join("focus"), [])?;
    }
    if let Ok(lock) = fs::File::open(dir.join("instance.lock")) {
        if lock.try_lock().is_err() {
            return Ok(());
        }
    }
    let mut cmd = Command::new(if encoder.is_file() { encoder } else { exe });
    cmd.arg("--encoder").env("BRUMA_DATA_DIR", &paths.data_dir);
    // O Windows ainda pode passar o canal do modo agente ao Encoder: quem chama deve encerrar na linha final.
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x00004000); // BELOW_NORMAL_PRIORITY_CLASS
    }
    cmd.spawn()?;
    Ok(())
}
#[tauri::command]
pub fn open_encoder(state: State<AppState>) -> Result<(), String> {
    launch(&state.paths, false).map_err(|e| e.to_string())
}
#[tauri::command]
pub fn queue_summary(state: State<AppState>) -> String {
    let dir = directory(&state.paths);
    if let Ok(lock) = fs::File::open(dir.join("instance.lock")) {
        if lock.try_lock().is_err() {
            return fs::read_to_string(dir.join("summary")).unwrap_or_default();
        }
    }
    String::new()
}
/// Reserva uma pasta nova em `out_dir` e põe a mixagem do projeto na fila. Devolve o número da tarefa.
pub fn enqueue(paths: &AppPaths, bundle: PathBuf, mut opts: ExportOptions, roots: Vec<String>, out_dir: PathBuf, quiet: bool) -> Result<String, String> {
    // Snapshot only the mix and metadata. Loading the editor here would regenerate
    // missing waveform peaks for the entire library before the job could be queued.
    let info = project::project_info_at(&bundle).map_err(|e|e.to_string())?;
    opts.loop_tail_seconds = info.loop_tail_seconds;
    let edl: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).map_err(|e|e.to_string())?)
        .map_err(|e|e.to_string())?;
    let formats=[(opts.wav,"WAV"),(opts.mp3,"MP3"),(opts.m4a,"AAC")].into_iter().filter_map(|(on,name)|on.then_some(name)).collect::<Vec<_>>().join(" + ");
    if formats.is_empty(){return Err("Selecione um formato".into())}
    std::fs::create_dir_all(&out_dir).map_err(|e|e.to_string())?;
    let mut slug=info.slug.clone();
    for index in 2.. {
        match std::fs::create_dir(out_dir.join(&slug)){
            Ok(())=>break,
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>slug=format!("{}-{index}",info.slug),
            Err(e)=>return Err(e.to_string())
        }
    }
    submit(paths, Request {channel:memory::channel(paths,&edl.project_id).map_err(|e|e.to_string())?,narrative:info.description.unwrap_or_default(),title:info.title,slug,formats,edl,opts,roots,out_dir,cover:info.image_path.map(PathBuf::from),bundle}, quiet)
}

/// Situação de uma tarefa. `None` até o Encoder ler o pedido.
pub fn job(paths: &AppPaths, id: &str) -> Option<Job> {
    let jobs: Vec<Job> = serde_json::from_slice(&fs::read(directory(paths).join("history.json")).ok()?).ok()?;
    jobs.into_iter().find(|j| j.id == id)
}

/// O Encoder segura `instance.lock` enquanto está aberto.
pub fn alive(paths: &AppPaths) -> bool {
    fs::File::open(directory(paths).join("instance.lock")).is_ok_and(|lock| lock.try_lock().is_err())
}

fn submit(paths: &AppPaths, request: Request, quiet: bool) -> Result<String, String> {
    let dir = directory(paths);
    let id = format!(
        "{}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    );
    let file = dir.join(format!("{id}.pending"));
    let bytes = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
    util::atomic_write(&file, &bytes).map_err(|e| e.to_string())?;
    if let Err(err) = launch(paths, quiet) {
        let _ = fs::remove_file(file);
        return Err(format!("Não foi possível abrir o Bruma Encoder: {err}"));
    }
    Ok(id)
}

impl Queue {
    fn save(&self, jobs: &[Job]) {
        let active: Vec<_> = jobs
            .iter()
            .filter(|j| matches!(j.status.as_str(), "Na fila" | "Exportando" | "Cancelando"))
            .collect();
        let summary = active
            .first()
            .map(|j| format!(" · {} · {}%", active.len(), j.percent as u32))
            .unwrap_or_default();
        let _ = util::atomic_write(&self.dir.join("summary"), summary.as_bytes());
        if let Ok(bytes) = serde_json::to_vec(jobs) {
            let _ = util::atomic_write(&self.dir.join("history.json"), &bytes);
        }
    }
    fn update(&self, id: &str, f: impl FnOnce(&mut Job)) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
            f(job);
            self.save(&jobs)
        }
    }
    fn scan(&self) {
        let Ok(files) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut jobs = self.jobs.lock().unwrap();
        let len = jobs.len();
        for entry in files.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) != Some("pending") {
                continue;
            }
            let id = path.file_stem().unwrap().to_string_lossy().into_owned();
            if jobs.iter().any(|j| j.id == id) {
                continue;
            }
            if let Some(req) = read_request(&path) {
                jobs.push(Job {
                    id,
                    title: req.title,
                    folder: req.out_dir.join(req.slug),
                    formats: req.formats,
                    status: "Na fila".into(),
                    percent: 0.,
                    message: "Aguardando a vez".into(),
                    chapters: None,
                    speed: 0.,
                    eta: 0.,
                });
            }
        }
        if len != jobs.len() {
            jobs.sort_by(|a, b| a.id.cmp(&b.id));
            self.save(&jobs)
        }
    }
    fn work(&self, db: &Path) {
        loop {
            self.scan();
            let flag = Arc::new(AtomicBool::new(false));
            let id = {
                let mut jobs = self.jobs.lock().unwrap();
                let Some(job) = jobs.iter_mut().find(|j| j.status == "Na fila") else {
                    drop(jobs);
                    std::thread::sleep(Duration::from_millis(350));
                    continue;
                };
                job.status = "Exportando".into();
                job.message = "Preparando mixagem".into();
                let id = job.id.clone();
                *self.cancel.lock().unwrap() = Some((id.clone(), flag.clone()));
                self.save(&jobs);
                id
            };
            let file = self.dir.join(format!("{id}.pending"));
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> anyhow::Result<_> {
                    let req = read_request(&file)
                        .ok_or_else(|| anyhow::anyhow!("Dados da tarefa indisponíveis"))?;
                    let done = render::export_project(
                        &req.edl,
                        &req.title,
                        &req.slug,
                        req.cover.as_deref(),
                        db,
                        &req.roots,
                        &req.out_dir,
                        &req.opts,
                        &flag,
                        |p| {
                            self.update(&id, |job| {
                                if job.status == "Exportando" {
                                    job.percent = p.percent.min(99.0);
                                    job.message = if p.stage == "done" {
                                        "Atualizando relatório…".into()
                                    } else {
                                        p.message
                                    };
                                    job.speed = p.speed_x;
                                    job.eta = p.eta_sec;
                                }
                            })
                        },
                    )?;
                    let _ = project::record_export_measurement(
                        &req.bundle,
                        &req.edl,
                        &done,
                        db,
                        &req.roots,
                    );
                    let saved=(||->anyhow::Result<()>{
                       let paths=AppPaths::resolve(Some(self.dir.parent().unwrap().to_owned()))?;
                       let ch=if req.channel.is_empty(){"main"}else{&req.channel};
                       let mut data=memory::snapshot(&paths,&req.edl,&req.title,&req.narrative,ch)?;
                       data["job"]=json!(id);
                       data["files"]=json!(done.files);
                       memory::durable_record(&paths,&data)?;
                       intelligence::after_change(paths);
                       Ok(())
                    })();
                    Ok((done,saved.err()))
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Falha no motor de exportação")));
            self.update(&id, |job| {
                job.speed = 0.;
                job.eta = 0.;
                match result {
                    Ok((done,issue)) => {
                        job.status = "Concluído".into();
                        job.percent = 100.;
                        job.chapters = done.chapters_text;
                        job.message = format!(
                            "{:.1} LUFS · {:.2} dBTP · {:.1} s",
                            done.integrated_lufs, done.true_peak_dbtp, done.elapsed_sec
                        );
                        if let Some(e)=issue{job.message.push_str(&format!(" · Memória pendente: {e}"))}
                    }
                    Err(e) => {
                        job.status = if flag.load(Ordering::Relaxed) {
                            "Cancelado"
                        } else {
                            "Erro"
                        }
                        .into();
                        job.message = e.to_string();
                    }
                }
            });
            *self.cancel.lock().unwrap() = None;
            let _ = fs::remove_file(file);
        }
    }
}
fn read_request(path: &Path) -> Option<Request> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
#[tauri::command]
fn encoder_jobs(q: State<Queue>) -> Vec<Job> {
    q.jobs.lock().unwrap().clone()
}
#[tauri::command]
fn encoder_cancel(id: String, q: State<Queue>) {
    q.update(&id, |job| {
        if job.status == "Na fila" {
            job.status = "Cancelado".into();
            job.message.clear();
            let _ = fs::remove_file(q.dir.join(format!("{}.pending", job.id)));
        } else if job.status == "Exportando" {
            if let Some((current, flag)) = &*q.cancel.lock().unwrap() {
                if *current == id {
                    flag.store(true, Ordering::Relaxed);
                    job.status = "Cancelando".into();
                }
            }
        }
    })
}
#[tauri::command]
fn minimize_encoder(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}
pub fn run(paths: AppPaths) {
    let dir = directory(&paths);
    fs::create_dir_all(&dir).expect("Pasta da fila");
    let lock = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(dir.join("instance.lock"))
        .expect("Fila");
    if lock.try_lock().is_err() {
        let _ = fs::write(dir.join("focus"), []);
        return;
    }
    let mut jobs: Vec<Job> = fs::read(dir.join("history.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    for job in &mut jobs {
        if matches!(job.status.as_str(), "Exportando" | "Cancelando") {
            job.status = "Interrompido".into();
            job.message = "O Encoder foi encerrado. Exporte novamente pelo Studio.".into();
        }
    }
    jobs.retain(|job| job.status != "Na fila" || dir.join(format!("{}.pending", job.id)).is_file());
    let queue = Queue {
        dir: dir.clone(),
        jobs: Mutex::new(jobs),
        cancel: Mutex::new(None),
    };
    queue.scan();
    queue.save(&queue.jobs.lock().unwrap());
    tauri::Builder::default()
        .manage(queue)
        .setup(move |app| {
            let window =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                    .title("Bruma Encoder")
                    .inner_size(940., 650.)
                    .min_inner_size(610., 400.)
                    .initialization_script("window.__BRUMA_ENCODER__=true")
                    .data_directory(paths.data_dir.join("EncoderWebView"))
                    .build()?;
            #[cfg(windows)]
            set_shell_icons(&window);
            let w = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let q = w.state::<Queue>();
                    q.scan();
                    if q.jobs.lock().unwrap().iter().any(|j| {
                        matches!(j.status.as_str(), "Na fila" | "Exportando" | "Cancelando")
                    }) {
                        api.prevent_close();
                        let _ = w.minimize();
                    }
                }
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || handle.state::<Queue>().work(&paths.catalog_db));
            std::thread::spawn(move || loop {
                if fs::remove_file(dir.join("focus")).is_ok() {
                    window.state::<Queue>().scan();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
                std::thread::sleep(Duration::from_millis(300));
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            encoder_jobs,
            encoder_cancel,
            minimize_encoder,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("Bruma Encoder");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_tracks_remaining_jobs_and_finishes_empty() {
        let dir = std::env::temp_dir().join(format!("bruma-queue-{}", std::process::id()));
        let queue = Queue {
            dir: dir.clone(),
            jobs: Mutex::new(vec![]),
            cancel: Mutex::new(None),
        };
        let job = Job {
            id: "1".into(),
            title: "Teste".into(),
            folder: dir.clone(),
            formats: "MP3".into(),
            status: "Exportando".into(),
            percent: 37.5,
            message: String::new(),
            chapters: None,
            speed: 10.,
            eta: 200.,
        };
        queue.jobs.lock().unwrap().extend([
            job.clone(),
            Job {
                id: "2".into(),
                status: "Na fila".into(),
                ..job
            },
        ]);
        queue.update("2", |j| j.status = "Cancelado".into());
        assert_eq!(
            fs::read_to_string(dir.join("summary")).unwrap(),
            " · 1 · 37%"
        );
        queue.update("1", |j| j.status = "Concluído".into());
        assert_eq!(fs::read_to_string(dir.join("summary")).unwrap(), "");
        let saved: Vec<Job> =
            serde_json::from_slice(&fs::read(dir.join("history.json")).unwrap()).unwrap();
        assert_eq!(saved[1].status, "Cancelado");
        let _ = fs::remove_dir_all(dir);
    }
}
