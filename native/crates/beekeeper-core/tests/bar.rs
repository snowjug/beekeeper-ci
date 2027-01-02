//! The bar's place on the screen and its showing and hiding.

use std::sync::atomic::{AtomicU64, Ordering};

use beekeeper_core::bar::{
    BLUR_GRACE_MS, Bar, RENEW_AT_MOST_MS, REPLY_SETTLE_MS, Rect, accent_hex, assistant_bounds,
    numbered, own_voice, pick_screen, sizes, theme,
};
use beekeeper_core::security::may_record;
use serde_json::json;

#[test]
fn a_look_that_changed_while_it_was_read_is_read_again() {
    let number = AtomicU64::new(1);
    let mut looks = ["old", "new"].into_iter();
    let read = numbered(&number, || {
        let look = looks.next().unwrap();
        // The theme changes while the first one is read.
        if look == "old" {
            number.fetch_add(1, Ordering::SeqCst);
        }
        look
    });
    assert_eq!(read, (2, "new"));
}

#[test]
fn a_chosen_theme_stands_and_system_follows_the_system() {
    assert_eq!(theme("light", true), "light");
    assert_eq!(theme("dark", false), "dark");
    assert_eq!(theme("system", true), "dark");
    assert_eq!(theme("system", false), "light");
}

fn screen() -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    }
}

#[test]
fn the_window_is_centred_and_its_card_rests_above_the_taskbar() {
    let work = Rect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
    };
    let s = sizes();
    let bounds = assistant_bounds(screen(), work, 1.0);
    assert_eq!(bounds.width, s.width + 2.0 * s.padding);
    assert_eq!(bounds.x, ((1920.0 - bounds.width) / 2.0).round());
    // The bottom of the window is below the card by the padding, and not past the screen.
    assert_eq!(
        bounds.y + bounds.height,
        1040.0 - s.bottom_margin + s.padding
    );
    assert_eq!(
        bounds.height,
        (s.max_height + 2.0 * s.padding).min(1040.0 - s.bottom_margin)
    );
}

#[test]
fn scales_with_the_screen_and_stays_on_a_small_one() {
    let work = Rect {
        x: -2880.0,
        y: 0.0,
        width: 2880.0,
        height: 1800.0,
    };
    let screen = Rect {
        x: -2880.0,
        y: 0.0,
        width: 2880.0,
        height: 1800.0,
    };
    let big = assistant_bounds(screen, work, 1.5);
    assert_eq!(
        big.width,
        ((sizes().width + 2.0 * sizes().padding) * 1.5).round()
    );
    assert!(big.x >= -2880.0 && big.x + big.width <= 0.0);
    assert!(big.y + big.height <= 1800.0);
    let tiny = Rect {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 200.0,
    };
    assert_eq!(assistant_bounds(tiny, tiny, 1.0).height, 240.0);
    // A narrow screen at 200%: the window is no wider than it, and the page fits its bar inside.
    let narrow = Rect {
        x: 0.0,
        y: 0.0,
        width: 1280.0,
        height: 800.0,
    };
    let bounds = assistant_bounds(narrow, narrow, 2.0);
    assert_eq!((bounds.x, bounds.width), (0.0, 1280.0));
}

#[test]
fn a_loss_of_focus_hides_it_only_when_it_is_up_unpinned_and_not_just_shown() {
    let mut bar = Bar::default();
    assert!(!bar.blur_hides(10_000));
    bar.show(1_000);
    assert!(!bar.blur_hides(1_000 + BLUR_GRACE_MS - 1));
    assert!(bar.blur_hides(1_000 + BLUR_GRACE_MS));
    bar.set_pinned(true);
    assert!(!bar.blur_hides(5_000));
    assert!(bar.hide(false).is_some());
    assert!(bar.hide(false).is_none());
    bar.show(9_000);
    assert!(
        bar.blur_hides(9_000 + BLUR_GRACE_MS),
        "a new showing is not pinned"
    );
    // While something of its own has the keys (arranged windows, a question of the system).
    bar.hold();
    bar.hold();
    bar.release();
    assert!(!bar.blur_hides(20_000));
    bar.release();
    assert!(bar.blur_hides(20_000));
}

