// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Agents that run in a terminal: their threads begin with "cli:" and their titles are "agent · folder".

const PREFISSO: &str = "cli:";

pub fn e_di_qui(thread: &str) -> bool {
    thread.starts_with(PREFISSO)
}

/// Quando il titolo non ci sta, conta di più quale progetto aspetta: chi è l'agente si può lasciare fuori.
pub fn in_breve(titolo: &str) -> &str {
    titolo
        .split_once(" · ")
        .map_or(titolo, |(_, cartella)| cartella)
}
