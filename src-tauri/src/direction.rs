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
    let data: Value = serde_json::from_str(
        raw.trim()
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim(),
    )
    .context("A IA deve devolver apenas o JSON do pedido. Confira a resposta e tente novamente.")?;
    ensure!(
        data.get("erro").is_none(),
        "A IA não conseguiu ver a imagem."
    );
    let total = duration(v)?;
    let mut titles = Vec::new();
    for title in data["titulos"].as_array().context("Faltam os títulos.")? {
        let s = field(title)
            .context("Cada título deve ser texto")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let t = fit_title(&s);
        if !t.is_empty() && !titles.contains(&t) {
            titles.push(t);
        }
    }
    ensure!(!titles.is_empty(), "Nenhum título válido.");
    titles.truncate(3);
    let acts = data["atos"].as_array().context("Faltam os atos.")?;
    ensure!(
        acts.len() == 5,
        "São necessários cinco atos para esta análise."
    );
    let weights = acts
        .iter()
        .map(|a| {
            a["peso"]
                .as_u64()
                .filter(|x| (1..=5).contains(x))
                .context("Peso inválido.")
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
        let name = field(&a["nome"])?;
        names.push(name);
        text.push_str(&format!(
            "\n\n{} a {} · {}\nPerto — {}\nAo fundo — {}",
            time(start),
            time(end),
            name,
            field(&a["perto"])?,
            field(&a["longe"])?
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
    let call = |text: &str| {
        ai::run_model_with_system(&model,text,Some(Path::new(path)),std::time::Duration::from_secs(180),Some("Analise exclusivamente a foto indicada. Escreva somente o JSON solicitado. Não edite arquivos.")).map_err(anyhow::Error::msg)
    };
    let schema_note="Contrato obrigatório da saída: titulos é uma lista de três strings. lugar, ideia e mixagem são strings, não objetos ou listas. atos contém exatamente cinco objetos com nome, perto e longe como strings não vazias e peso inteiro de 1 a 5. Não copie o formato das referências.";
    let writing = if v["references"].as_array().is_some_and(|a| !a.is_empty()) {
        format!("{base}\nEscreva uma síntese nova. Reavalie as propostas pela foto e descarte detalhes inventados. {schema_note}")
    } else {
        base
    };
    let result = call(&writing)?;
    match parse(&result, v, id) {
        Ok(draft) => Ok(draft),
        Err(issue) => {
            let retry = call(&format!(
                "{writing}\nA saída anterior foi rejeitada: {issue}. Refaça em JSON. {schema_note}"
            ))?;
            parse(&retry, v, id).with_context(|| {
                format!(
                    "{} não devolveu os campos solicitados após duas tentativas",
                    model.label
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
