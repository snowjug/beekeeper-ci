//! Beekeeper's voice in the glass (LiquidNotch has none): the bar's orb, the words as they are said, the answer with
//! its rows and buttons, and the box to type into. The glass grows to fit, glows and ripples with the voice.

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use crate::animation::{HitId, MotionState, Spring};
use crate::caratteri::Lato;
use crate::renderer::{Renderer, r};
use crate::state::AppData;
use crate::theme::*;
use crate::view::{Answer, Button, Tone, Voice, VoiceState};

/// The four dots of the orb in Beekeeper's colours (`src/renderer/styles/tokens.css`): sky and deep sky. While it listens they are honey.
const PALETTE: [[u8; 3]; 4] = [
    [91, 184, 255],
    [42, 116, 217],
    [91, 184, 255],
    [42, 116, 217],
];

const PADDING: f32 = 18.0;
/// The tallest that the canvas holds (`CANVAS_H`, less the shadow and the gap above a floating pill).
const TALLEST: f32 = 268.0;
const BODY_LINES: usize = 7;
const ROWS: usize = 5;
const BUTTONS: usize = 6;

/// Whether there is something of the voice to show: not an answer that has been said, until something new.
pub fn attiva(d: &AppData) -> bool {
    let v = &d.voce;
    v.notice.is_some() || d.detta.is_none() && (v.state != VoiceState::Idle || v.answer.is_some())
}

/// The colour that the glass glows with.
pub fn tinta(v: &Voice) -> [u8; 3] {
    let failed = v.answer.as_ref().is_some_and(|a| a.tone == Tone::Error)
        || v.notice.as_ref().is_some_and(|n| n.tone == Tone::Error);
    match v.state {
        _ if failed => ROSSO,
        VoiceState::Listening => MIELE,
        VoiceState::Thinking => [42, 116, 217],
        VoiceState::Speaking | VoiceState::Idle | VoiceState::Open => ACCENTO,
    }
}

/// How wide `s` is in Inter at `size`, near enough to lay the glass out with before it is drawn.
pub fn larga(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' => 0.28,
            'f' | 't' | 'r' | ' ' | '(' | ')' | '-' | 'I' => 0.38,
            'm' | 'w' | 'M' | 'W' | '@' => 0.90,
            c if c.is_ascii_uppercase() => 0.70,
            c if c.is_ascii() => 0.58,
            // Devanagari and the like: its marks take no room of their own.
            '\u{0900}'..='\u{0903}' | '\u{093a}'..='\u{094f}' => 0.15,
            _ => 0.75,
        })
        .sum::<f32>()
        * size
}

/// `text` broken into at most `most` lines of `width`; a last line that is cut ends in "…".
fn righe(text: &str, size: f32, width: f32, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cut = false;
    'text: for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && larga(&next, size) > width {
                out.push(std::mem::replace(&mut line, word.to_string()));
                if out.len() == most {
                    cut = true;
                    break 'text;
                }
            } else {
                line = next;
            }
        }
        if !line.is_empty() {
            if out.len() == most {
                cut = true;
                break;
            }
            out.push(line);
        }
    }
    if cut && let Some(last) = out.last_mut() {
        last.push('…');
    }
    out
}

/// The last `most` lines of `text`: while it is being said, the newest words matter.
fn coda(text: &str, size: f32, width: f32, most: usize) -> Vec<String> {
    let mut all = righe(text, size, width - larga("… ", size), usize::MAX);
    if all.len() <= most {
        return all;
    }
    all.drain(..all.len() - most);
    if let Some(first) = all.first_mut() {
        first.insert_str(0, "… ");
    }
    all
}

