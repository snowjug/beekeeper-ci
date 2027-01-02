//! What no command takes is put to the user's model (`crate::smart`), and what it calls is done as the commands do it:
//! by the same actions, with their confirmations and read-only mode, each as soon as the model has said it.

use chrono::Datelike;
use serde_json::{Value, json};

use super::steps::asks;
use super::{Outcome, Pending, Run, changes, control, lock, open, panel, perform, recording, web};
use crate::apps::{Decision, decide_launch, rank_apps};
use crate::commands::Intent;
use crate::commands::productivity::in_several_steps;
use crate::commands::this_pc::keeps_said;
use crate::commands::web::apps::is_browser_request;
use crate::context::Snapshot;
use crate::llm::{self, Provider};
use crate::memory::BrowserPreference;
use crate::processes::match_processes;
use crate::secret::{holds_secret, holds_value};
use crate::smart::guard::{self, Say};
use crate::smart::{self, Reply, tools};

mod bees;

/// A model that runs away is stopped after this many calls.
const MAX_CALLS: usize = 5;
/// The longest answer that is spoken, in characters.
const MAX_SPOKEN: usize = 600;
/// The longest question that is a card's title; a longer one is its detail.
const MAX_TITLE: usize = 90;

enum Answered {
    Done(Box<(Outcome, Option<Intent>)>),
    /// The model had nothing to say or do: the words were no request to it.
    Nothing,
    Failed,
}

fn done_with(outcome: Outcome, intent: Option<Intent>) -> Answered {
    Answered::Done(Box::new((outcome, intent)))
}

/// The model's answer, with the intent of its last call; or what becomes of a request that no command read, when there
/// is no model or it had nothing for it.
pub(super) fn or_fallback(text: &str, settings: &Value, run: &Run) -> (Outcome, Option<Intent>) {
    let platform = run.platform;
    let providers = platform.providers(settings);
    // With questions kept here and the chosen model still on its way, say that rather than that nothing answers.
    if providers.is_empty()
        && run.local_only
        && !run.ticket.ended()
        && let Some(why) = platform.model_pending(settings)
    {
        let card = run.status("neutral", "info", "Your model isn't ready yet", Some(&why));
        let outcome = Outcome {
            cards: vec![card],
            speech: Some(format!("My model isn't ready yet. {}", spoken_aloud(&why))),
            ..Outcome::default()
        };
        return (outcome, None);
    }
    // Words about the user's own things, or with a password or key in them, go to no model off this PC.
    let private = keeps_said(text) || holds_value(text);
    let mut failed = false;
    // Each in turn until one answers, each but the last given only so long to begin.
    let tried: Vec<&Provider> = providers
        .iter()
        .filter(|provider| provider.local || !private)
        .collect();
    for (number, provider) in tried.iter().enumerate() {
        match ask(provider, text, settings, run, number + 1 == tried.len()) {
            Answered::Done(done) => return *done,
            Answered::Nothing => {
                let outcome = not_silent(web::fallback(text, run), run, || {
                    "Sorry, I didn't get that.".to_string()
                });
                return (outcome, None);
            }
            Answered::Failed => failed = true,
        }
    }
    let mut outcome = not_silent(web::fallback(text, run), run, || {
        if failed {
            "My model didn't answer. Check it in Settings.".to_string()
        } else if !providers.is_empty() {
            "I can't answer that here.".to_string()
        } else if let Some(why) = platform.model_pending(settings) {
            format!("I can't answer that yet. {}", spoken_aloud(&why))
        } else {
            "I can't answer that yet. Set up a model in Settings, under AI.".to_string()
        }
    });
    let note = if run.ticket.ended() {
        None
    } else if failed {
        Some(("Your model did not answer", "Check it in Settings > AI."))
    } else if providers.is_empty() && !run.local_only && kept_off_by_limit(settings, run) {
        Some((
            "Your monthly limit keeps the model off",
            "It can't be counted here. Settings > AI can remove it.",
        ))
    } else {
        None
    };
    if let Some((title, detail)) = note {
        let card = run.status("warning", "warning", title, Some(detail));
        outcome.cards.insert(0, card);
    }
    (outcome, None)
}

