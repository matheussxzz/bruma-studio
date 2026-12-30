//! Vídeo curto da cena: vira uma grade de quadros em ordem, que qualquer IA com visão lê como
//! uma imagem, e um quadro único, que fica como capa do projeto. A trilha de áudio é ignorada.

use audion_engine::util;
use serde::Serialize;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_SECONDS: f64 = 15.0;
/// Clipes de "15 s" costumam passar alguns quadros disso.
const SLACK: f64 = 0.5;
const CELLS: usize = 9;

#[derive(Serialize)]
pub struct SceneVideo {
    pub(crate) cover: String,
    pub(crate) sheet: String,
    seconds: f64,
    /// Explica a grade para a IA. Vai nas observações do pedido, nunca na descrição do motor.
    pub(crate) note: String,
}

#[tauri::command]
pub async fn prepare_video(path: String) -> Result<SceneVideo, String> {
    tauri::async_runtime::spawn_blocking(move || prepare(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

/// Miniatura da capa (até 640 px), guardada em cache. A capa original chega a 29 MB.
#[tauri::command]
pub async fn project_cover(path: String, state: tauri::State<'_, crate::AppState>) -> Result<String, String> {
    static WORKERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let dir = state.paths.cache_dir.join("covers");
    let source = PathBuf::from(path);
    let target = cover_path(&source, &dir)?;
    if !target.is_file() {
        let _permit = WORKERS.acquire().await.map_err(|e| e.to_string())?;
        let output = target.clone();
        tauri::async_runtime::spawn_blocking(move || make_cover(&source, &output)).await.map_err(|e| e.to_string())??;
    }
    crate::load_image_preview(target.to_string_lossy().into_owned())
}

/// O nome muda quando a imagem muda.
fn cover_path(source: &Path, dir: &Path) -> Result<PathBuf, String> {
    let extension = source.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif") {
        return Err("formato de imagem não suportado".into());
    }
    let meta = std::fs::metadata(source).map_err(|_| "imagem não encontrada".to_string())?;
    let mut hash = std::hash::DefaultHasher::new();
    (source, meta.len(), meta.modified().ok()).hash(&mut hash);
    Ok(dir.join(format!("{:016x}.jpg", hash.finish())))
}

fn make_cover(source: &Path, target: &Path) -> Result<(), String> {
    if target.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(target.parent().ok_or("Cache inválido.")?).map_err(|e| e.to_string())?;
    let part = target.with_extension(format!("{:?}.part", std::thread::current().id()).replace(['(', ')'], ""));
    let (ok, _, error) = ffmpeg(&["-v", "error", "-y", "-threads", "1", "-i", &source.to_string_lossy(), "-frames:v", "1",
        "-vf", "scale='min(640,iw)':-2", "-q:v", "3", "-f", "mjpeg", &part.to_string_lossy()])?;
    if !ok {
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    std::fs::rename(&part, target).map_err(|e| e.to_string())
}

fn pt(seconds: f64) -> String {
    format!("{seconds:.1}").replace('.', ",")
}

fn check_length(seconds: f64) -> Result<(), String> {
    if seconds <= MAX_SECONDS + SLACK {
        return Ok(());
    }
    Err(format!("O vídeo tem {} s. O limite é 15 s: corte um trecho e tente de novo.", pt(seconds)))
}

/// Duração do cabeçalho: "Duration: 00:00:12.64, start: …". Alguns arquivos não informam.
fn header_seconds(info: &str) -> Option<f64> {
    let clock = info.split("Duration: ").nth(1)?.split(',').next()?;
    clock.trim().split(':').try_fold(0.0, |total, part| Some(total * 60.0 + part.parse::<f64>().ok()?))
}

/// (instante, brilho médio) de cada quadro, na saída do filtro `metadata=print`.
fn brightness(log: &str) -> Vec<(f64, f64)> {
    let mut frames = Vec::new();
    let mut time = None;
    for line in log.lines() {
        if let Some((_, value)) = line.split_once("pts_time:") {
            time = value.trim().parse::<f64>().ok();
        } else if let Some(value) = line.strip_prefix("lavfi.signalstats.YAVG=") {
            if let (Some(t), Ok(y)) = (time.take(), value.trim().parse()) {
                frames.push((t, y));
            }
        }
    }
    frames
}

/// Quadros em que a cena inteira clareia e volta: relâmpago. Um corte ou uma lâmpada que acende
/// não volta ao brilho anterior e fica de fora.
fn flashes(frames: &[(f64, f64)]) -> Vec<usize> {
    let around = |from: f64, to: f64| {
        let values: Vec<f64> = frames.iter().filter(|(t, _)| (from..=to).contains(t)).map(|(_, y)| *y).collect();
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
    };
    let mut found: Vec<usize> = Vec::new();
    for (i, &(t, y)) in frames.iter().enumerate() {
        let (Some(before), Some(after)) = (around(t - 1.2, t - 0.5), around(t + 0.5, t + 1.2)) else { continue };
        if y < before.max(after) + 10.0 {
            continue;
        }
        match found.last_mut() {
            Some(last) if t - frames[*last].0 < 0.7 => {
                if y > frames[*last].1 {
                    *last = i;
                }
            }
            _ => found.push(i),
        }
    }
    found
}

/// Nove quadros espalhados; os dois primeiros clarões tomam o lugar do quadro mais próximo.
fn pick(total: usize, flashes: &[usize]) -> Vec<usize> {
    let mut picked: Vec<usize> = (0..CELLS).map(|i| (2 * i + 1) * total / (2 * CELLS)).collect();
    for &flash in flashes.iter().take(2) {
        if let Some(near) = picked.iter_mut().min_by_key(|n| n.abs_diff(flash)) {
            *near = flash;
        }
    }
    picked
}

fn note(seconds: f64, times: &[f64], flashes: &[f64]) -> String {
    let list = |values: &[f64]| values.iter().map(|t| pt(*t)).collect::<Vec<_>>().join("; ");
    let mut text = format!(
        "A imagem anexada vem de um vídeo de {} s: uma grade de nove quadros da mesma cena, em ordem de tempo, da esquerda para a direita e de cima para baixo, nos segundos {}. \
         É um lugar só, visto ao longo do tempo. As divisões da grade não existem na cena: não são janelas nem lugares diferentes, e a resposta não cita grade, quadros nem vídeo. \
         Compare os quadros e descubra o que muda: força e direção da chuva, vento nas plantas e nos tecidos, água que escorre ou se acumula, objetos que se movem, câmera que se aproxima ou se afasta. \
         Construa a narrativa a partir desse movimento e use pelo menos dois acontecimentos visíveis como som. O que se move no vídeo e faz som pode entrar, inclusive veículo ou animal, a menos que o pedido o exclua. \
         Se o pedido não escolher a base, a chuva principal bate numa superfície que aparece no vídeo recebendo água, como telhado, chão, folhas ou lona. Use vidro ou janela só quando o vídeo mostra a cena através de um vidro. \
         O vídeo se repete durante toda a sessão: a narrativa cobre a duração pedida, e um acontecimento pontual volta em intervalos longos e irregulares, nunca a cada volta do vídeo.",
        pt(seconds), list(times)
    );
    if !flashes.is_empty() {
        text.push_str(&format!(
            " A cena inteira clareia de repente em {} s: se for relâmpago, inclua trovão distante algum tempo depois do clarão, a menos que o pedido exclua trovões.",
            list(flashes)
        ));
    }
    text
}

pub(crate) fn ffmpeg(args: &[&str]) -> Result<(bool, String, String), String> {
    let exe = util::find_ffmpeg().ok_or("O FFmpeg do Bruma não foi encontrado. Reinstale o programa.")?;
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    crate::ai::run_process(&exe, &args, "", &std::env::temp_dir(), Duration::from_secs(120), &[])
}

/// Apaga só as pastas que este módulo criou há mais de uma semana.
fn clean_old() {
    for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(7 * 86_400));
        if old && entry.file_name().to_string_lossy().starts_with("bruma-video-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

pub(crate) fn prepare(source: &Path) -> Result<SceneVideo, String> {
    let extension = source.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !matches!(extension.as_str(), "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi") {
        return Err("Escolha um vídeo MP4, MOV, M4V, WebM, MKV ou AVI.".into());
    }
    if !source.is_absolute() || !source.is_file() {
        return Err("Vídeo não encontrado. Confira se o arquivo está disponível neste computador.".into());
    }
    let input = source.to_string_lossy();
    let (_, _, info) = ffmpeg(&["-hide_banner", "-i", &input])?;
    if let Some(seconds) = header_seconds(&info) {
        check_length(seconds)?;
    }
    let limit = format!("{}", MAX_SECONDS + 2.0);
    let (ok, log, _) = ffmpeg(&["-v", "error", "-t", &limit, "-i", &input, "-map", "0:v:0", "-vf",
        "scale=64:-2,format=yuv420p,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-",
        "-fps_mode", "passthrough", "-f", "null", "NUL"])?;
    let mut frames = brightness(&log);
    if !ok && frames.is_empty() {
        return Err("Não consegui ler imagens neste arquivo. Ele pode estar corrompido ou não ter vídeo.".into());
    }
    if frames.len() < CELLS {
        return Err("O vídeo é curto demais para analisar o movimento. Use pelo menos 1 segundo.".into());
    }
    let first = frames[0].0;
    frames.iter_mut().for_each(|frame| frame.0 -= first);
    let last = frames[frames.len() - 1].0;
    let seconds = last + last / (frames.len() - 1) as f64;
    check_length(seconds)?;

    let bright = flashes(&frames);
    let picked = pick(frames.len(), &bright);
    let middle = picked.iter().copied().filter(|n| !bright.contains(n))
        .min_by_key(|n| n.abs_diff(frames.len() / 2)).unwrap_or(picked[0]);
    clean_old();
    let dir: PathBuf = std::env::temp_dir().join(format!("bruma-video-{}", audion_engine::memory::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("Não foi possível preparar os quadros: {e}"))?;
    // O nome da capa segue o do vídeo, que serve de pista como acontece com imagens.
    let cover = dir.join(format!("{}.jpg", util::slugify(&source.file_stem().unwrap_or_default().to_string_lossy())));
    let sheet = dir.join("grade.jpg");
    let chosen = picked.iter().map(|n| format!("eq(n,{n})")).collect::<Vec<_>>().join("+");
    let grid = format!("select='{chosen}',scale=480:480:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1,tile=3x3:padding=8:color=white");
    let single = format!("select='eq(n,{middle})',scale='min(1920,iw)':-2");
    let (sheet_out, cover_out) = (sheet.to_string_lossy(), cover.to_string_lossy());
    let (ok, _, error) = ffmpeg(&["-v", "error", "-y", "-t", &limit, "-i", &input,
        "-map", "0:v:0", "-vf", &grid, "-frames:v", "1", "-q:v", "2", "-update", "1", &sheet_out,
        "-map", "0:v:0", "-vf", &single, "-frames:v", "1", "-q:v", "2", "-update", "1", &cover_out])?;
    if !ok || !sheet.is_file() || !cover.is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("Não foi possível extrair os quadros do vídeo. {}", error.lines().last().unwrap_or_default()));
    }
    let at = |indexes: &[usize]| indexes.iter().map(|n| frames[*n].0).collect::<Vec<_>>();
    Ok(SceneVideo {
        note: note(seconds, &at(&picked), &at(&bright[..bright.len().min(6)])),
        cover: cover_out.into_owned(),
        sheet: sheet_out.into_owned(),
        seconds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_limit() {
        assert_eq!(header_seconds("  Duration: 00:04:14.23, start: 0.0"), Some(254.23));
        assert_eq!(header_seconds("  Duration: N/A, start: 0.0"), None);
        assert!(check_length(15.04).is_ok());
        assert!(check_length(49.07).unwrap_err().contains("49,1 s"));
    }

    #[test]
    fn lightning_is_not_a_cut() {
        let clip = |y: &dyn Fn(usize) -> f64| (0..240).map(|i| (i as f64 / 24.0, y(i))).collect::<Vec<_>>();
        let lightning = clip(&|i| if (100..106).contains(&i) { 90.0 + i as f64 } else { 40.0 });
        assert_eq!(flashes(&lightning), vec![105]);
        assert!(flashes(&clip(&|i| if i > 100 { 120.0 } else { 40.0 })).is_empty());
        assert!(flashes(&clip(&|i| 40.0 + (i % 7) as f64)).is_empty());
        let picked = pick(240, &[105]);
        assert!(picked.contains(&105) && picked.windows(2).all(|p| p[0] < p[1]) && picked.len() == CELLS);
    }

    /// Vídeos gerados na hora pelo FFmpeg: aceito, com relâmpago, longo, só áudio e corrompido.
    #[test]
    fn prepares_real_files() {
        if util::find_ffmpeg().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("teste vídeo ção {}", audion_engine::memory::id()));
        std::fs::create_dir(&dir).unwrap();
        let make = |name: &str, args: &[&str]| {
            let path = dir.join(name);
            let out = path.to_string_lossy().into_owned();
            let mut all = vec!["-v", "error", "-y"];
            all.extend(args);
            all.push(&out);
            assert!(ffmpeg(&all).unwrap().0, "{name}");
            path
        };
        let storm = make("Chuva à noite.mp4", &["-f", "lavfi", "-i", "color=0x202020:s=320x180:r=24:d=6",
            "-vf", "eq=brightness='if(between(t,3,3.2),0.4,0)':eval=frame", "-c:v", "mpeg4"]);
        let scene = prepare(&storm).unwrap();
        assert!((scene.seconds - 6.0).abs() < 0.1 && scene.note.contains("clareia de repente em 3,"), "{}", scene.note);
        assert!(scene.cover.ends_with("chuva-a-noite.jpg") && scene.cover != scene.sheet);
        std::fs::remove_dir_all(Path::new(&scene.sheet).parent().unwrap()).unwrap();
        let long = make("longo.mp4", &["-f", "lavfi", "-i", "color=black:s=64x64:r=10:d=17", "-c:v", "mpeg4"]);
        assert!(prepare(&long).err().unwrap().contains("17,0 s"));
        let audio = make("so-audio.mp4", &["-f", "lavfi", "-i", "sine=d=3"]);
        assert!(prepare(&audio).err().unwrap().contains("não ter vídeo"));
        let broken = dir.join("quebrado.mp4");
        std::fs::write(&broken, b"nada").unwrap();
        assert!(prepare(&broken).is_err() && prepare(&dir.join("x.txt")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cover_is_small_cached_and_follows_the_image() {
        let dir = std::env::temp_dir().join(format!("bruma-capa-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("frame à noite.png");
        let paint = |size: &str| assert!(ffmpeg(&["-v", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc=s={size}"), "-frames:v", "1", &source.to_string_lossy()]).unwrap().0);
        paint("2944x1648");
        let first = cover_path(&source, &dir.join("covers")).unwrap();
        make_cover(&source, &first).unwrap();
        assert!(ffmpeg(&["-hide_banner", "-i", &first.to_string_lossy()]).unwrap().2.contains("640x358"));
        assert_eq!(cover_path(&source, &dir.join("covers")).unwrap(), first);
        paint("300x200");
        let second = cover_path(&source, &dir.join("covers")).unwrap();
        assert_ne!(second, first);
        make_cover(&source, &second).unwrap();
        assert!(ffmpeg(&["-hide_banner", "-i", &second.to_string_lossy()]).unwrap().2.contains("300x200"));
        std::fs::write(&source, b"nada").unwrap();
        let broken = cover_path(&source, &dir.join("covers")).unwrap();
        assert!(make_cover(&source, &broken).is_err() && !broken.exists());
        assert!(cover_path(&dir.join("x.exe"), &dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Vídeos reais (BRUMA_VIDEOS, separados por |); com BRUMA_MODELO, escreve também a narrativa.
    #[test]
    #[ignore = "usa vídeos do computador e, se pedido, uma conta de IA"]
    fn real_videos() {
        for path in std::env::var("BRUMA_VIDEOS").unwrap().split('|') {
            match prepare(Path::new(path)) {
                Err(error) => println!("RECUSADO {path}: {error}"),
                Ok(scene) => {
                    println!("OK {path}: {:.2} s\n{}\n{}\n{}", scene.seconds, scene.cover, scene.sheet, scene.note);
                    let Ok(model) = std::env::var("BRUMA_MODELO") else { continue };
                    let paths = audion_engine::paths::AppPaths::resolve(None).unwrap();
                    let request = serde_json::json!({ "path": scene.sheet, "model": model, "seconds": 36000, "previous": "", "references": [],
                        "notes": format!("{} Idioma do título: Português.", scene.note) });
                    println!("{}", crate::direction::draft(&paths, &request).unwrap()["narrativa"].as_str().unwrap());
                }
            }
        }
    }
}