/// The buttons in rows across `width`, each with its place relative to the first.
fn tasti(buttons: &[Button], width: f32) -> (Vec<(usize, D2D_RECT_F)>, f32) {
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut out = Vec::new();
    for (i, b) in buttons.iter().take(BUTTONS).enumerate() {
        let w = (larga(&b.label, 13.0) + 28.0).min(width).max(64.0);
        if x > 0.0 && x + w > width {
            x = 0.0;
            y += 36.0;
        }
        out.push((i, r(x, y, w, 30.0)));
        x += w + 8.0;
    }
    let tall = if out.is_empty() { 0.0 } else { y + 30.0 };
    (out, tall)
}

/// Everything of the voice laid out: how big the glass is, and what goes where in it.
pub struct Disposizione {
    pub w: f32,
    pub h: f32,
    /// The height without the notice, which is drawn under it.
    base: f32,
    /// The words (or the hint, or what is typed) under or instead of the answer.
    parole: Vec<String>,
    /// The words are a hint, drawn faint.
    suggerimento: bool,
    titolo: Vec<String>,
    dettaglio: Vec<String>,
    corpo: Vec<String>,
    righe: usize,
    nota: Vec<String>,
    piede: bool,
}

pub fn disponi(v: &Voice) -> Disposizione {
    let mut d = Disposizione {
        w: 420.0,
        h: 72.0,
        base: 72.0,
        parole: Vec::new(),
        suggerimento: false,
        titolo: Vec::new(),
        dettaglio: Vec::new(),
        corpo: Vec::new(),
        righe: 0,
        nota: Vec::new(),
        piede: false,
    };
    match &v.answer {
        Some(a) => risposta(v, a, &mut d),
        None => {
            d.w = (larga(&v.words, 16.0) + 150.0).clamp(380.0, 520.0);
            let space = d.w - 72.0 - 56.0;
            let (text, hint) = match v.state {
                VoiceState::Open => (
                    v.input.as_str(),
                    if v.hint.is_empty() {
                        "Ask anything"
                    } else {
                        &v.hint
                    },
                ),
                VoiceState::Listening => (v.words.as_str(), "Listening…"),
                VoiceState::Thinking => (v.words.as_str(), "Thinking…"),
                VoiceState::Speaking => (v.words.as_str(), "Speaking…"),
                VoiceState::Idle => (v.words.as_str(), ""),
            };
            d.suggerimento = text.is_empty();
            d.parole = coda(if text.is_empty() { hint } else { text }, 16.0, space, 2);
            d.h = if d.parole.len() > 1 { 78.0 } else { 64.0 };
        }
    }
    d.base = d.h;
    if let Some(n) = &v.notice {
        d.nota = righe(&n.text, 12.5, d.w - 2.0 * PADDING, 2);
        d.h += 8.0 + 17.0 * d.nota.len() as f32 + if n.button.is_some() { 38.0 } else { 0.0 };
    }
    d.h = d.h.min(TALLEST);
    d
}

/// The answer card: header (title and detail), body, rows, buttons and a footnote.
fn risposta(v: &Voice, a: &Answer, d: &mut Disposizione) {
    let wide = larga(&a.title, 18.0)
        .max(larga(&a.body, 13.5) / 3.0)
        .max(larga(&a.detail, 12.5));
    d.w = (wide + 150.0).clamp(400.0, 520.0);
    let inner = d.w - 2.0 * PADDING;
    let header = inner - 46.0 - 56.0;
    d.titolo = righe(&a.title, 18.0, header, 2);
    // While he says more, the words take the detail's place.
    let detail = if v.state == VoiceState::Listening && !v.words.is_empty() {
        &v.words
    } else {
        &a.detail
    };
    d.dettaglio = righe(detail, 12.5, header, 2);
    let mut h =
        PADDING + (22.0 * d.titolo.len() as f32 + 17.0 * d.dettaglio.len() as f32).max(34.0);
    d.corpo = righe(&a.body, 13.5, inner, BODY_LINES);
    if !d.corpo.is_empty() {
        h += 10.0 + 19.0 * d.corpo.len() as f32;
    }
    d.righe = a.rows.len().min(ROWS);
    if d.righe > 0 {
        h += 8.0 + 28.0 * d.righe as f32;
    }
    let (_, buttons) = tasti(&a.buttons, inner);
    if buttons > 0.0 {
        h += 12.0 + buttons;
    }
    d.piede = !a.footnote.is_empty();
    if d.piede {
        h += 18.0;
    }
    d.h = h + 14.0;
}

