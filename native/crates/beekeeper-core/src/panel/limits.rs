// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! How much is left of the AI agents' usage limits (`agenti.rs`, `voci.rs`, `casa.rs`): what the files that T3 Code,
//! Claude Code and Codex keep on this PC say, which agents the AI pick shows, and one alert per window at 90% used. The
//! platform reads the files: no account, token or network. None of it leaves the PC or is given to a language model.

use chrono::DateTime;
use serde::Deserialize;
use serde_json::Value;

use super::{Card, Pick, tint};
use crate::text::strip_hidden;

/// From this percent used on, a window is announced.
const ALERT_AT: f32 = 90.0;
/// A window this used up is spent: its number takes the session's place.
const SPENT: f32 = 99.5;
/// A reading of T3 Code this new needs no other: it reads again every five minutes.
const FRESH_SECS: i64 = 600;
/// A quota read longer ago than this is of no agent in use.
const STALE_SECS: i64 = 7 * 86400;
/// An agent that finished within this is still in use: a pause between two messages is not having stopped.
const IN_USE_SECS: i64 = 600;
/// The most agents in use that the AI pick shows at once.
const SHOWN_MOST: usize = 3;
/// A reset's time moves by seconds from one reading to the next: within this it is the same period.
const SAME_PERIOD_SECS: u64 = 1800;
/// The most announced windows that are remembered.
const SAID_MOST: usize = 256;
const PICKS_MOST: usize = 4;
/// The longest name of an agent, or of its models, that is drawn.
const NAME_MOST: usize = 40;

/// T3 Code's database (`~/.t3/userdata/statev2.sqlite`): who works, or finished within ten minutes, and with which
/// model, also when another agent had it work (`t3.rs`, `USATI`). [`uses`] reads its rows.
pub const USES: &str = "select ifnull(provider_instance_id, provider), \
    ifnull(json_extract(payload_json,'$.modelSelection.model'),''), \
    case when sum(completed_at is null) > 0 then '' else max(strftime('%s', completed_at)) end \
    from orchestration_v2_projection_runs \
    where (completed_at is null and requested_at > strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day')) \
    or completed_at > strftime('%Y-%m-%dT%H:%M:%fZ','now','-600 seconds') group by 1, 2 order by 1, 2";

/// Rows of cells, None for NULL, as the platform's SQLite gives them.
pub type Rows = Vec<Vec<Option<Vec<u8>>>>;

/// One window of a quota, such as five hours or a week.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// Its length; 300 is five hours.
    pub minutes: i64,
    /// Percent used, as written.
    pub used: f32,
    /// When it starts over, seconds since 1970.
    pub resets: Option<i64>,
}

/// A quota of an agent: all of it, or that of some of its models.
#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    pub name: String,
    /// The models that the quota is for, when the agent has several ("Claude + GPT"); else empty.
    pub group: String,
    /// One or two, the shortest first.
    pub windows: Vec<Window>,
    /// T3 Code's instance of the agent: "claudeAgent", "codex".
    pub provider: String,
    /// When the numbers were read, seconds since 1970; 0 when the file does not say.
    pub read: i64,
}

/// An agent at work in T3 Code, or that finished lately, and the model it used.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub provider: String,
    pub model: String,
    /// None while it works.
    pub ended: Option<i64>,
}

/// One agent's quota as the Agents page and the AI pick draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentUsage {
    /// "Claude", "Codex", "Antigravity": the agent's logo goes by it.
    pub name: String,
    /// The models that the quota is for ("Gemini", "Claude + GPT"); empty when it is all the agent's.
    pub group: String,
    /// What `Action::PinAgent` takes.
    pub key: String,
    /// The AI pick shows it, so its star is filled. With two or more shown, each is named by `group`, else `name`.
    pub shown: bool,
    /// Rings and bars show what is left, not what is used: the word under each number.
    pub left: bool,
    /// One or two, the shortest first.
    pub windows: Vec<UsageWindow>,
    /// Which window's number counts now: the first, unless a later one is spent. In the AI pick it is the number and
    /// the outer ring, and `windows[1]`, if there is one, the inner ring.
    pub counting: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageWindow {
    /// "5 hours", "Week".
    pub label: String,
    /// How much of its ring or bar is filled, 0..=1.
    pub fill: f32,
    /// The share used in whole percents, 0..=1, which gives the colour: a ring's gradient runs from `used * 0.6` (left)
    /// or 0 (used) to `used`, and the AI pick's number takes the colour from 0.8 on.
    pub used: f32,
    /// "56%".
    pub number: String,
    /// "2 h 50 min" until it starts over; else "unused", or empty.
    pub resets: String,
}

