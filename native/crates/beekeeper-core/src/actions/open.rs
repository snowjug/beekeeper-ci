//! Opening apps (`commands/apps-web/open-app.ts`): the app that is clearly meant is opened, a name that no app has may
//! be a website, and between a few close ones the user is asked.

use serde_json::{Value, json};

use super::{Outcome, Run, vetted, web};
use crate::apps::{AppMatch, Decision, InstalledApp, Site, decide_launch, rank_apps};
use crate::commands::web::apps::{is_browser_request, offer_of};
use crate::memory::{BrowserPreference, browser_called};

/// How many apps are looked for: what decides is the best and the runner-up, and a few more are offered.
pub(super) const LOOKUP: usize = 5;

pub(super) fn open_app(slots: &Value, run: &Run) -> Outcome {
    let query = slots["query"].as_str().unwrap_or_default();
    // A button of the last question opens what it names, whatever its name is, an app called "Browser" too.
    if let Some(pick) = slots["pick"].as_str() {
        return chosen(pick, slots, run);
    }
    if is_browser_request(query) {
        // What the memory says of the browser, which its cards name, stays on this PC.
        return Outcome {
            keeps_here: true,
            ..my_browser(slots, run)
        };
    }
    let (matches, failed) = match run.platform.installed_apps() {
        // An app that could not be listed is not called absent.
        Ok(apps) => (
            rank_apps(query, &apps, LOOKUP),
            run.platform.apps_unlisted(),
        ),
        Err(error) => (Vec::new(), Some(error)),
    };
    match decide_launch(query, &matches) {
        Decision::Launch(found) => launch(&found.app, None, slots, run),
        Decision::Site(site) => open_site(site, slots, run),
        Decision::Choose(choices) => which(query, choices, false, run),
        Decision::Nothing => match failed {
            Some(error) => run.failure("look through your apps", &error),
            None => not_found(query, run),
        },
    }
}

/// The app as a model's step is held to it: a shortcut of the same file may come to start something else.
pub(super) fn identity(app: &InstalledApp) -> String {
    json!([app.kind, app.name, app.target, app.lead]).to_string()
}

fn launch(app: &InstalledApp, spoken: Option<&str>, slots: &Value, run: &Run) -> Outcome {
    // Looking through the apps takes a while.
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if !vetted(slots, &identity(app)) {
        return unvetted(run);
    }
    if let Err(error) = run.platform.launch_app(app) {
        let mut failed = run.failure(&format!("open {}", app.name), &error);
        // The remembered browser is shown, never said.
        if spoken.is_some()
            && failed
                .speech
                .as_deref()
                .is_some_and(|said| said.contains(&app.name))
        {
            failed.speech = Some("Sorry, I couldn't open your browser.".to_string());
        }
        return failed;
    }
    let title = format!("Opening {}", app.name);
    let card = run.status("success", "app", &title, None);
    let spoken = spoken.map_or_else(|| format!("{title}."), str::to_string);
    run.reply(card, spoken, 1500)
}

fn open_site(site: &Site, slots: &Value, run: &Run) -> Outcome {
    if let Some(refused) = run.refused_now() {
        return refused;
    }
    if !web::same_default(slots, &site.url, run) {
        return unvetted(run);
    }
    if !run.platform.open_url(&site.url) {
        return run.browser_failure();
    }
    let title = format!("Opening {}", site.title);
    let card = run.card(
        "status",
        json!({
            "tone": "success",
            "icon": "web",
            "title": title,
            "detail": site.url,
            "openUrl": site.url,
        }),
    );
    run.reply(card, format!("{title}."), 1500)
}

