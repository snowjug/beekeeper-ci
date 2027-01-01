// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Font incorporati: Inter per i testi, Phosphor per le icone.
use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

static INTER: &[u8] = include_bytes!("../assets/Inter.ttf");
static ICONE: &[u8] = include_bytes!("../assets/Phosphor-Duotone.ttf");
static SEGNI: &[u8] = include_bytes!("../assets/Phosphor-Bold.ttf");

/// Pesi speciali: le icone e i segni piccoli.
pub const ICONA: i32 = 0;
pub const SEGNO: i32 = -1;
/// Comandi e percorsi: Consolas, che in Windows c'è sempre. Ogni carattere è largo uguale.
pub const FISSO: i32 = -2;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lato {
    Sx,
    Centro,
    Dx,
}

pub struct Caratteri {
    dw: IDWriteFactory5,
    _loader: IDWriteInMemoryFontFileLoader,
    testi: IDWriteFontCollection1,
    icone: IDWriteFontCollection1,
    segni: IDWriteFontCollection1,
    /// Come DirectWrite chiama la famiglia dei segni: toglie "Bold" dal nome del file
    nome_segni: HSTRING,
    cifre: IDWriteTypography,
    formati: RefCell<HashMap<(u32, i32, Lato, bool), IDWriteTextFormat>>,
    impaginati: RefCell<Memoria<IDWriteTextLayout>>,
    larghezze: RefCell<Memoria<f32>>,
}

/// Il testo (la sua impronta), il formato, lo spazio che ha e se le cifre sono tutte larghe uguali.
type Chiave = (u64, usize, u32, u32, bool);

/// Le ultime cose calcolate. Quando si riempie butta quelle che non si usano da un po': un testo che si allarga
/// mentre si anima è diverso a ogni fotogramma, e non deve crescere all'infinito.
struct Memoria<T> {
    nuove: HashMap<Chiave, T>,
    vecchie: HashMap<Chiave, T>,
}

impl<T> Default for Memoria<T> {
    fn default() -> Self {
        Self {
            nuove: HashMap::new(),
            vecchie: HashMap::new(),
        }
    }
}

impl<T: Clone> Memoria<T> {
    const QUANTE: usize = 160;

    fn prendi(&mut self, k: Chiave, fai: impl FnOnce() -> Option<T>) -> Option<T> {
        if let Some(t) = self.nuove.get(&k) {
            return Some(t.clone());
        }
        let t = self.vecchie.remove(&k).or_else(fai)?;
        if self.nuove.len() >= Self::QUANTE {
            self.vecchie = std::mem::take(&mut self.nuove);
        }
        self.nuove.insert(k, t.clone());
        Some(t)
    }
}

/// I formati restano per sempre, quindi il loro indirizzo basta a riconoscerli.
fn chiave(s: &str, f: &IDWriteTextFormat, w: f32, h: f32, cifre: bool) -> Chiave {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut i = DefaultHasher::new();
    s.hash(&mut i);
    (
        i.finish(),
        f.as_raw() as usize,
        w.to_bits(),
        h.to_bits(),
        cifre,
    )
}

/// Quello che si registra va tolto: fabbrica e caricatore si tengono a vicenda.
impl Drop for Caratteri {
    fn drop(&mut self) {
        unsafe {
            let _ = self.dw.UnregisterFontFileLoader(&self._loader);
        }
    }
}

