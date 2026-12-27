//! Step 10al: the hint, Show threats and the puzzle checker on the recorded corpus. Every engine
//! answer was recorded by `make oracle ORACLE_ARGS=--record`; a search that was not recorded
//! fails the test.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::config::Config;
use coach_core::model::{EngineLine, Eval, Fen, Limits, START_FEN, Strength};
use coach_core::ports::Engine;
use coach_core::puzzles::Options;
use coach_core::testing::oracle::engine_checks::{
    HINT_DEPTH, LOOKS_LEGAL_PUZZLES, THREAT_PUZZLES, checker_check, hint_check, keeps_win_check,
    looks_check, looks_offline_checks, threat_check,
};
use coach_core::testing::oracle::fixtures::{
    Answers, Puzzle, RECORDED_PV, Recorded, Recorder, parse_answers, parse_puzzles,
};

fn puzzles() -> Vec<Puzzle> {
    parse_puzzles(include_str!("fixtures/oracle/puzzles.tsv")).unwrap()
}

fn engine() -> Recorded {
    Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_puzzles.tsv")).unwrap())
}

#[tokio::test]
async fn s10al_3_a_search_that_was_not_recorded_is_an_error() {
    let limits = |depth| Limits {
        depth,
        multipv: 1,
        strength: Strength::Full,
        nodes: None,
    };
    let fen = Fen(START_FEN.to_owned());
    let long = "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6 e1g1 f8e7 f1e1 b7b5";
    let mut answers = Answers::new();
    answers.insert(
        (START_FEN.to_owned(), 12, 1),
        vec![EngineLine {
            eval: Eval::Cp(30),
            pv: long.split(' ').map(str::to_owned).collect(),
        }],
    );
    let recorder = Recorder::new(Recorded::new(answers));
    let first = recorder.analyse(&fen, limits(12)).await.unwrap();
    assert_eq!(first.lines[0].pv.len(), RECORDED_PV);
    assert!(recorder.analyse(&fen, limits(13)).await.is_err());
    assert_eq!(recorder.answers().len(), 1);
}

#[tokio::test]
async fn s10al_11_the_hint_meets_its_bar_on_1000_puzzles() {
    let check = hint_check(&engine(), &puzzles(), None).await.unwrap();
    assert_eq!(check.total, 1000);
    assert!(check.met(), "{}", check.summary());
}

#[tokio::test]
async fn s10al_12_show_threats_meets_its_bar_on_1000_puzzles() {
    let check = threat_check(&engine(), &puzzles(), None).await.unwrap();
    assert_eq!(check.total, THREAT_PUZZLES);
    assert!(check.met(), "{}", check.summary());
}

/// Step 10ak: with the follow-up rule the replay gives the live run's number, 985 of 1,000 (it was
/// 968), from the same corpus: the 19 follow-up searches are in the recording, so none is missing.
#[tokio::test]
async fn s10ak_31_the_follow_up_rule_draws_985_of_1000_on_the_same_corpus() {
    let check = threat_check(&engine(), &puzzles(), None).await.unwrap();
    assert_eq!(check.result(), "985 of 1000 (98.5%)", "{}", check.summary());
    let escapes = check
        .misses
        .iter()
        .filter(|m| m.contains("piece escaping"))
        .count();
    assert_eq!(escapes, 1, "{}", check.summary());
}

#[tokio::test]
async fn s10al_12_an_en_passant_winning_move_is_explained_as_such() {
    let check = threat_check(&engine(), &puzzles(), None).await.unwrap();
    let miss = check
        .misses
        .iter()
        .find(|m| m.starts_with("puzzle PRWOY "))
        .expect("the corpus puzzle whose winning move takes in passing");
    assert!(miss.contains("en passant"), "{miss}");
}

#[tokio::test]
async fn s10al_13_the_puzzle_checker_accepts_every_right_answer() {
    let options = Options::from_config(&Config::default(), HINT_DEPTH);
    let check = checker_check(&engine(), &puzzles(), &options)
        .await
        .unwrap();
    assert!(check.met(), "{}", check.summary());
    assert!(
        check.total > puzzles().len() + 50,
        "too few alternative mates: {:?}",
        check.notes
    );
}

#[tokio::test]
async fn s10al_4_wrong_winning_moves_fail_the_hint_suite() {
    let mut wrong = puzzles();
    // 40 of the 1,000 is past the 3% the bar leaves
    for puzzle in wrong.iter_mut().filter(|p| p.set == "sample").take(40) {
        puzzle.moves[1] = "a1a1".to_owned();
    }
    let check = hint_check(&engine(), &wrong, None).await.unwrap();
    assert!(!check.met(), "{}", check.result());
}