#[test]
fn the_fallback_of_a_hide_does_nothing_once_the_bar_was_shown_or_hidden_again() {
    let mut bar = Bar::default();
    bar.show(0);
    let first = bar.hide(false).expect("it was up");
    assert!(bar.still_hides(first));
    bar.show(100);
    assert!(!bar.still_hides(first));
    let second = bar.hide(false).expect("it was up");
    assert!(
        !bar.still_hides(first),
        "the newer leaving has its own time"
    );
    assert!(bar.still_hides(second));
}

#[test]
fn a_hidden_page_that_recorded_is_loaded_anew_once_its_reply_is_done() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    assert_eq!(bar.renewal(10, true), None, "it is shown");
    bar.hide(true);
    assert_eq!(bar.renewal(100, true), Some(false), "a reply is on its way");
    assert_eq!(bar.renewal(5_000, false), Some(false), "it may be said yet");
    assert_eq!(bar.renewal(5_000 + REPLY_SETTLE_MS, false), Some(true));
    assert_eq!(bar.renewal(9_000, false), None, "once");
    // One that is always busy does not keep its page for ever.
    bar.show(9_000);
    bar.gave_microphone();
    bar.hide(true);
    assert_eq!(bar.renewal(10_000, true), Some(false));
    assert_eq!(bar.renewal(10_000 + RENEW_AT_MOST_MS, true), Some(true));
    // A window that did not come up is not up: nothing may record there (c-sec 042621 F3).
    bar.show(100);
    bar.not_shown();
    assert!(!may_record("assistant", bar.visible(), false));
}

#[test]
fn a_stop_or_a_reply_claimed_unseen_does_not_keep_a_page_that_recorded() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    bar.hide(false);
    // Nothing was on its way when it went: speaking that the page tells of from then on does not keep it, not even
    // before its first renewal.
    assert_eq!(bar.renewal(100, true), Some(false), "it may be said yet");
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, true), Some(true));
    bar.show(10_000);
    bar.gave_microphone();
    bar.hide(true);
    bar.stop();
    assert_eq!(
        bar.renewal(10_001, true),
        Some(true),
        "Esc waits for no reply"
    );
}

#[test]
fn a_page_is_believed_to_speak_only_a_reply_that_was_made_for_it() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.set_speaking(true);
    assert!(!bar.speaking(), "nothing was made for it to say");
    let page = bar.request_started();
    bar.request_ended(page, true);
    bar.set_speaking(true);
    assert!(bar.speaking() && bar.busy());
    bar.set_speaking(false);
    bar.set_speaking(true);
    assert!(!bar.speaking(), "that reply was said to its end");
}

#[test]
fn a_rejected_or_silent_request_lets_no_page_claim_to_speak() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    // A request that is rejected, say: it fails before anything is made to say, though the page claims it speaks while
    // it is worked on.
    let asked = bar.request_started();
    bar.set_speaking(true);
    assert!(bar.speaking(), "a reply may be on its way");
    bar.request_ended(asked, false);
    assert!(!bar.speaking() && !bar.busy());
    bar.set_speaking(true);
    assert!(!bar.speaking());
    bar.hide(bar.busy());
    assert_eq!(
        bar.renewal(100, bar.busy()),
        Some(false),
        "it may be said yet"
    );
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, bar.busy()), Some(true));
}

#[test]
fn a_page_loaded_anew_is_granted_nothing_of_the_one_before() {
    let mut bar = Bar::default();
    bar.show(0);
    let made = bar.request_started();
    bar.request_ended(made, true);
    let under_way = bar.request_started();
    bar.new_page();
    bar.set_speaking(true);
    assert!(
        !bar.speaking() && !bar.busy(),
        "nothing of the page before counts"
    );
    bar.request_ended(under_way, true);
    bar.set_speaking(true);
    assert!(!bar.speaking());
}

#[test]
fn only_what_was_under_way_when_the_bar_went_keeps_a_hidden_page() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.hide(bar.busy());
    assert_eq!(
        bar.renewal(100, bar.busy()),
        Some(false),
        "it may say something"
    );
    // What the hidden page asks for from now on keeps nothing, however much overlaps, nor lets it claim to speak.
    let later = bar.request_started();
    bar.request_ended(asked, false);
    let more = bar.request_started();
    bar.set_speaking(true);
    assert!(!bar.speaking());
    assert_eq!(bar.renewal(200, bar.busy()), Some(false), "settling");
    assert_eq!(bar.renewal(200 + REPLY_SETTLE_MS, bar.busy()), Some(true));
    bar.request_ended(later, false);
    bar.request_ended(more, false);
}

