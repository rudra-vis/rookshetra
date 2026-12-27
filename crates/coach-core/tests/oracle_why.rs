//! Step 10ai: the reasons the cards and the move-map hover give for a better move, checked again
//! on the 10al corpus (its 50 games analysed by the recorded engine at depth 16), and on every
//! legal move of 500 corpus positions.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::explain::{ExplainInput, better_reasons, explain};
use coach_core::grades::{Grade, Rule};
use coach_core::model::{Eval, Fen};
use coach_core::testing::oracle::board::Board;
use coach_core::testing::oracle::exchange::{cheapest_first, of_capture};
use coach_core::testing::oracle::fixtures::{
    POSITION_SEED, Recorded, parse_answers, parse_games, positions,
};
use coach_core::testing::oracle::lichess::analyse;
use coach_core::testing::oracle::why::{every_move_check, verify, why_check};
use coach_core::why::Reason;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Position};

#[tokio::test]
async fn s10ai_13_every_reason_on_the_corpus_passes_its_oracle() {
    let engine =
        Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_games.tsv")).unwrap());
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    let mut analysed = Vec::new();
    for game in &games {
        analysed.push(analyse(&engine, game, 16).await.unwrap());
    }
    let check = why_check(&analysed);
    println!(
        "{}\n{:?}\n{:?}",
        check.result(),
        check.notes,
        check.excluded
    );
    assert!(check.met(), "{}", check.summary());
    assert!(check.total > 100, "{}", check.result());
}

#[test]
fn s10ai_9_on_500_corpus_positions_every_reason_is_true_on_the_board() {
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    let list: Vec<_> = positions(&games, 500, POSITION_SEED)
        .into_iter()
        .take(500)
        .collect();
    assert_eq!(list.len(), 500);
    let check = every_move_check(&list);
    println!("{}", check.result());
    assert!(check.met(), "{}", check.summary());
    assert!(check.total > 500, "{}", check.result());
}

/// The 10z no-false-fact rule on the new words: on the same positions, every legal move taken as
/// the better one against every other as the played one. Each reason on the card is checked again
/// apart, and "winning the ..." is never said of a square the played move wins too.
#[test]
fn s10ai_10_no_new_word_claims_what_the_board_or_the_played_move_denies() {
    let fens = [
        "rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3",
        "r1bk3r/pppp1ppp/2n1p3/8/1b2P1Q1/2PP4/PP3PPP/RN2KBNR w KQ - 1 7",
        "N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22",
        "N7/8/6p1/p2QPk2/1p1P1N2/6P1/PP3P1P/R4RK1 b - - 2 26",
        "r2qk3/8/8/3N4/8/8/8/4K3 w - - 0 1",
        // two moves that win the same bishop (B-145): without them the rule is never tried
        "6k1/5ppp/8/8/3b4/2P5/5PPP/3Q2K1 w - - 0 1",
    ];
    let (mut reasons, mut winning) = (0usize, 0usize);
    for text in fens {
        let fen = Fen(text.to_owned());
        let board = Board::from_fen(text).unwrap();
        let pos: Chess = text
            .parse::<shakmaty::fen::Fen>()
            .unwrap()
            .into_position(CastlingMode::Standard)
            .unwrap();
        let moves: Vec<String> = pos
            .legal_moves()
            .iter()
            .map(|m| UciMove::from_standard(*m).to_string())
            .collect();
        for best in &moves {
            let line = vec![best.clone()];
            for played in moves.iter().filter(|m| *m != best) {
                let input = ExplainInput {
                    fen_before: &fen,
                    played,
                    best_line: &line,
                    played_rest: &[],
                    before: Eval::Cp(0),
                    next: Eval::Cp(0),
                    second: None,
                    second_uci: None,
                    grade: Grade::Mistake,
                    rule: Rule::Mistake,
                    chance_before: 50.0,
                    chance_after: 50.0,
                    me: None,
                    reason: None,
                };
                for reason in better_reasons(&input) {
                    assert!(!matches!(reason, Reason::KeepsLead { .. }));
                    reasons += 1;
                    let none: [String; 0] = [];
                    let result = verify(
                        &fen,
                        &line,
                        Eval::Cp(0),
                        Some((played, none.as_slice())),
                        &reason,
                    );
                    assert_eq!(result, Ok(()), "{text} {played} {best} {reason:?}");
                }
                // under 2 points no card names a better move, so the card is read with a real loss
                let worse = ExplainInput {
                    chance_after: 30.0,
                    ..input
                };
                let better = explain(&worse).and_then(|c| c.fix);
                let Some(claim) = better.as_deref().and_then(|b| b.split(" It wins ").nth(1))
                else {
                    continue;
                };
                winning += 1;
                // "wins Black's bishop on d4": the played move must not win that square too
                let square = claim.split(" on ").nth(1).unwrap().get(0..2).unwrap();
                let (from, to) = (index(&played[0..2]), index(&played[2..4]));
                let takes_it = played[2..4] == *square && board.at(to).is_some();
                let wins_too = takes_it
                    && of_capture(&board, from, to, None, None, cheapest_first)
                        .is_some_and(|gain| gain >= 2);
                assert!(!wins_too, "{text} {played}: {better:?}");
            }
        }
    }
    assert!(reasons > 200 && winning > 20, "{reasons} {winning}");
}

