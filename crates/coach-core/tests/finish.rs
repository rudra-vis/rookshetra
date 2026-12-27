//! The finishing facts of One pick + habits: what they add when far ahead, and nothing elsewhere.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::human::Tier;
use coach_core::human2;
use coach_core::human2::habits::{self, BANDS};
use coach_core::human2::pick1::{self, Before, Example, Picker};
use coach_core::levels::SplitMix64;
use coach_core::model::{Eval, Fen, MapLine};
use std::collections::BTreeSet;

const FINISH: &str = include_str!("../data/habits/golden-finish.tsv");
const HABITS: &str = include_str!("../data/habits/golden-habits.tsv");

/// A golden position: its band, the position, the moves before, and a number for each legal move.
type Golden = (String, Fen, Before, Vec<(String, f64)>);

fn golden(text: &str) -> Vec<Golden> {
    text.lines()
        .skip(1)
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let before = match f[2] {
                "-" => Before::default(),
                prev => Before {
                    prev: Some((Fen(prev.to_owned()), f[3].to_owned())),
                    own: (f[4] != "-").then(|| f[4].to_owned()),
                    own_weak: false,
                },
            };
            let moves = f[5]
                .split(' ')
                .map(|w| w.split_once(':').unwrap())
                .map(|(uci, v)| (uci.to_owned(), v.parse().unwrap()))
                .collect();
            (f[0].to_owned(), Fen(f[1].to_owned()), before, moves)
        })
        .collect()
}

/// The mover's points of material less the other side's, read off the FEN.
fn ahead(fen: &Fen) -> i32 {
    let mut fields = fen.0.split(' ');
    let points: i32 = fields
        .next()
        .unwrap()
        .chars()
        .map(|c| {
            let value = match c.to_ascii_lowercase() {
                'p' => 1,
                'n' | 'b' => 3,
                'r' => 5,
                'q' => 9,
                _ => 0,
            };
            if c.is_ascii_uppercase() {
                value
            } else {
                -value
            }
        })
        .sum();
    if fields.next() == Some("w") {
        points
    } else {
        -points
    }
}

#[test]
fn finish_every_golden_position_adds_what_the_study_adds() {
    let (mut moves, mut bands) = (0, BTreeSet::new());
    let all = golden(FINISH);
    for (name, fen, before, wanted) in &all {
        let band = habits::cached(name).unwrap();
        let habit = band.scores(fen, before).unwrap();
        let both = band.finishing_scores(fen, before).unwrap();
        assert!(ahead(fen) >= 5, "{}", fen.0);
        assert_eq!(both.len(), wanted.len(), "{name} {}", fen.0);
        for (uci, want) in wanted {
            let of = |list: &[(String, f64)]| list.iter().find(|s| s.0 == *uci).unwrap().1;
            let got = of(&both) - of(&habit);
            assert!(
                (got - want).abs() < 1e-4,
                "{name} {} {uci}: {got} against {want}",
                fen.0
            );
            moves += 1;
        }
        bands.insert(name.clone());
    }
    assert_eq!((all.len(), moves, bands.len()), (108, 3534, BANDS.len()));
}

#[test]
fn finish_a_turn_that_is_not_far_ahead_keeps_its_scores_bit_for_bit() {
    let (mut kept, mut changed) = (0, 0);
    for (name, fen, before, _) in golden(HABITS) {
        let band = habits::cached(&name).unwrap();
        let same = band.scores(&fen, &before) == band.finishing_scores(&fen, &before);
        assert_eq!(same, ahead(&fen) < 5, "{name} {}", fen.0);
        kept += usize::from(same);
        changed += usize::from(!same);
    }
    // both kinds are among the 128 positions, or the check says nothing
    assert_eq!((kept, changed), (90, 38));
}

/// A golden position as an engine sees it, every move as good as the next, so that the habit score
/// alone tells the moves apart.
fn level_turn(fen: &Fen) -> human2::Turn {
    let lines: Vec<MapLine> = fen
        .legal_ucis()
        .into_iter()
        .map(|uci| MapLine {
            pv: vec![uci.clone()],
            uci,
            eval: Eval::Cp(900),
        })
        .collect();
    human2::turn(fen, &lines).unwrap()
}