/// A question with a button for each app; the answer to it is picked from what was offered. A choice of the
/// remembered browser (`mine`) is shown, never said.
fn which(query: &str, choices: &[AppMatch], mine: bool, run: &Run) -> Outcome {
    let (title, how_many) = match choices {
        [only] => (format!("Did you mean {}?", only.app.name), "one app"),
        _ => ("Which one did you mean?".to_string(), "a few apps"),
    };
    let actions: Vec<Value> = choices
        .iter()
        .map(|m| {
            json!({
                "type": "command",
                "label": format!("Open {}", m.app.name),
                "text": format!("open {}", m.app.key),
            })
        })
        .collect();
    let card = run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "app",
            "title": title,
            "detail": format!("\"{query}\" is close to {how_many} on this PC."),
            "actions": actions,
        }),
    );
    let apps: Vec<&InstalledApp> = choices.iter().map(|m| &m.app).collect();
    let keys: Vec<&str> = apps.iter().map(|app| app.key.as_str()).collect();
    let said = if mine {
        "Which one did you mean?".to_string()
    } else {
        title
    };
    Outcome {
        cards: vec![card],
        speech: Some(said),
        pin: true,
        context: Some(
            json!({ "chooseFrom": { "query": query, "keys": keys, "apps": apps, "mine": mine } }),
        ),
        ..Outcome::default()
    }
}

/// The app that a button of a question named, among those that it offered, and no other.
fn chosen(pick: &str, slots: &Value, run: &Run) -> Outcome {
    let offer = offer_of(pick, run.context).and_then(|turn| turn.context.get("chooseFrom"));
    let offered: Vec<InstalledApp> = offer
        .and_then(|offered| serde_json::from_value(offered["apps"].clone()).ok())
        .unwrap_or_default();
    let remembered = offer.is_some_and(|offered| offered["mine"] == true);
    let named: Vec<&InstalledApp> = offered.iter().filter(|app| app.key == pick).collect();
    if let [only] = named.as_slice() {
        let spoken = remembered.then_some("Opening your browser.");
        let mut outcome = launch(only, spoken, slots, run);
        outcome.keeps_here |= remembered;
        return then_ask(outcome, offer, run);
    }
    let (title, detail) = if named.is_empty() {
        return expired_choice(run);
    } else {
        (
            "More than one app has that name",
            "Nothing was opened. Open it from the Start menu.",
        )
    };
    Outcome {
        cards: vec![run.status("warning", "app", title, Some(detail))],
        speech: Some(format!("{title}.")),
        ..Outcome::default()
    }
}

/// A question of which app was meant, to be asked once the one before it is answered: its card and what it offered.
pub(super) fn later_question(outcome: &Outcome) -> Option<Value> {
    let offered = outcome.context.as_ref()?.get("chooseFrom")?;
    let card = outcome.cards.first()?;
    Some(json!({ "card": card, "chooseFrom": offered }))
}

/// `outcome`, and the next question of a request that asked which app was meant more than once.
fn then_ask(mut outcome: Outcome, offer: Option<&Value>, run: &Run) -> Outcome {
    let later = offer.and_then(|offered| offered["then"].as_array());
    let Some([next, rest @ ..]) = later.map(Vec::as_slice) else {
        return outcome;
    };
    // Stopped, or read-only mode by now: nothing more is asked.
    if run.ticket.ended() || (run.read_only)() {
        return outcome;
    }
    let mut card = next["card"].clone();
    card["id"] = json!((run.new_id)());
    let mut offered = next["chooseFrom"].clone();
    if !rest.is_empty() {
        offered["then"] = json!(rest);
    }
    if let Some(title) = card["title"].as_str() {
        let said = outcome.speech.take().map(|said| format!("{said} "));
        outcome.speech = Some(said.unwrap_or_default() + title);
    }
    outcome.cards.push(card);
    outcome.context = Some(json!({ "chooseFrom": offered }));
    outcome.pin = true;
    outcome.auto_close_ms = None;
    outcome
}

/// A button whose question is gone: nothing is opened, and its words are not searched.
pub(super) fn expired_choice(run: &Run) -> Outcome {
    let title = "I can't find that app any more";
    let detail = "Nothing was opened. Say what you want opened again.";
    Outcome {
        cards: vec![run.status("warning", "app", title, Some(detail))],
        speech: Some(format!("{title}.")),
        ..Outcome::default()
    }
}

