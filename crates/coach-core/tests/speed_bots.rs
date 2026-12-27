//! Step 10bh: a bot for each time control. Which one plays, how long it thinks, and its file.

use coach_core::details::Speed;
use coach_core::human::{self, GameClock, Think, TierProfile};
use coach_core::human2::speeds::{
    Counts, GameBot, Made, PerBot, SpeedBot, before_start, line, who_plays,
};
use coach_core::human2::{self, Profile2};
use coach_core::levels::SplitMix64;

use SpeedBot::{Blitz, Bullet, Classical, Mixed, Rapid};

// ---- who plays ----

/// The plan's order for each speed, written out again by hand.
const ORDER: [(SpeedBot, [SpeedBot; 5]); 4] = [
    (Bullet, [Bullet, Blitz, Rapid, Classical, Mixed]),
    (Blitz, [Blitz, Rapid, Bullet, Classical, Mixed]),
    (Rapid, [Rapid, Classical, Blitz, Bullet, Mixed]),
    (Classical, [Classical, Rapid, Blitz, Bullet, Mixed]),
];

/// Every set of made bots, 32 of them.
fn sets() -> Vec<Vec<SpeedBot>> {
    (0_u8..32)
        .map(|bits| {
            SpeedBot::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, b)| b)
                .collect()
        })
        .collect()
}

#[test]
fn s10bh_3_the_bot_is_the_speeds_own_then_the_closest_then_mixed_then_the_shipped() {
    let mut checked = 0;
    for (speed, order) in ORDER {
        for made in sets() {
            let wanted = order.into_iter().find(|b| made.contains(b));
            assert_eq!(
                who_plays(Some(speed), None, &made),
                wanted,
                "{speed:?} {made:?}"
            );
            // a clock decides, whatever the player plays most
            assert_eq!(who_plays(Some(speed), Some(Bullet), &made), wanted);
            checked += 1;
        }
    }
    assert_eq!(checked, 128);
}

#[test]
fn s10bh_3_without_a_clock_it_is_the_speed_played_most() {
    for (speed, _) in ORDER {
        for made in sets() {
            assert_eq!(
                who_plays(None, Some(speed), &made),
                who_plays(Some(speed), None, &made)
            );
        }
    }
    // no games with a clock at all: the mixed one or the shipped one
    assert_eq!(who_plays(None, None, &[Rapid, Mixed]), Some(Mixed));
    assert_eq!(who_plays(None, None, &[Rapid]), None);
}

#[test]
fn s10bh_3_the_clock_gives_the_speed_with_its_increment() {
    for (clock, speed) in [
        ((60, 0), Bullet),
        ((120, 1), Bullet),
        ((179, 0), Bullet),
        ((180, 0), Blitz),
        ((60, 3), Blitz),
        ((300, 3), Blitz),
        ((600, 0), Rapid),
        ((900, 10), Rapid),
        ((1800, 20), Rapid),
        ((3600, 0), Classical),
        ((5400, 30), Classical),
    ] {
        assert_eq!(SpeedBot::of_clock(Some(clock)), Some(speed), "{clock:?}");
        for bot in SpeedBot::ALL {
            assert_eq!(bot.takes(Some(clock)), bot == speed || bot == Mixed);
        }
    }
    assert_eq!(SpeedBot::of_clock(None), None);
    assert!(Mixed.takes(None) && !Rapid.takes(None));
    for none in [Speed::Daily, Speed::Unlimited, Speed::Unknown] {
        assert_eq!(SpeedBot::of_speed(none), None);
    }
}

#[test]
fn s10bh_3_the_names_read_back_and_a_game_keeps_its_bot_as_text() {
    for bot in SpeedBot::ALL {
        assert_eq!(SpeedBot::from_text(bot.as_str()), Some(bot));
        let kept = serde_json::to_string(&GameBot::Own(bot)).unwrap();
        assert_eq!(
            serde_json::from_str::<GameBot>(&kept).unwrap().saved(),
            Some(bot)
        );
    }
    assert_eq!(SpeedBot::from_text("daily"), None);
    assert_eq!(GameBot::new(Some(Blitz)), GameBot::Own(Blitz));
    assert_eq!(GameBot::new(None).saved(), None);
    // a game left by the version before plays on with the only bot there was
    assert_eq!(GameBot::default().saved(), Some(Mixed));
    assert_eq!(
        (Rapid.bot_name(), Mixed.bot_name()),
        ("Rapid bot".to_owned(), "all-speeds bot".to_owned())
    );
}