/// Step 10n: the keeps-the-win rule on the 100 puzzles with several mating moves: every mating
/// move accepted, every other move refused, with no search.
#[tokio::test]
async fn s10n_oracle_the_keeps_the_win_check_accepts_every_mate_and_refuses_every_other_move() {
    let options = Options::from_config(&Config::default(), HINT_DEPTH);
    let check = keeps_win_check(
        &coach_core::fakes::FakeEngine::default(),
        &puzzles(),
        &options,
    )
    .await
    .unwrap();
    assert!(check.met(), "{}", check.summary());
    assert!(
        check.total > 1500,
        "too few moves tried: {} ({:?})",
        check.total,
        check.notes
    );
}

/// Step 10o: our themes against Lichess's tags on the 1,220 corpus puzzles (no engine).
#[test]
fn s10o_oracle_themes_meet_their_bars_on_the_corpus() {
    let checks = coach_core::testing::oracle::themes::themes_checks(&puzzles());
    let mut report = String::new();
    for c in &checks {
        report.push_str(&format!("{}\n", c.summary()));
        for note in &c.notes {
            report.push_str(&format!("  note: {note}\n"));
        }
    }
    for c in &checks {
        assert!(c.met(), "{report}");
    }
    println!("{report}");
}

#[test]
fn s10ap_4_every_look_has_the_same_perft_as_its_puzzle_and_its_line_is_legal() {
    let checks = looks_offline_checks(&puzzles());
    for check in &checks {
        assert!(check.met(), "{}", check.summary());
    }
    let perft = &checks[0];
    // every corpus puzzle has a colour swap; the mirror only where nobody can castle
    assert!(perft.total >= 1200, "{}", perft.summary());
    let legal = &checks[1];
    assert!(legal.total >= LOOKS_LEGAL_PUZZLES, "{}", legal.summary());
}

#[tokio::test]
async fn s10ap_6_the_swapped_and_mirrored_winning_move_is_accepted_on_the_corpus() {
    let check = looks_check(&engine(), &puzzles(), Some(20)).await.unwrap();
    assert!(check.total >= 900, "{}", check.summary());
    assert!(check.met(), "{}", check.summary());
}

/// Batch 6 checkpoint (mutants): the oracle's own checks count what they say they count. These
/// numbers are the recorded corpus's, the same as the live `make oracle` run of 2026-12-10.
#[tokio::test]
async fn s10o_mut_the_oracle_checks_report_their_exact_counts() {
    let seen = |c: &coach_core::testing::oracle::report::Check| (c.id, c.total, c.passed);
    let themes: Vec<_> = coach_core::testing::oracle::themes::themes_checks(&puzzles())
        .iter()
        .map(seen)
        .collect();
    assert_eq!(
        themes,
        vec![
            ("themes-mate-in-1", 114, 114),
            ("themes-mate-in-2", 186, 186),
            ("themes-mate-in-3", 75, 75),
            ("themes-back-rank", 23, 23),
            ("themes-fork", 173, 171),
            ("themes-pin", 24, 24),
            ("themes-hanging-piece", 19, 19),
        ]
    );
    let notes: Vec<_> = coach_core::testing::oracle::themes::themes_checks(&puzzles())
        .iter()
        .flat_map(|c| c.notes.clone())
        .collect();
    assert_eq!(
        notes,
        vec![
            "of Lichess's 23 back-rank mate puzzles we also tag 23 (reported, no bar)",
            "of Lichess's 183 fork puzzles we also tag 171 (reported, no bar)",
            "of Lichess's 84 pin puzzles we also tag 24 (reported, no bar)",
            "of Lichess's 45 hanging piece puzzles we also tag 19 (reported, no bar)",
        ]
    );
    let looks = looks_offline_checks(&puzzles());
    assert_eq!(
        looks.iter().map(seen).collect::<Vec<_>>(),
        vec![("looks-perft", 2308, 2308), ("looks-legal", 934, 934)]
    );
    assert_eq!(
        looks[0].excluded,
        vec![("no mirror: someone can castle".to_owned(), 132)]
    );
    assert_eq!(looks[0].notes, vec!["mirrored looks: 1088".to_owned()]);
    let options = Options::from_config(&Config::default(), HINT_DEPTH);
    let keeps = keeps_win_check(
        &coach_core::fakes::FakeEngine::default(),
        &puzzles(),
        &options,
    )
    .await
    .unwrap();
    assert_eq!(seen(&keeps), ("puzzle-keeps-the-win", 3250, 3250));
    assert_eq!(
        keeps.notes,
        vec!["mating moves tried: 209, other moves tried: 3041".to_owned()]
    );
    let answers = looks_check(&engine(), &puzzles(), Some(20)).await.unwrap();
    assert_eq!(seen(&answers), ("looks-answers", 1868, 1868));
    assert_eq!(answers.excluded.iter().map(|(_, n)| n).sum::<usize>(), 11);
}