fn not_found(query: &str, run: &Run) -> Outcome {
    let card = run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "app",
            "title": format!("I couldn't find \"{query}\""),
            "detail": "No app of that name is installed.",
            "actions": [{ "type": "command", "label": "Search the web", "text": format!("search for {query}") }],
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(format!("I couldn't find {query}.")),
        ..Outcome::default()
    }
}

/// "open my browser": the one that the memory says, or what is true and a button for the default one (`openBrowser`).
/// What is spoken names no browser: a voice may be a service in the cloud.
fn my_browser(slots: &Value, run: &Run) -> Outcome {
    let preference = super::lock(run.memory).browser(run.memory_on);
    let why = match preference {
        BrowserPreference::Known(browser) => return remembered(browser, slots, run),
        BrowserPreference::Conflict(browsers) => return which_browser(&browsers, run),
        BrowserPreference::Off => {
            "Memory is off, so I do not know your browser. Turn it on in Settings > Memory and say \"remember that my browser is Edge\"."
        }
        BrowserPreference::Unavailable => {
            "I cannot read my memory right now, so I do not know your browser."
        }
        BrowserPreference::Unknown => {
            "I do not know your browser yet. Say \"remember that my browser is Edge\", and I will open it next time."
        }
    };
    let card = run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "web",
            "title": "I do not know your browser yet",
            "detail": format!("{why} Nothing was opened. The button opens your default browser on bing.com."),
            "actions": [{ "type": "url", "label": "Open default browser", "url": "https://www.bing.com/" }],
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some("I do not know your browser yet, so I have not opened anything.".into()),
        pin: true,
        ..Outcome::default()
    }
}

/// The browser that the memory says, and no app that only comes close to its name.
fn remembered(browser: &str, slots: &Value, run: &Run) -> Outcome {
    let apps = match run.platform.installed_apps() {
        Ok(apps) => apps,
        Err(error) => return run.failure("look through your apps", &error),
    };
    let matches = browser_apps(browser, &apps);
    match decide_launch(browser, &matches) {
        Decision::Launch(found) => launch(&found.app, Some("Opening your browser."), slots, run),
        Decision::Choose(choices) => which(browser, choices, true, run),
        _ => Outcome {
            cards: vec![run.status(
                "warning",
                "app",
                &format!("I couldn't find {browser}"),
                Some(
                    "You told me that it is your browser, and it does not look installed on this PC. To change it, say \"what do you remember\", forget that one and tell me another.",
                ),
            )],
            speech: Some("I couldn't find your browser.".into()),
            ..Outcome::default()
        },
    }
}

/// The apps that are the browser of this name.
pub(super) fn browser_apps(browser: &str, apps: &[InstalledApp]) -> Vec<AppMatch> {
    rank_apps(browser, apps, LOOKUP)
        .into_iter()
        .filter(|found| browser_called(&found.app.name) == Some(browser))
        .collect()
}

/// A model's step found something else than what was asked about, or judged: nothing is done.
pub(super) fn unvetted(run: &Run) -> Outcome {
    let detail = "What it would act on changed while I was at it. Say it again.";
    let card = run.status("warning", "warning", "Nothing was done", Some(detail));
    Outcome {
        cards: vec![card],
        speech: Some("Nothing was done.".into()),
        ..Outcome::default()
    }
}

/// Two or more browsers are remembered: which is wanted is the user's to say.
fn which_browser(browsers: &[&str], run: &Run) -> Outcome {
    let actions: Vec<Value> = browsers
        .iter()
        .map(|name| {
            json!({
                "type": "command",
                "label": format!("Open {name}"),
                "text": format!("open {}", name.to_lowercase()),
            })
        })
        .collect();
    let detail = format!(
        "I remember {} as your browser. Say \"what do you remember\" and forget the one that is wrong.",
        browsers.join(" and ")
    );
    let card = run.card(
        "status",
        json!({
            "tone": "warning",
            "icon": "app",
            "title": "Which browser?",
            "detail": detail,
            "actions": actions,
        }),
    );
    Outcome {
        cards: vec![card],
        speech: Some("Which browser? I remember more than one.".into()),
        pin: true,
        ..Outcome::default()
    }
}
