//! Why a weak move is weak (Step 10bl), for the card's vague main lines. Rules on the board and on
//! the two stored engine lines, never an engine call. The first one that holds is the reason: what
//! their answer does, a capture that was not free (Step 10bq), material in the next moves, an answer
//! of yours that is gone, your king checked, material later, the centre taken by a move that does the rest as well (Step 10bo), a
//! counted difference that held up when measured, a better move that chases the king (Step 10br); else
//! none.

use crate::bait::{Cost, price};
use crate::explain::{Fact, facts, value};
use crate::material::{exchange, find_move, material};
use crate::move_says;
use shakmaty::san::SanPlus;
use shakmaty::{Bitboard, CastlingSide, Chess, Color, Move, Position, Role, Square, attacks};

/// "Soon": material that changes hands within this many half-moves of the saved line.
const SOON: usize = 6;
/// "Later": within this many.
const LATER: usize = 14;
/// Checks of theirs, within their next three moves, that make the king "chased".
const CHECKS: u32 = 2;
/// Checks in a row at the start of the better line that make it a chase (Step 10br).
const CHASE: u32 = 3;
/// How many steps from where it stood a king has been "driven out".
const DRIVEN: u32 = 2;

/// What [`because`] reads: the position, the played move, the engine's line after it and the
/// engine's line with its best move first.
#[derive(Debug, Clone, Copy)]
pub struct Lines<'a> {
    pub before: &'a Chess,
    pub played: &'a str,
    pub rest: &'a [String],
    pub best: &'a [String],
}

/// The reason. Moves are in SAN and are moves of the stored lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Because {
    /// Their answer mates, takes, forks or threatens, which it would not after the better move.
    Answer { reply: String, fact: Fact },
    /// The move took a piece that looked free, and the line shows what that costs (Step 10bq).
    /// `whole`: nothing takes back on that square. `plies`: half-moves of the line until it is lost.
    Bait {
        piece: Role,
        whole: bool,
        cost: Cost,
        plies: usize,
    },
    /// The line after the move ends with `points` less material, after `moves` of the mover's.
    Loses { points: i32, moves: u32 },
    /// The better move's line wins `points` after `moves` of the mover's; this move's line does not.
    Misses {
        best: String,
        points: i32,
        moves: u32,
    },
    /// Both lines win `points`: the better move's after `moves` of the mover's, this one's only later
    /// (Step 10bq).
    Sooner {
        best: String,
        points: i32,
        moves: u32,
    },
    /// The same answer comes after both moves, and what answered it is no longer possible.
    Gone { reply: String, answer: String },
    /// They check the king this often within their next three moves.
    Checked { times: u32 },
    /// Both moves do `both`; the better one takes space in the centre as well (Step 10bo).
    CentreToo { best: String, both: Vec<String> },
    /// A counted difference between the two positions.
    Counted(Counted),
    /// The better move starts a row of checks that this move's line does not have (Step 10br). `to`:
    /// where the king stands after them, when that is away from where it stood.
    Chases {
        best: String,
        checks: u32,
        to: Option<Square>,
    },
    /// Nothing the board shows stands out.
    Nothing,
}

/// A counted difference, named by what is on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Counted {
    /// A pawn of theirs can step to `step` and attack this piece; not after the better move.
    PawnChases {
        best: String,
        piece: Role,
        square: Square,
        step: Square,
    },
    /// The better move leaves the mover more pawns up the board in the four middle files.
    LessSpace { best: String },
    /// The mover's pieces and pawns hold the four middle squares less: `than` after the better
    /// move, `now` after this one (so in every count below).
    LessCentre { best: String, than: u32, now: u32 },
    /// The mover's pieces have fewer squares to go to.
    LessRoom { best: String, than: u32, now: u32 },
    /// The better move attacks a loose piece of theirs that this move leaves alone.
    LeavesLoose {
        best: String,
        piece: Role,
        square: Square,
    },
    /// Their pawns have more of the middle than after the better move.
    TheirSpace { best: String },
    /// A few moves later the king is not castled; `can_still`: it may still castle.
    NotCastled { best: String, can_still: bool },
    /// A few moves later more knights and bishops are still on the back rank.
    MoreAtHome { best: String, than: u32, now: u32 },
    /// A few moves later the pieces have less room.
    LessRoomLater { best: String, than: u32, now: u32 },
    /// A few moves later their pawns have more of the middle.
    TheirSpaceLater { best: String },
}

fn play(pos: &Chess, mv: &Move) -> Option<Chess> {
    pos.clone().play(*mv).ok()
}

fn san(pos: &Chess, mv: &Move) -> String {
    SanPlus::from_move(pos.clone(), *mv).to_string()
}

fn balance(pos: &Chess, me: Color) -> i32 {
    material(pos, me) - material(pos, !me)
}

