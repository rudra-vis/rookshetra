//! Finishing: what players of a band look at once they are far ahead. The habit score knows how
//! usual a move is, but not that the game is won and has to be ended; this adds 44 facts a player
//! sees on the board (does it mate, does it stalemate, how much room has their king left, does it
//! let a pawn queen, does it go anywhere), each with a weight fitted on what players of the band
//! played (`data/habits/finish.tsv`). It speaks only when the side to move is 5 or more points of
//! material ahead. A port of `tools/finish/fin/src/fin.rs` of the study; the golden positions in
//! `data/habits/golden-finish.tsv` hold it to the study's scores.

use super::HabitError;
use super::feats::{Pre, rank_rel, ridx, see, threat, uci_squares, val};
use shakmaty::{Bitboard, Board, Chess, Color, Move, Position, Role, Square, attacks};

const TABLE: &str = include_str!("../../../data/habits/finish.tsv");

/// Points of material ahead (pawn 1, knight and bishop 3, rook 5, queen 9) from which it speaks.
const AHEAD: i32 = 5;

/// The facts, in the order of the table's rows.
const FACTS: [&str; 44] = [
    "habit",
    "mate_queen",
    "mate_rook",
    "mate_other",
    "stalemate",
    "threatens_mate",
    "misses_mate",
    "king_closer",
    "king_closer_one_heavy",
    "piece_closer",
    "lets_pawn_queen",
    "stops_pawn_queen",
    "lets_pawn_7th",
    "stops_pawn_7th",
    "takes_far_passer",
    "undoes_own",
    "same_piece",
    "goes_nowhere",
    "check_exits_0",
    "check_exits_1",
    "check_exits_2",
    "check_exits_3",
    "quiet_exits_0",
    "quiet_exits_1",
    "quiet_exits_2",
    "quiet_exits_3",
    "quiet_exits_4",
    "quiet_exits_5",
    "area",
    "area_change",
    "check_loses",
    "beside_king_covered",
    "beside_king_bare",
    "cuts_king_off",
    "still_hangs",
    "saves_hanging",
    "moves_pawn",
    "moves_knight",
    "moves_bishop",
    "moves_rook",
    "moves_queen",
    "moves_king",
    "takes_pawn",
    "takes_piece",
];

const HABIT: usize = 0;
const MATE: usize = 1;
const STALEMATE: usize = 4;
const THREATENS_MATE: usize = 5;
const MISSES_MATE: usize = 6;
const KING_CLOSER: usize = 7;
const KING_CLOSER_ONE_HEAVY: usize = 8;
const PIECE_CLOSER: usize = 9;
const LETS_QUEEN: usize = 10;
const STOPS_QUEEN: usize = 11;
const LETS_7TH: usize = 12;
const STOPS_7TH: usize = 13;
const TAKES_FAR_PASSER: usize = 14;
const UNDOES_OWN: usize = 15;
const SAME_PIECE: usize = 16;
const GOES_NOWHERE: usize = 17;
const CHECK_EXITS: usize = 18;
const QUIET_EXITS: usize = 22;
const AREA: usize = 28;
const AREA_CHANGE: usize = 29;
const CHECK_LOSES: usize = 30;
const BESIDE_KING: usize = 31;
const CUTS_KING_OFF: usize = 33;
const STILL_HANGS: usize = 34;
const SAVES_HANGING: usize = 35;
const MOVES: usize = 36;
const TAKES: usize = 42;

/// What the other side has left besides pawns: nothing, up to 5 points, more.
const LEFT: [&str; 3] = ["none", "few", "more"];

/// One band's finishing weights: 44 facts for each of the three amounts of pieces left.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Finish(Vec<f64>);

impl Finish {
    /// The weights of the band called `name`, from the table that ships.
    pub(super) fn of(name: &str) -> Result<Finish, HabitError> {
        Finish::read(TABLE, name)
    }