/// The habit tag of every move, in the turn's order.
fn habit_column(picker: Picker, golden: &Golden) -> Vec<f64> {
    let (name, fen, before, _) = golden;
    let band = habits::cached(name).unwrap();
    pick1::habit_tags(picker, fen, &level_turn(fen), before, band)
        .unwrap()
        .iter()
        .map(|row| *row.last().unwrap())
        .collect()
}

/// `scores` in the order of the turn's moves.
fn in_order(turn: &human2::Turn, scores: Vec<(String, f64)>) -> Vec<f64> {
    turn.moves
        .iter()
        .map(|m| scores.iter().find(|s| s.0 == m.uci).unwrap().1)
        .collect()
}

#[test]
fn finish_natural_reads_the_finishing_scores_and_unpredictable_the_plain_ones() {
    let (mut same, mut other) = (0, 0);
    for position in golden(FINISH).into_iter().chain(golden(HABITS)) {
        let (name, fen, before, _) = &position;
        let band = habits::cached(name).unwrap();
        let turn = level_turn(fen);
        let natural = habit_column(Picker::Habits, &position);
        let plain = habit_column(Picker::HabitsPlain, &position);
        assert_eq!(
            natural,
            in_order(&turn, band.finishing_scores(fen, before).unwrap())
        );
        assert_eq!(plain, in_order(&turn, band.scores(fen, before).unwrap()));
        // the two are one bot until a side is far ahead
        assert_eq!(natural == plain, ahead(fen) < 5, "{name} {}", fen.0);
        same += usize::from(natural == plain);
        other += usize::from(natural != plain);
    }
    assert_eq!((same, other), (90, 146));
}

#[test]
fn finish_both_bots_play_with_one_set_of_weights_fitted_without_it() {
    let weights = human2::default_profile().unwrap().levels[1]
        .weights
        .as_ref()
        .unwrap();
    assert!(std::ptr::eq(
        weights.of(Picker::Habits),
        weights.of(Picker::HabitsPlain)
    ));
    let position = golden(FINISH).into_iter().next().unwrap();
    let (name, fen, before, _) = &position;
    let faced = human2::Faced {
        fen: fen.clone(),
        before: before.clone(),
        turn: level_turn(fen),
        played: 0,
    };
    let example = Example::of(&faced, Some(habits::cached(name).unwrap())).unwrap();
    let fitted: Vec<f64> = example.rows.iter().map(|r| *r.last().unwrap()).collect();
    assert_eq!(fitted, habit_column(Picker::HabitsPlain, &position));
    assert_ne!(fitted, habit_column(Picker::Habits, &position));
}

#[test]
fn finish_a_drawn_move_is_the_one_its_own_scores_give() {
    let profile = human2::default_profile().unwrap();
    let mut apart = 0;
    for (name, fen, before, _) in golden(FINISH).into_iter().filter(|g| g.0 == "600-700") {
        let band = habits::cached(&name).unwrap();
        let turn = level_turn(&fen);
        for seed in 0..20 {
            let drawn = [Picker::Habits, Picker::HabitsPlain].map(|picker| {
                let rng = &mut SplitMix64::new(seed);
                let pick =
                    human2::pick_drawn(profile, Tier::Mid, picker, &fen, &before, &turn, &[], rng)
                        .unwrap()
                        .unwrap();
                let rows = pick1::habit_tags(picker, &fen, &turn, &before, band).unwrap();
                let (weights, _) = pick1::habit_weights(profile, Tier::Mid).unwrap();
                let chances = pick1::chances(&turn, &rows, weights.of(picker));
                let at = pick1::draw(&chances, &mut SplitMix64::new(seed)).unwrap();
                assert_eq!(pick.uci, turn.moves[at].uci, "{} seed {seed}", fen.0);
                pick.uci
            });
            apart += usize::from(drawn[0] != drawn[1]);
        }
    }
    assert!(apart > 0, "the two bots never chose apart");
}