/// The material balance's change at every quiet point of the line (no capture follows) within
/// `plies` half-moves, each with the half-moves played by then.
fn quiet_points(start: &Chess, line: &[&str], plies: usize) -> Vec<(i32, usize)> {
    let me = start.turn();
    let now = balance(start, me);
    let mut pos = start.clone();
    let mut found = Vec::new();
    for (k, uci) in line.iter().take(plies).enumerate() {
        let Some(next) = find_move(&pos, uci).and_then(|m| play(&pos, &m)) else {
            break;
        };
        pos = next;
        // only a point the line goes past can be called quiet
        let Some(after) = line.get(k + 1) else { break };
        if !find_move(&pos, after).is_some_and(|m| m.is_capture()) {
            found.push((balance(&pos, me) - now, k + 1));
        }
    }
    found
}

/// How much the material balance has changed at the last quiet point within `plies` half-moves,
/// and the half-moves until it first stood at that for good.
pub(crate) fn line_net(start: &Chess, line: &[&str], plies: usize) -> (i32, usize) {
    let mut found = (0, 0);
    for (net, at) in quiet_points(start, line, plies) {
        if net != found.0 {
            found = (net, at);
        }
    }
    found
}

/// The line gives back what it cost: at its last quiet point the side that starts it has as much
/// material as before, or more. A line with no quiet point shows nothing (Step 10bq).
pub(crate) fn comes_back(start: &Chess, line: &[&str]) -> bool {
    quiet_points(start, line, line.len())
        .last()
        .is_some_and(|(net, _)| *net >= 0)
}

fn moves_of(plies: usize) -> u32 {
    u32::try_from(plies.div_ceil(2)).unwrap_or(u32::MAX)
}

/// Whether the side to move can take the piece on `square` without losing by the exchange.
fn can_be_traded(pos: &Chess, square: Square) -> bool {
    pos.legal_moves()
        .iter()
        .any(|m| m.is_capture() && m.to() == square && exchange(pos, m) >= 0)
}

/// What the answer does here that it would not do after the better move.
fn answer(lines: &Lines<'_>, after: &Chess, best: Option<&Chess>) -> Option<Because> {
    let reply = find_move(after, lines.rest.first()?)?;
    let same = best
        .and_then(|b| find_move(b, lines.rest.first()?).map(|m| facts(b, &m, false)))
        .unwrap_or_default();
    let then = play(after, &reply);
    let traded = then
        .as_ref()
        .is_some_and(|then| can_be_traded(then, reply.to()));
    // taking back on the same square wins only what is more than the move itself took
    let me = lines.before.turn();
    let gave = find_move(lines.before, lines.played)
        .filter(|m| m.to() == reply.to())
        .map_or(0, |_| material(lines.before, !me) - material(after, !me));
    // a piece the saved line takes straight back is a trade, unless the two still cost something
    let given_back = then.as_ref().and_then(|then| {
        let back = find_move(then, lines.rest.get(1)?)
            .filter(|m| m.is_capture() && m.to() == reply.to())?;
        play(then, &back)
    });
    let trade = given_back.is_some_and(|p| balance(&p, me) >= balance(lines.before, me));
    let fact = facts(after, &reply, false)
        .into_iter()
        .filter(|f| !same.contains(f))
        // a fork whose piece can simply be traded off wins nothing
        .filter(|f| !(traded && matches!(f, Fact::Fork { .. })))
        .filter(|f| !(trade && matches!(f, Fact::Takes { .. })))
        .find(|f| match f {
            Fact::Mates | Fact::Fork { .. } | Fact::Threatens { .. } => true,
            Fact::Takes { net, .. } => *net - gave >= 1,
            _ => false,
        })?;
    Some(Because::Answer {
        reply: san(after, &reply),
        fact,
    })
}

/// Material lost by the line of this move, or won by the better move's line and not by this one,
/// within `plies`. A loss is said only when it is still there where the saved line ends:
/// material that comes back later was not lost, and material won later was not missed.
fn material_change(
    lines: &Lines<'_>,
    played: &[&str],
    best: &[&str],
    best_san: Option<&str>,
    plies: usize,
) -> Option<Because> {
    let (net, at) = line_net(lines.before, played, plies);
    let (better, won_at) = line_net(lines.before, best, plies);
    if net <= -1 && better >= 0 && line_net(lines.before, played, played.len()).0 <= -1 {
        return Some(Because::Loses {
            points: -net,
            moves: moves_of(at),
        });
    }
    // a pawn up for a moment in the middle of an exchange is not a pawn won (Step 10bq)
    let reached = || line_net(lines.before, played, played.len()).0 >= better;
    if better >= 1 && better > net && line_net(lines.before, best, best.len()).0 >= 1 && !reached()
    {
        return Some(Because::Misses {
            best: best_san?.to_owned(),
            points: better,
            moves: moves_of(won_at),
        });
    }
    None
}

