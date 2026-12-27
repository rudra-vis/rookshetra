//! The day it is where the person is (Step 10bo).

use time::{Date, OffsetDateTime};

/// Today, by this computer's own clock and time zone. By the world's clock a new day began at 05:30 in India: puzzles
/// came due then, and what was done after midnight counted for the day before.
pub fn today() -> Date {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .date()
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    const ASKED: &str = "COACH_TEST_SAY_THE_DAY";

    /// The day in a time zone, asked of a second run of this test: a program reads its zone when it starts.
    fn day_in(zone: &str) -> String {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "clock::tests::s10bo_25_a_new_day_starts_at_midnight_where_the_person_is",
            ])
            .args(["--nocapture"])
            .env(ASKED, "1")
            .env("TZ", zone)
            .output()
            .unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        let (_, day) = said.split_once("day=").unwrap();
        day.chars().take(10).collect()
    }

    #[test]
    fn s10bo_25_a_new_day_starts_at_midnight_where_the_person_is() {
        if std::env::var_os(ASKED).is_some() {
            println!("day={}", today());
            return;
        }
        // 26 hours apart, so these two never share a date (the sign is the other way round in these names)
        for (zone, hours) in [("Etc/GMT-14", 14), ("Etc/GMT+12", -12)] {
            let there = || {
                (OffsetDateTime::now_utc() + time::Duration::hours(hours))
                    .date()
                    .to_string()
            };
            let (before, day, after) = (there(), day_in(zone), there());
            assert!(day == before || day == after, "{zone}: {day}, not {after}");
        }
    }
}
