//! Catálogo local de áudios VFX (Zona A — estritamente somente leitura) armazenado em SQLite.
//! Nunca expõe caminhos crus do Windows para a IA (apenas `clip_id`).

use crate::{decode, security, uniqueness, util};
use anyhow::{anyhow, Result};
use rayon::prelude::*;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use walkdir::WalkDir;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CategoryStat {
    pub category: String,
    pub count: usize,
    pub total_duration_sec: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScanSummary {
    pub total_files: usize,
    pub indexed: usize,
    pub new_files: usize,
    pub skipped: usize,
    pub categories: Vec<CategoryStat>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub current: String,
}

/// Metadados públicos (sem path) entregues para a IA e para a UI.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CatalogEntry {
    pub clip_id: String,
    pub filename: String,
    pub category: String,
    pub duration_sec: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    pub noise_floor_dbfs: f64,
    pub spectral_centroid_hz: f64,
    pub transient_density: f64,
    pub loop_suitability: f64,
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clean_zones: Option<Vec<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_sub_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_warm_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_presence_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_air_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stereo_width_est: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_clicks: Option<bool>,
}

/// Registro interno completo (inclui root + rel_path para o motor DSP resolver com `security`).
#[derive(Clone, Debug)]
pub struct CatalogRecord {
    pub entry: CatalogEntry,
    pub root_folder: String,
    pub rel_path: String,
}

/// Migração idempotente das colunas v3 em `vfx_files` via `PRAGMA table_info`.
pub fn ensure_vfx_columns(conn: &Connection) -> Result<()> {
    let mut existing = HashSet::new();
    {
        let mut stmt = conn.prepare("PRAGMA table_info(vfx_files)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in rows.flatten() {
            existing.insert(col);
        }
    }
    let cols: &[(&str, &str)] = &[
        ("clean_zones_json", "TEXT"),
        ("band_sub_db", "REAL"),
        ("band_warm_db", "REAL"),
        ("band_presence_db", "REAL"),
        ("band_air_db", "REAL"),
        ("stereo_width_est", "REAL"),
        ("has_clicks", "INTEGER"),
    ];
    for (name, ty) in cols {
        if !existing.contains(*name) {
            conn.execute(&format!("ALTER TABLE vfx_files ADD COLUMN {} {}", name, ty), [])?;
        }
    }
    Ok(())
}

pub fn init_db(db_path: &Path) -> Result<Connection> {
    if let Some(p) = db_path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        CREATE TABLE IF NOT EXISTS vfx_files (
            clip_id TEXT PRIMARY KEY,
            blake3_hash TEXT NOT NULL,
            root_folder TEXT NOT NULL,
            rel_path TEXT NOT NULL,
            filename TEXT NOT NULL,
            category TEXT NOT NULL,
            duration_sec REAL NOT NULL,
            sample_rate INTEGER NOT NULL,
            channels INTEGER NOT NULL,
            file_size INTEGER NOT NULL,
            integrated_lufs REAL NOT NULL,
            true_peak_dbtp REAL NOT NULL,
            noise_floor_dbfs REAL NOT NULL,
            spectral_centroid_hz REAL NOT NULL,
            transient_density REAL NOT NULL,
            loop_suitability REAL NOT NULL,
            tags_norm TEXT NOT NULL,
            analyzed INTEGER NOT NULL DEFAULT 0,
            indexed_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_vfx_category ON vfx_files(category);
        CREATE VIEW IF NOT EXISTS current_vfx_files AS
        SELECT f.* FROM vfx_files f
        JOIN (
            SELECT rowid, ROW_NUMBER() OVER (
                PARTITION BY replace(root_folder, char(92), '/'), replace(rel_path, char(92), '/')
                ORDER BY indexed_at DESC, rowid DESC
            ) AS position FROM vfx_files
        ) picked ON picked.rowid = f.rowid AND picked.position = 1;
        "#,
    )?;
    ensure_vfx_columns(&conn)?;
    uniqueness::init_tables(&conn)?;
    refresh_tags_once(&conn)?;
    Ok(conn)
}

/// Versão das etiquetas do acervo. A 2 (6.11.13) troca o casamento de sinônimos por
/// palavra inteira: antes "wind" dentro de "window" marcava toda gravação de janela como
/// vento, "mar" dentro de "summer" como mar, e a pasta "chuva com agua" ganhava "riacho".
/// A 3 separa nomes grudados, tira os códigos numéricos e amplia o vocabulário (`TAXONOMY`).
const TAGS_VERSION: i64 = 3;
/// Etiquetas que acompanham cada gravação. Vêm em ordem alfabética: um corte menor esconde
/// "trovao" e "window" de quem escolhe.
pub(crate) const MAX_TAGS: usize = 32;

fn refresh_tags_once(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= TAGS_VERSION {
        return Ok(());
    }
    let rows: Vec<(String, String, String, String)> = {
        let mut stmt = conn.prepare("SELECT clip_id, category, rel_path, filename FROM vfx_files")?;
        let mapped = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
        mapped.collect::<std::result::Result<_, _>>()?
    };
    let tx = conn.unchecked_transaction()?;
    for (id, category, rel, filename) in rows {
        tx.execute("UPDATE vfx_files SET tags_norm = ?1 WHERE clip_id = ?2", params![build_tags(&category, &rel, &filename), id])?;
    }
    tx.execute_batch(&format!("PRAGMA user_version = {TAGS_VERSION}"))?;
    tx.commit()?;
    Ok(())
}

