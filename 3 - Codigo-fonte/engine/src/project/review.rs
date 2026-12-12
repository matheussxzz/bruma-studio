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
            rep.originality = creative::review_history(&db, Some(&edl.project_id), 40)
                .and_then(|d| creative::audit_originality(&db, edl, &d, SOURCE_REUSE_LIMIT_PCT))
                .ok();
        }
    }
    save_report(bundle, &rep)
}
pub(super) fn markdown(report: &ReportPayload) -> String {
    let mut md = report.summary_md.clone();
    if let Some(o) = &report.originality {
        md+=&format!("\n\n## Originalidade · {}\n\nReuso {:.2}% (máximo 25%) · Referência por trechos {} · Distância criativa {:.4} · Semelhança {:.4} (máximo 0,35)\n",if o.approved{"Aprovada"}else{"Reprovada"},o.max_source_reuse_pct,o.closest_video.as_deref().unwrap_or("sem coincidência"),o.creative_distance,o.creative_similarity);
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
