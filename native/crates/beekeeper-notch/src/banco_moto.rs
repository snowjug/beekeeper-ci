//! The glass's movements and gestures, read off moments drawn off screen: what one still picture cannot show (rows of
//! native/NOTCH-PARITY.md). Each moment holds the motion where it is asked for, or lets the springs take it there.

use std::collections::HashSet;

use super::*;
use crate::renderer::HitZone;
use crate::state::AlbumArt;
use crate::voci::{Cosa, Pezzo};

const CX: f32 = CANVAS_W * 0.5;

const TABS: [HitId; 8] = [
    HitId::TabCasa,
    HitId::TabControl,
    HitId::TabMedia,
    HitId::TabMonitor,
    HitId::TabTimer,
    HitId::TabFile,
    HitId::TabAppunti,
    HitId::TabAgenti,
];

/// What is drawn: the open page (none while the pill is closed), or its notifications.
#[derive(Clone, Copy, Default)]
struct Shown {
    page: Option<ActiveTab>,
    notif: bool,
}

fn page_of(page: ActiveTab) -> Shown {
    Shown {
        page: Some(page),
        ..Shown::default()
    }
}

struct Shot {
    p: Pixels,
    zones: Vec<HitZone>,
}

impl Shot {
    /// The click zone of `id`: left, top, right, bottom in DIP.
    fn zone(&self, id: HitId) -> Option<[f32; 4]> {
        let q = self.zones.iter().rev().find(|z| z.id == id)?.rect;
        Some([q.left, q.top, q.right, q.bottom])
    }

    /// The top card of the notifications' list (its cards are numbered from the bottom).
    fn top_card(&self) -> [f32; 4] {
        self.zones
            .iter()
            .filter(|z| HitId::NOTIFICA.contains(&z.id))
            .map(|z| z.rect)
            .min_by(|a, b| a.top.total_cmp(&b.top))
            .map_or([0.0; 4], |q| [q.left, q.top, q.right, q.bottom])
    }

    /// The middle of that zone; far off the canvas when there is none, so that nothing is found there.
    fn middle(&self, id: HitId) -> (f32, f32) {
        self.zone(id).map_or((-100.0, -100.0), |[l, t, r, b]| {
            ((l + r) * 0.5, (t + b) * 0.5)
        })
    }
}

struct Studio {
    renderer: Renderer,
    wall: Vec<u8>,
    frame: BackdropFrame,
    lines: Vec<String>,
    failed: bool,
}

impl Studio {
    fn check(&mut self, rows: &str, what: String, ok: bool) {
        let seen = if ok { "seen" } else { "FAILED" };
        self.lines.push(format!("notch {seen} {rows}: {what}"));
        self.failed |= !ok;
    }

    /// The glass 1.2 s after `set` changed what the app says, with `pin` holding values at each step and in the picture.
    fn shot(
        &mut self,
        shown: Shown,
        set: impl FnOnce(&mut AppData),
        pin: impl Fn(&mut MotionState),
    ) -> Shot {
        let mut d = start(&self.frame);
        let mut m = MotionState::new();
        let tab = shown.page.unwrap_or(ActiveTab::Casa);
        let sync = |m: &mut MotionState, d: &AppData, open: bool| {
            m.sync_targets(
                open,
                tab,
                shown.notif,
                false,
                false,
                false,
                false,
                d,
                None,
                None,
                None,
                None,
            );
        };
        sync(&mut m, &d, false);
        set(&mut d);
        for _ in 0..200 {
            pin(&mut m);
            sync(&mut m, &d, shown.page.is_some());
            m.step_dt(1.0 / HZ, None, false, &d);
        }
        pin(&mut m);
        let r = &mut self.renderer;
        r.render_and_present(0, 0, tab, shown.notif, false, None, &m, &d);
        // Pictures such as covers come from another thread
        std::thread::sleep(Duration::from_millis(40));
        r.render_and_present(0, 0, tab, shown.notif, false, None, &m, &d);
        let glass = r.leggi_pixel();
        let drawn = Drawn {
            solid: 0,
            shot: over(&self.wall, &glass),
            glass,
        };
        Shot {
            p: Pixels {
                drawn,
                width: r.phys_size().0 as usize,
            },
            zones: r.hit_zones.clone(),
        }
    }
}

/// The canvas pixels of an area given in DIP as left, top, right, bottom.
fn points(p: &Pixels, [l, t, r, b]: [f32; 4]) -> impl Iterator<Item = (usize, usize)> {
    let rows = p.drawn.shot.len() / 4 / p.width;
    let (l, r) = (Pixels::at(l).min(p.width), Pixels::at(r).min(p.width));
    let (t, b) = (Pixels::at(t).min(rows), Pixels::at(b).min(rows));
    (t..b).flat_map(move |y| (l..r).map(move |x| (x, y)))
}

fn around((x, y): (f32, f32), half: f32) -> [f32; 4] {
    [x - half, y - half, x + half, y + half]
}

fn differs(a: &Pixels, b: &Pixels, x: usize, y: usize, by: i32) -> bool {
    let (p, q) = (a.colour(x, y), b.colour(x, y));
    p.iter().zip(q).any(|(p, q)| (p - q).abs() > by)
}

/// How many pixels of the area differ by more than `by` in some colour.
fn differ(a: &Pixels, b: &Pixels, area: [f32; 4], by: i32) -> usize {
    points(a, area)
        .filter(|&(x, y)| differs(a, b, x, y, by))
        .count()
}

/// The pixels of the area that stand out of it: the strokes of an icon or of text.
fn ink(p: &Pixels, area: [f32; 4]) -> Vec<(usize, usize)> {
    let lights: Vec<_> = points(p, area)
        .map(|(x, y)| (x, y, p.light(x, y)))
        .collect();
    let low = lights.iter().map(|l| l.2).min().unwrap_or(0);
    let high = lights.iter().map(|l| l.2).max().unwrap_or(0);
    if high - low < 30 {
        return Vec::new();
    }
    let cut = low + (high - low) * 55 / 100;
    lights
        .into_iter()
        .filter(|l| l.2 > cut)
        .map(|l| (l.0, l.1))
        .collect()
}

/// The pixels of the area brighter than `over`.
fn bright(p: &Pixels, area: [f32; 4], over: i32) -> Vec<(usize, usize)> {
    points(p, area)
        .filter(|&(x, y)| p.light(x, y) > over)
        .collect()
}

/// The centre of the points, in DIP.
fn centre(points: &[(usize, usize)]) -> (f32, f32) {
    let n = points.len().max(1) as f32 * SCALE;
    let (x, y) = points.iter().fold((0, 0), |(a, b), &(x, y)| (a + x, b + y));
    (x as f32 / n, y as f32 / n)
}

/// Width and height of the points, in DIP.
fn size(points: &[(usize, usize)]) -> (f32, f32) {
    let span = |v: Vec<usize>| {
        v.iter()
            .max()
            .zip(v.iter().min())
            .map_or(0.0, |(a, b)| (a - b + 1) as f32 / SCALE)
    };
    (
        span(points.iter().map(|p| p.0).collect()),
        span(points.iter().map(|p| p.1).collect()),
    )
}

/// The clockwise turn about `(x, y)` (DIP) that lays the ink `a` best over the ink `b`.
fn turn(a: &[(usize, usize)], b: &[(usize, usize)], (x, y): (f32, f32)) -> f32 {
    let b: HashSet<(i32, i32)> = b.iter().map(|&(x, y)| (x as i32, y as i32)).collect();
    let (cx, cy) = (x * SCALE, y * SCALE);
    (-20..=20)
        .map(|k| k as f32 * 0.04)
        .max_by_key(|angle| {
            let (s, c) = angle.sin_cos();
            a.iter()
                .filter(|&&(px, py)| {
                    let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
                    let (qx, qy) = (cx + dx * c - dy * s, cy + dx * s + dy * c);
                    b.contains(&(qx.floor() as i32, qy.floor() as i32))
                })
                .count()
        })
        .unwrap_or(0.0)
}

/// The runs of the shape along a row, as left and right ends in DIP.
fn runs(p: &Pixels, y: f32) -> Vec<(f32, f32)> {
    let y = Pixels::at(y);
    let mut out: Vec<(usize, usize)> = Vec::new();
    for x in (0..p.width).filter(|&x| p.solid(x, y)) {
        match out.last_mut() {
            Some((_, end)) if *end == x => *end = x + 1,
            _ => out.push((x, x + 1)),
        }
    }
    out.into_iter()
        .map(|(a, b)| (a as f32 / SCALE, b as f32 / SCALE))
        .collect()
}

