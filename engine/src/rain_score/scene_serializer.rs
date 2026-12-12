use anyhow::{ensure, Context, Result};
use serde_json::{json, Map, Value};

pub(super) fn engine_document(document: &Value) -> Result<Option<Value>> {
    let Some(version) = document.get("schemaVersion") else {
        return Ok(None);
    };
    ensure!(version == "2.0", "Versão de projeto incompatível.");
    let meta = &document["meta"];
    let base = &document["baseState"];
    let timeline = &document["timeline"];
    let duration = meta["durationSeconds"]
        .as_f64()
        .context("Duração ausente.")?;
    let global = &base["global"];
    let environment = &base["environment"];
    let spectral = base
        .get("spectral")
        .or_else(|| base["rainfall"].get("spectral"))
        .context("Espectro base ausente.")?;
    let mut rain = base["rainfall"].clone();
    if let Some(object) = rain.as_object_mut() {
        object.remove("spectral");
    }
    let mut controls = json!({
        "rainfall": rain, "spectral": spectral,
        "environment": {
            "blend": environment["blend"],
            "drops": environment.get("drops").unwrap_or(&environment["close"]["drops"])
        },
    });
    let acts = timeline["acts"].as_array().context("Atos ausentes.")?;
    ensure!(!acts.is_empty(), "Informe ao menos um ato.");
    let mut keys = Vec::new();
    for (index, act) in acts.iter().enumerate() {
        let start = ratio(&act["startRatio"])?;
        let end = ratio(&act["endRatio"])?;
        ensure!(
            (index != 0 || start == 0.0)
                && (start < end || start == 1.0 && index + 1 == acts.len())
                && (end
                    - acts
                        .get(index + 1)
                        .and_then(|next| next["startRatio"].as_f64())
                        .unwrap_or(1.0))
                .abs()
                    < 1e-8,
            "Os atos devem cobrir a duração em ordem, sem lacunas."
        );
        if timeline["enabled"] == false {
            continue;
        }
        let mut key = controls.clone();
        if let Some(overrides) = act["overrides"].as_object() {
            for (name, value) in overrides {
                if name.contains('.') {
                    let normalized = name
                        .replace("rainfall.spectral.", "spectral.")
                        .replace("environment.close.drops", "environment.drops");
                    let (section, field) =
                        normalized.split_once('.').context("Override inválido.")?;
                    let allowed = key[section]
                        .as_object()
                        .is_some_and(|object| object.contains_key(field));
                    ensure!(allowed, "Controle de ato desconhecido: {name}");
                    key[section][field] = value.clone();
                } else {
                    let source = value.as_object().context("Override inválido.")?;
                    let dest = key[name]
                        .as_object_mut()
                        .context("Grupo de override desconhecido.")?;
                    for (field, value) in source {
                        ensure!(
                            dest.contains_key(field),
                            "Controle de ato desconhecido: {field}"
                        );
                        dest.insert(field.clone(), value.clone());
                    }
                }
            }
        }
        key["time_sec"] = json!(start * duration);
        keys.push(key);
    }
    if keys.is_empty() {
        controls["time_sec"] = json!(0.0);
        keys.push(controls);
    }

    let spatial = base.get("spatial").unwrap_or(environment);
    let mut hybrid = Map::new();
    for slot in ["close", "space", "distant"] {
        if let Some(position) = spatial.get(slot) {
            hybrid.insert(
                slot.into(),
                json!({
                    "width": position["width"].as_f64().unwrap_or(1.0),
                    "pan": position["pan"].as_f64().unwrap_or(0.0)
                }),
            );
        }
    }
    if let Some(tone) = spatial
        .get("distant_spectral")
        .or_else(|| spatial["distant"].get("spectral"))
    {
        hybrid.insert("distant_spectral".into(), tone.clone());
    }
    if let Some(seed) = meta.get("seed") {
        hybrid.insert("seed".into(), seed.clone());
    }
    hybrid.insert(
        "master".into(),
        json!({
            "high_pass_hz": global["highPassHz"].as_f64().unwrap_or(24.0),
            "low_pass_hz": global["lowPassHz"].as_f64().unwrap_or(18000.0),
            "volume_db": global["volumeDb"].as_f64().unwrap_or(0.0),
            "slope_db_oct": global["slopeDbOct"].as_u64().unwrap_or(12),
        }),
    );
    if let Some(changes) = timeline["irChanges"].as_array() {
        let changes = changes.iter().map(|change| {
            Ok(json!({ "at_seconds": ratio(&change["startRatio"])? * duration, "file": change["file"], "slot": change["slot"] }))
        }).collect::<Result<Vec<_>>>()?;
        hybrid.insert("ir_changes".into(), json!(changes));
    }

    let assets = &document["assets"];
    let mut selected = Map::new();
    for slot in ["close_surface", "space_acoustics", "distant_bed"] {
        if let Some(asset) = assets.get(slot) {
            selected.insert(slot.into(), asset.clone());
        }
    }
    if let Some(close) = assets.get("close") {
        selected.entry("close_surface").or_insert_with(|| json!({
            "file": close["assetId"], "mode": "hybrid_ir_plus_granular", "granular_mix": close["granularMix"].as_f64().unwrap_or(0.0)
        }));
    }
    if let Some(space) = assets.get("space") {
        selected.entry("space_acoustics").or_insert_with(
            || json!({ "ir_file": space["assetId"], "ambient_stem": space["ambientStemId"] }),
        );
    }
    if let Some(distant) = assets.get("distant") {
        selected
            .entry("distant_bed")
            .or_insert_with(|| json!({ "spectral_dna_source": distant["assetId"] }));
    }
    let events = timeline["rareEvents"].as_array().map(Vec::as_slice).unwrap_or_default().iter().map(|event| {
        let (start, end) = if let Some(point) = event.get("timeRatio") {
            let start = ratio(point)?;
            (start, (start + 18.0 / duration).min(1.0))
        } else {
            (ratio(&event["startRatio"])?, ratio(&event["endRatio"])?)
        };
        Ok(json!({
            "file": event.get("file").unwrap_or(&event["assetId"]), "window_seconds": [start * duration, end * duration],
            "max_occurrences": event["max_occurrences"].as_u64().unwrap_or(1),
            "gain_db": event.get("gain_db").unwrap_or(&event["gainDb"]),
            "lowpass_hz": event.get("lowpass_hz").unwrap_or(&event["lowPassHz"]),
        }))
    }).collect::<Result<Vec<_>>>()?;
    selected.insert("rare_events".into(), json!(events));
    Ok(Some(json!({
        "project_title": meta["videoTitle"].as_str().or_else(|| meta["sceneName"].as_str()).context("Título ausente.")?,
        "engine": meta["engine"].as_str().unwrap_or("hybrid"), "duration_seconds": duration,
        "smart_gain": global["smartGainEnabled"].as_bool().unwrap_or(true),
        "target_lufs": global["targetLufs"].as_f64().unwrap_or(-16.0), "hybrid": hybrid,
        "selected_assets": selected, "automation_keyframes": keys,
    })))
}

fn ratio(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .filter(|n| (0.0..=1.0).contains(n))
        .context("Posição proporcional deve estar entre 0 e 1.")
}
