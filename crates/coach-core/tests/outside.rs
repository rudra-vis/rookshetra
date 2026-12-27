//! Step 10aq: the Lichess puzzle set that ships with the app. Every engine answer was recorded by
//! `coach puzzle-set --check`; a search that was not recorded fails the test.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::config::Config;
use coach_core::outside::{self, BANDS, Band, OutsidePuzzle, THEMES, check_puzzle};
use coach_core::ports::Engine;
use coach_core::testing::oracle::fixtures::{Recorded, parse_answers};
use coach_core::winchance::win_chance;

fn engine() -> Recorded {
    Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_outside.tsv")).unwrap())
}

fn depth() -> u8 {
    Config::default().analysis_depth
}

#[test]
fn s10aq_2_the_shipped_set_has_every_theme_in_every_band_and_nothing_malformed() {
    let set = outside::embedded();
    assert_eq!(set.skipped, 0, "no malformed row ships");
    assert!(set.puzzles.len() >= 5_500, "{} puzzles", set.puzzles.len());
    let mut ids: Vec<&str> = set.puzzles.iter().map(|p| p.id.as_str()).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    assert_eq!(before, ids.len(), "a puzzle is in the set once");
    for theme in THEMES {
        for band in BANDS {
            let n = set
                .puzzles
                .iter()
                .filter(|p| p.themes.contains(&theme) && p.band() == Some(band))
                .count();
            assert!(n >= 100, "{} in {}: {n}", theme.label(), band.label());
        }
    }
    // the rating of every puzzle is inside the three bands
    assert!(set.puzzles.iter().all(|p| p.band().is_some()));
    // every puzzle has a position, a first solver move that is legal there, and ends the line
    assert!(
        set.puzzles
            .iter()
            .all(|p| p.start().is_some() && !p.solution().is_empty())
    );
}

#[test]
fn s10aq_2_the_shipped_file_is_small() {
    let bytes = include_bytes!("../data/lichess-puzzles.tsv").len();
    assert!(bytes < 1_600_000, "{bytes} bytes");
}

#[tokio::test]
async fn s10aq_6_every_shipped_first_move_holds_when_the_recorded_answers_are_replayed() {
    let engine = engine();
    let set = outside::embedded();
    let mut failed = Vec::new();
    for p in &set.puzzles {
        if !check_puzzle(&engine, p, depth()).await.unwrap() {
            failed.push(p.id.clone());
        }
    }
    assert!(
        failed.is_empty(),
        "{} puzzles fail the check: {failed:?}",
        failed.len()
    );
}

/// The check must bite: the same puzzles with the engine's clearly worse second move put in as the
/// first move do not pass. (Shown failing once on a broken set, so the green test above means
/// something.)
#[tokio::test]
async fn s10aq_6_the_check_refuses_a_first_move_that_is_clearly_worse() {
    let engine = engine();
    let set = outside::embedded();
    let mut tried = 0;
    for p in &set.puzzles {
        let Some(start) = p.start() else { continue };
        let analysis = engine
            .analyse(
                &start,
                coach_core::model::Limits {
                    depth: depth(),
                    multipv: 2,
                    strength: coach_core::model::Strength::Full,
                    nodes: None,
                },
            )
            .await
            .unwrap();
        let [top, second] = &analysis.lines[..] else {
            continue;
        };
        let (Some(best), Some(worse)) = (top.pv.first(), second.pv.first()) else {
            continue;
        };
        if best == worse || win_chance(top.eval) - win_chance(second.eval) < 15.0 {
            continue;
        }
        let mut broken: OutsidePuzzle = p.clone();
        broken.moves[1] = worse.clone();
        assert!(
            !check_puzzle(&engine, &broken, depth()).await.unwrap(),
            "{} passed with the worse first move {worse}",
            p.id
        );
        tried += 1;
        if tried == 200 {
            break;
        }
    }
    assert!(
        tried >= 100,
        "only {tried} puzzles had a clearly worse second move"
    );
}

#[test]
fn s10aq_4_the_set_leans_to_the_bands_it_was_picked_for() {
    let set = outside::embedded();
    let easy = set
        .puzzles
        .iter()
        .filter(|p| p.band() == Some(Band::Easy))
        .count();
    let harder = set
        .puzzles
        .iter()
        .filter(|p| p.band() == Some(Band::Harder))
        .count();
    assert!(
        easy >= 1_500 && harder >= 1_800,
        "easy {easy}, harder {harder}"
    );
}

/// Step 10aw: the shipped puzzles carry Lichess's goal tags, so "Show the goal" can say them.
#[test]
fn s10aw_11_the_shipped_set_keeps_lichess_goal_tags() {
    let set = outside::embedded();
    let count = |tag: &str| {
        set.puzzles
            .iter()
            .filter(|p| !p.tags.iter().any(|t| t.starts_with("mateIn")))
            .filter(|p| p.tags.iter().any(|t| t == tag))
            .count()
    };
    assert!(count("crushing") > 900, "{}", count("crushing"));
    assert!(count("advantage") > 700, "{}", count("advantage"));
    // a goal tag is not a theme
    assert!(set.puzzles.iter().all(|p| !p.themes.is_empty()));
}
