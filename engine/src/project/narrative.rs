//! Camadas da narrativa do Designer Visual (6.11.7+).
//!
//! O Designer Visual devolve um mapa de camadas: o que soa, quando entra e sai, volume,
//! pan, distância, automações e, para eventos, quantas vezes por hora. Aqui cada camada
//! ganha uma gravação do acervo (a indicada pela IA, se for válida, ou a melhor da busca
//! pela descrição) e vira uma faixa com esses mesmos tempos e níveis.

use super::{continuous_source, entry_matches_exclusion, surface_not_in_scene, ScenePlan};
use crate::{catalog, creative::matches_keywords, edl, paths::AppPaths, util};
use rand::{seq::SliceRandom, Rng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Teto de faixas da narrativa (o EDL aceita 16 no total).
const MAX_LAYERS: usize = 15;
/// Um evento é um som curto e isolado: gravação de até 60 s.
const EVENT_MAX_SEC: f64 = 60.0;
/// Camada contínua achada pela busca: gravação de pelo menos 20 s. A remontagem
/// (`TextureWeave`) tece horas a partir dela sem loop; no empate a mais longa ganha.
const BED_MIN_SEC: f64 = 20.0;
/// Peso somado às gravações que reprovaram um take por repetir outro vídeo.
pub(super) const REJECTED_WEIGHT: f64 = 100.0;

#[derive(Default,Clone,Debug,serde::Serialize,Deserialize)]
struct Motion {
    #[serde(default)] fade_min:f64,
    #[serde(default)] precursor:String,
    #[serde(default)] precursor_antes_min:f64,
    #[serde(default)] compensar:bool,
}
#[derive(Clone,Debug,serde::Serialize,Deserialize)]
struct Period { de:String, ate:String, origem:serde_json::Value }
#[derive(Default,Clone,Debug,serde::Serialize,Deserialize)]
struct Direction {
    #[serde(default)] id:String,
    #[serde(default)] entrada:Option<Motion>,
    #[serde(default)] saida:Option<Motion>,
    #[serde(default)] trechos:Vec<Period>,
}
fn source_pair(value:&serde_json::Value)->Option<[f64;2]>{
    let pair=value.as_array()?;
    if pair.len()!=2{return None}
    let parse=|t:&str|if t.matches(':').count()==1{clock(&format!("00:{t}"))}else{clock(t)};
    Some([parse(pair[0].as_str()?)?,parse(pair[1].as_str()?)?])
}
pub(super) fn validate_direction(map:&serde_json::Value,duration:f64)->anyhow::Result<()>{
    anyhow::ensure!(map["camadas"].as_array().is_none_or(|a| a.len() <= 24), "Use até 24 camadas no mapa.");
    for raw in map["camadas"].as_array().into_iter().flatten(){
        let d:Direction=serde_json::from_value(raw.clone())?;
        for motion in d.entrada.iter().chain(d.saida.iter()){
            anyhow::ensure!((0.0..=60.0).contains(&motion.fade_min) && (0.0..=60.0).contains(&motion.precursor_antes_min),"Use rampas e antecipações de até 60 minutos.");
        }
        let start=raw["inicio"].as_str().and_then(clock).unwrap_or(0.);
        let end=raw["fim"].as_str().and_then(clock).unwrap_or(duration);
        if d.trechos.is_empty(){continue}
        anyhow::ensure!(d.trechos.len()<=128,"Use até 128 trechos por camada.");
        let mut cursor=start;
        for item in &d.trechos{
            let a=clock(&item.de).unwrap_or(-1.);
            let b=clock(&item.ate).unwrap_or(-1.);
            anyhow::ensure!(a==cursor && b>a && b<=end,"Trechos devem cobrir a camada em ordem, sem lacunas.");
            if item.origem!="auto" {
                anyhow::ensure!(source_pair(&item.origem).is_some_and(|[x,y]|y-x>=20.),"Origem precisa de 20 s ou mais, ou use auto.");
            }
            cursor=b;
        }
        anyhow::ensure!(cursor==end,"Os trechos precisam chegar ao fim da camada.");
    }
    Ok(())
}
fn schedule(n:&mut Narrative) {
    let mut order:Vec<_>=(0..n.layers.len()).filter(|&i|!n.layers[i].event && !n.layers[i].opens_video).collect();
    order.sort_by(|&i,&j|n.layers[i].start.total_cmp(&n.layers[j].start));
    let mut next=0.0f64;
    for i in order {
        let l=&mut n.layers[i];
        if !l.pinned && l.start<next && l.end-next>=30. && l.direction.trechos.is_empty(){
            n.priority_notes.push(format!("{} começa em {} para espaçar as entradas.",l.som,crate::util::fmt_hms(next)));
            l.start=next;
        }
        next=l.start+300.;
        let at=l.start;
        let Some(m)=l.direction.entrada.clone() else {continue};
        if !m.precursor.is_empty() && m.precursor_antes_min>0. {
            if let Some(prev)=n.layers.iter_mut().find(|p|p.direction.id==m.precursor && p.start<at && p.end>=at && !p.event){
                prev.automation.push((at,(prev.volume_db+2.).min(0.),(m.precursor_antes_min*60.).min(at-prev.start)));
                prev.automation.sort_by(|a,b|a.0.total_cmp(&b.0));
            }
        }
        if m.compensar {
            let entering=n.layers[i].volume_db;
            let until=(at+m.fade_min*60.).min(n.layers[i].end);
            let rain=|l:&Layer| {let s=l.som.to_lowercase();!l.event && (s.contains("chuva")||s.contains("garoa")||s.contains("rain"))};
            let power=n.layers.iter().filter(|p|rain(p)&&p.start<at&&p.end>=until).map(|p|10f64.powf(p.volume_db/10.)).sum::<f64>();
            if power>0. {
                let cut=10.*(1.-10f64.powf(entering/10.)/power).max(0.25).log10();
                let exit=n.layers[i].end;
                for p in n.layers.iter_mut().filter(|p|rain(p)&&p.start<at&&p.end>=until) {
                    p.automation.push((until,p.volume_db+cut,until-at));
                    if exit<p.end{p.automation.push((exit,p.volume_db,(exit-until).clamp(0.,300.)));}
                    p.automation.sort_by(|a,b|a.0.total_cmp(&b.0));
                }
            }
        }
    }
}


#[derive(Deserialize)]
struct RawMap {
    #[serde(default)]
    posicao_ouvinte: String,
    #[serde(default)]
    camadas: Vec<RawLayer>,
    /// Nível que a base representa no mapa, quando ela não é uma das camadas.
    #[serde(default)]
    base_db: Option<f64>,
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(flatten)] direction:Direction,
    #[serde(default)]
    tipo: String,
    #[serde(default)]
    som: String,
    #[serde(default)]
    arquivo: Option<String>,
    #[serde(default)]
    inicio: String,
    #[serde(default)]
    fim: String,
    #[serde(default)]
    volume_db: Option<f64>,
    #[serde(default)]
    pan: f64,
    #[serde(default)]
    distancia: String,
    #[serde(default)]
    automacao: Vec<RawAutomation>,
    #[serde(default)]
    frequencia_eventos: Option<String>,
}

#[derive(Deserialize)]
struct RawAutomation {
    #[serde(default)]
    tempo: String,
    volume_db: f64,
    #[serde(default)]
    fade_min: f64,
}

/// Uma camada da narrativa já com gravação, pronta para virar faixa.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Layer {
    #[serde(default)] direction:Direction,
    pub som: String,
    pub event: bool,
    pub start: f64,
    pub end: f64,
    /// A camada começa com o vídeo / termina com ele: sem fade longo nessa ponta (o
    /// vídeo já abre e fecha com os próprios fades).
    pub opens_video: bool,
    pub closes_video: bool,
    pub volume_db: f64,
    pub pan: f64,
    pub distance: f64,
    /// (tempo em s, volume em dB, duração do fade em s)
    pub automation: Vec<(f64, f64, f64)>,
    /// Eventos por hora (mínimo, máximo).
    pub per_hour: (f64, f64),
    /// Horários exatos pedidos para os eventos (vazio: sorteia pela frequência).
    #[serde(default)]
    pub at: Vec<f64>,
    pub clip: catalog::CatalogEntry,
    /// Outras gravações do mesmo assunto que dividem a camada com a principal ao longo da noite.
    #[serde(default)]
    pub partners: Vec<catalog::CatalogEntry>,
    /// A gravação veio do ID que a IA indicou (true) ou da busca pela descrição (false).
    pub from_ai: bool,
    /// Assuntos da descrição que o nome da gravação cita, e quantos a descrição pede.
    pub subject_match: (usize, usize),
    /// Assuntos pedidos que o nome da gravação não cita (palavra da descrição) e se o
    /// acervo tem alguma gravação que os cite.
    pub missed: Vec<(String, bool)>,
    /// Som obrigatório do usuário: nunca sai por falta de espaço.
    pub pinned: bool,
}

impl Layer {
    pub(super) fn fixed_time(&self) -> bool {
        self.pinned || self.direction.trechos.iter().any(|p| source_pair(&p.origem).is_some())
    }
}

/// O que o usuário pediu para este projeto (opcional) e o histórico do canal.
pub(super) struct Wishes<'a> {
    pub retry: u32,
    pub priorities: &'a super::designer::Priorities,
    /// Sons obrigatórios fora da base: onde entram e a gravação.
    pub pins: Vec<(super::designer::PinRole, catalog::CatalogEntry)>,
    /// clip_id -> uso nos vídeos anteriores, ponderado pela recência.
    pub recent_weight: &'a HashMap<String, f64>,
    /// Sensação de sono: trovão de estalo nunca entra.
    pub sleep: bool,
    /// A chuva desta cena bate no carro: gravação feita dentro dele serve às camadas de chuva.
    pub car: bool,
}

/// Resultado da leitura do mapa: camadas com gravação e camadas sem gravação adequada.
#[derive(Default, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Narrative {
    pub layers: Vec<Layer>,
    pub gaps: Vec<String>,
    #[serde(default)]
    pub base_db: Option<f64>,
    /// Como as prioridades do usuário foram cumpridas (vazio sem prioridades).
    pub priority_notes: Vec<String>,
}

fn clock(text: &str) -> Option<f64> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut total = 0.0;
    for part in parts {
        total = total * 60.0 + part.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)?;
    }
    Some(total)
}

fn distance_of(text: &str) -> f64 {
    let t = util::normalize_text(text);
    if t.contains("perto") || t.contains("proxim") || t.contains("close") {
        0.2
    } else if t.contains("longe") || t.contains("distant") || t.contains("fundo") {
        0.8
    } else {
        0.5
    }
}

fn is_event(tipo: &str) -> bool {
    let t = util::normalize_text(tipo);
    t.contains("evento") || t.contains("event") || t.contains("pontual")
}

