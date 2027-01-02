// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! I loghi degli agenti (Lobe Icons, MIT): dentro il programma, così ci sono anche se l'app non è installata.

/// Nel nome, chiave, pixel (BGRA premoltiplicato, 64x64). Vince la prima parola trovata.
const LOGHI: [(&str, &str, &[u8]); 12] = [
    (
        "claude",
        "logo:claude",
        include_bytes!("../assets/loghi/claude.bgra"),
    ),
    (
        "antigravity",
        "logo:antigravity",
        include_bytes!("../assets/loghi/antigravity.bgra"),
    ),
    (
        "codex",
        "logo:openai",
        include_bytes!("../assets/loghi/openai.bgra"),
    ),
    (
        "gpt",
        "logo:openai",
        include_bytes!("../assets/loghi/openai.bgra"),
    ),
    (
        "openai",
        "logo:openai",
        include_bytes!("../assets/loghi/openai.bgra"),
    ),
    (
        "gemini",
        "logo:gemini",
        include_bytes!("../assets/loghi/gemini.bgra"),
    ),
    (
        "copilot",
        "logo:copilot",
        include_bytes!("../assets/loghi/copilot.bgra"),
    ),
    (
        "opencode",
        "logo:opencode",
        include_bytes!("../assets/loghi/opencode.bgra"),
    ),
    (
        "kilo",
        "logo:kilo",
        include_bytes!("../assets/loghi/kilo.bgra"),
    ),
    (
        "qwen",
        "logo:qwen",
        include_bytes!("../assets/loghi/qwen.bgra"),
    ),
    (
        "cursor",
        "logo:cursor",
        include_bytes!("../assets/loghi/cursor.bgra"),
    ),
    (
        "grok",
        "logo:grok",
        include_bytes!("../assets/loghi/grok.bgra"),
    ),
];

/// La chiave del logo di un agente, dal suo nome: "Claude Code", "Codex"...
pub fn di(nome: &str) -> Option<&'static str> {
    let n = nome.to_lowercase();
    LOGHI.iter().find(|l| n.contains(l.0)).map(|l| l.1)
}

pub fn pixel(chiave: &str) -> Option<&'static [u8]> {
    LOGHI.iter().find(|l| l.1 == chiave).map(|l| l.2)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ogni_agente_ha_il_suo_logo() {
        for s in [
            "Claude Code",
            "Codex",
            "Gemini CLI",
            "Copilot CLI",
            "OpenCode",
            "Kilo Code CLI",
            "Qwen Code",
            "Antigravity",
            "Cursor Agent",
            "Grok Build",
        ] {
            assert!(super::di(s).is_some(), "{s}");
        }
        assert_eq!(super::di("Claude Code"), Some("logo:claude"));
        assert_eq!(super::di("Codex"), Some("logo:openai"));
        assert_eq!(super::di("Un altro"), None);
        let lato = crate::iconapp::DIM as usize;
        for l in super::LOGHI {
            assert_eq!(l.2.len(), lato * lato * 4, "{}", l.1);
            assert!(
                l.2.as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[..3].iter().all(|c| *c <= p[3])),
                "{} non è premoltiplicato",
                l.1
            );
        }
        println!("notch seen T132: each agent's logo, by its name");
    }
}
