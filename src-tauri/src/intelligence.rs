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
            .send()
            .and_then(|r| r.error_for_status())
        {
            let tags = resp.json::<Value>()?;
            api = Some((url, tags));
            break;
        }
    }
    let (url,tags)=api.context("Ollama indisponível. Abra o Ollama local ou o assistente Iniciar-IA-local.ps1. Você pode continuar com a análise integrada.")?;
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
    let prompt=format!(r#"Você é diretor de som de gravações de chuva para vídeos longos. Observe a imagem e escreva em português brasileiro, usando para o título o idioma solicitado. Duração de {} minutos. Respeite a sensação e as exclusões do pedido.
pistas: apenas três nomes curtos de objetos ou materiais visíveis (1 a 4 palavras por pista). Nunca deduza a espessura ou o tipo do vidro. Mantenha a perspectiva da câmera.
titulo: um convite direto de 65 a 98 caracteres. Comece com uma frase de acolhimento com 6 a 9 palavras sobre o objetivo de quem escuta (ex.: Desligue a mente depois de um dia longo), seguido de "com", intensidade da chuva, superfície e local específicos da foto e hora do dia se visível. Exemplo de formato para OUTRA cena: "Relaxe a mente depois de um dia cansativo com chuva constante na lona da barraca à noite". Não use promessas de tempo. Evite repetir o título anterior.
Escreva a narrativa como notas de escuta para quem vai combinar gravações reais. Use linguagem simples e literal. SOMENTE sons de chuva, gotas e escoamento nas superfícies visíveis, além de sons pedidos explicitamente. Luzes, sombras e névoa não produzem som. Sem metáforas, comparações, emoções abstratas, poesia ou personificação. Sem música, vozes, veículos ou aparelhos. Cada campo abaixo tem duas ou três frases concretas. Não inclua rótulos.
abertura: onde está o ouvinte? Descreva a proximidade, o material e a textura do som predominante. Exemplo de estilo: "Do lado de dentro da barraca, a chuva bate bem acima da cabeça. Na lona esticada, cada gota produz um toque curto e seco."
desenvolvimento: o que se distingue mais longe? Detalhe um segundo ritmo que aparece aos poucos, sua origem e como varia a intensidade na parte central. Mantenha o ponto de escuta.
desfecho: como muda a relação entre esses dois sons na parte final? Especifique o detalhe que diminui e a chuva que continua por baixo. Sem corte ou silêncio. Use palavras próprias, sem copiar o início do exemplo. 
Exemplo de desenvolvimento em outra cena: "Por trás das batidas na lona, ouve-se a chuva fina nas folhas. Aos poucos, a água se junta nas pontas dos galhos e cai em gotas mais pesadas, com intervalos irregulares. Por alguns minutos esses pingos se destacam, depois voltam a se misturar à chuva."
Exemplo de desfecho: "Os pingos mais pesados ficam cada vez mais espaçados. A chuva miúda na lona volta ao primeiro plano e mantém um volume baixo e uniforme até o fim."
Adapte tudo à foto. Não use ecos, comparações ou suposições sobre materiais. Estilo obrigatório: escreva entre 110 e 160 palavras no total da narrativa, em português natural e fluido. Use verbos específicos e varie o início das frases. Evite a expressão "como se". Não invente materiais ocultos. Descreva somente o som da água. Pedido: {}"#,v["minutes"],strv(v,"notes"));
    let schema = json!({"type":"object","properties":{"pistas":{"type":"array","items":{"type":"string"},"minItems":3,"maxItems":3},"titulo":{"type":"string"},"abertura":{"type":"string"},"desenvolvimento":{"type":"string"},"desfecho":{"type":"string"}},"required":["pistas","titulo","abertura","desenvolvimento","desfecho"],"additionalProperties":false});
    let response=client.post(format!("{url}/chat")).json(&json!({"model":model,"stream":false,"keep_alive":"6m","messages":[{"role":"user","content":prompt,"images":[image]}],"format":schema,"options":{"num_ctx":4096,"num_predict":1100,"temperature":0.22,"repeat_penalty":1.08,"seed":42}})).send()?.error_for_status()?.json::<Value>()?;
    let mut result: Value = serde_json::from_str(strv(&response["message"], "content"))
        .context("Resposta incompleta. Revise a cena.")?;
    let parts = ["abertura","desenvolvimento","desfecho"].map(|k| strv(&result,k).trim());
    ensure!(!strv(&result,"titulo").trim().is_empty() && parts.iter().all(|part| !part.is_empty()),
        "A análise veio incompleta. Tente analisar a cena outra vez.");
    result["narrativa"] = json!(parts.join("\n\n"));
    result["model"] = json!(model);
    Ok(result)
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
"read"=>{let mut a=memory::control(p,"read",Value::Null)?;if !id.is_empty(){a["assigned"]=json!(memory::channel(p,id)?)}Ok(a)},
"select"|"channel"|"post"|"protect"|"prefs"=>{
let res=memory::control(p,&op,data)?;
if op!="select"&&op!="prefs"{after_change(paths)}Ok(res)},
"bind"=>{ensure!(project::list_projects(p)?.iter().any(|x|x.project_id==id),"Projeto indisponível");memory::bind(p,id,strv(v,"channel"))?;after_change(paths);Ok(Value::Null)},
"projects"=>{let mut list=vec![];for x in project::list_projects(p)?{list.push(json!({"title":x.title,"id":x.project_id,"channel":memory::channel(p,&x.project_id)?}))}Ok(json!(list))},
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