/// "3 a 7 por hora" → (3, 7); "1 por minuto" → (60, 60). Sem números: (3, 6).
fn events_per_hour(text: Option<&str>) -> (f64, f64) {
    let Some(text) = text else { return (3.0, 6.0) };
    fn bounds(input: &str) -> Option<(f64, f64)> {
        let mut values = input
            .split(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
            .filter_map(|n| n.replace(',', ".").trim_matches('.').parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0);
        let first = values.next()?;
        let second = values.next().unwrap_or(first);
        Some((first.min(second), first.max(second)))
    }

    let plain = util::normalize_text(text);
    let limit = |lo: f64, hi: f64| (lo.clamp(0.2, 60.0), hi.clamp(0.2, 60.0));
    // "2 por hora, intervalo mínimo 15 minutos": a segunda medida não é uma contagem.
    if let Some((count, _)) = plain.split_once("por hora") {
        return bounds(count).map(|(lo, hi)| limit(lo, hi)).unwrap_or((3.0, 6.0));
    }
    if let Some((count, interval)) = plain.split_once("a cada ") {
        let (lo, hi) = bounds(count).unwrap_or((1.0, 1.0));
        // O maior intervalo corresponde à menor frequência e vice-versa.
        let unit = [("min", 60.0), ("hora", 1.0), ("segundo", 3600.0)]
            .into_iter()
            .filter_map(|(unit, scale)| interval.find(unit).map(|offset| (offset, scale)))
            .min_by_key(|&(offset, _)| offset);
        if let Some((offset, scale)) = unit {
            let (short, long) = bounds(&interval[..offset]).unwrap_or((1.0, 1.0));
            return limit(lo * scale / long, hi * scale / short);
        }
    }
    let scale = if plain.contains("por minuto") { 60.0 } else { 1.0 };
    bounds(&plain).map(|(lo, hi)| limit(lo * scale, hi * scale)).unwrap_or((3.0, 6.0))
}

/// Lê a frequência de uma camada de eventos: horários exatos ("cinco ocorrências em
/// 00:34:00, 01:46:00..."), total na janela ("uma vez nesta janela") ou eventos por hora.
fn event_plan(text: Option<&str>, start: f64, end: f64) -> (Vec<f64>, (f64, f64)) {
    let Some(text) = text else { return (Vec::new(), events_per_hour(None)) };
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).collect();
    let mut times: Vec<f64> = words.iter().filter_map(|w| clock(w)).collect();
    // Horário não é quantidade: fora do texto antes de procurar números.
    let plain = util::normalize_text(&text.split_whitespace().filter(|w| !w.contains(':')).collect::<Vec<_>>().join(" "));
    if ["por hora", "por minuto", "a cada"].iter().any(|unit| plain.contains(unit)) {
        return (Vec::new(), events_per_hour(Some(&plain)));
    }
    let per_window = |count: f64| { let rate = count * 3600.0 / (end - start).max(1.0); (rate, rate) };
    if !times.is_empty() && !matches_keywords(&plain, &["entre"]) {
        times.sort_by(f64::total_cmp);
        times.dedup();
        let rate = per_window(times.len() as f64);
        if times.iter().any(|t| *t < start || *t >= end) { times.clear(); }
        return (times, rate);
    }
    if matches_keywords(&plain, &["vez", "vezes", "ocorrencia", "ocorrencias", "janela"]) {
        const NUMBERS: &[&str] = &["zero", "um", "dois", "tres", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez"];
        let count = plain.split(|c: char| !c.is_alphanumeric()).find_map(|w| w.parse::<f64>().ok().or(match w {
            "uma" => Some(1.0),
            "duas" => Some(2.0),
            _ => NUMBERS.iter().position(|n| *n == w).map(|n| n as f64),
        }));
        if let Some(count) = count.filter(|n| *n > 0.0) { return (Vec::new(), per_window(count)); }
    }
    (Vec::new(), events_per_hour(Some(&plain)))
}

/// Conceitos sonoros: palavras da descrição (português) → palavras que aparecem nos nomes
/// das gravações (quase sempre em inglês). `true` marca o assunto da camada (o que soa);
/// `false`, só intensidade ou chuva genérica.
const CONCEPTS: &[(&[&str], &[&str], bool)] = &[
    (&["asfalto", "rua", "ruas", "estrada", "avenida", "pavimento"], &["asphalt", "street", "road", "urban", "city", "suburban", "pavement", "rua", "asfalto", "town"], true),
    (&["calcada", "concreto", "cimento", "placas", "lajota"], &["concrete", "pavement", "sidewalk", "concreto", "cement"], true),
    (&["sarjeta", "enxurrada", "meio fio", "escoamento", "bueiro", "escorrer", "escorrendo", "correndo", "corrente"], &["gutter", "drain", "drainage", "runoff", "flowing", "flow", "trickle", "trickling", "downspout", "running"], true),
    (&["calha", "calhas", "cano", "bica"], &["gutter", "downspout", "pipe", "drain", "calha"], true),
    (&["folha", "folhas", "arvore", "arvores", "copa", "galhos", "folhagem"], &["leaves", "leaf", "tree", "trees", "foliage", "folha", "arvore", "canopy"], true),
    (&["gota", "gotas", "pingo", "pingos", "pingando", "goteira", "gotejando", "respingos"], &["drip", "drips", "dripping", "drop", "drops", "raindrop", "raindrops", "droplets", "drippy", "pingo", "gota"], true),
    (&["beiral", "varanda", "alpendre", "marquise"], &["eaves", "porch", "veranda", "awning", "overhang"], true),
    (&["telhado", "telha", "telhas", "zinco"], &["roof", "rooftop", "tile", "tin", "zinc", "telhado"], true),
    (&["metal", "metalico", "metalica", "lata", "caixa", "correio", "ferro", "chapa"], &["metal", "metallic", "tin", "can", "mailbox", "bucket", "iron", "steel", "sheet"], true),
    (&["poca", "pocas", "lamina", "acumulada", "alagado"], &["puddle", "puddles", "splash", "splashing", "water"], true),
    (&["janela", "vidro", "vidraca", "vitral"], &["window", "windows", "glass", "pane", "janela", "vidro"], true),
    (&["lona", "barraca", "tenda"], &["tent", "tarp", "canvas", "lona", "barraca"], true),
    (&["grama", "gramado", "capim"], &["grass", "lawn", "meadow"], true),
    (&["floresta", "mata", "bosque", "selva"], &["forest", "woods", "jungle", "rainforest", "floresta"], true),
    (&["riacho", "rio", "corrego", "cachoeira"], &["stream", "river", "creek", "brook", "waterfall"], true),
    (&["vento", "rajada", "ventania", "brisa"], &["wind", "gust", "breeze", "windy"], true),
    (&["gaivota", "gaivotas", "passaro", "passaros", "ave", "aves", "coruja", "corujas"], &["seagull", "seagulls", "gull", "gulls", "seag", "bird", "birds", "birdsong", "owl", "owls", "songbird"], true),
    (&["mar", "praia", "oceano", "litoral"], &["ocean", "sea", "seaside", "beach", "waves", "surf", "shore", "coast"], true),
    (&["carro", "carros", "transito", "trafego", "motor", "onibus"], &["car", "cars", "traffic", "vehicle", "engine", "bus", "motorhome"], true),
    (super::SIRENS, super::SIRENS, true),
    (&["trovao", "trovoes", "trovoada", "trovoadas"], &["thunder", "thunde", "thun", "thunderstorm", "storm"], true),
    (&["grilo", "grilos", "inseto", "insetos", "cigarra"], &["cricket", "crickets", "insect", "insects", "cicada"], true),
    (&["sapo", "sapos", "ra", "ras"], &["frog", "frogs", "toad"], true),
    (&["lareira", "fogo", "fogueira", "lenha", "brasa"], &["fire", "fireplace", "crackle", "crackling", "campfire", "wood"], true),
    (&["casa", "casas", "bairro", "residencial", "quadra", "vizinhanca"], &["housing", "residential", "suburban", "house", "houses", "neighborhood", "neighbourhood"], true),
    (&["forte", "pesada", "intensa", "densa", "temporal", "aguaceiro"], &["heavy", "hard", "downpour", "strong", "intense", "pouring"], false),
    (&["fraca", "leve", "garoa", "suave", "fina", "chuvisco", "mansa"], &["light", "gentle", "drizzle", "soft", "calm", "fine"], false),
    (&["chuva", "chovendo"], &["rain", "raining", "rainfall", "rainy", "chuva"], false),
];

/// Separa a descrição no que é pedido e no que vem depois de "sem", "não", "evite" ou
/// "nunca" (até a próxima vírgula ou ponto): "escorrer baixo, sem borbulhar como riacho"
/// pede escorrer e recusa riacho. Depois de "mais/menos ... que" é só comparação: nem
/// pedido nem recusa.
fn split_negations(description: &str) -> (String, String) {
    // "Nem com clímax" também é recusa: ali o "com" não encerra a negação.
    let text = util::normalize_text(description).replace("nem com ", "nem ");
    let (mut wanted, mut refused) = (String::new(), String::new());
    for clause in text.split([',', '.', ';', ':', '(', ')']) {
        let (mut negated, mut comparative) = (false, false);
        for word in clause.split_whitespace() {
            if matches!(word, "sem" | "nao" | "evite" | "evitar" | "nunca" | "nem" | "sin" | "without") {
                negated = true;
                continue;
            }
            if negated && matches!(word, "mas" | "com" | "apenas" | "somente") {
                negated = false;
                comparative = false;
            }
            // "mais seco que o do asfalto": o que vem depois do "que" é só a comparação.
            if matches!(word, "mais" | "menos") {
                comparative = true;
            }
            if comparative && word == "que" {
                break;
            }
            let target = if negated { &mut refused } else { &mut wanted };
            target.push_str(word);
            target.push(' ');
        }
    }
    (wanted, refused)
}

/// Onde a chuva bate. Decide a gravação da base; o ouvinte pode estar em outro lugar
/// ("à janela, com chuva no telhado").
pub(super) struct Surface {
    pub id: &'static str,
    /// Nome da faixa base.
    pub track: &'static str,
    /// Palavras com que o texto fala da superfície.
    said: &'static [&'static str],
    /// Palavras que os nomes das gravações usam.
    pub files: &'static [&'static str],
    pub query: &'static str,
    pub environment: &'static str,
}

const SURFACES: [Surface; 7] = [
    Surface { id: "telhado", track: "Chuva no Telhado (Base)", query: "telhado roof chuva", environment: "sheltered",
        said: &["telhado", "telhados", "telha", "telhas", "zinco", "roof", "rooftop", "techo", "tejado", "tejas"],
        files: &["telhado", "telha", "telhas", "zinco", "roof", "rooftop", "techo", "tejado"] },
    Surface { id: "barraca", track: "Chuva na Barraca (Base)", query: "barraca tent chuva", environment: "sheltered",
        said: &["barraca", "barracas", "lona", "tenda", "tent", "tarp", "carpa", "toldo"],
        files: &["barraca", "lona", "tent", "tarp", "canvas", "carpa"] },
    Surface { id: "janela", track: "Chuva na Janela (Base)", query: "janela window chuva fraca", environment: "indoor",
        said: &["janela", "janelas", "vidro", "vidros", "vidraca", "window", "windows", "glass", "ventana", "ventanas", "cristal"],
        files: &["janela", "vidro", "window", "windows", "windowsill", "windowpane", "glass", "ventana"] },
    Surface { id: "carro", track: "Chuva no Carro (Base)", query: "carro car windshield chuva", environment: "indoor",
        said: &["carro", "coche", "car", "parabrisa", "parabrisas", "para brisa", "windshield"],
        files: &["car", "carro", "windshield", "windshi", "motorhome", "carpouringwindshi", "carpouringroof", "van"] },
    Surface { id: "asfalto", track: "Chuva no Asfalto (Base)", query: "asfalto asphalt street pavement chuva", environment: "outdoor",
        said: &["asfalto", "calcada", "asphalt", "pavement", "sidewalk", "acera"],
        files: &["asfalto", "calcada", "asphalt", "pavement", "sidewalk", "street", "road", "concrete", "urban", "city", "suburban"] },
    Surface { id: "folhas", track: "Chuva nas Folhas (Base)", query: "floresta forest leaves chuva", environment: "outdoor",
        said: &["folhas", "folhagem", "hojas", "leaves"],
        files: &["leaves", "leaf", "foliage", "folha", "folhas", "forest", "floresta", "jungle", "woods", "trees", "tree"] },
    Surface { id: "aberta", track: "Chuva Aberta (Base)", query: "chuva fraca rain light drizzle", environment: "outdoor",
        said: &["aberta"], files: &[] },
];

/// Rótulo da escolha feita em Novo projeto, gravado na descrição ("Superfície da chuva: telhado").
const SURFACE_LINE: &str = "superficie da chuva:";

/// A superfície que o usuário escolheu ao criar, se escolheu.
pub(super) fn chosen_surface(description: &str) -> Option<&'static Surface> {
    description.lines().find_map(|line| {
        let line = util::normalize_text(line.trim());
        let value = line.strip_prefix(SURFACE_LINE)?.trim_end_matches('.').trim().to_owned();
        SURFACES.iter().find(|surface| surface.id == value)
    })
}

/// A superfície que um texto dá à chuva: a primeira depois de "chuva" (ou logo antes de "rain");
/// sem essa ligação, a primeira citada. Asfalto e folhas só valem quando nenhuma outra aparece
/// ("chuva nas folhas vista da janela" é uma cena de janela), e chuva aberta só por escolha.
pub(super) fn surface_in(text: &str) -> Option<&'static Surface> {
    const RAIN: &[&str] = &["chuva", "chuvas", "chovendo", "garoa", "chuvisco", "temporal", "tempestade", "lluvia", "llovizna", "lloviendo", "tormenta", "rain", "raining", "rainfall", "drizzle"];
    let find = |ids: &[&str], words: &[&str]| SURFACES.iter().find(|surface| ids.contains(&surface.id) && matches_keywords(&words.join(" "), surface.said));
    const STRONG: &[&str] = &["telhado", "barraca", "janela", "carro"];
    let mut cited = None;
    let mut wanted_all = String::new();
    for clause in text.split([',', '.', ';', ':', '\n', '|', '·']) {
        let (wanted, _) = split_negations(clause);
        let words: Vec<&str> = wanted.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
        // "no vidro do carro", "no teto do carro": a gravação certa é a de dentro do carro.
        let at = |i: usize| find(STRONG, &words[i..=i]).map(|surface| {
            let near = &words[i..words.len().min(i + 6)];
            if surface.id == "janela" { find(&["carro"], near).unwrap_or(surface) } else { surface }
        });
        for (i, _) in words.iter().enumerate().filter(|(_, word)| RAIN.contains(word)) {
            if i > 0 && words[i].starts_with("rain") {
                if let Some(surface) = at(i - 1) { return Some(surface); }
            }
            if let Some(surface) = (i + 1..words.len().min(i + 10)).find_map(at) { return Some(surface); }
        }
        cited = cited.or_else(|| (0..words.len()).find_map(at));
        wanted_all.push_str(&wanted);
    }
    cited.or_else(|| find(&["asfalto", "folhas"], &[&wanted_all]))
}

/// Onde a chuva bate nesta cena: a escolha do usuário, o título ou, sem pista nele, O LUGAR.
pub(super) fn rain_surface(title: &str, description: &str) -> Option<&'static Surface> {
    // Com nome de projeto próprio, o título do vídeo é a primeira linha da descrição.
    chosen_surface(description).or_else(|| surface_in(title)).or_else(|| surface_in(description.lines().next().unwrap_or("")))
        .or_else(|| surface_in(&description.split("\n\n").take(2).collect::<Vec<_>>().join("\n")))
}

/// O nome do arquivo diz que chove ("rainforest" é só o lugar).
pub(super) fn names_rain(clip: &catalog::CatalogEntry) -> bool {
    util::normalize_text(&spaced_name(&clip.filename.to_lowercase().replace("rainforest", "forest"))).split_whitespace()
        .any(|word| word.starts_with("rain") || ["chuva", "drizzle", "downpour", "garoa"].contains(&word))
}

/// A gravação foi feita em outra superfície. O nome do arquivo manda; a pasta, que no acervo
/// mistura gravações, só decide quando o nome não cita superfície nenhuma.
pub(super) fn wrong_surface(wanted: &Surface, clip: &catalog::CatalogEntry) -> bool {
    let file = util::normalize_text(&spaced_name(&clip.filename)) + " " + &util::normalize_text(&clip.filename);
    let name = if SURFACES[..5].iter().any(|surface| matches_keywords(&file, surface.files)) { file } else { clip_words(clip) };
    if matches_keywords(&name, &["umbrella"]) { return true; }
    let on = |surface: &Surface| matches_keywords(&name, surface.files);
    let car = on(&SURFACES[3]);
    match wanted.id {
        // Uma janela gravada de dentro serve ao carro; o contrário traz motor e estrada.
        "carro" => !car && (on(&SURFACES[0]) || on(&SURFACES[1])),
        "janela" => car || !on(wanted) && SURFACES.iter().any(on),
        // "Roof of a tent" é lona, não telhado.
        "telhado" => car || on(&SURFACES[1]) || !on(wanted) && SURFACES[..5].iter().any(on),
        // Chuva aberta e folhas aceitam qualquer gravação ao ar livre.
        // "Rain under roof, city" é telhado.
        "aberta" | "folhas" | "asfalto" => SURFACES[..4].iter().any(on),
        _ => !on(wanted) && SURFACES.iter().filter(|surface| surface.id != "folhas").any(on),
    }
}

/// A camada pede chuva fraca e o nome da gravação diz forte, ou o contrário.
fn opposite_intensity(description: &str, clip: &catalog::CatalogEntry) -> bool {
    let (wanted, _) = split_negations(description);
    let name = clip_words(clip);
    let says = |text: &str, strong: bool| CONCEPTS.iter()
        .filter(|(words, _, _)| words[0] == if strong { "forte" } else { "fraca" })
        .any(|(words, tokens, _)| matches_keywords(text, words) || matches_keywords(text, tokens));
    let far = matches_keywords(&wanted, &["distante", "distantes", "longe", "abafada", "abafado"]) && matches_keywords(&name, &["close", "loud"]);
    far || [true, false].into_iter().any(|strong| says(&wanted, strong) && !says(&wanted, !strong) && says(&name, !strong) && !says(&name, strong))
}

/// Pasta, nome do arquivo e etiquetas do catálogo (que trazem a tradução em português),
/// em palavras normalizadas.
pub(super) fn clip_words(clip: &catalog::CatalogEntry) -> String {
    util::normalize_text(&format!("{} {} {}", clip.category, clip.filename, clip.tags.join(" ")))
        .replace(|c: char| !c.is_alphanumeric(), " ")
}

/// Assuntos que a descrição pede e o nome da gravação não cita: a palavra da descrição
/// e as palavras que um nome de gravação usaria para ele.
fn missed_subjects(description: &str, clip: &catalog::CatalogEntry) -> Vec<(String, &'static [&'static str])> {
    let (wanted, _) = split_negations(description);
    let name = clip_words(clip);
    CONCEPTS.iter()
        .filter(|(words, tokens, is_subject)| *is_subject && matches_keywords(&wanted, words) && !matches_keywords(&name, tokens))
        .filter_map(|(words, tokens, _)| {
            let label = words.iter().find(|word| matches_keywords(&wanted, &[**word]))?;
            Some((label.to_string(), *tokens))
        })
        .collect()
}

/// Palavras que aparecem grudadas nos nomes do acervo ("raininterior-carpouringwindshi").
const GLUED: &[&str] = &["rain", "interior", "exterior", "window", "windshield", "car", "roof", "pouring", "tent", "metal",
    "thunder", "seagull", "gull", "bird", "ocean", "sea", "street", "traffic", "forest", "heavy", "light", "drops", "drips"];