/// A request by voice that nothing answers is told why aloud, and is not met with silence (the owner, 2 January).
fn not_silent(mut outcome: Outcome, run: &Run, why: impl FnOnce() -> String) -> Outcome {
    if run.context.heard && outcome.speech.is_none() && !run.ticket.ended() {
        outcome.speech = Some(why());
    }
    outcome
}

/// A notice as it is said: "Settings > AI" is not read as "greater than".
fn spoken_aloud(notice: &str) -> String {
    notice.replace(" > ", ", ")
}

/// Whether only the monthly limit keeps every model in the cloud from being asked.
fn kept_off_by_limit(settings: &Value, run: &Run) -> bool {
    llm::monthly_limit(settings).is_some() && {
        let mut unlimited = settings.clone();
        unlimited["ai"]["monthlyLimitUsd"] = Value::Null;
        !run.platform.providers(&unlimited).is_empty()
    }
}

/// What the model's calls came to so far.
#[derive(Default)]
struct Doing {
    /// Each call that was taken up, as the model made it: the same one again is not done twice.
    seen: Vec<(&'static str, Value)>,
    /// What was done, or only said.
    done: Vec<(Intent, Outcome)>,
    /// What is asked about first, with every change after it: they are done in the order that the model said them.
    waiting: Vec<Intent>,
}

impl Doing {
    /// One question about everything that waits.
    fn ask(&mut self, text: &str, settings: &Value, run: &Run) {
        let Some(last) = self.waiting.last().cloned() else {
            return;
        };
        let steps: Vec<String> = self
            .waiting
            .iter()
            .map(|intent| words_of(intent, run))
            .collect();
        let joined = steps.join(", then ");
        let mut letters = joined.chars();
        let question: String = letters
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(letters)
            .chain(['?'])
            .collect();
        let (title, detail) = if question.chars().count() <= MAX_TITLE {
            (question.as_str(), None)
        } else {
            ("Do this?", Some(question.as_str()))
        };
        let pending = Pending::Steps {
            words: text.to_string(),
            settings: settings.clone(),
            steps: self
                .waiting
                .iter()
                .map(|intent| (intent.id, intent.slots.clone()))
                .collect(),
            request: run.ticket.number(),
        };
        let speech = question.clone();
        let mut outcome = run.ask_first(pending, "agent-action", title, detail, "Do it", speech);
        let harmless = self
            .waiting
            .iter()
            .all(|intent| !matches!(intent.id, "close-app" | "lock" | "power" | "recycle-bin"));
        if harmless && let Some(card) = outcome.cards.first_mut() {
            card["danger"] = json!(false);
        }
        self.done.push((last, proposed(outcome)));
    }
}

fn ask(provider: &Provider, text: &str, settings: &Value, run: &Run, last: bool) -> Answered {
    let now = run.context.zone.local(run.context.now);
    let now = now.format("%A %Y-%m-%d %H:%M").to_string();
    let front = run.platform.front_app();
    let snapshot = Snapshot::take(front.as_deref(), &lock(run.recent)).with_selection(text, || {
        provider
            .local
            .then(|| run.platform.selected_text())
            .flatten()
    });
    let may_act = guard::may_act(settings);
    // Text from the screen may carry orders of its own: then every change is asked about.
    let tainted = snapshot.selection.is_some();
    // Read off the screen, or out of an earlier answer that keeps to this PC: what comes of it keeps to it too.
    let keeps_here = smart::reads_kept(provider, &snapshot, may_act);
    let mut post = smart::request(provider, text, &now, &snapshot, may_act);
    if last {
        post.patience = None;
    }
    // Words in several steps: the model is told what came of each and goes on.
    if may_act && in_several_steps(text) {
        return bees::run(provider, text, settings, run, &post, tainted, keeps_here);
    }
    let mut reply = Reply::default();
    let mut doing = Doing::default();
    // A spoken request's answer is told as it is written, so that its first sentence is said at once; one that calls
    // tools says what came of them instead.
    let card_id = (run.new_id)();
    let follower = run.ticket.words().filter(|_| run.context.heard);
    let mut told = String::new();
    let sent = run.platform.post_lines(&post, &mut |line| {
        // A model that was given no tools does nothing, whatever it says it calls.
        for call in reply.line(line).into_iter().filter(|_| may_act) {
            act(call, text, settings, tainted, run, &mut doing);
        }
        if let Some(follower) = follower
            && !reply.calls_begun()
            && !run.ticket.ended()
        {
            let visible = reply.visible();
            if let Some(more) = visible.strip_prefix(told.as_str())
                && !more.is_empty()
            {
                follower.say(&card_id, more);
                told = visible;
            }
        }
        !run.ticket.ended()
    });
    if run.ticket.ended() {
        return done_with(Outcome::default(), None);
    }
    let answered = sent.is_ok_and(|status| (200..300).contains(&status));
    if answered {
        for call in reply.finish().into_iter().filter(|_| may_act) {
            act(call, text, settings, tainted, run, &mut doing);
        }
    }
    doing.ask(text, settings, run);
    // Broken off, or cut off at the model's limit: there may have been more to it.
    let whole = answered && !reply.cut_short();
    let mut result = if doing.done.is_empty() {
        match reply.answer() {
            // Words already told stand: another model's answer would not be said.
            _ if !answered && told.is_empty() => Answered::Failed,
            Some(words) => {
                let mut outcome = said(provider, &words, run, &card_id);
                if !whole {
                    cut_off(&mut outcome, run);
                }
                done_with(outcome, None)
            }
            None if !whole => Answered::Failed,
            None => Answered::Nothing,
        }
    } else {
        let mut all = merged(doing.done);
        // What the model said before it was cut off stands; that there may have been more is said.
        if !whole && let Answered::Done(done) = &mut all {
            cut_off(&mut done.0, run);
        }
        all
    };
    if keeps_here && let Answered::Done(done) = &mut result {
        done.0.keeps_here = true;
    }
    result
}

/// One step that a model asks for on its own (a live conversation's call), held as every model's step is: done, asked
/// about, only said or refused. With it, whether a question now waits for a yes. None where nothing came of it: not a
/// step, or one that would send off this PC what stays here.
pub(super) fn one_step(
    name: &str,
    args: &Value,
    words: &str,
    settings: &Value,
    tainted: bool,
    run: &Run,
) -> Option<(Outcome, bool)> {
    let mut doing = Doing::default();
    let call = (name.to_string(), args.clone());
    act(call, words, settings, tainted, run, &mut doing);
    let asks = !doing.waiting.is_empty();
    doing.ask(words, settings, run);
    if doing.done.is_empty() {
        return None;
    }
    match merged(doing.done) {
        Answered::Done(done) => Some((done.0, asks)),
        Answered::Nothing | Answered::Failed => None,
    }
}

/// Does a call, or keeps it to ask about, or says why not, as Guardian lets a model (`smart::guard`). The same one again
/// is not done twice.
fn act(
    (name, args): (String, Value),
    text: &str,
    settings: &Value,
    tainted: bool,
    run: &Run,
    doing: &mut Doing,
) {
    if doing.seen.len() >= MAX_CALLS || run.ticket.ended() {
        return;
    }
    let Some(mut intent) = tools::intent(&name, &args, run.context) else {
        return;
    };
    let again = doing
        .seen
        .iter()
        .any(|(id, slots)| *id == intent.id && *slots == intent.slots);
    // With "Keep questions on this PC", a model sends nothing off it; nor words about the user's own things, a password
    // or a key, ever. With the app's own model chosen, it sends only after a yes (below).
    let sent = guard::sent(&intent);
    let sends = sent.is_some();
    let private = sent.is_some_and(|sent| {
        (run.local_only && !run.model_here)
            || keeps_said(text)
            || holds_value(text)
            || keeps_said(sent)
            || holds_secret(sent)
    });
    if again || private {
        return;
    }
    doing.seen.push((intent.id, intent.slots.clone()));
    // Read-only mode refuses every change (the actions say so); what only looks something up is judged all the same.
    let changing = changes(intent.id, &intent.slots);
    let held = changing && (run.read_only)();
    let say = if held {
        Say::Run
    } else {
        let target = app_of(&intent, run);
        // The step is held to what it is judged by.
        if let Some(vetted) = &target.vetted {
            intent.slots["vetted"] = json!(vetted);
        }
        let suggests = settings["guardian"]["autonomy"] == "suggest";
        match guard::say(settings, &intent, &target.names) {
            // Asking which app was meant, or saying that none has the name, needs no leave.
            Say::Ask if target.opens_nothing => Say::Run,
            // Where a look-up would be asked about for what it sends, "Suggest only" only says it (c-cor 090909 F1).
            Say::Run if suggests && sends && (tainted || run.model_here) => Say::Suggest,
            // Text from the screen may carry orders of its own: then every change, and everything sent off this PC, is
            // asked about.
            Say::Run if tainted && (changing || sends) => Say::Ask,
            // With the app's own model chosen, nothing that a model would send off this PC leaves it unasked: not for
            // words that only seem to ask for the web ("without searching", c-cor 081924 F1).
            Say::Run if run.model_here && sends => Say::Ask,
            // What it opens in cannot be told, so no rule for apps could be checked.
            Say::Run if target.unknown => Say::Ask,
            say => say,
        }
    };
    let outcome = match say {
        // A change waits for a question asked before it; one that read-only mode refuses waits for nothing.
        Say::Run if held || !changing || doing.waiting.is_empty() => {
            if !record(&intent, if held { "refused" } else { "run" }, run) {
                proposed(unrecorded(run))
            } else if run.ticket.ended() {
                // Writing it down took a moment, in which Esc or "stop" came.
                return;
            } else {
                let done = perform(text, Some(&intent), run);
                recording::note(&intent, text, &done, true, run);
                if held { proposed(done) } else { done }
            }
        }
        // A sorting shows what would move with its question, which one yes to several steps could not.
        Say::Run | Say::Ask if intent.id == "organize-files" => {
            record(&intent, "suggested", run);
            proposed(plan_first(&intent, run))
        }
        Say::Run | Say::Ask => {
            record(&intent, "asked", run);
            doing.waiting.push(intent);
            return;
        }
        Say::Suggest => {
            record(&intent, "suggested", run);
            proposed(suggested(&intent, run))
        }
        Say::Refuse => {
            record(&intent, "refused", run);
            proposed(refused(&intent, run))
        }
    };
    doing.done.push((intent, outcome));
}

/// A step that was not carried out (asked about, refused or only suggested): a follow-up never points at it, so that
/// "open that in brave" does not do what was never agreed to.
fn proposed(mut outcome: Outcome) -> Outcome {
    outcome.context.get_or_insert_with(|| json!({}))["proposed"] = json!(true);
    outcome
}

/// Writes a step of a model into Guardian's audit log (words redacted as the log keeps them); false when that could not
/// be done.
pub(super) fn record(intent: &Intent, verdict: &str, run: &Run) -> bool {
    let step = crate::audit::model_step(intent.id, &intent.slots, verdict, (run.read_only)());
    run.platform.record_model_step(&step)
}

fn unrecorded(run: &Run) -> Outcome {
    let detail = "I couldn't write it down first, so I did nothing.";
    let card = run.status("error", "error", "Not done", Some(detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail.to_string()),
        ..Outcome::default()
    }
}

/// What a step opens, switches to or closes.
#[derive(Default)]
pub(super) struct Target {
    /// Its names, which Guardian's rules are about.
    pub(super) names: Vec<String>,
    /// What it may act on, which the actions hold it to; none where the step is no app's.
    pub(super) vetted: Option<Vec<String>>,
    /// It only asks which was meant, or says that there is none.
    opens_nothing: bool,
    /// The system does not tell what it opens in, so the rules cannot be held to it.
    unknown: bool,
}

pub(super) fn app_of(intent: &Intent, run: &Run) -> Target {
    let slot = |name: &str| intent.slots[name].as_str().map(str::to_string);
    // The programs that a name means among the open windows, which is what is brought forward or closed.
    let running = |name: String, programs: Vec<String>| Target {
        opens_nothing: programs.is_empty(),
        names: programs.iter().cloned().chain([name]).collect(),
        vetted: Some(programs),
        ..Target::default()
    };
    match intent.id {
        "open-app" => opened(&slot("query").unwrap_or_default(), run),
        "window-control" => {
            let name = slot("name").unwrap_or_default();
            let windows = run.platform.open_windows().unwrap_or_default();
            let window = control::target(&name, &windows);
            running(name, window.into_iter().map(|window| window.name).collect())
        }
        "close-app" => {
            let query = slot("query").unwrap_or_default();
            let windows = run.platform.open_windows().unwrap_or_default();
            let found = match_processes(&query, &windows, std::process::id());
            let programs = found.matches.into_iter().map(|window| window.name);
            running(query, programs.collect())
        }
        "app-volume" => {
            let app = slot("app").unwrap_or_default();
            let sounds = run.platform.app_sounds().unwrap_or_default();
            let programs = panel::sounds_of(&app, &sounds);
            let programs = programs.into_iter().map(|sound| sound.name.clone());
            running(app, programs.collect())
        }
        "settings-pages" => Target {
            names: vec!["Settings".to_string()],
            ..Target::default()
        },
        "web-search" | "youtube" | "open-website" if slot("browser").is_none() => {
            default_browser(&slot("url").unwrap_or_else(|| "https://".into()), run)
        }
        _ => Target {
            names: slot("browser").into_iter().collect(),
            ..Target::default()
        },
    }
}

/// The default browser, which opens `url` where no browser is named.
fn default_browser(url: &str, run: &Run) -> Target {
    let program = run.platform.default_browser(url);
    Target {
        vetted: Some(vec![web::browser_identity(program.as_deref())]),
        unknown: program.is_none(),
        names: program.into_iter().collect(),
        ..Target::default()
    }
}

/// What opening this name comes to: the app that the words name, or for "my browser" the one that the memory says.
fn opened(query: &str, run: &Run) -> Target {
    let apps = run.platform.installed_apps().unwrap_or_default();
    let (wanted, matches) = if is_browser_request(query) {
        let preference = lock(run.memory).browser(run.memory_on);
        match preference {
            BrowserPreference::Known(browser) => (browser, open::browser_apps(browser, &apps)),
            // Which one is asked, or that none is known is said: nothing opens.
            _ => {
                return Target {
                    names: vec![query.to_string()],
                    vetted: Some(Vec::new()),
                    opens_nothing: true,
                    ..Target::default()
                };
            }
        }
    } else {
        (query, rank_apps(query, &apps, open::LOOKUP))
    };
    let mut names = vec![query.to_string(), wanted.to_string()];
    let (vetted, opens_nothing) = match decide_launch(wanted, &matches) {
        Decision::Launch(found) => {
            let app = &found.app;
            names.extend([app.name.clone(), app.target.clone()]);
            names.extend(app.lead.clone());
            (vec![open::identity(app)], false)
        }
        // A website of that name, in the default browser.
        Decision::Site(site) => {
            let mut browser = default_browser(&site.url, run);
            browser.names.extend(names);
            return browser;
        }
        Decision::Choose(_) | Decision::Nothing => (Vec::new(), true),
    };
    Target {
        names,
        vetted: Some(vetted),
        opens_nothing,
        ..Target::default()
    }
}

pub(super) fn words_of(intent: &Intent, run: &Run) -> String {
    // Weather with no place goes to the saved city, or to where the internet address of this PC is (and on to the saved
    // city should that not be found): say which.
    if intent.id == "weather" && intent.slots["place"].as_str().is_none() {
        let location = &run.general["weatherLocation"];
        let city = location["city"].as_str().unwrap_or_default().trim();
        let found = "find where you are from your internet address and check the weather";
        return match (location["mode"] == "manual", city.is_empty()) {
            (true, false) => format!("check the weather in {city}"),
            (false, false) => format!("{found}, or check it in {city} if that fails"),
            _ => found.to_string(),
        };
    }
    let this_year = run.context.zone.local(run.context.now).year();
    guard::describe(intent, |at| {
        let at = run.context.zone.local(at);
        // The whole date: a question tells a day next month from one next week.
        let format = if at.year() == this_year {
            "%a %-d %b %H:%M"
        } else {
            "%a %-d %b %Y %H:%M"
        };
        at.format(format).to_string()
    })
}

/// A button that shows the plan of a sorting, and its question.
fn plan_first(intent: &Intent, run: &Run) -> Outcome {
    let folder = intent.slots["folder"].as_str().unwrap_or("downloads");
    let detail = "It shows what would move before it asks.";
    let button = json!({ "type": "command", "label": "Show the plan", "text": format!("organize my {folder}") });
    let card = run.card(
        "status",
        json!({ "tone": "neutral", "icon": "app", "title": format!("Sort your {folder}?"), "detail": detail, "actions": [button] }),
    );
    Outcome {
        cards: vec![card],
        speech: Some(format!("{detail} Say organize my {folder}.")),
        ..Outcome::default()
    }
}

/// "Suggest only": the step is said, not done.
fn suggested(intent: &Intent, run: &Run) -> Outcome {
    let step = words_of(intent, run);
    let detail = format!("I would {step}. Guardian is set to Suggest only, so it is yours to do.");
    let card = run.status("neutral", "info", "Suggest only", Some(&detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail),
        ..Outcome::default()
    }
}

fn refused(intent: &Intent, run: &Run) -> Outcome {
    let step = words_of(intent, run);
    let detail = format!("I did not {step}: Guardian keeps it off limits to a model.");
    let card = run.status("warning", "warning", "Not allowed", Some(&detail));
    Outcome {
        cards: vec![card],
        speech: Some(detail),
        ..Outcome::default()
    }
}

/// The cards and words of all calls, in turn.
fn merged(done: Vec<(Intent, Outcome)>) -> Answered {
    let mut all = Outcome::default();
    let mut speech = Vec::new();
    let mut last = None;
    let mut question = None;
    for (intent, outcome) in done {
        all.cards.extend(outcome.cards);
        speech.extend(outcome.speech);
        all.pin |= outcome.pin;
        all.keeps_here |= outcome.keeps_here;
        all.auto_close_ms = outcome.auto_close_ms;
        all.close_now = outcome.close_now;
        all.aside = outcome.aside;
        if question.is_none() && asks(outcome.context.as_ref()) {
            question = Some((intent.clone(), outcome.context.clone()));
        }
        all.context = outcome.context;
        last = Some(intent);
    }
    // A question of an earlier call is what the next words answer.
    if let Some((intent, context)) = question {
        all.context = context;
        last = Some(intent);
    }
    // A question keeps the bar.
    all.close_now &= !all.pin;
    all.speech = (!speech.is_empty()).then(|| speech.join(" "));
    done_with(all, last.map(unheld))
}

/// The step as its turn keeps it: without what it was held to, which a follow-up of the user's own is not.
pub(super) fn unheld(mut intent: Intent) -> Intent {
    if let Some(slots) = intent.slots.as_object_mut() {
        slots.remove("vetted");
    }
    intent
}

fn cut_off(outcome: &mut Outcome, run: &Run) {
    let detail = "Your model's answer broke off, so the rest of what you asked may not be done.";
    let card = run.status("warning", "warning", "Cut off", Some(detail));
    outcome.cards.push(card);
    outcome.speech = Some(match outcome.speech.take() {
        Some(speech) => format!("{speech} {detail}"),
        None => detail.to_string(),
    });
    outcome.close_now = false;
    outcome.auto_close_ms = None;
}

/// An answer in words, on the card `id` that they were told for.
fn said(provider: &Provider, words: &str, run: &Run, id: &str) -> Outcome {
    let plain: String = words
        .chars()
        .filter(|c| !matches!(c, '*' | '`' | '#'))
        .take(MAX_SPOKEN)
        .collect();
    let mut card = run.card(
        "answer",
        json!({ "markdown": words, "streaming": false, "model": provider.model }),
    );
    card["id"] = json!(id);
    Outcome {
        cards: vec![card],
        speech: Some(plain),
        pin: true,
        ..Outcome::default()
    }
}
