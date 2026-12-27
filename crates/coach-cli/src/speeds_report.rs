//! `coach profile speeds --db <copy>`: the bots for each time control (Step 10bh). How many games of
//! each speed there are, which bot plays which clock, and how long each level thinks at a clock
//! beside the opponents' real thinks; then how often each level of each bot that is made errs, for
//! the two pickers the app plays with. A report: it reads the database and saves nothing.

use anyhow::Result;
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::{
    self, GameClock, ProfileGame, SEARCH_DEPTH, SEARCH_NODES, SHARE_PARTS, Tier, TierProfile,
};
use coach_core::human2::pick1::{self, Picker};
use coach_core::human2::speeds::{SpeedBot, who_plays};
use coach_core::human2::{self, Faced, Profile2};
use coach_core::levels::SplitMix64;
use coach_core::model::{LOCAL_USER, UserId};
use coach_core::ports::Store;
use std::collections::HashMap;
use std::fmt::Write as _;

/// The clocks the report compares.
const CLOCKS: [(u32, u32); 4] = [(1800, 0), (600, 0), (300, 0), (60, 0)];
/// Fewer real thinks than this at a clock prove nothing.
const ENOUGH: usize = 200;

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// The middle one, in seconds; 0 without any.
fn median(mut ms: Vec<u64>) -> f64 {
    ms.sort_unstable();
    ms.get(ms.len() / 2).map_or(0.0, |m| *m as f64 / 1000.0)
}

/// What a level thought before Step 10bh: a think's share of its own clock, of this one.
fn in_proportion(habits: &TierProfile, base: u32, draws: u64) -> f64 {
    let total: usize = habits.think.iter().map(|t| t.count as usize).sum();
    let mut rng = SplitMix64::new(1);
    let mut found = Vec::new();
    for _ in 0..draws {
        let mut at = rng.below(total);
        for t in &habits.think {
            if at < t.count as usize {
                found.push(u64::from(t.share) * u64::from(base) * 1000 / u64::from(SHARE_PARTS));
                break;
            }
            at -= t.count as usize;
        }
    }
    median(found)
}

fn now(habits: &TierProfile, profile: &Profile2, clock: (u32, u32), draws: u64) -> f64 {
    let mut rng = SplitMix64::new(1);
    let on = GameClock {
        base_secs: clock.0,
        increment_secs: clock.1,
        left_ms: u64::from(clock.0) * 1000,
    };
    median(
        (0..draws)
            .map(|_| human::think_of(habits, profile.clock, Some(on), &mut rng))
            .collect(),
    )
}

/// How often a side errs, in percent: over all its turns, and over those after a mistake of its own.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Errs {
    turns: f64,
    weak: f64,
    after: f64,
    weak_after: f64,
}

impl Errs {
    fn add(&mut self, after_weak: bool, weak: f64) {
        self.turns += 1.0;
        self.weak += weak;
        if after_weak {
            self.after += 1.0;
            self.weak_after += weak;
        }
    }

    fn percent(&self) -> (f64, f64) {
        (
            100.0 * self.weak / self.turns.max(1.0),
            100.0 * self.weak_after / self.after.max(1.0),
        )
    }
}

/// The opponents' mistakes on `faced`, and the exact chance a picker of the app gives to one there
/// (nothing is drawn): One pick + control, then One pick + habits.
fn errs(profile: &Profile2, tier: Tier, faced: &[&Faced]) -> Result<[Errs; 3]> {
    let (own, _) = pick1::habit_weights(profile, tier).map_err(text)?;
    let band = pick1::habit_band(profile, tier).map_err(text)?;
    let control = pick1::weights(profile, tier).map_err(text)?;
    let mut out = [Errs::default(); 3];
    let [real, first, second] = &mut out;
    for f in faced {
        let weak = |at: usize| f.turn.moves.get(at).is_some_and(|m| m.option.is_some());
        let after = f.before.own_weak;
        real.add(after, f64::from(u8::from(weak(f.played))));
        for (sum, rows, weights) in [
            (
                &mut *first,
                pick1::tags(Picker::Control, &f.fen, &f.turn, &f.before),
                control.of(Picker::Control),
            ),
            (
                &mut *second,
                pick1::habit_tags(Picker::Habits, &f.fen, &f.turn, &f.before, band),
                own.of(Picker::Habits),
            ),
        ] {
            let Some(rows) = rows else { continue };
            let chances = pick1::chances(&f.turn, &rows, weights);
            sum.add(
                after,
                chances
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| weak(*at))
                    .map(|(_, p)| p)
                    .sum(),
            );
        }
    }
    Ok(out)
}

