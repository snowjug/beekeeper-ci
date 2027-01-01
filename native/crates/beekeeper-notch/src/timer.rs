// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! How the timer's time shows. The app reads what is typed (`beekeeper_core::panel::timer`) and runs the timer.

/// "25:00", e oltre l'ora "1:25:00".
pub fn orologio(s: u32) -> String {
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_orologio() {
        assert_eq!(
            [0, 65, 3599, 3600, 5405].map(orologio),
            ["00:00", "01:05", "59:59", "1:00:00", "1:30:05"]
        );
    }
}