/// Nome do arquivo em palavras soltas, separando as grudadas. Uma palavra curta (car, sea)
/// só se separa quando o resto começa com outra palavra conhecida: "cardboard" fica inteiro.
pub(super) fn spaced_name(filename: &str) -> String {
    let name = util::normalize_text(filename).replace(|c: char| !c.is_alphanumeric(), " ");
    let mut out = Vec::new();
    for token in name.split_whitespace() {
        let mut rest = token;
        'split: while !rest.is_empty() {
            for word in GLUED {
                if let Some(after) = rest.strip_prefix(word) {
                    let next_known = GLUED.iter().any(|other| after.starts_with(other));
                    if !after.is_empty() && (next_known || (word.len() >= 4 && after.len() >= 3)) {
                        out.push(word.to_string());
                        rest = after;
                        continue 'split;
                    }
                }
            }
            out.push(rest.to_string());
            break;
        }
    }
    out.join(" ")
}

/// Parceira da base: não toca assunto que a gravação principal não toca (uma chuva de
/// carro não entra como parceira de uma janela de quarto).
pub(super) fn shares_subjects(primary: &catalog::CatalogEntry, clip: &catalog::CatalogEntry) -> bool {
    let (main, other) = (spaced_name(&primary.filename), spaced_name(&clip.filename));
    CONCEPTS.iter().all(|(_, tokens, is_subject)| !*is_subject || !matches_keywords(&other, tokens) || matches_keywords(&main, tokens))
}

/// Elementos que não são a chuva em si: um deles só entra na base se a cena o pede.
const FOREIGN_ELEMENTS: &[&str] = &["riacho", "vento", "gaivota", "mar", "carro", "sirene", "trovao", "grilo", "sapo", "lareira", "floresta"];

/// A gravação (pelo nome ou pela pasta) traz um elemento que a cena não pede, como mar
/// ou lareira numa chuva no vidro. Um "sem mar" na cena também conta como não pedido.
pub(super) fn brings_foreign_element(scene: &str, clip: &catalog::CatalogEntry) -> bool {
    let (wanted, _) = split_negations(scene);
    let name = format!("{} {}", spaced_name(&clip.filename), util::normalize_text(&clip.category));
    CONCEPTS.iter().filter(|(words, _, _)| FOREIGN_ELEMENTS.contains(&words[0])).any(|(words, tokens, _)| {
        (matches_keywords(&name, tokens) || matches_keywords(&name, words)) && !matches_keywords(&wanted, words)
    })
}

/// Palavras de uma descrição que admitem chuva na gravação.
const RAINY_ASKED: &[&str] = &["chuva", "chovendo", "garoa", "chuvisco", "gota", "gotas", "pingo", "pingos", "pingando",
    "goteira", "goteiras", "gotejando", "agua", "poca", "pocas", "temporal", "aguaceiro", "tempestade", "molhada", "molhado",
    "encharcada", "encharcado", "respingos", "enxurrada", "escorrendo", "escorrer", "tamborilando"];
const RAINY_FILE: &[&str] = &["rain", "raining", "rainfall", "rainy", "drizzle", "downpour", "shower", "showers", "raindrops"];

/// Busca estrita: o nome do arquivo não toca nenhum assunto que a camada não pede, e só é
/// chuva se a camada fala de chuva. Sem isso "estalo de fogão de ferro esfriando" achava
/// "rain hitting metal windowsill" e "chiado de chaleira" achava chuva no telhado.
///
/// Numa cena de chuva no carro, "gotas na chapa" aceita gravação feita dentro do carro, mas não
/// motor, estrada nem trânsito.
fn strictly_fits(description: &str, clip: &catalog::CatalogEntry, car: bool) -> bool {
    let (wanted, _) = split_negations(description);
    let name = spaced_name(&clip.filename);
    let inside_car = car && matches_keywords(&wanted, RAINY_ASKED)
        && !matches_keywords(&name, &["cars", "traffic", "vehicle", "engine", "bus", "driving", "highway"]);
    let foreign = CONCEPTS.iter().any(|(words, tokens, is_subject)| *is_subject && matches_keywords(&name, tokens) && !matches_keywords(&wanted, words)
        && !(inside_car && words[0] == "carro"));
    // Nomes grudados ("raininterior", "rainfall") também contam como chuva.
    let rainy_file = matches_keywords(&name, RAINY_FILE) || name.split_whitespace().any(|token| token.starts_with("rain"));
    let rain_mismatch = rainy_file && !matches_keywords(&wanted, RAINY_ASKED);
    !foreign && !rain_mismatch
}

/// Tudo o que a gravação toca (pelos assuntos do nome) é o que a camada descreve: só
/// então um som obrigatório pode assumir a camada sem trocar o assunto dela (grilos não
/// assumem "chuva fina na floresta", mas uma poça assume "pingos caindo em poça").
fn covers_only_what_is_asked(description: &str, clip: &catalog::CatalogEntry) -> bool {
    let (wanted, _) = split_negations(description);
    // Só o nome do arquivo: as etiquetas trazem sinônimos da pasta ("chuva com agua" vira
    // riacho, stream...) que a gravação não toca.
    let name = util::normalize_text(&clip.filename).replace(|c: char| !c.is_alphanumeric(), " ");
    let mut own = CONCEPTS.iter().filter(|(_, tokens, is_subject)| *is_subject && matches_keywords(&name, tokens)).peekable();
    own.peek().is_some() && own.all(|(words, _, _)| matches_keywords(&wanted, words))
}

/// Quanto o nome (pasta + arquivo) da gravação combina com a descrição da camada.
/// Devolve (acertos no assunto, acertos em intensidade/chuva, assuntos pedidos), ou
/// `None` quando a gravação é justamente o que a descrição recusa.
fn concept_score(description: &str, clip: &catalog::CatalogEntry) -> Option<(usize, usize, usize)> {
    let (wanted, refused) = split_negations(description);
    let name = clip_words(clip);
    let (mut subject, mut general, mut asked) = (0, 0, 0);
    for (words, tokens, is_subject) in CONCEPTS {
        if *is_subject && matches_keywords(&refused, words) && !matches_keywords(&wanted, words) && matches_keywords(&name, tokens) {
            return None;
        }
        if !matches_keywords(&wanted, words) {
            continue;
        }
        if *is_subject {
            asked += 1;
        }
        if matches_keywords(&name, tokens) {
            if *is_subject { subject += 1 } else { general += 1 }
        }
    }
    Some((subject, general, asked))
}

/// A mesma gravação pode estar no acervo em duas pastas (e com "(USADO)" no nome):
/// o nome do arquivo sem isso identifica o som.
fn sound_key(clip: &catalog::CatalogEntry) -> String {
    util::sound_key(&clip.filename)
}

fn in_roots(paths: &AppPaths, roots: &[String], clip: &catalog::CatalogEntry) -> bool {
    catalog::get_clip_by_id(&paths.catalog_db, &clip.clip_id)
        .ok()
        .is_some_and(|record| crate::security::resolve_vault_file(&record.root_folder, &record.rel_path, roots).is_ok())
}

/// Lê o mapa de camadas e escolhe uma gravação para cada camada. Nunca falha: um mapa
/// inválido só deixa a composição como antes.
pub(super) fn resolve(
    paths: &AppPaths,
    roots: &[String],
    scene: &ScenePlan,
    duration: f64,
    map: Option<&serde_json::Value>,
    reserved: &HashSet<String>,
    wishes: &Wishes,
) -> Narrative {
    // Sem mapa (ou mapa inválido) só os sons obrigatórios viram camadas.
    let raw = map.and_then(|map| serde_json::from_value::<RawMap>(map.clone()).ok())
        .unwrap_or(RawMap { posicao_ouvinte: String::new(), camadas: Vec::new(), base_db: None });
    let scene_text = util::normalize_text(&std::iter::once(raw.posicao_ouvinte.as_str())
        .chain(raw.camadas.iter().map(|layer| layer.som.as_str()))
        .chain(wishes.car.then_some("carro"))
        .collect::<Vec<_>>()
        .join(" "));
    let acceptable = |clip: &catalog::CatalogEntry| {
        !entry_matches_exclusion(clip, &scene.excluded_elements) && !surface_not_in_scene(clip, &scene_text)
    };
    // Gravações já dadas a camadas anteriores do mapa, com as janelas delas. A IA às
    // vezes repete o mesmo arquivo em duas camadas ao mesmo tempo, que soariam iguais;
    // em janelas que não se cruzam a mesma gravação pode voltar.
    let mut taken: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    let all = catalog::all_entries(&paths.catalog_db, None).unwrap_or_default();
    // A base não toca de novo numa camada, nem pela cópia dela em mp3 ou em outra pasta.
    let reserved = super::with_copies(&all, reserved);
    let mut used = reserved.clone();
    // Rodízio: o uso recente conta pelo som, não pelo arquivo (a mesma gravação pode
    // estar em duas pastas ou com "(USADO)" no nome).
    let mut weight_by_sound: HashMap<String, f64> = HashMap::new();
    for clip in &all {
        if let Some(weight) = wishes.recent_weight.get(&clip.clip_id) {
            *weight_by_sound.entry(sound_key(clip)).or_default() += weight;
        }
    }
    let recent = |clip: &catalog::CatalogEntry| weight_by_sound.get(&sound_key(clip)).copied().unwrap_or(0.0);
    // Pasta preferida: vale um assunto a mais na disputa (ganha empates e de quem acerta
    // só um assunto a mais), sem limitar o acervo.
    let preferred = |clip: &catalog::CatalogEntry| usize::from(wishes.priorities.prefers(&clip.category));
    let pinned_ids: HashSet<&str> = wishes.pins.iter().map(|(_, clip)| clip.clip_id.as_str()).collect();
    let mut narrative = Narrative { base_db: raw.base_db, ..Default::default() };
    for layer in raw.camadas.iter().take(24) {
        let som = layer.som.split_whitespace().collect::<Vec<_>>().join(" ");
        let (Some(start), Some(end)) = (clock(&layer.inicio), clock(&layer.fim)) else { continue };
        let (start, end) = (start.clamp(0.0, duration), end.clamp(0.0, duration));
        let event = is_event(&layer.tipo);
        let busy = |clip: &catalog::CatalogEntry| taken.get(&sound_key(clip))
            .is_some_and(|windows| windows.iter().any(|w| overlap(*w, (start, end)) > 0.0));
        if som.is_empty() || end - start < if event { 1.0 } else { 30.0 } {
            continue;
        }
        let ai_clip = layer.arquivo.as_deref()
            .and_then(|path| catalog::find_by_relative_path(&paths.catalog_db, roots, path).ok())
            .filter(|clip| catalog::allows(&clip.clip_id));
        // Som obrigatório indicado pela IA: entra como está (o usuário já o escolheu).
        let pinned_ai = ai_clip.clone().filter(|clip| pinned_ids.contains(clip.clip_id.as_str()) && !busy(clip));
        let from_ai = ai_clip
            .filter(|clip| acceptable(clip) && !busy(clip)
                && if event { clip.duration_sec <= EVENT_MAX_SEC } else { clip.duration_sec >= BED_MIN_SEC });
        // Sem ID válido da IA: procura no acervo inteiro pelo assunto da camada. Uma
        // gravação só serve se acertar o assunto pedido (calha, folhas, metal...); sem
        // nenhuma que acerte, a camada vira lacuna em vez de um som errado.
        let fits = |clip: &catalog::CatalogEntry| if event { (0.5..=EVENT_MAX_SEC).contains(&clip.duration_sec) } else { clip.duration_sec >= BED_MIN_SEC };
        let thunder = event && matches_keywords(&util::normalize_text(&som), &["trovao", "trovoes", "trovoada", "trovoadas", "relampago", "raio"]);
        let calm_thunder = thunder && (wishes.sleep || matches_keywords(&util::normalize_text(&som), &["distante", "distantes", "longe", "ao longe", "fundo", "abafado", "abafados", "suave"]));
        let gentle = |clip: &catalog::CatalogEntry| !(calm_thunder && is_close_crack(clip));
        let from_ai = from_ai.filter(|clip| gentle(clip));
        // A busca só roda quando a IA não indicou gravação válida (ou o pedido do usuário
        // a recusou). Ela é estrita: a gravação não pode tocar assunto que a camada não
        // pede (gaivotas, mar, carro...) nem ser chuva quando a camada não fala de chuva.
        // Depois de uma reprovação, manter o pedido e os tempos, variando só fontes livres.
        let retry = wishes.retry > 0 && layer.direction.trechos.is_empty() && pinned_ai.is_none();
        let rejected = |clip: &catalog::CatalogEntry| retry && recent(clip) >= REJECTED_WEIGHT;
        let mut partners = Vec::new();
        // Esta camada já reprovou um take com uma das gravações que servem a ela.
        let mut failed_before = false;
        let searched = if !retry && (from_ai.is_some() || pinned_ai.is_some()) { None } else {
            let mut ranked: Vec<_> = all.iter()
                .filter(|clip| !retry || (!reserved.contains(&clip.clip_id)
                    && !pinned_ids.contains(clip.clip_id.as_str())
                    && from_ai.as_ref().is_none_or(|old| sound_key(old) != sound_key(clip))))
                .filter(|clip| fits(clip) && acceptable(clip) && !busy(clip) && gentle(clip) && strictly_fits(&som, clip, wishes.car))
                .filter_map(|clip| Some((concept_score(&som, clip)?, clip)))
                .filter(|((subject, general, asked), _)| if *asked > 0 { *subject > 0 } else { *general > 0 })
                .collect();
            // Empate: a gravação inédita no projeto, depois a menos usada nos vídeos
            // anteriores (cada vídeo puxa outra parte do acervo) e, numa camada contínua,
            // a mais longa (mais matéria para a remontagem).
            ranked.sort_by_key(|((subject, general, _), clip)| (opposite_intensity(&som, clip), std::cmp::Reverse(*subject + preferred(clip)), std::cmp::Reverse(*general),
                used.contains(&clip.clip_id), (recent(clip) * 10.0).round() as u64,
                std::cmp::Reverse(if event { 0 } else { clip.duration_sec as u64 })));
            if retry {
                ranked.sort_by_key(|(_, c)| (opposite_intensity(&som, c), used.contains(&c.clip_id), (recent(c) * 10.0).round() as u64));
                let n = ranked.iter().take_while(|(_, c)| !used.contains(&c.clip_id) && recent(c) == 0.0).count().min(4);
                if n > 1 { ranked[..n].rotate_left((wishes.retry as usize - 1) % n); }
            }
            failed_before = ranked.iter().any(|(_, clip)| rejected(clip));
            let best = ranked.first().map(|((subject, _, _), _)| *subject);
            let mut found = ranked.into_iter().filter(|(_, clip)| in_roots(paths, roots, clip));
            let first = found.next().map(|(_, clip)| clip.clone());
            // No mapa local a camada longa reveza gravações: mais matéria distinta e menos repetição
            // de um vídeo para outro. No mapa da IA vale a gravação que ela escolheu.
            if raw.base_db.is_some() && !event {
                let mut sounds: HashSet<String> = first.iter().map(sound_key).collect();
                let extra = (((end - start) / VOICE_SEC) as usize).min(2);
                partners = found.filter(|((subject, _, _), clip)| Some(*subject) >= best.map(|n| n.min(1)) && !used.contains(&clip.clip_id) && !rejected(clip)
                        && !opposite_intensity(&som, clip) && sounds.insert(sound_key(clip)))
                    .map(|(_, clip)| clip.clone()).take(extra).collect();
            }
            first
        };
        // A indicação válida da IA sempre vale (6.11.13): ela vê a imagem, a narrativa e o
        // acervo inteiro com pastas, uso recente e preferências. A troca por palavra-chave
        // que havia aqui desfazia escolhas boas ("rain-windows-interior" virava uma gravação
        // da pasta telhado; "pitter-patter" na janela por dentro virava parapeito de fora).
        let pinned = pinned_ai.is_some();
        let from_ai = from_ai.filter(|_| searched.is_none());
        let clip = pinned_ai.or(from_ai.clone()).or(searched);
        // Nos últimos takes, uma camada que já reprovou e só tem gravação recente do canal fica de
        // fora: melhor do que gastar as tentativas nela e recusar o vídeo inteiro.
        let Some(clip) = clip.filter(|clip| pinned || wishes.retry < 3 || !failed_before
            || recent(clip) < crate::creative::COOLDOWN_WEIGHT) else {
            narrative.gaps.push(som);
            continue;
        };
        used.insert(clip.clip_id.clone());
        for clip in std::iter::once(&clip).chain(&partners) {
            taken.entry(sound_key(clip)).or_default().push((start, end));
            used.insert(clip.clip_id.clone());
        }
        let subject_match = concept_score(&som, &clip).map_or((0, 0), |(subject, _, asked)| (subject, asked));
        let missed = missed_subjects(&som, &clip).into_iter()
            .map(|(label, tokens)| (label, all.iter().any(|other| fits(other) && acceptable(other) && matches_keywords(&clip_words(other), tokens))))
            .collect();
        let from_ai = from_ai.is_some() || pinned;
        let mut automation: Vec<(f64, f64, f64)> = layer.automacao.iter()
            .filter_map(|point| Some((clock(&point.tempo)?.clamp(start, end), point.volume_db.clamp(-60.0, 0.0), (point.fade_min * 60.0).clamp(0.0, 3600.0))))
            .collect();
        automation.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (at, per_hour) = event_plan(layer.frequencia_eventos.as_deref(), start, end);
        narrative.layers.push(Layer {
            direction:layer.direction.clone(),
            som,
            event,
            start,
            end,
            opens_video: start <= 1.0,
            closes_video: end >= duration - 1.0,
            volume_db: layer.volume_db.unwrap_or(-14.0).clamp(-48.0, 0.0),
            pan: layer.pan.clamp(-1.0, 1.0),
            distance: distance_of(&layer.distancia),
            automation,
            per_hour,
            at,
            clip,
            partners,
            from_ai,
            subject_match,
            missed,
            pinned,
        });
    }
    // Com áudios escolhidos, a lacuna não é falta no acervo: é um som que a pessoa não marcou.
    if catalog::is_limited() && !narrative.gaps.is_empty() {
        let gaps = std::mem::take(&mut narrative.gaps).join("; ");
        narrative.priority_notes.push(format!("Sem som correspondente entre os áudios escolhidos: {gaps}."));
    }
    honor_pins(&mut narrative, wishes, duration);
    schedule(&mut narrative);
    if !wishes.priorities.folders.is_empty() {
        let total = narrative.layers.len();
        let from_folder = narrative.layers.iter().filter(|layer| preferred(&layer.clip) == 1).count();
        narrative.priority_notes.push(format!("Pastas preferidas: {from_folder} de {total} camadas da narrativa vieram delas \
            (as outras não tinham nessas pastas um som que combinasse)."));
    }
    narrative
}

