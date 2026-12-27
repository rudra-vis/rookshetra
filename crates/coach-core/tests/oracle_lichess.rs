//! Step 10al: 50 public games with Lichess's own analysis. Their scores rebuild Lichess's
//! judgments and accuracy; the app's own analysis of them (recorded at depth 16) gives the
//! numbers that are only reported.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::testing::oracle::fixtures::{LichessGame, Recorded, parse_answers, parse_games};
use coach_core::testing::oracle::lichess::{
    accuracy_check, accuracy_gap, analyse, app_grades, grade_gaps, judgment_check, second_opinion,
};
use coach_core::testing::oracle::report::Check;

fn games() -> Vec<LichessGame> {
    parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap()
}

#[test]
fn s10al_5_every_judgment_lichess_made_is_rebuilt() {
    let check = judgment_check(&games());
    assert!(check.total > 300, "{}", check.result());
    assert!(check.met(), "{}", check.summary());
}

#[test]
fn s10al_6_every_accuracy_lichess_gave_is_rebuilt() {
    let check = accuracy_check(&games());
    assert_eq!(check.total, 100);
    assert!(check.met(), "{}", check.summary());
}

#[test]
fn s10al_4_a_wrong_accuracy_fails_the_suite() {
    let mut wrong = games();
    wrong[0].accuracy.0 = wrong[0].accuracy.0.saturating_sub(2);
    let check = accuracy_check(&wrong);
    assert!(!check.met());
    assert_eq!(check.misses.len(), 1);
}

#[test]
fn s10al_2_the_corpus_keeps_no_player_names() {
    let text = include_str!("fixtures/oracle/games.tsv");
    assert_eq!(games().len(), 50);
    for name in ["maia", "DrNykterstein", "drnykterstein"] {
        assert!(!text.contains(name), "{name}");
    }
}

#[tokio::test]
async fn s10al_14_the_apps_grades_stand_next_to_lichesss() {
    let engine =
        Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_games.tsv")).unwrap());
    let games = games();
    let mut analysed = Vec::new();
    for game in &games {
        analysed.push(analyse(&engine, game, 16).await.unwrap());
    }
    let graded: Vec<_> = games
        .iter()
        .zip(&analysed)
        .map(|(g, a)| (g, a, app_grades(a)))
        .collect();
    let gaps = grade_gaps("grades-app", "Grades", &graded);
    assert!(gaps.total > 2000, "{}", gaps.result());
    // every move two or more steps apart is listed with the reason
    for miss in &gaps.misses {
        assert!(
            miss.contains("app ") && miss.contains("Lichess ") && miss.contains("): "),
            "{miss}"
        );
    }
    // S10am-11: three moves that let a draw by repetition come were Best to the app and Blunders
    // to Lichess (B-124). Told the moves, the app is now within one step on each.
    for move_ in [
        "game FhmRWuot move 41... Qf4+",
        "game QDc0ciE9 move 54... Kg2",
        "game glizeUzb move 35... Rh2+",
    ] {
        assert!(
            !gaps.misses.iter().any(|m| m.starts_with(move_)),
            "{move_} is still two or more grade steps from Lichess"
        );
    }
    // 10al's agreement is the floor: 61 moves of 3,692 were two or more steps apart
    assert!(gaps.misses.len() <= 61, "{}", gaps.misses.len());
    let accuracy: Vec<_> = graded.iter().map(|(g, _, m)| (*g, m.clone())).collect();
    let accuracy = accuracy_gap("accuracy-app", "Accuracy", &accuracy);
    assert_eq!(accuracy.total, 100);
    assert!(
        accuracy.notes.iter().any(|n| n.contains("median")),
        "{:?}",
        accuracy.notes
    );
}

/// An engine that likes the position before a move as 0 and the one after it as +400 for the
/// side to move there, whatever the depth.
struct Fixed {
    before: String,
}

impl coach_core::ports::Engine for Fixed {
    async fn analyse(
        &self,
        fen: &coach_core::model::Fen,
        _limits: coach_core::model::Limits,
    ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
        let cp = if fen.0 == self.before { 0 } else { 400 };
        Ok(coach_core::model::Analysis {
            lines: vec![coach_core::model::EngineLine {
                eval: coach_core::model::Eval::Cp(cp),
                pv: Vec::new(),
            }],
        })
    }

    async fn analyse_after(
        &self,
        start: &coach_core::model::Fen,
        _moves: &[String],
        limits: coach_core::model::Limits,
    ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
        self.analyse(start, limits).await
    }
}

#[tokio::test]
async fn s10al_mutants_a_move_the_engines_disagree_on_is_asked_again_and_the_answer_written() {
    let games = games();
    let plies = games[0].plies().unwrap();
    let engine = Fixed {
        before: plies[2].fen_before.0.clone(),
    };
    let differ = "the two engines score the move differently";
    let mut check = Check::new("t", "t", "100%", Some(1.0));
    check.misses = vec![
        format!(
            "game {} move 2. x (app Good; Lichess Blunder): {differ}",
            games[0].id
        ),
        format!(
            "game {} move 2. x (app Good; Lichess Blunder): some other reason",
            games[0].id
        ),
    ];
    second_opinion(&engine, &mut check, &games, 20)
        .await
        .unwrap();
    // 50 before; after it the opponent stands at about 81, so the mover gave up 50 - 19 = 31
    assert!(
        check.misses[0].ends_with(&format!(
            "{differ}; asked again at depth 20, the app's engine says the move gave up 31 points"
        )),
        "{}",
        check.misses[0]
    );
    assert!(
        check.misses[1].ends_with("some other reason"),
        "{}",
        check.misses[1]
    );
}
