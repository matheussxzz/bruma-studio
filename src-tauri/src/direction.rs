use super::*;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
const GUIDE: &str = include_str!("../../prompts/direcao-comum.md");

pub fn prompt(v: &Value) -> Result<String> {
    let seconds = duration(v)?;
    let data = json!({"segundos":seconds,"pedido":v["notes"],"propostas":v["references"],"titulo_anterior":v["previous"]});
    ensure!(
        data.to_string().chars().count() <= 25000,
        "Reduza o conteúdo das referências."
    );
    Ok(format!("{GUIDE}\nDados do pedido: {data}"))
}
fn duration(v: &Value) -> Result<u64> {
    let n = v["seconds"]
        .as_u64()
        .or_else(|| v["minutes"].as_u64()?.checked_mul(60))
        .unwrap_or(0);
    ensure!((5..=86400).contains(&n), "Confira a duração do projeto.");
    Ok(n)
}
pub fn schema() -> Value {
    let text = json!({"type":"string"});
    json!({"type":"object","additionalProperties":false,"properties":{
        "titulos":{"type":"array","items":{"type":"string","minLength":60,"maxLength":100},"minItems":3,"maxItems":3},
        "lugar":text,"ideia":text,
        "atos":{"type":"array","minItems":5,"maxItems":5,"items":{"type":"object","additionalProperties":false,"properties":{"nome":text,"peso":{"type":"integer","minimum":1,"maximum":5},"perto":text,"longe":text},"required":["nome","peso","perto","longe"]}},
        "mixagem":text},"required":["titulos","lugar","ideia","atos","mixagem"]})
}
fn codex_schema() -> Value {
    let mut scene = schema();
    scene["properties"]["titulos"]["items"] = json!({"type":"string"});
    json!({"type":"object","additionalProperties":false,"required":["resposta"],
        "properties":{"resposta":{"anyOf":[scene,{"type":"object","additionalProperties":false,"required":["erro"],"properties":{"erro":{"type":"string"}}}]}}})
}

fn decode(raw: &str) -> Result<Value> {
    let raw = raw.trim().trim_start_matches('\u{feff}').trim();
    let mut v = serde_json::from_str::<Value>(raw)
        .or_else(|_| {
            let start = raw.find('{').unwrap_or(0);
            let end = raw.rfind('}').map(|i| i + 1).unwrap_or(raw.len());
            serde_json::from_str(raw.get(start..end).unwrap_or(""))
        })
        .context("O JSON recebido está incompleto ou contém mais de uma resposta.")?;
    if v["resposta"].is_object() {
        v = v["resposta"].take();
    }
    ensure!(v.is_object(), "A resposta não contém uma cena.");
    ensure!(
        v["erro"].is_null() || v["erro"].as_str().is_some_and(|s| s.trim().is_empty()),
        "A IA não conseguiu ver a imagem. Confira o arquivo ou escolha outro modelo."
    );
    if v["titulos"].is_null() && v["titulo"].is_string() {
        v["titulos"] = json!([v["titulo"]]);
    }
    if let Some(acts) = v["atos"].as_array_mut() {
        for act in acts {
            if !act.is_object() {
                continue;
            }
            let n = act["peso"]
                .as_str()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .or_else(|| {
                    act["peso"]
                        .as_f64()
                        .filter(|x| x.fract() == 0.0)
                        .map(|x| x as u64)
                });
            if let Some(n) = n {
                act["peso"] = json!(n)
            }
        }
    }
    Ok(v)
}