/// Garante cada som obrigatório na narrativa. Se a IA não o usou, ele assume a camada
/// do mesmo tipo que descreve exatamente o que ele toca (mantendo tempos e volumes que a
/// IA planejou) ou, sem nenhuma assim, vira uma camada nova que cobre o vídeo.
fn honor_pins(narrative: &mut Narrative, wishes: &Wishes, duration: f64) {
    use super::designer::PinRole;
    for (role, clip) in &wishes.pins {
        let name = clip.filename.as_str();
        // "IA decide": curta vira evento; trovão também, por mais longa que seja (um trovão
        // de 6 min tocando a noite toda como cama seria um susto contínuo).
        let thunder = matches_keywords(&clip_words(clip), &["thunder", "thunderstorm", "trovao", "trovoada", "lightning"]);
        let event = match role {
            PinRole::Evento => true,
            PinRole::Cama | PinRole::Base => false,
            PinRole::Auto => clip.duration_sec <= EVENT_MAX_SEC || thunder,
        };
        let mut placed = false;
        for layer in narrative.layers.iter_mut().filter(|layer| layer.clip.clip_id == clip.clip_id) {
            layer.pinned = true;
            // A camada pedida pelo usuário vale sobre o tipo que a IA deu.
            if *role != PinRole::Auto {
                layer.event = event;
            }
            placed = true;
        }
        if placed {
            let layer = narrative.layers.iter().find(|layer| layer.clip.clip_id == clip.clip_id).map(|layer| layer.som.clone()).unwrap_or_default();
            narrative.priority_notes.push(format!("Som obrigatório {name} → camada «{layer}»."));
            continue;
        }
        let target = narrative.layers.iter().enumerate()
            .filter(|(_, layer)| layer.event == event && !layer.pinned && covers_only_what_is_asked(&layer.som, clip))
            .filter_map(|(index, layer)| {
                let (subject, general, _) = concept_score(&layer.som, clip)?;
                (subject > 0).then_some((index, (subject, general, (layer.end - layer.start) as u64)))
            })
            .max_by_key(|(_, rank)| *rank)
            .map(|(index, _)| index);
        if let Some(index) = target {
            let layer = &mut narrative.layers[index];
            layer.subject_match = concept_score(&layer.som, clip).map_or((0, 0), |(subject, _, asked)| (subject, asked));
            layer.missed = Vec::new();
            layer.clip = clip.clone();
            layer.partners.clear();
            layer.from_ai = false;
            layer.pinned = true;
            narrative.priority_notes.push(format!("Som obrigatório {name} → assumiu a camada «{}».", layer.som));
            continue;
        }
        let beds: Vec<f64> = narrative.layers.iter().filter(|layer| !layer.event).map(|layer| layer.volume_db).collect();
        let events: Vec<f64> = narrative.layers.iter().filter(|layer| layer.event).map(|layer| layer.volume_db).collect();
        let top_bed = beds.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let volume_db = if event {
            if events.is_empty() { -12.0 } else { events.iter().sum::<f64>() / events.len() as f64 }
        } else if top_bed.is_finite() { top_bed - 6.0 } else { -16.0 };
        let stem = std::path::Path::new(name).file_stem().and_then(|stem| stem.to_str()).unwrap_or(name);
        narrative.layers.push(Layer {
            direction:Default::default(),
            som: format!("Som obrigatório: {stem}"),
            event,
            start: 0.0,
            end: duration,
            opens_video: true,
            closes_video: true,
            volume_db: volume_db.clamp(-48.0, 0.0),
            pan: 0.0,
            distance: 0.5,
            automation: Vec::new(),
            per_hour: (2.0, 5.0),
            at: Vec::new(),
            clip: clip.clone(),
            partners: Vec::new(),
            from_ai: false,
            subject_match: (1, 1),
            missed: Vec::new(),
            pinned: true,
        });
        narrative.priority_notes.push(format!("Som obrigatório {name} → nova {} no vídeo inteiro.",
            if event { "camada de eventos" } else { "camada contínua" }));
    }
}

/// Dá lugar aos áudios escolhidos que nenhuma camada usou: os contínuos se revezam em até duas
/// faixas abaixo da base; os curtos e os trovões viram eventos, cada um na sua parte do vídeo.
pub(super) fn play_rest(edl: &mut edl::Edl, rest: Vec<catalog::CatalogEntry>,
    analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>, rng: &mut ChaCha8Rng) {
    const TURN_SEC: f64 = 60.0;
    let duration = edl.total_duration_sec as f64;
    let Some(base) = edl.tracks.iter().find(|track| track.role == edl::TrackRole::BaseAmbience) else { return };
    let (reference, offset) = (super::designer::delivered_level(base, analyses), base.gain_db);
    let is_thunder = |clip: &catalog::CatalogEntry| matches_keywords(&clip_words(clip), &["thunder", "thunderstorm", "trovao", "trovoada", "trovoadas"]);
    let (events, beds): (Vec<_>, Vec<_>) = rest.into_iter().partition(|clip| is_thunder(clip) && !(names_rain(clip) && clip.duration_sec >= EVENT_MAX_SEC)
        || clip.duration_sec < if names_rain(clip) { 10.0 } else { EVENT_MAX_SEC });
    let (thunders, details): (Vec<_>, Vec<_>) = events.into_iter().partition(is_thunder);
    let layer = |som: &str, event: bool, start: f64, end: f64, volume_db: f64, clips: &[catalog::CatalogEntry]| Layer {
        direction: Default::default(), som: som.to_owned(), event, start, end,
        opens_video: start <= 1.0, closes_video: end >= duration - 1.0, volume_db, pan: 0.0, distance: 0.5,
        automation: Vec::new(), per_hour: (2.0, 5.0), at: Vec::new(), clip: clips[0].clone(), partners: clips[1..].to_vec(),
        from_ai: false, subject_match: (1, 1), missed: Vec::new(), pinned: true,
    };
    let mut made = Vec::new();
    let per_track = ((duration / TURN_SEC) as usize).max(1);
    for (n, clips) in beds.chunks(per_track).take(2).enumerate() {
        let Some(mut track) = track(900 + n, &layer("Áudios escolhidos", false, 0.0, duration, -8.0, clips), reference, offset, analyses, rng) else { continue };
        // Cada um tem a própria vez: a passagem não pode ocupar o trecho inteiro.
        let turn = duration / track.segments.len() as f64;
        for segment in &mut track.segments {
            let fade = segment.transition_in_crossfade_ms.unwrap_or(4000).min((turn * 250.0) as u32);
            segment.transition_in_crossfade_ms = Some(fade);
        }
        track.pan = [0.12, -0.12][n];
        made.push(track);
    }
    for (n, (name, clips)) in [("Trovões escolhidos", thunders), ("Sons pontuais escolhidos", details)].into_iter().enumerate() {
        let room = 16usize.saturating_sub(edl.tracks.len() + made.len());
        // Uma faixa para todos: o volume de cada gravação vai nos próprios trechos.
        let slot = duration / clips.len().max(1) as f64;
        let mut joined: Option<edl::Track> = None;
        for (i, clip) in clips.iter().enumerate().take_while(|_| room > 0) {
            let part = layer(name, true, slot * i as f64, slot * (i + 1) as f64, -6.0, std::slice::from_ref(clip));
            let Some(part) = track(910 + n * 2000 + i, &part, reference, offset, analyses, rng) else { continue };
            match &mut joined {
                None => joined = Some(part),
                Some(whole) => {
                    let gain = part.gain_db - whole.gain_db;
                    whole.segments.extend(part.segments.into_iter().map(|mut segment| {
                        for point in segment.automation_points.iter_mut().flatten() { point.gain_db = (point.gain_db + gain).clamp(-48.0, 12.0); }
                        segment
                    }));
                }
            }
        }
        made.extend(joined);
    }
    for (n, mut track) in made.into_iter().enumerate() {
        if edl.tracks.len() >= 16 { break; }
        track.id = format!("trk_chosen_{n}");
        edl.tracks.push(track);
    }
}

impl Layer {
    /// Ganho relativo (dB) da camada no instante `t`: entra e sai com fade e segue as
    /// automações do mapa (cada uma chega ao volume pedido ao fim do seu fade).
    fn gain_at(&self, t: f64) -> f64 {
        let length = self.end - self.start;
        let fade = (length * 0.2).min(600.0).max(1.0);
        let enter=self.direction.entrada.as_ref().map_or(fade,|m|(60.*m.fade_min).clamp(0.01,length.max(0.01)));
        let exit=self.direction.saida.as_ref().map_or(fade,|m|(60.*m.fade_min).clamp(0.01,length.max(0.01)));
        let smooth=|v:f64| v*v*(3.-2.*v);
        let edge = if self.event {
            0.0
        } else {
            let into = if self.opens_video { 1.0 } else { smooth(((t-self.start)/enter).clamp(0.,1.)) };
            let out = if self.closes_video { 1.0 } else { smooth(((self.end-t)/exit).clamp(0.,1.)) };
            -36.0 * (1.0 - into.min(out))
        };
        let mut level = self.volume_db;
        for &(at, volume, fade) in &self.automation {
            if t >= at {
                level = volume;
            } else if t > at - fade && fade > 0.0 {
                let k = (t - (at - fade)) / fade;
                level += (volume-level)*smooth(k);
                break;
            } else {
                break;
            }
        }
        edge + (level - self.volume_db)
    }

    fn curve(&self, start: f64, end: f64) -> Vec<edl::AutomationPoint> {
        let mut times = vec![start, end];
        let length = self.end - self.start;
        let fade = (length * 0.2).min(600.0).max(1.0);
        for i in 0..=16 {
            let f=i as f64/16.;
            times.extend([self.start + f*self.direction.entrada.as_ref().map_or(fade,|m|m.fade_min*60.).min(length),
                          self.end - f*self.direction.saida.as_ref().map_or(fade,|m|m.fade_min*60.).min(length)]);
        }
        for &(at, _, fade) in &self.automation {
            for i in 0..=8 {times.push(at-fade*i as f64/8.);}
        }
        times.retain(|t| *t >= start && *t <= end);
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        times.into_iter().map(|time_sec| edl::AutomationPoint { time_sec, gain_db: self.gain_at(time_sec).clamp(-48.0, 12.0), linear: None }).collect()
    }
}

/// Elementos de posição ("dentro do carro", "a casa em frente"): dizem onde se ouve, não o que soa.
const PLACES: &[&str] = &["carro", "casa", "sirene", "calcada"];
/// Sons isolados, que entram como eventos espaçados.
const ISOLATED: &[&str] = &["trovao", "gaivota"];
/// Camadas contínuas do mapa local, além da base.
const LOCAL_BEDS: usize = 5;
/// Uma camada do mapa local ganha uma gravação a mais a cada tanto (até três).
const VOICE_SEC: f64 = 2.5 * 3600.0;

struct Act { start: f64, end: f64, name: String, near: String, far: String }

/// Lê os atos escritos na narrativa ("00:00:00 a 01:20:00 · Nome", "Perto — ...", "Ao fundo — ...").
fn read_acts(description: &str) -> Vec<Act> {
    let mut acts: Vec<Act> = Vec::new();
    for line in description.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut words = line.splitn(4, ' ');
        let times = (words.next().and_then(clock), words.next(), words.next().and_then(|word| clock(word.trim_end_matches('.'))));
        if let (Some(start), Some("a"), Some(end)) = times {
            let rest = words.next().unwrap_or("");
            // "· Nome do ato" é só o nome; sem o ponto médio, o texto do ato vem na mesma linha.
            let near = if rest.starts_with('·') { String::new() } else { rest.to_owned() };
            let name = if near.is_empty() { rest.trim_start_matches(['·', ' ']).to_owned() } else { String::new() };
            acts.push(Act { start, end, name, near, far: String::new() });
        } else if line.starts_with("NOTAS DE") || line.starts_with("Pedidos extras") {
            break;
        } else if let Some(act) = acts.last_mut() {
            let far = line.starts_with("Ao fundo");
            let text = line.strip_prefix("Perto").or_else(|| line.strip_prefix("Ao fundo")).unwrap_or(line);
            let side = if far { &mut act.far } else { &mut act.near };
            side.push_str(text.trim_start_matches([' ', '—', '–', '-', ':']));
            side.push(' ');
        }
    }
    acts.retain(|act| act.end > act.start);
    acts
}