/// The orb of the bar (`src/renderer/components/orbMath.ts`): four dots that turn into level bars while it listens,
/// circle while it thinks and pulse while it speaks. Springs carry them from one shape to the next.
pub struct Orbe {
    punti: [[Spring; 4]; 4],
    tempo: f32,
}

impl Default for Orbe {
    fn default() -> Self {
        let punti = std::array::from_fn(|i| {
            let x = (i as f32 - 1.5) * 21.0;
            [x, 0.0, 15.0, 15.0].map(|v| Spring::new(v, 320.0, 26.0))
        });
        Orbe { punti, tempo: 0.0 }
    }
}

impl Orbe {
    /// Moves the dots for `state` with the loudness `level`; the shapes are in the bar's 100 x 100 box around 0.
    pub fn passo(&mut self, dt: f32, state: VoiceState, level: f32) {
        self.tempo += dt;
        let t = self.tempo;
        const GAINS: [f32; 4] = [0.72, 1.0, 0.86, 0.62];
        for (i, dot) in self.punti.iter_mut().enumerate() {
            let k = i as f32;
            let row = (k - 1.5) * 21.0;
            let target = match state {
                VoiceState::Listening => {
                    let wobble = 0.5 + 0.5 * (t * (5.3 + k * 1.7) + k * 1.9).sin();
                    let energy =
                        (level * GAINS[i] * (0.55 + 0.45 * wobble) + 0.05 * wobble).clamp(0.0, 1.0);
                    [row, 0.0, 12.5, (15.0 + 59.0 * energy).max(15.0)]
                }
                VoiceState::Thinking => {
                    let angle = t * 2.4 + k * std::f32::consts::FRAC_PI_2;
                    let radius = 11.0 + 8.0 * (t * 1.3).sin();
                    [radius * angle.cos(), radius * angle.sin(), 19.0, 19.0]
                }
                VoiceState::Speaking => {
                    let angle = t * 1.6 + k * std::f32::consts::FRAC_PI_2;
                    let radius = 5.0 + 2.0 * (t * 2.0 + k).sin();
                    let size = 24.0 + 9.0 * level.clamp(0.0, 1.0) + 2.0 * (t * 4.0 + k).sin();
                    [radius * angle.cos(), radius * angle.sin(), size, size]
                }
                // Still, so that a shown answer costs no frames.
                VoiceState::Idle | VoiceState::Open => [row, 0.0, 15.0, 15.0],
            };
            for (spring, value) in dot.iter_mut().zip(target) {
                spring.set_target(value);
                spring.step(dt);
            }
        }
    }

    pub fn ferma(&self) -> bool {
        self.punti.iter().flatten().all(Spring::is_at_rest)
    }
}

fn icona_di(name: &str) -> &'static str {
    match name {
        "app" => "app-window",
        "web" => "arrow-square-out",
        "search" => "magnifying-glass",
        "youtube" => "film-strip",
        "clock" => "clock",
        "calendar" => "calendar-blank",
        "weather" => "cloud-sun",
        "battery" => "battery-full",
        "cpu" => "cpu",
        "convert" | "restart" => "arrows-clockwise",
        "timer" => "timer",
        "bell" => "bell",
        "alarm" => "bell-ringing",
        "note" => "file",
        "copy" => "clipboard-text",
        "volume" | "sound" => "speaker-high",
        "mute" => "speaker-slash",
        "brightness" => "sun",
        "screenshot" => "frame-corners",
        "lock" => "lock",
        "settings" => "gear-six",
        "trash" => "trash",
        "power" => "power!",
        "sleep" | "moon" => "moon",
        "check" => "check-circle",
        "error" | "stop" => "x-circle",
        "mic" => "microphone",
        "display" => "monitor",
        "warning" | "help" | "info" => "info",
        _ => "sparkle",
    }
}