#[test]
fn s10bh_3_the_speed_with_most_games_is_counted_over_all_of_them() {
    let mut own = PerBot::default();
    for (clock, times) in [((600, 0), 3), ((60, 0), 5), ((300, 0), 5)] {
        for _ in 0..times {
            own.add(Some(clock));
        }
    }
    own.add(None);
    let counts = Counts {
        analysed: PerBot::default(),
        own,
        played: Vec::new(),
    };
    // of two with as many, the slower
    assert_eq!(counts.most(), Some(Blitz));
    assert_eq!(
        (own.of(Mixed), own.of(Rapid), own.of(Classical)),
        (14, 3, 0)
    );
    own.cap(4);
    assert_eq!((own.of(Mixed), own.of(Rapid), own.of(Bullet)), (4, 3, 4));
    assert_eq!(Counts::default().most(), None);
}

// ---- thinking time ----

const HALF_HOUR: (u32, u32) = (1800, 0);
const TEN: (u32, u32) = (600, 0);
const FIVE: (u32, u32) = (300, 0);

fn think(clock: (u32, u32), secs: f64, count: u32) -> Think {
    Think {
        share: (secs / f64::from(clock.0) * f64::from(human::SHARE_PARTS)).round() as u32,
        common: false,
        clock: Some(clock),
        count,
    }
}

fn level(thinks: &[Think]) -> TierProfile {
    TierProfile {
        think: thinks.to_vec(),
        ..TierProfile::default()
    }
}

/// Every think a level can have on a clock with all its time left, in seconds, each once.
fn seen(habits: &TierProfile, clock: (u32, u32)) -> Vec<f64> {
    let on = GameClock {
        base_secs: clock.0,
        increment_secs: clock.1,
        left_ms: u64::from(clock.0) * 1000,
    };
    let mut found: Vec<u64> = (0..400)
        .map(|seed| human::think_of(habits, None, Some(on), &mut SplitMix64::new(seed)))
        .collect();
    found.sort_unstable();
    found.dedup();
    found.into_iter().map(|ms| ms as f64 / 1000.0).collect()
}

fn one(habits: &TierProfile, clock: (u32, u32)) -> f64 {
    let found = seen(habits, clock);
    assert_eq!(found.len(), 1, "{found:?}");
    found[0]
}

#[test]
fn s10bh_5_a_five_minute_game_does_not_think_in_proportion() {
    // what the opponents did: 7.7 s at 30 minutes, 6.3 s at 10, 4.6 s at 5, 2.1 s at 1 minute.
    // In proportion the 30-minute think would be 2.6, 1.3 and 0.3 s
    let long = level(&[think(HALF_HOUR, 7.7, 500)]);
    for (clock, real) in [(TEN, 6.3), (FIVE, 4.6), ((60, 0), 2.1)] {
        let got = one(&long, clock);
        assert!(
            (got / real - 1.0).abs() < 0.1,
            "{clock:?}: {got} for {real}"
        );
    }
    // and back up: a 10-minute think in a 30-minute game
    let short = level(&[think(TEN, 6.3, 500)]);
    assert!((one(&short, HALF_HOUR) - 7.85).abs() < 0.05);
    assert!(
        (one(&short, TEN) - 6.3).abs() < 0.01,
        "its own clock: as it was"
    );
}

#[test]
fn s10bh_6_this_base_time_is_used_when_it_has_enough_thinks_else_the_closest_that_has() {
    let thinks = |at_five: u32, at_ten: u32| {
        level(&[
            think(FIVE, 4.0, at_five),
            think(TEN, 8.0, at_ten),
            think(HALF_HOUR, 20.0, 5_000),
        ])
    };
    let enough = human::ENOUGH_THINKS;
    assert!((one(&thinks(enough, enough), FIVE) - 4.0).abs() < 0.01);
    // one too few at five minutes: the ten-minute thinks, brought to it
    let from_ten = 8.0 * human::think_ratio(TEN, FIVE);
    assert!((one(&thinks(enough - 1, enough), FIVE) - from_ten).abs() < 0.01);
    let from_long = 20.0 * human::think_ratio(HALF_HOUR, FIVE);
    assert!((one(&thinks(enough - 1, enough - 1), FIVE) - from_long).abs() < 0.01);
    // no base time has enough: all of them, each brought from its own clock
    let few = level(&[think(FIVE, 4.0, 90), think(TEN, 8.0, 90)]);
    let found = seen(&few, FIVE);
    assert_eq!(found.len(), 2);
    assert!((found[0] - 4.0).abs() < 0.01 && (found[1] - from_ten).abs() < 0.01);
}

