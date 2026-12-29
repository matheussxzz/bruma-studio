//! Registro de Unicidade (`Project Uniqueness Registry`): garante que, mesmo reutilizando
//! áudios de chuva/vento/trovão em novos vídeos, a combinação multi-faixa (Jaccard),
//! assinatura de atos, sensação, seed e janelas de fatiamento sejam sempre inéditas.

use crate::edl::{Edl, TrackRole};
use crate::util;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn ensure_projects_history_columns(conn: &Connection) -> Result<()> {
    let mut existing = HashSet::new();
    {
        let mut stmt = conn.prepare("PRAGMA table_info(projects_history)")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for col in rows.flatten() {
            existing.insert(col);
        }
    }
    let cols: &[(&str, &str)] = &[
        ("sensation", "TEXT"),
        ("act_signature", "TEXT"),
        ("track_clips_json", "TEXT"),
        ("acoustic_fingerprint", "TEXT"),
    ];
    for (name, ty) in cols {
        if !existing.contains(*name) {
            conn.execute(&format!("ALTER TABLE projects_history ADD COLUMN {} {}", name, ty), [])?;
        }
    }
    Ok(())
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(conn.query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2", [table, column], |r| r.get::<_, i64>(0))? > 0)
}

/// Canal e situação de publicação. Studio, Encoder e MCP abrem o mesmo banco: a conferência,
/// as colunas e o preenchimento do histórico antigo ficam numa transação só.
fn ensure_publication_columns(conn: &Connection) -> Result<()> {
    if has_column(conn, "projects_history", "publication_status")? && has_column(conn, "used_slices", "channel_id")? {
        return Ok(());
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    if !has_column(&tx, "projects_history", "channel_id")? {
        tx.execute_batch("ALTER TABLE projects_history ADD COLUMN channel_id TEXT DEFAULT '';")?;
    }
    if !has_column(&tx, "used_slices", "channel_id")? {
        tx.execute_batch("ALTER TABLE used_slices ADD COLUMN channel_id TEXT DEFAULT '';")?;
    }
    if !has_column(&tx, "projects_history", "publication_status")? {
        tx.execute_batch("ALTER TABLE projects_history ADD COLUMN publication_status TEXT DEFAULT 'draft';")?;
        classify_projects(&tx, None)?;
    }
    tx.commit()?;
    Ok(())
}

/// O histórico anterior à coluna já bloqueava vídeos novos, então continua publicado. Só vira
/// rascunho o projeto que a memória conhece (tem canal) e que nunca passou pelo Encoder.
/// `only` limita a um projeto, para a reconstrução não mexer nos demais.
pub(crate) fn classify_projects(conn: &Connection, only: Option<&str>) -> Result<()> {
    conn.execute("UPDATE projects_history SET publication_status = 'published' WHERE ?1 IS NULL OR project_id = ?1", [only])?;
    let Some(memory) = conn.path().and_then(|p| Path::new(p).parent()?.parent().map(|d| d.join("CreativeMemory/memory.sqlite")))
        .filter(|p| p.is_file()) else { return Ok(()) };
    let memory = Connection::open_with_flags(memory, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut exported = HashSet::new();
    for row in memory.prepare("SELECT v FROM docs WHERE kind = 'mix'")?.query_map([], |r| r.get::<_, String>(0))? {
        let mix: serde_json::Value = serde_json::from_str(&row?)?;
        exported.insert(mix["project"].as_str().unwrap_or_default().to_owned());
    }
    for row in memory.prepare("SELECT k, v FROM docs WHERE kind = 'project'")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (project, channel) = row?;
        if only.is_some_and(|id| id != project) { continue; }
        set_project_channel(conn, &project, &serde_json::from_str::<String>(&channel)?)?;
        if !exported.contains(&project) {
            set_publication_status(conn, &project, false)?;
        }
    }
    Ok(())
}

pub fn set_project_channel(conn: &Connection, project_id: &str, channel_id: &str) -> Result<()> {
    conn.execute("UPDATE projects_history SET channel_id = ?2 WHERE project_id = ?1 AND channel_id IS NOT ?2", [project_id, channel_id])?;
    conn.execute("UPDATE used_slices SET channel_id = ?2 WHERE project_id = ?1 AND channel_id IS NOT ?2", [project_id, channel_id])?;
    Ok(())
}

/// Devolve `false` se o projeto ainda não está no histórico.
pub fn set_publication_status(conn: &Connection, project_id: &str, published: bool) -> Result<bool> {
    Ok(conn.execute("UPDATE projects_history SET publication_status = ?2 WHERE project_id = ?1",
        [project_id, if published { "published" } else { "draft" }])? > 0)
}

pub fn mark_project_published(conn: &Connection, project_id: &str, channel_id: &str) -> Result<()> {
    set_project_channel(conn, project_id, channel_id)?;
    anyhow::ensure!(set_publication_status(conn, project_id, true)?, "Projeto fora do histórico de originalidade.");
    Ok(())
}

pub fn is_published(conn: &Connection, project_id: &str) -> Result<bool> {
    Ok(conn.query_row("SELECT publication_status FROM projects_history WHERE project_id = ?1", [project_id],
        |r| r.get::<_, Option<String>>(0)).optional()?.flatten().as_deref() == Some("published"))
}

/// Prepara as tabelas e confere a cópia protegida. Uma falha na cópia não impede o trabalho:
/// a próxima abertura tenta de novo.
pub fn init_tables(conn: &Connection) -> Result<()> {
    create_tables(conn)?;
    if let Err(error) = protect(conn) {
        eprintln!("Histórico de originalidade sem cópia protegida: {error:#}");
    }
    Ok(())
}

/// O histórico: tabela principal (uma linha por projeto), colunas e tabelas de detalhe.
type Tables = (&'static str, &'static [&'static str]);
const HISTORY: [(Tables, &[Tables]); 2] = [
    (("projects_history", &["project_id", "video_title", "uniqueness_seed", "edl_fingerprint", "duration_sec", "created_at",
        "sensation", "act_signature", "track_clips_json", "channel_id", "publication_status", "acoustic_fingerprint"]),
     &[("used_slices", &["project_id", "source_clip_id", "track_role", "timeline_block", "source_start_sec", "source_end_sec", "channel_id"]),
       ("layer_pairings", &["project_id", "primary_clip_id", "secondary_clip_id", "wind_clip_id"])]),
    (("creative_history", &["project_id", "video_title", "created_at", "brief_json", "vector_json"]), &[]),
];

/// `vault-cache` pode ser apagada; `CreativeMemory` guarda o que não se refaz. Fora dessa
/// estrutura de pastas (bancos avulsos) não há cópia.
fn protected_file(conn: &Connection) -> Option<PathBuf> {
    let cache = Path::new(conn.path()?).parent()?;
    (cache.file_name()? == "vault-cache").then(|| cache.with_file_name("CreativeMemory").join("originality_history.sqlite"))
}

/// Iguala o catálogo e a cópia protegida: projeto que sumiu do catálogo volta, e o que mudou
/// nele atualiza a cópia. Nada no Bruma apaga projetos do histórico, então ausência é perda.
pub fn protect(conn: &Connection) -> Result<()> {
    let Some(file) = protected_file(conn).filter(|_| conn.is_autocommit()) else { return Ok(()) };
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let prepare = || -> Result<()> { create_tables(&Connection::open(&file)?) };
    if let Err(error) = prepare() {
        let damaged = matches!(error.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()),
            Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt));
        if !damaged { return Err(error); }
        // Guarda a cópia danificada ao lado e refaz a partir do catálogo.
        std::fs::rename(&file, file.with_extension(format!("danificado-{}", uuid::Uuid::new_v4())))?;
        prepare()?;
    }
    conn.execute("ATTACH DATABASE ?1 AS seguro", [file.to_string_lossy()])?;
    let result = sync_protected(conn);
    let detached = conn.execute_batch("DETACH DATABASE seguro");
    result?;
    Ok(detached?)
}

fn sync_protected(conn: &Connection) -> Result<()> {
    for ((head, columns), details) in HISTORY {
        let lost = format!("SELECT project_id FROM seguro.{head} WHERE project_id NOT IN (SELECT project_id FROM main.{head})");
        let same = columns.iter().map(|c| format!("s.{c} IS m.{c}")).collect::<Vec<_>>().join(" AND ");
        let changed = format!("SELECT project_id FROM main.{head} m WHERE NOT EXISTS (SELECT 1 FROM seguro.{head} s WHERE {same})");
        let pending: bool = conn.query_row(&format!("SELECT EXISTS({lost}) OR EXISTS({changed})"), [], |r| r.get(0))?;
        if !pending { continue; }
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        // A tabela principal vai por último: é ela que diz o que falta copiar.
        for (from, to, projects) in [("seguro", "main", &lost), ("main", "seguro", &changed)] {
            for (table, columns) in details.iter().chain([&(head, columns)]) {
                let columns = columns.join(", ");
                tx.execute_batch(&format!(
                    "CREATE TEMP TABLE pendentes AS {projects};
                     DELETE FROM {to}.{table} WHERE project_id IN (SELECT project_id FROM pendentes);
                     INSERT INTO {to}.{table} ({columns}) SELECT {columns} FROM {from}.{table} WHERE project_id IN (SELECT project_id FROM pendentes);
                     DROP TABLE pendentes;"))?;
            }
        }
        tx.commit()?;
    }
    Ok(())
}

/// Todo o histórico para o backup: (projeto, linhas de cada tabela).
pub fn export_history(conn: &Connection) -> Result<Vec<(String, serde_json::Value)>> {
    use rusqlite::types::ValueRef;
    let mut projects: std::collections::BTreeMap<String, serde_json::Map<String, serde_json::Value>> = Default::default();
    for (table, columns) in HISTORY.iter().flat_map(|(head, details)| std::iter::once(head).chain(*details)) {
        let mut stmt = conn.prepare(&format!("SELECT {} FROM {table} ORDER BY rowid", columns.join(", ")))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let mut item = serde_json::Map::new();
            for (i, column) in columns.iter().enumerate() {
                item.insert((*column).into(), match row.get_ref(i)? {
                    ValueRef::Null => serde_json::Value::Null,
                    ValueRef::Integer(n) => n.into(),
                    // Em texto: ler número decimal de JSON pode mudar o último dígito.
                    ValueRef::Real(n) => serde_json::json!({ "real": n.to_string() }),
                    ValueRef::Text(text) => std::str::from_utf8(text)?.into(),
                    ValueRef::Blob(_) => anyhow::bail!("Histórico com formato inesperado"),
                });
            }
            projects.entry(row.get(0)?).or_default().entry(*table).or_insert_with(|| serde_json::json!([]))
                .as_array_mut().expect("lista criada acima").push(item.into());
        }
    }
    Ok(projects.into_iter().map(|(id, tables)| (id, tables.into())).collect())
}

/// Traz do backup o que falta. O projeto que já está no histórico fica como está.
pub fn import_history(conn: &Connection, project_id: &str, tables: &serde_json::Value) -> Result<bool> {
    use rusqlite::types::Value as Sql;
    let mut added = false;
    for (head, details) in HISTORY {
        let exists: bool = conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {} WHERE project_id = ?1)", head.0), [project_id], |r| r.get(0))?;
        if exists || tables[head.0].as_array().is_none_or(|rows| rows.is_empty()) { continue; }
        for (table, columns) in std::iter::once(&head).chain(details) {
            let marks = vec!["?"; columns.len()].join(", ");
            let mut insert = conn.prepare(&format!("INSERT INTO {table} ({}) VALUES ({marks})", columns.join(", ")))?;
            for row in tables[*table].as_array().into_iter().flatten() {
                anyhow::ensure!(row["project_id"] == project_id, "Formato inválido");
                let values = columns.iter().map(|column| Ok(match &row[*column] {
                    serde_json::Value::Null => Sql::Null,
                    serde_json::Value::String(text) => Sql::Text(text.clone()),
                    serde_json::Value::Number(n) => Sql::Integer(n.as_i64().context("Formato inválido")?),
                    serde_json::Value::Object(real) => Sql::Real(real.get("real").and_then(|n| n.as_str()).context("Formato inválido")?.parse()?),
                    _ => anyhow::bail!("Formato inválido"),
                })).collect::<Result<Vec<_>>>()?;
                insert.execute(rusqlite::params_from_iter(values))?;
            }
        }
        added = true;
    }
    Ok(added)
}

fn create_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS projects_history (
            project_id TEXT PRIMARY KEY,
            video_title TEXT NOT NULL,
            uniqueness_seed INTEGER NOT NULL,
            edl_fingerprint TEXT NOT NULL,
            duration_sec REAL NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS used_slices (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id TEXT NOT NULL,
            source_clip_id TEXT NOT NULL,
            track_role TEXT NOT NULL,
            timeline_block TEXT NOT NULL,
            source_start_sec REAL NOT NULL,
            source_end_sec REAL NOT NULL
        );
        CREATE TABLE IF NOT EXISTS layer_pairings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id TEXT NOT NULL,
            primary_clip_id TEXT NOT NULL,
            secondary_clip_id TEXT NOT NULL,
            wind_clip_id TEXT
        );
        "#,
    )?;
    crate::creative::init_tables(conn)?;
    ensure_projects_history_columns(conn)?;
    ensure_publication_columns(conn)?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_slices_channel_clip ON used_slices(channel_id, source_clip_id);
         CREATE INDEX IF NOT EXISTS idx_history_channel_status ON projects_history(channel_id, publication_status);",
    )?;
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UniquenessReport {
    pub is_unique: bool,
    pub collision_score_pct: f64,
    pub previously_used_pairs: Vec<[String; 2]>,
    pub previously_used_slices: Vec<(String, f64, f64)>,
    pub suggestions: Vec<String>,
}