/// The run that holds the canvas's middle: the pill.
fn pill_run(p: &Pixels, y: f32) -> (f32, f32) {
    runs(p, y)
        .into_iter()
        .find(|r| r.0 < CX && r.1 > CX)
        .unwrap_or((CX, CX))
}

/// The left edge and middle height of the drop-down shown, in DIP.
fn place(p: &Pixels) -> (f32, f32) {
    let bottom = p.bottom(Pixels::at(CX)) as f32 / SCALE;
    let cy = (7.0 + bottom) * 0.5;
    (p.span(Pixels::at(cy)).0 as f32 / SCALE, cy)
}

/// Where the icon of a live alert of this kind is.
fn alert_icon(p: &Pixels, tipo: Tipo) -> (f32, f32) {
    let (sx, cy) = place(p);
    (sx + if tipo.breve() { 23.0 } else { 29.0 }, cy)
}

fn alert(s: &mut Studio, tipo: Tipo, t: f32) -> Shot {
    s.shot(
        Shown::default(),
        move |d| drop_down(d, tipo, "Title", "Detail"),
        move |m| m.hud_eta = t,
    )
}

/// An alert's kind, its lens's colour and how to tell that colour.
type Hue = (Tipo, &'static str, fn([i32; 3]) -> bool);

/// A glass lens that pops, tinted by the kind, and text that slides in a line after the other.
fn alert_looks(s: &mut Studio) {
    let hues: [Hue; 6] = [
        (Tipo::Controller, "violet", |[r, g, b]| b > r && r > g),
        (Tipo::Disco, "green", |[r, g, b]| g > r && g > b),
        (Tipo::MicSpento, "red", |[r, g, b]| r > g && r > b),
        (Tipo::MicAcceso, "orange", |[r, g, b]| r > g && g > b),
        (Tipo::Testo, "ice", |[r, g, b]| b > g && g > r),
        (Tipo::ControllerVia, "grey", |d| {
            d.iter()
                .max()
                .zip(d.iter().min())
                .is_some_and(|(a, b)| a - b < 12)
        }),
    ];
    let mut seen = Vec::new();
    let mut ok = true;
    for (tipo, name, is) in hues {
        let (before, after) = (alert(s, tipo, 0.02), alert(s, tipo, 1.5));
        let (x, y) = alert_icon(&after.p, tipo);
        // Beside the glyph, inside the lens
        let x = Pixels::at(x - if tipo.breve() { 8.5 } else { 13.0 });
        let y = Pixels::at(y);
        let (a, b) = (after.p.colour(x, y), before.p.colour(x, y));
        let lens = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        ok &= is(lens) && lens.iter().any(|&c| c > 8);
        seen.push(format!("{name} {lens:?}"));
    }
    s.check(
        "G96 A46",
        format!("a lens pops in the kind's colour: {}", seen.join(", ")),
        ok,
    );

    let text = |s: &mut Studio, t: f32, title: &'static str, sub: &'static str| {
        s.shot(
            Shown::default(),
            move |d| drop_down(d, Tipo::Disco, title, sub),
            move |m| m.hud_eta = t,
        )
    };
    let [early, early_title, early_sub] = [
        ("mmmmmmmm", "iiiiiiii"),
        ("llllllll", "iiiiiiii"),
        ("mmmmmmmm", "WWWWWWWW"),
    ]
    .map(|(a, b)| text(s, 0.12, a, b));
    let [late, late_title, late_sub] = [
        ("mmmmmmmm", "iiiiiiii"),
        ("llllllll", "iiiiiiii"),
        ("mmmmmmmm", "WWWWWWWW"),
    ]
    .map(|(a, b)| text(s, 1.5, a, b));
    let (sx, cy) = place(&late.p);
    let title = [sx + 56.0, cy - 19.0, CX + 190.0, cy];
    let sub = [sx + 56.0, cy + 1.0, CX + 190.0, cy + 19.0];
    let first = |a: &Shot, b: &Shot| {
        points(&a.p, title)
            .filter(|&(x, y)| differs(&a.p, &b.p, x, y, 10))
            .map(|p| p.0)
            .min()
            .map_or(0.0, |x| x as f32 / SCALE)
    };
    let slid = first(&early, &early_title) - first(&late, &late_title);
    let subtitle = [
        differ(&early.p, &early_sub.p, sub, 6),
        differ(&late.p, &late_sub.p, sub, 12),
    ];
    s.check(
        "G97 A46",
        format!(
            "the title slides in from the right ({slid} DIP at 0.12 s), the subtitle follows {subtitle:?}"
        ),
        slid >= 5.0 && subtitle[0] == 0 && subtitle[1] > 40,
    );
}

/// Each kind's own gesture.
fn alert_gestures(s: &mut Studio) {
    let ring = |s: &mut Studio, tipo: Tipo| {
        let (a, b) = (alert(s, tipo, 0.5), alert(s, tipo, 1.5));
        let (x, y) = alert_icon(&b.p, tipo);
        points(&b.p, around((x, y), 26.0))
            .filter(|&(px, py)| {
                let d = (px as f32 / SCALE - x).hypot(py as f32 / SCALE - y);
                (20.0..=26.0).contains(&d) && differs(&a.p, &b.p, px, py, 12)
            })
            .count()
    };
    let still = ring(s, Tipo::Disco);
    let rings = [Tipo::Audio, Tipo::Controller, Tipo::UsaMic, Tipo::UsaCam].map(|t| ring(s, t));
    s.check(
        "G96 A47",
        format!("two rings spread for audio, pad, microphone and camera: {rings:?}, drive {still}"),
        rings.iter().all(|&n| n > 3 * still + 40),
    );

    // At 0.362 and 0.466 s the shake leans one way and then the other. The pop still settles a hair, which only scales
    // the glyph, so how far it turned is read rather than how many pixels changed; the area leaves the lens's rim out.
    let shake = |s: &mut Studio, tipo: Tipo, times: [f32; 2]| {
        let [a, b] = times.map(|t| alert(s, tipo, t));
        let (x, y) = alert_icon(&b.p, tipo);
        let half = if tipo.breve() { 7.5 } else { 12.0 };
        let glyph = |a: &Shot| ink(&a.p, around((x, y), half));
        turn(&glyph(&a), &glyph(&b), (x, y)).abs()
    };
    let lean = [0.362, 0.466];
    let steady = [Tipo::MicAcceso, Tipo::InCarica, Tipo::Aggiornato].map(|t| shake(s, t, lean));
    let shaking = [
        Tipo::MicSpento,
        Tipo::Controller,
        Tipo::Audio,
        Tipo::TestoNo,
        Tipo::Quota,
        Tipo::Scarica,
        Tipo::Partita,
        Tipo::Allarme,
    ]
    .map(|t| shake(s, t, lean));
    // The padlock shakes while shut, before it opens at 0.42 s
    let unlock = shake(s, Tipo::Sblocco, [0.152, 0.257]);
    s.check(
        "G96 A47",
        format!(
            "refusals and warnings shake: turned {shaking:?} rad and the padlock {unlock}, the others {steady:?}"
        ),
        shaking.iter().all(|&a| a >= 0.06) && unlock >= 0.06 && steady.iter().all(|&a| a <= 0.04),
    );

    let height = |s: &mut Studio, tipo: Tipo, t: f32| {
        let a = alert(s, tipo, t);
        let half = if tipo.breve() { 13.0 } else { 20.0 };
        centre(&ink(&a.p, around(alert_icon(&a.p, tipo), half))).1
    };
    let moved = |s: &mut Studio, tipo: Tipo, t: f32| height(s, tipo, t) - height(s, tipo, 1.5);
    let drop = [
        moved(s, Tipo::Disco, 0.14),
        moved(s, Tipo::DiscoVia, 0.14),
        moved(s, Tipo::Maiusc, 0.14),
        moved(s, Tipo::Maiusc, 0.28),
        moved(s, Tipo::Aggiorna, 0.16),
    ];
    s.check(
        "G96 A47",
        format!("a drive drops in and one goes up, caps lock and an update bounce: {drop:?}"),
        drop[0] <= -2.0 && drop[1] >= 1.2 && drop[2] >= 0.8 && drop[3] <= -0.25 && drop[4] <= -2.0,
    );

    let heat = [1.12, 1.57].map(|t| {
        let a = alert(s, Tipo::Allarme, t);
        ink(&a.p, around(alert_icon(&a.p, Tipo::Allarme), 12.5)).len()
    });
    s.check(
        "G96 A47",
        format!("the thermometer throbs ({heat:?} pixels)"),
        heat[0] * 10 > heat[1] * 11,
    );

    let cover = |s: &mut Studio, t: f32| {
        let a = s.shot(
            Shown::default(),
            |d| {
                music(d, false);
                drop_down(d, Tipo::Brano, "Midnight Harbour", "The Example Band");
            },
            move |m| m.hud_eta = t,
        );
        let (sx, cy) = place(&a.p);
        let x = sx + 29.0;
        points(&a.p, [x - 24.0, cy - 0.5, x + 24.0, cy + 0.5])
            .filter(|&(px, py)| {
                let [r, g, b] = a.p.colour(px, py);
                r + g + b > 300 && b > 100
            })
            .count()
    };
    let card = [cover(s, 0.168), cover(s, 1.5)];
    let green = |s: &mut Studio, t: f32| {
        let a = alert(s, Tipo::Scaricato, t);
        points(&a.p, around(alert_icon(&a.p, Tipo::Scaricato), 16.0))
            .filter(|&(x, y)| {
                let [r, g, b] = a.p.colour(x, y);
                g > r + 30 && g > b + 10
            })
            .count()
    };
    let done = [green(s, 0.4), green(s, 1.5)];
    let flash = [0.02, 1.0].map(|t| {
        let a = s.shot(
            Shown::default(),
            |d| {
                feed::alert(
                    d,
                    view::Alert {
                        id: 1,
                        icon: "image".into(),
                        title: "Screenshot taken".into(),
                        detail: "On the clipboard · click to save".into(),
                        seconds: 8.0,
                        clickable: true,
                        picture: Some(thumbnail(120)),
                        kind: view::AlertKind::Screenshot,
                        ..Default::default()
                    },
                );
            },
            move |m| m.hud_eta = t,
        );
        let (sx, cy) = place(&a.p);
        a.p.light(Pixels::at(sx + 36.0), Pixels::at(cy))
    });
    s.check(
        "G96",
        format!(
            "a cover flips like a card {card:?}, a download's ring closes into a tick {done:?}, a screenshot flashes {flash:?}"
        ),
        card[0] * 5 < card[1] * 2 && card[1] > 40 && done[0] < 20 && done[1] > 150
            && flash[0] > flash[1] + 40,
    );
}

fn banner_note(
    s: &mut Studio,
    t: f32,
    (title, body): (&'static str, &'static str),
    count: u32,
    hover: bool,
) -> Shot {
    s.shot(
        Shown::default(),
        move |d| {
            banner(d);
            let n = &mut d.notifications.items[0];
            (n.title, n.body) = (title.into(), body.into());
        },
        move |m| {
            m.hud_eta = t;
            m.raffica = count;
            if hover {
                m.hover[HitId::NotifPopupDismiss as usize] = 1.0;
            }
        },
    )
}

fn banner_and_timer(s: &mut Studio) {
    let words = [
        ("Alex", "Tonight"),
        ("Alex", "WWWWWWWWWWWW"),
        ("WWWWWW", "Tonight"),
    ];
    let [early, early_body, early_title] = words.map(|w| banner_note(s, 0.13, w, 1, false));
    let [late, late_body, _] = words.map(|w| banner_note(s, 1.0, w, 1, false));
    let (sx, cy) = place(&late.p);
    let right = p_right(&late.p, cy);
    let body = [sx + 60.0, cy - 5.0, right - 20.0, cy + 26.0];
    let title = [sx + 60.0, cy - 25.0, right - 62.0, cy - 7.0];
    let lines = [
        differ(&early.p, &early_title.p, title, 12),
        differ(&early.p, &early_body.p, body, 6),
        differ(&late.p, &late_body.p, body, 12),
    ];
    let icon = [sx + 15.0, cy - 21.0, sx + 57.0, cy + 21.0];
    let popped = differ(
        &banner_note(s, 0.065, words[0], 1, false).p,
        &late.p,
        icon,
        24,
    );
    let many = banner_note(s, 1.0, words[0], 3, false);
    let badge = differ(&many.p, &late.p, around((sx + 55.0, cy - 18.0), 10.0), 24);
    let under = banner_note(s, 1.0, words[0], 1, true);
    let cross = differ(
        &under.p,
        &late.p,
        around((right - 26.0, cy - 16.0), 9.0),
        24,
    );
    s.check(
        "G95 A11 A12 A13",
        format!(
            "the icon pops ({popped}), title then body slide in {lines:?}, a count ({badge}) and a cross on hover ({cross})"
        ),
        popped > 200 && lines[0] > 20 && lines[1] == 0 && lines[2] > 40 && badge > 40 && cross > 20,
    );

    // The timer's icon pulses: at its largest and smallest
    let pulse = [0.4909, 1.4726].map(|phase| {
        let a = s.shot(
            Shown::default(),
            |d| d.timer.finished_seq += 1,
            move |m| {
                m.phase = phase;
                m.bell_ring_t = 1.0;
            },
        );
        let (sx, cy) = place(&a.p);
        ink(&a.p, around((sx + 24.0, cy), 12.0)).len()
    });
    s.check(
        "G94",
        format!("the finished timer's icon pulses ({pulse:?} pixels)"),
        pulse[0] * 100 > pulse[1] * 112,
    );
}

/// The right end of the drop-down on a row, in DIP.
fn p_right(p: &Pixels, y: f32) -> f32 {
    p.span(Pixels::at(y)).1 as f32 / SCALE
}

/// A working agent and a finished one.
fn crew(d: &mut AppData, first: &str, second: &str, one: &str, two: &str) {
    feed::agents(
        d,
        vec![
            agent(first, AgentState::Working, one, 754),
            agent(second, AgentState::Done, two, 90),
        ],
    );
}

fn bubbles_move(s: &mut Studio) {
    let usual = |d: &mut AppData| crew(d, "Claude", "Gemini", "Settings", "Landing page");
    let rest = s.shot(Shown::default(), usual, |_| {});
    let pill = pill_run(&rest.p, 25.0);
    let right: Vec<(f32, f32)> = runs(&rest.p, 25.0)
        .into_iter()
        .filter(|r| r.0 > pill.1)
        .map(|(a, b)| ((a + b) * 0.5 - pill.1, b - a))
        .collect();
    s.check(
        "G102",
        format!("the bubbles rest 26 and 69 DIP out, 36 wide: {right:?}"),
        right.len() == 2
            && right
                .iter()
                .zip([26.0, 69.0])
                .all(|(&(c, w), at)| (c - at).abs() <= 1.5 && (w - 36.0).abs() <= 1.5),
    );

    // Budding out, the nearer one hangs by a neck across the gap, which it then leaves. The farther one rests in place:
    // hidden inside the pill it would swell its edge.
    let bud = |s: &mut Studio, t: f32| {
        s.shot(Shown::default(), usual, move |m| {
            for b in &mut m.bolle {
                let t = if b.posto.pos < 0.5 { t } else { 1.0 };
                b.t.snap(t);
            }
        })
    };
    let (neck, apart) = (bud(s, 0.85), bud(s, 1.0));
    let gap = |a: &Shot| {
        a.p.solid(
            Pixels::at(pill_run(&apart.p, 25.0).1 + 1.5),
            Pixels::at(25.0),
        )
    };
    let joined = [gap(&neck), gap(&apart)];
    let along = [runs(&neck.p, 25.0), runs(&apart.p, 25.0)];
    s.check(
        "G103",
        format!("a budding bubble hangs by a neck, then snaps off ({joined:?}, {along:?})"),
        joined == [true, false],
    );

    let shows = |s: &mut Studio, t: f32| {
        let logos = |s: &mut Studio, a: &'static str, b: &'static str| {
            s.shot(
                Shown::default(),
                move |d| crew(d, a, b, "Settings", "Landing page"),
                move |m| {
                    for bubble in &mut m.bolle {
                        bubble.t.snap(t);
                    }
                },
            )
        };
        let base = logos(s, "Claude", "Gemini");
        let area = [pill.1 + 1.0, 7.0, pill.1 + 60.0, 43.0];
        [("Copilot", "Gemini"), ("Claude", "Copilot")]
            .map(|(a, b)| differ(&base.p, &logos(s, a, b).p, area, 24))
    };
    let (half, most) = (shows(s, 0.5), shows(s, 0.8));
    s.check(
        "G106",
        format!("halfway out only the nearer bubble shows its logo {half:?}, later both {most:?}"),
        half.iter().filter(|&&n| n > 15).count() == 1 && most.iter().all(|&n| n > 15),
    );

    // Waiting (said already, so no card), downloading, working and finished: all but the last move with time
    let many = |d: &mut AppData| {
        let waiting = view::Agent {
            quiet: true,
            ..agent("Codex", AgentState::Waiting, "Checkout", 754)
        };
        feed::agents(
            d,
            vec![
                agent("Claude", AgentState::Working, "Settings", 754),
                agent("Gemini", AgentState::Done, "Landing page", 90),
                waiting,
            ],
        );
        d.scarichi = vec![download("holiday-photos.zip", 184)];
    };
    let [a, b] =
        [1.122, 3.366].map(|phase| s.shot(Shown::default(), many, move |m| m.phase = phase));
    let bubbles: Vec<(f32, f32)> = runs(&a.p, 25.0)
        .into_iter()
        .filter(|r| !(r.0 < CX && r.1 > CX))
        .collect();
    let changed: Vec<usize> = bubbles
        .iter()
        .map(|&(l, r)| differ(&a.p, &b.p, [l, 7.0, r, 43.0], 16))
        .collect();
    s.check(
        "G107 G108",
        format!("the download and the working agent spin, the waiting one breathes: {changed:?}"),
        changed.len() == 4 && changed.iter().filter(|&&n| n > 10).count() == 3,
    );

    let told = |s: &mut Studio, one: &'static str, two: &'static str, hover: bool| {
        s.shot(
            Shown::default(),
            move |d| crew(d, "Claude", "Gemini", one, two),
            move |m| {
                if hover {
                    m.hover[HitId::BOLLE[0] as usize] = 1.0;
                }
            },
        )
    };
    let [under, away] = [true, false].map(|hover| {
        let base = told(s, "Settings", "Landing page", hover);
        let area = [CX - 100.0, 9.0, CX + 100.0, 41.0];
        [("Checkout", "Landing page"), ("Settings", "Tests")]
            .map(|(a, b)| differ(&base.p, &told(s, a, b, hover).p, area, 30))
    });
    s.check(
        "G111",
        format!(
            "the pill tells the pointed bubble {under:?}, and nothing of them otherwise {away:?}"
        ),
        under.iter().filter(|&&n| n > 20).count() == 1 && away == [0, 0],
    );
}

/// A cover whose top left quarter is one colour and bottom right another.
fn cover_art(id: u64, first: [u8; 3], second: [u8; 3]) -> AlbumArt {
    let n = 32u32;
    let pixels = (0..n * n)
        .flat_map(|i| {
            let (x, y) = (i % n, i / n);
            let c = match (x < n / 2, y < n / 2) {
                (true, true) => first,
                (false, false) => second,
                _ => [0; 3],
            };
            [c[2], c[1], c[0], 255]
        })
        .collect();
    AlbumArt {
        id,
        width: n,
        height: n,
        bgra_premul: Arc::new(pixels),
    }
}

fn glass_itself(s: &mut Studio) {
    let neck = [0.15, 0.9, 1.0].map(|t| {
        let a = s.shot(Shown::default(), |_| {}, move |m| m.drop_neck_t = t);
        a.p.solid(Pixels::at(CX), Pixels::at(3.5))
    });
    s.check(
        "G31",
        format!("a falling drop's neck reaches the edge, then lets go ({neck:?})"),
        neck == [true, false, false],
    );

    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    let lit = |s: &mut Studio, art: AlbumArt, phase: f32| {
        s.shot(
            Shown::default(),
            move |d| d.media.album_art = Some(art),
            move |m| {
                m.w.snap(360.0);
                m.h.snap(36.0);
                m.phase = phase;
            },
        )
    };
    let first = lit(s, cover_art(101, red, blue), 0.0);
    let means = s.renderer.copertina.as_ref().map(|c| (c.tl, c.br));
    let second = lit(s, cover_art(102, blue, red), 0.0);
    let warmth = |a: &Shot, x: f32| {
        let row: Vec<i32> = points(&a.p, [x - 25.0, 37.5, x + 25.0, 40.5])
            .map(|(x, y)| {
                let [r, _, b] = a.p.colour(x, y);
                r - b
            })
            .collect();
        row.iter().sum::<i32>() / row.len().max(1) as i32
    };
    let lobes = [&first, &second].map(|a| warmth(a, CX - 115.0) - warmth(a, CX + 115.0));
    let later = lit(s, cover_art(101, red, blue), 7.0);
    let drift = differ(&first.p, &later.p, [CX - 170.0, 36.0, CX + 170.0, 41.0], 0);
    s.check(
        "G43",
        format!("the cover's colours glow left and right {lobes:?} and drift ({drift} pixels)"),
        lobes[0] >= lobes[1] + 6 && drift > 20,
    );
    s.check(
        "G44",
        format!("they are the means of its top left and bottom right quarters {means:?}"),
        means.is_some_and(|(a, b)| a[0] > 240 && a[2] < 15 && b[2] > 240 && b[0] < 15),
    );

    let head = |s: &mut Studio, clock: &'static str, wide: f32| {
        s.shot(
            page_of(ActiveTab::Casa),
            move |d| d.clock_hhmm = clock.into(),
            move |m| m.w.snap(wide),
        )
    };
    let from_middle = [552.0, 386.4].map(|w| {
        let (a, b) = (head(s, "21:47", w), head(s, "08:08", w));
        points(&a.p, [0.0, 8.0, CX, 52.0])
            .filter(|&(x, y)| differs(&a.p, &b.p, x, y, 12))
            .map(|p| p.0)
            .min()
            .map_or(0.0, |x| CX - x as f32 / SCALE)
    });
    let ratio = from_middle[1] / from_middle[0].max(1.0);
    s.check(
        "G79",
        format!("at 70% of its width the panel's words are {ratio:.2} as far from the middle"),
        (0.66..=0.74).contains(&ratio),
    );

    let [a, b] = [ActiveTab::Casa, ActiveTab::ControlCenter]
        .map(|tab| s.shot(page_of(tab), |_| {}, |m| m.h.snap(100.0)));
    let near_glass = |x: usize, y: usize| {
        (x.saturating_sub(2)..x + 3).any(|x| (y.saturating_sub(2)..y + 3).any(|y| a.p.solid(x, y)))
    };
    let (mut inside, mut outside) = (0, 0);
    for (x, y) in points(&a.p, [2.0, 0.0, CANVAS_W - 2.0, CANVAS_H - 2.0]) {
        if differs(&a.p, &b.p, x, y, 12) {
            if near_glass(x, y) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    s.check(
        "G49",
        format!(
            "content is cut by the shape as it changes ({inside} pixels inside, {outside} out)"
        ),
        inside > 200 && outside == 0,
    );
}

fn word(d: &mut AppData, text: &str) {
    d.pillola = vec![vec![Pezzo {
        cosa: Cosa::Testo(text.into()),
        corpo: 14.5,
        tinta: [255; 3],
        alfa: 1.0,
        prima: 0.0,
    }]];
}

/// The pill's content leaving as the panel opens or an alert comes.
fn crossfades(s: &mut Studio) {
    let area = [CX - 150.0, 12.0, CX + 150.0, 40.0];
    let moments = [0.0, 0.21, 0.5].map(|reveal| {
        let [a, b] = ["AAAAAAAA", "MMMMMMMM"].map(|w| {
            s.shot(
                Shown::default(),
                move |d| word(d, w),
                move |m| {
                    m.w.snap(360.0);
                    m.rivela.snap(reveal);
                },
            )
        });
        let changed: Vec<_> = points(&a.p, area)
            .filter(|&(x, y)| differs(&a.p, &b.p, x, y, 12))
            .collect();
        let left = changed.iter().map(|p| p.0).min().unwrap_or(0);
        let strongest = changed
            .iter()
            .map(|&(x, y)| (a.p.light(x, y) - b.p.light(x, y)).abs())
            .max()
            .unwrap_or(0);
        (changed.len(), left, strongest)
    });
    let [(n0, x0, s0), (n21, x21, s21), (n50, ..)] = moments;
    s.check(
        "G129 G50",
        format!("the pill fades, blurs and grows out as the panel opens {moments:?}"),
        n0 > 50 && n21 > 0 && x21 < x0 && s21 < s0 && n50 == 0,
    );

    let alerted = |s: &mut Studio, t: f32, text: &'static str, title: &'static str| {
        s.shot(
            Shown::default(),
            move |d| {
                word(d, text);
                drop_down(d, Tipo::Disco, title, "Detail");
            },
            move |m| {
                m.hud_t.snap(t);
                m.w.snap(300.0);
                m.h.snap(54.0);
            },
        )
    };
    let [early, late] = [0.3, 0.8].map(|t| {
        let base = alerted(s, t, "AAAAAAAA", "iiiiiiii");
        [
            differ(&base.p, &alerted(s, t, "MMMMMMMM", "iiiiiiii").p, area, 12),
            differ(&base.p, &alerted(s, t, "AAAAAAAA", "WWWWWWWW").p, area, 12),
        ]
    });
    s.check(
        "G130",
        format!("pill to alert: [pill, alert] pixels at 0.3 {early:?}, at 0.8 {late:?}"),
        early[0] > 30 && early[1] == 0 && late[0] == 0 && late[1] > 30,
    );
}

/// No tab, clock nor item on the pill, and music paused.
fn bare(d: &mut AppData) {
    music(d, false);
    d.media.playing = false;
    (d.clock_hhmm, d.date_short) = (String::new(), String::new());
    d.picks.clear();
    d.pillola.clear();
}

/// The run of the selected tab's pill along a row above the icons.
fn tab_pill(a: &Shot) -> (f32, f32) {
    let (from, to) = TABS
        .iter()
        .filter_map(|&t| a.zone(t))
        .fold((CX, CX), |(f, t), [l, _, r, _]| (f.min(l), t.max(r)));
    let y = Pixels::at(22.0);
    let xs = Pixels::at(from - 3.0)..Pixels::at(to + 3.0);
    let low = xs.clone().map(|x| a.p.light(x, y)).min().unwrap_or(0);
    let high = xs.clone().map(|x| a.p.light(x, y)).max().unwrap_or(0);
    let cut = (low + high) / 2;
    let (mut best, mut run) = ((0, 0), None);
    for x in xs {
        if a.p.light(x, y) > cut {
            let start = *run.get_or_insert(x);
            if x + 1 - start > best.1 - best.0 {
                best = (start, x + 1);
            }
        } else {
            run = None;
        }
    }
    (best.0 as f32 / SCALE, best.1 as f32 / SCALE)
}

/// The header: tabs, bell, gear and pin, and the notifications in the panel.
fn header(s: &mut Studio) {
    let tabs_with = |s: &mut Studio, fewer: bool| {
        s.shot(
            page_of(ActiveTab::Casa),
            move |d| {
                if fewer {
                    (d.config.schede.media, d.config.schede.timer) = (false, false);
                }
            },
            |_| {},
        )
    };
    let read = |a: &Shot| {
        let widths: Vec<f32> = TABS
            .iter()
            .skip(1)
            .filter_map(|&t| a.zone(t))
            .map(|[l, _, r, _]| r - l)
            .collect();
        let casa = a.zone(HitId::TabCasa).map_or(0.0, |[l, _, r, _]| r - l);
        let bell = a
            .zones
            .iter()
            .find(|z| {
                z.id == HitId::NotifBellToggle && (z.rect.right - z.rect.left - 34.0).abs() < 0.5
            })
            .map_or(0.0, |z| z.rect.left);
        let end = TABS
            .iter()
            .filter_map(|&t| a.zone(t))
            .fold(0.0f32, |e, [_, _, r, _]| e.max(r));
        (widths, casa, (bell + end) * 0.5)
    };
    let (all, fewer) = (tabs_with(s, false), tabs_with(s, true));
    let ((closed, casa, middle), (fewer_closed, _, fewer_middle)) = (read(&all), read(&fewer));
    let equal = |w: &[f32]| w.iter().all(|x| (x - w[0]).abs() < 0.1);
    let used = s.shot(
        page_of(ActiveTab::Casa),
        |d| usage(d, &[("Claude", "", 91.0, 97.0)]),
        |_| {},
    );
    let agents = [&all, &used].map(|a| a.zone(HitId::TabAgenti).is_some());
    s.check(
        "G117 G118",
        format!(
            "closed tabs {closed:?}, the open one {casa}; with Media and Timer off {fewer_closed:?}; the middle at {middle} and {fewer_middle}; the Agents tab without and with data {agents:?}"
        ),
        all.zone(HitId::TabMedia).is_some()
            && agents == [false, true]
            && fewer.zone(HitId::TabMedia).is_none()
            && fewer.zone(HitId::TabTimer).is_none()
            && !closed.is_empty()
            && equal(&closed)
            && equal(&fewer_closed)
            && casa > closed[0] + 20.0
            && fewer_closed.first() >= closed.first()
            && (middle - CX).abs() < 10.0
            && (fewer_middle - CX).abs() < 10.0,
    );

    let tabbed = |s: &mut Studio, pos: f32, vel: f32| {
        s.shot(
            page_of(ActiveTab::Media),
            |d| music(d, false),
            move |m| {
                m.tab_x.pos = pos;
                m.tab_x.vel = vel;
            },
        )
    };
    let [one, between, two, fast] =
        [(1.0, 0.0), (1.5, 0.0), (2.0, 0.0), (1.5, 10.0)].map(|(p, v)| tab_pill(&tabbed(s, p, v)));
    let middle = |r: (f32, f32)| (r.0 + r.1) * 0.5;
    let stretch = (fast.1 - fast.0) - (between.1 - between.0);
    s.check(
        "G119",
        format!(
            "the tab's pill slides {:.1}, {:.1}, {:.1} and stretches by {stretch} DIP at speed",
            middle(one),
            middle(between),
            middle(two)
        ),
        stretch >= 8.0 && middle(one) < middle(between) && middle(between) < middle(two),
    );

    let icon = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].map(|(hover, press)| {
        let a = s.shot(
            page_of(ActiveTab::Media),
            |d| music(d, false),
            move |m| {
                m.hover[HitId::TabTimer as usize] = hover;
                m.press[HitId::TabTimer as usize] = press;
            },
        );
        ink(&a.p, around(a.middle(HitId::TabTimer), 11.0)).len()
    });
    s.check(
        "G119",
        format!("a tab's icon grows under the pointer and shrinks pressed {icon:?}"),
        icon[1] > icon[0] && icon[2] < icon[0],
    );

    let [resting, turned] = [0.0, 1.0].map(|hover| {
        s.shot(
            page_of(ActiveTab::Casa),
            |_| {},
            move |m| {
                m.hover[HitId::Ingranaggio as usize] = hover;
            },
        )
    });
    let at = resting.middle(HitId::Ingranaggio);
    let angle = turn(
        &ink(&resting.p, around(at, 12.0)),
        &ink(&turned.p, around(at, 12.0)),
        at,
    );
    let pinned = [false, true].map(|on| {
        let a = s.shot(
            page_of(ActiveTab::Casa),
            move |d| d.config.pinned = on,
            |_| {},
        );
        points(&a.p, around(a.middle(HitId::PinToggle), 10.0))
            .filter(|&(x, y)| {
                let [r, _, b] = a.p.colour(x, y);
                b - r > 40 && b > 150
            })
            .count()
    });
    s.check(
        "G120",
        format!(
            "the gear turns {angle:.2} rad under the pointer, and the pin lights when on {pinned:?}"
        ),
        (0.36..=0.68).contains(&angle.abs()) && pinned[0] < 5 && pinned[1] > 15,
    );

    // The temperatures the app sends, each in its tint: the GPU's above the CPU's
    let warm = s.shot(
        page_of(ActiveTab::Casa),
        |d| {
            let heat = |label, value: &str, tint| beekeeper_core::panel::Heat {
                label,
                value: value.into(),
                tint,
            };
            d.heat = Some([
                heat("GPU", "52°", [60, 120, 255]),
                heat("CPU", "91°", [255, 60, 60]),
            ]);
        },
        |_| {},
    );
    let (gear, cy) = warm.middle(HitId::Ingranaggio);
    let tinted = |top: f32, bottom: f32| {
        let (mut red, mut blue) = (0, 0);
        for (x, y) in points(&warm.p, [gear - 72.0, top, gear - 18.0, bottom]) {
            let [r, _, b] = warm.p.colour(x, y);
            if r - b > 80 {
                red += 1;
            } else if b - r > 80 {
                blue += 1;
            }
        }
        (red, blue)
    };
    let (above, below) = (tinted(cy - 16.0, cy - 1.0), tinted(cy + 1.0, cy + 16.0));
    s.check(
        "G120",
        format!(
            "GPU over CPU temperature, each in its heat's tint (red and blue pixels above {above:?}, below {below:?})"
        ),
        above.0 == 0 && above.1 > 8 && below.0 > 8 && below.1 == 0,
    );

    notifications_page(s);
}

fn notifications_page(s: &mut Studio) {
    let page = |s: &mut Studio, nf: f32| {
        s.shot(
            page_of(ActiveTab::Media),
            |d| music(d, false),
            move |m| m.notif_panel_t.snap(nf),
        )
    };
    let list = |s: &mut Studio, nf: f32, items: bool| {
        s.shot(
            Shown {
                page: Some(ActiveTab::Media),
                notif: true,
            },
            move |d| {
                music(d, false);
                if items {
                    d.notifications.items = vec![
                        message(1, "Discord", "Alex", "Hello", true),
                        message(2, "Discord", "Sam", "Later", true),
                    ];
                }
            },
            move |m| m.notif_panel_t.snap(nf),
        )
    };
    let (usual, open) = (page(s, 0.0), list(s, 1.0, false));
    let bell = |a: &Shot| {
        let z = a.zones.iter().find(|z| {
            z.id == HitId::NotifBellToggle && (z.rect.right - z.rect.left - 34.0).abs() < 0.5
        });
        z.map_or(0, |z| {
            let x = (z.rect.left + z.rect.right) * 0.5 - 11.0;
            let y = (z.rect.top + z.rect.bottom) * 0.5;
            a.p.light(Pixels::at(x), Pixels::at(y))
        })
    };
    let tab = |a: &Shot| {
        a.p.light(Pixels::at(a.middle(HitId::TabMedia).0), Pixels::at(22.0))
    };
    let lit = [bell(&open) - bell(&usual), tab(&usual) - tab(&open)];
    let cover_top = |a: &Shot| {
        (Pixels::at(50.0)..Pixels::at(75.0))
            .find(|&y| {
                let [r, g, _] = a.p.colour(Pixels::at(130.0), y);
                r - g > 40
            })
            .map_or(0.0, |y| y as f32 / SCALE)
    };
    let lifted = cover_top(&usual) - cover_top(&page(s, 0.2));
    let top = |s: &mut Studio, nf: f32| {
        let (full, empty) = (list(s, nf, true), list(s, nf, false));
        points(&full.p, [100.0, 50.0, 580.0, 160.0])
            .filter(|&(x, y)| differs(&full.p, &empty.p, x, y, 12))
            .map(|p| p.1)
            .min()
            .map_or(0.0, |y| y as f32 / SCALE)
    };
    let rises = top(s, 0.7) - top(s, 1.0);
    // Halfway in, the tabs' own words and pictures have gone
    let pages_differ = |s: &mut Studio, nf: f32| {
        let [a, b] = [ActiveTab::Media, ActiveTab::Casa].map(|tab| {
            s.shot(
                Shown {
                    page: Some(tab),
                    notif: true,
                },
                |d| music(d, false),
                move |m| m.notif_panel_t.snap(nf),
            )
        });
        differ(&a.p, &b.p, [96.0, 56.0, 584.0, 160.0], 24)
    };
    let (halfway, before) = (pages_differ(s, 0.47), pages_differ(s, 0.0));
    s.check(
        "G121 A25",
        format!(
            "the notifications light the bell and no tab {lit:?}, the page lifts {lifted} DIP and the list rises {rises} DIP; halfway the pages differ by {halfway}, before {before}"
        ),
        lit[0] >= 8 && lit[1] >= 15 && lifted >= 1.0 && rises >= 2.0 && halfway * 20 < before,
    );
}

fn controls(s: &mut Studio, pin: impl Fn(&mut MotionState)) -> Shot {
    s.shot(page_of(ActiveTab::ControlCenter), |_| {}, pin)
}

/// The Controls page: round buttons, the tiles coming one after the other, their gestures, and the mixer.
fn controls_page(s: &mut Studio) {
    let edge = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].map(|(hover, press)| {
        let a = controls(s, move |m| {
            m.hover[HitId::CcMixerToggle as usize] = hover;
            m.press[HitId::CcMixerToggle as usize] = press;
        });
        let (x, y) = a.middle(HitId::CcMixerToggle);
        let x = Pixels::at(x);
        let tile = a.p.light(x, Pixels::at(y - 20.0));
        (Pixels::at(y - 20.0)..Pixels::at(y))
            .find(|&y| a.p.light(x, y) > tile + 8)
            .unwrap_or(0)
    });
    s.check(
        "G125",
        format!("a round button grows under the pointer and shrinks pressed (top at {edge:?} px)"),
        edge[1] < edge[0] && edge[2] > edge[0],
    );

    let [none, some, all] = [0.0, 0.2, 1.0].map(|p| {
        controls(s, move |m| {
            m.prev_tab = ActiveTab::ControlCenter;
            m.tab_trans_t.snap(p);
        })
    });
    let (volume, device) = ([90.0, 61.0, 312.0, 105.0], [90.0, 179.0, 312.0, 223.0]);
    let cascade = [
        differ(&some.p, &none.p, volume, 12),
        differ(&some.p, &none.p, device, 12),
        differ(&all.p, &none.p, device, 12),
    ];
    s.check(
        "G126",
        format!("early on only the first tiles are in, and the later ones follow {cascade:?}"),
        cascade[0] > 200 && cascade[1] < 20 && cascade[2] > 200,
    );

    gestures(s);

    let [shut, sliding, half] = [0.0, 0.2, 0.5].map(|mx| controls(s, move |m| m.mixer_t.snap(mx)));
    let edge = |a: &Shot| a.p.light(Pixels::at(86.5), Pixels::at(83.0));
    let slid = edge(&sliding) - edge(&shut);
    let came = differ(&half.p, &shut.p, [330.0, 60.0, 598.0, 225.0], 12);
    let [system, programs] = [0.0, 0.5].map(|p| {
        s.shot(
            page_of(ActiveTab::Monitor),
            |_| {},
            move |m| m.proc_t.snap(p),
        )
    });
    let processes = differ(&system.p, &programs.p, [100.0, 62.0, 590.0, 230.0], 12);
    s.check(
        "G131",
        format!("sub-pages slide and fade across: the mixer {slid} {came}, programs {processes}"),
        slid >= 5 && came > 200 && processes > 300,
    );
}

