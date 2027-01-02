//! The bubbles of AI agents that work in terminals and in T3 Code: working, waiting for you (with what they ask),
//! finished and not opened, failed. Connecting an agent writes a hook into its own settings (`hooks`), only after a
//! yes; the hook leaves a note while the agent waits (`note`) and, to be answered, connects to the notch (`channel`);
//! `watch` turns all of it and T3 Code's database into bubbles, and sends back what is pressed on a card.
//!
//! Ported from LiquidNotch (MIT, Copyright (c) 2026 Heska99).

pub mod channel;
mod edit;
pub mod hooks;
pub mod note;
pub mod request;
pub mod t3;
pub mod watch;

/// The argument that tells Beekeeper that an agent's hook started it: `--agent-hook <agent> <what>`.
pub const OPTION: &str = "--agent-hook";
/// What a hook says: a question is open (`WAIT`: and the hook waits for the answer), or it is over.
pub const ASK: &str = "ask";
pub const WAIT: &str = "wait";
pub const DONE: &str = "done";
/// Every button of a question's card starts with it.
pub const CHOICE: &str = "agent:";

/// An agent that can be connected to the notch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Claude,
    Codex,
    Gemini,
    Copilot,
    OpenCode,
    Kilo,
    Qwen,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Claude,
        Tool::Codex,
        Tool::Gemini,
        Tool::Copilot,
        Tool::OpenCode,
        Tool::Kilo,
        Tool::Qwen,
    ];

    /// Its name in the hook's command, which is also its logo's.
    pub fn key(self) -> &'static str {
        match self {
            Tool::Claude => "claude",
            Tool::Codex => "codex",
            Tool::Gemini => "gemini",
            Tool::Copilot => "copilot",
            Tool::OpenCode => "opencode",
            Tool::Kilo => "kilo",
            Tool::Qwen => "qwen",
        }
    }

    pub fn named(key: &str) -> Option<Tool> {
        Self::ALL.into_iter().find(|tool| tool.key() == key)
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Codex => "Codex",
            Tool::Gemini => "Gemini CLI",
            Tool::Copilot => "Copilot CLI",
            Tool::OpenCode => "OpenCode",
            Tool::Kilo => "Kilo Code",
            Tool::Qwen => "Qwen Code",
        }
    }

    /// Whether the notch can answer its questions. Codex shows none of its own meanwhile, so that is asked for apart.
    pub fn can_answer(self) -> bool {
        matches!(self, Tool::Claude | Tool::Codex)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Working,
    /// Waits for you.
    Waiting,
    /// Finished and not opened yet.
    Done,
    Failed,
}

/// A bubble next to the pill.
#[derive(Debug, Clone, PartialEq)]
pub struct Bubble {
    /// For `watch::Watcher::open`.
    pub id: String,
    pub name: String,
    /// "claude", "codex", "gemini", "copilot"…: its logo.
    pub logo: &'static str,
    pub state: State,
    /// The chat's name, as the pill, its row and the list say it: "Claude Code · site", a T3 Code chat's title.
    pub title: String,
    /// What it does or asks.
    pub detail: String,
    /// Seconds in this state.
    pub seconds: u32,
    /// For one that finished or failed, how long it had worked, in seconds.
    pub took: Option<u32>,
    /// While it waits: its own window is in front, so no card needs to drop for it.
    pub quiet: bool,
    /// The card of what it asks.
    pub question: Option<Question>,
}

/// What a waiting agent asks, as a card with buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// Tells one question from the next.
    pub id: String,
    /// Commands and file changes are drawn as code.
    pub kind: request::Kind,
    pub title: String,
    pub detail: String,
    /// Shown as it is, without adding to it: it is broken into lines that fit the card, and a yes is offered only when
    /// they all show.
    pub body: String,
    pub footnote: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// For `watch::Watcher::press`.
    pub id: String,
    pub label: String,
    pub kind: ChoiceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceKind {
    Allow,
    Deny,
    /// A ready answer to a question.
    Pick,
    /// Goes to the agent's window.
    Open,
}

/// Something that just happened, for a drop-down.
#[derive(Debug, Clone, PartialEq)]
pub struct News {
    /// The bubble's id.
    pub bubble: String,
    pub title: String,
    pub detail: String,
    pub logo: &'static str,
    pub state: State,
    /// How long the drop-down stays.
    pub seconds: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub bubbles: Vec<Bubble>,
    pub news: Vec<News>,
}

/// Whether a button is a choice of one of these questions, for `watch::Watcher::press`.
pub fn is_choice(button: &str) -> bool {
    button.starts_with(CHOICE)
}