    /// The column `name` of a table: a head line, then one row for each fact and amount left.
    fn read(table: &str, name: &str) -> Result<Finish, HabitError> {
        let mut lines = table.lines();
        let head = lines.next().ok_or(HabitError::Finish(0))?;
        let column = head
            .split('\t')
            .position(|c| c == name)
            .filter(|at| *at >= 2)
            .ok_or_else(|| HabitError::Unknown(name.to_owned()))?;
        let mut weights = Vec::with_capacity(LEFT.len() * FACTS.len());
        let wanted = LEFT
            .iter()
            .flat_map(|left| FACTS.iter().map(move |fact| (*left, *fact)));
        for (row, (left, fact)) in (2..).zip(wanted) {
            let cells: Vec<&str> = lines
                .next()
                .ok_or(HabitError::Finish(row))?
                .split('\t')
                .collect();
            let named = cells.first() == Some(&left) && cells.get(1) == Some(&fact);
            let weight = cells
                .get(column)
                .and_then(|c| c.parse::<f64>().ok())
                .filter(|w| named && w.is_finite())
                .ok_or(HabitError::Finish(row))?;
            weights.push(weight);
        }
        match lines.next() {
            None => Ok(Finish(weights)),
            Some(_) => Err(HabitError::Finish(weights.len() + 2)),
        }
    }

    /// What the facts add to the habit score of each of `moves` (every legal move with its score),
    /// in their order. `None` when the side to move is not far ahead. `own` is its last move.
    pub(super) fn added(
        &self,
        pos: &Chess,
        own: Option<Move>,
        moves: impl Iterator<Item = (Move, f64)>,
    ) -> Option<Vec<f64>> {
        let turn = Ahead::of(pos, own)?;
        Some(
            moves
                .map(|(m, habit)| self.of_move(&turn, m, habit))
                .collect(),
        )
    }

    fn of_move(&self, turn: &Ahead<'_>, m: Move, habit: f64) -> f64 {
        let row = turn.left * FACTS.len();
        turn.facts(m, habit)
            .into_iter()
            .map(|(fact, value)| value * self.0.get(row + fact).copied().unwrap_or(0.0))
            .sum()
    }
}

/// What is true of a far-ahead turn before any move.
struct Ahead<'a> {
    pos: &'a Chess,
    pre: Pre,
    own: Option<(Square, Square)>,
    /// The place in `LEFT`.
    left: usize,
    /// ln of the area their king can walk in.
    area: f64,
    /// Whether their pawn could queen, or go to its 7th rank, if they were to move.
    runs: (bool, bool),
    can_mate: bool,
    /// One queen or rook and no other piece.
    one_heavy: bool,
}

