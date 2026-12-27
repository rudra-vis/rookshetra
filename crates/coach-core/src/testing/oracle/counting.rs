//! The checks of the numbers that need no engine: perft, the exchange and Square control.

use super::board::{self, Board};
use super::report::Check;
use super::{control, exchange};
use crate::control::square_control;
use crate::material;
use crate::model::{Color, Fen};
use shakmaty::{CastlingMode, Chess, Position, Square};

/// A shakmaty position for `fen`; `None` when it is not legal.
fn chess(fen: &Fen) -> Option<Chess> {
    fen.0
        .parse::<shakmaty::fen::Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

/// The app's exchange numbers (every legal capture, and what can be won on every piece) against
/// the recursive search; and, only reported, how often a different capture order wins more.
pub fn exchange_checks(positions: &[Fen]) -> (Check, Check) {
    let mut exact = Check::new(
        "exchange",
        "Who wins a trade: every capture and every piece, against a second, separate search",
        "100%",
        Some(1.0),
    );
    let mut orders = Check::new(
        "exchange-order",
        "Pieces where the result differs when both sides may capture in any order, not cheapest-first (a known limit)",
        "",
        None,
    );
    for fen in positions {
        let (Some(pos), Some(board)) = (chess(fen), Board::from_fen(&fen.0)) else {
            exact.skip("not a legal position");
            continue;
        };
        for mv in pos.legal_moves().iter().filter(|m| m.is_capture()) {
            let Some(from) = mv.from() else { continue };
            let to = mv.to();
            let passing = mv
                .is_en_passant()
                .then(|| usize::from(Square::from_coords(to.file(), from.rank())));
            let expected = exchange::of_capture(
                &board,
                usize::from(from),
                usize::from(to),
                mv.promotion().map(|r| r.char() as u8),
                passing,
                exchange::cheapest_first,
            );
            let got = material::exchange(&pos, mv);
            exact.count(expected == Some(got), || {
                format!(
                    "{} {}{}: app {got}, second search {expected:?}",
                    fen.0,
                    board::name(usize::from(from)),
                    board::name(usize::from(to)),
                )
            });
        }
        for square in 0..64 {
            let Some(man) = board.at(square) else {
                continue;
            };
            if man.role == b'k' {
                continue;
            }
            let Ok(target) = u32::try_from(square).map(Square::new) else {
                continue;
            };
            let by = if man.white {
                shakmaty::Color::Black
            } else {
                shakmaty::Color::White
            };
            let expected = exchange::cheapest_first(&board, square, !man.white);
            let got = material::exchange_on(pos.board(), target, by);
            exact.count(expected == got, || {
                format!(
                    "{} piece on {}: app {got}, second search {expected}",
                    fen.0,
                    board::name(square),
                )
            });
            let best = exchange::any_order(&board, square, !man.white);
            orders.count(best == expected, || {
                format!(
                    "{} piece on {}: cheapest-first wins {expected}, the best order {best}",
                    fen.0,
                    board::name(square),
                )
            });
        }
    }
    (exact, orders)
}

/// The Square control counts against the second board's walk and against real legal captures of a
/// dummy piece. A real capture may be fewer only by pieces the rules stop (a pin, the king, a
/// check), which are counted and named.
pub fn control_checks(positions: &[Fen]) -> (Check, Check) {
    let mut walk = Check::new(
        "control",
        "Square control: how many pieces cover each square, against a square-by-square walk",
        "100%",
        Some(1.0),
    );
    let mut real = Check::new(
        "control-captures",
        "Square control against real captures of a dummy piece (pins, kings and checks sorted out)",
        "100%",
        Some(1.0),
    );
    let mut limits = [0usize; 3];
    for fen in positions {
        let (Some(layer), Some(board)) =
            (square_control(fen, Color::White), Board::from_fen(&fen.0))
        else {
            walk.skip("not a legal position");
            continue;
        };
        for count in &layer.squares {
            let square = usize::from(count.square);
            for (white, got) in [(true, count.mine), (false, count.theirs)] {
                let expected = control::covering(&board, square, white).len();
                let side = if white { "White" } else { "Black" };
                walk.count(expected == usize::from(got), || {
                    format!(
                        "{} {} {side}: app {got}, walk {expected}",
                        fen.0,
                        board::name(square),
                    )
                });
                if expected == 0 && got == 0 {
                    continue;
                }
                let Some(found) = control::captures(&board, square, white) else {
                    real.skip("a king stands on the square, or no dummy position is legal");
                    continue;
                };
                for (_, limit) in &found.stopped {
                    limits[*limit as usize] += 1;
                }
                real.count(found.legal + found.stopped.len() == usize::from(got), || {
                    format!(
                        "{} {} {side}: app {got}, real captures {} plus {} stopped by the rules",
                        fen.0,
                        board::name(square),
                        found.legal,
                        found.stopped.len(),
                    )
                });
            }
        }
    }
    for (limit, n) in [
        control::Limit::Pin,
        control::Limit::King,
        control::Limit::Check,
    ]
    .into_iter()
    .zip(limits)
    {
        real.notes.push(format!(
            "counted as covering but unable to capture because of {}: {n}",
            limit.words()
        ));
    }
    (walk, real)
}

/// One published node count: a position, a depth and the number of move paths of that length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Perft {
    pub name: String,
    pub depth: u32,
    pub nodes: u64,
    pub fen: Fen,
}

pub fn parse_perft(text: &str) -> Result<Vec<Perft>, String> {
    text.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let bad = || format!("perft line: {line}");
            let f: Vec<&str> = line.split('\t').collect();
            let [name, depth, nodes, fen] = f[..] else {
                return Err(bad());
            };
            Ok(Perft {
                name: name.to_owned(),
                depth: depth.parse().map_err(|_| bad())?,
                nodes: nodes.parse().map_err(|_| bad())?,
                fen: Fen(fen.to_owned()),
            })
        })
        .collect()
}

/// The rules library counts every move path to a depth and must match the published numbers.
/// Counts above `most_nodes` are left to the live run.
pub fn perft_check(rows: &[Perft], most_nodes: u64) -> Check {
    let mut check = Check::new(
        "perft",
        "Legal moves: every path counted to a depth, against the published numbers",
        "100%",
        Some(1.0),
    );
    let mut counted = 0;
    for row in rows {
        if row.nodes > most_nodes {
            check.skip("too large for this run");
            continue;
        }
        let Some(pos) = chess(&row.fen) else {
            check.count(false, || format!("{}: not a legal position", row.name));
            continue;
        };
        let found = shakmaty::perft(&pos, row.depth);
        counted += found;
        check.count(found == row.nodes, || {
            format!(
                "{} depth {}: counted {found}, published {}",
                row.name, row.depth, row.nodes
            )
        });
    }
    check.notes.push(format!("move paths counted: {counted}"));
    check
}
