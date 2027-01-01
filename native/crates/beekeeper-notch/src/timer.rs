// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! The timer's text: how the time shows, and what "20 pizza" or "18:30 call" mean. The app runs the timer.

/// Un giorno: scrivendo un orario si può arrivare fino a domani.
const MASSIMO: u32 = 86_400;

/// "25:00", e oltre l'ora "1:25:00".
pub fn orologio(s: u32) -> String {
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

/// Quello che si è scritto: fra quanto suona e a cosa serve.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Scritto {
    pub secs: u32,
    pub etichetta: String,
}

/// Quanti secondi vale un'unità di tempo.
fn unita(s: &str) -> Option<f32> {
    match s {
        "h" | "ora" | "ore" | "hour" | "hours" | "hr" | "hrs" => Some(3600.0),
        "m" | "min" | "mins" | "minuto" | "minuti" | "minute" | "minutes" => Some(60.0),
        "s" | "sec" | "secs" | "secondo" | "secondi" | "second" | "seconds" => Some(1.0),
        _ => None,
    }
}

/// "18:30", "18.30", "6pm" → secondi dalla mezzanotte.
fn orario(ora: &str, dopo: Option<&str>, detto: bool) -> Option<(u32, bool)> {
    let (n, attaccato) = match ora
        .strip_suffix("am")
        .map(|n| (n, "am"))
        .or(ora.strip_suffix("pm").map(|n| (n, "pm")))
    {
        Some((n, s)) => (n, Some(s)),
        None => (ora, None),
    };
    let meta = attaccato.or(dopo.filter(|d| matches!(*d, "am" | "pm")));
    let (h, m) = match n.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        Some(_) => return None,
        None if meta.is_some() || detto => (n.parse().ok()?, 0),
        None => return None,
    };
    let h = match meta {
        Some(_) if !(1..=12).contains(&h) => return None,
        Some("pm") => h % 12 + 12,
        Some(_) => h % 12,
        None => h,
    };
    (h < 24 && m < 60).then_some((h * 3600 + m * 60, attaccato.is_none() && meta.is_some()))
}

/// Una durata che comincia qui: "20", "20 min", "1h30", "1 ora 15 min". Dice anche quante parole ha preso.
fn durata(p: &[String]) -> Option<(f32, usize)> {
    // Numeri e lettere si staccano: "1h30m" sono quattro pezzi, tutti della prima parola
    let mut pezzi: Vec<(String, usize)> = Vec::new();
    for (i, w) in p.iter().enumerate().take(6) {
        let mut numero = None;
        for c in w.chars() {
            let n = c.is_ascii_digit() || c == '.' || c == ',';
            if numero == Some(n) {
                pezzi.last_mut()?.0.push(if c == ',' { '.' } else { c });
            } else {
                pezzi.push((c.to_string(), i));
                numero = Some(n);
            }
        }
    }
    // I pezzi della parola dopo si guardano solo se quella finita va bene per intero
    let intera = |j: usize| pezzi.get(j + 1).is_none_or(|x| x.1 != pezzi[j].1);
    let (mut tot, mut j, mut preso, mut ultima) = (0.0, 0, 0, None::<f32>);
    while let Some(n) = pezzi.get(j).and_then(|x| x.0.parse::<f32>().ok()) {
        let u = pezzi.get(j + 1).and_then(|x| unita(&x.0));
        match (u, ultima) {
            (Some(u), _) if ultima.is_none_or(|v| u < v) => {
                (tot, ultima, j) = (tot + n * u, Some(u), j + 2);
                if intera(j - 1) {
                    preso = pezzi[j - 1].1 + 1;
                }
            }
            // "1h30": senza dirlo sono minuti. Ma in "1 ora 3 torte" il 3 è delle torte
            (None, Some(3600.0)) if intera(j) && j > 0 && pezzi[j - 1].1 == pezzi[j].1 => {
                return Some((tot + n * 60.0, pezzi[j].1 + 1));
            }
            (None, None) if intera(j) => return Some((n * 60.0, 1)),
            _ => break,
        }
    }
    // Una parola a metà non vale: "3d" non è una durata
    (preso > 0 && (j >= pezzi.len() || pezzi[j].1 >= preso)).then_some((tot, preso))
}

/// "5 baje", "shaam ko 5:30 baje", "5 o'clock": the next time the clock says so, never five minutes (a bug of the
/// original). The seconds until then, and the first word that says it (the half of the day comes before the hour).
fn alle_ore(p: &[String], i: usize, adesso: u32) -> Option<(u32, usize)> {
    let dopo = p.get(i + 1)?.as_str();
    if !matches!(dopo, "baje" | "बजे" | "o'clock" | "o’clock" | "oclock") {
        return None;
    }
    let (h, m) = match p[i].split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        Some(_) => return None,
        None => (p[i].parse::<u32>().ok()?, 0),
    };
    if h > 23 || m > 59 {
        return None;
    }
    let prima = i - (i > 0 && p[i - 1] == "ko") as usize;
    // "raat", night, is before midnight from six o'clock and after it until then
    let pomeriggio = match prima.checked_sub(1).map(|j| p[j].as_str()) {
        Some("subah" | "savere" | "सुबह") => Some(false),
        Some("dopahar" | "shaam" | "sham" | "दोपहर" | "शाम") => Some(true),
        Some("raat" | "रात") => Some((6..12).contains(&h)),
        _ => None,
    };
    let ore = match pomeriggio {
        Some(pm) if h <= 12 => [h % 12 + 12 * pm as u32; 2],
        None if (1..=12).contains(&h) => [h % 12, h % 12 + 12],
        _ => [h; 2],
    };
    // Already past: that of tomorrow
    let fra = ore.map(
        |o| match (o * 3600 + m * 60 + 86_400 - adesso % 86_400) % 86_400 {
            0 => 86_400,
            s => s,
        },
    );
    let da = if pomeriggio.is_some() { prima - 1 } else { i };
    Some((fra[0].min(fra[1]), da))
}