/// A window that has just passed 90% used, for the drop-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageAlert {
    /// Goes up with each new one.
    pub id: u64,
    /// "Claude: 10% left".
    pub title: String,
    /// "5 hours · resets in 2 h 50 min".
    pub detail: String,
}

impl Window {
    /// The percent used now: past its reset the number written no longer counts.
    fn used_at(&self, now: i64) -> f32 {
        if self.resets.is_some_and(|resets| resets <= now) {
            0.0
        } else {
            self.used.clamp(0.0, 100.0)
        }
    }

    fn label(&self) -> String {
        match self.minutes {
            10080 => "Week".to_string(),
            m if m >= 40000 => "Month".to_string(),
            m if m >= 1440 => plural(m / 1440, "day"),
            m if m >= 60 => plural(m / 60, "hour"),
            _ => "Session".to_string(),
        }
    }

    fn resets_in(&self, now: i64) -> Option<String> {
        self.resets
            .map(|resets| resets.saturating_sub(now))
            .filter(|&secs| secs > 0)
            .map(left_time)
    }

    /// The share that is drawn, of what is left or of what is used, 0..=1.
    fn fill(&self, left: bool, now: i64) -> f32 {
        let used = self.used_at(now) / 100.0;
        if left { 1.0 - used } else { used }
    }

    fn number(&self, left: bool, now: i64) -> String {
        format!("{:.0}%", self.fill(left, now) * 100.0)
    }

    fn drawn(&self, left: bool, now: i64) -> UsageWindow {
        let used = self.used_at(now);
        let unused = if used < 0.5 { "unused" } else { "" };
        UsageWindow {
            label: self.label(),
            fill: self.fill(left, now),
            used: used.round() / 100.0,
            number: self.number(left, now),
            resets: self.resets_in(now).unwrap_or_else(|| unused.to_string()),
        }
    }
}

impl Agent {
    /// How the settings name it.
    fn key(&self) -> String {
        if self.group.is_empty() {
            self.name.clone()
        } else {
            format!("{} · {}", self.name, self.group)
        }
    }

    /// The window that counts now: the session, unless another is spent, as what is left of the session then cannot be
    /// used.
    fn counting(&self, now: i64) -> usize {
        self.windows
            .iter()
            .position(|window| window.used_at(now) >= SPENT)
            .unwrap_or(0)
    }

    /// Whether this use draws on the quota: "Claude + GPT" is for the models that are called so.
    fn pays(&self, used: &Use) -> bool {
        if self.provider.is_empty() || self.provider != used.provider {
            return false;
        }
        let model = used.model.to_lowercase();
        self.group.is_empty()
            || self
                .group
                .to_lowercase()
                .split(" + ")
                .any(|part| model.contains(part))
    }
}

/// The quotas of one of T3 Code's provider caches (`~/.t3/caches/*.json`), one for each group of models that has its
/// own; none when the agent is off or the file says nothing of limits.
pub fn from_t3(json: &[u8]) -> Vec<Agent> {
    let Ok(cache) = serde_json::from_slice::<Value>(json) else {
        return Vec::new();
    };
    let on = |key: &str| cache[key].as_bool() != Some(false);
    let name = clean(cache["displayName"].as_str().unwrap_or_default());
    if name.is_empty() || !on("enabled") || !on("installed") {
        return Vec::new();
    }
    let usage = &cache["usageLimits"];
    let read = usage["checkedAt"].as_str().and_then(instant).unwrap_or(0);
    let provider = cache["instanceId"]
        .as_str()
        .or_else(|| cache["driver"].as_str())
        .unwrap_or_default();
    let mut agents: Vec<Agent> = Vec::new();
    for window in usage["windows"].as_array().into_iter().flatten() {
        let Some(used) = window["usedPercent"].as_f64() else {
            continue;
        };
        let found = Window {
            minutes: window["windowDurationMins"].as_i64().unwrap_or(0),
            used: used as f32,
            resets: window["resetsAt"].as_str().and_then(instant),
        };
        let group = group_of(&name, window);
        match agents.iter_mut().find(|agent| agent.group == group) {
            Some(agent) => agent.windows.push(found),
            None => agents.push(Agent {
                name: name.clone(),
                group,
                windows: vec![found],
                provider: provider.to_string(),
                read,
            }),
        }
    }
    for agent in &mut agents {
        agent.windows.sort_by_key(|window| window.minutes);
        agent.windows.truncate(2);
    }
    agents
}

