//! A capture that looks free and is not (Step 10bq): "Can you take the knight? No: fxe5 wins it,
//! but then you lose a pawn and a rook." Which captures look free is read off the board, what they
//! cost off the engine's line after the capture. Rules only, and nothing is said without a reason.

use crate::because::{self, Because, Lines};
use crate::explain::{Fact, facts, value};
use crate::grades::mover_chance;
use crate::material::{exchange, find_move, material, position};
use crate::model::{Eval, Fen, Ply, PlyEval};
use crate::plain::{self, Voice};
use crate::route::{self, Step};
use shakmaty::{Chess, Color, Move, Position, Role, Square};

/// How far into the line the loss is looked for, in half-moves after the capture.
const PLIES: usize = 14;
/// Win-chance points the capture must cost to be called wrong: for a piece, and for a pawn, which
/// is often free or nearly so.
const PIECE_DROP: f64 = 5.0;
const PAWN_DROP: f64 = 10.0;
/// How many captures of one position the engine is asked about.
const ASKED: usize = 2;
/// Half-moves shown of a line whose reason is not material.
const SHOWN: usize = 6;

/// What a free-looking capture costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cost {
    /// The line ends in checkmate after this many moves of the other side.
    Mate(u32),
    /// Pieces lost after the capture, and what was taken for them, equal ones struck out.
    Pieces { lost: Vec<Role>, won: Vec<Role> },
}

/// A capture that looks free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub uci: String,
    pub piece: Role,
    pub square: Square,
}

/// A position after a move of the game (or after the better move) where something looks free, and
/// the engine's line from it, which does not take it.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub fen: Fen,
    /// The move that leads to `fen`: the played one or the better one.
    pub led: String,
    pub line: Vec<String>,
    /// The position's score, White's view.
    pub stands: Eval,
    pub offers: Vec<Offer>,
    /// The depth the line was searched at.
    pub depth: u8,
}

/// The answer, ready for the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trap {
    /// Said in bold: "Can you take the knight?" or "After fxe5".
    pub lead: String,
    /// The rest: " No: fxe5 wins it, but then you lose a pawn and a rook."
    pub text: String,
    /// The position the line starts from.
    pub fen: Fen,
    pub steps: Vec<Step>,
    /// Which of the steps shows why, counted from 0.
    pub key: usize,
}

fn play(pos: &Chess, mv: &Move) -> Option<Chess> {
    pos.clone().play(*mv).ok()
}

fn balance(pos: &Chess, me: Color) -> i32 {
    material(pos, me) - material(pos, !me)
}

/// The captures that win something by the static exchange and that the engine's line leaves alone,
/// the biggest first, one for each piece that can be taken. None in check: there the answer is
/// forced anyway.
pub fn offers(pos: &Chess, line: &[String]) -> Vec<Offer> {
    let Some(engine) = line.first().and_then(|u| find_move(pos, u)) else {
        return Vec::new();
    };
    if pos.is_check() {
        return Vec::new();
    }
    let wins = if engine.is_capture() {
        exchange(pos, &engine)
    } else {
        0
    };
    let mut found: Vec<(i32, Offer)> = Vec::new();
    for mv in &pos.legal_moves() {
        let gain = exchange(pos, mv);
        // a promotion is no bait: what it wins is the new piece
        let (Some(piece), None) = (mv.capture(), mv.promotion()) else {
            continue;
        };
        if gain < 1 || gain <= wins || taken_soon(pos, line, mv.to()) {
            continue;
        }
        let offer = Offer {
            uci: mv.to_uci(shakmaty::CastlingMode::Standard).to_string(),
            piece,
            square: mv.to(),
        };
        match found.iter_mut().find(|(_, o)| o.square == offer.square) {
            Some(same) if same.0 >= gain => {}
            Some(same) => *same = (gain, offer),
            None => found.push((gain, offer)),
        }
    }
    found.sort_by_key(|(gain, o)| (std::cmp::Reverse(*gain), u32::from(o.square)));
    found.into_iter().take(ASKED).map(|(_, o)| o).collect()
}