pub fn compute_act_signature(edl: &Edl) -> String {
    let dur = (edl.total_duration_sec as f64).max(1.0);
    let mut parts: Vec<String> = Vec::with_capacity(edl.tracks.len() + 2);
    parts.push(format!(
        "s={}",
        edl.sensation.as_deref().unwrap_or("default")
    ));
    parts.push(format!("m={}", edl.chapter_markers.len()));
    for trk in &edl.tracks {
        let segs_desc: Vec<String> = trk
            .segments
            .iter()
            .take(6)
            .map(|s| {
                let p0 = ((s.timeline_start_sec / dur) * 20.0).round() as i64;
                let p1 = ((s.timeline_end_sec / dur) * 20.0).round() as i64;
                format!("{}-{}", p0, p1)
            })
            .collect();
        parts.push(format!("{}:{}", trk.id, segs_desc.join(",")));
    }
    parts.join("|")
}

pub fn check_uniqueness(
    db_path: &Path,
    candidate_clips: &[String],
    slice_windows: &[[f64; 2]],
    seed: u64,
) -> Result<UniquenessReport> {
    check_uniqueness_v3(db_path, candidate_clips, slice_windows, seed, None, None)
}

pub fn check_uniqueness_v3(
    db_path: &Path,
    candidate_clips: &[String],
    slice_windows: &[[f64; 2]],
    seed: u64,
    sensation: Option<&str>,
    act_signature: Option<&str>,
) -> Result<UniquenessReport> {
    if !db_path.exists() {
        return Ok(UniquenessReport {
            is_unique: true,
            collision_score_pct: 0.0,
            previously_used_pairs: vec![],
            previously_used_slices: vec![],
            suggestions: vec!["Primeiro projeto registrado; liberdade total de fatiamento.".into()],
        });
    }
    let conn = Connection::open(db_path)?;
    init_tables(&conn)?;

    let mut used_slices = Vec::new();
    let mut matched_windows = 0usize;
    let cand_set: HashSet<String> = candidate_clips.iter().cloned().collect();

    let mut stmt = conn.prepare(
        "SELECT source_clip_id, source_start_sec, source_end_sec FROM used_slices ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, f64>(1)?,
            r.get::<_, f64>(2)?,
        ))
    })?;
    for row in rows.flatten() {
        if cand_set.contains(&row.0) {
            used_slices.push(row.clone());
            for w in slice_windows {
                if (w[0] - row.1).abs() < 4.0 && (w[1] - row.2).abs() < 4.0 {
                    matched_windows += 1;
                }
            }
        }
    }

    let mut used_pairs = Vec::new();
    let mut p_stmt = conn.prepare(
        "SELECT primary_clip_id, secondary_clip_id FROM layer_pairings ORDER BY id DESC",
    )?;
    for row in p_stmt
        .query_map([], |r| Ok([r.get::<_, String>(0)?, r.get::<_, String>(1)?]))?
        .flatten()
    {
        if cand_set.contains(&row[0]) && (!row[1].is_empty() && cand_set.contains(&row[1])) {
            used_pairs.push(row);
        }
    }

    // Similaridade multi-faixa Jaccard + sensação + assinatura de atos sobre `projects_history`
    let mut max_jaccard = 0.0f64;
    let mut matched_sensation_with_overlap = false;
    let mut matched_act_with_overlap = false;

    if !cand_set.is_empty() {
        let mut h_stmt = conn.prepare(
            "SELECT sensation, act_signature, track_clips_json FROM projects_history ORDER BY rowid DESC",
        )?;
        let h_rows = h_stmt.query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        for (hist_sens, hist_act, hist_clips_json) in h_rows.flatten() {
            let Some(raw) = hist_clips_json else { continue };
            let Ok(hist_clips) = serde_json::from_str::<Vec<String>>(&raw) else {
                continue;
            };
            let hist_set: HashSet<String> = hist_clips.into_iter().collect();
            if hist_set.is_empty() {
                continue;
            }
            let inter = cand_set.intersection(&hist_set).count() as f64;
            let union = cand_set.union(&hist_set).count().max(1) as f64;
            let jacc = inter / union;
            if jacc > max_jaccard {
                max_jaccard = jacc;
            }
            if jacc > 0.45 {
                if let (Some(s_cur), Some(s_hist)) = (sensation, hist_sens.as_deref()) {
                    if s_cur == s_hist {
                        matched_sensation_with_overlap = true;
                    }
                }
                if let (Some(a_cur), Some(a_hist)) = (act_signature, hist_act.as_deref()) {
                    if a_cur == a_hist {
                        matched_act_with_overlap = true;
                    }
                }
            }
        }
    }

    let seed_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM projects_history WHERE uniqueness_seed = ?1",
            [seed as i64],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let total_w = slice_windows.len().max(1) as f64;
    let slice_ratio = ((matched_windows as f64 / total_w).min(1.0)) * 35.0;
    let jaccard_penalty = max_jaccard * 45.0;
    let pair_penalty = if used_pairs.is_empty() { 0.0 } else { 18.0 };
    let sensation_penalty = if matched_sensation_with_overlap { 10.0 } else { 0.0 };
    let act_penalty = if matched_act_with_overlap { 12.0 } else { 0.0 };
    let seed_penalty = if seed_exists > 0 { 20.0 } else { 0.0 };

    let score = (jaccard_penalty
        + slice_ratio
        + pair_penalty
        + sensation_penalty
        + act_penalty
        + seed_penalty)
        .min(100.0);
    let score_rounded = (score * 10.0).round() / 10.0;
    let is_unique = score_rounded < 35.0;

    let mut suggestions = Vec::new();
    if max_jaccard >= 0.50 {
        suggestions.push(format!(
            "Conjunto multi-faixa com {:.0}% de sobreposição Jaccard; alterne clipes secundários ou ambientação.",
            max_jaccard * 100.0
        ));
    }
    if !used_pairs.is_empty() {
        suggestions.push(
            "Par base+secundário já utilizado antes; prefira alternar o arquivo secundário ou inverter arcos.".into(),
        );
    }
    if matched_windows > 0 {
        suggestions.push(
            "Desloque as janelas de recorte (source_start_sec / source_end_sec) em pelo menos ±6s.".into(),
        );
    }
    if matched_act_with_overlap {
        suggestions.push("Varie a duração ou transições dos atos para gerar assinatura fisiológica inédita.".into());
    }
    if seed_exists > 0 {
        suggestions.push("Gere uma nova uniqueness_seed para alterar o embaralhamento Voss 1/f.".into());
    }
    if suggestions.is_empty() {
        suggestions.push("Combinação multi-faixa 100% inédita frente ao histórico de projetos.".into());
    }

    Ok(UniquenessReport {
        is_unique,
        collision_score_pct: score_rounded,
        previously_used_pairs: used_pairs,
        previously_used_slices: used_slices.into_iter().take(12).collect(),
        suggestions,
    })
}