impl Caratteri {
    pub fn new() -> Result<Self> {
        unsafe {
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
            let raccolta = |dati: &'static [u8]| -> Result<IDWriteFontCollection1> {
                let f = loader.CreateInMemoryFontFileReference(
                    &dw,
                    dati.as_ptr() as *const _,
                    dati.len() as u32,
                    None,
                )?;
                let b = dw.CreateFontSetBuilder()?;
                b.AddFontFile(&f)?;
                dw.CreateFontCollectionFromFontSet(
                    &b.cast::<IDWriteFontSetBuilder>()?.CreateFontSet()?,
                )
            };
            let testi = raccolta(INTER)?;
            let icone = raccolta(ICONE)?;
            let segni = raccolta(SEGNI)?;
            let nomi = segni
                .cast::<IDWriteFontCollection>()?
                .GetFontFamily(0)?
                .GetFamilyNames()?;
            let mut nome = vec![0u16; nomi.GetStringLength(0)? as usize + 1];
            nomi.GetString(0, &mut nome)?;
            nome.pop();
            let nome_segni = HSTRING::from_wide(&nome);
            let cifre = dw.CreateTypography()?;
            cifre.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            Ok(Self {
                dw,
                _loader: loader,
                testi,
                icone,
                segni,
                nome_segni,
                cifre,
                formati: Default::default(),
                impaginati: Default::default(),
                larghezze: Default::default(),
            })
        }
    }

    /// `peso` può essere anche ICONA o SEGNO.
    pub fn formato(&self, corpo: f32, peso: i32, lato: Lato, a_capo: bool) -> IDWriteTextFormat {
        // Mai zero (DirectWrite lo rifiuta) e a passi, così la cache non cresce durante le animazioni
        let chiave = ((corpo * 20.0).round().max(20.0) as u32, peso, lato, a_capo);
        let corpo = chiave.0 as f32 / 20.0;
        if let Some(f) = self.formati.borrow().get(&chiave) {
            return f.clone();
        }
        let f = unsafe {
            let (nome, racc): (PCWSTR, Option<IDWriteFontCollection>) = match peso {
                ICONA => (w!("Phosphor-Duotone"), self.icone.cast().ok()),
                SEGNO => (PCWSTR(self.nome_segni.as_ptr()), self.segni.cast().ok()),
                FISSO => (w!("Consolas"), None),
                _ => (w!("Inter"), self.testi.cast().ok()),
            };
            let f = self
                .dw
                .CreateTextFormat(
                    nome,
                    racc.as_ref(),
                    DWRITE_FONT_WEIGHT(match peso {
                        ICONA | FISSO => 400,
                        SEGNO => 700,
                        p => p,
                    }),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    corpo,
                    w!("en-US"),
                )
                .expect("formato testo");
            let _ = f.SetTextAlignment(match lato {
                Lato::Sx => DWRITE_TEXT_ALIGNMENT_LEADING,
                Lato::Centro => DWRITE_TEXT_ALIGNMENT_CENTER,
                Lato::Dx => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(if a_capo {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if peso > 0
                && let Ok(e) = self.dw.CreateEllipsisTrimmingSign(&f)
            {
                let t = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = f.SetTrimming(&t, &e);
            }
            f
        };
        self.formati.borrow_mut().insert(chiave, f.clone());
        f
    }

    /// Quello che torna è condiviso: va disegnato o misurato, non cambiato.
    pub fn impagina(
        &self,
        s: &str,
        f: &IDWriteTextFormat,
        w: f32,
        h: f32,
        cifre: bool,
    ) -> Option<IDWriteTextLayout> {
        self.impaginati
            .borrow_mut()
            .prendi(chiave(s, f, w, h, cifre), || {
                let t: Vec<u16> = s.encode_utf16().collect();
                unsafe {
                    let l = self
                        .dw
                        .CreateTextLayout(&t, f, w.max(1.0), h.max(1.0))
                        .ok()?;
                    if cifre {
                        let _ = l.SetTypography(
                            &self.cifre,
                            DWRITE_TEXT_RANGE {
                                startPosition: 0,
                                length: t.len() as u32,
                            },
                        );
                    }
                    Some(l)
                }
            })
    }

    pub fn larghezza(&self, s: &str, corpo: f32, peso: i32) -> f32 {
        let f = self.formato(corpo, peso, Lato::Sx, false);
        self.larghezze
            .borrow_mut()
            .prendi(chiave(s, &f, 0.0, 0.0, true), || {
                let mut m = DWRITE_TEXT_METRICS::default();
                let l = self.impagina(s, &f, 2000.0, 100.0, true)?;
                unsafe { l.GetMetrics(&mut m) }.ok()?;
                Some(m.widthIncludingTrailingWhitespace)
            })
            .unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_memoria_non_cresce_e_non_sbaglia() {
        let mut m = Memoria::default();
        let k = |i: u64| (i, 0, 0, 0, false);
        let mut fatte = 0;
        for giro in 0..2000u64 {
            // Una voce fissa in mezzo a tante che passano: si calcola una volta sola
            for i in [7, 1000 + giro] {
                let v = m.prendi(k(i), || {
                    fatte += 1;
                    Some(i)
                });
                assert_eq!(v, Some(i));
            }
            assert!(m.nuove.len() + m.vecchie.len() <= 2 * Memoria::<u64>::QUANTE);
        }
        assert_eq!(fatte, 2001);
        assert_eq!(
            (m.prendi(k(1), || None), m.nuove.contains_key(&k(1))),
            (None, false)
        );
        let c = Caratteri::new().unwrap();
        let (a, b) = (
            c.larghezza("Ciao", 13.0, 600),
            c.larghezza("Ciao!", 13.0, 600),
        );
        assert!(
            a > 10.0
                && b > a
                && c.larghezza("Ciao", 13.0, 600) == a
                && c.larghezza("Ciao", 26.0, 600) > a * 1.5
        );
    }
}