fn fast_fingerprint(path: &Path) -> Result<(String, u64)> {
    let mut f = File::open(path)?;
    let meta = f.metadata()?;
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut hasher = blake3::Hasher::new();
    hasher.update(&len.to_le_bytes());
    hasher.update(&mtime.to_le_bytes());
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        hasher.update(name.as_bytes());
    }

    let mut buf = vec![0u8; 65536.min(len as usize)];
    let n1 = f.read(&mut buf)?;
    hasher.update(&buf[..n1]);

    if len > 65536 {
        let seek_pos = len.saturating_sub(65536);
        if f.seek(SeekFrom::Start(seek_pos)).is_ok() {
            let n2 = f.read(&mut buf)?;
            hasher.update(&buf[..n2]);
        }
    }
    Ok((hasher.finalize().to_hex().to_string(), len))
}

/// Vocabulário do acervo: as palavras que um nome usa (em inglês ou português) e as etiquetas
/// que elas rendem. Palavras com dois sentidos ficam de fora ou recebem uma etiqueta neutra:
/// "storm" pode não ter trovão, "metal" pode ser um balde e "crackling" descreve fogo e trovão.
const TAXONOMY: &[(&[&str], &[&str])] = &[
    // Superfície
    (&["telhado"], &["roof"]),
    (&["roof", "rooftop", "shingle", "shingles", "corrugated"], &["telhado"]),
    (&["tin", "corrugated"], &["zinco", "metal"]),
    (&["janela"], &["window", "glass", "vidro", "interior"]),
    (&["window", "windows", "skylight", "conservatory"], &["janela", "vidro", "interior"]),
    (&["glass"], &["vidro"]),
    (&["skylight"], &["claraboia"]),
    (&["conservatory", "greenhouse"], &["estufa", "vidro"]),
    (&["windshield", "windscreen"], &["parabrisa", "vidro"]),
    (&["wipers", "wiper"], &["limpador", "parabrisa"]),
    (&["barraca"], &["tent", "camping"]),
    (&["tent", "canvas", "tarp"], &["barraca", "lona"]),
    (&["awning"], &["toldo", "lona"]),
    (&["leaves", "foliage", "forest", "jungle", "bamboo"], &["folhas"]),
    (&["bamboo"], &["bambu"]),
    (&["floresta"], &["forest", "woods", "trees", "mata"]),
    (&["forest", "jungle", "rainforest"], &["floresta", "mata"]),
    (&["asphalt", "street", "pavement"], &["asfalto"]),
    (&["asfalto"], &["asphalt", "street", "pavement"]),
    (&["street"], &["rua"]),
    (&["puddle", "puddles"], &["poca"]),
    (&["gutter", "gutters", "downspout"], &["calha"]),
    (&["calha"], &["gutter"]),
    (&["eaves"], &["beiral"]),
    (&["porch", "veranda"], &["varanda"]),
    // Intensidade
    (&["fraca"], &["light", "gentle", "soft", "drizzle", "suave"]),
    (&["chuvisco"], &["drizzle", "light", "soft", "fraca"]),
    (&["drizzle", "drizzling", "mist", "sprinkle", "sprinkling"], &["chuvisco", "garoa", "fraca"]),
    (&["light", "gentle", "soft", "pitter", "patter"], &["fraca", "suave", "leve"]),
    (&["steady", "medium", "moderate"], &["moderada"]),
    (&["moderada"], &["steady", "medium"]),
    (&["steady"], &["constante"]),
    (&["forte"], &["heavy", "pouring", "hard", "intense"]),
    (&["heavy", "downpour", "pouring", "monsoon", "deluge", "torrential"], &["forte", "pesada", "intensa"]),
    // Distância e espaço
    (&["close", "intimate"], &["perto"]),
    (&["inside", "interior", "indoor", "indoors"], &["interior", "dentro"]),
    (&["cozy", "cosy"], &["aconchegante"]),
    (&["attic", "loft"], &["sotao", "interior"]),
    (&["cabana"], &["cabin", "wood", "interior"]),
    (&["cabin"], &["cabana", "madeira", "interior"]),
    (&["distant", "far"], &["distante", "longe"]),
    (&["exterior", "outdoor", "outdoors", "outside"], &["exterior", "fora"]),
    (&["valley"], &["vale", "aberto"]),
    // Trovões
    (&["trovoada", "trovoadas", "trovoes", "trovao"], &["thunder", "lightning", "trovao", "trovoes", "trovoada", "storm"]),
    (&["thunder", "thunders", "thunderstorm", "thunderclap"], &["trovao", "trovoes", "trovoada", "tempestade"]),
    (&["thunderclap", "rumble", "rumbles", "rumbling", "rolling", "crack", "boom"], &["estrondo"]),
    (&["storm", "rainstorm"], &["tempestade"]),
    // Microeventos e ambiente
    (&["chuva"], &["rain", "rainstorm"]),
    (&["rain"], &["chuva"]),
    (&["drip", "drips", "dripping", "droplet", "droplets"], &["goteira", "gota"]),
    (&["goteira"], &["drip", "dripping"]),
    (&["lareira"], &["fire", "fireplace", "crackling"]),
    (&["fire", "fireplace", "campfire", "hearth", "embers"], &["lareira", "fogo"]),
    (&["crackling", "crackle"], &["estalo"]),
    (&["vento"], &["wind", "ventania", "breeze", "gust"]),
    (&["wind", "winds", "windy", "gust", "gusts", "gusting", "breeze", "howling"], &["vento", "ventania"]),
    (&["grilos", "grilo"], &["crickets", "night", "floresta", "nature"]),
    (&["cricket", "crickets"], &["grilo", "grilos", "noite", "natureza", "floresta"]),
    (&["cicada", "cicadas"], &["cigarra"]),
    (&["owl", "owls"], &["coruja"]),
    (&["frog", "frogs", "toad", "toads"], &["sapo"]),
    (&["chime", "chimes"], &["sino"]),
    (&["train", "trains"], &["trem"]),
    (&["clock"], &["relogio"]),
    (&["natureza"], &["nature", "ambient"]),
    (&["nature"], &["natureza"]),
    (&["passaros"], &["birds", "nature"]),
    (&["bird", "birds"], &["passaros", "natureza"]),
    (&["mar"], &["ocean", "sea", "waves", "ondas"]),
    (&["agua"], &["water"]),
    (&["riacho"], &["stream", "creek", "brook", "water", "agua"]),
    (&["stream"], &["riacho", "agua", "creek"]),
    (&["meditacao"], &["meditation", "zen", "bowl", "calm"]),
    (&["calmo"], &["calm", "gentle", "soft", "peaceful"]),
];

