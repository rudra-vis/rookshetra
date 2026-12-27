//! The user's worst moves across analysed games. Pure: games and their saved evals in, rows out.

use crate::labels::{judge_rows, mover};
use crate::model::{Color, GameId, MoveLabel, PlyEval, StoredGame};
use crate::winchance::Thresholds;
use time::OffsetDateTime;

/// One row of `coach report`.
#[derive(Debug, Clone, PartialEq)]
pub struct WorstMove {
    pub game: GameId,
    pub opponent: String,
    pub played_at: OffsetDateTime,
    /// Move number as chess players count it: `12` for White's 12th move, also for Black's.
    pub move_number: u32,
    pub color: Color,
    pub played_san: String,
    /// What the engine preferred, in SAN; `None` when the engine had no move.
    pub best_san: Option<String>,
    /// Win-chance points the move gave up, mover's view.
    pub drop: f64,
    pub label: MoveLabel,
}

impl WorstMove {
    /// `12.` for White and `12...` for Black, as in a score sheet.
    pub fn move_text(&self) -> String {
        match self.color {
            Color::White => format!("{}.", self.move_number),
            Color::Black => format!("{}...", self.move_number),
        }
    }
}

/// The `limit` biggest labelled drops over all `games`, biggest first (ties: older game, earlier
/// move). A game without evals, or without a known colour for the user, adds nothing. Evals that
/// do not cover the whole game (an unfinished analysis) are skipped, not guessed.
pub fn worst_moves(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &Thresholds,
    limit: usize,
) -> Vec<(WorstMove, u32)> {
    let mut rows: Vec<(WorstMove, u32)> = Vec::new();
    for (id, game, evals) in games {
        let Some(first_ply) = game.plies.first() else {
            continue;
        };
        if evals.len() != game.plies.len() + 1 {
            continue;
        }
        let first = if first_ply.fen_before.white_to_move() {
            Color::White
        } else {
            Color::Black
        };
        for j in judge_rows(evals, &game.plies, first, game.my_color, thresholds) {
            let Some(label) = j.label else { continue };
            let idx = j.ply as usize;
            let (Some(ply), Some(eval)) = (game.plies.get(idx), evals.get(idx)) else {
                continue;
            };
            let color = mover(first, j.ply);
            let opponent = match color {
                Color::White => game.black.clone(),
                Color::Black => game.white.clone(),
            };
            rows.push((
                WorstMove {
                    game: *id,
                    opponent,
                    played_at: game.played_at,
                    move_number: j.ply / 2 + 1 + u32::from(first == Color::Black && j.ply % 2 == 1),
                    color,
                    played_san: ply.san.clone(),
                    best_san: eval
                        .best_uci
                        .as_deref()
                        .and_then(|uci| ply.fen_before.san_of(uci)),
                    drop: j.drop,
                    label,
                },
                j.ply,
            ));
        }
    }
    rows.sort_by(|a, b| {
        b.0.drop
            .total_cmp(&a.0.drop)
            .then(a.0.game.0.cmp(&b.0.game.0))
            .then(a.1.cmp(&b.1))
    });
    rows.truncate(limit);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Eval, Fen, GameResult, Ply, START_FEN, SourceName, TimeControl, UserId};

    fn ply(fen: &str, uci: &str, san: &str) -> Ply {
        Ply {
            san: san.into(),
            uci: uci.into(),
            fen_before: Fen(fen.into()),
            clock_ms: None,
        }
    }

    /// 1. e4 e5 2. Qh5 (a game of 3 plies from the start position)
    fn game(color: Option<Color>) -> StoredGame {
        let f0 = START_FEN;
        let f1 = Fen(f0.into()).after_uci("e2e4").unwrap();
        let f2 = f1.after_uci("e7e5").unwrap();
        StoredGame {
            user: UserId("ann".into()),
            source: SourceName::Lichess,
            source_id: "g".into(),
            pgn: "*".into(),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: color,
            result: GameResult::Unfinished,
            time_control: TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: crate::details::GameDetails::default(),
            plies: vec![
                ply(f0, "e2e4", "e4"),
                ply(&f1.0, "e7e5", "e5"),
                ply(&f2.0, "d1h5", "Qh5"),
            ],
        }
    }

    fn row(p: u32, cp: i32, best: Option<&str>) -> PlyEval {
        PlyEval {
            best_uci: best.map(str::to_owned),
            ..PlyEval::bare(p, Eval::Cp(cp))
        }
    }

    fn evals(last: i32) -> Vec<PlyEval> {
        // White-view cp for the 4 positions; the last move (ply 2, White's) drops to `last`
        vec![
            row(0, 30, Some("e2e4")),
            row(1, 30, Some("e7e5")),
            row(2, 30, Some("g1f3")),
            row(3, last, None),
        ]
    }

    #[test]
    fn s5_10_a_blunder_becomes_a_row_with_played_and_best_in_san() {
        let g = vec![(GameId(7), game(Some(Color::White)), evals(-400))];
        let rows = worst_moves(&g, &Thresholds::default(), 10);
        assert_eq!(rows.len(), 1);
        let r = &rows[0].0;
        assert_eq!(
            (r.game, r.move_number, r.color),
            (GameId(7), 2, Color::White)
        );
        assert_eq!(r.played_san, "Qh5");
        assert_eq!(r.best_san.as_deref(), Some("Nf3"));
        assert_eq!(r.label, MoveLabel::Blunder);
        assert_eq!(r.opponent, "bob");
        assert_eq!(r.move_text(), "2.");
        assert!(r.drop > 30.0);
    }

    #[test]
    fn s5_10_black_moves_get_dots_and_the_other_opponent() {
        // as Black: ply 1 (e5) loses 400 cp for Black
        let mut e = evals(30);
        e[1] = row(1, 30, Some("c7c5"));
        e[2] = row(2, 430, Some("g1f3"));
        let rows = worst_moves(
            &[(GameId(1), game(Some(Color::Black)), e)],
            &Thresholds::default(),
            10,
        );
        let r = &rows[0].0;
        assert_eq!(
            (r.move_number, r.color, r.played_san.as_str()),
            (1, Color::Black, "e5")
        );
        assert_eq!(r.move_text(), "1...");
        assert_eq!(r.opponent, "ann");
    }

    #[test]
    fn s5_10_rows_are_sorted_by_drop_limited_and_stable() {
        let big = (GameId(2), game(Some(Color::White)), evals(-600));
        let small = (GameId(1), game(Some(Color::White)), evals(-100));
        let rows = worst_moves(&[small.clone(), big.clone()], &Thresholds::default(), 10);
        assert_eq!(rows.iter().map(|r| r.0.game.0).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(
            worst_moves(&[small, big], &Thresholds::default(), 1).len(),
            1
        );
        // equal drops: the older game first
        let a = (GameId(5), game(Some(Color::White)), evals(-400));
        let b = (GameId(3), game(Some(Color::White)), evals(-400));
        let rows = worst_moves(&[a, b], &Thresholds::default(), 10);
        assert_eq!(rows.iter().map(|r| r.0.game.0).collect::<Vec<_>>(), [3, 5]);
    }

    #[test]
    fn s5_10_unlabelled_unanalysed_and_unknown_colour_games_add_nothing() {
        let t = Thresholds::default();
        assert!(
            worst_moves(&[(GameId(1), game(Some(Color::White)), evals(25))], &t, 10).is_empty()
        );
        assert!(worst_moves(&[(GameId(1), game(Some(Color::White)), vec![])], &t, 10).is_empty());
        assert!(
            worst_moves(
                &[(
                    GameId(1),
                    game(Some(Color::White)),
                    evals(-400)[..3].to_vec()
                )],
                &t,
                10
            )
            .is_empty()
        );
        assert!(worst_moves(&[(GameId(1), game(None), evals(-400))], &t, 10).is_empty());
        let mut empty = game(Some(Color::White));
        empty.plies.clear();
        assert!(worst_moves(&[(GameId(1), empty, vec![])], &t, 10).is_empty());
    }

    #[test]
    fn s5_10_a_missing_best_move_is_none_not_a_crash() {
        let mut e = evals(-400);
        e[2].best_uci = None;
        let rows = worst_moves(
            &[(GameId(1), game(Some(Color::White)), e.clone())],
            &Thresholds::default(),
            10,
        );
        assert_eq!(rows[0].0.best_san, None);
        e[2].best_uci = Some("a1a8".into()); // not legal here
        let rows = worst_moves(
            &[(GameId(1), game(Some(Color::White)), e)],
            &Thresholds::default(),
            10,
        );
        assert_eq!(rows[0].0.best_san, None);
    }

    #[test]
    fn s5_10_a_game_that_starts_with_black_counts_moves_from_one() {
        // FEN start with Black to move: ply 0 is Black's first move: "1..."
        let fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let mut g = game(Some(Color::Black));
        let f1 = Fen(fen.into()).after_uci("e7e5").unwrap();
        g.plies = vec![ply(fen, "e7e5", "e5"), ply(&f1.0, "g1f3", "Nf3")];
        let e = vec![
            row(0, 0, Some("c7c5")),
            row(1, 400, None),
            row(2, 400, None),
        ];
        let r = &worst_moves(&[(GameId(1), g, e)], &Thresholds::default(), 10)[0].0;
        assert_eq!((r.move_number, r.color), (1, Color::Black));
    }

    #[test]
    fn s5_10_move_numbers_in_a_game_that_starts_with_black() {
        // Black plays ply 0 and 2, White plays ply 1 and 3: moves 1..., 2., 2..., 3.
        let start = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let mut fens = vec![Fen(start.into())];
        let moves = ["e7e5", "g1f3", "b8c6", "f1b5"];
        for m in moves {
            let next = fens.last().unwrap().after_uci(m).unwrap();
            fens.push(next);
        }
        let sans = ["e5", "Nf3", "Nc6", "Bb5"];
        let plies: Vec<Ply> = (0..4).map(|i| ply(&fens[i].0, moves[i], sans[i])).collect();
        let mut g = game(Some(Color::White));
        g.plies = plies;
        // White-view evals: every move of both sides swings 600 cp against the mover
        let cps = [0, 600, 0, 600, 0];
        let evals: Vec<PlyEval> = cps
            .iter()
            .enumerate()
            .map(|(i, c)| row(i as u32, *c, None))
            .collect();
        let t = Thresholds::default();
        let white = worst_moves(&[(GameId(1), g.clone(), evals.clone())], &t, 10);
        let mut got: Vec<(u32, String)> = white
            .iter()
            .map(|r| (r.0.move_number, r.0.move_text()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [(2, "2.".to_string()), (3, "3.".to_string())],
            "White's plies 1 and 3"
        );
        g.my_color = Some(Color::Black);
        let black = worst_moves(&[(GameId(1), g, evals)], &t, 10);
        let mut got: Vec<(u32, String)> = black
            .iter()
            .map(|r| (r.0.move_number, r.0.move_text()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [(1, "1...".to_string()), (2, "2...".to_string())],
            "Black's plies 0 and 2"
        );
    }
}
