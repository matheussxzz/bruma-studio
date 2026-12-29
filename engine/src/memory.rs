use crate::{edl::Edl, paths::AppPaths, util};
use aes_gcm::{
    aead::{rand_core::RngCore, Aead, OsRng},
    Aes256Gcm, KeyInit,
};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value as V};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
pub fn dir(p: &AppPaths) -> PathBuf {
    p.data_dir.join("CreativeMemory")
}
fn db(p: &AppPaths) -> Result<Connection> {
    fs::create_dir_all(dir(p))?;
    let c = Connection::open(dir(p).join("memory.sqlite"))?;
    c.busy_timeout(std::time::Duration::from_secs(8))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS docs(kind TEXT NOT NULL,k TEXT NOT NULL,v TEXT NOT NULL,stamp INTEGER DEFAULT(unixepoch()),PRIMARY KEY(kind,k));
CREATE TABLE IF NOT EXISTS report_acoustics_v1(file_id TEXT PRIMARY KEY,hz REAL,lu REAL,tr REAL);
CREATE INDEX IF NOT EXISTS bytime ON docs(kind,stamp);
INSERT OR IGNORE INTO docs(kind,k,v) VALUES('channel','main','{\"id\":\"main\",\"name\":\"Meu canal\",\"language\":\"Português\",\"learn\":true}'),('setting','selected','\"main\"');")?;
    Ok(c)
}
fn get(c: &Connection, t: &str, k: &str) -> Result<V> {
    let s: Option<String> = c
        .query_row(
            "SELECT v FROM docs WHERE kind=? AND k=?",
            params![t, k],
            |r| r.get(0),
        )
        .optional()?;
    Ok(serde_json::from_str(s.as_deref().unwrap_or("null"))?)
}
fn put(c: &Connection, t: &str, k: &str, v: &V) -> Result<()> {
    c.execute("INSERT INTO docs(kind,k,v) VALUES(?,?,?) ON CONFLICT(kind,k) DO UPDATE SET v=excluded.v,stamp=unixepoch()",params![t,k,v.to_string()])?;
    Ok(())
}
fn list(c: &Connection, t: &str) -> Result<Vec<V>> {
    let mut q = c.prepare("SELECT v FROM docs WHERE kind=? ORDER BY stamp DESC,rowid DESC")?;
    let rows = q.query_map([t], |r| r.get::<_, String>(0))?;
    rows.map(|s| Ok(serde_json::from_str(&s?)?)).collect()
}
fn s<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
pub fn selected(p: &AppPaths) -> Result<String> {
    Ok(get(&db(p)?, "setting", "selected")?
        .as_str()
        .unwrap_or("main")
        .into())
}
pub fn channel(p: &AppPaths, id: &str) -> Result<String> {
    Ok(get(&db(p)?, "project", id)?
        .as_str()
        .unwrap_or("main")
        .into())
}
pub fn channel_name(p: &AppPaths, id: &str) -> Result<String> {
    Ok(get(&db(p)?, "channel", id)?["name"].as_str().unwrap_or("Meu canal").into())
}
/// O modelo de som do canal (`template` no perfil), ou nulo.
pub fn channel_template(p: &AppPaths, id: &str) -> Result<V> {
    Ok(get(&db(p)?, "channel", id)?["template"].clone())
}
/// Aplica o modelo do canal a uma mixagem nova. O que o perfil não define fica como o motor escolheu.
/// EQ e reverb valem para a chuva principal: as outras camadas já têm a distância da cena.
pub fn apply_template(edl: &mut Edl, template: &V) -> Result<()> {
    if let Some(patch) = template["dsp"]["patch"].as_object() {
        for track in edl.tracks.iter_mut().filter(|t| t.role == crate::edl::TrackRole::BaseAmbience) {
            let mut chain = serde_json::to_value(track.dsp_chain.clone().unwrap_or_default())?;
            for (key, value) in patch { chain[key] = value.clone(); }
            track.dsp_chain = Some(serde_json::from_value(chain)?);
        }
    }
    match &template["bed"] {
        V::Bool(false) => edl.acoustic_bed = None,
        bed @ V::Object(_) => edl.acoustic_bed = Some(serde_json::from_value(bed.clone())?),
        _ => {}
    }
    if template["headphone"] == true {
        edl.headphone_binaural = Some(true);
        edl.headphone_bs2b = Some(true);
    }
    Ok(())
}
pub fn assignments(p: &AppPaths) -> Result<HashMap<String, String>> {
    let c = db(p)?;
    let mut q = c.prepare("SELECT k,v FROM docs WHERE kind='project'")?;
    let mut result = HashMap::new();
    for row in q.query_map([], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))? {
        let (key, raw) = row?;
        result.insert(key, serde_json::from_str(&raw)?);
    }
    Ok(result)
}
pub fn bind(p: &AppPaths, id: &str, ch: &str) -> Result<()> {
    let c = db(p)?;
    ensure!(!get(&c, "channel", ch)?.is_null(), "Canal indisponível");
    put(&c, "project", id, &json!(ch))
}
/// Publica no histórico o que o Encoder exportou. O recibo sai antes: se o catálogo falhar ou o
/// programa fechar, a próxima leitura do histórico termina o registro.
pub fn publish_export(p: &AppPaths, title: &str, edl: &Edl, channel: &str, fingerprint: &str) -> Result<()> {
    fs::create_dir_all(dir(p))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
    let file = dir(p).join(format!("{stamp:020}-{}.publication", id()));
    let kept = util::atomic_write(&file, &serde_json::to_vec(&(title, edl, channel, fingerprint))?);
    match publish(p, title, edl, channel, fingerprint) {
        Ok(()) => { let _ = fs::remove_file(file); Ok(()) }
        Err(e) if kept.is_ok() => Err(e.context("o histórico será gravado na próxima abertura")),
        Err(e) => Err(e),
    }
}
fn publish(p: &AppPaths, title: &str, edl: &Edl, channel: &str, fingerprint: &str) -> Result<()> {
    crate::uniqueness::record_publication(&p.catalog_db, title, edl, channel)?;
    crate::uniqueness::set_acoustic_fingerprint(&p.catalog_db, &edl.project_id, fingerprint)
}
/// Repetir um recibo já aplicado não muda nada: a publicação só soma trechos novos.
fn replay_publications(p: &AppPaths) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir(p)) else { return Ok(()) };
    let mut files: Vec<_> = entries.flatten().map(|f| f.path())
        .filter(|f| f.extension().is_some_and(|x| x == "publication")).collect();
    files.sort();
    for file in files {
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue, // outro processo já aplicou
            Err(e) => return Err(e.into()),
        };
        // Um recibo ilegível fica no disco, mas não pode travar toda auditoria.
        let Ok((title, edl, channel, fingerprint)) = serde_json::from_slice::<(String, Edl, String, String)>(&bytes) else { continue };
        publish(p, &title, &edl, &channel, &fingerprint)?;
        let _ = fs::remove_file(file);
    }
    Ok(())
}
/// Leva os vínculos de canal para o histórico do Auditor e lê o que já foi feito nesse canal.
pub fn channel_history(p: &AppPaths, project_id: &str) -> Result<crate::creative::HistoryDigest> {
    replay_publications(p)?;
    if p.catalog_db.exists() {
        let mut c = Connection::open(&p.catalog_db)?;
        crate::uniqueness::init_tables(&c)?;
        let tx = c.transaction()?;
        for (project, ch) in assignments(p)? {
            crate::uniqueness::set_project_channel(&tx, &project, &ch)?;
        }
        tx.commit()?;
        crate::uniqueness::protect(&c)?;
    }
    let mut digest = crate::creative::review_channel_history(&p.catalog_db, project_id, 40, &channel(p, project_id)?)?;
    digest.family = crate::project::variation_family(p, project_id);
    Ok(digest)
}
/// Limites do Auditor com os ajustes de Inteligência > Originalidade.
pub fn originality_rules(p: &AppPaths, channel: &str) -> Result<crate::creative::OriginalityRules> {
    let prefs = prefs(p)?;
    let mut rules = crate::creative::OriginalityRules::default();
    if let Some(limit) = prefs["cumulative_block"].as_f64() {
        rules.cumulative_block_pct = (limit > 0.0).then_some(limit.min(100.0));
    }
    rules.drafts_block = prefs["drafts_block"] == true;
    let profile = get(&db(p)?, "channel", channel)?;
    if let Some(pct) = profile["base_min_pct"].as_f64() { rules.base_min_pct = pct.clamp(0.0, 100.0); }
    if let Some(count) = profile["base_min_recordings"].as_f64() { rules.base_min_recordings = count.clamp(1.0, 12.0) as usize; }
    Ok(rules)
}
/// Auditoria desta mixagem contra o histórico como ele está agora.
pub fn originality_now(p: &AppPaths, e: &Edl) -> Result<crate::creative::OriginalityReport> {
    let history = channel_history(p, &e.project_id)?;
    crate::creative::audit_originality(&p.catalog_db, e, &history, &originality_rules(p, &history.channel_id)?)
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn clips(v: &V) -> impl Iterator<Item = &V> {
    v["clips"].as_array().into_iter().flatten()
}
fn num(v: &V, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_default()
}
pub fn enrich(p: &AppPaths, id: &str, usage: &mut HashMap<String, u32>) -> Result<()> {
    let c = db(p)?;
    let ch = channel(p, id)?;
    let profile = get(&c, "channel", &ch)?;
    let groups: HashMap<_,_> = list(&c, "channel")?.into_iter()
        .map(|v| (s(&v,"id").to_owned(),s(&v,"group").to_owned())).collect();
    let mut counts = HashMap::new();
    for (n, r) in list(&c, "mix")?.iter().enumerate() {
        let family = !s(&profile, "group").is_empty()
            && groups.get(s(r,"channel")).is_some_and(|g| g == s(&profile, "group"));
        let weight = if s(r, "channel") == ch {
            6
        } else if family {
            3
        } else {
            1
        };
        let mut seen = HashSet::new();
        for a in clips(r) {
            let key = s(a, "src");
            if seen.insert(key) {
                *counts.entry(key.to_string()).or_insert(0u32) +=
                    if n < 20 { weight * 2 } else { weight }
            }
        }
    }
    for (k, n) in counts {
        let u = usage.entry(k).or_default();
        *u = u.saturating_add(n.min(60))
    }
    Ok(())
}
fn catalog(p: &AppPaths) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(&p.catalog_db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
}
// The WebView represents integers as doubles. Normalize the *identity only*;
// never quantize the playback EDL or its seeds.
fn normalize(v:&mut V) {
    match v {
        V::Number(n)=>{if let Some(x)=n.as_f64(){*v=V::String(format!("{:.12e}",if x==0.{0.}else{x}))}},
        V::Array(a)=>a.iter_mut().for_each(normalize),
        V::Object(m)=>m.values_mut().for_each(normalize),
        _=>{}
    }
}
fn identity(e:&Edl,ch:&str,legacy:bool)->Result<String>{
    let mut mix=serde_json::to_value(e)?;
    for k in ["cached_calibration_gain","chapters","created_at"]{mix.as_object_mut().unwrap().remove(k);}
    if legacy {mix.as_object_mut().unwrap().remove("project_id");} else {normalize(&mut mix)}
    Ok(blake3::hash(&serde_json::to_vec(&(ch,mix))?).to_hex().to_string())
}
fn resolve_id(p:&AppPaths,e:&Edl,ch:&str)->Result<String>{
    let stable=identity(e,ch,false)?;
    let c=db(p)?;
    if !get(&c,"mix",&stable)?.is_null(){return Ok(stable)}
    // Reproduce 3.0's exact on-disk -> queue -> Encoder serialization.
    // Require the same project, channel and unmodified acoustic revision.
    if let Some(info)=crate::project::list_projects(p)?.into_iter().find(|i|i.project_id==e.project_id){
        let file=Path::new(&info.bundle_path).join("edl.json");
        if let Some(saved)=fs::read(file).ok().and_then(|b|serde_json::from_slice::<Edl>(&b).ok()){
            if identity(&saved,ch,false)?==stable {
                let queued:Edl=serde_json::from_slice(&serde_json::to_vec(&saved)?)?;
                for old in [&queued,&saved]{
                    let key=identity(old,ch,true)?;
                    let row=get(&c,"mix",&key)?;
                    if row["project"]==e.project_id && row["channel"]==ch{return Ok(key)}
                }
            }
        }
    }
    Ok(stable)
}
pub fn snapshot(p: &AppPaths, e: &Edl, title: &str, text: &str, ch: &str) -> Result<V> {
    let cat = catalog(p).ok();
    let roots=crate::paths::Settings::load(p).vault_roots;
    let extra=db(p)?;
    let mut sources = HashMap::new();
    let mut items = vec![];
    let solo = e.tracks.iter().any(|t| t.solo == Some(true));
    for t in &e.tracks {
        if t.mute == Some(true) || solo && t.solo != Some(true) {
            continue;
        }
        for x in &t.segments {
            let src = &x.source_clip_id;
            let data=sources.entry(src).or_insert_with(||{
            let mut ac=cat.as_ref().and_then(|c|c.query_row("SELECT blake3_hash,category,spectral_centroid_hz,integrated_lufs,transient_density,duration_sec,analyzed FROM vfx_files WHERE clip_id=?",[src],|r|Ok(json!({"hash":r.get::<_,String>(0)?,"category":r.get::<_,String>(1)?,"hz":r.get::<_,f64>(2)?,"lu":r.get::<_,f64>(3)?,"tr":r.get::<_,f64>(4)?,"duration":r.get::<_,f64>(5)?,"ready":r.get::<_,i64>(6)?}))).ok()).unwrap_or(V::Null);
            // Report-only analysis must never affect the mixer's gain profiles.
            if ac["ready"]==0 {
                let key=if s(&ac,"hash").is_empty(){src.as_str()}else{s(&ac,"hash")};
                let hit=extra.query_row("SELECT hz,lu,tr FROM report_acoustics_v1 WHERE file_id=?",[key],|r|Ok((r.get::<_,f64>(0)?,r.get::<_,f64>(1)?,r.get::<_,f64>(2)?))).ok();
                if let Some((hz,lu,tr))=hit.or_else(||{
                    let d=crate::analysis::analyze_impl(&p.catalog_db,&roots,src,false).ok()?;
                    let tuple=(d.spectral_centroid_hz as f64,d.integrated_lufs as f64,d.transient_density as f64);
                    let _=extra.execute("INSERT OR REPLACE INTO report_acoustics_v1 VALUES (?,?,?,?)",params![key,tuple.0,tuple.1,tuple.2]);
                    Some(tuple)
                }){
                    ac["ready"]=json!(1);
                    ac["hz"]=json!(hz);
                    ac["lu"]=json!(lu);
                    ac["tr"]=json!(tr);
                }
            }
            ac});
            items.push(json!({"src":src,"file":if s(data,"hash").is_empty(){src.as_str()}else{s(data,"hash")},"ac":data,"track":t.id,"name":t.name,"gain":t.gain_db,"seg":x.segment_id,"a":x.source_start_sec,"b":x.source_end_sec,"at":x.timeline_start_sec,"end":x.timeline_end_sec}));
        }
    }
    let hash=resolve_id(p,e,ch)?;
    Ok(
        json!({"id":hash,"project":e.project_id,"title":title,"text":text,"channel":ch,"date":chrono::Local::now().to_rfc3339(),"duration":e.total_duration_sec,"clips":items}),
    )
}
fn words(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| x.len() > 3)
        .map(String::from)
        .collect()
}
/// Identidade canônica de cada gravação do catálogo, a mesma do Auditor de Originalidade.
fn identities(p: &AppPaths) -> Result<HashMap<String, String>> {
    if !p.catalog_db.exists() {
        return Ok(HashMap::new());
    }
    let c = catalog(p)?;
    let mut q = c.prepare("SELECT clip_id,root_folder,rel_path FROM vfx_files")?;
    let rows = q.query_map([], |r| {
        Ok((r.get(0)?, crate::creative::canonical_clip_identity(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
/// Perfil acústico já lido do JSON. `None` quando a gravação não foi analisada.
struct Sound<'a> { category: &'a str, hz: f64, lu: f64, tr: f64, duration: f64 }
impl<'a> Sound<'a> {
    fn of(clip: &'a V) -> Option<Self> {
        let x = &clip["ac"];
        (num(x, "ready") > 0.).then(|| Self { category: s(x, "category"), hz: num(x, "hz"), lu: num(x, "lu"), tr: num(x, "tr"), duration: num(x, "duration") })
    }
    /// Faixas de 60 Hz e 1 LU, as mesmas tolerâncias de `like`: um par parecido cai na mesma faixa ou na vizinha.
    fn bucket(&self) -> (&'a str, i64, i64) {
        (self.category, (self.hz / 60.).floor() as i64, self.lu.floor() as i64)
    }
    fn like(&self, y: &Self) -> bool {
        (self.hz - y.hz).abs() < 60.
            && (self.lu - y.lu).abs() < 1.
            && (self.tr - y.tr).abs() < 0.05
            && (self.duration - y.duration).abs() < 0.8
    }
}
struct Slice { video: usize, a: f64, b: f64, at: f64 }
#[derive(Clone, Default)]
struct Reuse { file: f64, overlap: f64, order: f64, sound: f64 }
/// `ids`: identidade canônica por gravação (ver `identities`). O conteúdo idêntico (`file`) também conta.
fn audit(cur: &V, history: &[V], ids: &HashMap<String, String>) -> V {
    const MAX_FLAGS: usize = 100;
    let keys = |x| [s(x, "file"), ids.get(s(x, "src")).map_or("", String::as_str)];
    let wanted: HashSet<&str> = clips(cur).flat_map(keys).filter(|k| !k.is_empty()).collect();
    let mut slices: HashMap<&str, Vec<Slice>> = HashMap::new();
    let mut sounds: HashMap<(&str, i64, i64), Vec<(usize, Sound)>> = HashMap::new();
    for (video, r) in history.iter().enumerate().filter(|(_, r)| r["id"] != cur["id"]) {
        let mut heard = HashSet::new();
        for y in clips(r) {
            for k in keys(y).into_iter().filter(|k| wanted.contains(k)) {
                slices.entry(k).or_default().push(Slice { video, a: num(y, "a"), b: num(y, "b"), at: num(y, "at") });
            }
            if heard.insert(s(y, "src")) {
                if let Some(sound) = Sound::of(y) {
                    sounds.entry(sound.bucket()).or_default().push((video, sound));
                }
            }
        }
    }
    let same_channel: Vec<bool> = history.iter().map(|r| r["channel"] == cur["channel"]).collect();
    // Outra revisão deste mesmo projeto não é um vídeo anterior do canal.
    let in_channel: Vec<bool> = history.iter().zip(&same_channel)
        .map(|(r, same)| *same && (r["project"].is_null() || r["project"] != cur["project"])).collect();

    let total = clips(cur)
        .map(|x| (num(x, "end") - num(x, "at")).max(0.))
        .sum::<f64>()
        .max(0.01);
    let mut reuse = vec![Reuse::default(); history.len()];
    let mut cumulative = 0.;
    let mut flags = vec![];
    let mut seen = HashSet::new();
    let mut similar: HashMap<&str, HashSet<usize>> = HashMap::new();
    for x in clips(cur) {
        let len = (num(x, "end") - num(x, "at")).max(0.);
        let (a, b, at) = (num(x, "a"), num(x, "b"), num(x, "at"));
        let source = (b - a).max(0.001);
        // Por vídeo: maior fração repetida e se toca na mesma altura da timeline.
        let mut hits: HashMap<usize, (f64, bool)> = HashMap::new();
        let mut windows = vec![];
        for y in keys(x).into_iter().filter_map(|k| slices.get(k)).flatten() {
            let ov = ((b.min(y.b) - a.max(y.a)) / source).clamp(0., 1.);
            let hit = hits.entry(y.video).or_default();
            hit.0 = hit.0.max(ov);
            hit.1 |= (at - y.at).abs() < 15.;
            if ov > 0. && in_channel[y.video] {
                windows.push([y.a, y.b]);
            }
        }
        crate::creative::merge(&mut windows);
        cumulative += len * (windows.iter().map(|w| crate::creative::overlap([a, b], *w)).sum::<f64>() / source).min(1.);
        for (&video, &(ov, near)) in &hits {
            let r = &mut reuse[video];
            r.file += len;
            r.overlap += len * ov;
            if near {
                r.order += len
            }
        }
        for &video in similar.entry(s(x, "src")).or_insert_with(|| {
            let Some(sound) = Sound::of(x) else { return HashSet::new() };
            let (category, hz, lu) = sound.bucket();
            (hz - 1..=hz + 1).flat_map(|hz| (lu - 1..=lu + 1).map(move |lu| (category, hz, lu)))
                .filter_map(|k| sounds.get(&k)).flatten()
                .filter(|(_, y)| sound.like(y)).map(|(video, _)| *video).collect()
        }).iter() {
            if !hits.contains_key(&video) {
                reuse[video].sound += len
            }
        }
        // O vídeo mais recente que repete 40% ou mais do trecho.
        if let Some((video, ov)) = hits.iter().filter(|(_, h)| h.0 >= 0.4).map(|(v, h)| (*v, h.0)).min_by_key(|h| h.0) {
            if seen.insert(s(x, "seg")) {
                let r = &history[video];
                flags.push((video, json!({"seg":x["seg"],"name":x["name"],"at":x["at"],"a":x["a"],"b":x["b"],"title":r["title"],"channel":r["channel"],"pct":(ov*100.).round()})));
            }
        }
    }
    flags.sort_by_key(|f| f.0);
    let total_flags = flags.len();

    let mut same = V::Null;
    let mut other = V::Null;
    let tokens = words(s(cur, "text"));
    for (video, r) in history.iter().enumerate().filter(|(_, r)| r["id"] != cur["id"]) {
        let target = if same_channel[video] { &mut same } else { &mut other };
        let Reuse { file, overlap, order, sound } = reuse[video];
        let w = words(s(r, "text"));
        let sim = tokens.intersection(&w).count() as f64 / tokens.union(&w).count().max(1) as f64;
        let risk = ((file * 0.4 + overlap * 0.30 + order * 0.12 + sound * 0.08) / total
            + sim * 0.10)
            .min(1.);
        if target.is_null() || risk > num(target, "risk") {
            *target = json!({"title":r["title"],"channel":r["channel"],"risk":risk,"file":file/total,"overlap":overlap/total,"order":order/total,"sound":sound/total,"text":sim,"score":(100.-100.*risk).round()});
        }
    }
    json!({"same":same,"other":other,"flags":flags.into_iter().take(MAX_FLAGS).map(|f| f.1).collect::<Vec<_>>(),"total_flags_count":total_flags,
        "cumulative_channel_risk":cumulative/total,"count":clips(cur).count(),"analyzed":clips(cur).filter(|a|num(&a["ac"],"ready")>0.).count()})
}

pub fn record(p: &AppPaths, v: &V) -> Result<()> {
    let mut c = db(p)?;
    let tx = c.transaction()?;
    ensure!(
        !s(v, "id").is_empty() && !s(v, "channel").is_empty(),
        "Obra sem identificação"
    );
    let old=get(&tx,"mix",s(v,"id"))?;
    let mut updated=v.clone();
    if !old.is_null(){updated["date"]=old["date"].clone();}
    let v=&updated;
    {
        put(&tx, "mix", s(v, "id"), v)?;
        let mut summary = v.clone();
        let mut gains = HashMap::new();
        for a in clips(v) {
            let cat = s(&a["ac"], "category");
            if !cat.is_empty() {
                gains.insert(cat, num(a, "gain"));
            }
        }
        summary["gains"] = json!(gains);
        summary.as_object_mut().unwrap().remove("clips");
        put(&tx, "summary", s(v, "id"), &summary)?;
    }
    put(
        &tx,
        "job",
        s(v, "job"),
        &json!({"mix":v["id"],"files":v["files"],"job":v["job"]}),
    )?;
    tx.commit()?;
    Ok(())
}
pub fn durable_record(p: &AppPaths, v: &V) -> Result<()> {
    let file = dir(p).join(format!("{}.receipt", id()));
    util::atomic_write(&file, &serde_json::to_vec(v)?)?;
    record(p, v)?;
    fs::remove_file(file)?;
    Ok(())
}
pub fn prefs(p: &AppPaths) -> Result<V> {
    get(&db(p)?, "setting", "prefs")
}
pub fn control(p: &AppPaths, op: &str, v: V) -> Result<V> {
    let mut c = db(p)?;
    match op {
        "read" => {
            let _ = replay_publications(p); // a auditoria repete e mostra o erro
            for f in fs::read_dir(dir(p))?.flatten() {
                if f.path().extension().is_some_and(|x| x == "receipt") {
                    if let Ok(bytes) = fs::read(f.path()) {
                        if let Ok(data) = serde_json::from_slice(&bytes) {
                            if record(p, &data).is_ok() {
                                let _ = fs::remove_file(f.path());
                            }
                        }
                    }
                }
            }
            let mut history = list(&c, "summary")?;
            if history.len()
                != c.query_row("SELECT COUNT(*) FROM docs WHERE kind='mix'", [], |row| {
                    row.get::<_, usize>(0)
                })?
            {
                history = list(&c, "mix")?;
                for r in &mut history {
                    let mut balance = HashMap::new();
                    for a in clips(r) {
                        let cat = s(&a["ac"], "category");
                        if !cat.is_empty() {
                            balance.insert(cat.to_owned(), num(a, "gain"));
                        }
                    }
                    r["gains"] = json!(balance);
                    r.as_object_mut().unwrap().remove("clips");
                    put(&c, "summary", s(r, "id"), r)?;
                }
            }
            return Ok(
                json!({"channels":list(&c,"channel")?,"selected":selected(p)?,"prefs":prefs(p)?,"history":history,"posts":list(&c,"post")?,"path":dir(p),"last":get(&c,"setting","last")?}),
            );
        }
        "channel" | "post" => {
            if op == "channel" {
                ensure!(!s(&v, "name").trim().is_empty(), "Informe o nome do canal");
            }
            let k = if s(&v, "id").is_empty() {
                id()
            } else {
                s(&v, "id").to_string()
            };
            let mut a = v;
            a["id"] = json!(k);
            let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if op == "channel" {
                let name = s(&a,"name").split_whitespace().collect::<Vec<_>>().join(" ");
                let normalized = name.to_lowercase();
                let old = get(&tx,"channel",&k)?;
                if s(&old,"name") != name {
                    ensure!(!list(&tx,"channel")?.iter().any(|x| s(x,"id") != k &&
                        s(x,"name").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase() == normalized),
                        "Já existe um canal com esse nome. Escolha outro nome ou selecione o canal existente.");
                }
                a["name"] = json!(name);
                if a["group"].is_string() {a["group"]=json!(s(&a,"group").trim());}
            }
            put(&tx, op, &k, &a)?;
            if op == "channel" {
                put(&tx, "setting", "selected", &json!(k))?;
            }
            tx.commit()?;
        }
        "select" => {
            ensure!(
                !get(&c, "channel", s(&v, "id"))?.is_null(),
                "Canal desconhecido"
            );
            put(&c, "setting", "selected", &v["id"])?;
        }
        "prefs" | "last" => put(&c, "setting", op, &v)?,
        "protect" => put(&c, "protected", s(&v, "project"), &v)?,
        _ => anyhow::bail!("Ação desconhecida"),
    }
    Ok(V::Null)
}
pub fn report(p: &AppPaths, cur: &V) -> Result<V> {
    let c = db(p)?;
    let mut a = audit(cur, &list(&c, "mix")?, &identities(p)?);
    a["id"] = cur["id"].clone();
    a["channel"] = cur["channel"].clone();
    a["project"] = cur["project"].clone();
    a["protected"] = get(&c, "protected", s(cur, "project"))?["ids"].clone();
    put(&c, "audit", s(cur, "id"), &a)?;
    Ok(a)
}
pub fn propose(p: &AppPaths, cur: &V, seg: &str) -> Result<V> {
    let c = db(p)?;
    ensure!(
        !get(&c, "protected", s(cur, "project"))?["ids"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|x| x == seg)),
        "Trecho protegido"
    );
    let clip = clips(cur)
        .find(|x| x["seg"] == seg)
        .context("Trecho ausente")?;
    let mut usage = HashMap::new();
    enrich(p, s(cur, "project"), &mut usage)?;
    let cat = catalog(p)?;
    let mut query=cat.prepare("SELECT clip_id,filename,root_folder,rel_path,blake3_hash FROM vfx_files WHERE category=? AND duration_sec>=? ORDER BY abs(spectral_centroid_hz-?)+80*abs(integrated_lufs-?)")?;
    let mut best = None;
    let mut rank = u32::MAX;
    for row in query.query_map(
        params![
            s(&clip["ac"], "category"),
            num(clip, "b"),
            num(&clip["ac"], "hz"),
            num(&clip["ac"], "lu")
        ],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        },
    )? {
        let (id, name, root, path, hash) = row?;
        let score = *usage.get(&id).unwrap_or(&0);
        if score >= rank
            || clips(cur).any(|a| a["src"] == id || a["file"] == hash)
            || !Path::new(&root).join(path).is_file()
        {
            continue;
        }
        best = Some(json!({"src":id,"name":name,"old":clip["src"]}));
        rank = score;
        if score == 0 {
            break;
        }
    }
    if best.is_none() {
        let limit = num(&clip["ac"], "duration");
        let width = num(clip, "b") - num(clip, "a");
        if width > 0. && width < limit {
            let rows = list(&c, "mix")?;
            let mut occupied: Vec<(f64, f64)> = rows
                .iter()
                .flat_map(clips)
                .chain(clips(cur))
                .filter(|a| a["file"] == clip["file"])
                .map(|x| (num(x, "a"), num(x, "b")))
                .collect();
            occupied.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut start = 0f64;
            for (a, b) in occupied.into_iter().chain(std::iter::once((limit, limit))) {
                if a - start >= width {
                    return Ok(
                        json!({"src":clip["src"],"old":clip["src"],"name":format!("Mesmo arquivo · origem {:.1} a {:.1} s",start,start+width),"start":start,"end":start+width}),
                    );
                }
                start = start.max(b);
            }
        }
    }
    best.context("Sem outra tomada da mesma categoria com duração suficiente. Proteja o trecho ou ajuste a origem na timeline.")
}
fn key(pw: &str, salt: &[u8]) -> Result<Aes256Gcm> {
    ensure!(
        pw.chars().count() >= 10,
        "Use uma senha de pelo menos 10 caracteres"
    );
    let mut buf = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pw.as_bytes(), salt, 600000, &mut buf);
    Ok(Aes256Gcm::new((&buf).into()))
}
/// O histórico do Auditor, já conferido com a cópia protegida.
fn originality(p: &AppPaths) -> Result<Connection> {
    let c = crate::catalog::init_db(&p.catalog_db)?;
    crate::uniqueness::init_tables(&c)?;
    Ok(c)
}
pub fn backup(p: &AppPaths, pw: &str, folder: &Path) -> Result<PathBuf> {
    ensure!(folder.is_absolute(), "Selecione uma pasta absoluta");
    let c = db(p)?;
    let mut q = c.prepare("SELECT kind,k,v,stamp FROM docs WHERE kind!='setting'")?;
    let mut rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let now = chrono::Utc::now().timestamp();
    for (project, tables) in crate::uniqueness::export_history(&originality(p)?)? {
        rows.push(("originality".into(), project, tables.to_string(), now));
    }
    let mut buf = b"BRUMA03".to_vec();
    let mut salt = [0; 28];
    OsRng.fill_bytes(&mut salt);
    buf.extend_from_slice(&salt);
    buf.extend(
        key(pw, &salt[..16])?
            .encrypt((&salt[16..]).into(), serde_json::to_vec(&rows)?.as_slice())
            .map_err(|_| anyhow::anyhow!("Falha de criptografia"))?,
    );
    fs::create_dir_all(folder)?;
    let file = folder.join(format!(
        "Bruma-{}-{}.brumamemory",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        id()
    ));
    util::atomic_write(&file, &buf)?;
    Ok(file)
}
pub fn restore(p: &AppPaths, pw: &str, file: &Path, apply: bool) -> Result<usize> {
    ensure!(
        file.extension().is_some_and(|e| e == "brumamemory")
            && file.metadata()?.len() <= 512 * 1024 * 1024,
        "Arquivo incompatível"
    );
    let raw = fs::read(file)?;
    ensure!(
        raw.len() > 51 && raw.starts_with(b"BRUMA03"),
        "Versão de backup incompatível"
    );
    let bytes = key(pw, &raw[7..23])?
        .decrypt((&raw[23..35]).into(), &raw[35..])
        .map_err(|_| anyhow::anyhow!("Senha incorreta ou backup danificado"))?;
    let rows: Vec<(String, String, String, i64)> = serde_json::from_slice(&bytes)?;
    let mut c = db(p)?;
    let tx = c.transaction()?;
    let mut history = originality(p)?;
    let audit = history.transaction()?;
    let mut n = 0;
    for (t, k, v, time) in rows {
        ensure!(
            matches!(
                t.as_str(),
                "channel" | "project" | "mix" | "summary" | "job" | "post" | "protected" | "audit" | "originality"
            ),
            "Registro inválido"
        );
        let obj: V = serde_json::from_str(&v)?;
        ensure!(
            if t == "project" {
                obj.is_string()
            } else {
                obj.is_object()
            },
            "Formato inválido"
        );
        if t == "originality" {
            n += usize::from(crate::uniqueness::import_history(&audit, &k, &obj)?);
            continue;
        }
        if t == "channel"
            && k == "main"
            && get(&tx, "channel", "main")?["name"] == "Meu canal"
            && list(&tx, "mix")?.is_empty()
        {
            put(&tx, &t, &k, &obj)?;
            continue;
        }
        n += tx.execute(
            "INSERT OR IGNORE INTO docs(kind,k,v,stamp) VALUES(?,?,?,?)",
            params![t, k, v, time],
        )?;
    }
    if apply {
        audit.commit()?;
        tx.commit()?;
        crate::uniqueness::protect(&history)?;
    }
    Ok(n)
}
pub fn retain(folder: &Path) -> Result<()> {
    let mut entries = vec![];
    for entry in fs::read_dir(folder)?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.len() != 70
            || !name.is_ascii()
            || !name.starts_with("Bruma-")
            || !name.ends_with(".brumamemory")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        if uuid::Uuid::parse_str(&name[22..58]).is_err() {
            continue;
        }
        if let Ok(d) = chrono::NaiveDateTime::parse_from_str(&name[6..21], "%Y%m%d-%H%M%S") {
            entries.push((d, entry.path()))
        }
    }
    entries.sort_by(|a, b| b.cmp(a));
    let mut days = HashSet::new();
    let mut weeks = HashSet::new();
    let mut months = HashSet::new();
    for (i, (d, path)) in entries.into_iter().enumerate() {
        let a = days.insert(d.format("%F").to_string()) && days.len() <= 14;
        let b = weeks.insert(d.format("%G-%V").to_string()) && weeks.len() <= 8;
        let c = months.insert(d.format("%Y-%m").to_string()) && months.len() <= 12;
        if i >= 3 && !a && !b && !c {
            use std::io::Read;
            let mut magic = [0; 7];
            if fs::File::open(&path)?.read_exact(&mut magic).is_ok() && &magic == b"BRUMA03" {
                fs::remove_file(path)?
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_roundoff_and_distinct_revisions(){
        let mut a=json!({"seed":18446744073709551321u64,"gain":-2.0000000000000004});
        let mut b=json!({"seed":18446744073709552000f64,"gain":-2});
        let mut d=json!({"seed":18446744073709552000f64,"gain":-2.1});
        normalize(&mut a);normalize(&mut b);normalize(&mut d);
        assert_eq!(a,b);assert_ne!(a,d);
    }
    fn root() -> AppPaths {
        AppPaths::resolve(Some(std::env::temp_dir().join(format!("bruma3-{}", id())))).unwrap()
    }
    #[test]
    fn channel_identity_and_bindings() {
        let p = root();
        control(&p,"channel",json!({"name":"  Chuva   à noite  "})).unwrap();
        let id = selected(&p).unwrap();
        bind(&p,"casa",&id).unwrap();
        assert!(control(&p,"channel",json!({"name":"CHUVA À NOITE"})).is_err());
        assert!(control(&p,"channel",json!({"name":"  "})).is_err());
        assert!(bind(&p,"casa","ausente").is_err());
        assert_eq!(selected(&p).unwrap(),id);
        control(&p,"channel",json!({"name":"Noite","id":id})).unwrap();
        control(&p,"select",json!({"id":"main"})).unwrap();
        assert_eq!(assignments(&p).unwrap()["casa"],id);
        assert_eq!(channel(&p,"antigo").unwrap(),"main");
        assert_eq!(list(&db(&p).unwrap(),"channel").unwrap().len(),2);
    }
    #[test]
    fn channel_template_is_saved_and_shapes_new_mixes() {
        let p = root();
        control(&p, "channel", json!({"name":"Sono","template":{"dsp":{"id":"vidro","patch":{"highpass_hz":32,"reverb_mix":0.14}},
            "bed":{"kind":"pink","level_db":-30.0},"headphone":true,"sensations":["dormir_profundo"]}})).unwrap();
        let id = selected(&p).unwrap();
        let mut edl = crate::uniqueness::tests::make_edl("novo", "clip_a", 0.0, 60.0);
        let mut wind = edl.tracks[0].clone();
        (wind.id, wind.role, wind.dsp_chain) = ("vento".into(), crate::edl::TrackRole::SecondaryTexture, None);
        edl.tracks[0].dsp_chain = Some(crate::edl::DspChain { tape_warmth_pct: Some(9.0), ..Default::default() });
        edl.tracks.push(wind);
        let before = serde_json::to_value(&edl).unwrap();
        apply_template(&mut edl, &channel_template(&p, "main").unwrap()).unwrap();
        assert_eq!(serde_json::to_value(&edl).unwrap(), before, "canal sem modelo não muda nada");
        apply_template(&mut edl, &channel_template(&p, &id).unwrap()).unwrap();
        let chain = edl.tracks[0].dsp_chain.as_ref().unwrap();
        assert_eq!((chain.highpass_hz, chain.reverb_mix, chain.tape_warmth_pct), (Some(32.0), Some(0.14), Some(9.0)));
        assert!(edl.tracks[1].dsp_chain.is_none());
        assert_eq!(edl.acoustic_bed.unwrap().level_db, -30.0);
        assert_eq!((edl.headphone_binaural, edl.headphone_bs2b), (Some(true), Some(true)));
        apply_template(&mut edl, &json!({"bed":false})).unwrap();
        assert!(edl.acoustic_bed.is_none());
    }
    fn sample(ch: &str, k: &str) -> V {
        json!({"id":k,"job":id(),"channel":ch,"title":"Cabana","text":"chuva constante","clips":[{"src":"orig","file":"hash","a":0,"b":40,"at":0,"end":40,"seg":"x"}]})
    }
    #[test]
    fn separate_channels_and_dedupe() -> Result<()> {
        let p = root();
        control(&p, "channel", json!({"name":"Serra"}))?;
        let ch = selected(&p)?;
        bind(&p, "proj", &ch)?;
        control(&p, "select", json!({"id":"main"}))?;
        assert_eq!(channel(&p, "proj")?, ch);
        for _ in 0..2 {
            durable_record(&p, &sample(&ch, "one"))?
        }
        let r = control(&p, "read", V::Null)?;
        assert_eq!(r["history"].as_array().unwrap().len(), 1);
        let a = report(&p, &sample("main", "two"))?;
        assert!(a["same"].is_null());
        assert_eq!(a["other"]["overlap"], 1.0);
        assert_eq!(a["flags"][0]["seg"], "x");
        let mut usage = HashMap::new();
        enrich(&p, "proj", &mut usage)?;
        assert_eq!(usage["orig"], 12);
        Ok(())
    }
    fn clip(src: &str, from: f64, to: f64, at: f64) -> V {
        json!({"src":src,"file":format!("hash-{src}"),"a":from,"b":to,"at":at,"end":at+to-from,"seg":format!("{src}@{at}")})
    }
    #[test]
    fn same_recording_counts_across_formats_and_videos() {
        let ids: HashMap<String, String> = [("wav", "Chuva/Telhado.wav"), ("mp3", "Chuva\\Telhado.mp3"), ("used", "Chuva/(USADO) Telhado.wav"), ("sea", "Mar.wav")]
            .map(|(src, path)| (src.to_string(), crate::creative::canonical_clip_identity("D:\\VFX", path))).into();
        let video = |id: &str, ch: &str, clips: Vec<V>| json!({"id":id,"project":id,"channel":ch,"title":id,"text":"","clips":clips});
        let cur = video("novo", "chuva", vec![clip("wav", 0., 100., 0.), clip("sea", 0., 100., 100.)]);
        let past = [
            video("a", "chuva", vec![clip("mp3", 0., 40., 0.)]),
            video("b", "chuva", vec![clip("used", 30., 60., 0.)]),
            video("c", "outro", vec![clip("wav", 0., 100., 0.)]),
        ];
        let a = audit(&cur, &past, &ids);
        assert_eq!(a["same"]["overlap"], 0.2);
        assert_eq!(a["other"]["overlap"], 0.5);
        assert!((num(&a, "cumulative_channel_risk") - 0.3).abs() < 1e-9, "a união de a e b cobre 60 dos 200 s: {a}");
        let mut again = cur.clone();
        again["id"] = json!("outra revisão");
        assert_eq!(audit(&cur, &[again], &ids)["cumulative_channel_risk"], 0.0);

        let many = video("novo", "chuva", (0..150).map(|i| clip("wav", 0., 40., i as f64 * 40.)).collect());
        let a = audit(&many, &past, &ids);
        assert_eq!((a["flags"].as_array().unwrap().len(), &a["total_flags_count"]), (100, &json!(150)));
    }
    /// 100 projetos com 300 trechos cada, perfis acústicos diferentes e 60 gravações por projeto.
    fn library() -> (V, Vec<V>) {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let acoustics: Vec<V> = (0..600).map(|i| json!({"ready":1,"category":format!("tipo{}", i % 3),"hz":rng.gen_range(300.0..4000.0),
            "lu":rng.gen_range(-40.0..-12.0),"tr":rng.gen_range(0.0..0.2),"duration":rng.gen_range(60.0..64.0)})).collect();
        let mut videos: Vec<V> = (0..101).map(|v| {
            let pool: Vec<usize> = (0..60).map(|_| rng.gen_range(0..600)).collect();
            let clips: Vec<V> = (0..300).map(|i| {
                let n = pool[rng.gen_range(0..60)];
                let from = rng.gen_range(0.0..30.0);
                let mut c = clip(&format!("g{n}"), from, from + 30., i as f64 * 120.);
                c["ac"] = acoustics[n].clone();
                c
            }).collect();
            json!({"id":format!("m{v}"),"project":format!("p{v}"),"channel":if v % 2 == 0 {"chuva"} else {"outro"},"title":format!("v{v}"),"text":"chuva constante no telhado","clips":clips})
        }).collect();
        (videos.remove(0), videos)
    }
    #[test]
    fn similar_sound_crosses_the_bucket_edge() {
        let one = |id: &str, hz: f64, lu: f64| {
            let mut c = clip(id, 0., 30., 0.);
            c["ac"] = json!({"ready":1,"category":"chuva","hz":hz,"lu":lu,"tr":0.1,"duration":60});
            json!({"id":id,"channel":"main","text":"","clips":[c]})
        };
        let sound = |hz, lu| audit(&one("novo", 599., -20.1), &[one("velho", hz, lu)], &HashMap::new())["same"]["sound"].clone();
        assert_eq!(sound(650., -19.5), 1.0);
        assert_eq!(sound(660., -19.5), 0.0);
    }
    #[test]
    fn audits_a_hundred_projects_in_under_50_ms() {
        let (cur, history) = library();
        // O melhor de cinco: os outros testes disputam o processador.
        let best = (0..5).map(|_| { let t = std::time::Instant::now(); audit(&cur, &history, &HashMap::new()); t.elapsed() }).min().unwrap();
        eprintln!("auditoria: {best:?}");
        assert!(best.as_millis() < 50, "{best:?}");
    }
    fn lose_catalog(p: &AppPaths) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", p.catalog_db.display()));
        }
        assert!(!p.catalog_db.exists());
    }
    /// Um vídeo publicado com direção criativa e um rascunho.
    fn seed_history(p: &AppPaths) -> Result<Vec<(String, V)>> {
        use crate::{creative, uniqueness::{self, tests::make_edl}};
        uniqueness::record_publication(&p.catalog_db, "Publicado", &make_edl("pub", "clip_a", 0.25, 90.1), "main")?;
        uniqueness::set_acoustic_fingerprint(&p.catalog_db, "pub", &"80".repeat(18))?;
        creative::record_brief(&p.catalog_db, "pub", "Publicado", &creative::generate_brief(7, 0, 0, 4))?;
        uniqueness::record_project_edl(&p.catalog_db, "Rascunho", &make_edl("ras", "clip_b", 5.0, 60.0))?;
        uniqueness::export_history(&originality(p)?)
    }
    #[test]
    fn originality_survives_a_lost_catalog() -> Result<()> {
        let p = root();
        let before = seed_history(&p)?;
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].1["projects_history"][0]["acoustic_fingerprint"], "80".repeat(18));
        for table in ["projects_history", "used_slices", "layer_pairings", "creative_history"] {
            assert_eq!(before[0].1[table].as_array().map(Vec::len), Some(1), "{table}");
        }
        lose_catalog(&p);
        assert_eq!(crate::uniqueness::export_history(&originality(&p)?)?, before);
        // Cópia danificada: é refeita a partir do catálogo.
        let copy = dir(&p).join("originality_history.sqlite");
        fs::write(&copy, b"isto nao e um banco de dados sqlite")?;
        originality(&p)?;
        lose_catalog(&p);
        assert_eq!(crate::uniqueness::export_history(&originality(&p)?)?, before);
        Ok(())
    }
    #[test]
    fn backup_brings_originality_back() -> Result<()> {
        let p = root();
        let before = seed_history(&p)?;
        let pw = "senha-longa-de-teste";
        let f = backup(&p, pw, &dir(&p))?;
        lose_catalog(&p);
        fs::remove_file(dir(&p).join("originality_history.sqlite"))?;
        assert!(crate::uniqueness::export_history(&originality(&p)?)?.is_empty());
        assert_eq!(restore(&p, pw, &f, false)?, 2);
        assert!(crate::uniqueness::export_history(&originality(&p)?)?.is_empty());
        restore(&p, pw, &f, true)?;
        assert_eq!(crate::uniqueness::export_history(&originality(&p)?)?, before);
        assert_eq!(restore(&p, pw, &f, true)?, 0);
        assert_eq!(crate::uniqueness::export_history(&originality(&p)?)?, before);
        Ok(())
    }
    #[test]
    fn failed_publication_is_replayed_before_auditing() -> Result<()> {
        let p = root();
        let edl = crate::uniqueness::tests::make_edl("saiu", "clip", 0.0, 60.0);
        let twin = crate::uniqueness::tests::make_edl("copia", "clip", 0.0, 60.0);
        let c = crate::catalog::init_db(&p.catalog_db)?;
        crate::uniqueness::init_tables(&c)?;
        c.execute_batch("CREATE TRIGGER falha BEFORE INSERT ON projects_history BEGIN SELECT RAISE(ABORT, 'falha simulada'); END")?;
        assert!(publish_export(&p, "Saiu", &edl, "main", "abc").is_err());
        assert!(originality_now(&p, &twin).is_err(), "auditar sem o recibo aprovaria uma cópia");
        c.execute_batch("DROP TRIGGER falha")?;
        assert!(originality_now(&p, &twin)?.blocks);
        assert!(!fs::read_dir(dir(&p))?.flatten().any(|f| f.path().extension().is_some_and(|x| x == "publication")));
        fs::write(dir(&p).join("0.publication"), "ilegível")?;
        assert!(originality_now(&p, &twin)?.blocks);
        Ok(())
    }
    #[test]
    fn altered_audio_and_recovery() -> Result<()> {
        let p = root();
        let a = sample("main", "one");
        util::atomic_write(&dir(&p).join("x.receipt"), &serde_json::to_vec(&a)?)?;
        control(&p, "read", V::Null)?;
        assert!(!dir(&p).join("x.receipt").exists());
        let mut b = sample("main", "new");
        b["clips"][0]["a"] = json!(30);
        b["clips"][0]["b"] = json!(70);
        let r = report(&p, &b)?;
        assert_eq!(r["same"]["overlap"], 0.25);
        assert!(r["flags"].as_array().unwrap().is_empty());
        Ok(())
    }
    #[test]
    fn backup_restore_rollback_authentication() -> Result<()> {
        let p = root();
        let dst = root();
        record(&p, &sample("main", "unique"))?;
        let pw = "senha-longa-de-teste";
        let f = backup(&p, pw, &dir(&p))?;
        assert!(restore(&dst, "outra-senha!", &f, true).is_err());
        assert!(restore(&dst, pw, &f, false)? > 0);
        assert!(list(&db(&dst)?, "mix")?.is_empty());
        restore(&dst, pw, &f, true)?;
        assert_eq!(restore(&dst, pw, &f, true)?, 0);
        assert_eq!(list(&db(&dst)?, "mix")?.len(), 1);
        let mut data = fs::read(&f)?;
        data[46] ^= 1;
        fs::write(&f, &data)?;
        assert!(restore(&dst, pw, &f, true).is_err());
        Ok(())
    }
}