/// Separa nomes grudados: "RainOnTinRoof02" vira "Rain On Tin Roof 02".
fn split_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut previous = ' ';
    for c in text.chars() {
        if (previous.is_lowercase() && c.is_uppercase())
            || (previous.is_alphabetic() && c.is_ascii_digit())
            || (previous.is_ascii_digit() && c.is_alphabetic())
        {
            out.push(' ');
        }
        out.push(c);
        previous = c;
    }
    out
}

fn build_tags(category: &str, rel_path: &str, filename: &str) -> String {
    let raw = util::normalize_text(&split_words(&format!("{category} {rel_path} {filename}")));
    let mut own: Vec<&str> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        // Número longo é o código da gravação no Pond5.
        .filter(|s| s.len() >= 2 && !(s.len() >= 5 && s.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    own.sort_unstable();
    own.dedup();

    // Palavras curtas só valem inteiras: "wind" não casa dentro de "window", "mar" dentro
    // de "summer", "rain" dentro de "drain". As longas também valem dentro de nomes
    // colados ("raininteriorwindowpitter" é de janela).
    let joined = own.join(" ");
    let mut tags: Vec<&str> = TAXONOMY.iter()
        .filter(|(words, _)| words.iter().any(|word| own.binary_search(word).is_ok() || (word.len() >= 6 && joined.contains(word))))
        .flat_map(|(_, extras)| extras.iter().copied())
        .collect();
    tags.extend(own);
    tags.sort_unstable();
    tags.dedup();
    tags.join(" ")
}

/// Métricas iniciais leves durante o scan (decodifica até 6s do clipe se for longo)
fn quick_acoustic_sketch(path: &Path, duration_sec: f64, category: &str) -> (f64, f64, f64, f64, f64, f64) {
    let start = if duration_sec > 10.0 { 2.0 } else { 0.0 };
    let win = duration_sec.min(5.0);
    if let Ok(samples) = decode::decode_window_stereo(path, start, win, 22050) {
        if !samples.is_empty() {
            let mut sum_sq = 0.0f64;
            let mut peak = 0.0f64;
            let mut diff_sq = 0.0f64;
            let mut block_rms = Vec::new();
            let block_len = 2205; // 100 ms
            let mut b_acc = 0.0f64;
            let mut b_cnt = 0usize;
            let mut prev = 0.0f64;
            for s in &samples {
                let m = 0.5 * (s[0] as f64 + s[1] as f64);
                sum_sq += m * m;
                let a = s[0].abs().max(s[1].abs()) as f64;
                if a > peak {
                    peak = a;
                }
                let d = m - prev;
                diff_sq += d * d;
                prev = m;

                b_acc += m * m;
                b_cnt += 1;
                if b_cnt == block_len {
                    block_rms.push((b_acc / block_len as f64).sqrt());
                    b_acc = 0.0;
                    b_cnt = 0;
                }
            }
            let rms = (sum_sq / samples.len() as f64).sqrt().max(1e-9);
            let lufs_approx = (util::lin_to_db(rms) - 0.7).clamp(-60.0, -3.0);
            let tp_db = util::lin_to_db(peak.max(1e-9)).clamp(-60.0, 0.0);

            block_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p10 = block_rms
                .get(block_rms.len() / 10)
                .copied()
                .unwrap_or(rms * 0.5)
                .max(1e-9);
            let noise_floor = util::lin_to_db(p10).clamp(-90.0, -10.0);

            // Estimativa simples de brilho (spectral centroid aproximado via derivada normalizada)
            let deriv_rms = (diff_sq / samples.len() as f64).sqrt();
            let ratio = (deriv_rms / rms).clamp(0.05, 1.8);
            let centroid = (ratio * 3200.0).clamp(180.0, 9500.0);

            let mean_b = if block_rms.is_empty() {
                rms
            } else {
                block_rms.iter().sum::<f64>() / block_rms.len() as f64
            };
            let spikes = block_rms.iter().filter(|&&r| r > mean_b * 1.8).count();
            let transient_density = (spikes as f64 / win.max(0.5)) * 60.0;

            let loop_suitability = if duration_sec >= 25.0 && transient_density < 30.0 {
                0.92
            } else if duration_sec >= 12.0 {
                0.76
            } else {
                0.25
            };

            return (
                lufs_approx,
                tp_db,
                noise_floor,
                centroid,
                transient_density,
                loop_suitability,
            );
        }
    }

    let cat_l = util::normalize_text(category);
    let is_thunder = cat_l.contains("trovo") || cat_l.contains("thunder");
    if is_thunder {
        (-22.0, -2.5, -58.0, 520.0, 45.0, 0.20)
    } else {
        (-20.0, -3.0, -48.0, 2600.0, 8.0, if duration_sec >= 20.0 { 0.85 } else { 0.45 })
    }
}

pub fn scan_vault<F: Fn(ScanProgress)+Send+Sync>(db_path:&Path,roots:&[String],on_progress:F)->Result<ScanSummary>{
    let summary=index_vault(db_path,roots,&on_progress)?;
    analyze_pending(db_path,roots,on_progress)?;
    Ok(summary)
}

pub fn index_vault<F>(db_path: &Path, roots: &[String], on_progress: F) -> Result<ScanSummary>
where
    F: Fn(ScanProgress) + Send + Sync,
{
    let mut conn = init_db(db_path)?;

    let mut candidates: Vec<(String, PathBuf, String, String)> = Vec::new();
    for root in roots {
        let root_path = Path::new(root);
        if !root_path.exists() {
            continue;
        }
        let root_c = std::fs::canonicalize(root_path).unwrap_or_else(|_| root_path.to_path_buf());
        // Total 0: ainda contando os arquivos.
        on_progress(ScanProgress { done: candidates.len(), total: 0, current: root.clone() });
        for entry in WalkDir::new(&root_c).follow_links(false).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            if !decode::is_supported_audio(p) {
                continue;
            }
            let rel = match p.strip_prefix(&root_c) {
                Ok(r) => r.to_string_lossy().into_owned(),
                Err(_) => continue,
            };
            if security::check_relative(&rel).is_err() {
                continue;
            }
            let category = Path::new(&rel)
                .components()
                .next()
                .and_then(|c| {
                    let s = c.as_os_str().to_string_lossy().into_owned();
                    if rel.contains('\\') || rel.contains('/') {
                        Some(s)
                    } else {
                        Some("raiz".into())
                    }
                })
                .unwrap_or_else(|| "raiz".into());

            candidates.push((root.clone(), p.to_path_buf(), rel, category));
        }
    }

    // Stat first: opening a Drive placeholder can trigger a remote download.
    conn.execute_batch("CREATE TABLE IF NOT EXISTS scan_stamp(id TEXT PRIMARY KEY,stamp TEXT NOT NULL)")?;
    let mut known=std::collections::HashMap::new();
    {
        let mut query=conn.prepare("SELECT root_folder,rel_path,file_size,clip_id,indexed_at,stamp FROM current_vfx_files LEFT JOIN scan_stamp ON clip_id=scan_stamp.id")?;
        let mut rows=query.query([])?;
        while let Some(row)=rows.next()? {
            known.insert((row.get::<_,String>(0)?,row.get::<_,String>(1)?),
                (row.get::<_,u64>(2)?,row.get::<_,String>(3)?,row.get::<_,String>(4)?,row.get::<_,Option<String>>(5)?));
        }
    }
    let total = candidates.len();
    let existing: HashSet<String> = {
        let mut s = HashSet::new();
        let mut stmt = conn.prepare("SELECT clip_id FROM vfx_files")?;
        for id in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
            s.insert(id);
        }
        s
    };

    let done_counter = AtomicUsize::new(0);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads((std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)).saturating_sub(2).max(2))
        .build()?;

    enum ItemResult {
        Skipped {
            clip_id: String,
            root: String,
            rel: String,
        },
        New {
            clip_id: String,
            hash: String,
            root: String,
            rel: String,
            filename: String,
            category: String,
            duration_sec: f64,
            sample_rate: u32,
            channels: u16,
            file_size: u64,
            lufs: f64,
            tp: f64,
            nf: f64,
            centroid: f64,
            td: f64,
            loop_s: f64,
            tags: String,
        },
        Failed,
    }

    let stamps=std::sync::Mutex::new(Vec::new());
    let results: Vec<ItemResult> = pool.install(|| {
        candidates
            .par_iter()
            .map(|(root, full_path, rel, category)| {
                let fname = full_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("audio")
                    .to_string();
                let n = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
                if n == 1 || n % 12 == 0 || n == total {
                    on_progress(ScanProgress {
                        done: n,
                        total,
                        current: fname.clone(),
                    });
                }

                let stamp=full_path.metadata().ok().and_then(|m|Some((m.len(),m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos())));
                if let (Some((size,at)),Some((bytes,id,date,prev)))=(stamp,known.get(&(root.clone(),rel.clone()))) {
                    let unchanged=match prev {
                        Some(old)=>*old==at.to_string(),
                        None=>chrono::DateTime::parse_from_rfc3339(date).is_ok_and(|d|at < d.timestamp().max(0) as u128*1_000_000_000),
                    };
                    if size==*bytes && at>0 && unchanged {
                        if prev.is_none(){stamps.lock().unwrap().push((id.clone(),at.to_string()));}
                        return ItemResult::Skipped{clip_id:id.clone(),root:root.clone(),rel:rel.clone()};
                    }
                }
                // Arquivo novo ou alterado: a leitura demora, então mostra qual é.
                on_progress(ScanProgress { done: n, total, current: fname.clone() });
                let Ok((hash, size)) = fast_fingerprint(full_path) else {
                    return ItemResult::Failed;
                };
                let clip_id = format!("clip_{}", &hash[..16]);
                if let Some((_,at))=stamp { stamps.lock().unwrap().push((clip_id.clone(),at.to_string())); }
                if existing.contains(&clip_id) {
                    return ItemResult::Skipped { clip_id, root: root.clone(), rel: rel.clone() };
                }
                let Ok(probe) = decode::probe_metadata(full_path) else {
                    return ItemResult::Failed;
                };
                let (lufs, tp, nf, centroid, td, loop_s) =
                    quick_acoustic_sketch(full_path, probe.duration_sec, category);
                let tags = build_tags(category, rel, &fname);

                ItemResult::New {
                    clip_id,
                    hash,
                    root: root.clone(),
                    rel: rel.clone(),
                    filename: fname,
                    category: category.clone(),
                    duration_sec: probe.duration_sec,
                    sample_rate: probe.sample_rate,
                    channels: probe.channels,
                    file_size: size,
                    lufs,
                    tp,
                    nf,
                    centroid,
                    td,
                    loop_s,
                    tags,
                }
            })
            .collect()
    });

    let mut new_files = 0usize;
    let mut skipped = 0usize;
    let now = util::now_iso();
    let tx = conn.transaction()?;
    {
        let mut ins = tx.prepare(
            "INSERT OR REPLACE INTO vfx_files
            (clip_id, blake3_hash, root_folder, rel_path, filename, category, duration_sec, sample_rate, channels, file_size,
             integrated_lufs, true_peak_dbtp, noise_floor_dbfs, spectral_centroid_hz, transient_density, loop_suitability, tags_norm, analyzed, indexed_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 0, ?18)",
        )?;
        for item in results {
            match item {
                ItemResult::Skipped { clip_id, root, rel } => {
                    skipped += 1;
                    // v5.1: o acervo mudou de lugar (ex.: do Google Drive para o PC). O clip_id vem do
                    // conteúdo, então o histórico continua valendo; só o endereço é atualizado.
                    let _ = tx.execute(
                        "UPDATE vfx_files SET root_folder = ?2, rel_path = ?3
                         WHERE clip_id = ?1 AND (root_folder != ?2 OR rel_path != ?3)",
                        params![clip_id, root, rel],
                    );
                }
                ItemResult::New {
                    clip_id,
                    hash,
                    root,
                    rel,
                    filename,
                    category,
                    duration_sec,
                    sample_rate,
                    channels,
                    file_size,
                    lufs,
                    tp,
                    nf,
                    centroid,
                    td,
                    loop_s,
                    tags,
                } => {
                    ins.execute(params![
                        clip_id,
                        hash,
                        root,
                        rel,
                        filename,
                        category,
                        duration_sec,
                        sample_rate as i64,
                        channels as i64,
                        file_size as i64,
                        lufs,
                        tp,
                        nf,
                        centroid,
                        td,
                        loop_s,
                        tags,
                        now
                    ])?;
                    new_files += 1;
                }
                ItemResult::Failed => {}
            }
        }
    }
    for (id,stamp) in stamps.into_inner().unwrap(){
        tx.execute("INSERT OR REPLACE INTO scan_stamp(id,stamp) VALUES(?1,?2)",params![id,stamp])?;
    }
    tx.commit()?;
    let categories = get_categories(db_path)?;
    let indexed: usize = categories.iter().map(|c| c.count).sum();
    Ok(ScanSummary {
        total_files: total,
        indexed,
        new_files,
        skipped,
        categories,
    })
}

