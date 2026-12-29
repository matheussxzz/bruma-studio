use super::*;

// O tempo da camada é independente dos tempos de automação e de transição.
pub(super) struct Request {
    pub start: f64,
    pub end: f64,
    peak: f64,
    tail: bool,
}

pub(super) fn parse(norm: &str, total: f64) -> Result<Request> {
    let tokens = parse_time_tokens_sec(norm);
    let mut start = 0.;
    let mut end = total;
    let mut fade = 0.;
    let mut times = Vec::new();
    for (pos, sec) in tokens {
        let before = norm[..pos].trim_end();
        let after = norm[pos..].split([',', '.', ';']).next().unwrap_or("");
        let transition = ["crossfade", "fade", "transicao"].iter().any(|k| {
            before.ends_with(&format!("{k} de"))
                || before.ends_with(k)
                || after.split_whitespace().take(4).any(|w| w == *k)
        });
        if transition && !before.ends_with("ate") {
            fade = sec;
        } else {
            times.push((before, sec));
        }
    }
    if let Some(&(prefix, time)) = times.first() {
        let until = [
            "ate",
            "ate as",
            "ate a",
            "ate os",
            "por",
            "durante",
            "primeiras",
            "primeiros",
        ]
        .iter()
        .any(|p| prefix == *p || prefix.ends_with(&format!(" {p}")));
        if prefix.contains("ultim") {
            start = (total - time).max(0.);
        } else if until
            || (times.len() == 1 && (prefix.contains("inicio") || prefix.contains("comeco")))
        {
            end = time;
        } else {
            start = time;
            if let Some(&(next, second)) = times.get(1) {
                end = if next.ends_with(" por") || next.ends_with(" durante") {
                    start + second
                } else {
                    second
                };
            }
        }
    }
    anyhow::ensure!(start >= 0. && end <= total && end - start >= 1.,
        "Intervalo inválido. Indique o início e o fim dentro do projeto, por exemplo, de 0h até 5h.");
    let tail = fade > 0.
        && end < total
        && norm.contains("depois")
        && ["baix", "suave", "fraca", "fraco", "desapare"]
            .iter()
            .any(|k| norm.rsplit("depois").next().unwrap_or("").contains(k));
    Ok(Request {
        start,
        peak: end,
        end: if tail { (end + fade).min(total) } else { end },
        tail,
    })
}

impl Request {
    pub fn curve(&self, norm: &str) -> Option<Vec<AutomationPoint>> {
        let weak = ["frac", "suave", "baix", "diminui", "enfraque", "leve"];
        let strong = ["fort", "cresce", "aument", "intens", "sobe"];
        let has = |s: &str, words: &[&str]| words.iter().any(|w| s.contains(w));
        let mut points = vec![];
        let mut add = |ratio: f64, gain_db| {
            points.push(AutomationPoint {
                time_sec: self.start + (self.peak - self.start) * ratio,
                gain_db, linear: None
            })
        };
        if let Some((left, right)) = norm
            .split_once("meio")
            .or_else(|| norm.split_once("metade"))
        {
            let middle = format!(
                "{} {}",
                left.split([',', '.']).next_back().unwrap_or(""),
                right
                    .split([',', '.'])
                    .next()
                    .unwrap_or("")
                    .split("depois")
                    .next()
                    .unwrap_or("")
            );
            let later = right.split_once("depois").map_or(right, |(_, s)| s);
            if has(&middle, &weak) {
                add(0., 0.);
                add(0.5, -8.);
                add(1., if has(later, &strong) { 0. } else { -8. });
            } else if has(&middle, &strong) {
                add(0., -8.);
                add(0.5, 0.);
                add(1., if has(later, &weak) { -8. } else { 0. });
            }
        } else if has(norm, &["cresce", "aumenta", "mais forte no final"]) {
            add(0., -8.);
            add(1., 0.);
        } else if has(norm, &["diminui", "enfraque", "mais fraca no final"]) {
            add(0., 0.);
            add(1., -8.);
        } else if norm.contains("variac") && !norm.contains("sem variac") {
            add(0., -2.);
            add(0.38, 0.);
            add(0.72, -3.);
            add(1., -1.);
        }
        if self.tail {
            if points.is_empty() {
                points.push(AutomationPoint {
                    time_sec: self.peak,
                    gain_db: 0., linear: None
                });
            }
            points.push(AutomationPoint {
                time_sec: self.end,
                gain_db: -12., linear: None
            });
        }
        (!points.is_empty()).then_some(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rain_envelope() {
        for text in ["chuva forte no inicio do audio ate 5 horas de audio, onde ele fica fraco no meio do audio e depois fica mais forte",
            "chuva forte constante no inicio do audio ate 5 horas, essa chuva deve começar forte, no meio ficar fraca e depois aumentar ate 5 horas, depois ficar baixa com 30 minuto de crossfade"] {
            let r = parse(text,36000.).unwrap();
            assert_eq!((r.start,r.end),(0.,if text.contains("crossfade"){19800.}else{18000.}));
            let curve = r.curve(text).unwrap();
            for (t,g) in [(0.,0.),(9000.,-8.),(18000.,0.)] {
                assert_eq!(crate::remix::evaluate_automation_db(Some(&curve),t),g);
            }
        }
    }
    #[test]
    fn intervals() {
        for (s, a, b) in [
            ("ate 5h", 0., 18000.),
            ("de 2h30 ate 4h15", 9000., 15300.),
            ("a partir das 5 horas", 18000., 36000.),
            ("por 15 minutos", 0., 900.),
            ("ultimos 30 minutos", 34200., 36000.),
        ] {
            let r = parse(s, 36000.).unwrap();
            assert_eq!((r.start, r.end), (a, b));
        }
        assert!(parse("de 3h ate 2h", 36000.).is_err());
    }
}