pub(super) fn has_acts(description: &str) -> bool { !read_acts(description).is_empty() }

/// Reescreve os atos da narrativa em outra ordem e com outras durações, mantendo a abertura e o
/// desfecho. Cada ato leva o próprio texto e o trecho de onde veio. `None` com menos de 3 atos.
pub(super) fn reorder_acts(description: &str, duration: f64, past: &[Vec<String>], rng: &mut ChaCha8Rng) -> Option<(String, Vec<super::variation::Act>)> {
    let header = |line: &str| {
        let mut words = line.trim().splitn(4, ' ');
        let start = words.next().and_then(clock)?;
        if words.next()? != "a" { return None; }
        let end = words.next().and_then(|word| clock(word.trim_end_matches('.')))?;
        (end > start).then(|| (start, end, words.next().unwrap_or("").to_owned()))
    };
    let (mut before, mut blocks, mut after) = (Vec::new(), Vec::<(f64, f64, String, Vec<&str>)>::new(), Vec::new());
    for line in description.lines() {
        let trimmed = line.trim();
        if !after.is_empty() || !blocks.is_empty() && (trimmed.starts_with("NOTAS DE") || trimmed.starts_with("Pedidos extras")) {
            after.push(line);
        } else if let Some((start, end, rest)) = header(line) {
            blocks.push((start, end, rest, Vec::new()));
        } else if let Some(block) = blocks.last_mut() {
            block.3.push(line);
        } else {
            before.push(line);
        }
    }
    let n = blocks.len();
    if n < 3 || blocks.windows(2).any(|w| w[1].0 < w[0].1 - 1.0) { return None; }
    let scale = duration / blocks[n - 1].1.max(1.0);
    let name = |rest: &str, index: usize| if rest.starts_with('·') { rest.trim_start_matches(['·', ' ']).to_owned() } else { format!("Ato {}", index + 1) };
    let mut order: Vec<usize> = (0..n).collect();
    for _ in 0..30 {
        order[1..n - 1].shuffle(rng);
        let names: Vec<String> = order.iter().map(|&i| name(&blocks[i].2, i)).collect();
        if !past.contains(&names) && (n == 3 || order[1..n - 1].windows(2).any(|w| w[1] < w[0])) { break; }
    }
    let weights: Vec<f64> = order.iter().map(|&i| (blocks[i].1 - blocks[i].0) * if i == 0 { 1.0 } else { rng.gen_range(0.75..=1.3) }).collect();
    let total: f64 = weights.iter().sum();
    let grid = if duration > 1200.0 { 60.0 } else { 5.0 };
    let (mut acts, mut text, mut at) = (Vec::new(), before.iter().map(|line| line.to_string()).collect::<Vec<_>>(), 0.0);
    for (slot, &i) in order.iter().enumerate() {
        let (start, end, rest, body) = &blocks[i];
        let next = if slot + 1 == n { duration } else { ((at + duration * weights[slot] / total) / grid).round() * grid };
        if next <= at { return None; }
        text.push(format!("{} a {} {rest}", util::fmt_hms(at), util::fmt_hms(next)).trim_end().to_owned());
        text.extend(body.iter().map(|line| line.to_string()));
        acts.push(super::variation::Act { name: name(rest, i), start: at, end: next, from: [start * scale, end * scale], gain_db: 0.0 });
        at = next;
    }
    text.extend(after.iter().map(|line| line.to_string()));
    Some((text.join("\n"), acts))
}

/// Palavras do nome e das etiquetas que contam a força e a distância da gravação.
const HEAVY: &[&str] = &["heavy", "hard", "downpour", "strong", "intense", "pouring", "torrential", "forte", "pesada", "intensa", "temporal"];
const LIGHT: &[&str] = &["light", "soft", "gentle", "drizzle", "calm", "fine", "leve", "fraca", "suave", "garoa", "mansa"];
const NEAR: &[&str] = &["close", "crack", "cracks", "clap", "claps", "loud", "thunderclap", "estalo", "proximo", "proxima"];
const FAR: &[&str] = &["distant", "rumble", "rumbles", "rumbling", "far", "low", "soft", "distante", "longe"];

/// Nome com as palavras separadas ("CloseCrack" e "Close_Crack" valem o mesmo) e as etiquetas.
fn strength_words(clip: &catalog::CatalogEntry) -> String {
    let mut name = String::new();
    let mut lower = false;
    for c in clip.filename.chars() {
        if c.is_uppercase() && lower { name.push(' '); }
        lower = c.is_lowercase();
        name.push(c);
    }
    format!("{} {}", spaced_name(&name), clip_words(clip))
}

pub(super) fn is_heavy(clip: &catalog::CatalogEntry) -> bool {
    let words = strength_words(clip);
    matches_keywords(&words, HEAVY) && !matches_keywords(&words, LIGHT)
}
pub(super) fn is_light(clip: &catalog::CatalogEntry) -> bool {
    let words = strength_words(clip);
    matches_keywords(&words, LIGHT) && !matches_keywords(&words, HEAVY)
}
/// Trovão de estalo ou de perto. "Close" vale mais que "rumble": o ataque é que assusta.
pub(crate) fn is_close_crack(clip: &catalog::CatalogEntry) -> bool {
    let words = strength_words(clip);
    matches_keywords(&words, NEAR) && !matches_keywords(&words, &["distant", "far", "distante", "longe"])
}
pub(super) fn is_far(clip: &catalog::CatalogEntry) -> bool { matches_keywords(&strength_words(clip), FAR) && !is_close_crack(clip) }

/// Força que o texto pede: `Some(true)` forte, `Some(false)` leve, `None` quando não diz ou diz as duas.
pub(super) fn asked_strength(text: &str) -> Option<bool> {
    let (wanted, _) = split_negations(text);
    let says = |strong: bool| CONCEPTS.iter().any(|(words, _, _)| words[0] == if strong { "forte" } else { "fraca" } && matches_keywords(&wanted, words))
        || !strong && matches_keywords(&wanted, &["chuvinha", "leves", "chuva calma"]);
    match (says(true), says(false)) { (true, false) => Some(true), (false, true) => Some(false), _ => None }
}

/// Deixa só o que combina, quando há algo que combine.
pub(super) fn keep_fitting(pool: &mut Vec<catalog::CatalogEntry>, fits: impl Fn(&catalog::CatalogEntry) -> bool) {
    if pool.iter().any(&fits) { pool.retain(fits); }
}

/// Quanto a frase faz a camada crescer ou recuar naquele ato (dB).
fn lean_of(sentence: &str) -> f64 {
    let text = util::normalize_text(sentence);
    let grows = ["cresce", "aument", "ganha", "encorpa", "mais chei", "mais fort", "preench", "domina", "mais aud"].iter().any(|word| text.contains(word));
    let fades = ["diminu", "enfraque", "recua", "mais frac", "mais baix", "perde", "rarei", "mais espac", "some", "afina", "mais discret"].iter().any(|word| text.contains(word));
    match (grows, fades) { (true, false) => 2.0, (false, true) => -3.0, _ => 0.0 }
}

/// Sons que nascem dentro do abrigo: a janela fechada não os abafa.
const INDOOR_SOUNDS: &[&str] = &["lareira", "fogueira", "fogo", "fogao", "fireplace", "brasa", "vela", "chaleira", "relogio", "ronronar"];

/// `(abrigo, abertura ou clímax, calmaria final)` pelo que o texto do ato pede. A calmaria vale
/// pelo nome do ato ou no último: no meio, quem "se dissipa" costuma ser um trovão ou o vento.
fn act_mood(act: &Act, last: bool) -> (bool, bool, bool) {
    let (text, _) = split_negations(&format!("{}. {} {}", act.name, act.near, act.far));
    let any = |words: &[&str]| matches_keywords(&text, words);
    let ending = if last { text.clone() } else { split_negations(&act.name).0 };
    (
        any(&["de dentro", "dentro do", "dentro da", "dentro de", "la dentro", "aqui dentro", "cabana", "chale", "quarto", "abrigo", "abrigado", "abrigada", "interior", "barraca",
            "janela fechada", "janelas fechadas", "porta fechada", "fecha a janela", "fecha a porta"]),
        any(&["climax", "apice", "auge", "exterior", "ar livre", "ceu aberto", "campo aberto",
            "janela aberta", "abre a janela", "abre a porta", "sai da cabana", "sai do abrigo"]),
        matches_keywords(&ending, &["dissip*", "dissolve", "calmaria", "se afasta", "se afastam", "afastando", "vai embora", "enfraquec*",
            "perde forca", "ultimas gotas", "ultimos pingos"]),
    )
}

/// Liga janela, largura e distância das camadas contínuas ao lugar de cada ato: abrigo fecha a
/// janela e estreita, clímax abre e aproxima, calmaria se afasta aos poucos. O abrigo só conta
/// quando a história entra ou sai dele; se todos os atos são lá dentro, a janela fixa da cena
/// já cuida disso. Devolve quantos atos mudaram o espaço.
pub(super) fn apply_scene(edl: &mut edl::Edl, description: &str, excluded: &[String]) -> usize {
    let mut acts = read_acts(description);
    acts.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut last = 0.0;
    acts.retain(|act| { let keep = act.start >= last; if keep { last = act.end; } keep });
    if acts.is_empty() || acts.len() > 200 { return 0; }
    let scale = edl.total_duration_sec as f64 / last;
    let moods: Vec<_> = acts.iter().enumerate().map(|(i, act)| act_mood(act, i + 1 == acts.len())).collect();
    let sheltered = moods.iter().filter(|mood| mood.0).count();
    let moves = sheltered < moods.len();
    let muffle = !excluded.iter().any(|item| item == "abafar");
    let mut points: Vec<edl::ScenePoint> = Vec::new();
    let mut changed = 0;
    for (index, (act, &(shelter, open, calm))) in acts.iter().zip(&moods).enumerate() {
        let shelter = shelter && moves;
        changed += usize::from(shelter || open || calm);
        let (start, end) = (act.start * scale, act.end * scale);
        let point = |time_sec, distance| edl::ScenePoint {
            time_sec, distance,
            occlusion_pct: if shelter && muffle { 22.0 } else { 0.0 },
            width: 1.0 + if open { 0.12 } else { 0.0 } - if shelter { 0.10 } else { 0.0 },
        };
        let near = if open { -0.15 } else { 0.0 };
        // A mudança acontece no começo do ato, sem pressa.
        let ramp = if index == 0 { 0.0 } else { ((end - start) * 0.25).min(600.0) };
        points.push(point(start + ramp, near));
        points.push(point(end, if calm { 0.25 } else { near }));
    }
    if changed == 0 { return 0; }
    for track in edl.tracks.iter_mut().filter(|track| track.role != edl::TrackRole::EventDrama) {
        let indoor = matches_keywords(&util::normalize_text(&track.name), INDOOR_SOUNDS);
        let chain = track.dsp_chain.get_or_insert_with(Default::default);
        let mut own = points.clone();
        // Quem já está colado no ouvinte não teria como chegar mais perto no clímax: descansa um
        // pouco atrás no resto do vídeo.
        let nearest: f64 = chain.distance_automation.iter().flatten().map(|point| point.distance).reduce(f64::min).unwrap_or(0.0)
            + chain.distance_offset.unwrap_or(0.0);
        if moods.iter().any(|mood| mood.1) {
            let room = (0.15 - nearest).clamp(0.0, 0.15);
            own.iter_mut().for_each(|point| point.distance += room);
        }
        if indoor { own.iter_mut().for_each(|point| point.occlusion_pct = 0.0); }
        // Efeito desligado de fábrica liga neutro, só para seguir os atos.
        if chain.occlusion_enabled == Some(false) && own.iter().any(|point| point.occlusion_pct != 0.0) {
            chain.occlusion_enabled = Some(true);
            chain.window_occlusion_pct = Some(0.0);
        }
        if chain.stereo_enabled == Some(false) {
            chain.stereo_enabled = Some(true);
            chain.stereo_width = None;
        }
        chain.scene_automation = Some(own);
    }
    changed
}

/// Mapa de camadas montado no próprio motor a partir dos atos da narrativa, para quando a IA
/// não planejou um: cada som citado vira uma camada com entrada, saída, lado, distância e
/// volume tirados do texto. `None` quando o texto não tem atos ou cita menos de dois sons.
pub(super) fn map_from_acts(description: &str, duration: f64, excluded: &[String]) -> Option<serde_json::Value> {
    struct Voice { concept: usize, near: usize, som: String, acts: Vec<(usize, f64)>, pan: Option<f64> }
    let acts = read_acts(description);
    // Quando a frase não diz a força da chuva, vale a do título (a primeira linha).
    let headline = util::normalize_text(description.lines().next().unwrap_or(""));
    let strength = CONCEPTS.iter().filter(|(words, _, _)| matches!(words[0], "forte" | "fraca"))
        .find(|(words, _, _)| matches_keywords(&headline, words)).map(|(words, _, _)| words[0]);
    // A duração pode ter mudado depois da análise: os atos acompanham.
    let scale = duration / acts.last()?.end;
    let mut voices: Vec<Voice> = Vec::new();
    for (index, act) in acts.iter().enumerate() {
        for (near, text) in [(true, &act.near), (false, &act.far)] {
            for sentence in text.split(['.', ';']) {
                for clause in sentence.split(',') {
                    let (wanted, _) = split_negations(clause);
                    for (concept, (words, _, subject)) in CONCEPTS.iter().enumerate() {
                        if !*subject || PLACES.contains(&words[0]) || !matches_keywords(&wanted, words)
                            || excluded.iter().any(|item| item == words[0] || item == "agua" && words[0] == "riacho" || item == "grilos" && words[0] == "grilo") {
                            continue;
                        }
                        let side = match (wanted.contains("a esquerda"), wanted.contains("a direita")) {
                            (true, false) => Some(-0.35), (false, true) => Some(0.35), _ => None,
                        };
                        let position = voices.iter().position(|voice| voice.concept == concept).unwrap_or_else(|| {
                            voices.push(Voice { concept, near: 0, som: clause.trim().to_owned(), acts: Vec::new(), pan: None });
                            voices.len() - 1
                        });
                        let voice = &mut voices[position];
                        voice.near += usize::from(near);
                        voice.pan = voice.pan.or(side);
                        match voice.acts.last_mut() {
                            Some((last, lean)) if *last == index => if *lean == 0.0 { *lean = lean_of(sentence) },
                            _ => voice.acts.push((index, lean_of(sentence))),
                        }
                    }
                }
            }
        }
    }
    // Primeiro o que ocupa mais tempo da noite; no empate, o que está mais perto.
    let covered = |voice: &Voice| voice.acts.iter().map(|(index, _)| acts[*index].end - acts[*index].start).sum::<f64>();
    voices.sort_by(|a, b| (covered(b), b.near).partial_cmp(&(covered(a), a.near)).unwrap_or(std::cmp::Ordering::Equal));
    let (events, mut beds): (Vec<Voice>, Vec<Voice>) = voices.into_iter().partition(|voice| ISOLATED.contains(&CONCEPTS[voice.concept].0[0]));
    // Uma frase que cita dois assuntos vira uma camada só, para sobrar lugar para outro som.
    let mut phrases = HashSet::new();
    beds.retain(|voice| phrases.insert(voice.som.clone()));
    beds.truncate(LOCAL_BEDS);
    if beds.len() < 2 {
        return None;
    }
    let at = |seconds: f64| util::fmt_hms((seconds * scale).min(duration).floor());
    let layers: Vec<serde_json::Value> = beds.iter().map(|voice| (voice, false)).chain(events.iter().map(|voice| (voice, true))).enumerate()
        .map(|(rank, (voice, event))| {
            let near = voice.near * 2 >= voice.acts.len();
            let volume = if event { -14.0 } else { (if near { -11.0 } else { -14.0 }) - rank as f64 };
            let (first, last) = (voice.acts[0].0, voice.acts[voice.acts.len() - 1].0);
            // Num ato em que a narrativa não cita o som, ele recua sem sumir.
            let automation: Vec<_> = (first..=last).map(|index| {
                let lean = voice.acts.iter().find(|(act, _)| *act == index).map_or(-4.0, |(_, lean)| *lean);
                let length = (acts[index].end - acts[index].start) * scale;
                serde_json::json!({ "tempo": at(acts[index].start + (acts[index].end - acts[index].start) * 0.5),
                    "volume_db": volume + lean, "fade_min": (length / 60.0 * 0.4).min(30.0) })
            }).collect();
            let said = util::normalize_text(&voice.som);
            let rain = match strength {
                Some(word) if !event && !CONCEPTS.iter().any(|(words, _, _)| matches!(words[0], "forte" | "fraca") && matches_keywords(&said, words)) => format!(" (chuva {word})"),
                _ if !event && !matches_keywords(&said, RAINY_ASKED) => " (chuva)".to_owned(),
                _ => String::new(),
            };
            let spread = [0.0, 0.18, -0.18, 0.28, -0.28];
            serde_json::json!({
                "id": format!("local_{rank}"), "tipo": if event { "evento" } else { "cama" },
                "som": format!("{}{rain}", voice.som),
                "inicio": at(acts[first].start), "fim": at(acts[last].end), "volume_db": volume,
                "pan": voice.pan.unwrap_or(spread[rank % spread.len()]), "distancia": if near { "perto" } else { "longe" },
                "automacao": automation, "frequencia_eventos": event.then_some("1 a 3 por hora"),
            })
        }).collect();
    Some(serde_json::json!({ "base_db": -6.0, "camadas": layers }))
}

