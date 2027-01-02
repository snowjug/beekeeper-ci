//! Misure e colori.
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

// Fixed logical DIP canvas (sized generously for outer drop shadow + buoyant elastic overshoot)
/// Larga abbastanza perché accanto a una pillola piena ci stiano due bolle per parte
pub const CANVAS_W: f32 = 688.0;
pub const CANVAS_H: f32 = 300.0;

// Morphing state target dimensions in DIPs
pub const COMPACT_IDLE_W: f32 = 284.0;
pub const COMPACT_IDLE_H: f32 = 36.0;

pub const COMPACT_MEDIA_W: f32 = 392.0;
pub const COMPACT_MEDIA_H: f32 = 44.0;

pub const HUD_PILL_W: f32 = 300.0;
pub const HUD_PILL_H: f32 = 42.0;

pub const NOTIF_BANNER_W: f32 = 408.0;
pub const NOTIF_BANNER_H: f32 = 74.0;

pub const EXPANDED_W: f32 = 552.0;
pub const EXPANDED_H: f32 = 238.0;

#[inline]
pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

/// Una sola tinta, il cielo (Sky in `tokens.css`); le altre sono tenui e compaiono solo quando vogliono dire qualcosa.
pub const ACCENTO: [u8; 3] = [91, 184, 255];
/// Il miele vuol dire «ti sento»: solo mentre si ascolta.
pub const MIELE: [u8; 3] = [255, 201, 77];
pub const VERDE: [u8; 3] = [140, 224, 186];
pub const ARANCIO: [u8; 3] = [255, 200, 128];
pub const GIALLO: [u8; 3] = [255, 226, 156];
pub const ROSSO: [u8; 3] = [255, 132, 122];
const CORALLO: [u8; 3] = [246, 128, 114];

/// Per scrivere sopra una tinta piena.
pub fn inchiostro(a: f32) -> D2D1_COLOR_F {
    rgba(11, 20, 38, a)
}

#[inline]
pub fn col(c: [u8; 3], a: f32) -> D2D1_COLOR_F {
    rgba(c[0], c[1], c[2], a)
}

#[inline]
pub fn bianco(a: f32) -> D2D1_COLOR_F {
    rgba(255, 255, 255, a)
}

/// Rende leggibile sul vetro il colore preso da una copertina o da un'app.
pub fn vivo(c: [u8; 3]) -> [u8; 3] {
    let m = c.iter().copied().max().unwrap_or(0).max(20) as f32;
    let k = (215.0 / m).max(1.0);
    c.map(|v| {
        let v = (v as f32 * k).min(255.0);
        (v + (255.0 - v) * 0.12) as u8
    })
}

/// I Ryzen lavorano più caldi di una scheda video.
pub fn colore_cpu(t: i32) -> [u8; 3] {
    colore_temperatura(t - 8)
}

pub fn colore_temperatura(t: i32) -> [u8; 3] {
    // Tinte tenui, che sul vetro non stonano: quasi bianco finché è fresca, poi sabbia, pesca e corallo
    sfuma(
        t,
        &[
            (36, [196, 220, 240]),
            (52, [226, 232, 234]),
            (64, [240, 218, 176]),
            (74, [244, 182, 128]),
            (84, CORALLO),
        ],
    )
}

/// Quanto si è consumato di una quota, da 0 a 100: verde, sabbia, pesca e corallo.
pub fn colore_quota(p: i32) -> [u8; 3] {
    sfuma(
        p,
        &[
            (0, VERDE),
            (45, [206, 228, 170]),
            (65, GIALLO),
            (82, [255, 184, 122]),
            (96, CORALLO),
        ],
    )
}

fn sfuma(t: i32, scala: &[(i32, [u8; 3])]) -> [u8; 3] {
    if t <= scala[0].0 {
        return scala[0].1;
    }
    for p in scala.windows(2) {
        let ((t0, a), (t1, b)) = (p[0], p[1]);
        if t <= t1 {
            let k = (t - t0) as f32 / (t1 - t0) as f32;
            return std::array::from_fn(|i| {
                (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8
            });
        }
    }
    scala[scala.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_colore_segue_la_temperatura() {
        // Un Ryzen lavora più caldo: otto gradi di più prima di cambiare colore
        assert_eq!(colore_cpu(60), colore_temperatura(52));
        assert_eq!(colore_temperatura(20), colore_temperatura(36));
        assert_eq!(colore_temperatura(99), CORALLO);
        // Nessuno scatto e nessun grado uguale al precedente lungo la scala
        for t in 37..=84 {
            let (a, b) = (colore_temperatura(t - 1), colore_temperatura(t));
            let d = (0..3)
                .map(|i| (a[i] as i32 - b[i] as i32).abs())
                .max()
                .unwrap();
            assert!((1..=20).contains(&d), "{t} gradi: salto {d}");
        }
        println!(
            "notch seen T3: temperatures tint smoothly from cool to coral, the CPU eight degrees later"
        );
    }

    #[test]
    fn la_quota_va_dal_verde_al_corallo_e_i_colori_scuri_si_accendono() {
        assert_eq!(
            [0, 65, 96, 100].map(colore_quota),
            [VERDE, GIALLO, CORALLO, CORALLO]
        );
        for p in 1..=96 {
            let (a, b) = (colore_quota(p - 1), colore_quota(p));
            assert!((0..3).all(|i| a[i].abs_diff(b[i]) <= 20), "{p}%");
        }
        // A dark colour from a cover is lifted until it reads on the glass
        let [r, g, b] = vivo([0, 0, 100]);
        assert!(b >= 215 && r >= 25 && g >= 25, "{r} {g} {b}");
        println!("notch seen T127: ring colours run green, yellow, coral with use, with no jump");
    }
}
