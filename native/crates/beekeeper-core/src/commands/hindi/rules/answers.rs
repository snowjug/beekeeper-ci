//! Short replies to a question the assistant just asked: "हाँ", "5 मिनट", "शाम 6 बजे" (`rules/answers.ts`).

use super::super::utterance::Utterance;
use super::common::accounted;

/// "हाँ", "जी हाँ, सब हटा दो": the confirmation of a question.
pub fn yes(u: &Utterance) -> Option<String> {
    let confirms = u.has(&["YES"])
        && !u.has(&["NO", "PAST"])
        && accounted(u, &["YES", "DEL", "ALL", "THAT", "NOTE", "NOTES"], &[]);
    confirms.then(|| "yes".to_string())
}

/// "5 मिनट", "दस मिनट बाद": how long, when a timer or reminder asked for it.
pub fn duration(u: &Utterance) -> Option<String> {
    let duration = u.find("DUR")?;
    if u.count("DUR") != 1
        || u.has(&["NO", "PAST"])
        || !accounted(u, &["DUR", "FOR", "IN", "AFTER", "KA", "NOW"], &[])
    {
        return None;
    }
    Some(format!("in {}", duration.payload.as_ref()?))
}

/// "शाम 6 बजे", "कल सुबह नौ बजे": at what time, when an alarm or reminder asked for it.
pub fn clock(u: &Utterance) -> Option<String> {
    let clock = u.find("CLK")?;
    if u.count("CLK") != 1
        || u.has(&["NO", "PAST"])
        || !accounted(u, &["CLK", "FOR", "KA", "NOW", "ON"], &[])
    {
        return None;
    }
    let day = clock.day.map(|day| format!("{day} ")).unwrap_or_default();
    Some(format!("{day}at {}", clock.time.as_ref()?))
}