fn tono(tone: Tone, accent: [u8; 3]) -> [u8; 3] {
    match tone {
        Tone::Success => VERDE,
        Tone::Warning => ARANCIO,
        Tone::Error | Tone::Danger => ROSSO,
        Tone::Primary => accent,
        Tone::Neutral => [255, 255, 255],
    }
}

impl Renderer {
    /// The voice in the glass between `sx` and `dx`, from `alto` to `basso`.
    pub(crate) fn disegna_voce(
        &mut self,
        sx: f32,
        dx: f32,
        alto: f32,
        basso: f32,
        m: &MotionState,
        d: &AppData,
    ) {
        let v = &d.voce;
        let shape = disponi(v);
        let accent = tinta(v);
        let mezzo = (sx + dx) * 0.5;
        // Laid out for where the glass will be: while it grows, what is outside is cut by its edge.
        let left = mezzo - shape.w * 0.5;
        let right = mezzo + shape.w * 0.5;
        match &v.answer {
            Some(a) => self.scheda_risposta(&shape, a, left, right, alto, m, accent),
            None => self.parlato(&shape, v, left, right, alto, basso, m),
        }
        if let Some(n) = &v.notice {
            let mut y = alto + shape.base - 4.0;
            let colour = if n.tone == Tone::Neutral {
                bianco(0.72)
            } else {
                col(tono(n.tone, accent), 0.95)
            };
            for line in &shape.nota {
                self.testo(
                    line,
                    r(left + PADDING, y, shape.w - 2.0 * PADDING, 17.0),
                    12.5,
                    500,
                    Lato::Centro,
                    colour,
                );
                y += 17.0;
            }
            if let Some(b) = &n.button {
                let w = larga(&b.label, 13.0) + 28.0;
                self.tasto(
                    b,
                    r(mezzo - w * 0.5, y + 4.0, w, 30.0),
                    HitId::NotaTasto,
                    m,
                    accent,
                );
            }
        }
    }

    fn parlato(
        &mut self,
        shape: &Disposizione,
        v: &Voice,
        left: f32,
        right: f32,
        alto: f32,
        basso: f32,
        m: &MotionState,
    ) {
        let (top, bottom) = (alto, basso.min(alto + shape.base).max(alto + 48.0));
        let cy = (top + bottom) * 0.5;
        self.orbe(m, left + 40.0, cy, 44.0, v.state == VoiceState::Listening);
        let x = left + 72.0;
        let w = right - 56.0 - x;
        let n = shape.parole.len() as f32;
        let mut y = cy - 10.5 * n;
        for line in &shape.parole {
            let c = if shape.suggerimento {
                bianco(0.55)
            } else {
                bianco(0.97)
            };
            self.testo(
                line,
                r(x, y, w + 24.0, 21.0),
                16.0,
                if shape.suggerimento { 500 } else { 600 },
                Lato::Sx,
                c,
            );
            y += 21.0;
        }
        if v.state == VoiceState::Open {
            // The caret, after the last line typed.
            let last = if shape.suggerimento {
                0.0
            } else {
                shape.parole.last().map_or(0.0, |l| larga(l, 16.0))
            };
            self.pieno(
                r(x + last.min(w) + 1.0, y - 19.0, 1.6, 17.0),
                0.8,
                col(ACCENTO, 0.95),
            );
            self.bottone_tondo("microphone", right - 58.0, cy, HitId::Microfono, m);
        }
        self.bottone_tondo("x!", right - 26.0, cy, HitId::Chiudi, m);
    }