/// The lines of one bot: each level on the positions of its own opponents.
async fn mistakes(
    store: &SqliteStore,
    bot: SpeedBot,
    profile: &Profile2,
    games: &[ProfileGame],
) -> Result<String> {
    let own: Vec<ProfileGame> = games
        .iter()
        .filter(|g| bot.takes(g.clock))
        .take(human2::LAST_GAMES)
        .cloned()
        .collect();
    let mut answers = HashMap::new();
    for w in human::wanted_of(&own, human2::LAST_GAMES) {
        let key = w.key();
        if let Some(lines) = store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
        {
            answers.insert(key, lines);
        }
    }
    let rolled = human2::faced(&own, &answers).map_err(text)?;
    let mut out = format!(
        "\n{}: mistakes in 100 moves on its opponents' positions, and after a mistake of its own\n",
        bot.label()
    );
    for (tier, places) in Tier::ALL.into_iter().zip(human2::tiers_of(&own)) {
        let faced: Vec<&Faced> = places
            .iter()
            .filter_map(|at| rolled.get(*at))
            .flatten()
            .collect();
        let [real, control, habits] = errs(profile, tier, &faced)?.map(|e| e.percent());
        let _ = writeln!(
            out,
            "  {:<5} opponents {:.1} / {:.1}   One pick + control {:.1} / {:.1}   One pick + habits {:.1} / {:.1}",
            tier.label(),
            real.0,
            real.1,
            control.0,
            control.1,
            habits.0,
            habits.1,
        );
    }
    Ok(out)
}

pub async fn run(store: &SqliteStore, draws: u64) -> Result<String> {
    let user = UserId(LOCAL_USER.into());
    let mut out = String::new();
    let started = std::time::Instant::now();
    let counts = human2::count_speeds(store, &user).await.map_err(text)?;
    let took = started.elapsed();
    let mut made: Vec<(SpeedBot, Profile2)> = Vec::new();
    for bot in SpeedBot::ALL {
        if let Some(file) = store.human2_profile(&user, bot).await.map_err(text)? {
            made.push((bot, Profile2::parse(&file).map_err(text)?));
        }
    }
    let _ = writeln!(out, "games counted in {} ms", took.as_millis());
    for bot in SpeedBot::ALL {
        let state = made.iter().find(|(b, _)| *b == bot).map_or_else(
            || "not made".to_owned(),
            |(_, p)| format!("made {}", p.built),
        );
        let _ = writeln!(
            out,
            "{:<11} {:>4} own games, {:>3} of {} analysed; {state}",
            bot.label(),
            counts.own.of(bot),
            counts.analysed.of(bot),
            human2::LAST_GAMES,
        );
    }
    let have: Vec<SpeedBot> = made.iter().map(|(b, _)| *b).collect();
    let games = human::load_games(store, &user).await.map_err(text)?;
    for clock in CLOCKS {
        let real: Vec<u64> = games
            .iter()
            .filter(|g| g.clock == Some(clock))
            .flat_map(|g| &g.moves)
            .filter_map(|m| m.think)
            .map(|share| (share * f64::from(clock.0) * 1000.0).round() as u64)
            .collect();
        let count = real.len();
        let middle = median(real);
        let bot = who_plays(SpeedBot::of_clock(Some(clock)), counts.most(), &have);
        let profile = match made.iter().find(|(b, _)| Some(*b) == bot) {
            Some((_, p)) => p,
            None => human2::default_profile().map_err(text)?,
        };
        let _ = writeln!(
            out,
            "\n{}+{}: {} plays; opponents think {middle:.1} s (median of {count}{})",
            clock.0,
            clock.1,
            bot.map_or_else(|| "the shipped bot".to_owned(), SpeedBot::bot_name),
            if count < ENOUGH {
                ", too few to prove anything"
            } else {
                ""
            },
        );
        for tier in Tier::ALL {
            let habits = &profile.level(tier).habits;
            let (before, after) = (
                in_proportion(habits, clock.0, draws),
                now(habits, profile, clock, draws),
            );
            let off = |s: f64| (s / middle - 1.0) * 100.0;
            let _ = writeln!(
                out,
                "  {:<5} in proportion {before:>4.1} s ({:+.0}%)   now {after:>4.1} s ({:+.0}%)",
                tier.label(),
                off(before),
                off(after),
            );
        }
    }
    for (bot, profile) in &made {
        out.push_str(&mistakes(store, *bot, profile, &games).await?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10bh_12_mistakes_are_counted_over_all_turns_and_over_those_after_one() {
        let mut errs = Errs::default();
        assert_eq!(errs.percent(), (0.0, 0.0));
        errs.add(false, 0.2);
        errs.add(true, 0.6);
        let (all, after) = errs.percent();
        assert!((all - 40.0).abs() < 1e-9 && (after - 60.0).abs() < 1e-9);
    }
}