#[test]
fn s10bh_6_the_increment_counts_and_the_cap_stays() {
    // 5+5 is as long as a 500-second game
    let habits = level(&[think(FIVE, 5.0, 300)]);
    let longer = one(&habits, (300, 5));
    assert!(
        (longer - 5.0 * (500.0_f64 / 300.0).powf(0.45)).abs() < 0.01,
        "{longer}"
    );
    let on = GameClock {
        base_secs: 300,
        increment_secs: 0,
        left_ms: 9_000,
    };
    assert_eq!(
        human::think_of(&habits, None, Some(on), &mut SplitMix64::new(1)),
        900
    );
}

#[test]
fn s10bh_5_an_old_profile_brings_its_common_thinks_from_the_clock_in_the_file() {
    let old = |share, common| Think {
        share,
        common,
        clock: None,
        count: 1,
    };
    // 0.43% of 30 minutes; the other think's clock is not known, so it is left out
    let habits = level(&[old(430, true), old(9_000, false)]);
    let on = |base_secs| GameClock {
        base_secs,
        increment_secs: 0,
        left_ms: 1_000_000,
    };
    for seed in 0..50 {
        let ms = human::think_of(
            &habits,
            Some(HALF_HOUR),
            Some(on(600)),
            &mut SplitMix64::new(seed),
        );
        assert!((6_100..6_300).contains(&ms), "{ms}");
    }
}

// ---- the file ----

/// The shipped profile with a clock on every think, as a profile made now has.
fn clocked(shipped: &Profile2) -> Profile2 {
    let mut profile = shipped.clone();
    let common = profile.clock;
    for level in &mut profile.levels {
        for t in &mut level.habits.think {
            t.clock = if t.common { common } else { Some((900, 10)) };
        }
    }
    profile
}

#[test]
fn s10bh_7_format_6_keeps_each_thinks_clock_and_older_files_still_read() {
    let shipped = human2::default_profile().unwrap();
    let made = clocked(shipped);
    let file = made.write();
    assert!(file.contains("\nprofile2\t6\n") && file.contains("\t900\t10\t"));
    assert_eq!(Profile2::parse(&file).unwrap(), made);
    // the shipped file is format 5 and reads back as it is
    let old = shipped.write();
    assert!(old.contains("\nprofile2\t5\n") && old.contains("\tcommon\t"));
    assert_eq!(&Profile2::parse(&old).unwrap(), shipped);
    // a think line with a clock that is no number is refused
    let bad = file.replacen("\t900\t10\t", "\tsoon\t10\t", 1);
    assert!(Profile2::parse(&bad).is_err());
}

// ---- the words ----