    fn scheda_risposta(
        &mut self,
        shape: &Disposizione,
        a: &Answer,
        left: f32,
        right: f32,
        alto: f32,
        m: &MotionState,
        accent: [u8; 3],
    ) {
        let x = left + PADDING;
        let w = shape.w - 2.0 * PADDING;
        let mut y = alto + PADDING;
        self.orbe(m, x + 16.0, y + 16.0, 32.0, false);
        if !a.icon.is_empty() && a.tone != Tone::Neutral {
            self.cerchio(x + 27.0, y + 27.0, 8.0, col(tono(a.tone, accent), 0.95));
            self.icona(
                icona_di(&a.icon),
                x + 27.0,
                y + 27.0,
                10.0,
                inchiostro(0.95),
            );
        }
        let hx = x + 46.0;
        let hw = w - 46.0 - 52.0;
        let mut hy = y;
        for line in &shape.titolo {
            self.testo(line, r(hx, hy, hw, 22.0), 18.0, 700, Lato::Sx, bianco(0.98));
            hy += 22.0;
        }
        for line in &shape.dettaglio {
            self.testo(line, r(hx, hy, hw, 17.0), 12.5, 500, Lato::Sx, bianco(0.62));
            hy += 17.0;
        }
        self.bottone_tondo("microphone", right - 54.0, y + 11.0, HitId::Microfono, m);
        self.bottone_tondo("x!", right - 22.0, y + 11.0, HitId::Chiudi, m);
        y = hy.max(y + 34.0);
        if !shape.corpo.is_empty() {
            y += 10.0;
            for line in &shape.corpo {
                self.testo(
                    line,
                    r(x, y, w + 16.0, 19.0),
                    13.5,
                    500,
                    Lato::Sx,
                    bianco(0.90),
                );
                y += 19.0;
            }
        }
        if shape.righe > 0 {
            y += 8.0;
            for row in a.rows.iter().take(shape.righe) {
                self.pieno(r(x, y + 2.0, w, 24.0), 8.0, bianco(0.06));
                self.icona(
                    icona_di(&row.icon),
                    x + 14.0,
                    y + 14.0,
                    13.0,
                    col(accent, 0.95),
                );
                let detail = larga(&row.detail, 12.0).min(w * 0.45);
                self.testo(
                    &row.title,
                    r(x + 28.0, y + 4.0, w - 44.0 - detail, 20.0),
                    13.0,
                    600,
                    Lato::Sx,
                    bianco(0.94),
                );
                self.testo(
                    &row.detail,
                    r(x + w - detail - 10.0, y + 4.0, detail + 2.0, 20.0),
                    12.0,
                    500,
                    Lato::Dx,
                    bianco(0.60),
                );
                y += 28.0;
            }
        }
        let (buttons, tall) = tasti(&a.buttons, w);
        if tall > 0.0 {
            y += 12.0;
            for (i, q) in buttons {
                let q = D2D_RECT_F {
                    left: q.left + x,
                    right: q.right + x,
                    top: q.top + y,
                    bottom: q.bottom + y,
                };
                self.tasto(&a.buttons[i], q, HitId::RISPOSTA[i], m, accent);
            }
            y += tall;
        }
        if shape.piede {
            self.testo(
                &a.footnote,
                r(x, y + 2.0, w, 16.0),
                11.0,
                500,
                Lato::Sx,
                bianco(0.45),
            );
        }
    }

    fn tasto(&mut self, b: &Button, q: D2D_RECT_F, id: HitId, m: &MotionState, accent: [u8; 3]) {
        let hover = m.hover[id as usize];
        let press = m.press[id as usize];
        let h = q.bottom - q.top;
        let (fill, ink) = match b.tone {
            Tone::Neutral => (bianco(0.12 + 0.10 * hover + 0.08 * press), bianco(0.96)),
            tone => (
                col(tono(tone, accent), 0.85 + 0.15 * hover),
                inchiostro(0.96),
            ),
        };
        self.pieno(q, h * 0.5, fill);
        self.filo_di_luce(q, h * 0.5, 0.6 + 0.4 * hover);
        self.testo(&b.label, q, 13.0, 600, Lato::Centro, ink);
        self.zona(self.alfa > 0.5, q, id);
    }