/// The toggle tiles fill when on, each with its own gesture.
fn gestures(s: &mut Studio) {
    let night = |s: &mut Studio, v: f32| controls(s, move |m| m.interruttori[0].snap(v));
    let (off, on) = (night(s, 0.0), night(s, 1.0));
    let blue = |a: &Shot| a.p.colour(Pixels::at(592.0), Pixels::at(72.0))[2];
    let fill = blue(&on) - blue(&off);
    let icon = |a: &Shot, i: usize| {
        let at = (351.0 + 142.0 * (i % 2) as f32, 83.0 + 59.0 * (i / 2) as f32);
        (ink(&a.p, around(at, 13.0)), at)
    };
    let (moon, at) = icon(&off, 1);
    let moon = turn(&moon, &icon(&night(s, 0.9), 1).0, at);
    let bell = |s: &mut Studio, v: f32| controls(s, move |m| m.interruttori[1].snap(v));
    let (still, ringing) = (bell(s, 0.0), bell(s, 1.0 / 6.0));
    let (ink_still, at) = icon(&still, 2);
    let wiggle = turn(&ink_still, &icon(&ringing, 2).0, at);
    let eye = [0.5, 1.0].map(|v| {
        let a = controls(s, move |m| m.interruttori[2].snap(v));
        size(&icon(&a, 3).0).1
    });
    let mic = [0.52, 1.0].map(|v| {
        let a = controls(s, move |m| m.mic_on.snap(v));
        size(&icon(&a, 0).0).1
    });
    let snip = [0.0, 1.0].map(|v| {
        let a = controls(s, move |m| m.press[HitId::ActSnip as usize] = v);
        icon(&a, 4).0.len()
    });
    s.check(
        "G132",
        format!(
            "a tile lit fills ({fill}), the moon turns {moon:.2}, the bell wiggles {wiggle:.2}, the eye blinks {eye:?}, the microphone pops {mic:?}, the snip shrinks pressed {snip:?}"
        ),
        fill >= 12
            && (0.3..=0.7).contains(&moon)
            && (0.12..=0.4).contains(&wiggle)
            && eye[0] < eye[1] * 0.8
            && mic[0] > mic[1] * 1.1
            && snip[1] * 10 < snip[0] * 8,
    );
}