/// The line takes the piece on `square` where it stands with one of its side's next two moves: it can
/// be taken, only something better comes first, so "No" would be wrong.
pub(crate) fn taken_soon(pos: &Chess, line: &[String], square: Square) -> bool {
    let mut pos = pos.clone();
    for (i, uci) in line.iter().take(5).enumerate() {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        if i % 2 == 0 && mv.is_capture() && mv.to() == square {
            return true;
        }
        // it left, or something else stands there now
        if mv.from() == Some(square) || mv.to() == square {
            break;
        }
        let Some(next) = play(&pos, &mv) else { break };
        pos = next;
    }
    false
}

/// What the capture that starts `line` costs its side, and after how many half-moves of the line
/// that is on the board. `None` when it costs no material, or nothing the line can show.
pub fn price(before: &Chess, line: &[&str]) -> Option<(Cost, usize)> {
    let me = before.turn();
    let first = find_move(before, line.first()?)?;
    first.capture()?;
    let start = balance(before, me);
    let mut pos = play(before, &first)?;
    let (mut lost, mut won): (Vec<Role>, Vec<Role>) = (Vec::new(), Vec::new());
    // every quiet point after the capture: how the material stands and what was taken by then
    let mut points: Vec<(i32, usize, Vec<Role>, Vec<Role>)> = Vec::new();
    for (k, uci) in line.iter().enumerate().skip(1).take(PLIES) {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        let mine = pos.turn() == me;
        if let Some(taken) = mv.capture() {
            if mine { &mut won } else { &mut lost }.push(taken);
        }
        // a promotion changes the count without a capture: from there on it is not what was taken
        if mv.is_promotion() {
            break;
        }
        let Some(next) = play(&pos, &mv) else { break };
        pos = next;
        if pos.is_checkmate() {
            return (!mine).then(|| {
                (
                    Cost::Mate(u32::try_from(k.div_ceil(2)).unwrap_or(u32::MAX)),
                    k + 1,
                )
            });
        }
        let Some(after) = line.get(k + 1) else { break };
        if !find_move(&pos, after).is_some_and(|m| m.is_capture()) {
            points.push((balance(&pos, me) - start, k + 1, lost.clone(), won.clone()));
        }
    }
    // the first point from which the mover stays behind what they had before the capture
    let stays = points.iter().rposition(|p| p.0 >= 0).map_or(0, |i| i + 1);
    let (_, plies, mut lost, mut won) = points.into_iter().nth(stays)?;
    // a knight for a knight is a trade: only what is left over is lost
    won.retain(|w| match lost.iter().position(|l| value(*l) == value(*w)) {
        Some(i) => {
            lost.remove(i);
            false
        }
        None => true,
    });
    lost.sort_by_key(|r| value(*r));
    won.sort_by_key(|r| value(*r));
    (!lost.is_empty()).then_some((Cost::Pieces { lost, won }, plies))
}

/// Which move of the line shows why: their fork, when they go on to take what it hit, else the
/// first time they take the biggest piece that is lost for good, else their first answer.
fn key_step(before: &Chess, line: &[String], why: &Because) -> usize {
    let Because::Bait {
        cost: Cost::Pieces { lost, .. },
        ..
    } = why
    else {
        // a mate is shown by its last move, any other reason is their first answer
        return if matches!(why, Because::Bait { .. }) {
            line.len().saturating_sub(1)
        } else {
            1
        };
    };
    let most = lost.iter().copied().map(value).max().unwrap_or(0);
    let mut pos = before.clone();
    let mut forks: Vec<(usize, Square, Square)> = Vec::new();
    let mut takes = None;
    for (i, uci) in line.iter().enumerate() {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        if i % 2 == 1 {
            if let Some(hit) = forks
                .iter()
                .find(|(_, a, b)| mv.is_capture() && (mv.to() == *a || mv.to() == *b))
            {
                return hit.0;
            }
            if let Some(Fact::Fork { first, second, .. }) = fork(&pos, &mv) {
                forks.push((i, first.1, second.1));
            }
            if takes.is_none() && mv.capture().is_some_and(|r| value(r) == most) {
                takes = Some(i);
            }
        }
        let Some(next) = play(&pos, &mv) else { break };
        pos = next;
    }
    takes.unwrap_or(1)
}

