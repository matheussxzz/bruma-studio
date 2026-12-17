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
fn acoustic(a: &V, b: &V) -> bool {
    let (x, y) = (&a["ac"], &b["ac"]);
    num(x, "ready") > 0.
        && num(y, "ready") > 0.
        && s(x, "category") == s(y, "category")
        && (num(x, "hz") - num(y, "hz")).abs() < 60.
        && (num(x, "lu") - num(y, "lu")).abs() < 1.
        && (num(x, "tr") - num(y, "tr")).abs() < 0.05
        && (num(x, "duration") - num(y, "duration")).abs() < 0.8
}
fn audit(cur: &V, history: &[V]) -> V {
    let mut same = V::Null;
    let mut other = V::Null;
    let mut flags = vec![];
    let mut seen = HashSet::new();
    let tokens = words(s(cur, "text"));
    let total = clips(cur)
        .map(|x| (num(x, "end") - num(x, "at")).max(0.))
        .sum::<f64>()
        .max(0.01);
    for r in history {
        if r["id"] == cur["id"] {
            continue;
        }
        let target = if r["channel"] == cur["channel"] {
            &mut same
        } else {
            &mut other
        };
        let mut file = 0.;
        let mut overlap = 0.;
        let mut sound = 0.;
        let mut order = 0.;
        let mut by_file: HashMap<&str, Vec<&V>> = HashMap::new();
        for y in clips(r) {
            by_file.entry(s(y, "file")).or_default().push(y)
        }
        for x in clips(cur) {
            let len = (num(x, "end") - num(x, "at")).max(0.);
            let matches = by_file.get(s(x, "file"));
            let mut ov = 0f64;
            if let Some(ms) = matches {
                file += len;
                for y in ms {
                    ov = ov.max(
                        ((num(x, "b").min(num(y, "b")) - num(x, "a").max(num(y, "a")))
                            / (num(x, "b") - num(x, "a")).max(0.001))
                        .clamp(0., 1.),
                    )
                }
                overlap += len * ov;
                if ms.iter().any(|y| (num(x, "at") - num(y, "at")).abs() < 15.) {
                    order += len
                }
            } else if clips(r).any(|y| acoustic(x, y)) {
                sound += len
            }
            if ov >= 0.4 && flags.len() < 100 && seen.insert(s(x, "seg")) {
                flags.push(json!({"seg":x["seg"],"name":x["name"],"at":x["at"],"a":x["a"],"b":x["b"],"title":r["title"],"channel":r["channel"],"pct":(ov*100.).round()}));
            }
        }
        let w = words(s(r, "text"));
        let sim = tokens.intersection(&w).count() as f64 / tokens.union(&w).count().max(1) as f64;
        let risk = ((file * 0.4 + overlap * 0.30 + order * 0.12 + sound * 0.08) / total
            + sim * 0.10)
            .min(1.);
        if target.is_null() || risk > num(target, "risk") {
            *target = json!({"title":r["title"],"channel":r["channel"],"risk":risk,"file":file/total,"overlap":overlap/total,"order":order/total,"sound":sound/total,"text":sim,"score":(100.-100.*risk).round()});
        }
    }
    json!({"same":same,"other":other,"flags":flags,"count":clips(cur).count(),"analyzed":clips(cur).filter(|a|num(&a["ac"],"ready")>0.).count()})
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
    let mut a = audit(cur, &list(&c, "mix")?);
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
pub fn backup(p: &AppPaths, pw: &str, folder: &Path) -> Result<PathBuf> {
    ensure!(folder.is_absolute(), "Selecione uma pasta absoluta");
    let c = db(p)?;
    let mut q = c.prepare("SELECT kind,k,v,stamp FROM docs WHERE kind!='setting'")?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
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
    let mut n = 0;
    for (t, k, v, time) in rows {
        ensure!(
            matches!(
                t.as_str(),
                "channel" | "project" | "mix" | "summary" | "job" | "post" | "protected" | "audit"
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
        tx.commit()?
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