pub fn analyze_pending<F:Fn(ScanProgress)+Send+Sync>(db_path:&Path,roots:&[String],on_progress:F)->Result<()> {
    let conn=init_db(db_path)?;

    conn.execute_batch("CREATE TABLE IF NOT EXISTS acoustic_v11 (clip_id TEXT PRIMARY KEY, data TEXT NOT NULL)")?;
    let mut pending=conn.prepare("SELECT clip_id,filename,root_folder FROM current_vfx_files WHERE clip_id NOT IN (SELECT clip_id FROM acoustic_v11)")?;
    let jobs=pending.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    drop(pending);
    let done=AtomicUsize::new(0);
    let workers=std::thread::available_parallelism().map_or(2,|v|v.get()/3).clamp(1,4);
    rayon::ThreadPoolBuilder::new().num_threads(workers).build()?.install(||jobs.par_iter().for_each(|(id,name,root)|{
        if roots.contains(root){
            if let Err(e)=crate::analysis::analyze_clip_detailed(db_path,roots,id){eprintln!("Análise pendente {id}: {e}");}
        }
        let n=done.fetch_add(1,Ordering::Relaxed)+1;
        on_progress(ScanProgress{done:n,total:jobs.len(),current:format!("Análise acústica · {name}")});
    }));
    Ok(())
}