fn fork(pos: &Chess, mv: &Move) -> Option<Fact> {
    facts(pos, mv, false)
        .into_iter()
        .find(|f| matches!(f, Fact::Fork { .. }))
}

/// The moves of the line, a fork said as one: the words of every line on a card.
pub fn steps(fen: &Fen, line: &[String], me: Option<crate::model::Color>) -> Vec<Step> {
    let mut out = route::steps(fen, line, me);
    let Some(mut pos) = position(fen) else {
        return out;
    };
    for step in &mut out {
        let Some(mv) = find_move(&pos, &step.uci) else {
            break;
        };
        let Some(next) = play(&pos, &mv) else { break };
        if next.is_checkmate() {
            step.does = Some(format!(
                "{}.",
                plain::fact_phrase(&Voice::new(pos.turn(), None), &Fact::Mates)
            ));
        } else if let Some(Fact::Fork { first, second, .. }) = fork(&pos, &mv) {
            let v = Voice::new(pos.turn(), Voice::of(crate::model::Color::White, me).me);
            step.does = Some(plain::attacks_both(&v, first, second));
        }
        pos = next;
    }
    out
}

/// The card's answer about `offer`, once the engine has said how the position stands after it
/// (`after`, White's view, with its line `rest`). `None` when the capture is not clearly worse, or
/// when nothing the line shows says why.
pub fn trap(
    q: &Question,
    offer: &Offer,
    after: Eval,
    rest: &[String],
    me: Option<crate::model::Color>,
) -> Option<Trap> {
    let pos = position(&q.fen)?;
    let color = if pos.turn() == Color::White {
        crate::model::Color::White
    } else {
        crate::model::Color::Black
    };
    let drop = mover_chance(color, q.stands) - mover_chance(color, after);
    let needed = if offer.piece == Role::Pawn {
        PAWN_DROP
    } else {
        PIECE_DROP
    };
    if drop < needed {
        return None;
    }
    let mv = find_move(&pos, &offer.uci)?;
    let san = shakmaty::san::SanPlus::from_move(pos.clone(), mv).to_string();
    let v = Voice::of(color, me);
    let why = because::because(&Lines {
        before: &pos,
        played: &offer.uci,
        rest,
        best: &q.line,
    });
    let whole = exchange(&pos, &mv) >= value(offer.piece);
    let text = plain::cannot_take(&san, &why, whole, &v)?;
    let shown = match &why {
        Because::Bait { plies, .. } => *plies,
        _ => SHOWN,
    };
    let line: Vec<String> = std::iter::once(offer.uci.clone())
        .chain(rest.iter().cloned())
        .take(shown)
        .collect();
    Some(Trap {
        lead: plain::can_take(offer.piece, offer.square, &v),
        text: format!(" {text}"),
        fen: q.fen.clone(),
        steps: steps(&q.fen, &line, me),
        key: key_step(&pos, &line, &why),
    })
}

