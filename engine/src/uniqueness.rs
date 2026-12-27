//! Registro de Unicidade (`Project Uniqueness Registry`): garante que, mesmo reutilizando
//! áudios de chuva/vento/trovão em novos vídeos, a combinação multi-faixa (Jaccard),
//! assinatura de atos, sensação, seed e janelas de fatiamento sejam sempre inéditas.

use crate::edl::{Edl, TrackRole};
use crate::util;
use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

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
    ];
    for (name, ty) in cols {
        if !existing.contains(*name) {
            conn.execute(&format!("ALTER TABLE projects_history ADD COLUMN {} {}", name, ty), [])?;
        }
    }
    Ok(())
}

pub fn init_tables(conn: &Connection) -> Result<()> {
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
    ensure_projects_history_columns(conn)?;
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
        "SELECT source_clip_id, source_start_sec, source_end_sec FROM used_slices ORDER BY id DESC LIMIT 200",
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
        "SELECT primary_clip_id, secondary_clip_id FROM layer_pairings ORDER BY id DESC LIMIT 100",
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
            "SELECT sensation, act_signature, track_clips_json FROM projects_history ORDER BY rowid DESC LIMIT 100",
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

pub fn record_project_edl(db_path: &Path, title: &str, edl: &Edl) -> Result<()> {
    let mut db = Connection::open(db_path)?;
    init_tables(&db)?;
    // Uma transação só: o histórico troca inteiro ou fica como estava.
    let conn = db.transaction()?;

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
         (project_id, video_title, uniqueness_seed, edl_fingerprint, duration_sec, created_at, sensation, act_signature, track_clips_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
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

    conn.execute(
        "DELETE FROM used_slices WHERE project_id = ?1",
        [&edl.project_id],
    )?;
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
                "INSERT INTO used_slices (project_id, source_clip_id, track_role, timeline_block, source_start_sec, source_end_sec)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
    conn.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edl::{ColorToken, CrossfadeCurve, RemixMode, Segment, Track};

    fn make_track(id: &str, role: TrackRole, clip_id: &str, src_start: f64, src_end: f64) -> Track {
        Track {
            id: id.into(),
            name: id.into(),
            role,
            color_token: Some(ColorToken::RainBlue),
            gain_db: -2.0,
            pan: 0.0,
            mute: Some(false),
            solo: Some(false),
            dsp_chain: None,
            segments: vec![Segment {
                home_window_sec: None, stereo_width: None,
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
            headphone_binaural: None,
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