/// "e4" as the second board counts it.
fn index(square: &str) -> usize {
    usize::from(square.parse::<shakmaty::Square>().unwrap())
}

/// The check counts the weak moves, the cards with a reason, and every reason said, by kind.
#[tokio::test]
async fn s10ai_mutants_the_why_check_counts_what_it_looked_at() {
    use coach_core::explain::why_game;
    use coach_core::grades::mover_view;
    use coach_core::model::Color;
    use coach_core::testing::oracle::lichess::app_grades;
    use coach_core::why::why_move;
    use std::collections::BTreeMap;
    let engine =
        Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_games.tsv")).unwrap());
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    let mut analysed = Vec::new();
    for game in &games {
        analysed.push(analyse(&engine, game, 16).await.unwrap());
    }
    let name = |r: &Reason| match r {
        Reason::Mates { .. } => "mates",
        Reason::WinsMaterial { .. } => "wins material",
        Reason::StopsThreat { .. } => "stops a threat",
        Reason::MakesThreat { .. } => "makes a threat",
        Reason::KeepsLead { .. } => "keeps the score",
    };
    let (mut weak, mut with) = (0, 0);
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for game in &analysed {
        let graded = app_grades(game);
        let cards = why_game(&game.rows, &game.plies, &graded);
        for (i, ply) in game.plies.iter().enumerate() {
            let (Some(row), Some(_), Some(g)) =
                (game.rows.get(i), game.rows.get(i + 1), graded.get(i))
            else {
                continue;
            };
            weak += usize::from(matches!(
                g.grade,
                Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
            ));
            let card = cards.get(i).cloned().unwrap_or_default();
            with += usize::from(!card.is_empty());
            let color = if ply.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            let hover = why_move(&ply.fen_before, &row.pv, mover_view(color, row.eval), None);
            for reason in card.iter().chain(&hover) {
                *kinds.entry(name(reason)).or_insert(0) += 1;
            }
        }
    }
    assert!(weak > 100 && with > 50, "{with} of {weak}");
    let check = why_check(&analysed);
    let mut expected = vec![format!(
        "weak moves (Inaccuracy or worse, both sides) with at least one reason on the card: {with} of {weak}"
    )];
    expected.extend(
        kinds
            .iter()
            .map(|(kind, n)| format!("reasons said, {kind}: {n}")),
    );
    assert_eq!(check.notes, expected);
    assert!(kinds.len() >= 4, "{kinds:?}");
}

/// Step 10av (S10av-14): the card rules on every card of the 10al corpus games, as White, as Black
/// and with no side known, replayed from the recorded engine answers.
#[tokio::test]
async fn s10av_14_every_card_of_the_corpus_follows_the_sentence_rules() {
    use coach_core::testing::oracle::plain::plain_check;
    let engine =
        Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_games.tsv")).unwrap());
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    let mut analysed = Vec::new();
    for game in &games {
        analysed.push(analyse(&engine, game, 16).await.unwrap());
    }
    let check = plain_check(&analysed, &games);
    println!("{}\n{:?}\n{:?}", check.result(), check.notes, check.misses);
    assert!(check.met(), "{}", check.summary());
    assert!(check.total > 300, "{}", check.result());
}