/// "Claude and GPT weekly": what is left of a window's label without its length names the models.
fn group_of(name: &str, window: &Value) -> String {
    let group = window["label"]
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .filter(|word| {
            !["session", "weekly", "monthly", "daily"]
                .iter()
                .any(|length| word.eq_ignore_ascii_case(length))
        })
        .map(|word| if word == "and" { "+" } else { word })
        .collect::<Vec<_>>()
        .join(" ");
    // Antigravity calls Gemini's quota just "Weekly": without a name it would seem to be all of it.
    let geminis = window["id"]
        .as_str()
        .is_some_and(|id| id.starts_with("gemini"));
    if group.is_empty() && geminis && name != "Gemini" {
        "Gemini".to_string()
    } else {
        clean(&group)
    }
}

/// Claude Code's note of the last answer of `/usage`, in its `.claude.json`: nothing else of that file is looked at.
pub fn from_claude(json: &[u8]) -> Option<Agent> {
    #[derive(Deserialize)]
    struct Kept {
        #[serde(rename = "cachedUsageUtilization")]
        usage: Option<Value>,
    }
    let usage = serde_json::from_slice::<Kept>(json).ok()?.usage?;
    let windows: Vec<Window> = [("five_hour", 300), ("seven_day", 10080)]
        .into_iter()
        .filter_map(|(key, minutes)| {
            let window = &usage["utilization"][key];
            let used = window["utilization_precise"]
                .as_f64()
                .or_else(|| window["utilization"].as_f64())?;
            Some(Window {
                minutes,
                used: used as f32,
                resets: window["resets_at"].as_str().and_then(instant),
            })
        })
        .collect();
    let read = usage["fetchedAtMs"].as_i64()? / 1000;
    (!windows.is_empty()).then(|| Agent {
        name: "Claude".to_string(),
        group: String::new(),
        windows,
        provider: "claudeAgent".to_string(),
        read,
    })
}

/// Codex writes its limits in its session log after every answer: the last in the `tail` of one counts.
pub fn from_codex(tail: &str) -> Option<Agent> {
    tail.lines()
        .rev()
        .filter(|line| line.contains("\"rate_limits\":{"))
        .find_map(|line| {
            let line: Value = serde_json::from_str(line).ok()?;
            let limits = &line["payload"]["rate_limits"];
            // Other limits are of trials, or of models apart.
            if limits["limit_id"].as_str().is_some_and(|id| id != "codex") {
                return None;
            }
            let mut windows: Vec<Window> = ["primary", "secondary"]
                .into_iter()
                .filter_map(|key| {
                    let window = &limits[key];
                    Some(Window {
                        minutes: window["window_minutes"].as_i64().unwrap_or(0),
                        used: window["used_percent"].as_f64()? as f32,
                        resets: window["resets_at"].as_i64(),
                    })
                })
                .collect();
            windows.sort_by_key(|window| window.minutes);
            let read = line["timestamp"].as_str().and_then(instant)?;
            (!windows.is_empty()).then(|| Agent {
                name: "Codex".to_string(),
                group: String::new(),
                windows,
                provider: "codex".to_string(),
                read,
            })
        })
}

/// The rows of [`USES`].
pub fn uses(rows: Rows) -> Vec<Use> {
    rows.into_iter()
        .filter_map(|row| {
            let mut cells = row.into_iter().map(|cell| {
                cell.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default()
            });
            let (provider, model, ended) = (cells.next()?, cells.next()?, cells.next()?);
            Some(Use {
                provider,
                model,
                ended: ended.parse().ok(),
            })
        })
        .collect()
}

/// The process that runs T3 Code's agents, from its `server-runtime.json`.
pub fn engine(json: &[u8]) -> Option<u32> {
    let runtime: Value = serde_json::from_slice(json).ok()?;
    u32::try_from(runtime["pid"].as_u64()?)
        .ok()
        .filter(|&pid| pid != 0)
}

/// Whether an agent's own file is to be read: T3 Code has no reading of it newer than ten minutes.
pub fn needs_own(t3: &[Agent], provider: &str, now: i64) -> bool {
    !t3.iter()
        .any(|agent| agent.provider == provider && now.saturating_sub(agent.read) < FRESH_SECS)
}