/// The Media, Timer and Shelf pages.
fn other_pages(s: &mut Studio) {
    let media = |s: &mut Studio, pin: &dyn Fn(&mut MotionState)| {
        s.shot(page_of(ActiveTab::Media), |d| music(d, false), pin)
    };
    let cover = [0.0, 1.0].map(|p| {
        let a = media(s, &move |m: &mut MotionState| m.play.snap(p));
        points(&a.p, [80.0, 100.5, 180.0, 101.5])
            .filter(|&(x, y)| {
                let [r, g, b] = a.p.colour(x, y);
                r + g + b > 330 && b > 100
            })
            .count()
    });
    let morph = [0.0, 0.5, 1.0].map(|p| {
        let a = media(s, &move |m: &mut MotionState| m.play.snap(p));
        bright(&a.p, around(a.middle(HitId::MediaPlayPause), 14.0), 170).len()
    });
    let nudge = [0.0, 1.0].map(|p| {
        let a = media(s, &move |m: &mut MotionState| {
            m.press[HitId::MediaNext as usize] = p;
        });
        centre(&bright(&a.p, around(a.middle(HitId::MediaNext), 18.0), 150)).0
    });
    let by = nudge[1] - nudge[0];
    s.check(
        "G133",
        format!(
            "paused the cover shrinks {cover:?}, play and pause cross-fade {morph:?}, skip nudges {by:.1} DIP"
        ),
        cover[1] >= cover[0] + 8 && morph[1] * 2 < morph[0].min(morph[2]) && by >= 2.5,
    );

    let timer = |s: &mut Studio, running: bool, shake: f32| {
        s.shot(
            page_of(ActiveTab::Timer),
            move |d| {
                (d.timer.total_secs, d.timer.remaining_secs) = (1500, 1500);
                if running {
                    (d.timer.running, d.timer.remaining_secs) = (true, 1200);
                }
            },
            move |m| m.scossa = shake,
        )
    };
    let (stopped, running) = (timer(s, false, 1.0), timer(s, true, 1.0));
    let dot = |a: &Shot| {
        a.p.light(Pixels::at(235.0), Pixels::at(142.0))
            - a.p.light(Pixels::at(231.0), Pixels::at(142.0))
    };
    let dots = [dot(&stopped), dot(&running)];
    let left = |a: &Shot| a.zone(HitId::TimerScrivi).map_or(0.0, |z| z[0]);
    let shaken = left(&timer(s, false, 0.0375)) - left(&stopped);
    s.check(
        "G134",
        format!(
            "12 dots only while stopped {dots:?}, and a bad time shakes the field {shaken:.1} DIP"
        ),
        dots[0] >= 15 && dots[1] < 8 && (3.0..=6.0).contains(&shaken),
    );

    let shelf = |s: &mut Studio, over: f32, phase: f32| {
        s.shot(
            page_of(ActiveTab::File),
            |_| {},
            move |m| {
                m.rilascio.snap(over);
                m.phase = phase;
            },
        )
    };
    let (empty, held, later) = (shelf(s, 0.0, 0.0), shelf(s, 1.0, 0.0), shelf(s, 1.0, 0.6));
    let strip = [150.0, 51.0, 540.0, 58.0];
    let blue = |a: &Shot| {
        points(&a.p, strip)
            .filter(|&(x, y)| {
                let [r, _, b] = a.p.colour(x, y);
                b > r + 60 && b > 150
            })
            .collect::<Vec<_>>()
    };
    let lit = blue(&held);
    let top = lit
        .iter()
        .map(|p| p.1)
        .min()
        .map_or(99.0, |y| y as f32 / SCALE);
    let dashes = [
        blue(&empty).len(),
        lit.len(),
        differ(&held.p, &later.p, strip, 25),
    ];
    let icon = differ(&held.p, &later.p, around((CX, 115.0), 22.0), 24);
    s.check(
        "G136",
        format!(
            "held files turn the dashes blue and march them {dashes:?}, the zone grows (top at {top}) and its icon bounces {icon}"
        ),
        dashes[0] == 0 && dashes[1] > 40 && dashes[2] > 20 && top <= 55.0 && icon > 30,
    );

    let reveal =
        |s: &mut Studio, r: f32| s.shot(page_of(ActiveTab::Media), bare, move |m| m.rivela.snap(r));
    let [nothing, half, whole] = [0.0, 0.5, 1.0].map(|r| reveal(s, r));
    let shown = |a: &Shot, area| {
        points(&a.p, area)
            .map(|(x, y)| (a.p.light(x, y) - nothing.p.light(x, y)).unsigned_abs() as u64)
            .sum::<u64>() as f32
    };
    let share = [[96.0, 62.0, 580.0, 112.0], [96.0, 170.0, 580.0, 232.0]]
        .map(|area| shown(&half, area) / shown(&whole, area).max(1.0));
    s.check(
        "G127",
        format!("the panel comes in from the top: halfway {share:?} of the top and bottom"),
        share[0] > 0.4 && share[1] < share[0] * 0.6,
    );

    let wave = |s: &mut Studio, t: f32| {
        s.shot(page_of(ActiveTab::Timer), bare, move |m| {
            m.prev_tab = ActiveTab::Media;
            m.tab_dir = 1.0;
            m.tab_trans_t.snap(t);
        })
    };
    let blank = s.shot(page_of(ActiveTab::Timer), bare, |m| m.rivela.snap(0.0));
    let (old, mid) = (wave(s, 0.0), wave(s, 0.35));
    let gone = [[90.0, 62.0, 170.0, 140.0], [440.0, 62.0, 598.0, 220.0]].map(|area| {
        differ(&mid.p, &old.p, area, 25) as f32 / differ(&old.p, &blank.p, area, 25).max(1) as f32
    });
    s.check(
        "G128 G26",
        format!(
            "a new tab's wave comes from its side first: changed {gone:?} on the left and right"
        ),
        gone[0] < 0.35 && gone[1] > 0.6,
    );
}

