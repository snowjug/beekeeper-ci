//! The live figures of what Beekeeper uses that the notch's settings show (native/NOTCH-PARITY.md A170): this program and
//! those it runs.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use beekeeper_platform::notch::usage::Meter;

const HOLD: &str = "BK_USAGE_HOLD";
const HELD_MB: usize = 96;

/// Not a test: what the test below runs of a copy of this program, which holds memory until its input closes.
#[test]
fn holder() {
    if std::env::var_os(HOLD).is_none() {
        return;
    }
    let held = std::hint::black_box(vec![1u8; HELD_MB << 20]);
    println!("\nheld");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    drop(held);
}

#[test]
fn what_it_uses_counts_this_program_and_those_it_runs() {
    let mut meter = Meter::default();
    let alone = meter.read();
    assert_eq!(
        alone.cpu, None,
        "the first look has nothing to compare with"
    );
    assert!(alone.mb > 0.5, "{alone:?}");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "holder", "--nocapture", "--test-threads=1"])
        .env(HOLD, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(said.any(|line| line.unwrap() == "held"));
    let end = Instant::now() + Duration::from_millis(600);
    while Instant::now() < end {
        std::hint::spin_loop();
    }
    let with = meter.read();
    drop(child.stdin.take());
    child.wait().unwrap();
    assert!(with.mb > alone.mb + 64.0, "{alone:?} {with:?}");
    assert!(with.cpu.is_some_and(|cpu| cpu > 0.0), "{with:?}");
    let _ = writeln!(
        std::io::stderr(),
        "notch seen A170: {:.1}% of the processors and {:.0} MB, with a program it runs holding {HELD_MB} MB",
        with.cpu.unwrap_or_default(),
        with.mb
    );
}