/// Both lines win the same material and the better move's wins it first: not a miss, and still the
/// difference (Step 10bq).
fn sooner(
    lines: &Lines<'_>,
    played: &[&str],
    best: &[&str],
    best_san: Option<&str>,
) -> Option<Because> {
    let (points, won_at) = line_net(lines.before, best, SOON);
    let end = |line: &[&str]| line_net(lines.before, line, line.len()).0;
    if points < 1 || end(best) < points || end(played) < points {
        return None;
    }
    // the first time this move's line has as much
    let (_, too) = quiet_points(lines.before, played, played.len())
        .into_iter()
        .find(|(net, _)| *net >= points)?;
    if moves_of(too) <= moves_of(won_at) {
        return None;
    }
    Some(Because::Sooner {
        best: best_san?.to_owned(),
        points,
        moves: moves_of(won_at),
    })
}

/// The move took something that looked free, and its line loses more than that while the better
/// move's does not.
fn bait(lines: &Lines<'_>, mv: &Move, played: &[&str], best: &[&str]) -> Option<Because> {
    let gain = exchange(lines.before, mv);
    let piece = mv.capture().filter(|_| gain >= 1)?;
    let (cost, plies) = price(lines.before, played)?;
    if matches!(cost, Cost::Pieces { .. })
        && line_net(lines.before, best, best.len()).0
            <= line_net(lines.before, played, played.len()).0
    {
        return None;
    }
    Some(Because::Bait {
        piece,
        whole: gain >= value(piece),
        cost,
        plies,
    })
}

/// The same answer follows both moves, and after this one the reply to it is no longer possible.
fn gone(lines: &Lines<'_>, after: &Chess, best: &Chess) -> Option<Because> {
    let [first, second, third, ..] = lines.best else {
        return None;
    };
    let reply = lines.rest.first()?;
    if reply != second {
        return None;
    }
    let theirs = find_move(after, reply)?;
    let here = play(after, &theirs)?;
    let there = play(best, &find_move(best, reply)?)?;
    let mine = find_move(&there, third)?;
    // the better move's own piece stands elsewhere here, so of course it cannot do the same
    if find_move(&here, third).is_some() || third.get(..2) == first.get(2..4) {
        return None;
    }
    // the same move in words may still be there, from another square: then nothing is gone
    let answer = san(&there, &mine);
    if here.legal_moves().iter().any(|m| san(&here, m) == answer) {
        return None;
    }
    Some(Because::Gone {
        reply: san(after, &theirs),
        answer,
    })
}

/// Their checks within their next three moves of the saved line.
fn checked(lines: &Lines<'_>, after: &Chess) -> Option<Because> {
    let mut pos = after.clone();
    let mut times = 0;
    for (i, uci) in lines.rest.iter().take(5).enumerate() {
        let Some(next) = find_move(&pos, uci).and_then(|m| play(&pos, &m)) else {
            break;
        };
        pos = next;
        if i % 2 == 0 && pos.is_check() {
            times += 1;
        }
    }
    (times >= CHECKS).then_some(Because::Checked { times })
}

/// The checks that `line` starts with, one after another by its first side, up to [`CHASE`], and where
/// the other king stands when they are over.
fn checks_in_a_row(start: &Chess, line: &[&str]) -> (u32, Option<Square>) {
    let me = start.turn();
    let mut pos = start.clone();
    let mut checks = 0;
    for (i, uci) in line.iter().take(2 * CHASE as usize).enumerate() {
        let Some(next) = find_move(&pos, uci).and_then(|m| play(&pos, &m)) else {
            break;
        };
        pos = next;
        if i % 2 == 0 {
            if !pos.is_check() {
                break;
            }
            checks += 1;
        }
    }
    (checks, pos.board().king_of(!me))
}

/// The better move gives check after check and this one does not.
fn chases(before: &Chess, played: &[&str], best: &[&str], best_san: &str) -> Option<Because> {
    let (checks, stands) = checks_in_a_row(before, best);
    if checks < CHASE || checks_in_a_row(before, played).0 >= checks {
        return None;
    }
    let stood = before.board().king_of(!before.turn())?;
    Some(Because::Chases {
        best: best_san.to_owned(),
        checks,
        to: stands.filter(|s| stood.distance(*s) >= DRIVEN),
    })
}

/// Both moves do the same thing or two, and the better one takes space in the centre as well.
fn centre_too(before: &Chess, played: &Move, best: &Move, best_san: &str) -> Option<Because> {
    let (this, better) = (
        move_says::parts(before, played),
        move_says::parts(before, best),
    );
    let centre = better.iter().any(|p| p.centre) && !this.iter().any(|p| p.centre);
    let both: Vec<String> = better
        .iter()
        .filter(|p| p.tells && this.contains(p))
        .map(|p| p.text.clone())
        .collect();
    (centre && !both.is_empty()).then(|| Because::CentreToo {
        best: best_san.to_owned(),
        both,
    })
}