pub fn get_categories(db_path: &Path) -> Result<Vec<CategoryStat>> {
    if !db_path.exists() {
        return Ok(vec![]);
    }
    let conn = init_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT category, COUNT(*), COALESCE(SUM(duration_sec), 0.0)
         FROM current_vfx_files GROUP BY category ORDER BY COUNT(*) DESC, category ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(CategoryStat {
            category: r.get(0)?,
            count: r.get::<_, i64>(1)? as usize,
            total_duration_sec: r.get(2)?,
        })
    })?;
    Ok(rows.flatten().collect())
}

fn parse_clean_zones(json: Option<String>) -> Option<Vec<[f64; 2]>> {
    json.and_then(|s| serde_json::from_str::<Vec<[f64; 2]>>(&s).ok())
}

/// Hash de conteúdo (BLAKE3) de cada clipe. O mesmo arquivo copiado em pastas
/// diferentes ganha `clip_id`s diferentes, mas o mesmo hash.
pub fn content_hashes(db_path: &Path, clip_ids: &[&str]) -> Result<std::collections::HashMap<String, String>> {
    let mut found = std::collections::HashMap::new();
    if !db_path.exists() || clip_ids.is_empty() {
        return Ok(found);
    }
    let conn = init_db(db_path)?;
    let mut stmt = conn.prepare("SELECT blake3_hash FROM vfx_files WHERE clip_id = ?1")?;
    for id in clip_ids {
        if let Ok(hash) = stmt.query_row(params![id], |row| row.get::<_, String>(0)) {
            found.insert((*id).to_string(), hash);
        }
    }
    Ok(found)
}