/// What a still picture cannot show of the toasts' drop-down and their list.
fn toasts_move(s: &mut Studio) {
    // Falling, a liquid neck ties it to the screen's edge, thinner as it goes
    let neck = [0.05, 0.3, 1.0].map(|t| {
        let a = s.shot(Shown::default(), banner, move |m| {
            m.top_y.pos = 30.0;
            m.drop_neck_t = t;
        });
        let (l, r) = pill_run(&a.p, 16.0);
        r - l
    });
    s.check(
        "A9",
        format!("a falling drop-down hangs from the screen's edge by a neck that thins: {neck:?}"),
        neck[0] > neck[1] + 6.0 && neck[1] > 4.0 && neck[2] == 0.0,
    );

    let [early, gone] =
        [0.15, 1.0].map(|t| s.shot(Shown::default(), banner, move |m| m.notif_wave_t = t));
    // The glow is the halo under the banner, strongest right of the middle, where the arrival wave's band pulses
    let (left, cy) = place(&gone.p);
    let (bottom, half) = (2.0 * cy - 7.0, (p_right(&gone.p, cy) - left) * 0.5);
    let halo = [-0.84, 0.84].map(|at| {
        let x = CX + at * half;
        points(&early.p, [x - 15.0, bottom + 2.0, x + 15.0, bottom + 12.0])
            .map(|(x, y)| {
                let (a, b) = (early.p.colour(x, y), gone.p.colour(x, y));
                a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<i32>()
            })
            .sum::<i32>()
    });
    s.check(
        "A10",
        format!("{halo:?} glow under a new toast, left and right: more where its wave passes"),
        halo[1] > 50_000 && halo[1] * 5 > halo[0] * 6,
    );

    let card = || vec![message(1, "Discord", "Alex", "Hello", true)];
    let (empty, rest) = (listed(s, Vec::new(), |_| {}), listed(s, card(), |_| {}));
    let hovered = listed(s, card(), |m| {
        m.pile.schede.iter_mut().for_each(|c| c.hov = 1.0);
    });
    let pressed = listed(s, card(), |m| m.press[HitId::NOTIFICA[0] as usize] = 1.0);
    let [l, t, r, b] = rest.zone(HitId::NOTIFICA[0]).unwrap_or_default();
    let cy = (t + b) * 0.5;
    let cross = differ(&rest.p, &hovered.p, around((r - 21.0, cy), 10.0), 24);
    let time = [r - 42.0, cy - 7.0, r - 34.0, cy + 7.0];
    let time = differ(&rest.p, &hovered.p, time, 24);
    let edge = [l + 0.5, cy - 8.0, l + 3.5, cy + 8.0];
    let [kept, shrunk] = [&rest, &pressed].map(|a| differ(&a.p, &empty.p, edge, 5));
    s.check(
        "A30",
        format!(
            "pointed at, a card's time gives way to an × ({cross}, {time}); pressed it shrinks ({kept}, {shrunk} at its edge)"
        ),
        cross > 30 && time > 5 && kept > 60 && shrunk < 20,
    );

    let many = |n: u64| {
        (1..=n)
            .map(|i| message(i, &format!("app{i}"), "Alex", "Hello", true))
            .collect::<Vec<_>>()
    };
    let (eight, one) = (listed(s, many(8), |_| {}), listed(s, many(1), |_| {}));
    let dragged = listed(s, many(8), |m| m.pile.tira(1, -40.0));
    let [_, t, r, _] = eight.top_card();
    let bar = [r + 7.0, t, r + 10.0, t + 40.0];
    let shown = differ(&eight.p, &one.p, bar, 12);
    let aside = differ(&dragged.p, &one.p, bar, 12);
    let clickable = eight
        .zones
        .iter()
        .filter(|z| HitId::NOTIFICA.contains(&z.id))
        .count();
    s.check(
        "A32",
        format!(
            "a long list has a scrollbar past its edge ({shown}), which steps aside while a card is dragged ({aside}); {clickable} take a click"
        ),
        shown > 100 && aside < 10 && (1..=5).contains(&clickable),
    );

    let [still, near, past, far] = [0.0, 60.0, 100.0, 250.0].map(|d| {
        listed(s, three_messages(), move |m| {
            // The top card of the list
            let top = m
                .pile
                .schede
                .iter()
                .min_by(|a, b| a.y.target.total_cmp(&b.y.target))
                .map(|c| c.n.id);
            if let Some(id) = top {
                m.pile.tira(id, d);
            }
        })
    });
    let [l, t, _, b] = still.top_card();
    let cy = (t + b) * 0.5;
    let trash = differ(&near.p, &empty.p, around((l + 24.0, cy), 9.0), 40);
    // Reddish, and redder than the bare glass there
    let red = |a: &Shot| {
        points(&a.p, around((l + 24.0, cy), 14.0))
            .filter(|&(x, y)| {
                let ([r, g, _], [r0, g0, _]) = (a.p.colour(x, y), empty.p.colour(x, y));
                r - g > 10 && (r - g) - (r0 - g0) > 20
            })
            .count()
    };
    let discs = [red(&near), red(&past)];
    // The card's app icon where it went, against the bare glass
    let icon = |a: &Shot, d: f32| {
        points(&a.p, [l + 9.0 + d, cy - 14.0, l + 41.0 + d, cy + 14.0])
            .map(|(x, y)| (a.p.light(x, y) - empty.p.light(x, y)).unsigned_abs())
            .sum::<u32>()
    };
    let (full, faded) = (icon(&past, 100.0), icon(&far, 250.0));
    s.check(
        "A34",
        format!(
            "a dragged card shows a trash in the gap ({trash}), a red disc once it would be thrown {discs:?}, and fades past 110 px ({faded} of {full})"
        ),
        trash > 20 && discs[0] < 20 && discs[1] > 200 && faded * 3 < full * 2,
    );
}

