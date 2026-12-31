use super::*;
use anyhow::{ensure, Context};
use std::time::Duration;
fn strv<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn vault(p: &AppPaths) -> anyhow::Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "BrumaCreativeMemory",
        &p.data_dir.to_string_lossy(),
    )?)
}
fn backup(p: &AppPaths, pass: &str) -> anyhow::Result<Value> {
    let settings = memory::prefs(p)?;
    let mut copies = vec![];
    for k in ["folder", "drive"] {
        let path = strv(&settings, k);
        if path.is_empty() {
            continue;
        }
        let dst = Path::new(path).join("Bruma Creative Memory");
        let saved = memory::backup(p, pass, &dst)?;
        copies.push(saved);
        memory::retain(&dst)?;
    }
    ensure!(
        !copies.is_empty(),
        "Escolha uma pasta de backup e salve os ajustes."
    );
    let status = json!({"when":util::now_iso(),"files":copies});
    memory::control(p, "last", status.clone())?;
    Ok(status)
}
pub fn after_change(p: AppPaths) {
    if memory::prefs(&p).is_ok_and(|v| v["auto"] == true) {
        std::thread::spawn(move || {
            if let Err(e) = vault(&p)
                .and_then(|v| Ok(v.get_password()?))
                .and_then(|pw| backup(&p, &pw))
            {
                let _ = memory::control(
                    &p,
                    "last",
                    json!({"when":util::now_iso(),"error":e.to_string()}),
                );
            }
        });
    }
}
fn local(op: &str, v: &Value) -> anyhow::Result<Value> {
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(if op == "pull" { 1200 } else { 240 }))
        .build()?;
    let mut api = None;
    for port in [19473, 11434] {
        let url = format!("http://127.0.0.1:{port}/api");
        if let Ok(resp) = client
            .get(format!("{url}/tags"))
            .timeout(Duration::from_secs(4))
            .send()
            .and_then(|r| r.error_for_status())
        {
            let tags = resp.json::<Value>()?;
            api = Some((url, tags));
            break;
        }
    }
    let (url,tags)=api.context("Ollama indisponível. Abra o atalho Bruma Studio + IA local ou inicie o Ollama e tente novamente. Você pode continuar com a análise integrada.")?;
    if op == "models" {
        return Ok(tags);
    }
    let model = if strv(v, "model") == "2B" {
        "qwen3-vl:2b-instruct"
    } else {
        "qwen3-vl:4b-instruct"
    };
    let body = json!({"model":model,"stream":false});
    if op == "pull" {
        let resp = client
            .post(format!("{url}/pull"))
            .json(&body)
            .send()?
            .error_for_status()?
            .json::<Value>()?;
        ensure!(resp["status"] == "success", "Download incompleto");
        return Ok(resp);
    }
    if op == "remove_model" {
        ensure!(v["confirm"] == model, "Confirme o modelo selecionado.");
        client
            .delete(format!("{url}/delete"))
            .json(&body)
            .send()?
            .error_for_status()?;
        return Ok(Value::Null);
    }
    if op == "unload" {
        return Ok(client
            .post(format!("{url}/generate"))
            .json(&json!({"model":model,"keep_alive":0}))
            .send()?
            .error_for_status()?
            .json()?);
    }
    ensure!(
        tags["models"]
            .as_array()
            .is_some_and(|a| a.iter().any(|m| m["name"] == model)),
        "Baixe {model} em Inteligência → IA local."
    );
    if op == "warm" {
        return Ok(client
            .post(format!("{url}/generate"))
            .json(&json!({"model":model,"keep_alive":"6m","options":{"num_ctx":4096}}))
            .send()?
            .error_for_status()?
            .json()?);
    }
    let data = load_image_preview(strv(v, "path").into()).map_err(anyhow::Error::msg)?;
    let image = data.split_once(',').context("Imagem inválida")?.1;
    let prompt=direction::prompt(v)?;
    let schema=direction::schema();
    let response=client.post(format!("{url}/chat")).json(&json!({"model":model,"stream":false,"keep_alive":"6m","messages":[{"role":"user","content":prompt,"images":[image]}],"format":schema,"options":{"num_ctx":4096,"num_predict":2500,"temperature":0.26,"repeat_penalty":1.12,"seed":123}})).send()?.error_for_status()?.json::<Value>()?;
    direction::parse(strv(&response["message"],"content"),v,model)
}
#[tauri::command]
pub async fn creative_action(
    op: String,
    data: Value,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let paths = state.paths.clone();
    let active = state.active_bundle.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move||->anyhow::Result<Value>{
let p=&paths;let v=&data;let id=strv(v,"project");
match op.as_str(){
"mode"=>memory::prefs(p),
"direction_prompt"=>Ok(json!(direction::prompt(&direction::with_history(p,v))?)),
"direction_draft"=>direction::draft(p,v),
"read"=>{let mut a=memory::control(p,"read",Value::Null)?;if !id.is_empty(){a["assigned"]=json!(memory::channel(p,id)?);let c=audion_engine::catalog::init_db(&p.catalog_db)?;audion_engine::uniqueness::init_tables(&c)?;a["published"]=json!(audion_engine::uniqueness::is_published(&c,id)?)}Ok(a)},
"publish"=>{let c=audion_engine::catalog::init_db(&p.catalog_db)?;audion_engine::uniqueness::init_tables(&c)?;
if v["published"]==true{audion_engine::uniqueness::mark_project_published(&c,id,&memory::channel(p,id)?)?}else{audion_engine::uniqueness::set_publication_status(&c,id,false)?;}audion_engine::uniqueness::protect(&c)?;Ok(Value::Null)},
"rebuild_history"=>{let n=project::rebuild_history_from_projects(p)?;if n>0{after_change(paths)}Ok(json!(n))},
"select"|"channel"|"post"|"protect"|"prefs"=>{
let res=memory::control(p,&op,data)?;
if op!="select"&&op!="prefs"{after_change(paths)}Ok(res)},
"bind"=>{ensure!(project::list_projects(p)?.iter().any(|x|x.project_id==id),"Projeto indisponível");memory::bind(p,id,strv(v,"channel"))?;after_change(paths);Ok(Value::Null)},
"projects"=>{let links=memory::assignments(p)?;let mut list=vec![];for x in project::list_projects(p)?{list.push(json!({"title":x.title,"id":x.project_id,"channel":links.get(&x.project_id).map(String::as_str).unwrap_or("main")}))}Ok(json!(list))},
"report"|"propose"=>{
let bundle=active.context("Abra um projeto com áudio.")?;let info=project::project_info_at(&bundle)?;
let edl:Edl=serde_json::from_value(v["edl"].clone())?;
ensure!(info.project_id==edl.project_id,"A sessão ativa mudou. Reabra o relatório.");
let cur=memory::snapshot(p,&edl,&info.title,info.description.as_deref().unwrap_or_default(),&memory::channel(p,&info.project_id)?)?;
if op=="report"{memory::report(p,&cur)}else{memory::propose(p,&cur,strv(v,"seg"))}},
"backup"=>{let pw=strv(v,"password");let pass=if pw.is_empty(){vault(p)?.get_password().context("Informe a senha do primeiro backup.")?}else{pw.to_owned()};
let result=backup(p,&pass)?;if v["remember"]==true{vault(p)?.set_password(&pass)?}Ok(result)},
"restore"=>{let n=memory::restore(p,strv(v,"password"),Path::new(strv(v,"path")),v["apply"]==true)?;Ok(json!(n))},
"models"|"remove_model"|"warm"|"unload"|"vision"|"pull"=>local(&op,v),
_=>anyhow::bail!("Operação inválida")
}
}).await.map_err(|e|e.to_string())?.map_err(|e|e.to_string())
}