pub fn search_library(
    db_path: &Path,
    query: &str,
    tags: &[String],
    min_dur_s: Option<f64>,
    max_dur_s: Option<f64>,
    limit: usize,
) -> Result<Vec<CatalogEntry>> {
    search_ranked(db_path, query, tags, min_dur_s, max_dur_s, limit.clamp(1, 50))
}

/// O catálogo inteiro (sem o teto de 50 da busca), para quem faz a própria triagem.
pub fn all_entries(db_path: &Path, min_dur_s: Option<f64>) -> Result<Vec<CatalogEntry>> {
    search_ranked(db_path, "", &[], min_dur_s, None, usize::MAX)
}

thread_local! {
    /// Os áudios que a pessoa escolheu para o projeto: enquanto valem, as buscas só veem estes.
    static CHOSEN: RefCell<Option<HashSet<String>>> = const { RefCell::new(None) };
}

/// Roda `work` com o acervo reduzido a `ids` (`None`: o acervo inteiro).
pub(crate) fn limited<T>(ids: Option<HashSet<String>>, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<HashSet<String>>);
    impl Drop for Restore {
        fn drop(&mut self) { CHOSEN.replace(self.0.take()); }
    }
    let _restore = Restore(CHOSEN.replace(ids));
    work()
}

pub(crate) fn is_limited() -> bool { CHOSEN.with_borrow(Option::is_some) }

pub(crate) fn allows(clip_id: &str) -> bool {
    CHOSEN.with_borrow(|ids| ids.as_ref().is_none_or(|ids| ids.contains(clip_id)))
}

/// Gravações indexadas: ID e caminho relativo com barras normais.
pub fn indexed_files(db_path: &Path) -> Result<Vec<(String, String)>> {
    let conn = init_db(db_path)?;
    let mut stmt = conn.prepare("SELECT clip_id, replace(rel_path, char(92), '/') FROM current_vfx_files")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn search_ranked(
    db_path: &Path,
    query: &str,
    tags: &[String],
    min_dur_s: Option<f64>,
    max_dur_s: Option<f64>,
    cap: usize,
) -> Result<Vec<CatalogEntry>> {
    if !db_path.exists() {
        return Ok(vec![]);
    }
    let conn = init_db(db_path)?;
    let min_d = min_dur_s.unwrap_or(0.0);
    let max_d = max_dur_s.unwrap_or(86400.0);

    let mut q_terms: Vec<String> = util::normalize_text(query)
        .split_whitespace()
        .filter(|s| s.len() >= 2)
        .map(|s| s.to_string())
        .collect();
    for t in tags {
        for part in util::normalize_text(t).split_whitespace() {
            if part.len() >= 2 {
                q_terms.push(part.to_string());
            }
        }
    }

    let mut stmt = conn.prepare(
        "SELECT clip_id, filename, category, duration_sec, sample_rate, channels,
                integrated_lufs, true_peak_dbtp, noise_floor_dbfs, spectral_centroid_hz,
                transient_density, loop_suitability, tags_norm,
                clean_zones_json, band_sub_db, band_warm_db, band_presence_db, band_air_db,
                stereo_width_est, has_clicks
         FROM current_vfx_files
         WHERE duration_sec >= ?1 AND duration_sec <= ?2",
    )?;

    let mut scored: Vec<(i32, CatalogEntry)> = Vec::new();
    let rows = stmt.query_map(params![min_d, max_d], |r| {
        let tags_str: String = r.get(12)?;
        let clean_zones = parse_clean_zones(r.get(13)?);
        let entry = CatalogEntry {
            clip_id: r.get(0)?,
            filename: r.get(1)?,
            category: r.get(2)?,
            duration_sec: r.get(3)?,
            sample_rate: r.get::<_, i64>(4)? as u32,
            channels: r.get::<_, i64>(5)? as u16,
            integrated_lufs: r.get(6)?,
            true_peak_dbtp: r.get(7)?,
            noise_floor_dbfs: r.get(8)?,
            spectral_centroid_hz: r.get(9)?,
            transient_density: r.get(10)?,
            loop_suitability: r.get(11)?,
            tags: tags_str.split_whitespace().take(MAX_TAGS).map(|s| s.to_string()).collect(),
            clean_zones,
            band_sub_db: r.get(14)?,
            band_warm_db: r.get(15)?,
            band_presence_db: r.get(16)?,
            band_air_db: r.get(17)?,
            stereo_width_est: r.get(18)?,
            has_clicks: r.get::<_, Option<i64>>(19)?.map(|v| v != 0),
        };
        Ok((tags_str, entry))
    })?;

    for item in rows.flatten() {
        let (tags_str, entry) = item;
        if !allows(&entry.clip_id) {
            continue;
        }
        let cat_norm = util::normalize_text(&entry.category);
        let name_norm = util::normalize_text(&entry.filename);
        if q_terms.is_empty() {
            scored.push((1, entry));
            continue;
        }
        let mut score = 0i32;
        for term in &q_terms {
            if cat_norm == *term {
                score += 10;
            } else if cat_norm.contains(term) {
                score += 6;
            }
            if name_norm.contains(term) {
                score += 4;
            }
            if tags_str.contains(term) {
                score += 2;
            }
        }
        if score > 0 {
            scored.push((score, entry));
        }
    }

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.loop_suitability.partial_cmp(&a.1.loop_suitability).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.1.clip_id.cmp(&b.1.clip_id))
    });

    Ok(scored.into_iter().take(cap).map(|(_, e)| e).collect())
}