/// Listening, the glass swells and glows, and its lower edge ripples as loud as he speaks.
fn voice_moves(s: &mut Studio) {
    let idle = s.shot(Shown::default(), |_| {}, |_| {});
    let heard = |s: &mut Studio, level: f32| {
        s.shot(
            Shown::default(),
            |d| voice(d, VoiceState::Listening, "open youtube", None),
            move |m| {
                m.voce_t.snap(1.0);
                (m.livello, m.onde_voce) = (level, [level; 5]);
            },
        )
    };
    let (quiet, loud) = (heard(s, 0.0), heard(s, 1.0));
    let covered = |a: &Shot| {
        points(&a.p, [0.0, 0.0, CANVAS_W, CANVAS_H])
            .filter(|&(x, y)| a.p.solid(x, y))
            .count()
    };
    let (rest, listening) = (covered(&idle), covered(&quiet));
    let ripple = [-60.0, -30.0, 0.0, 30.0, 60.0].map(|dx| {
        let x = Pixels::at(CX + dx);
        (loud.p.bottom(x) as f32 - quiet.p.bottom(x) as f32) / SCALE
    });
    let below = [CX - 150.0, 40.0, CX + 150.0, 110.0];
    let glow = differ(&loud.p, &quiet.p, below, 6);
    s.check(
        "B1",
        format!(
            "listening, the glass swells from {rest} to {listening} pixels, its edge ripples {ripple:?} and glows ({glow})"
        ),
        listening > rest && ripple.iter().any(|r| r.abs() >= 2.0) && glow > 500,
    );

    // The answer said aloud: the pill again, and still listening for what comes next with a small wave
    let after = |s: &mut Studio, level: f32, said: bool| {
        s.shot(
            Shown::default(),
            move |d| {
                let answer = view::Answer {
                    id: "a".into(),
                    icon: "clock".into(),
                    title: "6:47 AM".into(),
                    detail: "Monday, 28 December · Tokyo".into(),
                    buttons: vec![button("copy", "Copy", Tone::Neutral)],
                    ..Default::default()
                };
                voice(d, VoiceState::Listening, "", Some(answer));
                d.detta = said.then(|| "a".into());
            },
            move |m| {
                (m.livello, m.onde_voce) = (level, [level; 5]);
            },
        )
    };
    let (panel, pill, waving) = (
        after(s, 0.0, false),
        after(s, 0.0, true),
        after(s, 1.0, true),
    );
    let deep = |a: &Shot| a.p.bottom(Pixels::at(CX)) as f32 / SCALE;
    let right = pill_run(&waving.p, 12.0).1;
    let wave = differ(
        &pill.p,
        &waving.p,
        [right - 30.0, 0.0, right - 2.0, 40.0],
        40,
    );
    s.check(
        "B19",
        format!(
            "{} deep once said, {} showing, {} idle; {wave} px of a small wave: the answer shrinks to the pill, \
             still listening",
            deep(&pill),
            deep(&panel),
            deep(&idle)
        ),
        deep(&panel) > deep(&pill) + 40.0 && (deep(&pill) - deep(&idle)).abs() < 6.0 && wave > 20,
    );
}