/// The first reason that holds, in the order of the entry.
pub fn because(lines: &Lines<'_>) -> Because {
    let Some(played_move) = find_move(lines.before, lines.played) else {
        return Because::Nothing;
    };
    let Some(after) = play(lines.before, &played_move) else {
        return Because::Nothing;
    };
    let best_move = lines.best.first().and_then(|u| find_move(lines.before, u));
    let best = best_move.as_ref().and_then(|m| play(lines.before, m));
    let best_san = best_move.as_ref().map(|m| san(lines.before, m));
    let played: Vec<&str> = std::iter::once(lines.played)
        .chain(lines.rest.iter().map(String::as_str))
        .collect();
    let better: Vec<&str> = lines.best.iter().map(String::as_str).collect();
    let change = |plies| material_change(lines, &played, &better, best_san.as_deref(), plies);
    answer(lines, &after, best.as_ref())
        .or_else(|| bait(lines, &played_move, &played, &better))
        .or_else(|| change(SOON))
        .or_else(|| gone(lines, &after, best.as_ref()?))
        .or_else(|| checked(lines, &after))
        .or_else(|| change(LATER))
        .or_else(|| {
            let (best_move, best_san) = (best_move.as_ref()?, best_san.as_deref()?);
            centre_too(lines.before, &played_move, best_move, best_san)
        })
        .or_else(|| counted(lines, &played, &better, best_san.as_deref()?).map(Because::Counted))
        .or_else(|| sooner(lines, &played, &better, best_san.as_deref()))
        .or_else(|| chases(lines.before, &played, &better, best_san.as_deref()?))
        .unwrap_or(Because::Nothing)
}

// ---------------------------------------------------------------------------------------------
// counted differences: what the better move's position has more of than this one's
// ---------------------------------------------------------------------------------------------

/// What is counted for one side.
struct Count {
    /// Pieces a pawn of theirs can attack with one safe step, each with the square stepped to.
    chased: Vec<(Square, Square)>,
    /// Pawns up the board on the c to f files.
    space: u32,
    /// Attackers of the four middle squares, and the pawns on them.
    centre: u32,
    /// Squares the pieces can go to.
    room: u32,
    /// Pieces that are attacked and undefended, or attacked by something cheaper.
    loose: Vec<Square>,
    /// 2 castled-looking, 1 may still castle, 0 neither.
    castled: u32,
    /// Knights and bishops off the back rank.
    out: u32,
    /// Knights and bishops still on it: a trade lowers `out` without leaving anything at home.
    home: u32,
    /// Knights, bishops, rooks and queens: fewer of them have less room for no fault of the move.
    pieces: u32,
}

/// The rank of a square as that side sees it, 0 its own back rank.
fn rank_of(square: Square, side: Color) -> u32 {
    let rank = u32::from(square.rank());
    if side == Color::White { rank } else { 7 - rank }
}

fn worth(role: Role) -> u32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 99,
    }
}

fn count(pos: &Chess, side: Color) -> Count {
    let board = pos.board();
    let occupied = board.occupied();
    let own = board.by_color(side);
    let other = !side;
    let pawns = board.pawns() & own;
    let their_pawns = board.pawns() & board.by_color(other);
    let mut covered = Bitboard::EMPTY;
    for pawn in their_pawns {
        covered |= attacks::pawn_attacks(other, pawn);
    }
    let pieces = own & (board.knights() | board.bishops() | board.rooks() | board.queens());
    let mut found = Count {
        chased: Vec::new(),
        space: 0,
        centre: 0,
        room: 0,
        loose: Vec::new(),
        castled: 0,
        out: 0,
        home: 0,
        pieces: 0,
    };
    for square in [Square::D4, Square::E4, Square::D5, Square::E5] {
        found.centre +=
            u32::try_from(board.attacks_to(square, side, occupied).count()).unwrap_or(0);
        found.centre += u32::from(pawns.contains(square));
    }
    for square in pieces {
        let Some(role) = board.role_at(square) else {
            continue;
        };
        found.room +=
            u32::try_from((board.attacks_from(square) & !own & !covered).count()).unwrap_or(0);
        found.pieces += 1;
        if matches!(role, Role::Knight | Role::Bishop) {
            if rank_of(square, side) == 0 {
                found.home += 1;
            } else {
                found.out += 1;
            }
        }
        let attackers = board.attacks_to(square, other, occupied);
        let cheaper = attackers
            .into_iter()
            .any(|a| board.role_at(a).is_some_and(|r| worth(r) < worth(role)));
        if attackers.any() && (board.attacks_to(square, side, occupied).is_empty() || cheaper) {
            found.loose.push(square);
        }
    }
    if let Some(king) = board.king_of(side) {
        let file = king.file().char();
        let rights = pos.castles().has(side, CastlingSide::KingSide)
            || pos.castles().has(side, CastlingSide::QueenSide);
        found.castled = if rank_of(king, side) == 0 && !matches!(file, 'd' | 'e' | 'f') {
            2
        } else {
            u32::from(rights)
        };
    }
    for pawn in pawns {
        if matches!(pawn.file().char(), 'c'..='f') && rank_of(pawn, side) >= 3 {
            found.space += 1;
        }
    }
    let up: i32 = if other == Color::White { 8 } else { -8 };
    for pawn in their_pawns {
        let mut at = pawn;
        let steps = if rank_of(pawn, other) == 1 { 2 } else { 1 };
        for _ in 0..steps {
            let Some(next) = at.offset(up) else { break };
            if occupied.contains(next) {
                break;
            }
            at = next;
            let held = board.attacks_to(at, side, occupied);
            let safe = !held.into_iter().any(|h| pawns.contains(h))
                && (held.is_empty() || board.attacks_to(at, other, occupied).any());
            if safe {
                for piece in attacks::pawn_attacks(other, at) & pieces {
                    if !found.chased.iter().any(|(p, _)| *p == piece) {
                        found.chased.push((piece, at));
                    }
                }
            }
        }
    }
    // the board's own order, so the first one named does not hang on which pawn steps
    found.chased.sort_by_key(|(piece, _)| *piece);
    found
}

