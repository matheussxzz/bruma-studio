use super::*;
use std::{
    fs,
    sync::OnceLock,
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
    /// O pedido continua guardado e pode voltar à fila.
    #[serde(default)]
    retry: bool,
}
impl Job {
    fn active(&self) -> bool {
        matches!(self.status.as_str(), "Na fila" | "Exportando" | "Cancelando")
    }
}
const HISTORY_LIMIT: usize = 150;
/// A ordem de `jobs` é a ordem da fila.
struct Queue {
    dir: PathBuf,
    jobs: Mutex<Vec<Job>>,
    cancel: Mutex<Option<(String, Arc<AtomicBool>)>>,
    /// Só segura o próximo trabalho e não sobrevive ao fechamento do Encoder.
    paused: AtomicBool,
    max_threads: std::sync::atomic::AtomicUsize,
    app: OnceLock<tauri::AppHandle>,
}
#[derive(Clone, Serialize)]
struct Snapshot {
    jobs: Vec<Job>,
    paused: bool,
    max_threads: usize,
    cores: usize,
}
fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}
/// Limita os núcleos do processo inteiro; o FFmpeg aberto depois herda o limite.
fn limit_cpu(threads: usize) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessAffinityMask, SetProcessAffinityMask};
        let (mut current, mut system) = (0usize, 0usize);
        // SAFETY: o identificador do próprio processo é sempre válido e as saídas são locais.
        unsafe {
            GetProcessAffinityMask(GetCurrentProcess(), &mut current, &mut system).map_err(|e| e.to_string())?;
            let mask = (0..usize::BITS).map(|bit| 1usize << bit).filter(|bit| system & bit != 0)
                .take(threads.max(1)).fold(0, |mask, bit| mask | bit);
            SetProcessAffinityMask(GetCurrentProcess(), mask).map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(windows))]
    let _ = threads;
    Ok(())
}
/// Aviso nativo do Windows. O som fica por conta da janela, que tem um ajuste para ele.
#[cfg(windows)]
fn notify(app: &tauri::AppHandle, title: &str, text: &str) {
    use windows::Win32::UI::{
        Shell::{Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_NOSOUND, NIIF_USER, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW},
        WindowsAndMessaging::{SendMessageW, HICON, ICON_BIG, WM_GETICON},
    };
    fn put<const N: usize>(field: &mut [u16; N], text: &str) {
        for (slot, unit) in field[..N - 1].iter_mut().zip(text.encode_utf16()) { *slot = unit; }
    }
    let Some(window) = app.get_webview_window("main") else { return };
    let Ok(hwnd) = window.hwnd() else { return };
    let (title, text) = (title.to_owned(), text.to_owned());
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = windows::Win32::Foundation::HWND(hwnd as *mut _);
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_INFO, dwInfoFlags: NIIF_USER | NIIF_NOSOUND, ..Default::default() };
        put(&mut data.szTip, "Bruma Encoder");
        put(&mut data.szInfoTitle, &title);
        put(&mut data.szInfo, &text);
        // SAFETY: a janela vive enquanto o Encoder está aberto e `data` está preenchida acima.
        unsafe {
            data.hIcon = HICON(SendMessageW(hwnd, WM_GETICON, Some(windows::Win32::Foundation::WPARAM(ICON_BIG as usize)), None).0 as *mut _);
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                std::thread::sleep(Duration::from_secs(12));
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            }
        }
    });
}
#[cfg(not(windows))]
fn notify(_: &tauri::AppHandle, _: &str, _: &str) {}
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
#[tauri::command(async)]
pub fn queue_summary(state: State<AppState>) -> String {
    let dir = directory(&state.paths);
    if let Ok(lock) = fs::File::open(dir.join("instance.lock")) {
        if lock.try_lock().is_err() {
            return fs::read_to_string(dir.join("summary")).unwrap_or_default();
        }
    }
    String::new()
}
/// Originalidade da mixagem salva, medida agora: outro vídeo pode ter sido publicado depois do relatório.
pub fn originality(paths: &AppPaths, bundle: &Path) -> Result<audion_engine::creative::OriginalityReport, String> {
    let edl: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json")).map_err(|e|e.to_string())?)
        .map_err(|e|e.to_string())?;
    memory::originality_now(paths, &edl).map_err(|e|e.to_string())
}
/// Reserva uma pasta nova em `out_dir` e põe a mixagem do projeto na fila. Devolve o número da tarefa.
/// Quem chama já deve ter conferido `originality` ou recebido a confirmação da pessoa.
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
    fn new(dir: PathBuf, jobs: Vec<Job>) -> Self {
        Self { dir, jobs: Mutex::new(jobs), cancel: Mutex::new(None), paused: AtomicBool::new(false),
            max_threads: cores().into(), app: OnceLock::new() }
    }
    fn file(&self, id: &str, kind: &str) -> PathBuf {
        self.dir.join(format!("{id}.{kind}"))
    }
    /// Guarda o pedido fora da fila, para um possível reenvio.
    fn park(&self, id: &str) -> bool {
        fs::rename(self.file(id, "pending"), self.file(id, "retry")).is_ok() || self.file(id, "retry").is_file()
    }
    /// Tira do histórico e apaga o pedido; se ele ficasse, `scan` o traria de volta à fila.
    fn forget(&self, jobs: &mut Vec<Job>, mut drop_it: impl FnMut(&Job) -> bool) {
        jobs.retain(|job| {
            let drop_it = !job.active() && drop_it(job);
            if drop_it {
                let _ = fs::remove_file(self.file(&job.id, "pending"));
                let _ = fs::remove_file(self.file(&job.id, "retry"));
            }
            !drop_it
        });
    }
    fn snapshot(&self, jobs: &[Job]) -> Snapshot {
        Snapshot { jobs: jobs.to_vec(), paused: self.paused.load(Ordering::Relaxed),
            max_threads: self.max_threads.load(Ordering::Relaxed), cores: cores() }
    }
    fn retry(&self, id: &str) -> Result<(), String> {
        let mut jobs = self.jobs.lock().unwrap();
        let index = jobs.iter().position(|j| j.id == id && !j.active()).ok_or("Esta tarefa não pode ser reenviada.")?;
        fs::rename(self.file(id, "retry"), self.file(id, "pending"))
            .map_err(|_| "O pedido desta tarefa não está mais guardado. Exporte de novo pelo Studio.")?;
        let mut job = jobs.remove(index);
        job.status = "Na fila".into();
        job.message = "Aguardando a vez".into();
        (job.percent, job.retry) = (0., false);
        jobs.push(job);
        self.save(&mut jobs);
        Ok(())
    }
    /// `direction` negativo sobe na fila; positivo desce.
    fn shift(&self, id: &str, direction: i32) {
        let mut jobs = self.jobs.lock().unwrap();
        let queue: Vec<usize> = (0..jobs.len()).filter(|&i| jobs[i].status == "Na fila").collect();
        let Some(at) = queue.iter().position(|&i| jobs[i].id == id) else { return };
        let Some(&other) = at.checked_add_signed(direction.signum() as isize).and_then(|to| queue.get(to)) else { return };
        jobs.swap(queue[at], other);
        self.save(&mut jobs);
    }
    fn save(&self, jobs: &mut Vec<Job>) {
        let mut extra = jobs.len().saturating_sub(HISTORY_LIMIT);
        self.forget(jobs, |_| extra > 0 && { extra -= 1; true });
        let active: Vec<_> = jobs.iter().filter(|j| j.active()).collect();
        let mut summary = active
            .first()
            .map(|j| format!(" · {} · {}%", active.len(), j.percent as u32))
            .unwrap_or_default();
        if !summary.is_empty() && self.paused.load(Ordering::Relaxed) {
            summary.push_str(" · pausada");
        }
        let _ = util::atomic_write(&self.dir.join("summary"), summary.as_bytes());
        if let Ok(bytes) = serde_json::to_vec(jobs) {
            let _ = util::atomic_write(&self.dir.join("history.json"), &bytes);
        }
        if let Some(app) = self.app.get() {
            let _ = app.emit("encoder-jobs-updated", self.snapshot(jobs));
        }
    }
    fn update(&self, id: &str, f: impl FnOnce(&mut Job)) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == id) {
            f(job);
            self.save(&mut jobs)
        }
    }
    fn scan(&self) {
        let Ok(files) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut jobs = self.jobs.lock().unwrap();
        let mut new = Vec::new();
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
                new.push(Job {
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
                    retry: false,
                });
            }
        }
        if !new.is_empty() {
            new.sort_by(|a, b| a.id.cmp(&b.id));
            jobs.append(&mut new);
            self.save(&mut jobs)
        }
    }
    fn work(&self, db: &Path) {
        // O Encoder é outro processo: sem isto, os `.wav` da pasta IRs não valeriam na exportação.
        if let Some(data) = self.dir.parent() {
            audion_engine::convolution::set_ir_dir(data.join("IRs"));
        }
        loop {
            let flag = Arc::new(AtomicBool::new(false));
            let id = {
                let mut jobs = self.jobs.lock().unwrap();
                let paused = self.paused.load(Ordering::Relaxed);
                let Some(job) = jobs.iter_mut().find(|j| !paused && j.status == "Na fila") else {
                    drop(jobs);
                    std::thread::sleep(Duration::from_millis(350));
                    continue;
                };
                job.status = "Exportando".into();
                job.message = "Preparando mixagem".into();
                let id = job.id.clone();
                *self.cancel.lock().unwrap() = Some((id.clone(), flag.clone()));
                self.save(&mut jobs);
                id
            };
            let file = self.file(&id, "pending");
            let shown = Mutex::new((String::new(), std::time::Instant::now()));
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> anyhow::Result<_> {
                    let req = read_request(&file)
                        .ok_or_else(|| anyhow::anyhow!("Dados da tarefa indisponíveis"))?;
                    // Antes do áudio: depois dele, uma cópia longa atrasaria o registro da obra no histórico.
                    let missing = if req.opts.copy_sources {
                        let dir = req.out_dir.join(&req.slug).join(audion_engine::sources::FOLDER);
                        match audion_engine::sources::copy(&req.edl, db, &req.roots, &dir, &flag, |message| self.update(&id, |job| {
                            if job.status == "Exportando" { job.message = message; }
                        })) {
                            Ok(missing) => missing,
                            Err(error) if flag.load(Ordering::Relaxed) => return Err(error),
                            Err(error) => vec![error.to_string()],
                        }
                    } else { Vec::new() };
                    let mut done = render::export_project(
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
                            let mut shown = shown.lock().unwrap();
                            if shown.0 == p.stage && shown.1.elapsed() < Duration::from_millis(250) {
                                return;
                            }
                            *shown = (p.stage.clone(), std::time::Instant::now());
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
                    if !missing.is_empty() {
                        self.log(&format!("{id}: áudios usados não copiados: {}", missing.join("; ")));
                        done.warnings.push(format!("Áudios usados não copiados: {}", missing.join("; ")));
                    }
                    match project::record_export_measurement(&req.bundle, &req.edl, &done, db, &req.roots) {
                        Ok(true) => {}
                        Ok(false) => done.warnings.push("Medição não gravada no relatório: o projeto mudou depois do envio ou está sem relatório".into()),
                        Err(error) => {
                            self.log(&format!("{id}: medição não gravada em {}: {error:#}", req.bundle.display()));
                            done.warnings.push(format!("Medição não gravada no relatório do projeto: {error}"));
                        }
                    }
                    let ch=if req.channel.is_empty(){"main"}else{&req.channel};
                    let published=AppPaths::resolve(Some(self.dir.parent().unwrap().to_owned()))
                        .and_then(|paths|memory::publish_export(&paths,&req.title,&req.edl,ch,&done.fingerprint));
                    let saved=(||->anyhow::Result<()>{
                       let paths=AppPaths::resolve(Some(self.dir.parent().unwrap().to_owned()))?;
                       let mut data=memory::snapshot(&paths,&req.edl,&req.title,&req.narrative,ch)?;
                       data["job"]=json!(id);
                       data["files"]=json!(done.files);
                       memory::durable_record(&paths,&data)?;
                       intelligence::after_change(paths);
                       Ok(())
                    })();
                    Ok((done,published.and(saved).err()))
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Falha no motor de exportação")));
            // Antes de mudar o estado: quem clicar em Reenviar já encontra o pedido no lugar.
            let kept = if result.is_ok() { let _ = fs::remove_file(&file); false } else { self.park(&id) };
            let mut ended = None;
            self.update(&id, |job| {
                job.retry = kept;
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
                        for warning in &done.warnings{job.message.push_str(&format!(" · {warning}"))}
                        if let Some(e)=issue{job.message.push_str(&format!(" · Memória pendente: {e:#}"))}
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
                ended = Some(job.clone());
            });
            *self.cancel.lock().unwrap() = None;
            if let (Some(app), Some(job)) = (self.app.get(), ended.filter(|j| j.status != "Cancelado")) {
                let title = if job.status == "Erro" { "A exportação falhou" } else { "Exportação concluída" };
                notify(app, title, &job.title);
            }
        }
    }
    fn log(&self, line: &str) {
        use std::io::Write;
        eprintln!("{line}");
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(self.dir.join("encoder.log")) {
            let _ = writeln!(file, "{} {line}", util::now_iso());
        }
    }
}
fn read_request(path: &Path) -> Option<Request> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
#[tauri::command]
fn encoder_jobs(q: State<Queue>) -> Snapshot {
    q.snapshot(&q.jobs.lock().unwrap())
}
#[tauri::command]
fn encoder_retry(id: String, q: State<Queue>) -> Result<(), String> {
    q.retry(&id)
}
#[tauri::command]
fn encoder_move(id: String, direction: i32, q: State<Queue>) {
    q.shift(&id, direction)
}
#[tauri::command]
fn encoder_set_paused(paused: bool, q: State<Queue>) {
    q.paused.store(paused, Ordering::Relaxed);
    q.save(&mut q.jobs.lock().unwrap());
}
#[tauri::command]
fn encoder_clear_history(q: State<Queue>) {
    let mut jobs = q.jobs.lock().unwrap();
    q.forget(&mut jobs, |job| job.status == "Concluído");
    q.save(&mut jobs);
}
#[tauri::command]
fn encoder_set_max_threads(n: usize, q: State<Queue>) -> Result<(), String> {
    let n = n.clamp(1, cores());
    limit_cpu(n)?;
    q.max_threads.store(n, Ordering::Relaxed);
    q.save(&mut q.jobs.lock().unwrap());
    util::atomic_write(&q.dir.join("max_threads"), n.to_string().as_bytes()).map_err(|e| e.to_string())
}
#[tauri::command]
fn encoder_cancel(id: String, q: State<Queue>) {
    q.update(&id, |job| {
        if job.status == "Na fila" {
            job.status = "Cancelado".into();
            job.message.clear();
            job.retry = q.park(&job.id);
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
    jobs.retain(|job| job.status != "Na fila" || dir.join(format!("{}.pending", job.id)).is_file());
    let queue = Queue::new(dir.clone(), vec![]);
    for job in &mut jobs {
        if matches!(job.status.as_str(), "Exportando" | "Cancelando") {
            job.status = "Interrompido".into();
            job.retry = queue.park(&job.id);
            job.message = if job.retry { "O Encoder foi encerrado. Clique em Reenviar para recomeçar." }
                else { "O Encoder foi encerrado. Exporte novamente pelo Studio." }.into();
        }
    }
    *queue.jobs.lock().unwrap() = jobs;
    if let Some(n) = fs::read_to_string(dir.join("max_threads")).ok().and_then(|v| v.trim().parse::<usize>().ok()) {
        let n = n.clamp(1, cores());
        match limit_cpu(n) {
            Ok(()) => queue.max_threads.store(n, Ordering::Relaxed),
            Err(error) => queue.log(&format!("limite de CPU não aplicado: {error}")),
        }
    }
    queue.scan();
    queue.save(&mut queue.jobs.lock().unwrap());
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
                    // Pausada e sem nada exportando, pode fechar: os pedidos ficam guardados.
                    let paused = q.paused.load(Ordering::Relaxed);
                    if q.jobs.lock().unwrap().iter().any(|j| j.active() && !(paused && j.status == "Na fila")) {
                        api.prevent_close();
                        let _ = w.minimize();
                    }
                }
            });
            let handle = app.handle().clone();
            let _ = app.state::<Queue>().app.set(handle.clone());
            std::thread::spawn(move || handle.state::<Queue>().work(&paths.catalog_db));
            std::thread::spawn(move || loop {
                // Aqui, e não na exportação: um pedido novo aparece mesmo com outro em andamento.
                window.state::<Queue>().scan();
                if fs::remove_file(dir.join("focus")).is_ok() {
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
            encoder_retry,
            encoder_move,
            encoder_set_paused,
            encoder_clear_history,
            encoder_set_max_threads,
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
        let queue = Queue::new(dir.clone(), vec![]);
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
            retry: false,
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

    fn job(id: &str, status: &str) -> Job {
        Job { id: id.into(), title: id.into(), folder: PathBuf::new(), formats: "MP3".into(), status: status.into(),
            percent: 40., message: String::new(), chapters: None, speed: 0., eta: 0., retry: false }
    }
    fn queue(name: &str, jobs: Vec<Job>) -> Queue {
        let dir = std::env::temp_dir().join(format!("bruma-queue-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Queue::new(dir, jobs)
    }
    fn ids(q: &Queue) -> Vec<String> {
        q.jobs.lock().unwrap().iter().map(|j| j.id.clone()).collect()
    }

    #[test]
    fn history_keeps_150_with_every_active_job() {
        let mut jobs = vec![job("primeira", "Na fila")];
        jobs.extend((0..200).map(|i| job(&format!("h{i}"), "Concluído")));
        jobs.push(job("agora", "Exportando"));
        let q = queue("limite", jobs);
        // Um pedido que sobrou no disco não pode voltar à fila depois de sair do histórico.
        fs::write(q.file("h0", "pending"), b"{}").unwrap();
        q.update("agora", |j| j.percent = 50.);
        let saved: Vec<Job> = serde_json::from_slice(&fs::read(q.dir.join("history.json")).unwrap()).unwrap();
        assert_eq!(saved.len(), HISTORY_LIMIT);
        assert_eq!((&*saved[0].id, &*saved[1].id, &*saved[149].id), ("primeira", "h52", "agora"));
        assert!(!q.file("h0", "pending").exists());

        // Só com tarefas ativas, nenhuma é descartada.
        *q.jobs.lock().unwrap() = (0..160).map(|i| job(&i.to_string(), "Na fila")).collect();
        q.update("0", |_| {});
        assert_eq!(ids(&q).len(), 160);
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn failed_job_goes_back_to_the_end_of_the_queue() {
        let q = queue("reenvio", vec![job("a", "Erro"), job("b", "Na fila"), job("c", "Concluído")]);
        assert!(q.retry("a").is_err(), "sem o pedido guardado não há o que reenviar");
        fs::write(q.file("a", "pending"), b"{}").unwrap();
        assert!(q.park("a"));
        q.retry("a").unwrap();
        assert_eq!(ids(&q), ["b", "c", "a"]);
        assert!(q.file("a", "pending").is_file() && !q.file("a", "retry").exists());
        {
            let jobs = q.jobs.lock().unwrap();
            assert_eq!((&*jobs[2].status, jobs[2].percent), ("Na fila", 0.));
        }
        assert!(q.retry("a").is_err(), "já está na fila");
        let _ = fs::remove_dir_all(&q.dir);
    }

    #[test]
    fn reorder_moves_only_waiting_jobs() {
        let q = queue("ordem", vec![job("x", "Exportando"), job("a", "Na fila"), job("h", "Concluído"), job("b", "Na fila"), job("c", "Na fila")]);
        q.shift("c", -1);
        assert_eq!(ids(&q), ["x", "a", "h", "c", "b"]);
        q.shift("a", 1);
        assert_eq!(ids(&q), ["x", "c", "h", "a", "b"]);
        for (id, direction) in [("c", -1), ("b", 1), ("x", 1), ("h", -1)] { q.shift(id, direction); }
        assert_eq!(ids(&q), ["x", "c", "h", "a", "b"]);
        let _ = fs::remove_dir_all(&q.dir);
    }
}
