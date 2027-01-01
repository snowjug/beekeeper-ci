use beekeeper_core::commands::{Context, natural::understand_naturally};
use chrono::Utc;
use serde_json::json;

fn read(say: &str) -> Option<(&'static str, serde_json::Value)> {
    let context = Context {
        now: 1_781_519_400_000,
        zone: &Utc,
        heard: true,
        turns: &[],
    };
    understand_naturally(say, &context)
        .0
        .map(|intent| (intent.id, intent.slots))
}

fn id(say: &str) -> Option<&'static str> {
    read(say).map(|(id, _)| id)
}

#[test]
fn an_app_that_is_needed_is_opened() {
    assert_eq!(id("i need notepad"), Some("open-app"));
    assert_eq!(id("i need a break"), None);
}

#[test]
fn a_polite_request_is_read_as_the_plain_one() {
    for (say, wanted) in [
        ("could you bring up the word window", "window-control"),
        ("can you lower the sound", "volume"),
        (
            "hey there, could you please shut chrome down now",
            "close-app",
        ),
        (
            "alright beekeeper, would you turn off wifi",
            "settings-pages",
        ),
        ("can you show the desktop, please", "arrange-windows"),
    ] {
        assert_eq!(id(say), Some(wanted), "{say}");
    }
    assert_eq!(
        read("could you bring up the word window").unwrap().1["name"],
        json!("word")
    );
}

#[test]
fn plain_requests_are_read_without_a_model() {
    for (say, wanted) in [
        ("shut chrome down please", "close-app"),
        ("shut my computer down", "power"),
        ("go back to the previous song", "media"),
        ("give me half an hour on the timer", "timer"),
        ("give me 5 minutes on the timer", "timer"),
        ("give me 5 more minutes on the timer", "timer-control"),
        ("don't let me forget to pay the bill at 8 pm", "reminder"),
        ("is my laptop about to die", "battery"),
        ("turn the sound down a bit", "volume"),
        ("lower the sound", "volume"),
        ("turn the volume all the way up", "volume"),
        ("brightness all the way down", "brightness"),
        ("music chalu karo", "media"),
        ("म्यूजिक चालू कर दो", "media"),
        ("turn off wifi", "settings-pages"),
        ("switch bluetooth on", "settings-pages"),
        ("turn on night light", "settings-pages"),
        ("show the desktop", "arrange-windows"),
        ("volume half", "volume"),
        ("bring up the word window", "window-control"),
        ("pull up youtube on brave and play lofi", "youtube"),
        ("lock the screen, i'm stepping away", "lock"),
        ("i can't hear anything, raise the volume", "volume"),
        ("the screen is too dim, make it brighter", "brightness"),
        (
            "i can't connect my headphones, open bluetooth settings",
            "settings-pages",
        ),
        ("पंद्रह प्रतिशत ऑफ दो हज़ार कितना होता है", "calculate"),
    ] {
        assert_eq!(id(say), Some(wanted), "{say}");
    }
    assert_eq!(
        read("don't let me forget to Call Dr. Rao at 8 pm")
            .unwrap()
            .1["text"],
        json!("Call Dr. Rao")
    );
    for (say, wanted) in [
        (
            "turn down the sound",
            json!({ "action": "step", "direction": "down" }),
        ),
        (
            "raise the sound",
            json!({ "action": "step", "direction": "up" }),
        ),
        (
            "turn up the volume all the way",
            json!({ "action": "set", "percent": 100 }),
        ),
        (
            "volume all the way down",
            json!({ "action": "set", "percent": 0 }),
        ),
    ] {
        let (_, slots) = read(say).unwrap();
        for (key, value) in wanted.as_object().unwrap() {
            assert_eq!(&slots[key], value, "{say}: {slots}");
        }
    }
}

#[test]
fn what_is_only_felt_or_half_said_runs_nothing() {
    for say in [
        "it's too loud",
        "my screen is too bright",
        "shut up",
        "i'm going to close chrome, open notepad",
        "don't, close chrome",
    ] {
        assert!(
            id(say).is_none_or(|id| id != "close-app" && id != "power"),
            "{say}: {:?}",
            read(say)
        );
    }
    assert_eq!(id("it's too loud"), None);
    assert_eq!(id("i'm going to close chrome, open notepad"), None);
}