/// Guarda os trechos da edição atual. Um projeto publicado não muda aqui: o histórico dele é o
/// áudio que saiu, e não a edição que veio depois.
pub fn record_project_edl(db_path: &Path, title: &str, edl: &Edl) -> Result<()> {
    store_project(db_path, title, edl, None)
}

/// Guarda o que o Encoder exportou e marca como publicado. Exportar de novo soma os trechos
/// novos aos que já saíram.
pub fn record_publication(db_path: &Path, title: &str, edl: &Edl, channel_id: &str) -> Result<()> {
    store_project(db_path, title, edl, Some(channel_id))
}

/// Guarda a impressão digital do áudio exportado de um projeto que já está no histórico.
pub fn set_acoustic_fingerprint(db_path: &Path, project_id: &str, fingerprint: &str) -> Result<()> {
    let conn = Connection::open(db_path)?;
    init_tables(&conn)?;
    conn.execute("UPDATE projects_history SET acoustic_fingerprint = ?2 WHERE project_id = ?1", [project_id, fingerprint])?;
    protect(&conn)
}

/// O outro projeto exportado que soa mais parecido: semelhança de 0 a 1 e título.
pub fn closest_acoustic(db_path: &Path, project_id: &str, fingerprint: &str) -> Result<Option<(f64, String)>> {
    let conn = Connection::open(db_path)?;
    init_tables(&conn)?;
    let mut stmt = conn.prepare("SELECT acoustic_fingerprint, video_title FROM projects_history
        WHERE project_id <> ?1 AND acoustic_fingerprint <> ''")?;
    let others = stmt.query_map([project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(others.into_iter()
        .map(|(other, title)| (crate::fingerprint::compare_fingerprints(fingerprint, &other), title))
        .max_by(|a, b| a.0.total_cmp(&b.0)))
}

fn store_project(db_path: &Path, title: &str, edl: &Edl, publish_in: Option<&str>) -> Result<()> {
    let mut db = Connection::open(db_path)?;
    init_tables(&db)?;
    // Uma transação só: o histórico troca inteiro ou fica como estava.
    let conn = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let already_published = is_published(&conn, &edl.project_id)?;
    if already_published && publish_in.is_none() {
        return Ok(());
    }

    let json_bytes = serde_json::to_vec(edl)?;
    let fp = blake3::hash(&json_bytes).to_hex().to_string();

    let mut clip_set: Vec<String> = edl
        .tracks
        .iter()
        .flat_map(|t| t.segments.iter().map(|s| s.source_clip_id.clone()))
        .collect();
    clip_set.sort();
    clip_set.dedup();
    let track_clips_json = serde_json::to_string(&clip_set)?;
    let act_sig = compute_act_signature(edl);

    conn.execute(
        "INSERT OR REPLACE INTO projects_history
         (project_id, video_title, uniqueness_seed, edl_fingerprint, duration_sec, created_at, sensation, act_signature, track_clips_json, channel_id, publication_status, acoustic_fingerprint)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                 COALESCE((SELECT channel_id FROM projects_history WHERE project_id = ?1), ''),
                 COALESCE((SELECT publication_status FROM projects_history WHERE project_id = ?1), 'draft'),
                 (SELECT acoustic_fingerprint FROM projects_history WHERE project_id = ?1))",
        params![
            edl.project_id,
            title,
            edl.uniqueness_seed as i64,
            fp,
            edl.total_duration_sec as f64,
            util::now_iso(),
            edl.sensation.as_deref(),
            act_sig,
            track_clips_json,
        ],
    )?;

    if !already_published {
        conn.execute(
            "DELETE FROM used_slices WHERE project_id = ?1",
            [&edl.project_id],
        )?;
    }
    conn.execute(
        "DELETE FROM layer_pairings WHERE project_id = ?1",
        [&edl.project_id],
    )?;

    let mut primary = String::new();
    let mut secondary = String::new();
    let mut wind: Option<String> = None;

    for trk in &edl.tracks {
        let role_str = serde_json::to_string(&trk.role)?.trim_matches('"').to_string();
        for seg in &trk.segments {
            if primary.is_empty() && trk.role == TrackRole::BaseAmbience {
                primary = seg.source_clip_id.clone();
            } else if secondary.is_empty() && trk.role == TrackRole::SecondaryTexture {
                secondary = seg.source_clip_id.clone();
            } else if wind.is_none()
                && (trk.id.contains("wind") || trk.name.to_lowercase().contains("vent"))
            {
                wind = Some(seg.source_clip_id.clone());
            }

            let block = format!(
                "{}-{}",
                util::fmt_hours_short(seg.timeline_start_sec),
                util::fmt_hours_short(seg.timeline_end_sec)
            );
            conn.execute(
                "INSERT INTO used_slices (project_id, source_clip_id, track_role, timeline_block, source_start_sec, source_end_sec, channel_id)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, COALESCE((SELECT channel_id FROM projects_history WHERE project_id = ?1), '')
                 WHERE NOT EXISTS (SELECT 1 FROM used_slices WHERE project_id = ?1 AND source_clip_id = ?2 AND track_role = ?3
                     AND timeline_block = ?4 AND source_start_sec = ?5 AND source_end_sec = ?6)",
                params![
                    edl.project_id,
                    seg.source_clip_id,
                    role_str,
                    block,
                    seg.source_start_sec,
                    seg.source_end_sec
                ],
            )?;
        }
    }

    if !primary.is_empty() {
        conn.execute(
            "INSERT INTO layer_pairings (project_id, primary_clip_id, secondary_clip_id, wind_clip_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![edl.project_id, primary, secondary, wind],
        )?;
    }
    if let Some(channel) = publish_in {
        mark_project_published(&conn, &edl.project_id, channel)?;
    }
    conn.commit()?;
    protect(&db)?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::edl::{ColorToken, CrossfadeCurve, RemixMode, Segment, Track};

    pub(crate) fn make_track(id: &str, role: TrackRole, clip_id: &str, src_start: f64, src_end: f64) -> Track {
        Track {
            id: id.into(),
            name: id.into(),
            role,
            color_token: Some(ColorToken::RainBlue),
            gain_db: -2.0,
            pan: 0.0,
            mute: Some(false),
            solo: Some(false), meander: None, gain_automation: None,
            dsp_chain: None,
            segments: vec![Segment {
                edit: None, home_window_sec: None, stereo_width: None,
                playback_trim: None,
                segment_id: format!("seg_{}", id),
                source_clip_id: clip_id.into(),
                source_start_sec: src_start,
                source_end_sec: src_end,
                timeline_start_sec: 0.0,
                timeline_end_sec: 36000.0,
                remix_mode: RemixMode::AuditionSeamlessRemix,
                sub_slice_range_sec: Some([22.0, 62.0]),
                crossfade_ms: 1800,
                transition_in_crossfade_ms: None,
                crossfade_curve: Some(CrossfadeCurve::EqualPower),
                zero_crossing_snap_ms: None,
                segment_seed: None,
                slack_variation_pct: None,
                micro_pitch_cents_range: None,
                micro_gain_db_range: None,
                perlin_intensity_mod: Some(true),
                automation_points: None,
            }],
        }
    }

    pub(crate) fn make_edl(project: &str, clip: &str, from: f64, to: f64) -> Edl {
        Edl {
            schema_version: "4.0.0".into(), project_id: project.into(), uniqueness_seed: 1, total_duration_sec: 36000,
            sample_rate: 48000, target_lufs: -18.0, true_peak_max_dbtp: -1.0, cached_calibration_gain: None, sensation: None,
            tracks: vec![make_track("trk_base", TrackRole::BaseAmbience, clip, from, to)], chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None, creative_brief: None, master_automation: None, bass_mono_hz: None,
        }
    }

    #[test]
    fn finds_the_closest_sounding_video() {
        let db = tempfile_dir("acustica").join("catalog.sqlite");
        let near = format!("{}{}", "80".repeat(17), "90");
        for (id, title, print) in [("a", "Longe", "ff".repeat(18)), ("b", "Perto", near), ("c", "Sem assinatura", String::new())] {
            record_publication(&db, title, &make_edl(id, id, 0.0, 60.0), "canal").unwrap();
            set_acoustic_fingerprint(&db, id, &print).unwrap();
        }
        let mine = "80".repeat(18);
        assert!(matches!(closest_acoustic(&db, "novo", &mine).unwrap(), Some((s, t)) if t == "Perto" && s > 0.98 && s < 1.0));
        // O próprio projeto não conta, e publicar de novo não apaga a assinatura.
        record_publication(&db, "Longe", &make_edl("a", "a", 0.0, 60.0), "canal").unwrap();
        assert_eq!(closest_acoustic(&db, "b", &mine).unwrap().unwrap().1, "Longe");
    }

    fn windows(conn: &Connection, project: &str) -> Vec<(f64, f64)> {
        conn.prepare("SELECT source_start_sec, source_end_sec FROM used_slices WHERE project_id = ?1 ORDER BY 1").unwrap()
            .query_map([project], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn editing_after_publishing_keeps_what_was_published() {
        let dir = tempfile_dir("publicado");
        let db = dir.join("catalog.sqlite");
        record_project_edl(&db, "Vídeo", &make_edl("p", "clip", 0.0, 10.0)).unwrap();
        record_project_edl(&db, "Vídeo", &make_edl("p", "clip", 20.0, 30.0)).unwrap();
        let conn = Connection::open(&db).unwrap();
        assert_eq!(windows(&conn, "p"), [(20.0, 30.0)]);
        record_publication(&db, "Vídeo", &make_edl("p", "clip", 20.0, 30.0), "canal").unwrap();
        record_project_edl(&db, "Vídeo", &make_edl("p", "clip", 50.0, 60.0)).unwrap();
        assert!(is_published(&conn, "p").unwrap());
        assert_eq!(windows(&conn, "p"), [(20.0, 30.0)]);
        // Uma segunda exportação soma o que saiu, sem repetir linhas.
        for _ in 0..2 { record_publication(&db, "Vídeo", &make_edl("p", "clip", 50.0, 60.0), "canal").unwrap(); }
        assert_eq!(windows(&conn, "p"), [(20.0, 30.0), (50.0, 60.0)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_keeps_old_videos_blocking() {
        let root = tempfile_dir("migracao");
        std::fs::create_dir_all(root.join("vault-cache")).unwrap();
        std::fs::create_dir_all(root.join("CreativeMemory")).unwrap();
        let db = root.join("vault-cache/catalog.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE projects_history (project_id TEXT PRIMARY KEY, video_title TEXT NOT NULL, uniqueness_seed INTEGER NOT NULL,
                edl_fingerprint TEXT NOT NULL, duration_sec REAL NOT NULL, created_at TEXT NOT NULL);
            INSERT INTO projects_history VALUES ('antigo','A',1,'',1,'1'),('exportado','B',1,'',1,'2'),('rascunho','C',1,'',1,'3');").unwrap();
        Connection::open(root.join("CreativeMemory/memory.sqlite")).unwrap().execute_batch(r#"CREATE TABLE docs(kind TEXT, k TEXT, v TEXT);
            INSERT INTO docs VALUES ('project','exportado','"canal"'),('project','rascunho','"canal"'),('mix','m','{"project":"exportado","channel":"canal"}');"#).unwrap();
        for _ in 0..2 { init_tables(&conn).unwrap(); }
        let rows: Vec<(String, String, String)> = conn.prepare("SELECT project_id, channel_id, publication_status FROM projects_history ORDER BY created_at").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect();
        let expected = [("antigo", "", "published"), ("exportado", "canal", "published"), ("rascunho", "canal", "draft")];
        assert_eq!(rows, expected.map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())));
        drop(conn);
        let _ = std::fs::remove_dir_all(root);
    }

    pub(crate) fn tempfile_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bruma-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn multi_track_jaccard_collision_vs_fresh_uniqueness() {
        let dir = std::env::temp_dir().join(format!("audion_uniq_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("catalog.sqlite");

        // Simula schema v2 legado antes da migração v3
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE projects_history (
                    project_id TEXT PRIMARY KEY,
                    video_title TEXT NOT NULL,
                    uniqueness_seed INTEGER NOT NULL,
                    edl_fingerprint TEXT NOT NULL,
                    duration_sec REAL NOT NULL,
                    created_at TEXT NOT NULL
                );
                "#,
            )
            .unwrap();
        }

        let edl1 = Edl {
            schema_version: "3.0.0".into(),
            project_id: "proj-001".into(),
            uniqueness_seed: 5555,
            total_duration_sec: 36000,
            sample_rate: 48000,
            target_lufs: -18.0,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            sensation: Some("dormir_profundo".into()),
            tracks: vec![
                make_track("trk_base", TrackRole::BaseAmbience, "clip_aaaa1111aaaa1111", 0.0, 90.0),
                make_track("trk_heavy", TrackRole::SecondaryTexture, "clip_bbbb2222bbbb2222", 0.0, 90.0),
                make_track("trk_forest", TrackRole::SubRoomTone, "clip_cccc3333cccc3333", 0.0, 90.0),
                make_track("trk_wind", TrackRole::SecondaryTexture, "clip_dddd4444dddd4444", 0.0, 90.0),
            ],
            chapter_markers: vec![],
            headphone_binaural: None, headphone_bs2b: None, user_markers: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };

        record_project_edl(&db, "Projeto 1", &edl1).unwrap();

        // Mesmo conjunto multi-faixa + fatias -> colisão forte (Jaccard = 1.0)
        let same_clips = vec![
            "clip_aaaa1111aaaa1111".to_string(),
            "clip_bbbb2222bbbb2222".to_string(),
            "clip_cccc3333cccc3333".to_string(),
            "clip_dddd4444dddd4444".to_string(),
        ];
        let act_sig = compute_act_signature(&edl1);
        let col = check_uniqueness_v3(
            &db,
            &same_clips,
            &[[0.0, 90.0]],
            5555,
            Some("dormir_profundo"),
            Some(&act_sig),
        )
        .unwrap();
        assert!(!col.is_unique);
        assert!(
            col.collision_score_pct >= 75.0,
            "esperada alta colisão multi-faixa, veio {}",
            col.collision_score_pct
        );

        // Conjunto totalmente novo de clipes + seed distinta -> 100% inédito
        let fresh_clips = vec![
            "clip_1111eeee1111eeee".to_string(),
            "clip_2222ffff2222ffff".to_string(),
            "clip_3333000033330000".to_string(),
            "clip_4444999944449999".to_string(),
        ];
        let fresh = check_uniqueness_v3(
            &db,
            &fresh_clips,
            &[[15.0, 75.0]],
            7777,
            Some("relaxar"),
            Some("s=relaxar|m=4|diff"),
        )
        .unwrap();
        assert!(fresh.is_unique);
        assert!(
            fresh.collision_score_pct < 15.0,
            "esperada colisão < 15%, veio {}",
            fresh.collision_score_pct
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