#[test]
fn s10bp_3_each_state_of_a_bot_has_its_line() {
    let made = |outdated, newer| Made::Yes {
        day: "2026-12-23".into(),
        outdated,
        newer,
    };
    let from = "From your last 100 games, 23 Dec 2026";
    let again = Some("Make again");
    // the bot, its state, its games, who plays; then its name, ready, the text, who stands in, the button
    for (bot, state, games, plays, name, ready, text, instead, button) in [
        (
            Rapid,
            made(false, 0),
            100,
            Some(Rapid),
            "Rapid",
            true,
            from.to_owned(),
            None,
            None,
        ),
        (
            Rapid,
            made(false, 1),
            100,
            Some(Rapid),
            "Rapid",
            true,
            format!("{from}. 1 newer game since."),
            None,
            again,
        ),
        (
            Rapid,
            made(false, 12),
            100,
            Some(Rapid),
            "Rapid",
            true,
            format!("{from}. 12 newer games since."),
            None,
            again,
        ),
        (
            Rapid,
            made(true, 12),
            100,
            Some(Rapid),
            "Rapid",
            true,
            format!("{from}. The app changed since, so make it again."),
            None,
            again,
        ),
        // games were deleted since: it plays on, and cannot be made again
        (
            Rapid,
            made(true, 0),
            99,
            Some(Rapid),
            "Rapid",
            true,
            format!("{from}. The app changed since; it still plays."),
            None,
            None,
        ),
        (
            Rapid,
            Made::No,
            100,
            Some(Mixed),
            "Rapid",
            false,
            "You have enough games".to_owned(),
            Some("All-speeds bot plays instead"),
            Some("Make it"),
        ),
        (
            Blitz,
            Made::No,
            8,
            Some(Rapid),
            "Blitz",
            false,
            "8 of 100 games".to_owned(),
            Some("Rapid bot plays instead"),
            None,
        ),
        (
            Blitz,
            Made::No,
            99,
            Some(Mixed),
            "Blitz",
            false,
            "99 of 100 games".to_owned(),
            Some("All-speeds bot plays instead"),
            None,
        ),
        (
            Classical,
            Made::No,
            0,
            None,
            "Classical",
            false,
            "0 of 100 games".to_owned(),
            Some("The app's bot plays instead"),
            None,
        ),
        (
            Bullet,
            Made::Damaged,
            100,
            Some(Blitz),
            "Bullet",
            false,
            "Its file cannot be read".to_owned(),
            Some("Blitz bot plays instead"),
            again,
        ),
        (
            Bullet,
            Made::Damaged,
            99,
            None,
            "Bullet",
            false,
            "Its file cannot be read".to_owned(),
            Some("The app's bot plays instead"),
            None,
        ),
        (
            Mixed,
            made(false, 0),
            100,
            Some(Mixed),
            "All speeds",
            true,
            from.to_owned(),
            None,
            None,
        ),
    ] {
        let found = line(bot, &state, games, 100, plays);
        assert_eq!(
            (
                found.name,
                found.ready,
                found.text.as_str(),
                found.instead.as_deref(),
                found.button
            ),
            (name, ready, text.as_str(), instead, button)
        );
    }
}

#[test]
fn s10bh_9_the_picked_clock_says_who_plays_and_why() {
    let mut counts = Counts::default();
    for _ in 0..100 {
        counts.analysed.add(Some(TEN));
        counts.own.add(Some(TEN));
    }
    for _ in 0..8 {
        counts.analysed.add(Some(FIVE));
        counts.own.add(Some(FIVE));
    }
    let say = |wanted, plays| before_start(wanted, plays, &counts, 100);
    assert_eq!(say(Some(Rapid), Some(Rapid)), "Plays your Rapid bot.");
    assert_eq!(
        say(Some(Blitz), Some(Rapid)),
        "Plays your Rapid bot: only 8 of 100 blitz games so far."
    );
    assert_eq!(
        say(Some(Rapid), Some(Mixed)),
        "Plays your all-speeds bot: your Rapid bot is not made yet."
    );
    assert_eq!(
        say(Some(Classical), None),
        "Plays the bot that comes with the app: only 0 of 100 classical games so far."
    );
    // no clock
    assert_eq!(
        say(None, Some(Rapid)),
        "Plays your Rapid bot: most of your games are rapid."
    );
    assert_eq!(
        say(None, Some(Mixed)),
        "Plays your all-speeds bot: your Rapid bot is not made yet."
    );
    assert_eq!(
        before_start(None, None, &Counts::default(), 100),
        "Plays the bot that comes with the app."
    );
}

#[test]
fn s10bh_8_newer_games_are_those_of_the_speed_after_the_day_it_was_made() {
    let counts = Counts {
        played: [
            (Some(TEN), "2026-12-22"),
            (Some(TEN), "2026-12-23"),
            (Some(TEN), "2026-12-24"),
            (Some(FIVE), "2026-12-25"),
            (None, "2026-12-26"),
        ]
        .map(|(c, d)| (c, d.to_owned()))
        .to_vec(),
        ..Counts::default()
    };
    let newer = |bot| counts.newer(bot, "2026-12-23");
    assert_eq!(
        (newer(Rapid), newer(Blitz), newer(Bullet), newer(Mixed)),
        (1, 1, 0, 3)
    );
}