#[test]
fn a_reply_made_just_before_the_bar_went_is_waited_for() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.request_ended(asked, true);
    // The page has not had it yet, nor asked for its voice.
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    let voice = bar.synthesis_started();
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, bar.busy()), Some(false));
    bar.request_ended(voice, true);
    bar.set_speaking(true);
    assert!(bar.speaking(), "its voice is played");
}

#[test]
fn a_reply_not_said_lets_a_hidden_page_neither_claim_to_speak_nor_ask_for_more() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.request_ended(asked, true);
    bar.hide(bar.busy());
    bar.set_speaking(true);
    assert!(!bar.speaking());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    // A request is no voice of that reply, even one that answers with words.
    let more = bar.request_started();
    bar.set_speaking(true);
    bar.request_ended(more, true);
    bar.set_speaking(true);
    assert!(!bar.speaking());
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, bar.busy()), Some(true));
}

#[test]
fn a_voice_that_has_ended_authorizes_no_more() {
    let answered = || {
        let mut bar = Bar::default();
        bar.show(0);
        bar.gave_microphone();
        let asked = bar.request_started();
        bar.request_ended(asked, true);
        bar
    };
    // Said in part before the bar went, with the Windows voice: it goes on to its end, once.
    let mut bar = answered();
    bar.set_own_voice(true);
    bar.set_speaking(true);
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    bar.set_speaking(false);
    assert_eq!(bar.renewal(200, bar.busy()), Some(false));
    bar.set_speaking(true);
    assert_eq!(bar.renewal(200 + REPLY_SETTLE_MS, bar.busy()), Some(true));
    // And with the natural voice: no other voice of it is waited for.
    let mut bar = answered();
    let voice = bar.synthesis_started();
    bar.request_ended(voice, true);
    bar.set_speaking(true);
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    bar.set_speaking(false);
    assert_eq!(bar.renewal(200, bar.busy()), Some(false));
    bar.synthesis_started();
    assert_eq!(bar.renewal(200 + REPLY_SETTLE_MS, bar.busy()), Some(true));
}

#[test]
fn a_natural_reply_is_said_unseen_only_once_its_voice_is_made() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    bar.request_ended(asked, true);
    assert_eq!(bar.renewal(200, bar.busy()), Some(false));
    bar.set_speaking(true);
    assert!(!bar.speaking());
    assert_eq!(bar.renewal(200 + REPLY_SETTLE_MS, bar.busy()), Some(true));
}

#[test]
fn a_voice_made_just_before_the_bar_went_is_not_cut_when_it_arrives() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.request_ended(asked, true);
    let voice = bar.synthesis_started();
    bar.request_ended(voice, true);
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    bar.set_speaking(true);
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, bar.busy()), Some(false));
}

#[test]
fn a_voice_that_failed_lets_no_hidden_page_claim_to_speak() {
    // Failed (of whitespace, say) or made, before the bar went or after.
    for (made, before) in [(false, true), (false, false), (true, true), (true, false)] {
        let mut bar = Bar::default();
        bar.show(0);
        bar.gave_microphone();
        let asked = bar.request_started();
        bar.request_ended(asked, true);
        let synthesize = |bar: &mut Bar| {
            let voice = bar.synthesis_started();
            bar.request_ended(voice, made);
        };
        if before {
            synthesize(&mut bar);
        }
        bar.hide(bar.busy());
        if !before {
            synthesize(&mut bar);
        }
        assert_eq!(bar.renewal(0, bar.busy()), Some(false));
        bar.set_speaking(true);
        assert_eq!(bar.speaking(), made, "made {made}, before {before}");
        let renewed = bar.renewal(REPLY_SETTLE_MS, bar.busy());
        assert_eq!(renewed, Some(!made), "made {made}, before {before}");
    }
}