/// T3 Code is the source; of an agent that it does not know, or has not looked at for a while, the newer of the two
/// readings counts. Readings older than seven days are left out.
pub fn merge(t3: &[Agent], own: &[Agent], now: i64) -> Vec<Agent> {
    let current = |agent: &&Agent| now.saturating_sub(agent.read) < STALE_SECS;
    // One of T3 Code's without a time is of unknown age, and is kept.
    let mut agents: Vec<Agent> = t3
        .iter()
        .filter(|agent| agent.read == 0 || current(agent))
        .cloned()
        .collect();
    order(&mut agents);
    for reading in own.iter().filter(current) {
        match agents.iter_mut().find(|a| a.provider == reading.provider) {
            Some(agent) if reading.read > agent.read.saturating_add(FRESH_SECS) => {
                agent.windows.clone_from(&reading.windows);
                agent.read = reading.read;
            }
            Some(_) => {}
            None => agents.push(reading.clone()),
        }
    }
    order(&mut agents);
    agents
}

/// Whole agents first, by name, then those of some models.
fn order(agents: &mut [Agent]) {
    agents.sort_by(|a, b| {
        (!a.group.is_empty(), &a.name, &a.group).cmp(&(!b.group.is_empty(), &b.name, &b.group))
    });
}

/// The agents of the AI pick: the pinned one; else up to three in use now in T3 Code; else the one whose session is
/// used the most.
pub fn shown<'a>(agents: &'a [Agent], pinned: &str, uses: &[Use], now: i64) -> Vec<&'a Agent> {
    // A pin saved by the name alone still finds its agent.
    let chosen = agents
        .iter()
        .find(|agent| agent.key() == pinned)
        .or_else(|| agents.iter().find(|agent| agent.name == pinned));
    if let Some(agent) = chosen {
        return vec![agent];
    }
    let recent = |used: &&Use| {
        used.ended
            .is_none_or(|ended| now.saturating_sub(ended) < IN_USE_SECS)
    };
    let mut shown: Vec<&Agent> = agents
        .iter()
        .filter(|agent| uses.iter().filter(recent).any(|used| agent.pays(used)))
        .take(SHOWN_MOST)
        .collect();
    if shown.is_empty() {
        let session = |agent: &Agent| agent.windows.first().map_or(0.0, |w| w.used_at(now));
        shown.extend(
            agents
                .iter()
                .max_by(|a, b| session(a).total_cmp(&session(b))),
        );
    }
    shown
}

/// The key of the agent that voice calls `said` ("claude", "gpt"): by its name, else by its models.
pub fn key_named(agents: &[Agent], said: &str) -> Option<String> {
    agents
        .iter()
        .find(|agent| agent.name.eq_ignore_ascii_case(said))
        .or_else(|| agents.iter().find(|agent| calls(&agent.key(), said)))
        .map(Agent::key)
}

/// Whether the agent of this key is the one that voice calls `said`.
pub fn calls(key: &str, said: &str) -> bool {
    key.to_lowercase().contains(&said.to_lowercase())
}

/// A click on an agent's card pins it in the AI pick; on the pinned one, the pick goes back to those in use. A missing
/// AI pick is put in, in place of the last one when there are four. Gives the pinned key, "" for none.
pub fn pin(picks: &mut Vec<Pick>, pinned: &str, key: &str) -> String {
    let there = picks.contains(&Pick::AiUsage);
    if !there {
        picks.truncate(PICKS_MOST - 1);
        picks.push(Pick::AiUsage);
    }
    if there && pinned == key {
        String::new()
    } else {
        key.to_string()
    }
}

/// The AI pick's card for the agents that [`shown`] gives: one with the time until its number starts over, or several,
/// whose rings and numbers are in [`page`]. None with none.
pub fn card(shown: &[&Agent], left: bool, now: i64) -> Option<Card> {
    let (title, value, detail, used) = match shown {
        [] => return None,
        [agent] => {
            let window = agent.windows.get(agent.counting(now))?;
            let detail = match (agent.group.as_str(), window.resets_in(now)) {
                ("", Some(resets)) => format!("resets in {resets}"),
                (group, Some(resets)) => format!("{group} · {resets}"),
                (group, None) => group.to_string(),
            };
            (
                "AI agent",
                window.number(left, now),
                detail,
                window.used_at(now),
            )
        }
        _ => ("AI agents", "-".to_string(), String::new(), 0.0),
    };
    let tint = if used >= 80.0 {
        tint::quota(used.round() as i32)
    } else {
        tint::WHITE
    };
    Some(Card {
        pick: Pick::AiUsage,
        title,
        icon: "robot",
        value,
        unit: if left { "left" } else { "used" },
        tint,
        detail,
        extra: String::new(),
        hot: false,
        graph: Vec::new(),
        bar: None,
        sky: None,
        range: None,
        ask_city: false,
    })
}