/// A weak move that took something that was not free: its line, move by move. `None` when that is
/// not why the move was weak.
pub fn taken(
    fen: &Fen,
    played: &str,
    rest: &[String],
    best: &[String],
    me: Option<crate::model::Color>,
) -> Option<Trap> {
    let pos = position(fen)?;
    let mv = find_move(&pos, played)?;
    let why = because::because(&Lines {
        before: &pos,
        played,
        rest,
        best,
    });
    let san = shakmaty::san::SanPlus::from_move(pos.clone(), mv).to_string();
    let shown = match &why {
        Because::Bait { plies, .. } => *plies,
        // no material is lost, but what the question before the move says shows it as well
        _ if offers(&pos, best).iter().any(|o| o.uci == played)
            && plain::cannot_take(&san, &why, false, &Voice::new(pos.turn(), None)).is_some() =>
        {
            SHOWN
        }
        _ => return None,
    };
    let line: Vec<String> = std::iter::once(played.to_owned())
        .chain(rest.iter().cloned())
        .take(shown)
        .collect();
    Some(Trap {
        lead: format!("After {san}"),
        text: ", best play for both:".to_owned(),
        fen: fen.clone(),
        steps: steps(fen, &line, me),
        key: key_step(&pos, &line, &why),
    })
}

/// What looks free around move `ply` of a game, in the order it is asked. After a good move: on the
/// board. After a weak one also where the better move leads (`weak`): that comes first when the move
/// was the user's own (`mine`), the board first when it was not, since there the user is the one who
/// can take. Empty when nothing looks free.
pub fn questions(
    rows: &[PlyEval],
    plies: &[Ply],
    ply: usize,
    weak: bool,
    mine: bool,
) -> Vec<Question> {
    let (Some(row), Some(next), Some(here)) = (rows.get(ply), rows.get(ply + 1), plies.get(ply))
    else {
        return Vec::new();
    };
    let ask = |led: &str, line: &[String], from: &PlyEval| {
        let fen = here.fen_before.after_uci(led)?;
        let offers = offers(&position(&fen)?, line);
        (!offers.is_empty()).then(|| Question {
            fen,
            led: led.to_owned(),
            line: line.to_vec(),
            stands: from.eval,
            offers,
            depth: from.depth,
        })
    };
    let board = ask(&here.uci, &next.pv, next);
    let better = row
        .pv
        .split_first()
        .filter(|_| weak)
        .and_then(|(best, line)| ask(best, line, row));
    let order = if mine {
        [better, board]
    } else {
        [board, better]
    };
    order.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model;

    fn list(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    fn after(moves: &str) -> Fen {
        list(moves)
            .iter()
            .try_fold(Fen(model::START_FEN.to_owned()), |f, m| f.after_uci(m))
            .expect("legal moves")
    }

    /// The king runs instead of giving the rook (Stockfish, depth 16): no material is lost, and the
    /// line is still what shows why the knight was not free.
    #[test]
    fn s10bq_4_a_capture_that_opens_the_king_shows_its_line_too() {
        let runs = "d1h5 e8e7 h5e5 e7f7 f1c4 d7d5 c4d5 f7g6 e5g3 d8g5";
        let before = after(KNIGHT);
        let trap = taken(&before, "f6e5", &list(runs), &list(LEFT_ALONE), None).expect("the line");
        assert_eq!(trap.lead, "After fxe5");
        assert_eq!(trap.steps.len(), SHOWN);
        assert_eq!(trap.steps[1].san, "Qh5+");
        // a move that opens the king and takes nothing has no such line
        let start = after("e2e4 e7e5 g1f3");
        let quiet = taken(
            &start,
            "f7f6",
            &list("f3e5 f6e5 d1h5 e8e7 h5e5 e7f7 f1c4"),
            &list("b8c6 f1b5 a7a6"),
            None,
        );
        assert_eq!(quiet, None);
    }

    /// 1. e4 e5 2. Nf3 f6 3. Nxe5, with the engine's own lines (Stockfish, depth 16).
    const KNIGHT: &str = "e2e4 e7e5 g1f3 f7f6 f3e5";
    const LEFT_ALONE: &str = "d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2";
    const TAKEN: &str = "d1h5 g7g6 h5e5 d8e7 e5h8 d7d5 h8g8 e7e4 f1e2 e4g2 h1f1 b8c6 b1c3 c6d4";

    fn knight() -> Question {
        let fen = after(KNIGHT);
        let line = list(LEFT_ALONE);
        let offers = offers(&position(&fen).unwrap(), &line);
        Question {
            fen,
            led: String::new(),
            line,
            stands: Eval::Cp(197),
            offers,
            depth: 16,
        }
    }

    #[test]
    fn s10bq_1_the_knight_on_e5_looks_free_and_the_card_says_why_it_is_not() {
        let q = knight();
        assert_eq!(q.offers.len(), 1, "{:?}", q.offers);
        assert_eq!(q.offers[0].uci, "f6e5");
        let trap = trap(
            &q,
            &q.offers[0],
            Eval::Cp(402),
            &list(TAKEN),
            Some(model::Color::Black),
        )
        .expect("a trap");
        assert_eq!(trap.lead, "Can you take the knight?");
        assert_eq!(
            trap.text,
            " No: fxe5 wins it, but then you lose a pawn and a rook."
        );
        let sans: Vec<&str> = trap.steps.iter().map(|s| s.san.as_str()).collect();
        assert_eq!(sans, ["fxe5", "Qh5+", "g6", "Qxe5+", "Qe7", "Qxh8"]);
        // the fork two moves later is the reason, not the check that comes first
        assert_eq!(trap.key, 3);
        assert_eq!(
            trap.steps[3].does.as_deref(),
            Some("attacks your king and your rook on h8.")
        );
    }

    #[test]
    fn s10bq_1_the_words_follow_whose_side_you_are_on() {
        let q = knight();
        let said = |me| {
            let t = trap(&q, &q.offers[0], Eval::Cp(402), &list(TAKEN), me).unwrap();
            format!("{}{}", t.lead, t.text)
        };
        assert_eq!(
            said(Some(model::Color::White)),
            "Can they take the knight? No: fxe5 wins it, but then they lose a pawn and a rook."
        );
        assert_eq!(
            said(None),
            "Can Black take the knight? No: fxe5 wins it, but then Black loses a pawn and a rook."
        );
    }

    #[test]
    fn s10bq_2_a_capture_that_is_nearly_as_good_is_left_alone() {
        let q = knight();
        let ask = |cp| trap(&q, &q.offers[0], Eval::Cp(cp), &list(TAKEN), None);
        // under 5 points of win chance (White's view: 197 is where the position stands)
        assert_eq!(ask(230), None);
        assert!(ask(300).is_some());
    }

    #[test]
    fn s10bq_2_a_pawn_has_to_cost_twice_as_much_as_a_piece() {
        let mut q = knight();
        // the same question asked as if the piece were a pawn: 6.6 points are enough for a knight
        let six = Eval::Cp(280);
        assert!(trap(&q, &q.offers[0], six, &list(TAKEN), None).is_some());
        q.offers[0].piece = Role::Pawn;
        assert_eq!(trap(&q, &q.offers[0], six, &list(TAKEN), None), None);
        assert!(trap(&q, &q.offers[0], Eval::Cp(402), &list(TAKEN), None).is_some());
    }

    #[test]
    fn s10bq_2_nothing_is_said_without_a_reason_the_line_shows() {
        let q = knight();
        // much worse says the number, and the line shows neither a loss nor a check
        assert_eq!(
            trap(&q, &q.offers[0], Eval::Cp(900), &list("b1c3 b8c6"), None),
            None
        );
        assert_eq!(trap(&q, &q.offers[0], Eval::Cp(900), &[], None), None);
    }

    #[test]
    fn s10bq_1_what_looks_free() {
        let of = |fen: &str, line: &str| {
            let pos = position(&Fen(fen.to_owned())).unwrap();
            offers(&pos, &list(line))
                .into_iter()
                .map(|o| o.uci)
                .collect::<Vec<_>>()
        };
        // a rook, a bishop and a pawn hang: the two biggest are asked about
        let hangs = "4k3/8/3b1p2/1r6/8/8/8/1R1RKR2 w - - 0 1";
        assert_eq!(of(hangs, "e1e2"), ["b1b5", "d1d6"]);
        // the engine takes the bishop: only the rook is worth more
        assert_eq!(of(hangs, "d1d6"), ["b1b5"]);
        // it takes the rook: nothing bigger is left
        assert!(of(hangs, "b1b5").is_empty());
        // a guarded pawn is not free for a rook
        assert!(of("4k3/8/4p3/3p4/8/8/8/3RK3 w - - 0 1", "e1e2").is_empty());
        // in check there is no question
        assert!(of("4k3/8/8/3n4/8/8/4r3/3RK3 w - - 0 1", "e1e2").is_empty());
        // and none without a line
        assert!(of(hangs, "").is_empty());
    }

    #[test]
    fn s10bq_1_what_it_costs() {
        let cost = |fen: &str, line: &str| {
            let line = list(line);
            let moves: Vec<&str> = line.iter().map(String::as_str).collect();
            price(&position(&Fen(fen.to_owned())).unwrap(), &moves)
        };
        // Rxd5 takes a knight, Re1 mates
        assert_eq!(
            cost("4r1k1/8/8/3n4/8/8/5PPP/3R2K1 w - - 0 1", "d1d5 e8e1"),
            Some((Cost::Mate(1), 2))
        );
        // Qxd5 takes a knight and is lost for a pawn on top: 3 and 1 for 9
        assert_eq!(
            cost(
                "3r2k1/6pp/8/3n4/8/8/6PP/3Q2K1 w - - 0 1",
                "d1d5 d8d5 g1f1 d5d1"
            ),
            Some((
                Cost::Pieces {
                    lost: vec![Role::Queen],
                    won: vec![]
                },
                2
            ))
        );
        // a knight for a knight is a trade and costs nothing
        assert_eq!(
            cost(
                "3r2k1/6pp/8/3n4/5N2/8/6PP/6K1 w - - 0 1",
                "f4d5 d8d5 g1f1 d5d1"
            ),
            None
        );
        // no capture, no price
        assert_eq!(cost(model::START_FEN, "e2e4 e7e5 g1f3"), None);
    }

    /// The answer to `uci` in `fen`, the engine's line being `line` and `rest` what follows it.
    fn answer(fen: &str, uci: &str, line: &str, rest: &str, cp: (i32, i32)) -> Trap {
        let fen = Fen(fen.to_owned());
        let line = list(line);
        let offers = offers(&position(&fen).unwrap(), &line);
        let q = Question {
            fen,
            led: String::new(),
            line,
            stands: Eval::Cp(cp.0),
            offers,
            depth: 14,
        };
        let offer = q.offers.iter().find(|o| o.uci == uci).expect("an offer");
        let me = Some(if q.fen.white_to_move() {
            model::Color::White
        } else {
            model::Color::Black
        });
        trap(&q, offer, Eval::Cp(cp.1), &list(rest), me).expect("a trap")
    }

    #[test]
    fn s10bq_2_a_pawn_is_named_by_its_square_and_a_mate_by_its_name() {
        // 7. Bxd5 Qxf2#
        let t = answer(
            "r1b1kb1r/pp1ppppp/1qn5/3p4/4n3/1B6/PPP2PPP/RNBQK1NR w KQkq - 0 7",
            "b3d5",
            "d1e2 d7d5",
            "b6f2",
            (100, -900),
        );
        assert_eq!(t.lead, "Can you take the pawn on d5?");
        assert_eq!(t.text, " No: Bxd5 wins it, but then Qxf2# gives checkmate.");
        assert_eq!(t.key, 1);
        assert_eq!(t.steps[1].does.as_deref(), Some("gives checkmate."));
    }

    #[test]
    fn s10bq_2_the_step_that_shows_why_is_not_a_trade_on_the_way() {
        // Nxe5 Qh4+ g3 Qd4+ Kg2 Qxe5: the fork on d4 wins the knight
        let t = answer(
            "rnbqkb1r/pppp1ppp/8/4p3/8/3P1N2/PPP2KPP/RNBQ1B1R w kq - 0 5",
            "f3e5",
            "d3d4 e5d4",
            "d8h4 g2g3 h4d4 f2g2 d4e5 b1c3",
            (300, 20),
        );
        assert_eq!(t.text, " No: Nxe5 wins it, but then you lose a knight.");
        assert_eq!((t.steps[t.key].san.as_str(), t.steps.len()), ("Qd4+", 6));
        // an answer that wins something at once is its own reason, whatever is traded after it
        let t = answer(
            "3k2n1/ppp3pQ/n1q5/8/3P1p2/2b5/PPP2PbP/R2K2R1 b - - 1 16",
            "c3b2",
            "g8f6 h7g7",
            "h7g8 c6e8 g8e8 d8e8 g1g2",
            (0, 200),
        );
        assert_eq!((t.steps[t.key].san.as_str(), t.key), ("Qxg8+", 1));
    }

    #[test]
    fn s10bq_3_a_weak_capture_shows_its_own_line() {
        let fen = after(KNIGHT);
        let t = taken(
            &fen,
            "f6e5",
            &list(TAKEN),
            &list(LEFT_ALONE),
            Some(model::Color::Black),
        )
        .expect("its line");
        assert_eq!(
            format!("{}{}", t.lead, t.text),
            "After fxe5, best play for both:"
        );
        assert_eq!((t.steps.len(), t.key), (6, 3));
        // a move that takes nothing has none
        assert_eq!(
            taken(&fen, "d7d6", &list("e5f3"), &list(LEFT_ALONE), None),
            None
        );
    }

    #[test]
    fn s10bq_1_a_question_is_asked_after_the_better_move_or_the_played_one() {
        let start = after("e2e4 e7e5 g1f3 f7f6");
        let row = |ply, cp, pv: &str| PlyEval {
            pv: list(pv),
            depth: 16,
            ..PlyEval::bare(ply, Eval::Cp(cp))
        };
        let best = format!("f3e5 {LEFT_ALONE}");
        let ply = |uci: &str| Ply {
            fen_before: start.clone(),
            san: start.san_of(uci).unwrap(),
            uci: uci.to_owned(),
            clock_ms: None,
        };
        // 3. b3 was weak: after the better 3. Nxe5 the knight looks free, and nothing on the board
        let rows = [row(0, 226, &best), row(1, -64, "c7c6 d2d4")];
        for mine in [true, false] {
            let weak = questions(&rows, &[ply("b2b3")], 0, true, mine);
            assert_eq!(weak.len(), 1);
            assert_eq!(
                (&weak[0].fen, weak[0].led.as_str()),
                (&after(KNIGHT), "f3e5")
            );
            assert_eq!(weak[0].stands, Eval::Cp(226));
        }
        // 3. Nxe5 was played: the same question from the next row
        let rows = [row(0, 226, &best), row(1, 197, LEFT_ALONE)];
        let played = questions(&rows, &[ply("f3e5")], 0, false, false);
        assert_eq!(played.len(), 1);
        assert_eq!(
            (&played[0].fen, played[0].led.as_str()),
            (&after(KNIGHT), "f3e5")
        );
        assert_eq!(played[0].stands, Eval::Cp(197));
        // without the row after the move there is nothing to ask from
        assert_eq!(questions(&rows[..1], &[ply("f3e5")], 0, false, false), []);
    }

    /// 7... Bxg4 is a mistake and a bait at once: White is mated for taking. The game and the lines
    /// are real (Stockfish, depth 16).
    #[test]
    fn s10bq_1_a_weak_move_that_is_a_bait_is_asked_about_on_the_board() {
        let moves = "e2e4 g8f6 d2d3 e7e5 c1g5 h7h6 g5f6 d8f6 f2f3 d7d5 e4d5 f8c5 g2g4";
        let before = after(moves);
        let row = |ply, cp, pv: &str| PlyEval {
            pv: list(pv),
            depth: 16,
            ..PlyEval::bare(ply, Eval::Cp(cp))
        };
        let rows = [
            row(0, -592, "f6h4 e1d2 h4g5 d2c3 c5d4 c3b3"),
            row(1, -327, "d1e2 g4f5 b1c3 f6h4 e1d2 e8g8"),
        ];
        let ply = Ply {
            fen_before: before.clone(),
            san: "Bxg4".to_owned(),
            uci: "c8g4".to_owned(),
            clock_ms: None,
        };
        let asked = questions(&rows, &[ply], 0, true, false);
        let q = asked.first().expect("the bishop looks free");
        assert_eq!((q.led.as_str(), q.stands), ("c8g4", Eval::Cp(-327)));
        assert_eq!(q.offers[0].uci, "f3g4");
        let white = Some(model::Color::White);
        let trap = trap(q, &q.offers[0], Eval::Mate(-1), &list("f6f2"), white).expect("an answer");
        assert_eq!(trap.lead, "Can you take the bishop?");
        assert_eq!(
            trap.text,
            " No: fxg4 wins it, but then Qf2# gives checkmate."
        );
        assert_eq!(trap.steps[trap.key].san, "Qf2#");
    }

    /// The move 5. Ng5 gives the knight away: Black takes f2 with check first and the knight right after, so
    /// the card must not say "No" to it. The game and the line are real (Stockfish, depth 16).
    #[test]
    fn s10bq_2_a_piece_the_engine_takes_a_move_later_is_not_asked_about() {
        let pos = position(&after("e2e4 e7e5 g1f3 g8f6 b1c3 f8c5 f1c4 f6g4 f3g5")).unwrap();
        let first = list("c5f2 e1f1 d8g5 h2h3 d7d6 h3g4");
        assert_eq!(offers(&pos, &first), []);
        // the same capture left out of the line is asked about, and so is one that comes much later
        let never = list("c5f2 e1f1 d7d6 h2h3 b8c6");
        assert_eq!(offers(&pos, &never)[0].uci, "d8g5");
        let late = list("c5f2 e1f1 d7d6 h2h3 b8c6 a2a3 d8g5");
        assert_eq!(offers(&pos, &late)[0].uci, "d8g5");
        // a knight that went away and one that came to the same square are not the one asked about
        let left = list("c5f2 e1f1 d7d6 g5f3 b8c6");
        assert_eq!(offers(&pos, &left)[0].uci, "d8g5");
    }

    /// Both places have a bait: whoever moved decides which is asked first.
    #[test]
    fn s10bq_1_the_users_own_weak_move_is_asked_about_where_the_better_one_leads() {
        // after 3. Nxe5 the knight is the bait, whether it was played or was better
        let start = after("e2e4 e7e5 g1f3 f7f6");
        let row = |ply, pv: String| PlyEval {
            pv: list(&pv),
            depth: 16,
            ..PlyEval::bare(ply, Eval::Cp(0))
        };
        // as if 3. Nxe5 was weak and 3. Nd4 better: both knights can be taken by a pawn
        let rows = [
            row(0, "f3d4 g8h6 d4f3".to_owned()),
            row(1, LEFT_ALONE.to_owned()),
        ];
        let ply = Ply {
            fen_before: start.clone(),
            san: "Nxe5".to_owned(),
            uci: "f3e5".to_owned(),
            clock_ms: None,
        };
        let led = |mine| -> Vec<String> {
            questions(&rows, std::slice::from_ref(&ply), 0, true, mine)
                .into_iter()
                .map(|q| q.led)
                .collect()
        };
        assert_eq!(led(true), ["f3d4", "f3e5"]);
        assert_eq!(led(false), ["f3e5", "f3d4"]);
    }
}