fn segment(id: String, clip: &catalog::CatalogEntry, source: [f64; 2], timeline: [f64; 2], mode: edl::RemixMode,
    seed: u64, points: Vec<edl::AutomationPoint>, transition_ms: Option<u32>) -> edl::Segment {
    let crossfade_ms = if mode == edl::RemixMode::OneShotEvent { 400 } else { 4000 };
    edl::Segment {
        edit: None, home_window_sec: None, stereo_width: None,
        segment_id: id, source_clip_id: clip.clip_id.clone(), source_start_sec: source[0], source_end_sec: source[1],
        timeline_start_sec: timeline[0], timeline_end_sec: timeline[1], remix_mode: mode, playback_trim: None,
        sub_slice_range_sec: None, crossfade_ms,
        transition_in_crossfade_ms: transition_ms, crossfade_curve: Some(edl::CrossfadeCurve::EqualPower),
        zero_crossing_snap_ms: Some(12), segment_seed: Some(seed), slack_variation_pct: None,
        micro_pitch_cents_range: None, micro_gain_db_range: None, perlin_intensity_mod: None,
        automation_points: Some(points),
    }
}

/// Nome de faixa que cabe na timeline, sem cortar palavra no meio.
fn short_name(som: &str) -> String {
    if som.chars().count() <= 38 { return som.to_owned(); }
    let cut: String = som.chars().take(37).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}

/// Monta a faixa de uma camada. Camadas contínuas trocam de trecho da gravação a cada
/// ~30 min; eventos caem em horários irregulares só dentro da janela pedida.
pub(super) fn track(
    index: usize,
    layer: &Layer,
    reference_lufs: Option<f64>,
    level_offset_db: f64,
    analyses: &HashMap<String, crate::analysis::ClipDetailedAnalysis>,
    rng: &mut ChaCha8Rng,
) -> Option<edl::Track> {
    let clip = &layer.clip;
    let thunder = layer.event
        && matches_keywords(&clip_words(clip), &["thunder", "thunderstorm", "trovao", "trovoada", "trovoadas"]);
    let segments: Vec<edl::Segment> = if layer.event {
        let hours = (layer.end - layer.start) / 3600.0;
        let rate = if layer.per_hour.1 > layer.per_hour.0 { rng.gen_range(layer.per_hour.0..=layer.per_hour.1) } else { layer.per_hour.0 };
        // Um trovão precisa da cauda inteira e do ataque; os outros eventos são curtos.
        let length = clip.duration_sec.min(if thunder { 34.0 } else { 12.0 }).min(layer.end - layer.start);
        if length < 0.3 {
            return None;
        }
        let room = ((layer.end - layer.start) / (length + 1.0)).floor() as usize;
        let count = if layer.at.is_empty() { (rate * hours).round() as usize } else { layer.at.len() }.clamp(1, 240).min(room.max(1));
        // Horários irregulares: um sorteio por fatia, sem sobreposição.
        let slot = (layer.end - layer.start) / count as f64;
        let mut last_end = 0.0;
        (0..count).filter_map(|n| {
            let free = (slot - length).max(0.0);
            let at = match layer.at.get(n) {
                Some(at) => at.min(layer.end - length),
                None => layer.start + slot * n as f64 + rng.gen_range(0.0..=free.max(0.001)).min(free),
            };
            if at < last_end { return None; }
            last_end = at + length;
            if at + length > layer.end + 0.001 { return None; }
            let offset = if clip.duration_sec > length && !thunder { rng.gen_range(0.0..(clip.duration_sec - length)) } else { 0.0 };
            let jitter = rng.gen_range(-3.0..=1.5);
            let mut points = vec![
                edl::AutomationPoint { time_sec: at, gain_db: layer.gain_at(at) + jitter, linear: None },
                edl::AutomationPoint { time_sec: at + length, gain_db: layer.gain_at(at + length) + jitter, linear: None },
            ];
            // Gravação cortada antes do fim: a cauda some aos poucos em vez de parar.
            if thunder && clip.duration_sec > length + 0.1 {
                points[1].gain_db -= 36.0;
                points.insert(1, edl::AutomationPoint { time_sec: at + length * 0.75, gain_db: points[0].gain_db, linear: None });
            }
            Some(segment(format!("seg_narr_{index}_{n}"), clip, [offset, offset + length], [at, at + length],
                edl::RemixMode::OneShotEvent, rng.gen(), points, None))
        }).collect()
    } else {
        let periods=&layer.direction.trechos;
        let chunks = if periods.is_empty(){(((layer.end - layer.start) / 1800.0).ceil() as usize).clamp(1, 8).max(if layer.pinned { 1 + layer.partners.len() } else { 1 })}else{periods.len()};
        let step = (layer.end - layer.start) / chunks as f64;
        // Energia de cada bloco pela curva que a narrativa desenhou para a camada; o brilho
        // vem da distância pedida (perto = trechos mais brilhantes, longe = mais abafados).
        let levels: Vec<f64> = (0..chunks).map(|n| layer.gain_at(layer.start + step * (n as f64 + 0.5))).collect();
        let energies = super::act_energies(&levels);
        let bright = Some((1.0 - layer.distance).clamp(0.0, 1.0));
        let voices: Vec<&catalog::CatalogEntry> = std::iter::once(clip).chain(if periods.is_empty() { layer.partners.as_slice() } else { &[] }).collect();
        let mut taken: Vec<Vec<_>> = vec![periods.iter().filter_map(|p|source_pair(&p.origem)).collect(); voices.len()];
        (0..chunks).map(|n| {
            let spec=periods.get(n);
            let (from,to)=spec.and_then(|p|Some((clock(&p.de)?,clock(&p.ate)?))).unwrap_or((layer.start+step*n as f64,layer.start+step*(n+1) as f64));
            let target = super::ActTarget { energy: energies[n], bright };
            let voice = n * voices.len() / chunks;
            let main = clip;
            let clip = voices[voice];
            let (source, mode, pieces, home) =
                continuous_source(clip, analyses.get(&clip.clip_id), n, chunks, target, &mut taken[voice], rng);
            let mut piece = segment(format!("seg_narr_{index}_{n}"), clip, source, [from, to], mode,
                rng.gen(), layer.curve(from, to), Some(if n == 0 { 4000 } else { 300_000 }));
            piece.sub_slice_range_sec = pieces;
            // A parceira entra no volume da principal.
            let level = |clip: &catalog::CatalogEntry| Some(clip.integrated_lufs).filter(|lufs| lufs.is_finite() && (-70.0..0.0).contains(lufs));
            if let (true, Some(main), Some(own)) = (voice > 0, level(main), level(clip)) {
                for point in piece.automation_points.iter_mut().flatten() {
                    point.gain_db = (point.gain_db + (main - own).clamp(-12.0, 12.0)).clamp(-48.0, 12.0);
                }
            }
            if let Some(range)=spec.and_then(|p|source_pair(&p.origem)).filter(|r|r[1]<=clip.duration_sec){
                piece.source_start_sec=0.;
                piece.source_end_sec=clip.duration_sec;
                piece.remix_mode=edl::RemixMode::TextureWeave;
                piece.home_window_sec=Some(range);
            }else{piece.home_window_sec=home;}
            piece.stereo_width = home.map(|_| target.stereo_width());
            piece
        }).collect()
    };
    if segments.is_empty() {
        return None;
    }
    let loudness = reference_lufs
        .filter(|_| clip.integrated_lufs.is_finite() && clip.integrated_lufs > -70.0 && clip.integrated_lufs < 0.0)
        .map(|reference| (reference - clip.integrated_lufs).clamp(-12.0, 12.0))
        .unwrap_or(0.0);
    let name = short_name(&layer.som);
    Some(edl::Track {
        id: format!("trk_narr_{index}"),
        name: format!("Cena · {name}"),
        role: if layer.event { edl::TrackRole::EventDrama } else { edl::TrackRole::SecondaryTexture },
        color_token: Some(if layer.event { edl::ColorToken::ThunderAmber } else { edl::ColorToken::NatureSage }),
        gain_db: (layer.volume_db + level_offset_db + loudness).clamp(-48.0, 6.0),
        pan: layer.pan,
        mute: None,
        solo: None, meander: None, gain_automation: None,
        dsp_chain: Some(edl::DspChain {
            spatial_enabled: Some(true),
            distance_automation: Some(vec![edl::DistancePoint { time_sec: layer.start, distance: layer.distance }]),
            thunder_distance_tone: thunder.then_some(true),
            ..Default::default()
        }),
        segments,
    })
}

/// Conferência de uma camada da narrativa contra a timeline final.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NarrativeCheckItem {
    pub som: String,
    /// "ok", "aproximada" (no lugar, mas a gravação não cita tudo o que a descrição
    /// pede), "parcial" (entrou, mas fora do pedido em tempo ou pan) ou "ausente".
    pub status: String,
    pub detail: String,
}

/// Quanto a timeline gerada segue o mapa de camadas da narrativa.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NarrativeCheck {
    /// Camadas no lugar e com o som pedido.
    pub layers_ok: usize,
    /// Camadas no lugar pedido (com o som pedido ou aproximado).
    #[serde(default)]
    pub layers_placed: usize,
    pub layers_total: usize,
    pub items: Vec<NarrativeCheckItem>,
    /// Sons pedidos pela narrativa sem gravação adequada no acervo.
    pub missing_in_library: Vec<String>,
}

impl NarrativeCheck {
    pub fn summary_line(&self) -> String {
        let mut line = format!("{} de {} camadas da narrativa no lugar pedido, {} com o som pedido",
            self.layers_placed, self.layers_total, self.layers_ok);
        if !self.missing_in_library.is_empty() {
            line.push_str(&format!("; faltam no acervo: {}", self.missing_in_library.join(", ")));
        }
        line
    }
}

fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

/// Confere a timeline final camada por camada: se a gravação escolhida está lá, se toca
/// só dentro da janela pedida, quantos eventos caíram e se o pan foi mantido. `base_id`
/// é a gravação da base (toca o vídeo inteiro por definição).
pub(super) fn check(narrative: &Narrative, base_id: Option<&str>, edl: &edl::Edl) -> NarrativeCheck {
    let duration = edl.total_duration_sec as f64;
    let mut items = Vec::new();
    for (index, layer) in narrative.layers.iter().enumerate() {
        let window = (layer.start, layer.end);
        let span = (layer.end - layer.start).max(1.0);
        // Cada camada tem a própria faixa (`trk_narr_{índice}`); a que virou base é
        // achada pela gravação.
        let own = format!("trk_narr_{index}");
        let is_base = Some(layer.clip.clip_id.as_str()) == base_id;
        let placed: Vec<(&edl::Track, &edl::Segment)> = edl.tracks.iter()
            .filter(|track| track.mute != Some(true) && (if is_base { track.role == edl::TrackRole::BaseAmbience } else { track.id == own }))
            .flat_map(|track| track.segments.iter().map(move |seg| (track, seg)))
            .filter(|(_, seg)| seg.source_clip_id == layer.clip.clip_id || layer.partners.iter().any(|clip| clip.clip_id == seg.source_clip_id))
            .collect();
        let when = format!("{}–{}", util::fmt_hms(layer.start), util::fmt_hms(layer.end));
        let file = &layer.clip.filename;
        let (hits, asked) = layer.subject_match;
        let (status, detail) = if placed.is_empty() {
            ("ausente", format!("{when}: {file} não entrou na timeline (faltou espaço para faixas)"))
        } else if is_base {
            if span >= duration * 0.95 {
                ("ok", format!("{when}: {file} é a base e toca o vídeo inteiro"))
            } else {
                ("parcial", format!("{when}: {file} virou a base e toca o vídeo inteiro, não só na janela pedida"))
            }
        } else if layer.event {
            let inside = placed.iter().filter(|(_, seg)| seg.timeline_start_sec >= window.0 - 0.5 && seg.timeline_end_sec <= window.1 + 0.5).count();
            let outside = placed.len() - inside;
            let hours = span / 3600.0;
            let (lo, hi) = ((layer.per_hour.0 * hours).round().max(1.0), (layer.per_hour.1 * hours).round().max(1.0));
            let asked = if lo == hi { format!("{lo:.0}") } else { format!("{lo:.0}–{hi:.0}") };
            let text = format!("{when}: {inside} evento(s) de {file} (pedidos {asked})");
            if outside > 0 {
                ("parcial", format!("{text}; {outside} fora da janela"))
            } else if (inside as f64) < (lo * 0.6).floor().max(1.0) {
                ("parcial", format!("{text}; menos que o pedido"))
            } else {
                ("ok", text)
            }
        } else {
            let covered: f64 = placed.iter().map(|(_, seg)| overlap((seg.timeline_start_sec, seg.timeline_end_sec), window)).sum::<f64>().min(span);
            let outside: f64 = placed.iter().map(|(_, seg)| (seg.timeline_end_sec - seg.timeline_start_sec) - overlap((seg.timeline_start_sec, seg.timeline_end_sec), window)).sum();
            let pct = 100.0 * covered / span;
            let text = format!("{when}: {file} cobre {pct:.0}% da janela");
            let pan = placed.iter().map(|(track, _)| track.pan).find(|pan| (pan - layer.pan).abs() > 0.15);
            if pct < 90.0 {
                ("parcial", text)
            } else if outside > 60.0 {
                ("parcial", format!("{text}; toca {} fora dela", util::fmt_hms(outside)))
            } else if let Some(pan) = pan {
                ("parcial", format!("{text}; pan {pan:+.2} em vez de {:+.2}", layer.pan))
            } else {
                ("ok", text)
            }
        };
        // A gravação precisa soar como o que foi pedido: o nome dela tem de citar ao menos
        // um dos assuntos da descrição (asfalto, calha, metal...).
        let (status, detail) = if layer.missed.is_empty() || is_base || status == "ausente" {
            (status, detail)
        } else {
            let words: Vec<String> = layer.missed.iter().map(|(label, in_library)| if *in_library {
                format!("{label} (o acervo tem; dá para trocar pelo chat)")
            } else {
                format!("{label} (não há no acervo)")
            }).collect();
            let note = format!("{detail}; a gravação cita {hits} de {asked} assuntos, falta {}", words.join(", "));
            (if status == "ok" { "aproximada" } else { status }, note)
        };
        items.push(NarrativeCheckItem { som: layer.som.clone(), status: status.into(), detail });
    }
    for gap in &narrative.gaps {
        items.push(NarrativeCheckItem { som: gap.clone(), status: "ausente".into(), detail: "sem gravação adequada no acervo".into() });
    }
    let mut missing = narrative.gaps.clone();
    for layer in &narrative.layers {
        for (label, in_library) in &layer.missed {
            if !in_library && !missing.contains(label) {
                missing.push(label.clone());
            }
        }
    }
    NarrativeCheck {
        layers_ok: items.iter().filter(|item| item.status == "ok").count(),
        layers_placed: items.iter().filter(|item| matches!(item.status.as_str(), "ok" | "aproximada")).count(),
        layers_total: items.len(),
        items,
        missing_in_library: missing,
    }
}

