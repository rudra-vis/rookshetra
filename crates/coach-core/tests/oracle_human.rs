//! Step 10aj: the "Human levels" part of the correctness report, replayed offline on the saved
//! searches of the positions the shipped profile came from (no names, no game ids).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::human::{self, Count, Tier};
use coach_core::model::{Eval, MapLine};
use coach_core::testing::oracle::human::{Recording, STARTS, human_check};
use coach_core::testing::oracle::report::markdown;

fn recording() -> Recording {
    Recording::parse(include_str!("fixtures/oracle/human.tsv")).unwrap()
}

#[test]
fn s10aj_29_the_recorded_positions_pass_both_checks_with_the_shipped_profile() {
    let rec = recording();
    assert!(
        rec.positions.len() > 500,
        "{} positions",
        rec.positions.len()
    );
    let check = human_check(human::default_profile().unwrap(), &rec);
    println!("{}\n{:?}", check.result(), check.notes);
    assert!(check.met(), "{}", check.summary());
    // three tiers for 1.g4 and one comparison of Easy with Best
    assert_eq!(check.total, 4, "{}", check.summary());
    // the report has the section, with its numbers
    let text = markdown("Intro.", &[check]);
    for part in [
        "| `human-levels`: Human levels",
        "first moves as White",
        "Easy ",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

#[test]
fn s10aj_28_the_comparison_fails_when_easy_is_no_weaker_than_best() {
    let rec = recording();
    let mut swapped = human::default_profile().unwrap().clone();
    swapped.tiers.swap(Tier::Easy.index(), Tier::Best.index());
    let check = human_check(&swapped, &rec);
    assert!(!check.met(), "{}", check.summary());
    assert!(
        check.misses.iter().any(|m| m.contains("Easy plays")),
        "{:?}",
        check.misses
    );
}

#[test]
fn s10aj_27_the_g4_check_fails_when_a_search_likes_g4() {
    let mut rec = recording();
    // a search that scores 1.g4 best: every tier that takes a good move would play it
    for line in &mut rec.start {
        if line.uci == "g2g4" {
            line.eval = Eval::Cp(900);
        }
    }
    let mut keen = human::default_profile().unwrap().clone();
    for t in &mut keen.tiers {
        t.groups = [Count {
            moves: 100,
            hit: 100,
        }; human::GROUPS];
        t.good = t.moves;
    }
    let check = human_check(&keen, &rec);
    assert!(!check.met(), "{}", check.summary());
    assert!(
        check.misses.iter().any(|m| m.contains("1.g4 was played")),
        "{:?}",
        check.misses
    );
}

#[test]
fn s10aj_29_a_file_must_start_with_the_start_position() {
    let line = |key: &str| {
        let lines = [MapLine {
            uci: "e2e4".into(),
            eval: Eval::Cp(30),
            pv: vec!["e2e4".into()],
        }];
        human::file_line(key, &lines)
    };
    assert!(Recording::parse(&line("8/8/8/8/8/8/8/K6k w - - 0 1")).is_err());
    assert!(Recording::parse("").is_err());
    let ok = Recording::parse(&format!(
        "{}{}",
        line(coach_core::model::START_FEN),
        line("8/8/8/8/8/8/8/K6k w - - 0 1")
    ))
    .unwrap();
    assert_eq!((ok.start.len(), ok.positions.len()), (1, 1));
    assert_eq!(ok.fens().len(), 2);
    let _ = STARTS;
}

#[test]
fn s10aj_mutants_the_comparison_fails_when_easy_is_exactly_as_weak_as_best() {
    let rec = recording();
    let mut same = human::default_profile().unwrap().clone();
    same.tiers[Tier::Best.index()] = same.tiers[Tier::Easy.index()].clone();
    let check = human_check(&same, &rec);
    assert!(!check.met(), "{}", check.summary());
    assert!(
        check.misses.iter().any(|m| m.contains("Easy plays")),
        "{:?}",
        check.misses
    );
}