impl<'a> Ahead<'a> {
    fn of(pos: &'a Chess, own: Option<Move>) -> Option<Ahead<'a>> {
        let pre = Pre::of(pos);
        if pre.balance < AHEAD {
            return None;
        }
        let (b, mover) = (pos.board(), pos.turn());
        let mine = b.by_color(mover);
        Some(Ahead {
            pos,
            own: own.map(uci_squares),
            left: match pieces(b, !mover) {
                0 => 0,
                1..=5 => 1,
                _ => 2,
            },
            area: room(b, mover).1,
            runs: pawns_run(b, !mover),
            can_mate: can_mate(pos),
            one_heavy: ((b.queens() | b.rooks()) & mine).count() == 1
                && ((b.knights() | b.bishops()) & mine).is_empty(),
            pre,
        })
    }

    /// The facts of the move `m`, as (place in `FACTS`, value).
    fn facts(&self, m: Move, habit: f64) -> Vec<(usize, f64)> {
        let mover = self.pos.turn();
        let b = self.pos.board();
        let (from, to) = uci_squares(m);
        let mut after = self.pos.clone();
        after.play_unchecked(m);
        let next = after.board();
        let stand = if m.is_castle() { to } else { m.to() };
        let check = after.is_check();
        let over = after.legal_moves().is_empty();
        let mate = check && over;
        let (exits, area) = room(next, mover);
        let mut found = vec![
            (HABIT, habit),
            (AREA, area),
            (AREA_CHANGE, area - self.area),
        ];
        let mut put = |fact: usize, on: bool| {
            if on {
                found.push((fact, 1.0));
            }
        };

        // what it does to their king
        let by = match m.promotion().unwrap_or(m.role()) {
            Role::Queen => 0,
            Role::Rook => 1,
            _ => 2,
        };
        put(MATE + by, mate);
        put(STALEMATE, over && !check);
        put(CHECK_EXITS + exits.min(3), check && !over);
        put(
            CHECK_LOSES,
            check && !over && exchange(b, next, m, mover) < 0,
        );
        put(QUIET_EXITS + exits.min(5), !check && !over);
        put(MISSES_MATE, self.can_mate && !mate);
        let waits = !self.can_mate && !check && !over;
        put(
            THREATENS_MATE,
            waits
                && after
                    .clone()
                    .swap_turn()
                    .is_ok_and(|again| can_mate(&again)),
        );
        let heavy = matches!(m.role(), Role::Queen | Role::Rook);
        put(CUTS_KING_OFF, heavy && area - self.area < -0.28);
        let officer = !matches!(m.role(), Role::Pawn | Role::King);
        put(
            GOES_NOWHERE,
            officer && !check && !m.is_capture() && area >= self.area - 1e-6,
        );

        // their pawns
        let runs = pawns_run(next, !mover);
        put(LETS_QUEEN, runs.0 && !mate);
        put(STOPS_QUEEN, self.runs.0 && (!runs.0 || mate));
        put(LETS_7TH, runs.1 && !mate);
        put(STOPS_7TH, self.runs.1 && (!runs.1 || mate));
        let takes_pawn = m.capture() == Some(Role::Pawn);
        put(
            TAKES_FAR_PASSER,
            takes_pawn && rank_rel(m.to(), !mover) >= 4 && passed(b, m.to(), !mover),
        );
        put(TAKES, takes_pawn);
        put(TAKES + 1, m.is_capture() && !takes_pawn);

        // the mover's own pieces
        put(MOVES + ridx(m.role()), true);
        put(SAME_PIECE, self.own.is_some_and(|(_, at)| at == from));
        put(UNDOES_OWN, self.own == Some((to, from)));
        put(SAVES_HANGING, self.pre.own(from) > 0 && !m.is_castle());
        let hangs = (next.by_color(mover) & !next.kings())
            .into_iter()
            .any(|s| s != stand && self.pre.own(s) > 0 && threat(next, s, !mover) > 0);
        put(STILL_HANGS, hangs);
        if let Some(king) = self.pre.their_king {
            let beside = stand.distance(king) == 1;
            let covered =
                (next.attacks_to(stand, mover, next.occupied()) & next.by_color(mover)).any();
            put(BESIDE_KING, beside && covered);
            put(BESIDE_KING + 1, beside && !covered);
            let closer = f64::from(from.distance(king)) - f64::from(to.distance(king));
            if m.role() == Role::King {
                found.push((KING_CLOSER, closer));
                if self.one_heavy {
                    found.push((KING_CLOSER_ONE_HEAVY, closer));
                }
            } else {
                found.push((PIECE_CLOSER, closer / 7.0));
            }
        }
        found
    }
}

/// What the exchange on the move's square leaves the mover with, a promotion counted.
fn exchange(b: &Board, next: &Board, m: Move, mover: Color) -> i32 {
    let (from, _) = uci_squares(m);
    let gain = m.promotion().map_or(0, |r| val(r) - 1);
    let on_square = m.promotion().unwrap_or(m.role());
    match m.capture() {
        _ if m.is_castle() => 0,
        Some(taken) => see(b, m.to(), from, on_square, mover, val(taken) + gain),
        None => gain - threat(next, m.to(), !mover),
    }
}

/// The points of a side's pieces, pawns left out.
fn pieces(b: &Board, side: Color) -> i32 {
    let mine = b.by_color(side);
    [Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
        .into_iter()
        .map(|r| val(r) * i32::try_from((b.by_role(r) & mine).count()).unwrap_or(0))
        .sum()
}

/// The room `mover` leaves the other king: the squares it can step to, and ln of the area it can
/// walk in without being taken. Pieces see through the king, so it cannot hide behind itself.
fn room(b: &Board, mover: Color) -> (usize, f64) {
    let Some(king) = b.king_of(!mover) else {
        return (5, 0.0);
    };
    let occupied = b.occupied() ^ Bitboard::from(king);
    let held = b
        .by_color(mover)
        .into_iter()
        .filter_map(|s| Some(attacks::attacks(s, b.piece_at(s)?, occupied)))
        .fold(Bitboard::EMPTY, |all, more| all | more);
    let safe = !held & !b.by_color(!mover);
    let mut seen = Bitboard::from(king);
    let mut edge = seen;
    while edge.any() {
        let reach = edge
            .into_iter()
            .fold(Bitboard::EMPTY, |all, s| all | attacks::king_attacks(s));
        edge = reach & safe & !seen;
        seen |= edge;
    }
    let exits = (attacks::king_attacks(king) & safe).count();
    (exits, (seen.count() as f64).ln())
}

/// Whether a pawn of `side` can queen, and whether one can step to its 7th rank, without being
/// taken there, as if `side` were to move.
fn pawns_run(b: &Board, side: Color) -> (bool, bool) {
    let mut runs = (false, false);
    let theirs = b.by_color(!side);
    for pawn in b.pawns() & b.by_color(side) {
        let rank = rank_rel(pawn, side);
        if rank < 5 {
            continue;
        }
        let step = pawn
            .offset(side.fold_wb(8, -8))
            .filter(|to| b.piece_at(*to).is_none());
        let goals = (attacks::pawn_attacks(side, pawn) & theirs) | Bitboard::from_iter(step);
        let safe = goals.into_iter().any(|to| {
            let occupied = (b.occupied() ^ Bitboard::from(pawn)) | Bitboard::from(to);
            (b.attacks_to(to, !side, occupied) & theirs & occupied).is_empty()
        });
        if rank == 6 {
            runs.0 |= safe;
        } else {
            runs.1 |= safe;
        }
    }
    runs
}

/// Whether no pawn of the other side stands in front of `side`'s pawn on `at`, or beside its way.
fn passed(b: &Board, at: Square, side: Color) -> bool {
    !(b.pawns() & b.by_color(!side))
        .into_iter()
        .any(|p| p.file().distance(at.file()) <= 1 && rank_rel(p, side) > rank_rel(at, side))
}

/// Whether the side to move can mate at once.
fn can_mate(pos: &Chess) -> bool {
    pos.legal_moves().into_iter().any(|m| {
        let mut after = pos.clone();
        after.play_unchecked(m);
        after.is_check() && after.legal_moves().is_empty()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{find_move, position};
    use crate::model::Fen;
    use std::collections::{BTreeMap, BTreeSet};

    /// The facts of the move `uci` in `fen`, by name; `own` is the mover's own last move.
    fn facts(fen: &str, own: Option<&str>, uci: &str) -> BTreeMap<&'static str, f64> {
        let pos = position(&Fen(fen.into())).unwrap();
        let own = own.map(|u| {
            let (from, to) = (u[..2].parse().unwrap(), u[2..].parse().unwrap());
            Move::Normal {
                role: pos.board().role_at(to).unwrap(),
                from,
                capture: None,
                to,
                promotion: None,
            }
        });
        let turn = Ahead::of(&pos, own).unwrap();
        turn.facts(find_move(&pos, uci).unwrap(), -1.5)
            .into_iter()
            .map(|(fact, value)| (FACTS[fact], value))
            .collect()
    }

    /// The facts of a move that are simply true, without the numbers every move has.
    fn said(fen: &str, own: Option<&str>, uci: &str) -> BTreeSet<&'static str> {
        let numbers = [
            "habit",
            "area",
            "area_change",
            "king_closer",
            "king_closer_one_heavy",
        ];
        facts(fen, own, uci)
            .into_keys()
            .filter(|f| !numbers.contains(f) && *f != "piece_closer")
            .collect()
    }

    fn has(fen: &str, uci: &str, fact: &str) -> bool {
        said(fen, None, uci).contains(fact)
    }

    #[test]
    fn finish_it_speaks_from_five_points_ahead() {
        let speaks = |fen: &str| Ahead::of(&position(&Fen(fen.into())).unwrap(), None).is_some();
        assert!(speaks("4k3/8/8/8/8/8/8/R3K3 w - - 0 1"));
        assert!(!speaks("4k3/7p/8/8/8/8/8/R3K3 w - - 0 1"));
        // the side that is behind hears nothing
        assert!(!speaks("4k3/8/8/8/8/8/8/R3K3 b - - 0 1"));
        assert!(speaks("r3k3/8/8/8/8/8/8/4K3 b - - 0 1"));
    }

    #[test]
    fn finish_what_they_have_left_picks_the_row() {
        let left = |fen: &str| {
            Ahead::of(&position(&Fen(fen.into())).unwrap(), None)
                .unwrap()
                .left
        };
        assert_eq!(left("4k3/7p/8/8/8/8/8/RQ2K3 w - - 0 1"), 0);
        assert_eq!(left("4k2n/8/8/8/8/8/8/RQ2K3 w - - 0 1"), 1);
        assert_eq!(left("4k2r/8/8/8/8/8/8/RQ2K3 w - - 0 1"), 1);
        assert_eq!(left("4k1nn/8/8/8/8/8/8/RQ2K3 w - - 0 1"), 2);
    }

    #[test]
    fn finish_mate_stalemate_and_what_misses_or_threatens_mate() {
        // king f6 and queen a7 against a king on h8: Qh7 and Qg7 mate, Qf7 is stalemate
        let fen = "7k/Q7/5K2/8/8/8/8/8 w - - 0 1";
        assert!(has(fen, "a7g7", "mate_queen") && !has(fen, "a7g7", "misses_mate"));
        assert!(has(fen, "a7f7", "stalemate") && has(fen, "a7f7", "misses_mate"));
        assert!(has(fen, "a7a1", "misses_mate"));
        let rook = "7k/8/6K1/8/8/8/8/R7 w - - 0 1";
        assert!(has(rook, "a1a8", "mate_rook"));
        // one step before: Kg6 threatens Ra8 mate, Kg5 does not
        let wait = "7k/8/5K2/8/8/8/8/R7 w - - 0 1";
        assert!(has(wait, "f6g6", "threatens_mate") && !has(wait, "f6g5", "threatens_mate"));
    }

    #[test]
    fn finish_the_room_their_king_has() {
        // the rook on a7 holds the king on the eighth rank and takes a8 from it
        let b = position(&Fen("4k3/R7/8/8/8/8/8/R3K3 w - - 0 1".into())).unwrap();
        let (exits, area) = room(b.board(), Color::White);
        assert_eq!(exits, 2);
        assert!((area - 7_f64.ln()).abs() < 1e-9, "{area}");
        // a check along the rank: the king cannot step back along the line it stands on
        let line = position(&Fen("R3k3/8/8/8/8/8/8/4K3 b - - 0 1".into())).unwrap();
        assert_eq!(room(line.board(), Color::White).0, 3);
        let fen = "4k3/8/8/8/8/8/1R6/R3K3 w - - 0 1";
        assert!(has(fen, "a1a7", "cuts_king_off") && has(fen, "a1a7", "quiet_exits_2"));
        // from b7 the other rook cuts nothing off: the king walks to c8 and takes it
        assert!(!has(fen, "b2b7", "cuts_king_off") && has(fen, "b2b7", "quiet_exits_2"));
        assert!(has(fen, "a1a8", "check_exits_3") && !has(fen, "a1a8", "cuts_king_off"));
        assert!(has(fen, "b2b1", "goes_nowhere") && !has(fen, "a1a7", "goes_nowhere"));
    }

    #[test]
    fn finish_their_pawns_that_run() {
        // black's pawn on b2: the rook on the first rank guards b1 until it leaves
        let fen = "N5k1/8/8/8/8/8/1p2K3/7R w - - 0 1";
        let first = position(&Fen(fen.into())).unwrap();
        assert_eq!(pawns_run(first.board(), Color::Black), (false, false));
        assert!(has(fen, "h1h2", "lets_pawn_queen") && !has(fen, "h1g1", "lets_pawn_queen"));
        // away from it b1 is free: from the side or from behind, the rook stops the pawn
        let away = "N5k1/8/8/8/7R/8/1p2K3/8 w - - 0 1";
        assert!(has(away, "h4h5", "lets_pawn_queen") && !has(away, "h4h5", "stops_pawn_queen"));
        assert!(has(away, "h4h1", "stops_pawn_queen") && has(away, "h4b4", "stops_pawn_queen"));
        // the same one step before
        let six = "N5k1/8/8/8/7R/1p6/8/4K3 w - - 0 1";
        assert!(has(six, "e1e2", "lets_pawn_7th") && has(six, "h4h2", "stops_pawn_7th"));
        assert!(!has(six, "e1e2", "lets_pawn_queen"));
        // White's pawns, seen by Black: one that has not started says nothing
        let start = "n3k3/8/8/7r/8/8/1P6/6K1 b - - 0 1";
        assert!(!has(start, "e8e7", "lets_pawn_queen") && !has(start, "e8e7", "lets_pawn_7th"));
        let run = "4k2n/1P6/8/7r/8/8/8/6K1 b - - 0 1";
        assert!(has(run, "e8e7", "lets_pawn_queen") && has(run, "h5b5", "stops_pawn_queen"));
        // taking a far passed pawn; one that a pawn of the mover still stops is not passed
        let far = "N5k1/8/8/8/8/1p6/8/1R2K3 w - - 0 1";
        assert!(has(far, "b1b3", "takes_far_passer") && has(far, "b1b3", "takes_pawn"));
        let held = "N5k1/8/8/8/8/1p6/P7/1R2K3 w - - 0 1";
        assert!(has(held, "b1b3", "takes_pawn") && !has(held, "b1b3", "takes_far_passer"));
    }

    #[test]
    fn finish_the_movers_own_pieces() {
        let fen = "4k3/8/8/8/8/8/1R6/R3K3 w - - 0 1";
        assert!(said(fen, Some("b1b2"), "b2b1").is_superset(&["undoes_own", "same_piece"].into()));
        let on = said(fen, Some("b1b2"), "b2b3");
        assert!(on.contains("same_piece") && !on.contains("undoes_own"));
        assert!(!said(fen, Some("b1b2"), "a1a2").contains("same_piece"));
        // the knight on b7 hangs to the king on c8
        let hangs = "2k5/1N6/8/8/8/8/8/R3K3 w - - 0 1";
        assert!(has(hangs, "b7c5", "saves_hanging") && !has(hangs, "b7c5", "still_hangs"));
        assert!(has(hangs, "e1e2", "still_hangs"));
        // beside their king, with a friend behind it and without
        assert!(has(
            "4k3/8/4K3/8/8/8/3R4/8 w - - 0 1",
            "d2d7",
            "beside_king_covered"
        ));
        assert!(has(
            "4k3/8/8/4K3/8/8/3R4/8 w - - 0 1",
            "d2d7",
            "beside_king_bare"
        ));
        // a check that loses the rook, and one that does not
        assert!(has(
            "4k3/8/8/8/8/8/3R4/4K3 w - - 0 1",
            "d2d8",
            "check_loses"
        ));
        assert!(!has(
            "4k3/8/8/8/8/8/R7/4K3 w - - 0 1",
            "a2a8",
            "check_loses"
        ));
    }

    #[test]
    fn finish_steps_towards_their_king() {
        let fen = "7k/8/8/8/8/8/8/RK6 w - - 0 1";
        let step = facts(fen, None, "b1c2");
        assert_eq!(
            (step["king_closer"], step["king_closer_one_heavy"]),
            (1.0, 1.0)
        );
        assert_eq!(facts(fen, None, "a1a7")["piece_closer"], 0.0);
        let two = facts("7k/8/8/8/8/8/8/RK4R1 w - - 0 1", None, "b1c2");
        assert!(two.contains_key("king_closer") && !two.contains_key("king_closer_one_heavy"));
        assert_eq!(facts(fen, None, "b1c2")["habit"], -1.5);
    }

    #[test]
    fn finish_a_damaged_table_is_an_error_not_a_panic() {
        assert!(Finish::of("600-700").is_ok_and(|f| f.0.len() == 132));
        assert_eq!(Finish::of("fact"), Err(HabitError::Unknown("fact".into())));
        assert_eq!(Finish::read("", "600-700"), Err(HabitError::Finish(0)));
        let lines: Vec<&str> = TABLE.lines().collect();
        let read = |lines: Vec<&str>| Finish::read(&lines.join("\n"), "600-700");
        assert_eq!(read(lines[..100].to_vec()), Err(HabitError::Finish(101)));
        let more = [&lines[..], &["more\tone\t1"]].concat();
        assert_eq!(read(more), Err(HabitError::Finish(134)));
        let mut turned = lines.clone();
        turned.swap(5, 6);
        assert_eq!(read(turned), Err(HabitError::Finish(6)));
        let nan = lines[9].replace(lines[9].split('\t').nth(2).unwrap(), "NaN");
        let mut broken = lines.clone();
        broken[9] = &nan;
        assert_eq!(read(broken), Err(HabitError::Finish(10)));
    }
}