/// Legge "20 pizza", "1h30 forno", "pizza 20", "18:30 riunione", "alle 18". `adesso`: secondi dalla mezzanotte.
pub fn leggi(testo: &str, adesso: u32) -> Option<Scritto> {
    let parole: Vec<&str> = testo.split_whitespace().collect();
    let basse: Vec<String> = parole.iter().map(|p| p.to_lowercase()).collect();
    for i in (0..parole.len()).filter(|i| basse[*i].starts_with(|c: char| c.is_ascii_digit())) {
        let detto = i
            .checked_sub(1)
            .is_some_and(|j| matches!(basse[j].as_str(), "alle" | "at" | "ore" | "@"));
        // What it says, how many words from the hour on, and where it starts
        let (cosa, da) = if let Some((secs, da)) = alle_ore(&basse, i, adesso) {
            (Some((secs, 2)), da)
        } else {
            let cosa = match orario(&basse[i], basse.get(i + 1).map(|s| s.as_str()), detto) {
                Some((quando, meta)) => {
                    // Già passata: è quella di domani
                    let fra = (quando + 86_400 - adesso % 86_400) % 86_400;
                    Some((if fra == 0 { 86_400 } else { fra }, 1 + meta as usize))
                }
                None => durata(&basse[i..]).map(|(s, n)| (s.round() as u32, n)),
            };
            (cosa, i)
        };
        let Some((secs, n)) = cosa.filter(|(s, _)| (1..=MASSIMO).contains(s)) else {
            continue;
        };
        let via = da
            - da.checked_sub(1).is_some_and(|j| {
                matches!(
                    basse[j].as_str(),
                    "alle" | "at" | "ore" | "@" | "tra" | "fra" | "in" | "per" | "for"
                )
            }) as usize;
        let etichetta: String = parole[..via]
            .iter()
            .chain(&parole[i + n..])
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(40)
            .collect();
        return Some(Scritto { secs, etichetta });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legge_quello_che_si_scrive() {
        let ore18 = 18 * 3600;
        let l = |s: &str| leggi(s, ore18).map(|x| (x.secs, x.etichetta));
        let ok = |s: &str, secs: u32, e: &str| assert_eq!(l(s), Some((secs, e.to_string())), "{s}");
        ok("20 pizza", 1200, "pizza");
        ok("15", 900, "");
        ok("  5 Uova sode ", 300, "Uova sode");
        ok("pizza 20", 1200, "pizza");
        ok("20m", 1200, "");
        ok("20 min pizza", 1200, "pizza");
        ok("90s", 90, "");
        ok("90 sec plank", 90, "plank");
        ok("1h", 3600, "");
        ok("1h30 forno", 5400, "forno");
        ok("1h30m forno", 5400, "forno");
        ok("1 ora 15 min arrosto", 4500, "arrosto");
        ok("1,5 ore", 5400, "");
        ok("1 ora 3 torte", 3600, "3 torte");
        ok("20 3 torte", 1200, "3 torte");
        ok("tra 10 minuti telefono", 600, "telefono");
        ok("in 10 call Anna", 600, "call Anna");
        // Orari: quelli già passati sono di domani
        ok("18:30 riunione", 1800, "riunione");
        ok("18.30 riunione", 1800, "riunione");
        ok("alle 19 cena", 3600, "cena");
        ok("call at 6:45pm", 2700, "call");
        ok("7 pm dinner", 3600, "dinner");
        ok("8am sveglia", 14 * 3600, "sveglia");
        ok("18:00", 86_400, "");
        ok("17:00", 23 * 3600, "");
        // "At five o'clock" in Hindi and English: the next five, never five minutes
        ok("5 baje", 11 * 3600, "");
        ok("8 baje chai", 2 * 3600, "chai");
        ok("shaam ko 7 baje walk", 3600, "walk");
        ok("subah 7 baje", 13 * 3600, "");
        ok("raat 11 baje", 5 * 3600, "");
        ok("raat 1 baje", 7 * 3600, "");
        ok("5:30 baje", 11 * 3600 + 1800, "");
        ok("call at 5 o'clock", 11 * 3600, "call");
        for no in [
            "", "pizza", "0", "0 pizza", "25:00", "30h", "3d", "18:7", "13pm", "ciao 3d", "-",
            "1.2.3",
        ] {
            assert_eq!(l(no), None, "{no}");
        }
        assert_eq!(l(&format!("5 {}", "a".repeat(90))).unwrap().1.len(), 40);
        assert_eq!(
            [0, 65, 3599, 3600, 5405].map(orologio),
            ["00:00", "01:05", "59:59", "1:00:00", "1:30:05"]
        );
    }
}