pub fn find_by_relative_path(db_path: &Path, roots: &[String], relative: &str) -> Result<CatalogEntry> {
    let relative = relative.replace('\\', "/");
    crate::security::check_relative(&relative)?;
    let conn = init_db(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT clip_id, root_folder, rel_path, blake3_hash FROM vfx_files
         WHERE replace(rel_path, char(92), '/') = ?1"
    )?;
    let mut rows = stmt.query(params![relative])?;
    let mut matches = Vec::new();
    while let Some(row) = rows.next()? {
        let root: String = row.get(1)?;
        let path: String = row.get(2)?;
        if let Ok(full_path) = security::resolve_vault_file(&root, &path, roots) {
            matches.push((full_path, row.get::<_, String>(0)?, row.get::<_, String>(3)?));
        }
    }
    let Some((full_path, clip_id, _)) = matches.first() else {
        anyhow::bail!("Gravação não indexada no acervo atual.");
    };
    let clip_id = if matches.len() == 1 {
        clip_id
    } else {
        anyhow::ensure!(matches.iter().all(|(path, _, _)| path == full_path),
            "Mais de uma gravação com o mesmo caminho em raízes diferentes do acervo.");
        // Registros antigos continuam acessíveis por ID para os projetos existentes.
        let (current_hash, _) = fast_fingerprint(full_path)?;
        matches.iter().find(|(_, _, hash)| *hash == current_hash)
            .map(|(_, id, _)| id)
            .ok_or_else(|| anyhow::anyhow!("O arquivo mudou desde a última indexação."))?
    };
    Ok(get_clip_by_id(db_path, clip_id)?.entry)
}

