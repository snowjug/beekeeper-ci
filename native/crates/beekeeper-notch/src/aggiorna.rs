// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! A newer version of Beekeeper, when the app says so: the panel's gear gets a dot.

#[derive(Clone, PartialEq, Debug)]
pub struct Uscita {
    pub versione: String,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Novita {
    /// Una versione più nuova di questa
    pub uscita: Option<Uscita>,
}