/// The position after `plies` half-moves of the line, when the line is that long.
fn run(start: &Chess, line: &[&str], plies: usize) -> Option<Chess> {
    let mut pos = start.clone();
    for uci in line.get(..plies)? {
        pos = play(&pos, &find_move(&pos, uci)?)?;
    }
    Some(pos)
}

/// The squares a move in UCI notation goes from and to.
fn squares(uci: &str) -> Option<(Square, Square)> {
    Some((uci.get(..2)?.parse().ok()?, uci.get(2..4)?.parse().ok()?))
}

/// The measured weight of each difference and the spread it was measured with (fitted over 283
/// real games: how often the difference points at the better move).
fn weighed(diff: f64, weight: f64, spread: f64) -> f64 {
    diff * weight / spread
}

/// A counted difference is said only when all of them together point this clearly at the better
/// move, and the strongest one alone at least this much.
const SUM: f64 = 0.5;
const ONE: f64 = 0.1;

fn counted(lines: &Lines<'_>, played: &[&str], better: &[&str], best: &str) -> Option<Counted> {
    let me = lines.before.turn();
    let mut found: Vec<(f64, Option<Counted>)> = Vec::new();
    let named = || best.to_owned();
    let board_role = |pos: &Chess, square: Square| pos.board().role_at(square);
    if let (Some(a), Some(b)) = (run(lines.before, better, 1), run(lines.before, played, 1)) {
        let (mine_a, mine_b) = (count(&a, me), count(&b, me));
        let (their_a, their_b) = (count(&a, !me), count(&b, !me));
        let n = |x: u32, y: u32| f64::from(x) - f64::from(y);
        let size = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        // where the piece that stands on `at` after this move stands after the better one
        let same_piece = |at: Square| {
            let (this, best) = (squares(lines.played), squares(better.first()?));
            let from = match this {
                Some((from, to)) if to == at => from,
                _ => at,
            };
            Some(match best {
                Some((start, to)) if start == from => to,
                _ => from,
            })
        };
        // fewer of my pieces chased after the better move
        found.push((
            weighed(
                n(size(mine_b.chased.len()), size(mine_a.chased.len())),
                0.386_825,
                0.535_398,
            ),
            // the same piece must be safe from such a step after the better move
            mine_b
                .chased
                .iter()
                .find(|(s, _)| {
                    same_piece(*s).is_some_and(|there| {
                        !mine_a.chased.iter().any(|(p, _)| p == s || *p == there)
                    })
                })
                .and_then(|(s, step)| {
                    Some(Counted::PawnChases {
                        best: named(),
                        piece: board_role(&b, *s)?,
                        square: *s,
                        step: *step,
                    })
                }),
        ));
        found.push((
            weighed(n(mine_a.space, mine_b.space), 0.383_824, 0.419_369),
            Some(Counted::LessSpace { best: named() }),
        ));
        found.push((
            weighed(n(mine_a.centre, mine_b.centre), 0.057_395, 1.461_697),
            Some(Counted::LessCentre {
                best: named(),
                than: mine_a.centre,
                now: mine_b.centre,
            }),
        ));
        found.push((
            weighed(n(mine_a.room, mine_b.room), 0.395_514, 3.927_315),
            Some(Counted::LessRoom {
                best: named(),
                than: mine_a.room,
                now: mine_b.room,
            }),
        ));
        found.push((
            weighed(
                n(size(their_a.loose.len()), size(their_b.loose.len())),
                0.413_193,
                0.619_165,
            ),
            // only a piece that this move does not attack at all is "left alone"
            their_a
                .loose
                .iter()
                .find(|s| {
                    b.board()
                        .attacks_to(**s, me, b.board().occupied())
                        .is_empty()
                        && b.board().piece_at(**s) == a.board().piece_at(**s)
                })
                .and_then(|s| {
                    Some(Counted::LeavesLoose {
                        best: named(),
                        piece: board_role(&b, *s)?,
                        square: *s,
                    })
                }),
        ));
        found.push((
            weighed(n(their_b.space, their_a.space), 0.116_223, 0.286_902),
            Some(Counted::TheirSpace { best: named() }),
        ));
    }
    if let (Some(a), Some(b)) = (run(lines.before, better, 5), run(lines.before, played, 5)) {
        let (mine_a, mine_b) = (count(&a, me), count(&b, me));
        let n = |x: u32, y: u32| f64::from(x) - f64::from(y);
        found.push((
            // the measure counted castled 1 and may still castle one half
            weighed(
                n(mine_a.castled, mine_b.castled) / 2.0,
                0.455_587,
                0.269_182,
            ),
            (mine_a.castled == 2 || (mine_a.castled == 1 && mine_b.castled == 0)).then(|| {
                Counted::NotCastled {
                    best: named(),
                    can_still: mine_b.castled == 1,
                }
            }),
        ));
        found.push((
            weighed(n(mine_a.out, mine_b.out), 0.318_140, 0.899_692),
            (mine_b.home > mine_a.home).then(|| Counted::MoreAtHome {
                best: named(),
                than: mine_a.home,
                now: mine_b.home,
            }),
        ));
        found.push((
            weighed(n(mine_a.room, mine_b.room), 0.346_313, 5.936_927),
            (mine_a.pieces == mine_b.pieces).then(|| Counted::LessRoomLater {
                best: named(),
                than: mine_a.room,
                now: mine_b.room,
            }),
        ));
        let (their_a, their_b) = (count(&a, !me), count(&b, !me));
        found.push((
            weighed(n(their_b.space, their_a.space), 0.426_345, 0.597_215),
            Some(Counted::TheirSpaceLater { best: named() }),
        ));
    }
    if found.iter().map(|(c, _)| c).sum::<f64>() <= SUM {
        return None;
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found
        .into_iter()
        .take_while(|(c, _)| *c > ONE)
        .find_map(|(_, what)| what)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Fen;

    fn reason(fen: &str, played: &str, rest: &str, best: &str) -> Because {
        let before = crate::material::position(&Fen(fen.to_owned())).expect("a position");
        let list = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        because(&Lines {
            before: &before,
            played,
            rest: &list(rest),
            best: &list(best),
        })
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn s10bl_5_their_answer_forks() {
        let found = reason("6k1/8/8/8/3n4/8/8/R2Q2K1 w - - 0 1", "d1e1", "d4c2", "d1c1");
        let Because::Answer { reply, fact } = found else {
            panic!("{found:?}");
        };
        assert_eq!(reply, "Nc2");
        assert!(matches!(fact, Fact::Fork { .. }), "{fact:?}");
    }

    #[test]
    fn s10bl_5_material_within_three_moves() {
        let found = reason(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1c2 b6f2 c2d3",
            "h2h3 a7b6 e1e2",
        );
        assert_eq!(
            found,
            Because::Loses {
                points: 1,
                moves: 2
            }
        );
    }

    #[test]
    fn s10bl_5_material_the_better_move_wins() {
        let found = reason(
            "4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1",
            "e1e2",
            "e8e7 e2e3",
            "d1d5 e8e7 e1e2",
        );
        assert_eq!(
            found,
            Because::Misses {
                best: "Rxd5".into(),
                points: 3,
                moves: 1
            }
        );
    }

    /// Both lines win the pawn on a5, one of them after the king has walked: that is the difference,
    /// and no miss.
    #[test]
    fn s10bq_4_material_that_both_moves_win_is_won_sooner_by_the_better_one() {
        let fen = "4k3/8/8/p7/8/8/8/R6K w - - 0 1";
        let best = "a1a5 e8d7 h1g1 d7e7 a5a1 e7d7 g1g2 d7e7 g2g1 e7d7 g1h1";
        let late = "e8d7 g2g1 d7e7 g1h1 e7d7 h1g1 d7e7 a1a5 e7d7 a5a1 d7e7";
        assert_eq!(
            reason(fen, "h1g2", late, best),
            Because::Sooner {
                best: "Rxa5".into(),
                points: 1,
                moves: 1
            }
        );
    }

    /// The move b3 instead of Nxe5, with the engine's own lines (Stockfish, depth 16): both win a pawn,
    /// one of them two moves later.
    #[test]
    fn s10bq_4_a_pawn_won_at_once_is_not_the_same_as_one_won_two_moves_later() {
        let fen = "rnbqkbnr/pppp2pp/5p2/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3";
        let best = "f3e5 d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2 b8c6 e1g1 c8d7 b1c3 e4f5 e2d3 f5h5 \
                    c3b5 e8c8 c1f4 a7a6 b5c7 d7g4 c7a8 f8c5 h2h3 g4h3 g2h3 h5h3";
        let rest = "c7c6 d2d4 d7d5 e4d5 e5e4 f3h4 g8e7 d5c6 b8c6 c1b2 d8a5 b1d2 e7d5 d1h5 g7g6 h4g6 \
                    h7g6 h5h8 c8g4 c2c3";
        let won = Because::Sooner {
            best: "Nxe5".into(),
            points: 1,
            moves: 1,
        };
        assert_eq!(reason(fen, "b2b3", rest, best), won);
        // a line that wins it as soon is no later one
        let as_soon = reason(fen, "f3e5", &best["f3e5 ".len()..], best);
        assert!(!matches!(as_soon, Because::Sooner { .. }), "{as_soon:?}");
    }

    #[test]
    fn s10bq_4_a_pawn_up_for_a_moment_is_not_a_pawn_won() {
        // the played line takes the pawn on d5 too, but gives one back: Rxd5 at once keeps it
        let found = reason(
            "4k3/b7/8/3p4/8/8/5P2/3R3K w - - 0 1",
            "h1g2",
            "e8e7 d1d5 e7e6 d5d1 a7c5 d1c1 c5f2 g2h3 f2h4 c1c2",
            "d1d5 e8d7 h1g2 d7e6 d5d1 a7c5 d1c1",
        );
        assert_eq!(
            found,
            Because::Misses {
                best: "Rxd5".into(),
                points: 1,
                moves: 1
            }
        );
    }

    #[test]
    fn s10bq_4_a_pawn_that_is_won_back_is_not_said_to_be_won() {
        // 1. e4 e5 2. Nf3 f6 3. b3 (Stockfish, depth 16): 3. Nxe5 is better, but not for the pawn,
        // which Qxe4 takes back three moves later
        let found = reason(
            "rnbqkbnr/pppp2pp/5p2/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3",
            "b2b3",
            "c7c6 d2d4 d7d5 f1d3 d5e4 d3e4 f6f5 f3e5 f5e4 d1h5 g7g6 e5g6",
            "f3e5 d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2 b8c6 b1c3 f8b4 e1g1",
        );
        assert!(!matches!(found, Because::Misses { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_5_an_answer_that_is_gone() {
        let found = reason(START, "d2d3", "e7e5 g1f3", "e2e4 e7e5 f1b5");
        assert_eq!(
            found,
            Because::Gone {
                reply: "e5".into(),
                answer: "Bb5".into()
            }
        );
    }

    #[test]
    fn s10bl_5_the_king_checked_twice() {
        let found = reason(
            "4k3/8/8/8/8/8/q7/4K2R w - - 0 1",
            "h1h2",
            "a2e6 e1f1 e6a6 f1g1",
            "e1d1",
        );
        assert_eq!(found, Because::Checked { times: 2 });
    }

    #[test]
    fn s10bl_5_material_later() {
        let found = reason(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1c2 b6a7 c2d3 a7b6 d3c2 b6f2 c2d3",
            "h2h3 a7b6 e1e2",
        );
        assert_eq!(
            found,
            Because::Loses {
                points: 1,
                moves: 4
            }
        );
    }

    #[test]
    fn s10bl_5_material_that_comes_back_is_not_lost() {
        // the pawn is taken and then taken back: no loss to speak of
        let found = reason(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1e2 b6f2 h2h3 e8e7 e2f2 e7e6 f2e2",
            "h2h3 a7b6 e1e2",
        );
        assert!(!matches!(found, Because::Loses { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_5_a_fork_that_is_only_a_trade_is_no_reason() {
        // Nc2+ forks king and rook, but the knight on a3 takes it and the bishop takes back: even
        let found = reason(
            "6k1/8/8/5b2/3n4/N7/7P/R3K3 w - - 0 1",
            "h2h3",
            "d4c2",
            "e1d2",
        );
        assert!(!matches!(found, Because::Answer { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_5_a_loss_is_dated_from_when_it_happens_not_from_the_end_of_the_line() {
        let found = reason(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1c2 b6f2 c2d3 e8e7 d3e4 e7e6 e4d3",
            "h2h3 a7b6 e1e2",
        );
        assert_eq!(
            found,
            Because::Loses {
                points: 1,
                moves: 2
            }
        );
    }

    #[test]
    fn s10bl_5_a_pawn_can_chase_the_piece() {
        let found = reason("4k3/4p3/8/8/8/2N5/8/4K3 w - - 0 1", "c3d5", "e8d7", "c3e4");
        assert_eq!(
            found,
            Because::Counted(Counted::PawnChases {
                best: "Ne4".into(),
                piece: Role::Knight,
                square: Square::D5,
                step: Square::E6
            })
        );
    }

    // Step 10bo: "After Ne4 it can't" must be true of the same piece wherever the better move puts it
    #[test]
    fn s10bo_2_a_piece_that_can_be_chased_after_both_moves_is_no_reason() {
        let found = reason("4k3/4p2p/8/8/8/2N5/8/4K3 w - - 0 1", "c3d5", "e8d7", "c3g4");
        assert!(
            !matches!(found, Because::Counted(Counted::PawnChases { .. })),
            "{found:?}"
        );
    }

    #[test]
    fn s10bo_2_both_open_the_way_and_only_one_takes_the_centre() {
        let d7 = "rnbqkbnr/pppp1ppp/8/4p3/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1";
        let found = reason(d7, "d7d6", "g1f3", "d7d5 g1f3");
        assert_eq!(
            found,
            Because::CentreToo {
                best: "d5".into(),
                both: vec!["opens the way for the bishop".into()]
            }
        );
        // the other way round the played move has it all: no such reason
        let back = reason(d7, "d7d5", "g1f3", "d7d6 g1f3");
        assert!(!matches!(back, Because::CentreToo { .. }), "{back:?}");
    }

    #[test]
    fn s10bl_16_a_recapture_is_not_blamed_as_a_loss() {
        // the pawn takes a knight and is taken back: the answer wins nothing
        let found = reason(
            "6k1/8/2p5/3n4/4P3/8/8/6K1 w - - 0 1",
            "e4d5",
            "c6d5",
            "g1f1",
        );
        assert!(!matches!(found, Because::Answer { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_16_a_piece_the_line_takes_straight_back_is_no_reason() {
        // Nxc3 dxc3 is knight for knight; the board alone would still count a pawn for Black
        let found = reason(
            "6k1/6b1/8/3n4/8/2N5/3P4/6K1 w - - 0 1",
            "g1f1",
            "d5c3 d2c3 g8f8",
            "c3e4",
        );
        assert!(!matches!(found, Because::Answer { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_16_material_the_move_wins_later_is_not_missed() {
        // Rxd5 is still played, three moves later
        let found = reason(
            "4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1",
            "e1e2",
            "e8e7 e2f2 e7f7 f2e2 f7e7 d1d5 e7f7 e2e3",
            "d1d5 e8e7 e1e2",
        );
        assert!(!matches!(found, Because::Misses { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_16_material_that_comes_back_after_seven_moves_is_not_lost() {
        let found = reason(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1c2 b6f2 c2d3 e8e7 d3c2 e7e6 c2d3 e6e7 d3c2 e7e8 c2d3 e8e7 d3e2 e7e6 e2f2 e6e7",
            "h2h3 a7b6 e1e2",
        );
        assert!(!matches!(found, Because::Loses { .. }), "{found:?}");
    }

    #[test]
    fn s10bl_6_nothing_stands_out() {
        let found = reason("4k3/8/8/8/8/8/8/4K3 w - - 0 1", "e1d1", "e8d8", "e1e2");
        assert_eq!(found, Because::Nothing);
    }

    /// Their king on e1 is chased, or not, by the moves of `best`; the played move is a quiet one.
    fn chased(played: &str, rest: &str, best: &str) -> Because {
        reason(
            "rnb1k2r/ppp2pp1/5q1p/2bPp3/6P1/3P1P2/PPP4P/RN1QKBNR b KQkq - 0 7",
            played,
            rest,
            best,
        )
    }

    #[test]
    fn s10br_11_a_better_move_that_checks_three_times_in_a_row_chases_the_king() {
        let best = "f6h4 e1d2 h4g5 d2c3 c5d4 c3b3 g5f6 c2c3";
        let answer = "d1e2 g4f5 b1c3 f6h4 e1d2 e8g8";
        assert_eq!(
            chased("c8g4", answer, best),
            Because::Chases {
                best: "Qh4+".into(),
                checks: 3,
                to: Some(Square::B3)
            }
        );
        // two checks and a quiet move are no chase
        assert_eq!(
            chased("c8g4", answer, "f6h4 e1d2 h4g5 d2c3 g5f6 c3b3"),
            Because::Nothing
        );
        // nor is a line that is saved for two checks only
        assert_eq!(
            chased("c8g4", answer, "f6h4 e1d2 h4g5 d2c3"),
            Because::Nothing
        );
        // the check that comes later is not in a row
        assert_eq!(
            chased("c8g4", answer, "g8e7 g1e2 f6h4 e2g3 h4g5 h2h4"),
            Because::Nothing
        );
    }

    #[test]
    fn s10br_11_a_king_that_stays_near_is_not_said_to_be_driven_out() {
        // three rook checks up and down the back rows: the king steps between g8 and h7
        let found = reason(
            "6k1/6pp/8/8/8/8/8/R5K1 w - - 0 1",
            "g1f2",
            "h7h6 f2e3",
            "a1a8 g8f7 a8a7 f7g8 a7a8 g8f7 g1f2 h7h6",
        );
        assert_eq!(
            found,
            Because::Chases {
                best: "Ra8+".into(),
                checks: 3,
                to: None
            }
        );
        // the played line gives as many: no merit of the better one
        let start = Fen("6k1/6pp/8/8/8/8/R7/6K1 w - - 0 1".to_owned());
        let start = crate::material::position(&start).expect("a position");
        let checks: Vec<&str> = "a2a8 g8f7 a8a7 f7g8 a7a8 g8f7".split(' ').collect();
        let quiet: Vec<&str> = "g1f2 h7h6 a2a8 g8h7".split(' ').collect();
        assert_eq!(chases(&start, &checks, &checks, "Ra8+"), None);
        assert!(chases(&start, &quiet, &checks, "Ra8+").is_some());
    }
}
