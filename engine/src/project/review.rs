use super::*;
pub(super) fn refresh_revision_report(bundle: &Path, edl: &Edl) -> Result<()> {
    let path=bundle.join("manifest.json");
    if let Ok(bytes)=std::fs::read(&path){
        if let Ok(mut info)=serde_json::from_slice::<super::ProjectInfo>(&bytes){
            if info.project_id==edl.project_id && (info.duration_sec as f64)!=edl.total_duration_sec as f64{
                info.duration_sec=edl.total_duration_sec as _;
                crate::util::atomic_write(&path,&serde_json::to_vec_pretty(&info)?)?;
            }
        }
    }
    let Ok(raw) = std::fs::read_to_string(bundle.join("report.json")) else {
        return Ok(());
    };
    let Ok(mut rep) = serde_json::from_str::<ReportPayload>(&raw) else {
        return Ok(());
    };
    rep.export_measurement = None;
    rep.qa_badge = None;
    rep.summary_md = format!(
        "### Revisão da timeline · {} camadas · {} · alvo {:.1} LUFS\n\nSemente {}.",
        edl.tracks.len(),
        util::fmt_hms(edl.total_duration_sec as f64),
        edl.target_lufs,
        edl.uniqueness_seed
    );
    rep.narrative_check = std::fs::read(bundle.join("audit-map.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<(narrative::Narrative, Option<String>)>(&raw).ok())
        .map(|(map, id)| narrative::check(&map, id.as_deref(), edl));
    rep.audition_bookmarks
        .retain(|m| m.time_sec < edl.total_duration_sec as f64);
    rep.originality = None;
    rep.layers_breakdown.clear();
    if let Some(base) = bundle.parent().and_then(|p| p.parent()) {
        let db = base.join("vault-cache/catalog.sqlite");
        if db.exists() {
            rep.layers_breakdown = build_layers_breakdown(&db, edl);
            rep.originality = AppPaths::resolve(Some(base.to_path_buf()))
                .and_then(|paths| crate::memory::originality_now(&paths, edl))
                .ok();
        }
    }
    save_report(bundle, &rep)
}
pub(super) fn markdown(report: &ReportPayload) -> String {
    let mut md = report.summary_md.clone();
    if let Some(o) = &report.originality {
        md+=&format!("\n\n## Originalidade · {}\n\n- Maior vídeo {:.1}% (máximo 25,0%) · {}\n- Maior vídeo do mesmo canal {:.1}% (máximo 18,0%)\n- Acumulado no canal {:.1}% ({})\n- Acumulado geral {:.1}%\n\nDistância criativa {:.4} · Semelhança {:.4} (máximo 0,35)\n",
            o.headline(),o.max_source_reuse_pct,o.closest_video.as_deref().unwrap_or("sem coincidência"),o.same_channel_max_reuse_pct,
            o.same_channel_cumulative_reuse_pct,o.cumulative_limit_pct.map_or("só avisa".into(),|limit|format!("máximo {limit:.1}%")),o.global_cumulative_reuse_pct,o.creative_distance,o.creative_similarity);
        if o.compared_videos.is_some(){md+=&format!("\nBase com {} gravação(ões) · material distinto {:.1}% da duração · {:.1}% volta a gravações já usadas neste vídeo\n",o.base_recordings,o.base_distinct_pct,o.internal_reuse_pct);}
        if !o.channel_cooldown_violations.is_empty(){md+=&format!("\nJá tocaram nos últimos {} vídeos do canal: {}.\n",creative::CHANNEL_COOLDOWN_VIDEOS,o.channel_cooldown_violations.join(", "));}
    }
    if let Some((similarity, title)) = report.export_measurement.as_ref().and_then(|m| m.acoustic_match.as_ref()) {
        md+=&format!("\nSimilaridade acústica final: {similarity:.1}% (vs {title})\n");
    }
    md+="\n## Qualidade\n\nPico até o limite da timeline + 0,15 dB · fase ≥ 0,10 · chiado < 4,5 dB\n";
    if let Some(q) = &report.qa_badge {
        md+=&format!("\n{} · {:.1} LUFS · {:.2} dBTP · piso {:.1} dBFS · chiado 8–16 kHz {:.2} dB · fase {:.3} · salto máximo {:.2} dB\n",if q.approved{"Aprovado"}else{"Revisar"},q.integrated_lufs,q.true_peak_dbtp,q.noise_floor_dbfs,q.hiss_ratio_db,q.phase_correlation,q.seam_max_delta_db);
    } else {
        md += "\nSem amostra válida nesta revisão.\n"
    }
    md += "\n## Camadas\n";
    for l in &report.layers_breakdown {
        md += &format!("\n### {} · {}\n\n{}\n", l.track_name, l.filename, l.notes);
        for s in &l.slices {
            md += &format!("- {} → {}\n", s.source, s.timeline)
        }
    }
    md += "\n## Notas criativas\n";
    for n in &report.creative_notes {
        md += &format!("\n- {n}")
    }
    md += "\n\n## Pontos para ouvir\n";
    for m in &report.audition_bookmarks {
        md += &format!("\n- {} · {}", util::fmt_hms(m.time_sec), m.label)
    }
    if let Some(c) = &report.narrative_check {
        md += "\n\n## Conferência da narrativa\n";
        for i in &c.items {
            md += &format!("\n- {} · {} · {}", i.som, i.status, i.detail)
        }
    }
    if let Some(m) = &report.export_measurement {
        md += &format!(
            "\n\n## Medição integral\n\n{:.1} LUFS · {:.2} dBTP · {}\n",
            m.integrated_lufs, m.true_peak_dbtp, m.measured_at
        );
        for r in &m.readings {
            md += &format!(
                "- {} · {:.2} LUFS · {:.2} dBTP\n",
                r.format, r.integrated_lufs, r.true_peak_dbtp
            );
        }
    }
    md
}
