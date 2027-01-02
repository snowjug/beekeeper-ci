use std::cell::RefCell;

use beekeeper_core::login::{LoginItem, follow, turned_off};
use beekeeper_core::settings::{defaults, patched};
use serde_json::json;

#[derive(Default)]
struct Registration {
    on: RefCell<bool>,
    changes: RefCell<Vec<bool>>,
    broken: bool,
}

impl LoginItem for Registration {
    fn is_on(&self) -> bool {
        *self.on.borrow()
    }

    fn set(&self, on: bool) -> Result<(), String> {
        if self.broken {
            return Err("denied".to_string());
        }
        *self.on.borrow_mut() = on;
        self.changes.borrow_mut().push(on);
        Ok(())
    }
}

#[test]
fn a_start_switched_off_in_windows_stays_off_and_the_setting_says_so() {
    struct Switched(bool);
    impl LoginItem for Switched {
        fn is_on(&self) -> bool {
            false
        }
        fn set(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn turned_off_in_windows(&self) -> bool {
            self.0
        }
    }
    let on = patched(
        &defaults(),
        &json!({ "general": { "startWithWindows": true } }),
    )
    .unwrap();
    assert!(turned_off(&on, &Switched(true)));
    assert!(!turned_off(&on, &Switched(false)));
    assert!(!turned_off(&defaults(), &Switched(true)));
}

#[test]
fn the_start_at_sign_in_follows_the_setting() {
    let on = patched(
        &defaults(),
        &json!({ "general": { "startWithWindows": true } }),
    )
    .unwrap();
    let item = Registration::default();
    follow(&defaults(), &item).unwrap();
    for settings in [&on, &on, &defaults()] {
        follow(settings, &item).unwrap();
    }
    assert_eq!(*item.changes.borrow(), [true, false]);
    assert!(!item.is_on());
    let broken = Registration {
        broken: true,
        ..Registration::default()
    };
    assert_eq!(follow(&on, &broken), Err("denied".to_string()));
}