/// Puts the AI pick's card among the others (`cards::cards` makes none for it), where its pick stands.
pub fn place(cards: &mut Vec<Card>, picks: &[Pick], ai: Card) {
    let order = |pick: Pick| picks.iter().position(|&other| other == pick);
    cards.retain(|card| card.pick != Pick::AiUsage && order(card.pick).is_some());
    if let Some(own) = order(Pick::AiUsage) {
        let at = cards
            .iter()
            .position(|card| order(card.pick) > Some(own))
            .unwrap_or(cards.len());
        cards.insert(at, ai);
    }
}

/// Every agent as the Agents page draws it, those that [`shown`] gives marked.
pub fn page(agents: &[Agent], shown: &[&Agent], left: bool, now: i64) -> Vec<AgentUsage> {
    agents
        .iter()
        .map(|agent| AgentUsage {
            name: agent.name.clone(),
            group: agent.group.clone(),
            key: agent.key(),
            shown: shown.iter().any(|one| std::ptr::eq(*one, agent)),
            left,
            windows: agent.windows.iter().map(|w| w.drawn(left, now)).collect(),
            counting: agent.counting(now),
        })
        .collect()
}

/// Which windows were announced: each once per period, and none from the first reading.
#[derive(Debug, Default)]
pub struct Alerts {
    /// The agent, the window's length and when it starts over.
    said: Vec<(String, i64, i64)>,
    started: bool,
    last: u64,
}

impl Alerts {
    /// Notes every window newly at 90% used or more and announces the last of them, which takes the place of the others,
    /// as alerts of one kind do. The first reading is only noted.
    pub fn check(&mut self, agents: &[Agent], left: bool, now: i64) -> Option<UsageAlert> {
        let mut new = None;
        for agent in agents {
            let who = agent.key();
            for window in agent.windows.iter().filter(|w| w.used_at(now) >= ALERT_AT) {
                let resets = window.resets.unwrap_or(0);
                let known = self.said.iter().any(|(other, minutes, at)| {
                    *other == who
                        && *minutes == window.minutes
                        && at.abs_diff(resets) < SAME_PERIOD_SECS
                });
                if !known {
                    self.said.push((who.clone(), window.minutes, resets));
                    new = Some((agent, window));
                }
            }
        }
        let excess = self.said.len().saturating_sub(SAID_MOST);
        self.said.drain(..excess);
        if !std::mem::replace(&mut self.started, true) {
            return None;
        }
        let (agent, window) = new?;
        let detail = match window.resets_in(now) {
            _ if !agent.group.is_empty() => format!("{} · {}", agent.group, window.label()),
            Some(resets) => format!("{} · resets in {resets}", window.label()),
            None => window.label(),
        };
        let number = window.number(left, now);
        let title = if left {
            format!("{}: {number} left", agent.name)
        } else {
            format!("{} at {number}", agent.name)
        };
        self.last += 1;
        Some(UsageAlert {
            id: self.last,
            title,
            detail,
        })
    }
}

fn plural(count: i64, unit: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s}")
}

/// Past a day the minutes are not needed.
fn left_time(secs: i64) -> String {
    match secs.max(60) {
        s if s >= 86400 => format!("{} d {} h", s / 86400, s % 86400 / 3600),
        s if s >= 3600 => format!("{} h {} min", s / 3600, s % 3600 / 60),
        s => format!("{} min", s / 60),
    }
}

/// A name from a file, as the panel can draw it: short, with nothing hidden.
fn clean(text: &str) -> String {
    let name: String = strip_hidden(text)
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MOST)
        .collect();
    name.trim().to_string()
}