    fn bottone_tondo(&mut self, icon: &str, x: f32, y: f32, id: HitId, m: &MotionState) {
        let hover = m.hover[id as usize];
        self.cerchio(
            x,
            y,
            13.0,
            bianco(0.07 + 0.12 * hover + 0.08 * m.press[id as usize]),
        );
        self.icona(icon, x, y, 13.0, bianco(0.75 + 0.25 * hover));
        self.zona(self.alfa > 0.5, r(x - 14.0, y - 14.0, 28.0, 28.0), id);
    }

    /// The orb, `size` across, around (x, y).
    fn orbe(&mut self, m: &MotionState, x: f32, y: f32, size: f32, ascolta: bool) {
        let k = size / 100.0;
        for (i, dot) in m.orbe.punti.iter().enumerate() {
            let [dx, dy, w, h] = dot.map(|s| s.pos);
            let (w, h) = ((w * k).max(2.0), (h * k).max(2.0));
            let (px, py) = (x + dx * k * 1.15, y + dy * k * 1.15);
            let c = if ascolta { MIELE } else { PALETTE[i] };
            // A soft light around each dot, then the dot.
            let e = D2D_RECT_F {
                left: px - w * 0.9,
                top: py - h * 0.75,
                right: px + w * 0.9,
                bottom: py + h * 0.75,
            };
            self.pieno(e, (w * 0.9).min(h * 0.75), col(c, 0.16));
            self.pieno(
                r(px - w * 0.5, py - h * 0.5, w, h),
                w.min(h) * 0.5,
                col(c, 0.97),
            );
            self.cerchio(
                px - w * 0.12,
                py - h * 0.5 + w * 0.35,
                w * 0.14,
                bianco(0.55),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Notice, Row};

    fn listening(words: &str) -> Voice {
        Voice {
            state: VoiceState::Listening,
            words: words.into(),
            ..Voice::default()
        }
    }

    #[test]
    fn long_words_keep_their_end_and_the_glass_stays_in_its_canvas() {
        let short = disponi(&listening("open youtube"));
        assert_eq!(
            (short.parole.as_slice(), short.suggerimento),
            (&["open youtube".to_string()][..], false)
        );
        let long = disponi(&listening(
            &"one two three four five six seven eight nine ten ".repeat(8),
        ));
        assert_eq!(long.parole.len(), 2);
        assert!(
            long.parole[0].starts_with("… ") && long.parole[1].ends_with("ten"),
            "{:?}",
            long.parole
        );
        assert!(long.w <= 520.0 && long.h <= TALLEST);
        let card = Answer {
            title: "t".repeat(200),
            body: "word ".repeat(2000),
            rows: vec![Row::default(); 20],
            buttons: (0..9)
                .map(|_| Button {
                    label: "a long button label".into(),
                    ..Button::default()
                })
                .collect(),
            footnote: "f".into(),
            ..Answer::default()
        };
        let full = disponi(&Voice {
            answer: Some(card),
            notice: Some(Notice {
                text: "n".repeat(300),
                ..Notice::default()
            }),
            ..Voice::default()
        });
        assert!(
            full.w <= 520.0 && full.h <= TALLEST,
            "{} {}",
            full.w,
            full.h
        );
        assert!(
            full.corpo.len() <= BODY_LINES && full.corpo.last().is_some_and(|l| l.ends_with('…'))
        );
    }

    #[test]
    fn the_glass_shows_only_when_there_is_something() {
        let with = |voce: Voice| AppData {
            voce,
            ..AppData::default()
        };
        assert!(!attiva(&with(Voice::default())));
        assert!(attiva(&with(listening(""))));
        let said = AppData {
            detta: Some(String::new()),
            ..with(listening(""))
        };
        assert!(!attiva(&said));
        let hinted = disponi(&listening(""));
        assert!(hinted.suggerimento && hinted.parole == ["Listening…"]);
    }
}