#[test]
fn an_earlier_answers_voice_is_not_the_latest_ones() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let first = bar.request_started();
    bar.request_ended(first, true);
    let old = bar.synthesis_started();
    let second = bar.request_started();
    bar.hide(bar.busy());
    bar.request_ended(second, true);
    bar.request_ended(old, true);
    bar.set_speaking(true);
    assert!(!bar.speaking());
    // The latest answer's voice is still waited for, however long it takes.
    let voice = bar.synthesis_started();
    assert_eq!(bar.renewal(0, bar.busy()), Some(false));
    assert_eq!(bar.renewal(10 * REPLY_SETTLE_MS, bar.busy()), Some(false));
    bar.request_ended(voice, true);
    bar.set_speaking(true);
    assert!(bar.speaking());
}

#[test]
fn only_the_systems_voice_is_the_pages_own() {
    // A saved Azure or ElevenLabs choice is said by the app: in that voice where it is set up, else the natural one.
    for engine in ["natural", "azure", "elevenlabs"] {
        let voice = json!({ "ttsEnabled": true, "ttsEngine": engine });
        assert!(!own_voice(&voice, true), "{engine}");
        assert!(
            own_voice(&voice, false),
            "{engine}, with no natural voice there"
        );
    }
    assert!(own_voice(&json!({ "ttsEngine": "system" }), true));
    let muted = json!({ "ttsEnabled": false, "ttsEngine": "system" });
    assert!(!own_voice(&muted, false));
}

#[test]
fn a_reply_said_in_the_pages_own_voice_is_waited_for() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.request_ended(asked, true);
    bar.set_own_voice(true);
    bar.hide(bar.busy());
    assert_eq!(bar.renewal(100, bar.busy()), Some(false));
    // The Windows voice: no synthesis tells of it.
    bar.set_speaking(true);
    assert_eq!(bar.renewal(100 + REPLY_SETTLE_MS, bar.busy()), Some(false));
    bar.set_speaking(false);
    bar.set_speaking(true);
    assert!(!bar.speaking(), "said once");
}

#[test]
fn a_reply_made_for_a_hidden_page_is_waited_for_while_its_voice_is_made() {
    let mut bar = Bar::default();
    bar.show(0);
    bar.gave_microphone();
    let asked = bar.request_started();
    bar.hide(bar.busy());
    bar.request_ended(asked, true);
    // Its voice is made: a synthesis that began after the bar went. Only one is waited for.
    let voice = bar.synthesis_started();
    let later = 10 * REPLY_SETTLE_MS;
    assert_eq!(bar.renewal(later, bar.busy()), Some(false));
    let another = bar.synthesis_started();
    bar.request_ended(voice, true);
    assert!(!bar.busy());
    bar.request_ended(another, true);
    bar.set_speaking(true);
    assert_eq!(
        bar.renewal(2 * later, bar.busy()),
        Some(false),
        "it is said"
    );
    bar.set_speaking(false);
    assert_eq!(
        bar.renewal(2 * later + 1, bar.busy()),
        Some(false),
        "settling"
    );
    assert_eq!(
        bar.renewal(2 * later + 1 + REPLY_SETTLE_MS, bar.busy()),
        Some(true)
    );
}

#[test]
fn a_pointer_between_screens_takes_the_nearest() {
    let at = |x: f64| Rect {
        x,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    };
    let screens = [at(0.0), at(200.0)];
    assert_eq!(pick_screen(&screens, 250.0, 50.0), Some(1));
    assert_eq!(pick_screen(&screens, 170.0, 50.0), Some(1));
    assert_eq!(pick_screen(&screens, 130.0, 50.0), Some(0));
    assert_eq!(pick_screen(&screens, 50.0, -40.0), Some(0));
    assert_eq!(pick_screen(&[], 0.0, 0.0), None);
}

#[test]
fn the_accent_is_a_preset_or_the_users_colour() {
    assert_eq!(accent_hex("amber", "#000000"), "#ffc94d");
    assert_eq!(accent_hex("custom", "#0a0b0c"), "#0a0b0c");
    assert_eq!(accent_hex("custom", "red"), "#5bb8ff");
    assert_eq!(accent_hex("made-up", "#0a0b0c"), "#5bb8ff");
    // The default of before 2 January 2027
    assert_eq!(accent_hex("honey", "#0a0b0c"), "#5bb8ff");
}
