//! Servidor MCP local (`bruma-studio-mcp`) — Ponte segura via stdin/stdout JSON-RPC 2.0
//! compatível com Antigravity e Claude Code. Expõe exclusivamente ferramentas tipadas
//! sobre `catalog.sqlite` e o bundle `.audionproj/`, sem acesso a shell nem escrita no Cofre VFX.
#![recursion_limit = "256"]

use anyhow::{anyhow, Result};
use audion_engine::dsp::QaBadge;
use audion_engine::edl::{
    self, ColorToken, CrossfadeCurve, DspChain, Edl, RemixMode, Segment, Track, TrackRole,
};
use audion_engine::paths::{AppPaths, Settings};
use audion_engine::project::{self, Bookmark, ChatMsg, LayerBreakdown, ProjectInfo, ReportPayload};
use audion_engine::{ai_models, analysis, catalog, creative, render, uniqueness, util};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

struct Ctx {
    paths: AppPaths,
    settings: Settings,
    bundle_override: Option<PathBuf>,
}

impl Ctx {
    fn from_args() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let mut data_override: Option<PathBuf> = None;
        let mut bundle_override: Option<PathBuf> = None;
        let mut vfx_override: Option<String> = None;

        while let Some(a) = args.next() {
            match a.as_str() {
                "--data-dir" => data_override = args.next().map(PathBuf::from),
                "--project-dir" => bundle_override = args.next().map(PathBuf::from),
                "--vfx-roots-readonly" => vfx_override = args.next(),
                "--catalog" => {
                    if let Some(c) = args.next() {
                        if let Some(cache) = PathBuf::from(&c).parent() {
                            if let Some(root) = cache.parent() {
                                data_override = Some(root.to_path_buf());
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let paths = AppPaths::resolve(data_override)?;
        let mut settings = Settings::load(&paths);
        if let Some(v) = vfx_override.filter(|s| !s.trim().is_empty() && !s.contains("${")) {
            settings.vault_roots = v
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        Ok(Self {
            paths,
            settings,
            bundle_override,
        })
    }

    fn active_bundle(&self) -> Result<PathBuf> {
        if let Some(ref b) = self.bundle_override {
            if b.exists() {
                return Ok(b.clone());
            }
        }
        project::get_active_bundle(&self.paths)
            .ok_or_else(|| anyhow!("nenhum projeto ativo selecionado no Audion Studio AI"))
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "project_get_context",
            "description": "Retorna o contexto completo do projeto ativo (ProjectInfo com description, sensation, intensity e scene_plan), a EDL ativa e os resumos espectrais do catálogo (clean_zones e bandas) das faixas presentes na EDL.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "vfx_search_library",
            "description": "Busca paginada no catálogo SQLite de áudios VFX locais (retorna apenas clip_id e métricas acústicas, nunca caminhos do sistema).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Termos de busca (ex: chuva janela, trovoada, vento, floresta)" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "min_dur_s": { "type": "number" },
                    "max_dur_s": { "type": "number" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            }
        },
        {
            "name": "vfx_get_clip_analysis",
            "description": "Analisa um clip_id em detalhe (LUFS, True Peak, noise floor, spectral centroid, transientes, bandas espectrais e clean_zones recomendadas).",
            "inputSchema": {
                "type": "object",
                "required": ["clip_id"],
                "properties": {
                    "clip_id": { "type": "string", "pattern": "^clip_[a-f0-9]{8,32}$" }
                }
            }
        },
        {
            "name": "project_check_uniqueness",
            "description": "Mede a originalidade do projeto ativo com o mesmo Auditor do Studio: max_source_reuse_pct, same_channel_cumulative_reuse_pct e global_cumulative_reuse_pct valem para a mixagem salva (null se ainda não houver). Com candidate_clips, também compara essa combinação de clipes, fatias e seed com todo o histórico (is_unique, collision_score_pct).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "candidate_clips": { "type": "array", "items": { "type": "string" } },
                    "slice_windows": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                    "seed": { "type": "integer" }
                }
            }
        },
        {
            "name": "project_apply_edl_draft",
            "description": "Valida uma AudionStudioEDL v3.0.0 (ou v1.0.0) contra o schema e invariantes de segurança/áudio e aplica (dry_run ou commit_draft) no projeto ativo.",
            "inputSchema": {
                "type": "object",
                "required": ["edl_json", "mode"],
                "properties": {
                    "edl_json": { "type": "object" },
                    "mode": { "type": "string", "enum": ["dry_run", "commit_draft"] }
                }
            }
        },
        {
            "name": "audio_render_diagnostic_sample",
            "description": "Renderiza uma amostra diagnóstica em memória (2–20s) e devolve métricas de QA Anti-Chiado (8-16kHz), LUFS, True Peak, fase e saltos de costura.",
            "inputSchema": {
                "type": "object",
                "required": ["start_sec", "duration_sec"],
                "properties": {
                    "start_sec": { "type": "number", "minimum": 0 },
                    "duration_sec": { "type": "number", "minimum": 2, "maximum": 20 }
                }
            }
        },
        {
            "name": "report_publish_edit_summary",
            "description": "Publica o Relatório de Edição estruturado na aba da interface antes da audição e renderização final.",
            "inputSchema": {
                "type": "object",
                "required": ["summary_md"],
                "properties": {
                    "summary_md": { "type": "string" },
                    "layers_breakdown": { "type": "array" },
                    "qa_badge": { "type": "object" },
                    "audition_bookmarks": { "type": "array" }
                }
            }
        },
        {
            "name": "studio_emit_agent_thought",
            "description": "Envia uma mensagem de raciocínio/colaboração para o feed ao vivo do painel Chat & Equipe IA na UI.",
            "inputSchema": {
                "type": "object",
                "required": ["agent_role", "stage", "message"],
                "properties": {
                    "agent_role": { "type": "string" },
                    "stage": { "type": "string" },
                    "message": { "type": "string" },
                    "progress_pct": { "type": "number" },
                    "preview_jump_sec": { "type": "number" },
                    "diff_summary": { "type": "string" }
                }
            }
        },
        {
            "name": "project_add_or_update_layer",
            "description": "Adiciona uma nova faixa, remove uma faixa (remove_track=true) ou atualiza ganho, pan, efeitos DSP v3 (bypass_all, *_enabled, reverb_pre_delay_ms, janela/vidro, estéreo, warmth, auto-pan, de-clicker) e segmentos de uma faixa na EDL ativa.",
            "inputSchema": {
                "type": "object",
                "required": ["track_id"],
                "properties": {
                    "track_id": { "type": "string", "pattern": "^[a-z0-9_-]{2,40}$" },
                    "remove_track": { "type": "boolean", "description": "Se true, remove a faixa correspondente da EDL quando houver >= 2 faixas." },
                    "name": { "type": "string" },
                    "role": { "type": "string", "enum": ["base_ambience", "secondary_texture", "event_drama", "sub_room_tone"] },
                    "color_token": { "type": "string", "enum": ["rain_blue", "heavy_rain_indigo", "wind_teal", "thunder_amber", "nature_sage"] },
                    "gain_db": { "type": "number", "minimum": edl::TRACK_GAIN_MIN_DB, "maximum": edl::TRACK_GAIN_MAX_DB },
                    "pan": { "type": "number", "minimum": -1, "maximum": 1 },
                    "mute": { "type": "boolean" },
                    "solo": { "type": "boolean" },
                    "dsp_chain": {
                        "type": "object",
                        "description": "Patch parcial de DspChain v4 (pan_automation [{time_sec,pan}], distance_automation [{time_sec,distance 0..1}], spatial_enabled, slow_drift_enabled, slow_drift_depth_db [0..4], slow_drift_seed, thunder_distance_tone, sleep_safe_thunder, ir_preset (cabana_madeira, sala_janela_vidro, vale_aberto, floresta_umida ou um .wav da pasta IRs; null volta ao reverb natural), scene_automation [{time_sec,occlusion_pct,width,distance}], bypass_all, eq_enabled, occlusion_enabled, reverb_enabled, reverb_pre_delay_ms [0..60], stereo_enabled, warmth_enabled, autopan_enabled, highpass_hz, lowpass_hz, anti_hiss_air_shelf_db, de_harsh_band_hz, de_harsh_cut_db, downward_expander_enabled, eq_3band, reverb_mix, reverb_room_size, reverb_damping, window_occlusion_pct, stereo_width, wind_autopan_hz, wind_autopan_depth, tape_warmth_pct, de_clicker_enabled)."
                    },
                    "segments": { "type": "array" },
                    "append_segments": { "type": "boolean" },
                    "clip_id": { "type": "string", "pattern": "^clip_[a-f0-9]{8,32}$" },
                    "source_start_sec": { "type": "number", "minimum": 0 },
                    "source_end_sec": { "type": "number" },
                    "timeline_start_sec": { "type": "number", "minimum": 0 },
                    "timeline_end_sec": { "type": "number" },
                    "remix_mode": { "type": "string", "enum": ["Audition_Seamless_Remix", "SubSlice_Shuffle", "OneShot_Event", "Direct", "SourceLoop", "Texture_Weave"] }
                }
            }
        },
        {
            "name": "studio_run_full_team",
            "description": "Executa a equipe completa do estúdio v5 (Revisor -> Diretor -> Curador -> Camadas -> Espacializador -> Microeventos -> Movimento Lento -> Auditor de Originalidade -> QA) sobre o projeto ativo, mantendo a seed atual.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "studio_run_agent",
            "description": "Roda UM agente independente do estúdio sobre o projeto ativo, sem refazer o resto: revisor (resume vídeos anteriores para não repetir), espacializador (nova narrativa de movimento no espaço), microeventos (novos eventos raros), movimento_lento (novo drift espectral), auditor_originalidade (mede repetição de trechos contra vídeos anteriores).",
            "inputSchema": {
                "type": "object",
                "required": ["role"],
                "properties": {
                    "role": { "type": "string", "enum": ["revisor", "espacializador", "microeventos", "movimento_lento", "auditor_originalidade"] }
                }
            }
        },
        {
            "name": "studio_new_variation",
            "description": "Cria uma variação totalmente nova do vídeo ativo: troca a seed e roda a equipe inteira (nenhuma receita fixa é reaproveitada).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "studio_set_headphone_mode",
            "description": "Liga/desliga o modo fone (crossfeed BS2B no master e atraso entre os ouvidos nas camadas deslocadas) da EDL ativa.",
            "inputSchema": {
                "type": "object",
                "required": ["enabled"],
                "properties": { "enabled": { "type": "boolean" } }
            }
        },
        {
            "name": "project_get_mix_summary",
            "description": "Resumo curto da mistura ativa (camadas, ids, volumes, pan, horários, abafar e reverb). Use antes de editar: é bem menor que project_get_context.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "studio_compose_with_direction",
            "description": "Cérebro da criação: grava a direção decidida por você e monta o vídeo inteiro com as gravações do criador (o estúdio escolhe os clipes, mede originalidade e QA). Campos de `direcao` (todos opcionais): notas, base_gain_db (-6..0), heavy_gain_db (-14..-1), nature_gain_db (-18..-3), wind_gain_db (-18..-3), thunder_gain_db (-12..0), heavy_pan/nature_pan/wind_pan (-0.6..0.6), heavy_start_frac (0..0.5), wind_window [inicio,fim] em fração, thunder_density (0..2.5, 0 = sem trovões), thunder_side_bias (-0.9..0.9), micro_event_kinds (goteira, madeira, passaro, carro, coruja, sapo, sino_vento, calha), micro_events_per_hour (0..10), drift_depth_db (0..4), spatial_paths [{layer: base|heavy|nature|wind, waypoints: [[fração, pan, distância]], story}].",
            "inputSchema": {
                "type": "object",
                "required": ["direcao"],
                "properties": {
                    "direcao": { "type": "object" },
                    "autor": { "type": "string", "description": "Seu nome/modelo (aparece no chat do app)." }
                }
            }
        },
        {
            "name": "studio_apply_chat_plan",
            "description": "Aplica uma lista de ações sobre o áudio já montado, do mesmo jeito que o chat do app: volume, mudo, remover, pan, adicionar_camada, trovoes (eventos espalhados), efeito, agente, nova_variacao, comando. Tudo ou nada; salva no histórico (dá para desfazer).",
            "inputSchema": {
                "type": "object",
                "required": ["acoes"],
                "properties": {
                    "resposta": { "type": "string", "description": "Frase curta para aparecer no chat do app." },
                    "acoes": {
                        "type": "array",
                        "description": "Ex.: [{\"acao\":\"volume\",\"faixa\":\"trk_fire\",\"delta_db\":3},{\"acao\":\"trovoes\",\"inicio_h\":3,\"fim_h\":10,\"quantidade\":8}]",
                        "items": { "type": "object" }
                    }
                }
            }
        },
        {
            "name": "studio_list_models",
            "description": "Lista os modelos de IA do estúdio e qual modelo o criador escolheu para cada agente. Ao trabalhar via MCP, o modelo em uso é o selecionado no próprio Antigravity/Claude Code; use esta lista como preferência do criador.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn merge_dsp_chain(existing: Option<DspChain>, patch: &Value) -> Result<Option<DspChain>> {
    let mut base = match existing {
        Some(c) => serde_json::to_value(c)?,
        None => json!({}),
    };
    if let (Some(base_obj), Some(patch_obj)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in patch_obj {
            base_obj.insert(k.clone(), v.clone());
        }
    }
    let merged: DspChain = serde_json::from_value(base)?;
    Ok(Some(merged))
}

fn clip_spectral_summary(entry: &catalog::CatalogEntry) -> Value {
    json!({
        "clip_id": entry.clip_id,
        "filename": entry.filename,
        "category": entry.category,
        "duration_sec": entry.duration_sec,
        "sample_rate": entry.sample_rate,
        "channels": entry.channels,
        "integrated_lufs": entry.integrated_lufs,
        "true_peak_dbtp": entry.true_peak_dbtp,
        "noise_floor_dbfs": entry.noise_floor_dbfs,
        "spectral_centroid_hz": entry.spectral_centroid_hz,
        "transient_density": entry.transient_density,
        "loop_suitability": entry.loop_suitability,
        "clean_zones": entry.clean_zones,
        "band_sub_db": entry.band_sub_db,
        "band_warm_db": entry.band_warm_db,
        "band_presence_db": entry.band_presence_db,
        "band_air_db": entry.band_air_db,
        "stereo_width_est": entry.stereo_width_est,
        "has_clicks": entry.has_clicks,
        "tags": entry.tags
    })
}

fn build_project_context(ctx: &Ctx, bundle: &Path) -> Result<Value> {
    let info: ProjectInfo = serde_json::from_str(&std::fs::read_to_string(bundle.join("manifest.json"))?)?;
    let edl: Option<Edl> = std::fs::read_to_string(bundle.join("edl.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());

    let mut spectral_by_clip: BTreeMap<String, Value> = BTreeMap::new();
    let mut tracks_spectral: Vec<Value> = Vec::new();

    if let Some(ref active_edl) = edl {
        for trk in &active_edl.tracks {
            let mut seen_in_track = HashSet::new();
            let mut clip_ids = Vec::new();
            for seg in &trk.segments {
                if seen_in_track.insert(seg.source_clip_id.clone()) {
                    clip_ids.push(seg.source_clip_id.clone());
                }
                if !spectral_by_clip.contains_key(&seg.source_clip_id) {
                    if let Ok(rec) = catalog::get_clip_by_id(&ctx.paths.catalog_db, &seg.source_clip_id) {
                        spectral_by_clip.insert(
                            seg.source_clip_id.clone(),
                            clip_spectral_summary(&rec.entry),
                        );
                    }
                }
            }
            let clip_summaries: Vec<Value> = clip_ids
                .iter()
                .filter_map(|cid| spectral_by_clip.get(cid).cloned())
                .collect();
            tracks_spectral.push(json!({
                "track_id": trk.id,
                "name": trk.name,
                "role": trk.role,
                "gain_db": trk.gain_db,
                "mute": trk.mute,
                "solo": trk.solo,
                "clip_ids": clip_ids,
                "clips_spectral": clip_summaries
            }));
        }
    }

    let digest = creative::review_history(&ctx.paths.catalog_db, Some(&info.project_id), 20).unwrap_or_default();
    let models = ai_models::load_models(&ctx.paths.data_dir);
    let preferred: BTreeMap<String, String> = ai_models::AI_AGENT_ROLES
        .iter()
        .map(|(r, _, _)| (r.to_string(), ai_models::model_for(r, ctx.settings.ai_models.as_ref(), &models)))
        .collect();
    Ok(json!({
        "project": info,
        "designer_plan": project::designer::load(bundle)?,
        "edl": edl,
        "catalog_spectral": spectral_by_clip,
        "tracks_spectral": tracks_spectral,
        "mix_summary": edl.as_ref().map(project::mix_summary),
        "history_review": {
            "summary": digest.summary,
            "videos_reviewed": digest.videos_reviewed,
            "recent_titles": digest.recent_titles,
            "recent_spatial_stories": digest.recent_stories,
            "recent_micro_events": digest.recent_event_kinds
        },
        "studio_rules": [
            "Nunca reaproveitar uma receita fixa: cada vídeo é uma edição nova.",
            "Preservar o caráter natural das gravações (efeitos transparentes).",
            "Respeitar excluded_elements e environment_mode.",
            "Quando houver designer_plan, as fontes, atos e automações explícitos serão aplicados à timeline. Use a direção criativa para complementar esses compromissos."
        ],
        "preferred_models": preferred
    }))
}

fn commit_layer_edl(
    ctx: &Ctx,
    bundle: &Path,
    old_edl: &Edl,
    edl: &mut Edl,
    track_id: &str,
    status_label: &str,
) -> Result<Value> {
    let warnings = edl::validate_edl(edl, Some(&ctx.paths.catalog_db))?;
    project::prewarm_edl_cache(&ctx.paths, &ctx.settings.vault_roots, edl);
    let ver = project::save_edl_versioned(bundle, edl)?;
    let title = std::fs::read_to_string(bundle.join("manifest.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<ProjectInfo>(&s).ok())
        .map(|i| i.title)
        .unwrap_or_else(|| "Projeto".into());
    let _ = uniqueness::record_project_edl(&ctx.paths.catalog_db, &title, edl);
    let diff = edl::compute_edl_diff(Some(old_edl), edl);
    Ok(json!({
        "status": status_label,
        "track_id": track_id,
        "edl_version": ver,
        "diff": diff,
        "warnings": warnings
    }))
}

fn resolve_default_source_span(
    entry: &catalog::CatalogEntry,
    remix_mode: &RemixMode,
    explicit_src_start: Option<f64>,
    explicit_src_end: Option<f64>,
) -> (f64, f64) {
    let longest_clean = entry.clean_zones.as_ref().and_then(|zones| {
        zones
            .iter()
            .filter(|z| z[1] > z[0] + 8.0)
            .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
            .copied()
    });
    let (default_start, default_end) = if *remix_mode == RemixMode::OneShotEvent {
        (0.0, entry.duration_sec.min(28.0))
    } else if let Some([zs, ze]) = longest_clean {
        (zs.max(0.0), ze.min(entry.duration_sec))
    } else {
        (0.0, entry.duration_sec)
    };
    let src_start = explicit_src_start.unwrap_or(default_start);
    let fallback_end = if explicit_src_start.is_some() && *remix_mode != RemixMode::OneShotEvent {
        entry.duration_sec
    } else {
        default_end
    };
    let src_end = explicit_src_end
        .unwrap_or(fallback_end)
        .min(entry.duration_sec);
    (src_start, src_end)
}

fn handle_tool(ctx: &Ctx, name: &str, args: Value) -> Result<Value> {
    match name {
        "project_get_context" => {
            let bundle = ctx.active_bundle()?;
            build_project_context(ctx, &bundle)
        }
        "vfx_search_library" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let tags: Vec<String> = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let min_dur = args.get("min_dur_s").and_then(|v| v.as_f64());
            let max_dur = args.get("max_dur_s").and_then(|v| v.as_f64());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15) as usize;
            let res = catalog::search_library(
                &ctx.paths.catalog_db,
                query,
                &tags,
                min_dur,
                max_dur,
                limit,
            )?;
            Ok(json!({ "count": res.len(), "clips": res }))
        }
        "vfx_get_clip_analysis" => {
            let clip_id = args
                .get("clip_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("clip_id obrigatório"))?;
            let res = analysis::analyze_clip_detailed(
                &ctx.paths.catalog_db,
                &ctx.settings.vault_roots,
                clip_id,
            )?;
            Ok(serde_json::to_value(res)?)
        }
        "project_check_uniqueness" => {
            let clips: Vec<String> = args
                .get("candidate_clips")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let windows: Vec<[f64; 2]> = args
                .get("slice_windows")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|w| {
                            let arr = w.as_array()?;
                            Some([arr.first()?.as_f64()?, arr.get(1)?.as_f64()?])
                        })
                        .collect()
                })
                .unwrap_or_default();
            let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(1);
            // shortcut: só as 200 fatias mais recentes vão na resposta, para não encher o contexto da IA; o total vai junto.
            let mut out = json!({});
            if !clips.is_empty() {
                let mut rep = uniqueness::check_uniqueness(&ctx.paths.catalog_db, &clips, &windows, seed)?;
                let total = rep.previously_used_slices.len();
                rep.previously_used_slices.truncate(200);
                out = serde_json::to_value(rep)?;
                out["previously_used_slices_total"] = json!(total);
            }
            let edl = ctx.active_bundle().ok().map(|b| b.join("edl.json")).filter(|f| f.exists());
            let originality = match edl {
                Some(file) => serde_json::to_value(audion_engine::memory::originality_now(&ctx.paths, &serde_json::from_slice(&std::fs::read(file)?)?)?)?,
                None => Value::Null,
            };
            for key in ["max_source_reuse_pct", "same_channel_cumulative_reuse_pct", "global_cumulative_reuse_pct"] {
                out[key] = originality[key].clone();
            }
            out["originality"] = originality;
            Ok(out)
        }
        "project_apply_edl_draft" => {
            let bundle = ctx.active_bundle()?;
            let edl_val = args
                .get("edl_json")
                .cloned()
                .ok_or_else(|| anyhow!("edl_json obrigatório"))?;
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("dry_run");
            let mut new_edl: Edl = serde_json::from_value(edl_val)?;
            let warnings = edl::validate_edl(&mut new_edl, Some(&ctx.paths.catalog_db))?;
            let old_edl = std::fs::read_to_string(bundle.join("edl.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Edl>(&s).ok());
            let diff = edl::compute_edl_diff(old_edl.as_ref(), &new_edl);

            if mode == "commit_draft" {
                project::prewarm_edl_cache(&ctx.paths, &ctx.settings.vault_roots, &new_edl);
                let ver = project::save_edl_versioned(&bundle, &new_edl)?;
                let title = std::fs::read_to_string(bundle.join("manifest.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<ProjectInfo>(&s).ok())
                    .map(|i| i.title)
                    .unwrap_or_else(|| "Projeto".into());
                let _ = uniqueness::record_project_edl(&ctx.paths.catalog_db, &title, &new_edl);
                Ok(json!({ "status": "committed", "edl_version": ver, "diff": diff, "warnings": warnings }))
            } else {
                Ok(json!({ "status": "dry_run_ok", "diff": diff, "warnings": warnings }))
            }
        }
        "audio_render_diagnostic_sample" => {
            let bundle = ctx.active_bundle()?;
            let edl: Edl = serde_json::from_str(&std::fs::read_to_string(bundle.join("edl.json"))?)?;
            let start_sec = args.get("start_sec").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let dur = args.get("duration_sec").and_then(|v| v.as_f64()).unwrap_or(10.0);
            let qa = render::render_diagnostic_sample(
                &edl,
                &ctx.paths.catalog_db,
                &ctx.settings.vault_roots,
                start_sec,
                dur,
            )?;
            Ok(serde_json::to_value(qa)?)
        }
        "report_publish_edit_summary" => {
            let bundle = ctx.active_bundle()?;
            let summary_md = args
                .get("summary_md")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let layers_breakdown: Vec<LayerBreakdown> = args
                .get("layers_breakdown")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let qa_badge: Option<QaBadge> = args
                .get("qa_badge")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            let audition_bookmarks: Vec<Bookmark> = args
                .get("audition_bookmarks")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            // Preserva a auditoria de originalidade e as notas criativas já calculadas pelo estúdio.
            let prev: Option<ReportPayload> = std::fs::read_to_string(bundle.join("report.json"))
                .ok()
                .and_then(|r| serde_json::from_str(&r).ok());
            let rep = ReportPayload {
                summary_md,
                layers_breakdown,
                qa_badge,
                audition_bookmarks,
                originality: prev.as_ref().and_then(|p| p.originality.clone()),
                creative_notes: prev.map(|p| p.creative_notes).unwrap_or_default(),
                export_measurement: None,
                narrative_check: None,
            };
            project::save_report(&bundle, &rep)?;
            Ok(json!({ "status": "published" }))
        }
        "studio_emit_agent_thought" => {
            let bundle = ctx.active_bundle()?;
            let msg = ChatMsg {
                ts: util::now_iso(),
                kind: "agent".into(),
                agent_role: args
                    .get("agent_role")
                    .and_then(|v| v.as_str())
                    .unwrap_or("diretor_criativo")
                    .to_string(),
                stage: args
                    .get("stage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ideation")
                    .to_string(),
                message: args
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                progress_pct: args.get("progress_pct").and_then(|v| v.as_f64()),
                preview_jump_sec: args.get("preview_jump_sec").and_then(|v| v.as_f64()),
                diff_summary: args
                    .get("diff_summary")
                    .and_then(|v| v.as_str())
                    .map(String::from),
            };
            project::append_chat(&bundle, &msg)?;
            Ok(json!({ "status": "ok" }))
        }
        "project_add_or_update_layer" => {
            let bundle = ctx.active_bundle()?;
            let track_id = args
                .get("track_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("track_id obrigatório"))?
                .to_string();
            let mut edl: Edl =
                serde_json::from_str(&std::fs::read_to_string(bundle.join("edl.json"))?)?;
            let old_edl = edl.clone();
            let total_dur = edl.total_duration_sec as f64;

            let remove_track = args
                .get("remove_track")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if remove_track {
                if !edl.tracks.iter().any(|t| t.id == track_id) {
                    return Err(anyhow!("faixa '{}' não encontrada na EDL", track_id));
                }
                if edl.tracks.len() < 2 {
                    return Err(anyhow!(
                        "não é possível remover '{}' porque a EDL precisa manter pelo menos 1 faixa",
                        track_id
                    ));
                }
                edl.tracks.retain(|t| t.id != track_id);
                return commit_layer_edl(ctx, &bundle, &old_edl, &mut edl, &track_id, "removed");
            }

            let mut explicit_segs: Option<Vec<Segment>> = args
                .get("segments")
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()?;

            if explicit_segs.is_none() {
                if let Some(clip_id) = args.get("clip_id").and_then(|v| v.as_str()) {
                    let rec = catalog::get_clip_by_id(&ctx.paths.catalog_db, clip_id)?;
                    let remix_mode: RemixMode = args
                        .get("remix_mode")
                        .map(|v| serde_json::from_value(v.clone()))
                        .transpose()?
                        .unwrap_or(RemixMode::AuditionSeamlessRemix);
                    let (src_start, src_end) = resolve_default_source_span(
                        &rec.entry,
                        &remix_mode,
                        args.get("source_start_sec").and_then(|v| v.as_f64()),
                        args.get("source_end_sec").and_then(|v| v.as_f64()),
                    );
                    let tl_start = args
                        .get("timeline_start_sec")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let tl_end = args
                        .get("timeline_end_sec")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(total_dur)
                        .min(total_dur);
                    let span_dur = (src_end - src_start).max(0.0);
                    let sub_slice_range_sec = if remix_mode == RemixMode::OneShotEvent {
                        None
                    } else if span_dur >= 45.0 {
                        Some([22.0, 62.0_f64.min(span_dur)])
                    } else {
                        Some([5.5, 12.5_f64.min(span_dur.max(6.0))])
                    };
                    explicit_segs = Some(vec![Segment {
                        edit: None, home_window_sec: None, stereo_width: None,
                        playback_trim: None,
                        segment_id: format!("seg_{}_{}", track_id, edl.tracks.len() + 1),
                        source_clip_id: clip_id.to_string(),
                        source_start_sec: src_start,
                        source_end_sec: src_end,
                        timeline_start_sec: tl_start,
                        timeline_end_sec: tl_end,
                        remix_mode: remix_mode.clone(),
                        sub_slice_range_sec,
                        crossfade_ms: 450,
                        transition_in_crossfade_ms: Some(4000),
                        crossfade_curve: Some(CrossfadeCurve::EqualPower),
                        zero_crossing_snap_ms: Some(12),
                        segment_seed: Some(edl.uniqueness_seed.wrapping_add(55)),
                        slack_variation_pct: Some(62.0),
                        micro_pitch_cents_range: None,
                        micro_gain_db_range: Some([-1.0, 1.0]),
                        perlin_intensity_mod: Some(remix_mode != RemixMode::OneShotEvent),
                        automation_points: None,
                    }]);
                }
            }

            let append_segs = args
                .get("append_segments")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let status_label;
            if let Some(trk) = edl.tracks.iter_mut().find(|t| t.id == track_id) {
                if let Some(n) = args.get("name").and_then(|v| v.as_str()) {
                    trk.name = n.to_string();
                }
                if let Some(r) = args.get("role") {
                    trk.role = serde_json::from_value(r.clone())?;
                }
                if let Some(ct) = args.get("color_token") {
                    trk.color_token = Some(serde_json::from_value::<ColorToken>(ct.clone())?);
                }
                if let Some(g) = args.get("gain_db").and_then(|v| v.as_f64()) {
                    trk.gain_db = g;
                }
                if let Some(p) = args.get("pan").and_then(|v| v.as_f64()) {
                    trk.pan = p;
                }
                if let Some(m) = args.get("mute").and_then(|v| v.as_bool()) {
                    trk.mute = Some(m);
                }
                if let Some(s) = args.get("solo").and_then(|v| v.as_bool()) {
                    trk.solo = Some(s);
                }
                if let Some(dsp) = args.get("dsp_chain") {
                    trk.dsp_chain = merge_dsp_chain(trk.dsp_chain.take(), dsp)?;
                }
                if let Some(segs) = explicit_segs {
                    if append_segs {
                        trk.segments.extend(segs);
                    } else {
                        trk.segments = segs;
                    }
                }
                status_label = "updated";
            } else {
                let segs = explicit_segs
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| anyhow!("nova faixa exige 'segments' ou 'clip_id'"))?;
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&track_id)
                    .to_string();
                let role: TrackRole = args
                    .get("role")
                    .map(|v| serde_json::from_value(v.clone()))
                    .transpose()?
                    .unwrap_or(TrackRole::SecondaryTexture);
                let color_token: Option<ColorToken> = args
                    .get("color_token")
                    .map(|v| serde_json::from_value(v.clone()))
                    .transpose()?;
                let dsp_chain = match args.get("dsp_chain") {
                    Some(d) => merge_dsp_chain(None, d)?,
                    None => None,
                };
                edl.tracks.push(Track {
                    id: track_id.clone(),
                    name,
                    role,
                    color_token: color_token.or(Some(ColorToken::RainBlue)),
                    gain_db: args.get("gain_db").and_then(|v| v.as_f64()).unwrap_or(-6.0),
                    pan: args.get("pan").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    mute: args.get("mute").and_then(|v| v.as_bool()).or(Some(false)),
                    solo: args.get("solo").and_then(|v| v.as_bool()).or(Some(false)),
                    meander: None, gain_automation: None,
                    dsp_chain,
                    segments: segs,
                });
                status_label = "added";
            }

            commit_layer_edl(ctx, &bundle, &old_edl, &mut edl, &track_id, status_label)
        }
        "studio_run_agent" => {
            let role = args.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let bundle = ctx.active_bundle()?;
            let msg = project::run_studio_agent(&ctx.paths, &ctx.settings.vault_roots, &bundle, role)?;
            Ok(json!({ "status": "ok", "role": role, "result": msg }))
        }
        "studio_new_variation" => {
            let bundle = ctx.active_bundle()?;
            let state = project::new_variation(&ctx.paths, &ctx.settings.vault_roots, &bundle, || {})?;
            Ok(json!({
                "status": "completed",
                "seed": state.info.uniqueness_seed,
                "edl_version": state.edl_version,
                "tracks": state.edl.as_ref().map(|e| e.tracks.len()).unwrap_or(0)
            }))
        }
        "studio_set_headphone_mode" => {
            let enabled = args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let bundle = ctx.active_bundle()?;
            project::set_headphone_mode(&bundle, enabled)?;
            Ok(json!({ "status": "ok", "headphone_binaural": enabled }))
        }
        "project_get_mix_summary" => {
            let bundle = ctx.active_bundle()?;
            let edl: Edl = serde_json::from_slice(&std::fs::read(bundle.join("edl.json"))?)?;
            Ok(json!({ "summary": project::mix_summary(&edl), "layer_types": project::chat_layer_types() }))
        }
        "studio_compose_with_direction" => {
            let bundle = ctx.active_bundle()?;
            let mut direction: audion_engine::creative::BriefOverride = serde_json::from_value(
                args.get("direcao").cloned().unwrap_or(json!({})),
            )
            .map_err(|e| anyhow!("direção inválida: {}", e))?;
            direction.autor = args
                .get("autor")
                .and_then(|v| v.as_str())
                .filter(|a| !a.trim().is_empty())
                .unwrap_or("host MCP")
                .to_string();
            util::atomic_write(
                &bundle.join(audion_engine::creative::AI_BRIEF_FILE),
                &serde_json::to_vec_pretty(&direction)?,
            )?;
            let state = project::run_team(&ctx.paths, &ctx.settings.vault_roots, &bundle, || {})?;
            Ok(json!({
                "status": "completed",
                "tracks": state.edl.as_ref().map(|e| e.tracks.len()).unwrap_or(0),
                "originality": state.report.as_ref().and_then(|r| r.originality.clone()),
                "mix_summary": state.edl.as_ref().map(project::mix_summary)
            }))
        }
        "studio_apply_chat_plan" => {
            let bundle = ctx.active_bundle()?;
            let plan: project::ChatPlan = serde_json::from_value(args.clone())
                .map_err(|e| anyhow!("plano inválido: {}", e))?;
            let out = project::apply_chat_plan(&ctx.paths, &ctx.settings.vault_roots, &bundle, &plan, "mcp")?;
            for role in &out.agents_to_run {
                project::run_studio_agent(&ctx.paths, &ctx.settings.vault_roots, &bundle, role)?;
            }
            if out.wants_new_variation {
                project::new_variation(&ctx.paths, &ctx.settings.vault_roots, &bundle, || {})?;
            }
            Ok(json!({ "status": "ok", "message": out.message.message }))
        }
        "studio_list_models" => {
            let models = ai_models::load_models(&ctx.paths.data_dir);
            let roles: Vec<Value> = ai_models::AI_AGENT_ROLES
                .iter()
                .map(|(r, label, _)| json!({
                    "role": r,
                    "label": label,
                    "model": ai_models::model_for(r, ctx.settings.ai_models.as_ref(), &models)
                }))
                .collect();
            Ok(json!({ "models": models, "agents": roles }))
        }
        "studio_run_full_team" => {
            let bundle = ctx.active_bundle()?;
            let state = project::run_builtin_sound_design_team(
                &ctx.paths,
                &ctx.settings.vault_roots,
                &bundle,
                || {},
            )?;
            Ok(json!({
                "status": "completed",
                "project_id": state.info.project_id,
                "edl_version": state.edl_version,
                "tracks": state.edl.as_ref().map(|e| e.tracks.len()).unwrap_or(0)
            }))
        }
        _ => Err(anyhow!("ferramenta desconhecida: {}", name)),
    }
}

fn initialize_response(req_id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "bruma-studio-mcp", "version": audion_engine::VERSION }
        }
    })
}

fn main() -> Result<()> {
    let ctx = Ctx::from_args()?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");

        // Notificações sem id não recebem resposta JSON-RPC
        let Some(req_id) = id else {
            continue;
        };

        let resp = match method {
            "initialize" => initialize_response(req_id),
            "ping" => json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(json!({}));
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match handle_tool(&ctx, name, args) {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val)? }],
                            "isError": false
                        }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("Erro: {}", err) }],
                            "isError": true
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Método não suportado: {}", method) }
            }),
        };

        writeln!(out, "{}", serde_json::to_string(&resp)?)?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn write_test_wav(path: &Path, sample_rate: u32, duration_sec: f64) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let total_samples = (sample_rate as f64 * duration_sec) as u32;
        let data_bytes = total_samples * 2;
        let riff_size = 36 + data_bytes;
        let mut f = File::create(path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&riff_size.to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&sample_rate.to_le_bytes()).unwrap();
        f.write_all(&(sample_rate * 2).to_le_bytes()).unwrap();
        f.write_all(&2u16.to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_bytes.to_le_bytes()).unwrap();
        let mut buf = vec![0u8; 8192];
        for (i, chunk) in buf.chunks_exact_mut(2).enumerate() {
            let s = ((i as f64 * 0.05).sin() * 2200.0) as i16;
            chunk.copy_from_slice(&s.to_le_bytes());
        }
        let mut rem = data_bytes as usize;
        while rem > 0 {
            let n = rem.min(buf.len());
            f.write_all(&buf[..n]).unwrap();
            rem -= n;
        }
    }

    #[test]
    fn merge_dsp_preserves_existing_fields_and_v3_flags() {
        let orig = DspChain {
            highpass_hz: Some(40.0),
            window_occlusion_pct: Some(45.0),
            reverb_pre_delay_ms: Some(18.0),
            occlusion_enabled: Some(true),
            ..Default::default()
        };
        let merged = merge_dsp_chain(
            Some(orig),
            &json!({
                "bypass_all": false,
                "eq_enabled": true,
                "reverb_enabled": true,
                "reverb_mix": 0.25,
                "reverb_pre_delay_ms": 28.0,
                "stereo_enabled": false,
                "warmth_enabled": false,
                "autopan_enabled": true
            }),
        )
        .unwrap()
        .unwrap();
        assert_eq!(merged.highpass_hz, Some(40.0));
        assert_eq!(merged.window_occlusion_pct, Some(45.0));
        assert_eq!(merged.occlusion_enabled, Some(true));
        assert_eq!(merged.bypass_all, Some(false));
        assert_eq!(merged.eq_enabled, Some(true));
        assert_eq!(merged.reverb_enabled, Some(true));
        assert_eq!(merged.reverb_mix, Some(0.25));
        assert_eq!(merged.reverb_pre_delay_ms, Some(28.0));
        assert_eq!(merged.stereo_enabled, Some(false));
        assert_eq!(merged.warmth_enabled, Some(false));
        assert_eq!(merged.autopan_enabled, Some(true));
    }

    #[test]
    fn tool_definitions_include_v3_context_and_remove_track() {
        let init = initialize_response(json!(1));
        assert_eq!(init["result"]["serverInfo"]["version"], audion_engine::VERSION);

        let defs = tool_definitions();
        let arr = defs.as_array().unwrap();
        assert!(arr.iter().any(|t| t["name"] == "project_get_context"));

        let layer_tool = arr
            .iter()
            .find(|t| t["name"] == "project_add_or_update_layer")
            .unwrap();
        assert_eq!(
            layer_tool["inputSchema"]["properties"]["remove_track"]["type"],
            "boolean"
        );
    }

    #[test]
    fn default_source_span_removes_118s_cap_and_prefers_clean_zones() {
        let entry = catalog::CatalogEntry {
            clip_id: "clip_deadbeef01".into(),
            filename: "long_rain.wav".into(),
            category: "chuva".into(),
            duration_sec: 260.0,
            sample_rate: 48000,
            channels: 2,
            integrated_lufs: -20.0,
            true_peak_dbtp: -2.0,
            noise_floor_dbfs: -52.0,
            spectral_centroid_hz: 1800.0,
            transient_density: 6.0,
            loop_suitability: 0.94,
            tags: vec!["chuva".into()],
            clean_zones: Some(vec![[4.0, 22.0], [30.0, 240.0]]),
            band_sub_db: Some(-28.0),
            band_warm_db: Some(-18.0),
            band_presence_db: Some(-22.0),
            band_air_db: Some(-30.0),
            stereo_width_est: Some(0.5),
            has_clicks: Some(false),
        };
        let (s1, e1) = resolve_default_source_span(&entry, &RemixMode::AuditionSeamlessRemix, None, None);
        assert_eq!(s1, 30.0);
        assert_eq!(e1, 240.0);

        let mut no_zones = entry.clone();
        no_zones.clean_zones = None;
        let (s2, e2) = resolve_default_source_span(&no_zones, &RemixMode::AuditionSeamlessRemix, None, None);
        assert_eq!(s2, 0.0);
        assert_eq!(e2, 260.0);
    }

    #[test]
    fn get_context_and_remove_track_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("audion_mcp_v3_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let vault_dir = tmp.join("vault");
        let paths = AppPaths::resolve(Some(data_dir)).unwrap();

        let rain_wav = vault_dir.join("chuva").join("chuva_floresta.wav");
        let wind_wav = vault_dir.join("vento").join("vento_suave.wav");
        write_test_wav(&rain_wav, 8000, 140.0);
        write_test_wav(&wind_wav, 8000, 140.0);

        let mut settings = Settings::load(&paths);
        settings.vault_roots = vec![vault_dir.to_string_lossy().into_owned()];
        settings.save(&paths).unwrap();

        catalog::scan_vault(&paths.catalog_db, &settings.vault_roots, |_| {}).unwrap();
        let clips = catalog::search_library(&paths.catalog_db, "", &[], None, None, 10).unwrap();
        assert_eq!(clips.len(), 2);

        let _ = analysis::analyze_clip_detailed(
            &paths.catalog_db,
            &settings.vault_roots,
            &clips[0].clip_id,
        )
        .unwrap();

        let info = project::create_project(
            &paths,
            "Chuva na Floresta ao Ar Livre",
            Some("Chuva aberta na floresta sem trovao"),
            Some("dormir_profundo"),
            Some("suave"),
            None,
            3600,
            None,
        )
        .unwrap();

        let edl = Edl {
            schema_version: "3.0.0".into(),
            project_id: info.project_id.clone(),
            uniqueness_seed: info.uniqueness_seed,
            total_duration_sec: 3600,
            sample_rate: 48000,
            target_lufs: -20.5,
            true_peak_max_dbtp: -1.0,
            cached_calibration_gain: None,
            sensation: Some("dormir_profundo".into()),
            tracks: vec![
                Track {
                    id: "base_chuva".into(),
                    name: "Chuva Base".into(),
                    role: TrackRole::BaseAmbience,
                    color_token: Some(ColorToken::RainBlue),
                    gain_db: -3.0,
                    pan: 0.0,
                    mute: Some(false),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: Some(DspChain {
                        bypass_all: Some(false),
                        occlusion_enabled: Some(false),
                        ..Default::default()
                    }),
                    segments: vec![Segment {
                        edit: None, home_window_sec: None, stereo_width: None,
                        playback_trim: None,
                        segment_id: "seg_1".into(),
                        source_clip_id: clips[0].clip_id.clone(),
                        source_start_sec: 0.0,
                        source_end_sec: 140.0,
                        timeline_start_sec: 0.0,
                        timeline_end_sec: 3600.0,
                        remix_mode: RemixMode::AuditionSeamlessRemix,
                        sub_slice_range_sec: Some([22.0, 62.0]),
                        crossfade_ms: 2400,
                        transition_in_crossfade_ms: Some(4000),
                        crossfade_curve: Some(CrossfadeCurve::EqualPower),
                        zero_crossing_snap_ms: Some(12),
                        segment_seed: Some(11),
                        slack_variation_pct: Some(50.0),
                        micro_pitch_cents_range: None,
                        micro_gain_db_range: Some([-0.8, 0.8]),
                        perlin_intensity_mod: Some(true),
                        automation_points: None,
                    }],
                },
                Track {
                    id: "vento_extra".into(),
                    name: "Vento Extra".into(),
                    role: TrackRole::SecondaryTexture,
                    color_token: Some(ColorToken::WindTeal),
                    gain_db: -8.0,
                    pan: 0.1,
                    mute: Some(false),
                    solo: Some(false), meander: None, gain_automation: None,
                    dsp_chain: None,
                    segments: vec![Segment {
                        edit: None, home_window_sec: None, stereo_width: None,
                        playback_trim: None,
                        segment_id: "seg_2".into(),
                        source_clip_id: clips[1].clip_id.clone(),
                        source_start_sec: 0.0,
                        source_end_sec: 140.0,
                        timeline_start_sec: 0.0,
                        timeline_end_sec: 3600.0,
                        remix_mode: RemixMode::AuditionSeamlessRemix,
                        sub_slice_range_sec: Some([22.0, 62.0]),
                        crossfade_ms: 2400,
                        transition_in_crossfade_ms: Some(4000),
                        crossfade_curve: Some(CrossfadeCurve::EqualPower),
                        zero_crossing_snap_ms: Some(12),
                        segment_seed: Some(22),
                        slack_variation_pct: Some(50.0),
                        micro_pitch_cents_range: None,
                        micro_gain_db_range: Some([-0.8, 0.8]),
                        perlin_intensity_mod: Some(true),
                        automation_points: None,
                    }],
                },
            ],
            chapter_markers: vec![], user_markers: None,
            headphone_binaural: None, headphone_bs2b: None, acoustic_bed: None, binaural_sleep: None,
            creative_brief: None,
            master_automation: None,
            bass_mono_hz: None,
        };
        let bundle = PathBuf::from(&info.bundle_path);
        project::save_edl_versioned(&bundle, &edl).unwrap();

        let ctx = Ctx {
            paths,
            settings,
            bundle_override: Some(bundle.clone()),
        };

        let context_res = handle_tool(&ctx, "project_get_context", json!({})).unwrap();
        assert_eq!(context_res["project"]["sensation"], "dormir_profundo");
        assert_eq!(context_res["project"]["intensity"], "suave");
        assert_eq!(
            context_res["project"]["scene_plan"]["environment_mode"],
            "outdoor"
        );
        assert!(context_res["catalog_spectral"][&clips[0].clip_id]["clean_zones"].is_array());
        assert!(context_res["catalog_spectral"][&clips[0].clip_id]["band_sub_db"].is_number());
        assert!(context_res["catalog_spectral"][&clips[0].clip_id]
            .get("root_folder")
            .is_none());

        // Add track using >118s clip without explicit source_end_sec
        let add_res = handle_tool(
            &ctx,
            "project_add_or_update_layer",
            json!({
                "track_id": "camada_longa",
                "clip_id": clips[0].clip_id,
                "dsp_chain": { "reverb_enabled": true, "reverb_pre_delay_ms": 22.0 }
            }),
        )
        .unwrap();
        assert_eq!(add_res["status"], "added");
        let after_add: Edl =
            serde_json::from_str(&std::fs::read_to_string(bundle.join("edl.json")).unwrap())
                .unwrap();
        let added_trk = after_add.tracks.iter().find(|t| t.id == "camada_longa").unwrap();
        assert!(added_trk.segments[0].source_end_sec > 118.0);
        assert_eq!(
            added_trk.dsp_chain.as_ref().unwrap().reverb_pre_delay_ms,
            Some(22.0)
        );

        // As porcentagens são as do relatório do Studio, mesmo com o histórico passando de 200 fatias.
        let mut published = after_add.clone();
        published.project_id = "publicado".into();
        published.tracks.retain(|t| t.id == "base_chuva");
        published.tracks[0].segments[0].source_end_sec = 70.0;
        uniqueness::record_publication(&ctx.paths.catalog_db, "Publicado", &published, "main").unwrap();
        let mut filler = published.clone();
        filler.project_id = "recente".into();
        filler.tracks[0].segments = (0..250).map(|i| Segment { segment_id: format!("f{i}"), source_clip_id: "outra".into(),
            source_start_sec: i as f64 * 10.0, source_end_sec: i as f64 * 10.0 + 5.0, ..published.tracks[0].segments[0].clone() }).collect();
        uniqueness::record_publication(&ctx.paths.catalog_db, "Recente", &filler, "main").unwrap();
        std::fs::write(bundle.join("report.json"), r#"{"summary_md":"","layers_breakdown":[],"qa_badge":null,"audition_bookmarks":[]}"#).unwrap();
        project::save_edl_versioned(&bundle, &after_add).unwrap();
        let report = project::load_project_state(&ctx.paths, &bundle).unwrap().report.unwrap().originality.unwrap();
        let checked = handle_tool(&ctx, "project_check_uniqueness", json!({ "candidate_clips": [clips[0].clip_id], "seed": 1 })).unwrap();
        assert!(report.max_source_reuse_pct > 1.0);
        assert_eq!(checked["max_source_reuse_pct"], json!(report.max_source_reuse_pct));
        assert_eq!(checked["same_channel_cumulative_reuse_pct"], json!(report.same_channel_cumulative_reuse_pct));
        assert_eq!(checked["global_cumulative_reuse_pct"], json!(report.global_cumulative_reuse_pct));
        assert!(checked["previously_used_slices"].as_array().unwrap().contains(&json!([clips[0].clip_id, 0.0, 70.0])), "a fatia antiga ainda aparece: {checked}");

        // Remove track when >= 2 tracks exist
        let rem_res = handle_tool(
            &ctx,
            "project_add_or_update_layer",
            json!({ "track_id": "vento_extra", "remove_track": true }),
        )
        .unwrap();
        assert_eq!(rem_res["status"], "removed");

        let rem2_res = handle_tool(
            &ctx,
            "project_add_or_update_layer",
            json!({ "track_id": "camada_longa", "remove_track": true }),
        )
        .unwrap();
        assert_eq!(rem2_res["status"], "removed");

        // Removing last remaining track must fail
        let err = handle_tool(
            &ctx,
            "project_add_or_update_layer",
            json!({ "track_id": "base_chuva", "remove_track": true }),
        )
        .unwrap_err();
        assert!(err.to_string().contains("pelo menos 1 faixa"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