fn time(t: u64) -> String {
    format!("{:02}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60)
}
fn field(v: &Value) -> Result<&str> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 6000)
        .context("Campo vazio, ausente ou longo demais na resposta da IA.")
}
// Bound the display title without leaving an incomplete Portuguese preposition.
fn fit_title(s: &str) -> String {
    if s.chars().count() <= 100 {
        return s.to_owned();
    }
    let mut t: String = s.chars().take(100).collect();
    if !s.chars().nth(100).is_some_and(char::is_whitespace) {
        if let Some(i) = t.rfind(' ') {
            t.truncate(i);
        }
    }
    let mut out = t.trim_end_matches([' ', ',', '-', '·', ':', '–', '—']);
    while let Some((prefix, last)) = out.rsplit_once(' ') {
        if !matches!(
            last.to_lowercase().as_str(),
            "a" | "o"
                | "as"
                | "os"
                | "um"
                | "uma"
                | "ao"
                | "aos"
                | "à"
                | "às"
                | "pelo"
                | "pela"
                | "e"
                | "na"
                | "no"
                | "nas"
                | "nos"
                | "das"
                | "dos"
                | "de"
                | "do"
                | "da"
                | "com"
                | "em"
                | "entre"
                | "para"
                | "durante"
                | "sob"
                | "sobre"
                | "que"
                | "se"
                | "até"
                | "por"
        ) {
            break;
        }
        out = prefix.trim_end_matches([' ', ',', '-', '·', ':', '–', '—']);
    }
    out.to_string()
}
pub fn parse(raw: &str, v: &Value, model: &str) -> Result<Value> {
    ensure!(raw.len() <= 64000, "Resposta muito longa.");
    let data = decode(raw)?;
    let total = duration(v)?;
    let mut titles = Vec::new();
    for title in data["titulos"].as_array().context("Faltam os títulos.")? {
        let s = field(title)
            .context("Cada título deve ser texto")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let t = fit_title(&s);
        if !t.is_empty() && t != "..." && !titles.contains(&t) {
            titles.push(t);
        }
    }
    ensure!(!titles.is_empty(), "Nenhum título válido.");
    titles.truncate(3);
    let acts = data["atos"].as_array().context("Faltam os atos.")?;
    ensure!(
        acts.len() == 5,
        "A IA enviou {} de 5 atos esperados.",
        acts.len()
    );
    let weights = acts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            a["peso"]
                .as_u64()
                .filter(|x| (1..=5).contains(x))
                .with_context(|| format!("Ato {} com peso ausente ou fora de 1 a 5.", i + 1))
        })
        .collect::<Result<Vec<_>>>()?;
    let sum: u64 = weights.iter().sum();
    let mut starts = vec![];
    let mut names = vec![];
    let mut text = format!(
        "O LUGAR\n{}\n\nA IDEIA\n{}\n\nA NARRATIVA",
        field(&data["lugar"]).context("lugar deve ser texto")?,
        field(&data["ideia"]).context("ideia deve ser texto")?
    );
    let mut used = 0;
    for (i, a) in acts.iter().enumerate() {
        let start = i as u64 + used * (total - 5) / sum;
        starts.push(start);
        used += weights[i];
        let end = i as u64 + 1 + used * (total - 5) / sum;
        let name = field(&a["nome"])
            .with_context(|| format!("Ato {} com campo nome ausente ou inválido.", i + 1))?;
        names.push(name);
        text.push_str(&format!(
            "\n\n{} a {} · {}\nPerto — {}\nAo fundo — {}",
            time(start),
            time(end),
            name,
            field(&a["perto"])
                .with_context(|| format!("Ato {} com campo perto ausente ou inválido.", i + 1))?,
            field(&a["longe"])
                .with_context(|| format!("Ato {} com campo longe ausente ou inválido.", i + 1))?
        ));
    }
    text.push_str(&format!(
        "\n\nNOTAS DE MIXAGEM\n{}",
        field(&data["mixagem"]).context("mixagem deve ser texto")?
    ));
    Ok(
        json!({"titulo":titles[0],"titulos":titles,"narrativa":text,"model":model,"starts":starts,"names":names,"raw":data}),
    )
}
pub(crate) struct SceneFile(pub(crate) PathBuf);
impl Drop for SceneFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}
pub(crate) fn stage_image(source: &Path) -> Result<SceneFile> {
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    ensure!(
        matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
        ),
        "Formato de imagem inválido."
    );
    let dir = std::env::temp_dir().join(format!("bruma-scene-{}", memory::id()));
    std::fs::create_dir(&dir).context("Não foi possível preparar a foto temporária.")?;
    // Foto de 6K passa do limite de anexo da IA, que então responde que não viu a imagem.
    if std::fs::metadata(source).is_ok_and(|m| m.len() > 4 * 1024 * 1024) {
        let menor = dir.join("cena.jpg");
        let (entrada, saida) = (source.to_string_lossy(), menor.to_string_lossy());
        let escala = "scale='min(2048,iw)':'min(2048,ih)':force_original_aspect_ratio=decrease";
        if video::ffmpeg(&["-v", "error", "-y", "-i", &entrada, "-vf", escala, "-frames:v", "1", "-q:v", "3", &saida]).is_ok_and(|r| r.0) {
            return Ok(SceneFile(menor));
        }
        let _ = std::fs::remove_file(&menor);
    }
    let scene = SceneFile(dir.join(format!("cena.{ext}")));
    let size = std::fs::copy(source, &scene.0)
        .context("Não foi possível ler a foto. Confira se o arquivo está disponível localmente.")?;
    ensure!(
        size > 0 && size <= 40 * 1024 * 1024,
        "O arquivo está vazio ou excede 40 MB."
    );
    Ok(scene)
}
pub fn draft(paths: &AppPaths, v: &Value) -> Result<Value> {
    let id = field(&v["model"])?;
    let model = ai_models::load_models(&paths.data_dir)
        .into_iter()
        .find(|m| m.id == id)
        .context("Modelo fora do catálogo.")?;
    if model.runtime == "mcp_host" {
        return parse(field_raw(v)?, v, &model.label);
    }
    ensure!(
        model.vision && ai::runtime_available(&model),
        "{} indisponível. Confira o provedor nos Ajustes.",
        model.label
    );
    let path = field(&v["path"])?;
    load_image_preview(path.to_string()).map_err(anyhow::Error::msg)?;
    let base = prompt(v)?;
    let contract = (model.runtime == "codex_cli").then(codex_schema);
    let staged = if contract.is_some() {
        Some(stage_image(Path::new(path))?)
    } else {
        None
    };
    let photo = staged
        .as_ref()
        .map(|s| s.0.as_path())
        .unwrap_or_else(|| Path::new(path));
    let call = |text: &str, structured: bool| {
        let spec = contract.as_ref().filter(|_| structured);
        let system = if spec.is_some() {
            "Analise somente a foto indicada. Coloque o JSON solicitado dentro do campo resposta. Se não puder ver a foto, use o objeto de erro em resposta. Não edite arquivos."
        } else {
            "Analise exclusivamente a foto indicada. Escreva somente o JSON solicitado. Não edite arquivos."
        };
        let request = if staged.is_some() {
            format!("A imagem está anexada e disponível no diretório da tarefa. Se o anexo não estiver visível, abra com view_image o arquivo {} antes de responder. Não examine outros arquivos.\n{text}",photo.display())
        } else {
            text.to_string()
        };
        ai::run_with_schema(
            &model,
            &request,
            Some(photo),
            std::time::Duration::from_secs(180),
            Some(system),
            spec,
        )
        .map_err(anyhow::Error::msg)
    };
    let schema_note="Contrato obrigatório da saída: titulos é uma lista de três strings. lugar, ideia e mixagem são strings, não objetos ou listas. atos contém exatamente cinco objetos com nome, perto e longe como strings não vazias e peso inteiro de 1 a 5. Não copie o formato das referências.";
    let writing = if v["references"].as_array().is_some_and(|a| !a.is_empty()) {
        format!("{base}\nEscreva uma síntese nova. Reavalie as propostas pela foto e descarte detalhes inventados. {schema_note}")
    } else {
        base
    };
    let (result, structured) = match call(&writing, true) {
        Ok(raw) => (raw, contract.is_some()),
        Err(e) if contract.is_some() && e.to_string().to_lowercase().contains("schema") => {
            (call(&writing, false)?, false)
        }
        Err(e) => return Err(e),
    };
    match parse(&result, v, id) {
        Ok(draft) => Ok(draft),
        Err(issue) => {
            let structured = structured && !issue.to_string().contains("não conseguiu ver");
            let retry=call(&format!("{writing}\nA saída anterior foi rejeitada: {issue}. Refaça em JSON. {schema_note}"),structured)?;
            parse(&retry, v, id).map_err(|error| {
                anyhow::anyhow!(
                    "{} · {} Tente novamente ou selecione outra IA da imagem.",
                    model.label,
                    error
                )
            })
        }
    }
}
fn field_raw(v: &Value) -> Result<&str> {
    v["response"]
        .as_str()
        .context("Cole a resposta JSON do assistente externo.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foto_grande_vai_reduzida_para_a_ia() {
        if util::find_ffmpeg().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("bruma-foto-{}", memory::id()));
        std::fs::create_dir(&dir).unwrap();
        let foto = dir.join("foto.png");
        assert!(video::ffmpeg(&["-v", "error", "-f", "lavfi", "-i", "nullsrc=s=2600x1400,geq=random(1)*255:128:128", "-frames:v", "1", "-pix_fmt", "rgb24", &foto.to_string_lossy()]).unwrap().0);
        assert!(std::fs::metadata(&foto).unwrap().len() > 4 * 1024 * 1024);
        let cena = stage_image(&foto).unwrap();
        assert!(cena.0.ends_with("cena.jpg") && std::fs::metadata(&cena.0).unwrap().len() < 4 * 1024 * 1024);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn structured_codex_and_legacy() {
        let v = json!({"seconds":36000});
        let a = json!({"nome":"chuva","perto":"janela","longe":"serra","peso":"2"});
        let mut x = json!({"titulo":"Chuva no vidro","atos":vec![a;5],"lugar":"cabana","ideia":"água","mixagem":"suave","erro":null});
        let r = parse(&json!({"resposta":x}).to_string(), &v, "sol").unwrap();
        assert_eq!(r["starts"], json!([0, 7200, 14400, 21600, 28800]));
        assert!(parse(&format!("Segue o JSON:\n{x}\nFim."), &v, "sol").is_ok());
        x["atos"][3]["longe"] = Value::Null;
        assert!(parse(&x.to_string(), &v, "sol")
            .unwrap_err()
            .to_string()
            .contains("Ato 4"));
        assert!(parse(r#"{"resposta":{"erro":"Imagem indisponível"}}"#, &v, "sol").is_err());
        assert!(parse(r#"{"resposta":null}"#, &v, "sol").is_err());
        assert!(parse(&format!("{x}{x}"), &v, "sol").is_err());
    }
    #[test]
    fn title_boundaries() {
        let t="Adormeça devagar ouvindo chuva regular nas telhas de madeira de uma cabana entre pinheiros ao anoitecer";
        assert!(fit_title(t).ends_with("pinheiros"));
        assert_eq!(fit_title("Café à tarde"), "Café à tarde");
        assert_eq!(fit_title(&"á".repeat(101)).chars().count(), 100);
    }
    #[test]
    fn timeline_and_import() {
        let v = json!({"seconds":36000});
        let mut a = json!({"titulos":["chuva","b","c"],"lugar":"janela","ideia":"água","atos":vec![json!({"nome":"vidro","peso":2,"perto":"gota","longe":"vale"});5],"mixagem":"suave"});
        let r = parse(&format!("```json\n{a}\n```"), &v, "test").unwrap();
        assert_eq!(r["starts"], json!([0, 7200, 14400, 21600, 28800]));
        assert!(r["narrativa"].as_str().unwrap().contains("10:00:00"));
        a["atos"][0]["peso"] = json!(0);
        assert!(parse(&a.to_string(), &v, "test").is_err());
        assert!(parse("{}", &v, "test").is_err());
        assert!(duration(&json!({"seconds":1})).is_err());
    }
}
