//! The command rules (`rules/`), most specific first: the first that recognises an utterance wins.

mod answers;
mod apps;
mod assistant;
mod common;
mod files;
mod info;
mod productivity;
mod system;

use super::utterance::Utterance;

/// The English command that a Hindi or Hinglish utterance means.
type Rule = fn(&Utterance) -> Option<String>;

const RULES: &[Rule] = &[
    assistant::stop,
    assistant::help,
    assistant::circle,
    assistant::briefing,
    assistant::repeat,
    assistant::dictate,
    productivity::copy,
    system::power,
    system::lock,
    system::recycle_bin,
    system::screenshot,
    system::dark_mode,
    system::dashboard,
    system::settings,
    system::volume,
    system::brightness,
    system::media,
    productivity::timer,
    productivity::alarm,
    productivity::reminder,
    productivity::notes,
    info::time,
    info::weather,
    info::battery,
    info::system_info,
    info::calculate,
    info::convert,
    info::define,
    files::picked,
    files::find,
    apps::open_two,
    apps::search,
    apps::open,
    apps::close,
    info::weather_follow_up,
    answers::duration,
    answers::clock,
];

/// An agreeing word ("ठीक है") only counts as an answer on its own; next to a command it is dropped.
pub fn translate(u: &Utterance) -> Option<String> {
    if let Some(yes) = answers::yes(u) {
        return Some(yes);
    }
    let run = |u: &Utterance| RULES.iter().find_map(|rule| rule(u));
    if !u.has(&["YES"]) {
        return run(u);
    }
    let toks = u.toks.iter().filter(|token| token.sym != "YES").cloned();
    run(&Utterance {
        toks: toks.collect(),
    })
}
