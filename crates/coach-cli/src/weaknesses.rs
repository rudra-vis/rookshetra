//! `coach weaknesses` (Step 10r): the weakness profile of your own analysed games, in words from
//! `plain.rs`, each group with its counts. `--all` reads every game, not the newest 100;
//! `--phases` also says how far the app's phase of your moves agrees with Lichess's divider.
//! Player names are never printed.

use crate::db;
use anyhow::Result;
use coach_core::model::{LOCAL_USER, UserId};
use coach_core::movefacts::Phase;
use coach_core::plain::thousands;
use coach_core::ports::Store;
use coach_core::profile::{LAST_GAMES, Profile, Section, WEEK_GAMES, Window, weaknesses};
use coach_core::testing::oracle::divider::Agreement;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

pub struct Args {
    pub all: bool,
    pub phases: bool,
    pub check_words: bool,
    pub compare: bool,
    pub db: Option<PathBuf>,
}

/// The whole report as text.
pub fn render(profile: &Profile, agreement: Option<&Agreement>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}\n", profile.top);
    let which = match profile.window {
        Window::Last(n) => format!("the newest {n} of your analysed games"),
        Window::All => "all your analysed games".to_owned(),
    };
    let _ = writeln!(
        out,
        "From {which}: {} games, {} of your moves, {} of them weak.",
        profile.games,
        thousands(profile.moves),
        thousands(profile.weak)
    );
    if let Some(acc) = profile.accuracy {
        let _ = writeln!(out, "Your accuracy averages {acc:.1}.");
    }
    for section in Section::ALL {
        let _ = writeln!(out, "\n{}", section.title());
        for g in profile.section(section) {
            let _ = writeln!(out, "  {}", g.sentence);
        }
    }
    let _ = writeln!(
        out,
        "\nYour accuracy by week (a point needs {WEEK_GAMES} games)"
    );
    for w in &profile.weeks {
        match w.mean {
            Some(m) => {
                let _ = writeln!(
                    out,
                    "  {}-W{:02}  {m:.1}  ({} games)",
                    w.year, w.week, w.games
                );
            }
            None => {
                let _ = writeln!(
                    out,
                    "  {}-W{:02}  grey: {} game{}, too few for a point",
                    w.year,
                    w.week,
                    w.games,
                    if w.games == 1 { "" } else { "s" }
                );
            }
        }
    }
    if let Some(a) = agreement {
        let _ = writeln!(
            out,
            "\nPhase of your moves: the app and Lichess's divider say the same on {} of {} ({:.1}%); \
             of the {} the app calls endgame, the divider agrees on {}.",
            thousands(a.same),
            thousands(a.moves),
            a.percent(),
            thousands(a.endgame),
            thousands(a.endgame_same)
        );
    }
    out
}

async fn build(args: &Args) -> Result<String> {
    let store = db::open(args.db.as_deref()).await?;
    let user = UserId(LOCAL_USER.into());
    let window = if args.all {
        Window::All
    } else {
        Window::Last(LAST_GAMES)
    };
    let last = match window {
        Window::Last(n) => Some(n),
        Window::All => None,
    };
    let rows = store
        .profile_rows(&user, last)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let profile = weaknesses(&rows, window);
    let agreement = if args.phases {
        let mut total = Agreement::default();
        for g in &rows {
            let game = store
                .game(&user, g.id)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let fens: Vec<_> = game.plies.iter().map(|p| p.fen_before.clone()).collect();
            let mine: Vec<(u32, Phase)> = g.moves.iter().map(|m| (m.ply, m.facts.phase)).collect();
            total.add(&fens, &mine);
        }
        Some(total)
    } else {
        None
    };
    let mut text = render(&profile, agreement.as_ref());
    if args.check_words {
        text.push_str(&render_words(&coach_core::profile::words_check(&rows)));
    }
    if args.compare {
        let mut all = rows.clone();
        all.sort_by_key(|g| (g.played_at, g.id.0));
        text.push_str(&render_compare(&all));
    }
    Ok(text)
}

/// The newest 20 games against the 20 before, group by group, with the range chance gives.
pub fn render_compare(games: &[coach_core::profile::ProfileGame]) -> String {
    use coach_core::progress::{Trend, compare};
    let mut out = String::from("\nYour newest 20 games against the 20 before\n");
    let Some(items) = compare(games, coach_core::progress::PILE) else {
        let _ = writeln!(
            out,
            "  {}",
            coach_core::plain::progress_no_compare(
                u32::try_from(games.len()).unwrap_or(u32::MAX),
                20
            )
        );
        return out;
    };
    for c in &items {
        let _ = writeln!(
            out,
            "  {}",
            coach_core::plain::progress_bar(
                &c.label,
                (c.recent.hits, c.recent.base),
                (c.before.hits, c.before.base),
                c.trend.key()
            )
        );
        if let (Some(d), Some(lo), Some(hi)) = (c.diff, c.low, c.high) {
            let _ = writeln!(
                out,
                "      change {d:+.1}, chance gives {lo:+.1} to {hi:+.1}"
            );
        }
    }
    let count = |t: Trend| items.iter().filter(|c| c.trend == t).count();
    let _ = writeln!(
        out,
        "{} better, {} worse, {} about the same, {} without a rate",
        count(Trend::Better),
        count(Trend::Worse),
        count(Trend::Same),
        count(Trend::Unknown)
    );
    out
}

/// Every group's words against its count.
pub fn render_words(checks: &[coach_core::profile::WordsCheck]) -> String {
    let mut out = String::from("\nMoment-search words of every group\n");
    for c in checks {
        let _ = writeln!(
            out,
            "  {} {}: \"{}\" finds {} {} (group counts {})",
            if c.ok() { "ok " } else { "BAD" },
            c.key,
            c.words,
            c.found,
            c.unit,
            c.expected
        );
    }
    let bad = checks.iter().filter(|c| !c.ok()).count();
    let _ = writeln!(
        out,
        "{} of {} groups agree",
        checks.len() - bad,
        checks.len()
    );
    out
}

pub fn run(args: &Args) -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("coach weaknesses: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(build(args)) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach weaknesses: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Step 10bb part 2 (a missed mutant): with no games the comparison still says what it is and how many are missing
    #[test]
    fn the_comparison_of_no_games_says_how_many_more_are_needed() {
        let text = render_compare(&[]);
        assert!(
            text.starts_with("\nYour newest 20 games against the 20 before\n"),
            "{text}"
        );
        assert!(
            text.contains("0 analysed so far, 40 more needed."),
            "{text}"
        );
        assert!(!text.contains("better,"), "{text}");
    }

    #[test]
    fn an_empty_profile_says_there_is_too_little_to_say_and_names_no_one() {
        let text = render(&weaknesses(&[], Window::Last(100)), None);
        assert!(
            text.starts_with("Too few games to name a weakness yet."),
            "{text}"
        );
        assert!(
            text.contains("From the newest 100 of your analysed games: 0 games"),
            "{text}"
        );
        assert!(text.contains("Why your moves went wrong"), "{text}");
        assert!(text.contains("What lost you games"), "{text}");
        assert!(!text.contains("Phase of your moves"), "{text}");
    }
}