/// Quantas faixas da narrativa cabem, com prioridade para as camadas contínuas mais longas.
pub(super) fn select(layers: &[Layer], room: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|&a, &b| {
        (!layers[a].pinned, layers[a].event, -(layers[a].end - layers[a].start))
            .partial_cmp(&(!layers[b].pinned, layers[b].event, -(layers[b].end - layers[b].start)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order.truncate(room.min(MAX_LAYERS));
    order.sort_unstable();
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn clip(id: &str, minutes: f64) -> catalog::CatalogEntry {
        catalog::CatalogEntry {
            clip_id: id.into(), filename: format!("{id}.wav"), category: "chuva".into(), duration_sec: minutes * 60.0,
            sample_rate: 48000, channels: 2, integrated_lufs: -24.0, true_peak_dbtp: -3.0, noise_floor_dbfs: -60.0,
            spectral_centroid_hz: 1500.0, transient_density: 0.2, loop_suitability: 0.8, tags: Vec::new(), clean_zones: None,
            band_sub_db: None, band_warm_db: None, band_presence_db: None, band_air_db: None, stereo_width_est: None, has_clicks: None,
        }
    }

    fn layer(event: bool, start: f64, end: f64) -> Layer {
        Layer {
            direction:Default::default(),
            som: "água escorrendo no meio-fio".into(), event, start, end, opens_video: start <= 1.0, closes_video: false, volume_db: -16.0, pan: 0.6, distance: 0.5,
            automation: vec![(5400.0, -10.0, 600.0)], per_hour: (3.0, 7.0), at: Vec::new(), clip: clip("clip_aaaaaaaaaaaaaaaa", 5.0), partners: Vec::new(), from_ai: false, subject_match: (1, 1), missed: Vec::new(), pinned: false,
        }
    }

    /// Diagnóstico num projeto real: por que a busca venceu a escolha da IA em cada camada.
    /// PLUVORA_DADOS=<pasta Dados-v1> PLUVORA_RAIZ=<raiz do acervo> PLUVORA_PROJETO=<bundle>
    #[test]
    #[ignore = "lê um projeto real"]
    fn diagnose_ai_overrides() {
        let paths = AppPaths::resolve(Some(std::env::var("PLUVORA_DADOS").unwrap().into())).unwrap();
        let roots = vec![std::env::var("PLUVORA_RAIZ").unwrap()];
        let bundle = std::path::PathBuf::from(std::env::var("PLUVORA_PROJETO").unwrap());
        let plan: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(bundle.join("designer-plan.json")).unwrap()).unwrap();
        let raw: RawMap = serde_json::from_value(plan["layer_map"].clone()).unwrap();
        let scene_text = util::normalize_text(&std::iter::once(raw.posicao_ouvinte.as_str())
            .chain(raw.camadas.iter().map(|layer| layer.som.as_str())).collect::<Vec<_>>().join(" "));
        let all = catalog::all_entries(&paths.catalog_db, None).unwrap();
        for layer in &raw.camadas {
            let event = is_event(&layer.tipo);
            let fits = |clip: &catalog::CatalogEntry| if event { (0.5..=EVENT_MAX_SEC).contains(&clip.duration_sec) } else { clip.duration_sec >= BED_MIN_SEC };
            let ai = layer.arquivo.as_deref().and_then(|path| catalog::find_by_relative_path(&paths.catalog_db, &roots, path).ok());
            let mut ranked: Vec<_> = all.iter().filter(|clip| fits(clip) && strictly_fits(&layer.som, clip, false) && !super::surface_not_in_scene(clip, &scene_text))
                .filter_map(|clip| Some((concept_score(&layer.som, clip)?, clip)))
                .filter(|((subject, general, asked), _)| if *asked > 0 { *subject > 0 } else { *general > 0 }).collect();
            ranked.sort_by_key(|((subject, general, _), _)| (std::cmp::Reverse(*subject), std::cmp::Reverse(*general)));
            println!("
[{}] {}", layer.tipo, layer.som);
            if let Some(clip) = &ai {
                println!("   IA: {} ({:.0}s) score={:?} cena_ok={} dur_ok={}", clip.filename, clip.duration_sec, concept_score(&layer.som, clip),
                    !super::surface_not_in_scene(clip, &scene_text), fits(clip));
                println!("       palavras: {}", clip_words(clip));
            } else { println!("   IA: (nenhuma) {:?}", layer.arquivo); }
            for (score, clip) in ranked.iter().take(2) {
                println!("   busca: {} score={:?}
       palavras: {}", clip.filename, score, clip_words(clip));
            }
        }
    }

    #[test]
    fn acts_become_layers_when_the_ai_planned_no_map() {
        let text = "O LUGAR\nDentro do carro.\n\nA NARRATIVA\n\n00:00:00 a 01:00:00 · Gotas no vidro\n\
            Perto — A chuva fina bate no vidro lateral, à direita. As gotas ficam mais fortes.\n\
            Ao fundo — A água cai nas folhas das coníferas, sem vento.\n\n01:00:00 a 02:00:00 · Fim\n\
            Perto — O toque no vidro diminui.\nAo fundo — Um trovão distante passa.\n\nNOTAS DE MIXAGEM\nDeixe o riacho baixo.";
        // O vídeo dobrou de duração depois da análise.
        let map = map_from_acts(&format!("Chuva fraca no carro\n{text}"), 14400.0, &[]).unwrap();
        validate_direction(&map, 14400.0).unwrap();
        let layers = map["camadas"].as_array().unwrap();
        let find = |word: &str| layers.iter().find(|layer| layer["som"].as_str().unwrap().contains(word));
        let glass = find("vidro").unwrap();
        assert!(find("folhas").unwrap()["som"].as_str().unwrap().ends_with("(chuva fraca)"));
        let named = |name: &str| { let mut entry = clip("clip_aaaaaaaaaaaaaaaa", 60.0); entry.filename = name.into(); entry };
        assert!(opposite_intensity("chuva fraca no vidro", &named("rain-heavy-against-window.wav")));
        assert!(!opposite_intensity("chuva fraca no vidro", &named("rain-against-window.wav")));
        let on = |title: &str| rain_surface(title, "").unwrap();
        assert!(wrong_surface(on("Chuva no telhado de metal da cabana"), &named("rain-interior-window.wav")));
        assert!(!wrong_surface(on("Chuva no telhado de metal da cabana"), &named("rain-metal-roof.wav")));
        let mut tent = named("011430904-rain-tent-canvas.wav");
        tent.category = "telhado".into();
        assert!(wrong_surface(on("Chuva no telhado"), &tent));
        tent.filename = "rain-heavy-loop.wav".into();
        assert!(!wrong_surface(on("Chuva no telhado"), &tent) && wrong_surface(on("Chuva na janela"), &tent));
        assert!(!wrong_surface(on("Chuva no vidro do carro"), &named("rain-interior-window.wav")));
        assert!(entry_matches_exclusion(&named("313113984-gentle-rain-and-distant-thunde.wav"), &["trovao".to_owned()]));
        assert!(wrong_surface(on("Chuva no asfalto"), &named("258347300-rain-under-roof-city-06-loop.wav")));
        assert!(!names_rain(&named("086191426-02-early-morning-rainforest-am.wav")) && names_rain(&named("007904521-raininterior.wav")));
        assert!(wrong_surface(on("Chuva na janela"), &named("007904521-raininterior-carpouringwindshi.wav")));
        assert!(rain_surface("Chuva forte na caverna", "").is_none());
        assert_eq!((glass["inicio"].as_str(), glass["fim"].as_str(), glass["distancia"].as_str()), (Some("00:00:00"), Some("04:00:00"), Some("perto")));
        assert!(glass["automacao"][1]["volume_db"].as_f64() < glass["volume_db"].as_f64());
        assert_eq!((find("folhas").unwrap()["fim"].as_str(), find("folhas").unwrap()["distancia"].as_str()), (Some("02:00:00"), Some("longe")));
        assert_eq!(find("trovão").unwrap()["tipo"], "evento");
        assert!(find("riacho").is_none() && find("vento").is_none() && find("carro").is_none());
        let quiet = map_from_acts(text, 14400.0, &["trovao".to_owned()]).unwrap();
        assert!(quiet["camadas"].as_array().unwrap().iter().all(|layer| layer["tipo"] == "cama"));
        assert!(map_from_acts("Chuva forte na janela.", 14400.0, &[]).is_none());
    }

    #[test]
    fn acts_move_the_window_the_stereo_and_the_distance() {
        let project = |tracks: serde_json::Value| -> edl::Edl { serde_json::from_value(serde_json::json!({
            "schema_version": "4.0.0", "project_id": "p", "uniqueness_seed": 1, "total_duration_sec": 14400, "sample_rate": 48000,
            "target_lufs": -19.0, "true_peak_max_dbtp": -1.0, "chapter_markers": [], "tracks": tracks
        })).unwrap() };
        let tracks = serde_json::json!([
            { "id": "trk_rain_base", "name": "Chuva", "role": "base_ambience", "gain_db": 0.0, "pan": 0.0, "segments": [],
              "dsp_chain": { "occlusion_enabled": false, "window_occlusion_pct": 40.0, "stereo_enabled": false } },
            { "id": "trk_narr_1", "name": "Cena · Lareira estala", "role": "secondary_texture", "gain_db": 0.0, "pan": 0.0, "segments": [] },
            { "id": "trk_thunder", "name": "Trovões", "role": "event_drama", "gain_db": 0.0, "pan": 0.0, "segments": [] }
        ]);
        let text = "Chuva na floresta\n00:00:00 a 00:30:00 · Trilha\nPerto — A chuva cai nas folhas, sem abrigo.\n\
            00:30:00 a 01:00:00 · Entrando na cabana\nPerto — A porta fecha.\n\
            01:00:00 a 01:30:00 · Clímax\nPerto — A chuva domina o campo aberto.\n\
            01:30:00 a 02:00:00 · Fim\nPerto — A chuva se dissipa.";
        let mut edl = project(tracks.clone());
        assert_eq!(apply_scene(&mut edl, text, &[]), 3);
        let rain = edl.tracks[0].dsp_chain.as_ref().unwrap();
        // O vídeo tem o dobro da duração escrita: os tempos acompanham.
        let points = rain.scene_automation.as_ref().unwrap();
        let ends: Vec<_> = points.iter().skip(1).step_by(2).map(|p| (p.time_sec, p.occlusion_pct, p.width, p.distance)).collect();
        assert_eq!(ends, [(3600.0, 0.0, 1.0, 0.15), (7200.0, 22.0, 0.9, 0.15), (10800.0, 0.0, 1.12, 0.0), (14400.0, 0.0, 1.0, 0.4)]);
        assert_eq!((points[2].time_sec, points[6].distance), (4200.0, 0.15));
        // No som: o clímax chega mais perto (mais agudo e mais forte) que o ato de abertura.
        let mut out: Vec<[f64; 2]> = (0..48_000).map(|i| [if i % 7 < 3 { 0.1 } else { -0.1 }; 2]).collect();
        let mut early = out.clone();
        let loud = |buf: &[[f64; 2]]| buf[24_000..].iter().map(|s| s[0] * s[0]).sum::<f64>();
        let near = edl::DspChain { distance_automation: rain.distance_automation.clone(), scene_automation: rain.scene_automation.clone(), ..Default::default() };
        crate::dsp::TrackProcessor::from_chain(48000.0, Some(&near)).process_buffer_at(&mut early, 48000.0, 1800.0);
        crate::dsp::TrackProcessor::from_chain(48000.0, Some(&near)).process_buffer_at(&mut out, 48000.0, 10000.0);
        assert!(loud(&out) > 1.05 * loud(&early), "{} {}", loud(&out), loud(&early));
        assert_eq!((rain.occlusion_enabled, rain.window_occlusion_pct, rain.stereo_enabled), (Some(true), Some(0.0), Some(true)));
        let fire = edl.tracks[1].dsp_chain.as_ref().unwrap().scene_automation.as_ref().unwrap();
        assert!(fire.iter().all(|p| p.occlusion_pct == 0.0) && fire[2].width == 0.9);
        assert!(edl.tracks[2].dsp_chain.is_none());
        // Um trovão que se dissipa no meio e a abertura da barraca não mudam o lugar.
        let mut still = project(tracks.clone());
        assert_eq!(apply_scene(&mut still, "Chuva\n00:00:00 a 01:00:00 · Trovão\nPerto — O trovão se dissipa na abertura da lona.\n\
            01:00:00 a 02:00:00 · Chuva\nPerto — Não acabo com silêncio nem com clímax, a chuva segue igual.", &[]), 0);
        // "Sem som abafado" vale mais que o abrigo; tudo dentro da cabana, ou sem atos, não muda nada.
        let mut clear = project(tracks.clone());
        apply_scene(&mut clear, text, &["abafar".to_owned()]);
        assert!(clear.tracks[0].dsp_chain.as_ref().unwrap().scene_automation.as_ref().unwrap().iter().all(|p| p.occlusion_pct == 0.0));
        for same in ["Chuva\n00:00:00 a 01:00:00 · Dentro da cabana\n01:00:00 a 02:00:00 · No quarto", "Chuva na cabana"] {
            let mut edl = project(tracks.clone());
            assert_eq!(apply_scene(&mut edl, same, &[]), 0);
            assert!(edl.tracks[0].dsp_chain.as_ref().unwrap().scene_automation.is_none());
        }
    }

    #[test]
    fn rain_lands_where_the_text_says() {
        let on = |title: &str, description: &str| rain_surface(title, description).map(|surface| surface.id);
        // Projeto real de 23/12: o ouvinte está à janela e a chuva cai no telhado.
        assert_eq!(on("Relaxe à janela com chuva forte no telhado de metal numa manhã nublada na mata tropical", ""), Some("telhado"));
        assert_eq!(on("Relájate junto a la ventana con lluvia fuerte sobre el techo de metal", ""), Some("telhado"));
        assert_eq!(on("Durma com chuva na janela da cabana de telhado metálico", ""), Some("janela"));
        assert_eq!(on("Descanse com chuva forte no vidro do carro à noite", ""), Some("carro"));
        assert_eq!(on("Durma com chuva constante no vidro lateral de um carro", ""), Some("carro"));
        assert_eq!(on("Chuva pesada nas folhas largas da árvore", "Ao longe, uma janela."), Some("folhas"));
        assert_eq!(on("Rain on a tent all night", ""), Some("barraca"));
        assert_eq!(on("Tin roof rain sounds", ""), Some("telhado"));
        assert_eq!(on("Chuva na floresta vista da janela", ""), Some("janela"));
        assert_eq!(on("Chuva no asfalto", ""), Some("asfalto"));
        assert_eq!(on("Chuva no telhado, sem janela", ""), Some("telhado"));
        // A narrativa cita o telhado, mas o título manda.
        assert_eq!(on("Chuva na janela do quarto", "O LUGAR\nQuarto.\n\nPerto — A chuva bate no telhado."), Some("janela"));
        assert_eq!(on("Vídeo 12", "Descanse com chuva na lona da barraca\nO LUGAR\nJunto à janela."), Some("barraca"));
        // A escolha feita ao criar vence tudo.
        assert_eq!(on("Chuva na janela", "Superfície da chuva: folhas\n\nO LUGAR\nQuarto."), Some("folhas"));
        assert_eq!(on("Uma noite tranquila", ""), None);
    }

    #[test]
    fn glued_names_are_split_and_foreign_partners_rejected() {
        assert_eq!(spaced_name("007904521-raininterior-carpouringwindshi.wav"), "007904521 rain interior car pouring windshi wav");
        assert_eq!(spaced_name("rain-on-cardboard-box.wav"), "rain on cardboard box wav");
        let named = |name: &str| { let mut entry = clip("clip_aaaaaaaaaaaaaaaa", 60.0); entry.filename = name.into(); entry };
        let window = named("088887769-rain-windows-interior-5.wav");
        assert!(!shares_subjects(&window, &named("007904521-raininterior-carpouringwindshi.wav")));
        assert!(!shares_subjects(&window, &named("309484986-rain-dripping-window-sill-seag.wav")));
        assert!(shares_subjects(&window, &named("114914636-rain-window-open-06-loopable.wav")));
        assert!(shares_subjects(&window, &named("255464451-rainint-231111-0335-1-2-3-heav.wav")), "{}", spaced_name("255464451-rainint-231111-0335-1-2-3-heav.wav"));
        assert!(!strictly_fits("chiado de chaleira sobre fogão a lenha", &named("007904510-raininterior-carpouringroof-pe.wav"), false));
        assert!(strictly_fits("pingos graves caindo em poça", &named("165933768-rain-drops-mud-wet-puddle-01.wav"), false));
        // Gotas na chapa: a gravação de dentro do carro serve só à cena de carro, e sem trânsito.
        let drops = "Pequenos grupos de gotas se adensam na chapa";
        let inside = named("316591656-rain-car-interior-raindrops.wav");
        assert!(strictly_fits(drops, &inside, true) && !strictly_fits(drops, &inside, false));
        assert!(concept_score(drops, &inside).is_some_and(|(subject, ..)| subject > 0));
        assert!(!strictly_fits(drops, &named("rain-drops-car-traffic.wav"), true));
        assert!(!strictly_fits("estalo de madeira", &inside, true));
    }

    #[test]
    fn long_local_layers_share_the_night_between_recordings() {
        let mut long = layer(false, 0.0, 36000.0);
        long.partners = vec![clip("clip_bbbbbbbbbbbbbbbb", 5.0), clip("clip_cccccccccccccccc", 5.0)];
        long.partners[0].integrated_lufs = -30.0;
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let track = track(0, &long, None, 0.0, &HashMap::new(), &mut rng).unwrap();
        let mut order: Vec<_> = track.segments.iter().map(|seg| seg.source_clip_id.as_str()).collect();
        order.dedup();
        assert_eq!(order, ["clip_aaaaaaaaaaaaaaaa", "clip_bbbbbbbbbbbbbbbb", "clip_cccccccccccccccc"]);
        let gain = |id: &str| track.segments.iter().rev().find(|seg| seg.source_clip_id == id).unwrap().automation_points.as_ref().unwrap()[0].gain_db;
        assert!(gain("clip_bbbbbbbbbbbbbbbb") > gain("clip_cccccccccccccccc") + 5.0, "a parceira mais baixa sobe até a principal");
    }

    #[test]
    fn check_reports_window_events_and_gaps() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let bed = layer(false, 3600.0, 7200.0);
        let mut event = layer(true, 0.0, 3600.0);
        event.clip = clip("clip_bbbbbbbbbbbbbbbb", 0.2);
        let mut lost = layer(false, 0.0, 1800.0);
        lost.clip = clip("clip_cccccccccccccccc", 5.0);
        let narrative = Narrative { layers: vec![bed.clone(), event.clone(), lost], gaps: vec!["caixa de correio".into()], base_db: None, priority_notes: Vec::new() };
        let mut tracks = vec![track(0, &bed, None, 0.0, &HashMap::new(), &mut rng).unwrap(), track(1, &event, None, 0.0, &HashMap::new(), &mut rng).unwrap()];
        tracks[0].pan = 0.6;
        let edl: edl::Edl = serde_json::from_value(serde_json::json!({
            "schema_version": "1", "project_id": "p", "uniqueness_seed": 1, "total_duration_sec": 7200, "target_lufs": -18.0,
            "true_peak_max_dbtp": -1.0, "sample_rate": 48000, "tracks": [], "chapter_markers": [] })).unwrap_or_else(|e| panic!("{e}"));
        let mut edl = edl;
        edl.tracks = tracks;
        let result = check(&narrative, None, &edl);
        let status: Vec<_> = result.items.iter().map(|item| item.status.as_str()).collect();
        assert_eq!(status, ["ok", "ok", "ausente", "ausente"], "{:#?}", result.items);
        assert_eq!((result.layers_ok, result.layers_total), (2, 4));
        assert_eq!(result.missing_in_library, ["caixa de correio"]);
        // Gravação que não cita um assunto pedido: no lugar, mas aproximada.
        let mut approx = narrative;
        approx.layers[0].missed = vec![("sarjeta".into(), false)];
        let result = check(&approx, None, &edl);
        assert_eq!(result.items[0].status, "aproximada");
        assert_eq!((result.layers_ok, result.layers_placed), (1, 2));
        assert_eq!(result.missing_in_library, ["caixa de correio", "sarjeta"]);
        let narrative = approx;
        // Uma cama que vaza para fora da janela deixa de estar "ok".
        edl.tracks[0].segments.last_mut().unwrap().timeline_end_sec = 7200.0 + 600.0;
        let mut early = edl.tracks[0].segments[0].clone();
        early.timeline_start_sec = 0.0;
        early.timeline_end_sec = 1200.0;
        edl.tracks[0].segments.push(early);
        assert_eq!(check(&narrative, None, &edl).items[0].status, "parcial");
    }

    #[test]
    fn copies_of_a_recording_share_one_sound_key() {
        let mut a = clip("clip_aaaaaaaaaaaaaaaa", 1.0);
        a.filename = "(USADO) 094619464-39-minutes-gentle-rain-tin-roo.wav".into();
        let mut b = clip("clip_bbbbbbbbbbbbbbbb", 1.0);
        b.filename = "094619464-39-minutes-gentle-rain-tin-roo.wav".into();
        assert_eq!(sound_key(&a), sound_key(&b));
    }

    #[test]
    fn director_interval_is_not_an_hourly_count() {
        assert_eq!(events_per_hour(Some("1 trovão a cada 10 minutos")), (6.0, 6.0));
        assert_eq!(events_per_hour(Some("a cada 15 a 30 minutos")), (2.0, 4.0));
        assert_eq!(events_per_hour(Some("2 a 3 a cada 30 min")), (4.0, 6.0));
        assert_eq!(events_per_hour(Some("1 a cada 2 horas")), (0.5, 0.5));
        assert_eq!(events_per_hour(Some("2 por hora, intervalo mínimo 15 minutos")), (2.0, 2.0));
    }

    #[test]
    fn director_sirens_require_an_explicit_request() {
        let mut city = clip("clip_aaaaaaaaaaaaaaaa", 4.0);
        city.filename = "dystopian-city-siren-and-heavy-rain.wav".into();
        assert!(brings_foreign_element("chuva intensa no telhado da cabana", &city));
        assert!(brings_foreign_element("chuva na rua, sem sirenes", &city));
        assert!(!brings_foreign_element("chuva na rua, sem trovões mas com sirene", &city));
        assert!(strictly_fits("chuva na rua com sirenes", &city, false));
        assert!(!strictly_fits("chuva na rua", &city, false));
    }

    #[test]
    fn parses_clock_frequency_and_distance() {
        assert_eq!(clock("01:05:00"), Some(3900.0));
        assert_eq!(clock("1:05"), None);
        assert_eq!(events_per_hour(Some("3 a 7 por hora, intervalo irregular")), (3.0, 7.0));
        assert_eq!(events_per_hour(Some("1 por minuto")), (60.0, 60.0));
        assert_eq!(events_per_hour(Some("3 a 8 por hora, intervalos irregulares de 4 a 27 minutos")), (3.0, 8.0));
        assert_eq!(events_per_hour(None), (3.0, 6.0));
        // Horários exatos valem como horários, não como quantidade.
        let plan = |text| event_plan(Some(text), 0.0, 7200.0);
        assert_eq!(plan("Duas ocorrências espaçadas em 00:34:00 e 01:46:00."), (vec![2040.0, 6360.0], (1.0, 1.0)));
        assert_eq!(plan("Duas em 00:34:00 e 03:00:00"), (vec![], (1.0, 1.0)));
        assert_eq!(plan("Uma vez nesta janela."), (vec![], (0.5, 0.5)));
        assert_eq!(plan("3 por hora entre 00:10:00 e 01:00:00"), (vec![], (3.0, 3.0)));
        assert_eq!(plan("3 a 7 por hora, intervalo irregular"), (vec![], (3.0, 7.0)));
        let mut timed = layer(true, 0.0, 7200.0);
        timed.at = vec![2040.0, 6360.0];
        let starts: Vec<f64> = track(0, &timed, None, 0.0, &HashMap::new(), &mut ChaCha8Rng::seed_from_u64(1)).unwrap()
            .segments.iter().map(|s| s.timeline_start_sec).collect();
        assert_eq!(starts, [2040.0, 6360.0]);
        assert_eq!(distance_of("perto"), 0.2);
        assert_eq!(distance_of("longe"), 0.8);
    }

    #[test]
    fn continuous_layer_keeps_its_window_pan_and_automation() {
        let mut rng = ChaCha8Rng::seed_from_u64(7);
        let l = layer(false, 3900.0, 9600.0);
        let t = track(0, &l, Some(-20.0), 0.0, &HashMap::new(), &mut rng).unwrap();
        assert_eq!(t.segments.first().unwrap().timeline_start_sec, 3900.0);
        assert_eq!(t.segments.last().unwrap().timeline_end_sec, 9600.0);
        assert_eq!(t.pan, 0.6);
        assert_eq!(t.gain_db, -16.0 + 4.0);
        // Entra em fade, chega ao volume pedido às 01:30 e sai em fade.
        assert!(l.gain_at(3900.0) < -30.0);
        assert!((l.gain_at(5400.0) - 6.0).abs() < 1e-9);
        assert!((l.gain_at(4800.0) - 0.0).abs() < 1e-9);
        assert!(l.gain_at(9600.0) <= -29.9);
    }

    #[test]
    fn layer_that_opens_the_video_starts_at_full_level() {
        let l = layer(false, 0.0, 7200.0);
        assert!((l.gain_at(0.0) - 0.0).abs() < 1e-9);
        assert!(l.gain_at(7200.0) <= -29.9);
    }

    #[test]
    fn events_stay_inside_their_window_without_overlap() {
        let mut rng = ChaCha8Rng::seed_from_u64(3);
        let l = layer(true, 15300.0, 22500.0);
        let t = track(1, &l, None, 0.0, &HashMap::new(), &mut rng).unwrap();
        assert!((6..=14).contains(&t.segments.len()), "{}", t.segments.len());
        assert!(t.segments.iter().all(|s| s.timeline_start_sec >= 15300.0 && s.timeline_end_sec <= 22500.0));
        assert!(t.segments.windows(2).all(|w| w[0].timeline_end_sec <= w[1].timeline_start_sec));
    }

    #[test]
    fn concept_match_needs_the_subject_of_the_layer() {
        let mut gutter = clip("clip_bbbbbbbbbbbbbbbb", 3.0);
        gutter.filename = "rain-gutter-downspout-flowing.wav".into();
        let mut window = clip("clip_cccccccccccccccc", 3.0);
        window.filename = "rain-on-window-glass-01.mp3".into();
        let wanted = "enxurrada rasa correndo em sarjeta junto ao meio-fio";
        assert!(concept_score(wanted, &gutter).unwrap().0 > 0);
        assert_eq!(concept_score(wanted, &window).unwrap().0, 0);
        assert_eq!(concept_score("chuva forte constante", &window), Some((0, 1, 0)));
        let mut stream = clip("clip_dddddddddddddddd", 3.0);
        stream.filename = "gentle-water-stream-flow.wav".into();
        assert_eq!(concept_score("escorrer contínuo e baixo, sem borbulhar como riacho", &stream), None);
        assert_eq!(split_negations("chuva em placas de concreto, impacto mais seco que o do asfalto").0.trim(), "chuva em placas de concreto impacto mais seco");
        assert!(concept_score("riacho correndo entre pedras", &stream).unwrap().0 > 0);
    }

    #[test]
    fn selection_prefers_long_beds_and_respects_room() {
        let layers = vec![layer(true, 0.0, 3600.0), layer(false, 0.0, 1800.0), layer(false, 0.0, 36000.0)];
        assert_eq!(select(&layers, 2), vec![1, 2]);
    }
}

pub(super) fn validate_sources(n:&Narrative)->anyhow::Result<()>{
    for l in &n.layers{
        for p in &l.direction.trechos{
            anyhow::ensure!(!l.event,"Trechos contínuos não se aplicam a eventos isolados.");
            if let Some([_,b])=source_pair(&p.origem){anyhow::ensure!(b<=l.clip.duration_sec,"Trecho fora da gravação em {}",l.som);}
        }
    }
    Ok(())
}

#[test]
fn custom_windows_and_layer_limit(){
    let mut layer=serde_json::json!({"inicio":"00:00:00","fim":"10:00:00","trechos":[{"de":"00:00:00","ate":"10:00:00","origem":["0:00","0:20"]}]});
    let valid=|n,l:&serde_json::Value|validate_direction(&serde_json::json!({"camadas":vec![l;n]}),36000.).is_ok();
    assert!(valid(6,&layer));
    assert!(valid(7,&layer));
    layer["trechos"][0]["origem"][1]=serde_json::json!("0:19");
    assert!(!valid(1,&layer));
}
