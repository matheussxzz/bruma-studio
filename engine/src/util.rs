use anyhow::Result;
use std::path::Path;

/// Escrita atômica: grava em arquivo temporário e renomeia (evita leitura de JSON pela metade).
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    // O número do processo evita que Studio, Encoder e MCP escrevam no mesmo temporário.
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    // Uma escrita por vez no processo, com novas tentativas quando outro programa segura o arquivo.
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut wait = 10;
    loop {
        let done = std::fs::File::create(&tmp)
            .and_then(|mut file| std::io::Write::write_all(&mut file, data).and_then(|_| file.sync_all()))
            .and_then(|_| std::fs::rename(&tmp, path));
        match done {
            Ok(()) => return Ok(()),
            Err(error) if wait > 320 => {
                let _ = std::fs::remove_file(&tmp);
                return Err(error.into());
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(wait)),
        }
        wait *= 2;
    }
}

pub fn now_iso() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

pub fn fmt_hms(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

pub fn fmt_ms(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// "4h", "4h30", "0h05"
pub fn fmt_hours_short(sec: f64) -> String {
    let m = (sec.max(0.0) / 60.0).round() as u64;
    let h = m / 60;
    let mm = m % 60;
    if mm == 0 {
        format!("{}h", h)
    } else {
        format!("{}h{:02}", h, mm)
    }
}

/// minúsculas + remoção de acentos (busca PT/EN tolerante)
/// O som de uma gravação pelo nome do arquivo (sem pasta, extensão nem "(USADO)"): a
/// mesma gravação copiada em duas pastas tem a mesma chave.
pub fn sound_key(path_or_name: &str) -> String {
    let file = path_or_name.rsplit(['/', '\\']).next().unwrap_or(path_or_name);
    let name = normalize_text(file).replace("(usado)", "");
    let name = name.trim();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem).trim().to_string()
}

pub fn normalize_text(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

pub fn slugify(s: &str) -> String {
    let n = normalize_text(s);
    let mut out = String::new();
    let mut dash = false;
    for c in n.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() {
        "projeto".into()
    } else {
        t
    }
}

pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

pub fn hash_str(s: &str) -> u64 {
    let h = blake3::hash(s.as_bytes());
    let b = h.as_bytes();
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

#[inline]
pub fn db_to_lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

#[inline]
pub fn lin_to_db(x: f64) -> f64 {
    if x <= 1e-12 {
        -240.0
    } else {
        20.0 * x.log10()
    }
}

pub fn find_ffmpeg() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("AUDION_FFMPEG") {
        let p = std::path::PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    if let Some(executable) = std::env::current_exe().ok() {
        let bundled = executable.with_file_name("ffmpeg").join("ffmpeg.exe");
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["ffmpeg.exe", "ffmpeg"] {
                let c = dir.join(name);
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    let fallback = std::path::PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe");
    if fallback.exists() {
        return Some(fallback);
    }
    None
}