/// The notifications' list with `items`, held at `pin`.
fn listed(s: &mut Studio, items: Vec<NotificationItem>, pin: impl Fn(&mut MotionState)) -> Shot {
    s.shot(
        Shown {
            page: Some(ActiveTab::Casa),
            notif: true,
        },
        move |d| d.notifications.items = items,
        move |m| {
            m.notif_panel_t.snap(1.0);
            pin(m);
        },
    )
}

#[test]
fn the_glass_moves_as_it_should() {
    let _shared = crate::ALONE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (w, h) = ((CANVAS_W * SCALE) as u32, (CANVAS_H * SCALE) as u32);
    let (soft, picture) = frame(wall(w, h));
    let mut s = Studio {
        renderer: Renderer::new((96.0 * SCALE) as u32, 100, 100).expect("renderer"),
        wall: soft,
        frame: picture,
        lines: Vec::new(),
        failed: false,
    };
    alert_looks(&mut s);
    alert_gestures(&mut s);
    banner_and_timer(&mut s);
    bubbles_move(&mut s);
    glass_itself(&mut s);
    crossfades(&mut s);
    header(&mut s);
    controls_page(&mut s);
    other_pages(&mut s);
    toasts_move(&mut s);
    voice_moves(&mut s);

    let text = s.lines.join("\n");
    println!("{text}");
    if let Some(repo) = std::env::var_os("GITHUB_WORKSPACE") {
        let dir = PathBuf::from(repo).join("native-result");
        let _ = std::fs::create_dir_all(&dir);
        let name = if cfg!(debug_assertions) {
            "notch-moving.txt"
        } else {
            "notch-moving-release.txt"
        };
        let _ = std::fs::write(dir.join(name), &text);
    }
    assert!(!s.failed, "\n{text}");
}