/// "2026-12-29T02:10:00.000Z" as seconds since 1970.
fn instant(text: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.timestamp())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// 2027-01-01T12:00:00Z.
    const NOW: i64 = 1_798_804_800;

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }

    fn antigravity() -> Value {
        json!({"displayName": "Antigravity", "instanceId": "antigravity", "enabled": true, "installed": true,
        "usageLimits": {"checkedAt": "2027-01-01T11:55:00.000Z", "windows": [
            {"id": "gemini-weekly", "label": "Weekly", "usedPercent": 12, "windowDurationMins": 10080,
             "resetsAt": "2027-01-04T15:00:00.000Z"},
            {"id": "gemini-5h", "label": "Session", "usedPercent": 40.4, "windowDurationMins": 300,
             "resetsAt": "2027-01-01T11:00:00.000Z"},
            {"id": "3-w", "label": "Claude and GPT weekly", "usedPercent": 93.7, "windowDurationMins": 10080,
             "resetsAt": "2027-01-04T15:00:00.000Z"},
            {"id": "broken", "label": "Weekly"}]}})
    }

    fn read(cache: &Value) -> Vec<Agent> {
        from_t3(cache.to_string().as_bytes())
    }

    fn agent(name: &str, group: &str, provider: &str, used: &[f32]) -> Agent {
        let windows = used
            .iter()
            .zip([300, 10080])
            .map(|(&used, minutes)| Window {
                minutes,
                used,
                resets: None,
            })
            .collect();
        Agent {
            name: name.into(),
            group: group.into(),
            windows,
            provider: provider.into(),
            read: NOW,
        }
    }

    #[test]
    fn t3_codes_caches_are_read_and_grouped_by_model() {
        let agents = read(&antigravity());
        let groups: Vec<_> = agents
            .iter()
            .map(|a| (a.group.as_str(), a.windows.len()))
            .collect();
        assert_eq!(groups, [("Gemini", 2), ("Claude + GPT", 1)]);
        assert_eq!(agents[0].read, NOW - 300);
        // The shortest window first; past its reset it reads 0% used.
        let first: Vec<_> = agents[0]
            .windows
            .iter()
            .map(|w| (w.minutes, w.used_at(NOW)))
            .collect();
        assert_eq!(first, [(300, 0.0), (10080, 12.0)]);
        let mut off = antigravity();
        off["enabled"] = false.into();
        assert!(read(&off).is_empty());
        assert!(from_t3(br#"{"displayName": "Codex"}"#).is_empty() && from_t3(b"{").is_empty());
        proven(
            "T128",
            "T3 Code's cache: windows and reset times, Antigravity's two groups, 0% used past a reset",
        );
    }

    #[test]
    fn claude_code_and_codex_note_their_own_limits() {
        let claude = br#"{"other": {"cachedUsageUtilization": 1},
            "cachedUsageUtilization": {"fetchedAtMs": 1798804500000, "utilization": {
            "five_hour": {"utilization": 18, "utilization_precise": 17.5, "resets_at": "2027-01-01T14:50:00+00:00"},
            "seven_day": {"utilization": 82, "resets_at": "2027-01-04T15:00:00+00:00"}, "seven_day_opus": null}}}"#;
        let found = from_claude(claude).unwrap();
        let windows: Vec<_> = found
            .windows
            .iter()
            .map(|w| (w.minutes, w.used, w.resets))
            .collect();
        assert_eq!(
            windows,
            [
                (300, 17.5, Some(1_798_815_000)),
                (10080, 82.0, Some(1_799_074_800))
            ]
        );
        assert_eq!(
            (found.read, found.provider.as_str()),
            (NOW - 300, "claudeAgent")
        );
        assert!(from_claude(b"{}").is_none());
        assert!(from_claude(br#"{"cachedUsageUtilization": {"#).is_none());

        let line = |time: &str, limits: &str| {
            format!(
                r#"{{"timestamp":"2026-12-29T{time}:00.000Z","payload":{{"rate_limits":{limits}}}}}"#
            )
        };
        let window = |used: f32, minutes: i64| {
            format!(
                r#"{{"used_percent":{used},"window_minutes":{minutes},"resets_at":4000000000}}"#
            )
        };
        let both = |id: &str, primary: String, secondary: String| {
            format!(r#"{{{id}"primary":{primary},"secondary":{secondary}}}"#)
        };
        let codex = r#""limit_id":"codex","#;
        let null = || "null".to_string();
        let log = [
            r#"cut off "rate_limits":{"#.to_string(),
            line("10:00", &both(codex, window(5.0, 300), window(1.0, 10080))),
            line("11:00", &both("", window(40.5, 10080), window(12.0, 300))),
            line(
                "12:00",
                &both(r#""limit_id":"premium","#, window(99.0, 300), null()),
            ),
            line("13:00", &both(codex, null(), null())),
            line("14:00", "null"),
        ]
        .join("\n");
        let found = from_codex(&log).unwrap();
        assert_eq!(found.read, 1_798_542_000);
        let windows: Vec<_> = found.windows.iter().map(|w| (w.minutes, w.used)).collect();
        assert_eq!(windows, [(300, 12.0), (10080, 40.5)]);
        assert!(from_codex("").is_none());
    }

    #[test]
    fn t3_codes_database_says_who_works() {
        let cell = |text: &str| Some(text.as_bytes().to_vec());
        let rows = vec![
            vec![cell("antigravity"), cell("gemini-4"), cell("")],
            vec![cell("codex"), None, cell("1798804500")],
        ];
        let found = uses(rows);
        let found: Vec<_> = found
            .iter()
            .map(|u| (u.provider.as_str(), u.model.as_str(), u.ended))
            .collect();
        assert_eq!(
            found,
            [
                ("antigravity", "gemini-4", None),
                ("codex", "", Some(NOW - 300))
            ]
        );
        assert_eq!(engine(br#"{"pid": 4242}"#), Some(4242));
    }

    #[test]
    fn t3_code_is_the_source_unless_its_reading_is_old() {
        let t3 = |read| Agent {
            read,
            ..agent("Claude", "", "claudeAgent", &[1.0])
        };
        let own = [
            agent("Claude", "", "claudeAgent", &[17.5]),
            agent("Codex", "", "codex", &[12.0]),
        ];
        // Not looked at for an hour, its Claude gives way; of Codex it knows nothing.
        let merged = merge(&[t3(NOW - 3600)], &own, NOW);
        let used: Vec<_> = merged
            .iter()
            .map(|a| (a.name.as_str(), a.windows[0].used))
            .collect();
        assert_eq!(used, [("Claude", 17.5), ("Codex", 12.0)]);
        // Within ten minutes of each other, T3 Code's counts.
        assert_eq!(
            merge(&[t3(NOW - 60)], &own[..1], NOW)[0].windows[0].used,
            1.0
        );
        assert!(!needs_own(&[t3(NOW - 60)], "claudeAgent", NOW));
        assert!(needs_own(&[t3(NOW - 3600)], "claudeAgent", NOW));
        // Older than seven days is of no agent in use.
        let old = Agent {
            read: NOW - 8 * 86400,
            ..own[1].clone()
        };
        assert!(merge(&[t3(NOW - 8 * 86400)], &[old], NOW).is_empty());
        proven(
            "T129",
            "without T3 Code or with an old reading, Claude Code's and Codex's own files; over 7 days ignored",
        );
    }

    #[test]
    fn numbers_say_what_is_left_or_used_and_a_spent_week_takes_the_sessions_place() {
        let mut claude = agent("Claude", "", "claudeAgent", &[88.0, 93.0]);
        claude.windows[0].resets = Some(NOW + 10_200);
        let drawn =
            |claude: &Agent, left| page(std::slice::from_ref(claude), &[], left, NOW).remove(0);
        let left = drawn(&claude, true);
        let windows: Vec<_> = left
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.number.as_str(), w.resets.as_str()))
            .collect();
        assert_eq!(left.counting, 0);
        assert_eq!(
            windows,
            [("5 hours", "12%", "2 h 50 min"), ("Week", "7%", "")]
        );
        let used = drawn(&claude, false).windows.remove(0);
        assert_eq!(
            (used.number.as_str(), used.fill, used.used),
            ("88%", 0.88, 0.88)
        );
        claude.windows[1].used = 100.0;
        assert_eq!(drawn(&claude, true).counting, 1);
        assert_eq!(card(&[&claude], true, NOW).unwrap().value, "0%");
        proven(
            "T123 T127 T130",
            "what is left or used, \"2 h 50 min\" to the reset, a spent week in the session's place",
        );
    }

    #[test]
    fn the_card_shows_one_agent_or_several() {
        let mut claude = agent("Claude", "", "claudeAgent", &[44.0, 10.0]);
        claude.windows[0].resets = Some(NOW + 10_200);
        let gemini = agent("Antigravity", "Gemini", "antigravity", &[10.0]);
        let one = card(&[&claude], true, NOW).unwrap();
        assert_eq!(
            (one.value.as_str(), one.unit, one.detail.as_str()),
            ("56%", "left", "resets in 2 h 50 min")
        );
        let two = card(&[&claude, &gemini], false, NOW).unwrap();
        assert_eq!(
            (two.title, two.value.as_str(), two.unit),
            ("AI agents", "-", "used")
        );
        assert!(card(&[], true, NOW).is_none());
        proven("T34 T35", "the AI card for one agent and for several");
    }

    #[test]
    fn the_pick_shows_the_pinned_agent_else_those_in_use_else_the_most_used() {
        let agents = [
            agent("Claude", "", "claudeAgent", &[80.0]),
            agent("Antigravity", "Claude + GPT", "antigravity", &[12.0]),
            agent("Antigravity", "Gemini", "antigravity", &[8.0]),
        ];
        let keys = |pinned: &str, uses: &[Use]| {
            shown(&agents, pinned, uses, NOW)
                .iter()
                .map(|a| a.key())
                .collect::<Vec<_>>()
        };
        let used = |provider: &str, model: &str, ended| Use {
            provider: provider.into(),
            model: model.into(),
            ended,
        };
        assert_eq!(keys("", &[]), ["Claude"]);
        // The quota is that of the model in use.
        let working = [
            used("antigravity", "gemini-4-neon", None),
            used("claudeAgent", "claude-opus-5-6", None),
        ];
        assert_eq!(keys("", &working), ["Claude", "Antigravity · Gemini"]);
        // Finished lately it stays, long ago it does not.
        let finished = [
            used("antigravity", "claude-opus-5-5", Some(NOW - 60)),
            used("claudeAgent", "claude-opus-5-6", Some(NOW - 4000)),
        ];
        assert_eq!(keys("", &finished), ["Antigravity · Claude + GPT"]);
        assert_eq!(
            keys("Antigravity · Gemini", &working),
            ["Antigravity · Gemini"]
        );
        assert_eq!(keys("Antigravity", &[]), ["Antigravity · Claude + GPT"]);
        assert_eq!(keys("Gone", &[]), ["Claude"]);
        proven(
            "T14",
            "the pinned agent, else those in use or just finished, else the most used",
        );
    }

    #[test]
    fn a_click_pins_an_agent_in_the_pick_and_a_second_one_frees_it() {
        let mut picks = vec![Pick::GpuTemp, Pick::CpuTemp, Pick::Weather, Pick::Ram];
        assert_eq!(pin(&mut picks, "", "Claude"), "Claude");
        let full = [Pick::GpuTemp, Pick::CpuTemp, Pick::Weather, Pick::AiUsage];
        assert_eq!(picks, full, "in place of the last");
        assert_eq!(pin(&mut picks, "Claude", "Codex"), "Codex");
        assert_eq!(pin(&mut picks, "Codex", "Codex"), "");
        assert_eq!(picks, full);

        let card = |pick| Card {
            pick,
            title: "",
            icon: "",
            value: String::new(),
            unit: "",
            tint: tint::WHITE,
            detail: String::new(),
            extra: String::new(),
            hot: false,
            graph: Vec::new(),
            bar: None,
            sky: None,
            range: None,
            ask_city: false,
        };
        let mut cards = vec![card(Pick::GpuTemp), card(Pick::Ram)];
        let picks = [Pick::GpuTemp, Pick::AiUsage, Pick::Ram];
        place(&mut cards, &picks, card(Pick::AiUsage));
        assert_eq!(cards.iter().map(|c| c.pick).collect::<Vec<_>>(), picks);
        proven(
            "T125",
            "a click pins the agent in the pill (a full one gives up its last pick), again frees it",
        );
    }

    #[test]
    fn a_window_is_announced_once_a_period_and_not_at_the_first_reading() {
        let mut agents = read(&antigravity());
        let mut alerts = Alerts::default();
        // "Claude + GPT" is past 90% at the first reading: only noted.
        assert_eq!(alerts.check(&agents, true, NOW), None);
        agents[0].windows[0] = Window {
            minutes: 300,
            used: 95.0,
            resets: Some(NOW + 10_200),
        };
        let alert = alerts.check(&agents, true, NOW).unwrap();
        assert_eq!(
            (alert.id, alert.title.as_str(), alert.detail.as_str()),
            (1, "Antigravity: 5% left", "Gemini · 5 hours")
        );
        // The reset time moves by seconds between readings.
        agents[0].windows[0].resets = Some(NOW + 10_203);
        assert_eq!(alerts.check(&agents, true, NOW), None);
        agents[0].windows[0].resets = Some(NOW + 10_200 + 5 * 3600);
        assert!(alerts.check(&agents, true, NOW).is_some());
        let mut claude = [agent("Claude", "", "claudeAgent", &[91.0])];
        claude[0].windows[0].resets = Some(NOW + 10_200);
        let alert = alerts.check(&claude, false, NOW).unwrap();
        assert_eq!(
            (alert.title.as_str(), alert.detail.as_str()),
            ("Claude at 91%", "5 hours · resets in 2 h 50 min")
        );
        proven(
            "T131",
            "an alert past 90%, once per window period, none at the first reading",
        );
    }

    #[test]
    fn windows_are_named_by_their_length_and_time_left_in_two_units() {
        let label = |minutes| {
            Window {
                minutes,
                used: 0.0,
                resets: None,
            }
            .label()
        };
        assert_eq!(
            [300, 1440, 10080, 43200, 0].map(label),
            ["5 hours", "1 day", "Week", "Month", "Session"]
        );
        assert_eq!(
            [30, 3599, 7200, 2 * 86400 + 3 * 3600 + 5].map(left_time),
            ["1 min", "59 min", "2 h 0 min", "2 d 3 h"]
        );
    }
}