pub fn get_clip_by_id(db_path: &Path, clip_id: &str) -> Result<CatalogRecord> {
    let conn = init_db(db_path)?;
    let rec = conn
        .query_row(
            "SELECT clip_id, filename, category, duration_sec, sample_rate, channels,
                    integrated_lufs, true_peak_dbtp, noise_floor_dbfs, spectral_centroid_hz,
                    transient_density, loop_suitability, tags_norm, root_folder, rel_path,
                    clean_zones_json, band_sub_db, band_warm_db, band_presence_db, band_air_db,
                    stereo_width_est, has_clicks
             FROM vfx_files WHERE clip_id = ?1",
            [clip_id],
            |r| {
                let tags_str: String = r.get(12)?;
                let clean_zones = parse_clean_zones(r.get(15)?);
                Ok(CatalogRecord {
                    entry: CatalogEntry {
                        clip_id: r.get(0)?,
                        filename: r.get(1)?,
                        category: r.get(2)?,
                        duration_sec: r.get(3)?,
                        sample_rate: r.get::<_, i64>(4)? as u32,
                        channels: r.get::<_, i64>(5)? as u16,
                        integrated_lufs: r.get(6)?,
                        true_peak_dbtp: r.get(7)?,
                        noise_floor_dbfs: r.get(8)?,
                        spectral_centroid_hz: r.get(9)?,
                        transient_density: r.get(10)?,
                        loop_suitability: r.get(11)?,
                        tags: tags_str.split_whitespace().take(MAX_TAGS).map(|s| s.to_string()).collect(),
                        clean_zones,
                        band_sub_db: r.get(16)?,
                        band_warm_db: r.get(17)?,
                        band_presence_db: r.get(18)?,
                        band_air_db: r.get(19)?,
                        stereo_width_est: r.get(20)?,
                        has_clicks: r.get::<_, Option<i64>>(21)?.map(|v| v != 0),
                    },
                    root_folder: r.get(13)?,
                    rel_path: r.get(14)?,
                })
            },
        )
        .map_err(|_| anyhow!("clip_id '{}' não encontrado no catálogo", clip_id))?;
    Ok(rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_path_resolves_current_file_and_keeps_historical_id() {
        let dir = std::env::temp_dir().join(format!("audion_catalog_duplicate_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("rain.wav");
        std::fs::write(&source, b"current recording").unwrap();
        let (hash, _) = fast_fingerprint(&source).unwrap();
        let db = dir.join("duplicate.sqlite");
        let conn = init_db(&db).unwrap();
        let root = dir.to_string_lossy().into_owned();
        for (id, fingerprint, indexed_at) in [
            ("clip_1111111111111111", "old", "2026-01-01T00:00:00Z"),
            ("clip_2222222222222222", hash.as_str(), "2026-01-02T00:00:00Z"),
        ] {
            conn.execute(
                "INSERT INTO vfx_files
                 (clip_id, blake3_hash, root_folder, rel_path, filename, category, duration_sec,
                  sample_rate, channels, file_size, integrated_lufs, true_peak_dbtp, noise_floor_dbfs,
                  spectral_centroid_hz, transient_density, loop_suitability, tags_norm, indexed_at)
                 VALUES (?1, ?2, ?3, 'rain.wav', 'rain.wav', 'chuva', 5, 48000, 2, 17, -20, -3,
                         -55, 1200, 1, .8, 'rain', ?4)",
                params![id, fingerprint, root, indexed_at],
            ).unwrap();
        }
        drop(conn);

        assert_eq!(find_by_relative_path(&db, &[root], "rain.wav").unwrap().clip_id, "clip_2222222222222222");
        assert_eq!(search_library(&db, "rain", &[], None, None, 10).unwrap().len(), 1);
        assert_eq!(get_categories(&db).unwrap()[0].count, 1);
        assert!(get_clip_by_id(&db, "clip_1111111111111111").is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn idempotent_v3_migration_preserves_legacy_vfx_rows_and_reads_new_fields() {
        let dir = std::env::temp_dir().join(format!("audion_cat_mig_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("catalog.sqlite");

        // Simula tabela v2 legada sem as novas colunas v3
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE vfx_files (
                    clip_id TEXT PRIMARY KEY,
                    blake3_hash TEXT NOT NULL,
                    root_folder TEXT NOT NULL,
                    rel_path TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    category TEXT NOT NULL,
                    duration_sec REAL NOT NULL,
                    sample_rate INTEGER NOT NULL,
                    channels INTEGER NOT NULL,
                    file_size INTEGER NOT NULL,
                    integrated_lufs REAL NOT NULL,
                    true_peak_dbtp REAL NOT NULL,
                    noise_floor_dbfs REAL NOT NULL,
                    spectral_centroid_hz REAL NOT NULL,
                    transient_density REAL NOT NULL,
                    loop_suitability REAL NOT NULL,
                    tags_norm TEXT NOT NULL,
                    analyzed INTEGER NOT NULL DEFAULT 0,
                    indexed_at TEXT NOT NULL
                );
                INSERT INTO vfx_files VALUES (
                    'clip_0123456789abcdef', 'deadbeef', 'C:\\vault', 'chuva\\rain.wav',
                    'rain.wav', 'chuva', 180.0, 48000, 2, 1024,
                    -18.0, -2.0, -52.0, 2400.0, 4.0, 0.92, 'chuva rain', 0, '2026-01-01T00:00:00Z'
                );
                "#,
            )
            .unwrap();
        }

        // Duas execuções seguidas de init_db devem migrar sem erro (idempotente)
        let conn1 = init_db(&db).unwrap();
        drop(conn1);
        let conn2 = init_db(&db).unwrap();
        conn2
            .execute(
                "UPDATE vfx_files SET clean_zones_json=?1, band_sub_db=-7.5, band_warm_db=-4.2,
                 band_presence_db=-10.1, band_air_db=-14.2, stereo_width_est=0.65, has_clicks=1
                 WHERE clip_id='clip_0123456789abcdef'",
                ["[[0.0,85.0],[95.0,180.0]]"],
            )
            .unwrap();
        drop(conn2);

        let rec = get_clip_by_id(&db, "clip_0123456789abcdef").unwrap();
        assert_eq!(rec.entry.clean_zones, Some(vec![[0.0, 85.0], [95.0, 180.0]]));
        assert_eq!(rec.entry.band_sub_db, Some(-7.5));
        assert_eq!(rec.entry.band_presence_db, Some(-10.1));
        assert_eq!(rec.entry.stereo_width_est, Some(0.65));
        assert_eq!(rec.entry.has_clicks, Some(true));

        let found = search_library(&db, "chuva", &[], None, None, 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].has_clicks, Some(true));
        assert_eq!(found[0].band_air_db, Some(-14.2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stock_names_become_searchable_tags() {
        let has = |category: &str, name: &str, wanted: &[&str], refused: &[&str]| {
            let tags = build_tags(category, name, name);
            let tags: Vec<&str> = tags.split(' ').collect();
            for tag in wanted { assert!(tags.contains(tag), "{name}: falta {tag} em {tags:?}"); }
            for tag in refused { assert!(!tags.contains(tag), "{name}: sobra {tag} em {tags:?}"); }
        };
        has("", "09482716_RainOnMetalRoofHeavyLoop.wav", &["telhado", "chuva", "forte", "metal", "rain", "loop"], &["09482716", "trovao"]);
        has("", "RainOnTinRoof02.wav", &["rain", "on", "tin", "roof", "02", "telhado", "zinco"], &[]);
        has("", "084736291_rain-heavy-roof.wav", &["chuva", "forte", "telhado"], &["084736291"]);
        has("", "112233445-torrential-downpour-porch-gutter.wav", &["forte", "varanda", "calha"], &["fraca"]);
        has("", "DistantThunderclapRolling.wav", &["longe", "trovao", "estrondo"], &["lareira"]);
        has("", "gentle-rain-foliage-owl-frogs-cicada.wav", &["fraca", "folhas", "coruja", "sapo", "cigarra"], &[]);
        has("", "wipers-windshield-puddle-asphalt.wav", &["parabrisa", "poca", "asfalto"], &["janela", "vento"]);
        has("", "attic-skylight-steady-drizzle.wav", &["sotao", "janela", "moderada", "chuvisco"], &[]);
        has("chuva com agua", "summer-drain.wav", &["water"], &["riacho", "ocean", "gota"]);
    }
}
