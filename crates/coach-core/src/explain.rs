//! Explanation cards (Step 10z): a few lines in plain words about one move, made only from facts
//! that can be checked on the board. One fact finder, pure and shakmaty-based: it plays moves on a
//! position and looks at attacks and static exchange; it never calls an engine and never names a
//! move the engine did not give (the best move and the answer come from the stored lines).
//!
//! The sentences are built from the templates in [`crate::plain`] (Step 10av), so the review, the
//! CLI, the move map and later Explore and Play all say the same thing.

use crate::because::{Because, Lines, because, line_net};
use crate::grades::{Grade, Rule, from_before, mover_chance, mover_view};
use crate::material::{exchange, find_move, play_uci, position};
use crate::model::{Eval, Fen};
use crate::movefacts::{MistakeReason, MoveFacts};
use crate::plain::{self, Voice};
use crate::route::{Reach, reaches};
use crate::show::{self, Film, Picture};
use shakmaty::attacks::between;
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

/// A fact about one move, found by looking at the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact {
    /// The move gives checkmate.
    Mates,
    /// The move takes a piece. `for_role` is the piece given back when the exchange nets less than
    /// the piece taken (the capturing piece is taken in return).
    Takes {
        piece: Role,
        square: Square,
        for_role: Option<Role>,
        /// What the capture nets by static exchange (pawn 1, minor 3, rook 5, queen 9).
        net: i32,
    },
    /// The moved piece attacks two pieces worth 3 or more, or the king and a piece, and cannot be
    /// taken for free.
    Fork {
        piece: Role,
        first: (Role, Square),
        second: (Role, Square),
    },
    /// The move gives check.
    Check,
    /// The side that moved threatens to win a piece (a static exchange of 2 or more) next move.
    Threatens {
        piece: Role,
        square: Square,
    },
    /// The move leaves a piece worth 3 or more that the other side can win (static exchange of 2
    /// or more). `blocking`: the moved piece stood between that attacker and the target.
    LeavesPiece {
        piece: Role,
        square: Square,
        owner: Color,
        attacker: (Role, Square),
        blocking: Option<Role>,
    },
    Castles {
        kingside: bool,
    },
    Promotes {
        to: Role,
    },
}

/// What the finder needs to know about one move.
#[derive(Debug, Clone, Copy)]
pub struct ExplainInput<'a> {
    /// The position the move is played from.
    pub fen_before: &'a Fen,
    /// The move in UCI notation.
    pub played: &'a str,
    /// The engine's line from the position, best move first.
    pub best_line: &'a [String],
    /// The engine's line from the position after the played move.
    pub played_rest: &'a [String],
    /// The score of the position before the move, White's view.
    pub before: Eval,
    /// The score of the next position (after the move), White's view.
    pub next: Eval,
    /// The runner-up's score from the position before, White's view (when it was stored).
    pub second: Option<Eval>,
    pub second_uci: Option<&'a str>,
    pub grade: Grade,
    pub rule: Rule,
    /// Win chance of the mover before the move and after it, as the grade saw them (0 to 100).
    pub chance_before: f64,
    pub chance_after: f64,
    /// The side the person played, when it is known: "your" and "their" are used then, and the
    /// colour's name otherwise.
    pub me: Option<crate::model::Color>,
    /// Why the move was weak (the 10an reason, stored with the move's facts); `None` for a move
    /// that is not weak or when the facts are not at hand.
    pub reason: Option<MistakeReason>,
}

/// The better move of a small loss, and why the engine likes it a little better (Step 10bo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Little {
    pub uci: String,
    pub san: String,
    /// One reason, able to stand alone.
    pub why: String,
}

/// The card of one move (Step 10av), in the order it is read since Step 10br: the grade, how the
/// person stands, their chance to win, why the move was weak and what was better. Every number
/// counts for the reader's side ([`Voice::reader`]), whoever moved, and is the number of the chart.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MoveExplanation {
    /// "Blunder: a serious error".
    pub verdict: String,
    /// "You were losing, and you still are.", "You were winning. Now it is level.", or
    /// "Checkmate: you won."
    pub situation: String,
    /// "Your chance to win: 10% → 23%".
    pub chance: String,
    /// "score −5.9 → −3.3", as the bar has it; with `chance` the only place a number of the engine
    /// stands.
    pub score: String,
    /// The two win chances of `chance` in whole points, so that whatever else shows them cannot
    /// differ (Step 10bo).
    pub chance_before: u8,
    pub chance_after: u8,
    /// Said under the numbers of a move that is not weak: that the computer only saw further, that
    /// the mate is only slower, or that the game was lost either way.
    pub note: Option<String>,
    /// The main point, one sentence: why the move was weak, or what a good move did. `None` when the
    /// board has nothing worth saying.
    pub main: Option<String>,
    /// `main` says why the move was weak: "Why:" stands before it (Step 10br).
    pub why: bool,
    /// What `main` means, on the board (Step 10bq).
    pub main_show: Option<Picture>,
    /// The moves `main` is about, when they are more than one (Step 10br).
    pub film: Option<Film>,
    /// For a weaker move, after "Better:": "Nf3. It brings the knight out. Best play goes on like
    /// this:"
    pub fix: Option<String>,
    /// For a move that is not weak and still gave up [`SMALL_CHANGE`] points or more (Step 10bo).
    pub little: Option<Little>,
    /// No real change of win chance: the engine's own move, or under [`SMALL_CHANGE`] points.
    pub calm: bool,
    /// The move gave up under [`SMALL_CHANGE`] points (Step 10bl): no better move is named as
    /// better, by the card or beside it.
    pub small: bool,
}

/// Under this many points of win chance a move is "no real change": the engine's own best moves
/// shift the number by this much.
pub const SMALL_CHANGE: f64 = 2.0;

/// The same in the whole points a card prints: a smaller step of the chart is no change of words.
const SMALL_STEP: u8 = 2;

/// From this many printed points a card says why the chart moved though the move was as good as the
/// best: 2 points come and go with every search (Step 10br).
const JUMP: u8 = 3;

/// How many half-moves of a line stand on a card; a longer one opens in Explore (Step 10br).
pub const SHOWN: usize = 6;

/// Names for pieces, colours and grades. Every sentence is built in [`crate::plain`].
pub mod words {
    use super::*;

    pub fn role_name(role: Role) -> &'static str {
        match role {
            Role::Pawn => "pawn",
            Role::Knight => "knight",
            Role::Bishop => "bishop",
            Role::Rook => "rook",
            Role::Queen => "queen",
            Role::King => "king",
        }
    }

    pub fn color_name(color: Color) -> &'static str {
        match color {
            Color::White => "White",
            Color::Black => "Black",
        }
    }

    /// The one-line meaning of a grade.
    pub fn meaning(grade: Grade) -> &'static str {
        match grade {
            Grade::Brilliant => "a strong move that gives something up",
            Grade::Great => "the best move, and the others were clearly worse",
            Grade::Best => "the engine's choice",
            Grade::Excellent => "almost as good as the best",
            Grade::Good => "a fine move",
            Grade::Book => "a known opening move",
            Grade::Inaccuracy => "a small slip",
            Grade::Mistake => "a clear error",
            Grade::Miss => "a chance that was not taken",
            Grade::Blunder => "a serious error",
        }
    }

    pub fn verdict(grade: Grade) -> String {
        let name = grade.name();
        format!(
            "{}{}: {}",
            name[..1].to_uppercase(),
            &name[1..],
            meaning(grade)
        )
    }

    /// "the knight on e5".
    pub fn piece_at(role: Role, square: Square) -> String {
        format!("the {} on {}", role_name(role), square)
    }
}

fn san_of_move(pos: &Chess, mv: &Move) -> String {
    SanPlus::from_move(pos.clone(), *mv).to_string()
}

/// The moves of a UCI line in SAN, played out from `fen`, at most `max` of them.
pub fn san_line(fen: &Fen, line: &[String], max: usize) -> Vec<String> {
    let Some(mut pos) = position(fen) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for uci in line.iter().take(max) {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        out.push(san_of_move(&pos, &mv));
        let Ok(next) = pos.clone().play(mv) else {
            break;
        };
        pos = next;
    }
    out
}

/// The app's colour type and shakmaty's are different types; these two convert.
fn to_model(c: Color) -> crate::model::Color {
    match c {
        Color::White => crate::model::Color::White,
        Color::Black => crate::model::Color::Black,
    }
}

fn to_board(c: crate::model::Color) -> Color {
    match c {
        crate::model::Color::White => Color::White,
        crate::model::Color::Black => Color::Black,
    }
}

pub(crate) fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

/// The square the piece taken by a capture stands on (not the target square for en passant).
pub(crate) fn taken_square(mv: &Move) -> Square {
    match (mv.is_en_passant(), mv.from()) {
        (true, Some(from)) => Square::from_coords(mv.to().file(), from.rank()),
        _ => mv.to(),
    }
}

/// The position with the other side to move, or `None` when that is not a legal position (the side
/// that just moved gives check, so the other king could be taken).
pub(crate) fn pass(pos: &Chess) -> Option<Chess> {
    let fen = shakmaty::fen::Fen::from_position(pos, shakmaty::EnPassantMode::Legal).to_string();
    let mut fields: Vec<String> = fen.split_whitespace().map(str::to_owned).collect();
    // the side to move (second field) and the en passant square (fourth)
    let side = fields.get_mut(1)?;
    *side = if side == "w" { "b" } else { "w" }.to_owned();
    *fields.get_mut(3)? = "-".to_owned();
    position(&Fen(fields.join(" ")))
}

/// The best capture for the side to move, as (gain, move); gains under 2 are not returned.
pub(crate) fn best_capture_move(pos: &Chess, min: i32) -> Option<(i32, Move)> {
    let checkers = pos.checkers();
    pos.legal_moves()
        .iter()
        .filter(|mv| mv.is_capture())
        .filter(|mv| checkers.is_empty() || checkers.contains(taken_square(mv)))
        .map(|mv| (exchange(pos, mv), *mv))
        .filter(|(gain, _)| *gain >= min)
        .max_by_key(|(gain, mv)| (*gain, mv.capture().map_or(0, value)))
}

/// The facts of `mv`, played from `before`, in the order of the card: the most important first.
/// `weak` puts "leaves a piece to be taken" straight after a mate: it is why a bad move was bad.
/// A fact that the static exchange denies is never returned.
pub fn facts(before: &Chess, mv: &Move, weak: bool) -> Vec<Fact> {
    let Ok(after) = before.clone().play(*mv) else {
        return Vec::new();
    };
    let mover = before.turn();
    let mut out = Vec::new();
    if after.is_checkmate() {
        out.push(Fact::Mates);
    }
    let leaves = leaves_piece(before, &after, mv, mover, weak);
    if weak {
        out.extend(leaves.clone());
    }
    if let Some(piece) = mv.capture() {
        let net = exchange(before, mv);
        let captured = value(piece);
        // the capturing piece is taken back when the exchange nets less than the piece taken
        let for_role = (net < captured).then(|| mv.role());
        // a capture that loses material by the exchange is not "taking a piece" worth saying
        if net > 0 || captured >= 3 {
            out.push(Fact::Takes {
                piece,
                square: taken_square(mv),
                for_role,
                net,
            });
        }
    }
    let fork = fork(&after, mv, mover);
    // the squares a fork already names: a threat on the same piece would say it twice
    let forked: Vec<Square> = match &fork {
        Some(Fact::Fork { first, second, .. }) => vec![first.1, second.1],
        _ => Vec::new(),
    };
    if let Some(fork) = fork {
        out.push(fork);
    }
    if after.is_check() && !after.is_checkmate() {
        out.push(Fact::Check);
    }
    // the threat the move itself makes: not one that was already there (see `threat`) and not one
    // the fork already names
    if let Some(threat) = threat(before, &after, mover).filter(|t| match t {
        Fact::Threatens { square, .. } => !forked.contains(square),
        _ => true,
    }) {
        out.push(threat);
    }
    if !weak {
        out.extend(leaves);
    }
    if let Move::Castle { rook, .. } = mv {
        out.push(Fact::Castles {
            kingside: rook.file() == shakmaty::File::H,
        });
    }
    if let Some(to) = mv.promotion() {
        out.push(Fact::Promotes { to });
    }
    out
}

/// Could the side to move in `pos` already win the piece on `target` by one capture (static
/// exchange of 2 or more)? Used to leave out facts that were true before the move was played.
fn already_capturable(pos: &Chess, target: Square) -> bool {
    pos.legal_moves()
        .iter()
        .any(|mv| mv.is_capture() && taken_square(mv) == target && exchange(pos, mv) >= 2)
}

/// A piece of the mover's, worth 3 or more, that the other side can win by one capture.
fn leaves_piece(
    before: &Chess,
    after: &Chess,
    mv: &Move,
    mover: Color,
    weak: bool,
) -> Option<Fact> {
    let (_, capture) = best_capture_move(after, 2)?;
    let target = taken_square(&capture);
    let piece = after.board().role_at(target)?;
    // the other side's capture always takes one of the mover's pieces; a pawn is too small to say
    if value(piece) < 3 {
        return None;
    }
    // a capturing piece that is taken back is already said by "takes ... for a ..."
    if mv.is_capture() && target == mv.to() {
        return None;
    }
    // a piece that was already hanging before the move is not "left" by it, unless the move was a
    // weak one that did nothing about it
    if !weak && target != mv.to() && pass(before).is_some_and(|b| already_capturable(&b, target)) {
        return None;
    }
    let attacker_square = capture.from()?;
    let attacker_role = capture.role();
    // the moved piece was standing between a sliding attacker and the target
    let blocking = match mv.from() {
        Some(from)
            if from != target
                && matches!(attacker_role, Role::Bishop | Role::Rook | Role::Queen)
                && between(attacker_square, target).contains(from) =>
        {
            Some(mv.role())
        }
        _ => None,
    };
    Some(Fact::LeavesPiece {
        piece,
        square: target,
        owner: mover,
        attacker: (attacker_role, attacker_square),
        blocking,
    })
}

/// The moved piece attacks two pieces worth 3 or more (or the king and one) and cannot be taken for free.
fn fork(after: &Chess, mv: &Move, mover: Color) -> Option<Fact> {
    let to = mv.to();
    // after a castle, a promotion to the same piece, etc. the piece standing on `to` is what forks
    let role = after.board().role_at(to)?;
    if role == Role::King {
        return None;
    }
    let attacked = after.board().attacks_from(to) & after.board().by_color(!mover);
    let mut targets: Vec<(Role, Square)> = attacked
        .into_iter()
        .filter_map(|sq| after.board().role_at(sq).map(|r| (r, sq)))
        .filter(|(r, _)| *r == Role::King || value(*r) >= 3)
        .collect();
    // the king counts as the most valuable target
    targets.sort_by_key(|(r, _)| std::cmp::Reverse(if *r == Role::King { 100 } else { value(*r) }));
    if targets.len() < 2 {
        return None;
    }
    // the forking piece must not be won by the other side: take it with the least valuable
    // attacker; if that nets the other side more than the piece is worth, there is no fork
    if let Some((gain, capture)) = best_capture_move(after, 1)
        && taken_square(&capture) == to
        && gain >= value(role).max(1)
    {
        return None;
    }
    Some(Fact::Fork {
        piece: role,
        first: *targets.first()?,
        second: *targets.get(1)?,
    })
}

/// The mover threatens to win a piece next move (static exchange of 2 or more), if the other side
/// did nothing.
fn threat(before: &Chess, after: &Chess, mover: Color) -> Option<Fact> {
    let again = pass(after)?;
    if again.turn() != mover {
        return None;
    }
    let (_, capture) = best_capture_move(&again, 2)?;
    let target = taken_square(&capture);
    // already attacked and won before the move: the move did not make this threat
    if already_capturable(before, target) {
        return None;
    }
    // the other side moves first: if it can take the attacker or trade with it, nothing is threatened
    let attacker_square = capture.from()?;
    if after
        .legal_moves()
        .iter()
        .any(|m| m.is_capture() && taken_square(m) == attacker_square && exchange(after, m) >= 0)
    {
        return None;
    }
    let piece = again.board().role_at(target)?;
    (value(piece) >= 2).then_some(Fact::Threatens {
        piece,
        square: target,
    })
}

/// How many moves of a forced mate, from the mover's view of the position before the move.
fn wins_in(e: Eval) -> Option<u32> {
    match e {
        Eval::Mate(n) => u32::try_from(n).ok().filter(|m| *m >= 1),
        Eval::Cp(_) => None,
    }
}

fn mated_in(e: Eval) -> Option<u32> {
    match e {
        // Mate(0) is a checkmated side to move: mated in one
        Eval::Mate(n) => (n <= 0).then(|| (-i32::from(n)).max(1).unsigned_abs()),
        Eval::Cp(_) => None,
    }
}

fn is_weak(grade: Grade) -> bool {
    matches!(
        grade,
        Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
    )
}

/// The scores of the position before the move and of the played move, in the mover's view,
/// counted from before the move (the same choice `grade_game_with` makes).
fn mover_evals(input: &ExplainInput<'_>, mover: Color, after: &Chess) -> (Eval, Eval) {
    let played_best = input.best_line.first().map(String::as_str) == Some(input.played);
    let before_eval = mover_view(to_model(mover), input.before);
    let played_eval = if played_best {
        before_eval
    } else if let (Some(second), Some(u)) = (input.second, input.second_uci) {
        if u == input.played {
            mover_view(to_model(mover), second)
        } else {
            moved_eval(input, mover, after)
        }
    } else {
        moved_eval(input, mover, after)
    };
    (before_eval, played_eval)
}

/// A fact a better move can win with: a mate, a capture that nets 2 or more, or a fork. A trade
/// is not "winning" a piece.
fn is_win(fact: &Fact) -> bool {
    match fact {
        Fact::Mates | Fact::Fork { .. } => true,
        Fact::Takes { net, .. } => *net >= 2,
        _ => false,
    }
}

/// Whether the played move does what a better move's fact says too: gives mate, wins the piece on
/// the same square, or forks the same two. Then the fact is no reason for the better move (B-145).
fn also_done(fact: &Fact, played: &[Fact]) -> bool {
    played.iter().any(|p| match (fact, p) {
        (Fact::Mates, Fact::Mates) => true,
        (Fact::Takes { square, .. }, Fact::Takes { square: other, .. }) => {
            square == other && is_win(p)
        }
        (
            Fact::Fork { first, second, .. },
            Fact::Fork {
                first: a,
                second: b,
                ..
            },
        ) => [a.1, b.1].contains(&first.1) && [a.1, b.1].contains(&second.1),
        _ => false,
    })
}

/// What the better move wins that the played move does not (B-145): the fact the card names.
fn better_win(before: &Chess, played: &Move, best: &Move) -> Option<Fact> {
    let done = facts(before, played, false);
    facts(before, best, false)
        .into_iter()
        .find(|f| !also_done(f, &done) && is_win(f))
}

/// The reasons the card gives for the better move (Step 10ai): for a weak move only, and the mate
/// cards keep their own line. What the move itself wins is left out (the line says it already);
/// a forced mate stays, and the card says it as "forces mate in N". Empty when there is none.
pub fn better_reasons(input: &ExplainInput<'_>) -> Vec<crate::why::Reason> {
    let mate_cards = matches!(input.rule, Rule::MissMate | Rule::InaccuracyMate);
    if !is_weak(input.grade) || mate_cards {
        return Vec::new();
    }
    let Some(before) = position(input.fen_before) else {
        return Vec::new();
    };
    let Some(played_mv) = find_move(&before, input.played) else {
        return Vec::new();
    };
    let Some(after) = play_uci(&before, input.played) else {
        return Vec::new();
    };
    let Some(best_mv) = input
        .best_line
        .first()
        .filter(|u| u.as_str() != input.played)
        .and_then(|u| find_move(&before, u))
    else {
        return Vec::new();
    };
    let mover = before.turn();
    let (before_eval, played_eval) = mover_evals(input, mover, &after);
    let mut why = crate::why::every_reason(&crate::why::WhyInput {
        fen_before: input.fen_before,
        played: input.played,
        best_line: input.best_line,
        played_rest: input.played_rest,
        best_eval: before_eval,
        played_eval,
        chance_before: input.chance_before,
        chance_after: input.chance_after,
    });
    // what the move itself wins, and a forced mate, are said already. When the played move wins
    // the same thing the line does not say it (B-145), and "wins a piece" would be that piece too
    if facts(&before, &best_mv, false).iter().any(is_win) {
        why.retain(|r| !matches!(r, crate::why::Reason::WinsMaterial { .. }));
    }
    // a piece the line already names in a fork is not said again as a threat (B-149)
    if let Some(Fact::Fork { first, second, .. }) = better_win(&before, &played_mv, &best_mv) {
        why.retain(|r| {
            !matches!(r, crate::why::Reason::MakesThreat { square, .. }
                if *square == first.1 || *square == second.1)
        });
    }
    why.truncate(crate::why::MAX_REASONS);
    why
}

/// What the stored reason of a weak move (Step 10an) lets the card say.
enum Weak {
    /// A sentence that names the piece, the square or the mate.
    Named(String),
    /// "a3 misses the only good move here.": true as it stands; the reason follows it.
    OnlyMove(String),
    /// Nothing that names anything: the reason found on the board is the sentence (Step 10bo).
    Unnamed,
}

/// The main sentence of a weak move: its reason (Step 10an), said with the evidence that is on the
/// board and in the stored lines. A reason whose evidence cannot be found is [`Weak::Unnamed`].
/// `best_mate` and `left`: the forced mate there was and the one there is now, counted from before
/// the move.
fn weak_main(
    input: &ExplainInput<'_>,
    voice: &Voice,
    before: &Chess,
    mv: &Move,
    after: &Chess,
    san: &str,
    (best_mate, left): (Option<u32>, Option<u32>),
) -> Weak {
    let reply = input.played_rest.first().and_then(|u| find_move(after, u));
    let reply_san = reply.as_ref().map(|r| san_of_move(after, r));
    // material the saved line wins back was not lost: a piece given up for an attack that regains it
    // is no "that costs your knight" (Step 10bq)
    let regained = || {
        let line: Vec<&str> = std::iter::once(input.played)
            .chain(input.played_rest.iter().map(String::as_str))
            .collect();
        crate::because::comes_back(before, &line)
    };
    // a piece the other side leaves alone, though the line is long enough to show it, was not given
    // away: taking it is mostly the bait the card's question is about (Step 10bq)
    let left_alone = |square| {
        input.played_rest.len() >= 3 && !crate::bait::taken_soon(after, input.played_rest, square)
    };
    match input.reason.unwrap_or(MistakeReason::Other) {
        MistakeReason::GreedyCapture if regained() || left_alone(mv.to()) => Weak::Unnamed,
        MistakeReason::MissedMate => match (best_mate, left) {
            // the number the bar shows after the move, as in the score above it
            (Some(n), Some(now)) if now > n => {
                Weak::Named(plain::main_mate_takes(san, n, now.saturating_sub(1)))
            }
            (Some(_), None) => Weak::Named(plain::main_mate_gone(san)),
            // still there and no longer: what the card prints says nothing was missed (Step 10br)
            _ => Weak::Unnamed,
        },
        MistakeReason::GreedyCapture => match mv.capture() {
            Some(taken) => {
                let square = taken_square(mv);
                // the capturing piece is what the exchange costs when it is worth more than the
                // piece it took, or when the card's own fact says it is taken in return
                let gave = (value(mv.role()) > value(taken))
                    .then_some(mv.role())
                    .or_else(|| {
                        facts(before, mv, false).iter().find_map(|f| match f {
                            Fact::Takes {
                                square: s,
                                for_role,
                                ..
                            } if *s == square => *for_role,
                            _ => None,
                        })
                    });
                let back = reply
                    .as_ref()
                    .filter(|r| r.is_capture() && r.to() == mv.to())
                    .and(reply_san.as_deref());
                Weak::Named(plain::main_greedy(san, voice, taken, square, gave, back))
            }
            None => Weak::Unnamed,
        },
        MistakeReason::HungPiece => {
            let hung = facts(before, mv, false).into_iter().find_map(|f| match f {
                Fact::LeavesPiece { piece, square, .. } => Some((piece, square)),
                _ => None,
            });
            match hung {
                Some((_, square)) if left_alone(square) => Weak::Unnamed,
                Some((piece, square)) => {
                    let takes = reply
                        .as_ref()
                        .filter(|r| r.is_capture() && taken_square(r) == square)
                        .and(reply_san.as_deref());
                    Weak::Named(plain::main_hung(
                        san,
                        voice,
                        piece,
                        square,
                        mv.to() == square,
                        takes,
                    ))
                }
                None => Weak::Unnamed,
            }
        }
        MistakeReason::IgnoredThreat => {
            let taken = reply
                .as_ref()
                .and_then(|r| Some((r.capture()?, taken_square(r), reply_san.as_deref()?)));
            Weak::Named(plain::main_ignored(san, voice, taken))
        }
        MistakeReason::MissedOnlyMove => Weak::OnlyMove(plain::main_only_move(san)),
        MistakeReason::MissedWin
        | MistakeReason::TimeTrouble
        | MistakeReason::Silly
        | MistakeReason::Other => Weak::Unnamed,
    }
}

/// The card for one move. `None` when the position or the move cannot be read.
pub fn explain(input: &ExplainInput<'_>) -> Option<MoveExplanation> {
    let before = position(input.fen_before)?;
    let mv = find_move(&before, input.played)?;
    let mover = before.turn();
    let voice = Voice::new(mover, input.me.map(to_board));
    let weak = is_weak(input.grade);
    let san = san_of_move(&before, &mv);
    let after = play_uci(&before, input.played)?;

    let (before_eval, played_eval) = mover_evals(input, mover, &after);
    let played_best = input.best_line.first().map(String::as_str) == Some(input.played);
    let best_mate = wins_in(before_eval);
    // a mate on either side is said as what it is, whatever the win chance did
    let no_mate = !matches!(before_eval, Eval::Mate(_)) && !matches!(played_eval, Eval::Mate(_));
    let calm = played_best || input.chance_before - input.chance_after < SMALL_CHANGE;
    let small = calm && !played_best && no_mate;
    // the mate that is left, by the score the card prints (Step 10br)
    let left = wins_in(moved_eval(input, mover, &after));
    let slower = best_mate
        .zip(left)
        .is_some_and(|(n, now)| !played_best && now > n);

    // the numbers are the chart's own, for the reader's side whoever moved (Step 10br)
    let reader = to_model(voice.reader());
    let chance = |white| plain::percent(mover_chance(reader, white));
    let mates = after.is_checkmate();
    let chance_before = chance(input.before);
    let chance_after = match mates {
        // the board says who won, whatever a row of the finished game holds
        true if voice.reader() == mover => 100,
        true => 0,
        false => chance(input.next),
    };
    let step = chance_before.abs_diff(chance_after);
    let same = step < SMALL_STEP;
    let was = mover_view(reader, input.before);
    let is = if same {
        was
    } else {
        mover_view(reader, input.next)
    };

    let mut card = MoveExplanation {
        verdict: words::verdict(input.grade),
        situation: if mates {
            plain::checkmate(mover, &voice)
        } else {
            plain::situation(was, is, &voice)
        },
        chance: plain::chance(chance_before, chance_after, &voice),
        score: plain::score(input.before, (!mates).then_some(input.next), &voice),
        chance_before,
        chance_after,
        // the engine's own move, or one as good, and the chart goes up or down all the same
        note: (calm && !weak && step >= JUMP && !mates).then(plain::saw_further),
        why: weak,
        calm,
        small,
        ..MoveExplanation::default()
    };

    // the engine's own move, and the move whose reason is looked for
    let best = input
        .best_line
        .first()
        .filter(|u| u.as_str() != input.played)
        .and_then(|u| Some((u, find_move(&before, u)?)));
    let best_san = best.as_ref().map(|(_, mv)| san_of_move(&before, mv));
    let lines = Lines {
        before: &before,
        played: input.played,
        rest: input.played_rest,
        best: input.best_line,
    };
    let find = || because(&lines);
    let names = plain::Moves {
        lead: &san,
        san: &san,
        best: best_san.as_deref(),
    };

    // --- the main point ---
    let mut why = None;
    card.main = if weak {
        let said = weak_main(input, &voice, &before, &mv, &after, &san, (best_mate, left));
        Some(match said {
            Weak::Named(line) => line,
            // with no real change it was not the only good one
            Weak::OnlyMove(line) if !small => match find() {
                // two more sentences would be one too many: these two say more than the line does
                found @ Because::Chases { .. } => {
                    let text = plain::why(&found, &names, &voice, false);
                    why = Some(found);
                    text
                }
                Because::Nothing
                | Because::CentreToo { .. }
                | Because::Counted(crate::because::Counted::PawnChases { .. }) => line,
                found => {
                    let it = plain::Moves {
                        lead: "It",
                        ..names
                    };
                    let text = format!("{line} {}", plain::why(&found, &it, &voice, false));
                    why = Some(found);
                    text
                }
            },
            Weak::OnlyMove(_) | Weak::Unnamed => {
                let found = find();
                let text = plain::why(&found, &names, &voice, false);
                why = Some(found);
                text
            }
        })
    } else if input.rule == Rule::BestDefence {
        mated_in(before_eval).map(|n| plain::main_longest_defence(&san, &voice, n))
    } else {
        facts(&before, &mv, false)
            .first()
            .map(|f| plain::main_fact(&san, &voice, f))
    };
    card.main_show = match &why {
        Some(found) => show::of_because(&lines, found),
        None => main_picture(input, weak, &before, &mv, &after),
    };
    card.film = match &why {
        Some(found) => show::film(&lines, found, input.me),
        None if weak && input.reason == Some(MistakeReason::MissedMate) => {
            show::mate_film(&lines, input.me)
        }
        None => None,
    };
    if slower && !weak {
        card.note = Some(plain::main_mate_slower());
    }
    // mated whatever is played: no better move matters (10bo)
    if !weak
        && !played_best
        && input.rule != Rule::BestDefence
        && mated_in(before_eval).is_some()
        && mated_in(played_eval).is_some()
    {
        card.note = Some(plain::main_lost_either_way());
    }

    // --- the better move, and what it does ---
    if let (Some((best_uci, best_mv)), Some(best_san)) = (&best, &best_san) {
        // only what the played move does not do as well
        let wins = better_win(&before, &mv, best_mv)
            .as_ref()
            .and_then(|f| plain::wins_part(f, &voice));
        if weak {
            card.fix = Some(weak_fix(
                input,
                &voice,
                (&before, &mv, best_mv),
                best_san,
                best_mate,
                why.as_ref(),
            ));
        } else if no_mate && !small {
            // a small loss (Step 10bo): the better move and why, in the words of a weak move
            card.little = Some(Little {
                uci: (*best_uci).clone(),
                san: best_san.clone(),
                why: match wins {
                    Some(w) => format!("It {w}."),
                    None => plain::its(&plain::why(&find(), &names, &voice, true), best_san),
                },
            });
        } else if !small
            && !matches!(
                input.grade,
                Grade::Brilliant | Grade::Great | Grade::Best | Grade::Book
            )
        {
            // a faster mate stays worth saying when both moves take the same piece: the line is
            // judged by what the better move wins on its own
            let takes = facts(&before, best_mv, false).iter().any(is_win);
            card.fix = match best_mate.filter(|_| takes) {
                Some(n) => Some(plain::better_mate(best_san, n, None, &voice)),
                None => {
                    wins.map(|w| plain::better(best_san, plain::it_does(&[w]).as_deref(), None))
                }
            };
        }
    }

    // under two points: no better move named as better
    if small {
        card.fix = None;
        // the grade came from material: what was given away is said, or the card would call the
        // move an error and name no error (Step 10bo)
        let given = why.as_ref().is_none_or(|w| {
            matches!(
                w,
                Because::Answer { .. }
                    | Because::Bait { .. }
                    | Because::Loses { .. }
                    | Because::Misses { .. }
            )
        });
        if weak && !given {
            card.main = Some(plain::no_change());
            card.why = false;
            card.main_show = None;
            card.film = None;
        }
    }
    Some(card)
}

/// The picture of a main line that is not a [`Because`]: the piece left to be taken, their answer,
/// or what a good move does.
fn main_picture(
    input: &ExplainInput<'_>,
    weak: bool,
    before: &Chess,
    mv: &Move,
    after: &Chess,
) -> Option<Picture> {
    if !weak {
        let fact = facts(before, mv, false).into_iter().next()?;
        return show::of_fact(before, mv, &fact);
    }
    match input.reason? {
        MistakeReason::HungPiece => {
            let hung = facts(before, mv, false)
                .into_iter()
                .find(|f| matches!(f, Fact::LeavesPiece { .. }))?;
            show::of_fact(before, mv, &hung)
        }
        MistakeReason::GreedyCapture | MistakeReason::IgnoredThreat => {
            let reply = find_move(after, input.played_rest.first()?)?;
            show::of_move(after, Some(mv), &reply)
        }
        _ => None,
    }
}

/// What stands after "Better:" for a weak move (Step 10br): the move, what it does, and the words that
/// lead in the moves under it. `moves`: the position, the played move and the better one.
fn weak_fix(
    input: &ExplainInput<'_>,
    voice: &Voice,
    moves: (&Chess, &Move, &Move),
    best_san: &str,
    mate: Option<u32>,
    why: Option<&Because>,
) -> String {
    let follows = input.best_line.len() >= 2;
    if let Some(n) = mate {
        let whole = follows.then(|| {
            input.best_line.len() <= SHOWN && show::ends_in_mate(moves.0, input.best_line)
        });
        return plain::better_mate(best_san, n, whole, voice);
    }
    let says = better_does(input, voice, moves, why);
    let mut leads = Vec::new();
    // where the line leads is news when nothing is said of the move, or of what the other one lost
    if says.is_none() && !matches!(why, Some(Because::Chases { .. })) {
        leads = reaches(input.fen_before, input.best_line).unwrap_or_default();
        // what the played move wins too is no merit of this one (B-145), nor is it said twice
        let played: Vec<&str> = std::iter::once(input.played)
            .chain(input.played_rest.iter().map(String::as_str))
            .collect();
        let (too, _) = line_net(moves.0, &played, played.len());
        let said = matches!(why, Some(Because::Misses { .. } | Because::Sooner { .. }));
        leads.retain(|r| !matches!(r, Reach::Wins(points) if said || *points <= too));
    }
    let lead = follows.then(|| plain::best_play(&leads, voice));
    plain::better(best_san, says.as_deref(), lead.as_deref())
}

/// What the better move of a weak move does, in one sentence; `None` when the reason has just said
/// it, or there is nothing to say. A forced mate is not asked about here.
fn better_does(
    input: &ExplainInput<'_>,
    voice: &Voice,
    (before, played, best): (&Chess, &Move, &Move),
    why: Option<&Because>,
) -> Option<String> {
    use crate::why::Reason;
    let win = better_win(before, played, best);
    if let Some(wins) = win.as_ref().and_then(|f| plain::wins_part(f, voice)) {
        return plain::it_does(&[wins]);
    }
    // Step 10ai: a reason read off the engine's line; what the better move only keeps is no reason
    let reason = better_reasons(input).into_iter().find(|r| {
        !matches!(r, Reason::Mates { .. } | Reason::KeepsLead { .. }) && !says_again(why, r)
    });
    if let Some(reason) = reason {
        return plain::it_does(&[plain::reason_part(&reason, voice)]);
    }
    match why {
        Some(Because::Answer { .. }) => plain::it_does(&["stops that".to_owned()]),
        Some(Because::Gone { reply, answer }) => Some(plain::still_answered(reply, answer)),
        // the main sentence has just said what the better move has
        Some(
            Because::Misses { .. }
            | Because::Sooner { .. }
            | Because::CentreToo { .. }
            | Because::Counted(_)
            | Because::Chases { .. }
            | Because::Nothing,
        ) => None,
        // only what the played move does not do as well
        Some(Because::Bait { .. } | Because::Loses { .. } | Because::Checked { .. }) | None => {
            let this = crate::move_says::parts(before, played);
            let does: Vec<String> = crate::move_says::parts(before, best)
                .into_iter()
                .filter(|p| p.tells && !this.contains(p))
                .map(|p| p.text)
                .collect();
            plain::it_does(&does)
        }
    }
}

/// Whether the better move's reason is what the weak move's reason has just said.
fn says_again(why: Option<&Because>, better: &crate::why::Reason) -> bool {
    use crate::because::Counted;
    use crate::why::Reason;
    match (why, better) {
        (Some(Because::Misses { .. }), Reason::WinsMaterial { .. }) => true,
        // what it wins later as well is news
        (Some(Because::Sooner { points, .. }), Reason::WinsMaterial { what, .. }) => points == what,
        (
            Some(Because::Counted(Counted::LeavesLoose { square, .. })),
            Reason::MakesThreat { square: hit, .. },
        ) => square == hit,
        _ => false,
    }
}

/// The mover's view of the position after the move, counted from before it: the next row's score
/// is the other side's view of the new position.
fn moved_eval(input: &ExplainInput<'_>, mover: Color, after: &Chess) -> Eval {
    let opponent = mover_view(to_model(!mover), input.next);
    let mates = matches!(input.next, Eval::Mate(_)) && after.is_checkmate();
    from_before(opponent, mates)
}

/// Used by tests and the CLI: the card as the lines a person reads.
pub fn lines(card: &MoveExplanation) -> Vec<String> {
    let mut out = vec![
        card.verdict.clone(),
        card.situation.clone(),
        format!("{}, {}", card.chance, card.score),
    ];
    out.extend(card.note.clone());
    out.extend(card.main.as_ref().map(|main| {
        if card.why {
            format!("Why: {main}")
        } else {
            main.clone()
        }
    }));
    out.extend(card.fix.as_ref().map(|fix| format!("Better: {fix}")));
    out.extend(
        card.little
            .as_ref()
            .map(|l| format!("A little better: {}. {}", l.san, l.why)),
    );
    out
}

/// The finder's input for ply `i` of an analysed game. `rows` are the stored evals (one more than
/// `plies`), `graded` the game's grades, `facts` the game's move facts (the stored reasons).
fn input_at<'a>(
    rows: &'a [crate::model::PlyEval],
    plies: &'a [crate::model::Ply],
    graded: &[crate::grades::GradedMove],
    facts: &[MoveFacts],
    i: usize,
    me: Option<crate::model::Color>,
) -> Option<ExplainInput<'a>> {
    let (ply, before, next, g) = (
        plies.get(i)?,
        rows.get(i)?,
        rows.get(i + 1)?,
        graded.get(i)?,
    );
    let chance_before = crate::grades::mover_chance(g.color, before.eval);
    Some(ExplainInput {
        fen_before: &ply.fen_before,
        played: &ply.uci,
        best_line: &before.pv,
        played_rest: &next.pv,
        before: before.eval,
        next: next.eval,
        second: before.second,
        second_uci: before.second_best_uci.as_deref(),
        grade: g.grade,
        rule: g.rule,
        chance_before,
        chance_after: chance_before - g.drop,
        me,
        reason: facts.get(i).and_then(|f| f.reason),
    })
}

/// The cards of a whole analysed game, one per ply (`None` where a card cannot be made). `rows` are
/// the stored evals (one more than `plies`), `graded` the game's grades, `facts` its move facts
/// (`movefacts::facts_graded`, from the same grades). Empty when the game is not fully analysed.
/// The review and `coach report --explain` both use this one function.
pub fn explain_game(
    rows: &[crate::model::PlyEval],
    plies: &[crate::model::Ply],
    graded: &[crate::grades::GradedMove],
    facts: &[MoveFacts],
    me: Option<crate::model::Color>,
) -> Vec<Option<MoveExplanation>> {
    if plies.is_empty() || rows.len() != plies.len() + 1 {
        return Vec::new();
    }
    (0..plies.len())
        .map(|i| explain(&input_at(rows, plies, graded, facts, i, me)?))
        .collect()
}

/// The reasons each card of an analysed game gives for its better move (Step 10ai), one list per
/// ply, from the same input as [`explain_game`]. Empty when the game is not fully analysed.
pub fn why_game(
    rows: &[crate::model::PlyEval],
    plies: &[crate::model::Ply],
    graded: &[crate::grades::GradedMove],
) -> Vec<Vec<crate::why::Reason>> {
    if plies.is_empty() || rows.len() != plies.len() + 1 {
        return Vec::new();
    }
    (0..plies.len())
        .map(|i| {
            input_at(rows, plies, graded, &[], i, None)
                .map(|input| better_reasons(&input))
                .unwrap_or_default()
        })
        .collect()
}

/// One sentence about a candidate move, with the picture that shows what it means (Step 10bq).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub show: Option<Picture>,
    /// It names the better move, which the card of a game in progress does not do.
    pub better: bool,
}

/// What the move map says of one candidate (Step 10av): what it does (its first fact, or else its
/// first reason) and, when the engine's reply takes a piece worth 3 or more or mates, the answer.
/// For a weak move (`best`: the engine's line of the position) why it is weak as well (Step 10bq).
/// The map knows no side, so it names colours. Empty when there is nothing true and worth saying.
pub fn map_said(fen: &Fen, pv: &[String], eval: Eval, best: Option<&[String]>) -> Vec<Said> {
    said(fen, pv, eval, best).unwrap_or_default()
}

/// Why a weak move is not the one to learn (Step 10br): one sentence to the player who tried it,
/// about what it costs. It never praises the move, and it never names the better one: that is the
/// lesson's question.
///
/// `chances`: the mover's chance to win with the best move and with this one (0 to 100).
pub fn why_not(
    fen: &Fen,
    pv: &[String],
    best: &[String],
    chances: (f64, f64),
    material_lost: i32,
) -> String {
    let (before, after) = (chances.0.round(), chances.1.round());
    costs_on_the_board(fen, pv, best)
        .or_else(|| crate::movemap::loses_about(chances.0 - chances.1, material_lost))
        .unwrap_or_else(|| {
            if after < before {
                format!("Your chance to win goes from {before}% to {after}%.")
            } else {
                "There is a better one.".to_owned()
            }
        })
}

/// What the board shows of the cost: the answer, or the piece that hangs when that is worth more.
fn costs_on_the_board(fen: &Fen, pv: &[String], best: &[String]) -> Option<String> {
    let before = position(fen)?;
    let (played, rest) = pv.split_first()?;
    let mv = find_move(&before, played)?;
    let mover = before.turn();
    let voice = Voice::new(mover, Some(mover));
    let hangs = facts(&before, &mv, true)
        .into_iter()
        .filter_map(|f| match f {
            Fact::LeavesPiece { piece, owner, .. } if owner == mover => Some((value(piece), f)),
            _ => None,
        })
        .max_by_key(|(worth, _)| *worth);
    let why = because(&Lines {
        before: &before,
        played,
        rest,
        best,
    });
    let answered = match &why {
        Because::Answer {
            fact: Fact::Mates, ..
        } => true,
        Because::Answer {
            fact: Fact::Takes { piece, .. },
            ..
        } => hangs
            .as_ref()
            .is_none_or(|(worth, _)| value(*piece) >= *worth),
        // the other reasons name the better move, or a move that is no longer there
        Because::Answer { .. }
        | Because::Bait { .. }
        | Because::Loses { .. }
        | Because::Checked { .. } => hangs.is_none(),
        _ => false,
    };
    if answered {
        let names = plain::Moves {
            lead: "It",
            san: &san_of_move(&before, &mv),
            best: None,
        };
        return Some(plain::why(&why, &names, &voice, false));
    }
    let (_, hangs) = hangs?;
    Some(format!("It {}.", plain::fact_phrase(&voice, &hangs)))
}

fn said(fen: &Fen, pv: &[String], eval: Eval, best: Option<&[String]>) -> Option<Vec<Said>> {
    let before = position(fen)?;
    let (uci, rest) = pv.split_first()?;
    let mv = find_move(&before, uci)?;
    let after = play_uci(&before, uci)?;
    let mover = before.turn();
    let voice = Voice::new(mover, None);
    let san = san_of_move(&before, &mv);
    let first = facts(&before, &mv, true).into_iter().next();
    let reason = crate::why::why_move(fen, pv, mover_view(to_model(mover), eval), None)
        .into_iter()
        .find(|r| {
            // a reason that only repeats the fact is left out
            !matches!(
                (r, &first),
                (crate::why::Reason::Mates { .. }, Some(Fact::Mates))
                    | (
                        crate::why::Reason::WinsMaterial { .. },
                        Some(Fact::Takes { .. } | Fact::Fork { .. })
                    )
                    | (
                        crate::why::Reason::MakesThreat { .. },
                        Some(Fact::Threatens { .. } | Fact::Fork { .. })
                    )
            )
        });
    let mut out: Vec<Said> = first
        .as_ref()
        .map(|f| {
            (
                plain::fact_phrase(&voice, f),
                show::of_fact(&before, &mv, f),
            )
        })
        .or_else(|| {
            reason
                .as_ref()
                .map(|r| (plain::reason_part(r, &voice), None))
        })
        .map(|(did, show)| Said {
            text: format!("{san} {did}."),
            show,
            better: false,
        })
        .into_iter()
        .collect();
    let answer = rest
        .first()
        .and_then(|u| find_move(&after, u))
        .and_then(|reply| {
            let mates = after.clone().play(reply).is_ok_and(|p| p.is_checkmate());
            let takes = reply.capture().filter(|p| value(*p) >= 3);
            (mates || takes.is_some()).then(|| Said {
                text: plain::hover_answer(
                    words::color_name(!mover),
                    &san_of_move(&after, &reply),
                    takes,
                ),
                show: show::of_move(&after, Some(&mv), &reply),
                better: false,
            })
        });
    // why a weak move is weak: what follows it stands in for the answer
    if let Some(best) = best {
        let lines = Lines {
            before: &before,
            played: uci,
            rest,
            best,
        };
        let why = because(&lines);
        let names_better = matches!(
            why,
            Because::Misses { .. }
                | Because::Sooner { .. }
                | Because::CentreToo { .. }
                | Because::Counted(_)
        );
        if why != Because::Nothing {
            // it says itself what the move takes
            if matches!(why, Because::Bait { .. }) {
                out.clear();
            }
            let names = plain::Moves {
                lead: if out.is_empty() { &san } else { "It" },
                san: &san,
                best: None,
            };
            let text = plain::why(&why, &names, &voice, false);
            let show = show::of_because(&lines, &why);
            if names_better {
                out.extend(answer);
            }
            out.push(Said {
                text,
                show,
                better: names_better,
            });
            return Some(out);
        }
    }
    out.extend(answer);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grades::mover_chance;
    use crate::model::Color as C;

    fn strings(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn s10br_14_a_wrong_move_in_a_lesson_gets_one_reason_that_never_praises_it() {
        let told = |fen: &str, pv: &str, best: &str, drop: f64, lost| {
            let chances = (55.0, 55.0 - drop);
            why_not(
                &Fen(fen.into()),
                &strings(pv),
                &strings(best),
                chances,
                lost,
            )
        };
        // the Scotch Game after 3... exd4: 4. Nxd4 is the move
        let taken = "r1bqkbnr/pppp1ppp/2n5/8/3pP3/5N2/PPP2PPP/RNBQKB1R w KQkq - 0 4";
        let after = |pv, drop, lost| told(taken, pv, "f3d4 g8f6 d4c6 b7c6", drop, lost);
        assert_eq!(
            after("d1d4 c6d4 f3d4 g8f6", 47.5, 6),
            "It lets them play Nxd4, which takes the queen on d4."
        );
        // the piece hangs and the answer takes it: said once, with the answer
        assert_eq!(
            after("f1a6 b7a6 f3d4 c6d4 d1d4", 42.6, 3),
            "It lets them play bxa6, which takes the bishop on a6."
        );
        // nothing on the board to point at: what it costs, in the words of the map
        assert_eq!(
            after("h2h4 g8f6 e4e5 f6g4", 10.3, 0),
            "Your chance to win goes from 55% to 45%."
        );
        // 4... Nxd4: the knight has to be taken back
        let back = "r1bqkbnr/pppp1ppp/8/8/3nP3/8/PPP2PPP/RNBQKB1R w KQkq - 0 5";
        let after = |pv, drop, lost| told(back, pv, "d1d4 d8f6 e4e5 f6b6", drop, lost);
        assert_eq!(
            after("b1c3 g8f6 c1f4 d4e6", 45.6, 3),
            "It loses about a piece."
        );
        // the answer takes a pawn first; that the queen hangs says more
        assert_eq!(
            after("d1f3 d4c2 e1d1 c2a1", 54.5, 9),
            "It leaves your queen on f3 hanging."
        );
        // a move the engine's line wins two points with is still not the one, and is not praised
        let italian = "r1bqk1nr/pppp1ppp/2n5/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4";
        assert_eq!(
            told(
                italian,
                "b2b4 c5b4 c2c3 b4a5",
                "c2c3 g8f6 d2d4 e5d4",
                5.7,
                1
            ),
            "It lets them play Bxb4, which takes the pawn on b4."
        );
        // mate before everything else; where the number would not move, there is none
        let fool = "rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2";
        assert_eq!(
            told(fool, "g2g4 d8h4", "e2e4 g8f6", 60.0, 0),
            "It lets them play Qh4#, which gives checkmate."
        );
        assert_eq!(
            told(taken, "a2a3 g8f6", "f3d4 g8f6", 0.2, 0),
            "There is a better one."
        );
        // the better move is never named, whatever the lines are compared by
        assert!(!after("c1f4 d4e6 f4e3 g8f6", 48.0, 3).contains("Qxd4"));
    }

    /// One real move of game 200 (copied from the engine's stored rows): the position, the move,
    /// the best line, the line after the move, the scores in White's view, the grade and its rule.
    #[allow(clippy::too_many_arguments)]
    fn card(
        fen: &str,
        played: &str,
        best: &str,
        rest: &str,
        before: Eval,
        next: Eval,
        grade: Grade,
        rule: Rule,
        me: Option<C>,
    ) -> Vec<String> {
        let fen = Fen(fen.into());
        let color = if fen.white_to_move() {
            C::White
        } else {
            C::Black
        };
        let best_line = strings(best);
        let played_rest = strings(rest);
        let input = ExplainInput {
            fen_before: &fen,
            played,
            best_line: &best_line,
            played_rest: &played_rest,
            before,
            next,
            second: None,
            second_uci: None,
            grade,
            rule,
            chance_before: mover_chance(color, before),
            chance_after: mover_chance(color.other(), next.flip()),
            me,
            reason: None,
        };
        // the reason the card says: the real rules of Step 10an, with a medium-difficulty
        // position and no clock, so "silly", "only move" and "time trouble" are not in play
        let reason = derived_reason(&input);
        lines(&explain(&ExplainInput { reason, ..input }).expect("a card"))
    }

    /// The 10an reason of a move from its card input, for a position that is not easy, has no
    /// clock and has no only move.
    fn derived_reason(input: &ExplainInput<'_>) -> Option<MistakeReason> {
        let before = position(input.fen_before)?;
        let played = find_move(&before, input.played)?;
        let after = play_uci(&before, input.played)?;
        let reply = input.played_rest.first().cloned();
        let _ = after;
        crate::movefacts::reason(&crate::movefacts::ReasonInput {
            grade: input.grade,
            rule: input.rule,
            before: &before,
            played: &played,
            reply: reply.as_deref(),
            only_move: false,
            clock_share: None,
            difficulty: 2,
        })
    }

    fn game_200() -> [Vec<String>; 4] {
        let ng4 = card(
            "rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3",
            "f6g4",
            "h7h6 g5h4 b8c6 c2c3 g7g5 h4g3 d7d6",
            "g5d8 h7h5 d8c7 b8a6 c7f4 e6e5 h2h4 f7f6",
            Eval::Cp(-22),
            Eval::Cp(998),
            Grade::Blunder,
            Rule::Blunder,
            Some(C::Black),
        );
        let g3 = card(
            "r1bk3r/pppp1ppp/2n1p3/8/1b2P1Q1/2PP4/PP3PPP/RN2KBNR w KQ - 1 7",
            "g2g3",
            "c3b4 d7d6 g4d1 c6b4 a2a4 d6d5 g2g3 d5e4 d3e4 d8e7",
            "b4f8 d3d4 c6b8 d4d5 d8e8 d5e6 d7d6 g4d1 c8e6 f2f4 b8d7 f4f5 e6c4",
            Eval::Cp(1138),
            Eval::Cp(995),
            Grade::Excellent,
            Rule::Excellent,
            Some(C::White),
        );
        let nf4 = card(
            "N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22",
            "e2f4",
            "g7f6 f3e4 a1d1 b6b5 f6f4",
            "b6b5 g7f7 b5b4 f4e6 f3g2 e6f4 g2f3 f7d5 f3g4 d5e6 g4f3 e6c6 f3g4 h2h3 g4g5 c6g6",
            Eval::Mate(3),
            Eval::Mate(8),
            Grade::Miss,
            Rule::MissMate,
            Some(C::White),
        );
        let g5 = card(
            "N7/8/6p1/p2QPk2/1p1P1N2/6P1/PP3P1P/R4RK1 b - - 2 26",
            "g6g5",
            "b4b3 d5e6 f5e4 e6c6 e4d4 c6d5",
            "d5d7 f5e4 a1e1 e4f3 e1e3",
            Eval::Mate(3),
            Eval::Mate(3),
            Grade::Best,
            Rule::BestDefence,
            Some(C::Black),
        );
        [ng4, g3, nf4, g5]
    }

    #[test]
    fn s10z_golden_3_ng4_says_the_queen_can_be_taken_and_what_was_blocking() {
        assert_eq!(
            game_200()[0],
            [
                "Blunder: a serious error",
                "The game was level. Now you are losing.",
                "Your chance to win: 52% → 2%, score −0.2 → +10.0",
                "Why: Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8.",
                "Better: h6. It threatens your opponent's bishop on g5. Best play goes on like this:",
            ]
        );
    }

    #[test]
    fn s10ai_8_game_282_the_card_says_why_qd3_was_better() {
        // his game 282, ply 51 (a copy of the real data): 26...Qxe3+, a Blunder; Qd3 was best
        let lines = card(
            "4k1n1/2p2pp1/2P5/3p3p/3NpP2/2P1P1PP/rP2q1B1/1rB2RK1 b - - 2 26",
            "e2e3",
            "e2d3 g1h1 d3a6 f1e1 a6a4 g2f1 e8d8 f1e2 a4a8 h1g2",
            "c1e3 b1b2 f1f2 b2f2 e3f2 g8e7 g2f1 g7g6 g3g4 h5g4 h3g4 a2a5 f1e2 a5c5",
            Eval::Cp(-877),
            Eval::Cp(60),
            Grade::Blunder,
            Rule::Blunder,
            Some(C::Black),
        );
        assert_eq!(
            lines,
            [
                "Blunder: a serious error",
                "You were winning. Now you are slightly worse.",
                "Your chance to win: 96% → 44%, score −8.8 → +0.6",
                "Why: Qxe3+ takes the pawn on e3, but your opponent takes back with Bxe3: that costs your queen.",
                "Better: Qd3. It forks their rook on f1 and knight on d4. Best play goes on like this:",
            ]
        );
    }

    #[test]
    fn b145_what_the_played_move_wins_too_is_not_a_reason_for_the_better_move() {
        // his report (Step 10ai, 20.cxd4): "Better was Qxd4, winning the bishop", though cxd4
        // took the bishop back too. Hand-made: the pawn and the queen can both take the bishop.
        let lines = card(
            "6k1/5ppp/8/8/3b4/2P5/5PPP/3Q2K1 w - - 0 1",
            "c3d4",
            "d1d4 f7f6",
            "f7f6 g1f1",
            Eval::Cp(900),
            Eval::Cp(300),
            Grade::Mistake,
            Rule::Mistake,
            Some(C::White),
        );
        assert_eq!(
            lines[1..],
            [
                "You were winning, and you still are.",
                "Your chance to win: 96% → 75%, score +9.0 → +3.0",
                "Why: No single reason stands out: the engine likes Qxd4 better than cxd4.",
                // not "Best play wins you a piece:", which cxd4 did too
                "Better: Qxd4. Best play goes on like this:",
            ]
        );
    }

    #[test]
    fn b145_the_faster_mate_is_still_said_when_both_moves_take_the_piece() {
        // his game 8, 22. gxf5 (Excellent): "Better was exf5: a forced mate in 6." is true and is
        // not something the played capture does
        let lines = card(
            "6k1/5ppp/8/8/3b4/2P5/5PPP/3Q2K1 w - - 0 1",
            "c3d4",
            "d1d4 f7f6",
            "f7f6 g1f1",
            Eval::Mate(6),
            Eval::Cp(900),
            Grade::Excellent,
            Rule::Excellent,
            Some(C::White),
        );
        assert_eq!(
            lines[2..],
            [
                "Your chance to win: 100% → 96%, score mate in 6 → +9.0",
                "cxd4 takes the bishop on d4.",
                "Better: Qxd4, checkmate in 6 moves whatever they play.",
            ]
        );
    }

    #[test]
    fn b145_a_capture_that_gives_the_piece_back_does_not_win_it_too() {
        // the bishop on d4 is defended: cxd4 wins it for a pawn, Qxd4 loses the queen for it
        let lines = card(
            "6k1/5ppp/8/4p3/3b4/2P5/5PPP/3Q2K1 w - - 0 1",
            "d1d4",
            "c3d4 e5d4 d1d4",
            "e5d4 c3d4",
            Eval::Cp(500),
            Eval::Cp(-300),
            Grade::Blunder,
            Rule::Blunder,
            Some(C::White),
        );
        assert!(
            lines[4].starts_with("Better: cxd4. It wins their bishop on d4."),
            "{lines:?}"
        );
    }

    #[test]
    fn b145_a_fork_the_played_move_makes_too_is_not_a_reason() {
        // the knight forks the rooks from d6 as the played move or the best one: one knight,
        // two ways there is not possible, so two knights, both landing on d6
        let lines = card(
            "6k1/1r3r2/8/1N3N2/8/8/6PP/6K1 w - - 0 1",
            "f5d6",
            "b5d6 b7b6",
            "b7d7 g1f1",
            Eval::Cp(300),
            Eval::Cp(-100),
            Grade::Mistake,
            Rule::Mistake,
            Some(C::White),
        );
        assert!(!lines.iter().any(|l| l.contains("forking")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("threatens")), "{lines:?}");
    }

    #[test]
    fn b145_also_done_matches_a_mate_with_a_mate_and_a_win_on_the_same_square_only() {
        // pins the two mutants the Batch 5 run missed (explain.rs:609 and :620)
        let takes = |square: Square, net: i32| Fact::Takes {
            piece: Role::Bishop,
            square,
            for_role: None,
            net,
        };
        // the played move gives mate too: the better move's mate is no reason
        assert!(also_done(&Fact::Mates, &[Fact::Mates]));
        assert!(!also_done(&Fact::Mates, &[Fact::Check]));
        // the same piece on the same square, won by the played move too
        assert!(also_done(&takes(Square::D4, 3), &[takes(Square::D4, 3)]));
        // another square: not the same piece, even though that capture wins
        assert!(!also_done(&takes(Square::D4, 3), &[takes(Square::E5, 3)]));
        // the same square but only a trade (net 1): the played move did not win it
        assert!(!also_done(&takes(Square::D4, 3), &[takes(Square::D4, 1)]));
        // a fork is done too only when the played move forks the same two pieces (explain.rs:620)
        let fork = |first: Square, second: Square| Fact::Fork {
            piece: Role::Knight,
            first: (Role::Rook, first),
            second: (Role::Rook, second),
        };
        assert!(also_done(
            &fork(Square::B7, Square::F7),
            &[fork(Square::B7, Square::F7)]
        ));
        assert!(also_done(
            &fork(Square::B7, Square::F7),
            &[fork(Square::F7, Square::B7)]
        ));
        // one of the two is the same, the other is not: a different fork
        assert!(!also_done(
            &fork(Square::B7, Square::F7),
            &[fork(Square::B7, Square::H7)]
        ));
        assert!(!also_done(
            &fork(Square::B7, Square::F7),
            &[fork(Square::A7, Square::F7)]
        ));
    }

    /// `better_reasons` on the b145 position (c3xd4 played, Qxd4 better) with the grade and rule given.
    fn reasons_for(grade: Grade, rule: Rule) -> usize {
        let fen = Fen("6k1/5ppp/8/8/3b4/2P5/5PPP/3Q2K1 w - - 0 1".into());
        let best_line = strings("d1d4 f7f6");
        let played_rest = strings("f7f6 g1f1");
        let (before, next) = (Eval::Cp(900), Eval::Cp(300));
        let input = ExplainInput {
            fen_before: &fen,
            played: "c3d4",
            best_line: &best_line,
            played_rest: &played_rest,
            before,
            next,
            second: None,
            second_uci: None,
            grade,
            rule,
            chance_before: mover_chance(C::White, before),
            chance_after: mover_chance(C::Black, next.flip()),
            me: Some(C::White),
            reason: None,
        };
        better_reasons(&input).len()
    }

    #[test]
    fn s10ai_mutants_better_reasons_only_for_a_weak_move_and_never_on_a_mate_card() {
        // pins the `||` of the early return (explain.rs:638): the position gives a reason ...
        assert!(reasons_for(Grade::Mistake, Rule::Mistake) >= 1);
        // ... but not for a move that is not weak ...
        assert_eq!(reasons_for(Grade::Good, Rule::Good), 0);
        assert_eq!(reasons_for(Grade::Excellent, Rule::Excellent), 0);
        // ... and not on the two mate cards, which keep their own line
        assert_eq!(reasons_for(Grade::Miss, Rule::MissMate), 0);
        assert_eq!(reasons_for(Grade::Inaccuracy, Rule::InaccuracyMate), 0);
    }

    #[test]
    fn s10ai_mutants_why_game_gives_one_list_per_move_and_none_when_not_analysed() {
        use crate::grades::grade_game_with;
        use crate::model::{Ply, PlyEval};
        use crate::winchance::GradeThresholds;
        let start = Fen(crate::model::START_FEN.into());
        let after_e4 = start.after_uci("e2e4").unwrap();
        let plies = vec![
            Ply {
                san: "e4".into(),
                uci: "e2e4".into(),
                fen_before: start.clone(),
                clock_ms: None,
            },
            Ply {
                san: "e5".into(),
                uci: "e7e5".into(),
                fen_before: after_e4,
                clock_ms: None,
            },
        ];
        let mut rows: Vec<PlyEval> = [0, 0, 900]
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval::bare(i as u32, Eval::Cp(*cp)))
            .collect();
        rows[0].best_uci = Some("e2e4".into());
        rows[0].pv = strings("e2e4 e7e5");
        rows[1].best_uci = Some("c7c5".into());
        rows[1].pv = strings("c7c5 g1f3");
        let seconds = vec![None; 3];
        let graded = grade_game_with(
            &rows,
            &plies,
            C::White,
            &seconds,
            &GradeThresholds::default(),
        );
        // one list per ply: two, not none and not one (explain.rs:972)
        let why = why_game(&rows, &plies, &graded);
        assert_eq!(why.len(), 2, "{why:?}");
        // the best first move needs no reason for a better one
        assert!(why[0].is_empty(), "{:?}", why[0]);
        // the same lists as `better_reasons` gives for the same input
        for (i, list) in why.iter().enumerate() {
            let input = input_at(&rows, &plies, &graded, &[], i, None).expect("an input");
            assert_eq!(list.len(), better_reasons(&input).len(), "ply {i}");
        }
        // not fully analysed: no lists
        assert!(why_game(&rows[..2], &plies, &graded).is_empty());
        assert!(why_game(&rows, &[], &graded).is_empty());
    }

    #[test]
    fn b149_a_forked_piece_is_not_named_again_as_a_threat() {
        // his data: 113 cards said "forking the rook ... and the bishop: it threatens the rook"
        let lines = card(
            "6k1/1r3r2/8/1N6/8/8/6PP/6K1 w - - 0 1",
            "g2g3",
            "b5d6 b7b6",
            "b7d7 g1f1",
            Eval::Cp(300),
            Eval::Cp(-100),
            Grade::Mistake,
            Rule::Mistake,
            Some(C::White),
        );
        assert_eq!(
            lines[4],
            "Better: Nd6. It forks their rook on b7 and rook on f7. Best play goes on like this:",
            "{lines:?}"
        );
    }

    #[test]
    fn s10z_golden_7_g3_names_the_better_move_and_what_it_wins() {
        assert_eq!(
            game_200()[1],
            [
                "Excellent: almost as good as the best",
                "You were winning, and you still are.",
                "Your chance to win: 99% → 98%, score +11.4 → +10.0",
            ]
        );
    }

    #[test]
    fn s10z_golden_22_nf4_names_the_missed_mate_with_its_line() {
        assert_eq!(
            game_200()[2],
            [
                "Miss: a chance that was not taken",
                "You were winning, and you still are.",
                "Your chance to win: stays 100%, score mate in 3 → mate in 8",
                "Why: Nf4 still wins, but the mate now takes 8 moves, not 3.",
                "Better: Qf6+, checkmate in 3 moves whatever they play:",
            ]
        );
    }

    #[test]
    fn s10z_golden_26_g5_says_the_longest_defence() {
        assert_eq!(
            game_200()[3],
            [
                "Best: the engine's choice",
                "You were losing, and you still are.",
                "Your chance to win: stays 0%, score they mate in 3",
                "g5 holds out longest: your opponent still needs all 3 moves.",
            ]
        );
    }

    fn pos(fen: &str) -> Chess {
        position(&Fen(fen.into())).expect("a legal position")
    }

    fn facts_of(fen: &str, uci: &str, weak: bool) -> Vec<Fact> {
        let p = pos(fen);
        let mv = find_move(&p, uci).expect("a legal move");
        facts(&p, &mv, weak)
    }

    #[test]
    fn s10z_fact_fork_a_knight_attacks_the_king_and_a_rook() {
        let f = facts_of("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1", "d5c7", false);
        assert!(
            f.iter().any(|x| matches!(
                x,
                Fact::Fork {
                    piece: Role::Knight,
                    first: (Role::King, _),
                    second: (Role::Rook, _)
                }
            )),
            "{f:?}"
        );
        assert!(f.contains(&Fact::Check));
        assert_eq!(
            plain::fact_phrase(&Voice::new(Color::White, None), &f[0]),
            "forks the king on e8 and the rook on a8"
        );
    }

    #[test]
    fn s10z_fact_a_fork_by_a_piece_that_can_be_taken_for_free_is_not_claimed() {
        // the knight lands on c7 where the queen on d8 takes it for nothing
        let f = facts_of("r2qk3/8/8/3N4/8/8/8/4K3 w - - 0 1", "d5c7", false);
        assert!(!f.iter().any(|x| matches!(x, Fact::Fork { .. })), "{f:?}");
    }

    #[test]
    fn s10z_fact_leaves_a_piece_to_be_taken_names_it_without_blocking() {
        // the rook was already attacked, and the move does nothing about it: said for a weak move
        let f = facts_of("4k3/8/8/8/6b1/8/8/3RK3 w - - 0 1", "e1f2", true);
        let leaves = f
            .iter()
            .find(|x| matches!(x, Fact::LeavesPiece { .. }))
            .expect("a fact");
        let said = |me| plain::fact_phrase(&Voice::new(Color::White, me), leaves);
        assert_eq!(said(Some(Color::White)), "leaves your rook on d1 hanging");
        assert_eq!(
            said(Some(Color::Black)),
            "leaves your opponent's rook on d1 hanging"
        );
        assert_eq!(said(None), "leaves White's rook on d1 hanging");
    }

    #[test]
    fn s10z_a_piece_that_was_already_hanging_is_not_left_by_a_good_move() {
        // the same position and move, but the move is not weak: the rook was hanging before it
        let f = facts_of("4k3/8/8/8/6b1/8/8/3RK3 w - - 0 1", "e1f2", false);
        assert!(
            !f.iter().any(|x| matches!(x, Fact::LeavesPiece { .. })),
            "{f:?}"
        );
    }

    #[test]
    fn s10z_a_mutual_attack_where_the_other_side_moves_first_is_no_threat() {
        // the queen steps to a square where it attacks the other queen, which simply takes it
        let f = facts_of("3qk3/8/8/8/8/8/8/3QK3 w - - 0 1", "d1d4", false);
        assert!(
            !f.iter().any(|x| matches!(x, Fact::Threatens { .. })),
            "{f:?}"
        );
    }

    #[test]
    fn s10z_review_regressions_found_on_the_real_cards() {
        // a trade of queens is not "winning" a queen
        let trade = Fact::Takes {
            piece: Role::Queen,
            square: Square::G6,
            for_role: Some(Role::Queen),
            net: 0,
        };
        assert!(!is_win(&trade));
        // a fork says its two pieces once; no "threatens" on top of it
        let f = facts_of("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1", "d5c7", false);
        assert!(
            !f.iter().any(|x| matches!(x, Fact::Threatens { .. })),
            "{f:?}"
        );
        // a recapture is said by "takes ... for a ...", not again as "leaves ... to be taken"
        let before = Fen("rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3".into());
        let after_ng4 = before.after_uci("f6g4").unwrap();
        let f = facts_of(&after_ng4.0, "g5d8", false);
        assert_eq!(
            f,
            vec![Fact::Takes {
                piece: Role::Queen,
                square: Square::D8,
                for_role: Some(Role::Bishop),
                net: 6
            }]
        );
        // the move that ends the game
        let mate = |me| {
            card(
                "4k3/1R6/8/8/8/8/8/R3K3 w - - 0 1",
                "a1a8",
                "a1a8",
                "",
                Eval::Mate(2),
                Eval::Mate(0),
                Grade::Best,
                Rule::BestMate,
                me,
            )
        };
        assert_eq!(
            mate(Some(C::White))[1..],
            [
                "Checkmate: you won.",
                "Your chance to win: stays 100%, score mate in 2 → checkmate",
                "Ra8# gives checkmate."
            ]
        );
        assert_eq!(mate(None)[1], "Checkmate: White won.");
    }

    /// The map's sentences about a candidate that is not weak, as one text.
    fn map_fact(fen: &Fen, pv: &[String], eval: Eval) -> Option<String> {
        let said = map_said(fen, pv, eval, None);
        let texts: Vec<&str> = said.iter().map(|s| s.text.as_str()).collect();
        (!texts.is_empty()).then(|| texts.join(" "))
    }

    #[test]
    fn s10z_map_fact_says_what_a_candidate_does_and_the_answer() {
        let before = Fen("rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3".into());
        let fen = before.after_uci("f6g4").unwrap();
        let pv = strings("g5d8 e8d8");
        assert_eq!(
            map_fact(&fen, &pv, Eval::Cp(600)).as_deref(),
            Some("Bxd8 takes the queen on d8 for a bishop. Black answers Kxd8, taking the bishop.")
        );
        // a quiet move with a quiet answer has nothing worth saying
        let start = Fen(crate::model::START_FEN.into());
        assert_eq!(map_fact(&start, &strings("g1f3 d7d5"), Eval::Cp(20)), None);
    }

    #[test]
    fn s10ai_11_the_map_hover_says_the_cards_words_for_a_quiet_candidate() {
        // game 282, ply 51: Qd3 is quiet, so the hover says why in the card's words
        let fen = Fen("4k1n1/2p2pp1/2P5/3p3p/3NpP2/2P1P1PP/rP2q1B1/1rB2RK1 b - - 2 26".into());
        let pv = strings("e2d3 g1h1 d3a6");
        let hover = map_fact(&fen, &pv, Eval::Cp(-877)).expect("a hover");
        // the 10z fact first (Qd3 attacks the rook and the knight), then the card's reason
        assert_eq!(hover, "Qd3 forks the rook on f1 and the knight on d4.");
        // a candidate with no fact says its first reason in the card's words
        let quiet = Fen("4k3/8/8/2p5/3Q4/8/8/4K3 w - - 0 1".into());
        assert_eq!(
            map_fact(&quiet, &strings("d4d3 e8e7"), Eval::Cp(0)).as_deref(),
            Some("Qd3 moves White's queen on d4 out of attack.")
        );
        // a mate the move itself gives is said once, not again as "forces mate in 1"
        let fen = Fen("6k1/5ppp/8/8/8/8/5PPP/3RR1K1 w - - 0 1".into());
        assert_eq!(
            map_fact(&fen, &strings("d1d8"), Eval::Mate(1)).as_deref(),
            Some("Rd8# gives checkmate.")
        );
    }

    #[test]
    fn s10bq_4_a_weak_move_of_the_map_says_why_it_is_weak() {
        let fen = Fen("rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3".into());
        let pv = strings("f6e5 d1h5 g7g6 h5e5 d8e7 e5h8 d7d5 h8g8");
        let best = strings("d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2");
        let texts = |said: Vec<Said>| -> Vec<(String, bool)> {
            said.into_iter().map(|s| (s.text, s.better)).collect()
        };
        assert_eq!(
            texts(map_said(&fen, &pv, Eval::Cp(402), Some(&best))),
            [(
                "fxe5 takes the knight, but then Black loses a pawn and a rook.".to_owned(),
                false
            )]
        );
        // the same move without the engine's line, as for a move that is not weak: what it does only
        assert_eq!(
            texts(map_said(&fen, &pv, Eval::Cp(402), None))[0].0,
            "fxe5 takes the knight on e5."
        );
        // a sentence that names the better move says so, and a game in progress leaves it out
        let before = Fen("4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1".into());
        let quiet = map_said(
            &before,
            &strings("e1e2 e8e7 e2e3"),
            Eval::Cp(0),
            Some(&strings("d1d5 e8e7 e1e2")),
        );
        let last = quiet.last().expect("a reason");
        assert!(
            last.text.contains("misses Rxd5, which wins"),
            "{}",
            last.text
        );
        assert!(last.better);
        assert!(last.show.is_some());
    }

    #[test]
    fn s10z_fact_check_and_mate() {
        let check = facts_of("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "a1a8", false);
        assert!(check.contains(&Fact::Check), "{check:?}");
        let mate = facts_of("4k3/1R6/8/8/8/8/8/R3K3 w - - 0 1", "a1a8", false);
        assert_eq!(mate, vec![Fact::Mates]);
        assert_eq!(
            plain::fact_phrase(&Voice::new(Color::White, None), &mate[0]),
            "gives checkmate"
        );
    }

    #[test]
    fn s10z_fact_a_capture_that_costs_the_capturing_pawn_says_for_a_pawn() {
        let f = facts_of(
            "r1bk3r/pppp1ppp/2n1p3/8/1b2P1Q1/2PP4/PP3PPP/RN2KBNR w KQ - 1 7",
            "c3b4",
            false,
        );
        assert_eq!(
            f[0],
            Fact::Takes {
                piece: Role::Bishop,
                square: Square::B4,
                for_role: Some(Role::Pawn),
                net: 2
            }
        );
    }

    #[test]
    fn s10z_fact_castles_and_promotes() {
        let c = facts_of("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1", false);
        assert!(c.contains(&Fact::Castles { kingside: true }), "{c:?}");
        let q = facts_of("8/P3k3/8/8/8/8/8/4K3 w - - 0 1", "a7a8q", false);
        assert!(q.contains(&Fact::Promotes { to: Role::Queen }), "{q:?}");
    }

    #[test]
    fn s10z_a_quiet_best_move_has_a_short_card_with_no_made_up_facts() {
        let lines = card(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "g1f3",
            "g1f3 d7d5 d2d4",
            "d7d5 d2d4 g8f6",
            Eval::Cp(20),
            Eval::Cp(-20),
            Grade::Best,
            Rule::BestMove,
            Some(C::White),
        );
        assert_eq!(lines[0], "Best: the engine's choice");
        // the first line, the numbers and why they moved: nothing of the board
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[3].contains("saw further"), "{lines:?}");
    }

    #[test]
    fn s10z_no_fact_claims_a_gain_the_static_exchange_denies() {
        // a queen takes a pawn that a pawn guards: nothing is "taken" worth saying
        let f = facts_of("4k3/8/4p3/3p4/8/8/8/3QK3 w - - 0 1", "d1d5", false);
        assert!(!f.iter().any(|x| matches!(x, Fact::Takes { .. })), "{f:?}");
        // and for every legal move of several positions the facts agree with the exchange
        let fens = [
            "rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3",
            "r1bk3r/pppp1ppp/2n1p3/8/1b2P1Q1/2PP4/PP3PPP/RN2KBNR w KQ - 1 7",
            "N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22",
            "N7/8/6p1/p2QPk2/1p1P1N2/6P1/PP3P1P/R4RK1 b - - 2 26",
            "r2qk3/8/8/3N4/8/8/8/4K3 w - - 0 1",
        ];
        for fen in fens {
            let p = pos(fen);
            for mv in p.legal_moves() {
                for weak in [false, true] {
                    for fact in facts(&p, &mv, weak) {
                        match fact {
                            Fact::Takes {
                                piece, for_role, ..
                            } => {
                                let net = exchange(&p, &mv);
                                assert!(
                                    net > 0 || value(piece) >= 3,
                                    "{fen} {mv}: takes {piece:?} but nets {net}"
                                );
                                if for_role.is_none() {
                                    assert!(
                                        net >= value(piece),
                                        "{fen} {mv}: no 'for a ...' but nets {net}"
                                    );
                                }
                            }
                            Fact::LeavesPiece { piece, .. } => {
                                assert!(value(piece) >= 3, "{fen} {mv}");
                                let after = p.clone().play(mv).expect("legal");
                                assert!(
                                    best_capture_move(&after, 2).is_some(),
                                    "{fen} {mv}: nothing wins 2"
                                );
                            }
                            Fact::Threatens { piece, .. } => {
                                assert!(value(piece) >= 2, "{fen} {mv}")
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn s10z_describe_and_verdict_words() {
        assert_eq!(
            words::verdict(Grade::Miss),
            "Miss: a chance that was not taken"
        );
        assert_eq!(words::color_name(Color::Black), "Black");
        assert_eq!(words::role_name(Role::Knight), "knight");
    }

    #[test]
    fn s10z_a_bad_position_or_move_gives_no_card() {
        let fen = Fen("not a fen".into());
        let input = ExplainInput {
            fen_before: &fen,
            played: "e2e4",
            best_line: &[],
            played_rest: &[],
            before: Eval::Cp(0),
            next: Eval::Cp(0),
            second: None,
            second_uci: None,
            grade: Grade::Good,
            rule: Rule::Good,
            chance_before: 50.0,
            chance_after: 50.0,
            me: None,
            reason: None,
        };
        assert!(explain(&input).is_none());
        let start = Fen(crate::model::START_FEN.into());
        assert!(
            explain(&ExplainInput {
                fen_before: &start,
                played: "e2e5",
                ..input
            })
            .is_none()
        );
    }

    // ---- tests written from the missed mutants of the Batch 3 checkpoint ----

    #[test]
    fn s10z_mutants_a_win_is_a_mate_a_fork_or_a_capture_that_nets_two() {
        assert!(is_win(&Fact::Mates));
        let fork = Fact::Fork {
            piece: Role::Knight,
            first: (Role::Queen, Square::E8),
            second: (Role::Rook, Square::A8),
        };
        assert!(is_win(&fork));
        assert!(!is_win(&Fact::Check));
        let takes = |net| Fact::Takes {
            piece: Role::Bishop,
            square: Square::D2,
            for_role: None,
            net,
        };
        assert!(is_win(&takes(2)));
        assert!(!is_win(&takes(1)));
    }

    #[test]
    fn s10z_mutants_mate_helpers_and_weakness() {
        assert_eq!(wins_in(Eval::Mate(1)), Some(1));
        assert_eq!(wins_in(Eval::Mate(0)), None);
        assert_eq!(wins_in(Eval::Mate(-2)), None);
        assert_eq!(wins_in(Eval::Cp(900)), None);
        assert_eq!(mated_in(Eval::Mate(0)), Some(1));
        assert_eq!(mated_in(Eval::Mate(-3)), Some(3));
        assert_eq!(mated_in(Eval::Mate(1)), None);
        assert_eq!(mated_in(Eval::Cp(-900)), None);
        for g in Grade::ALL {
            let weak = matches!(
                g,
                Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
            );
            assert_eq!(is_weak(g), weak, "{g:?}");
        }
    }

    #[test]
    fn s10z_mutants_an_en_passant_capture_names_the_pawn_it_takes() {
        // white pawn e5 takes the pawn that just moved to d5, standing on d5 and not on d6
        let f = facts_of("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6", false);
        assert_eq!(
            f,
            vec![Fact::Takes {
                piece: Role::Pawn,
                square: Square::D5,
                for_role: None,
                net: 1
            }]
        );
        assert_eq!(
            taken_square(&find_move(&pos("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1"), "e5e6").unwrap()),
            Square::E6
        );
    }

    #[test]
    fn s10z_mutants_takes_is_said_only_when_the_exchange_or_the_piece_is_worth_it() {
        // a pawn takes a pawn that a pawn guards: an even trade, nothing worth saying
        let trade = facts_of("4k3/8/2p5/1p6/2P5/8/8/4K3 w - - 0 1", "c4b5", false);
        assert!(
            !trade.iter().any(|x| matches!(x, Fact::Takes { .. })),
            "{trade:?}"
        );
        // a queen takes a knight that a pawn guards: a bad trade, but a knight is taken: said, for a queen
        let dear = facts_of("4k3/8/4p3/3n4/8/8/8/3QK3 w - - 0 1", "d1d5", false);
        assert_eq!(
            dear,
            vec![Fact::Takes {
                piece: Role::Knight,
                square: Square::D5,
                for_role: Some(Role::Queen),
                net: -6
            }]
        );
        // a free knight: no "for a ..."
        let free = facts_of("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1", "d1d5", false);
        assert_eq!(
            free,
            vec![Fact::Takes {
                piece: Role::Knight,
                square: Square::D5,
                for_role: None,
                net: 3
            }]
        );
    }

    #[test]
    fn s10z_mutants_a_fork_is_not_also_a_threat_and_needs_two_targets() {
        // a knight lands where it attacks the queen on e8 and the rook on a8 and nothing takes it
        let f = facts_of("r3q1k1/8/8/3N4/8/8/8/7K w - - 0 1", "d5c7", false);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            matches!(
                f[0],
                Fact::Fork {
                    piece: Role::Knight,
                    first: (Role::Queen, _),
                    second: (Role::Rook, _)
                }
            ),
            "{f:?}"
        );
        // one target is no fork
        let one = facts_of("4q1k1/8/8/3N4/8/8/8/7K w - - 0 1", "d5c7", false);
        assert!(
            !one.iter().any(|x| matches!(x, Fact::Fork { .. })),
            "{one:?}"
        );
        // the pieces attacked must be worth 3 or more: a knight that attacks a pawn and a rook is not a fork
        let small = facts_of("r5k1/8/4p3/3N4/8/8/8/7K w - - 0 1", "d5c7", false);
        assert!(
            !small.iter().any(|x| matches!(x, Fact::Fork { .. })),
            "{small:?}"
        );
    }

    #[test]
    fn s10z_mutants_a_threat_is_said_for_a_new_attack_on_a_piece_worth_it() {
        // the bishop steps to a square where it attacks an undefended rook
        let f = facts_of("4k3/8/8/7r/4B3/8/8/4K3 w - - 0 1", "e4f3", false);
        assert!(
            f.contains(&Fact::Threatens {
                piece: Role::Rook,
                square: Square::H5
            }),
            "{f:?}"
        );
        // a pawn worth under 2 is no threat
        let pawn = facts_of("4k3/8/8/7p/4B3/8/8/4K3 w - - 0 1", "e4f3", false);
        assert!(
            !pawn.iter().any(|x| matches!(x, Fact::Threatens { .. })),
            "{pawn:?}"
        );
    }

    #[test]
    fn s10z_mutants_castling_says_which_side() {
        let long = facts_of("4k3/8/8/8/8/8/8/R3K3 w Q - 0 1", "e1c1", false);
        assert!(
            long.contains(&Fact::Castles { kingside: false }),
            "{long:?}"
        );
        let short = facts_of("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1", false);
        assert!(
            short.contains(&Fact::Castles { kingside: true }),
            "{short:?}"
        );
        assert_eq!(
            plain::fact_phrase(&Voice::new(Color::White, None), &long[0]),
            "castles queenside"
        );
    }

    #[test]
    fn s10z_mutants_already_capturable_needs_a_capture_of_that_square_worth_two() {
        // the rook can take the free bishop on d5: worth 3
        let p = pos("4k3/8/8/3b4/8/8/8/3RK3 w - - 0 1");
        assert!(already_capturable(&p, Square::D5));
        // a capture exists, but not of that square
        assert!(!already_capturable(&p, Square::A1));
        assert!(!already_capturable(&p, Square::E8));
        // a guarded bishop: the rook would lose the exchange
        let guarded = pos("4k3/8/4p3/3b4/8/8/8/3RK3 w - - 0 1");
        assert!(!already_capturable(&guarded, Square::D5));
    }

    #[test]
    fn s10z_mutants_a_knight_left_hanging_is_said_and_the_moved_piece_itself_can_hang() {
        // a knight (worth 3) is the smallest piece that is "left to be taken"
        let f = facts_of("4k3/8/8/8/6b1/8/8/3N3K w - - 0 1", "h1h2", true);
        assert!(
            f.iter().any(|x| matches!(
                x,
                Fact::LeavesPiece {
                    piece: Role::Knight,
                    square: Square::D1,
                    ..
                }
            )),
            "{f:?}"
        );
        // a rook that steps onto a square a pawn guards hangs itself: not a capture, so it is said
        let g = facts_of("4k3/8/4p3/8/8/8/8/3RK3 w - - 0 1", "d1d5", false);
        assert!(
            g.iter().any(|x| matches!(
                x,
                Fact::LeavesPiece {
                    piece: Role::Rook,
                    square: Square::D5,
                    ..
                }
            )),
            "{g:?}"
        );
        // a capture that is taken back is said by "takes ... for a ...", not again as "leaves"
        let h = facts_of("4k3/8/4p3/3n4/8/8/8/3QK3 w - - 0 1", "d1d5", false);
        assert!(
            !h.iter().any(|x| matches!(x, Fact::LeavesPiece { .. })),
            "{h:?}"
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn manual(
        fen: &str,
        played: &str,
        best: &str,
        rest: &str,
        before: Eval,
        next: Eval,
        grade: Grade,
        rule: Rule,
        second: Option<(Eval, &str)>,
    ) -> Vec<String> {
        manual_as(
            Some(C::White),
            fen,
            played,
            best,
            rest,
            before,
            next,
            grade,
            rule,
            second,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn manual_as(
        me: Option<C>,
        fen: &str,
        played: &str,
        best: &str,
        rest: &str,
        before: Eval,
        next: Eval,
        grade: Grade,
        rule: Rule,
        second: Option<(Eval, &str)>,
    ) -> Vec<String> {
        let fen = Fen(fen.into());
        let color = if fen.white_to_move() {
            C::White
        } else {
            C::Black
        };
        let best_line = strings(best);
        let played_rest = strings(rest);
        let input = ExplainInput {
            fen_before: &fen,
            played,
            best_line: &best_line,
            played_rest: &played_rest,
            before,
            next,
            second: second.map(|(e, _)| e),
            second_uci: second.map(|(_, u)| u),
            grade,
            rule,
            chance_before: mover_chance(color, before),
            chance_after: if best_line.first().map(String::as_str) == Some(played) {
                mover_chance(color, before)
            } else {
                mover_chance(color.other(), next.flip())
            },
            me,
            reason: None,
        };
        let reason = derived_reason(&input);
        lines(&explain(&ExplainInput { reason, ..input }).expect("a card"))
    }

    #[test]
    fn s10z_mutants_a_played_runner_up_is_scored_by_its_own_search() {
        let fen = "N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22";
        let best = "g7f6 f3e4 a1d1 b6b5 f6f4";
        let rest = "b6b5 g7f7 b5b4";
        let card = |next| {
            manual(
                fen,
                "e2f4",
                best,
                rest,
                Eval::Mate(3),
                next,
                Grade::Miss,
                Rule::MissMate,
                Some((Eval::Cp(300), "e2f4")),
            )
        };
        assert_eq!(
            card(Eval::Cp(310))[3],
            "Why: Nf4 lets a forced checkmate go."
        );
        // the runner-up's own search kept no mate, the next position's has one: the card prints that
        // one, so its sentence speaks of it too (Step 10br)
        let own = card(Eval::Mate(8));
        assert!(own[2].ends_with("score mate in 3 → mate in 8"), "{own:?}");
        assert_eq!(
            own[3],
            "Why: Nf4 still wins, but the mate now takes 8 moves, not 3."
        );
        // and one that is no slower was not let go at all
        let fast = card(Eval::Mate(2));
        assert!(
            fast.iter()
                .all(|l| !l.contains("lets a forced") && !l.contains("now takes")),
            "{fast:?}"
        );
        // the runner-up is another move: the next position's score is used (a mate in 9 from before)
        let other = manual(
            fen,
            "e2f4",
            best,
            rest,
            Eval::Mate(3),
            Eval::Mate(8),
            Grade::Miss,
            Rule::MissMate,
            Some((Eval::Cp(300), "g7f7")),
        );
        assert_eq!(other[3], own[3]);
        // both say the mate that was there as the reason the first move was better
        let better = "Better: Qf6+, checkmate in 3 moves whatever they play:";
        assert_eq!(own[4], better);
        assert_eq!(other[4], better);
    }

    #[test]
    fn s10av_the_missed_mate_says_the_first_move_and_the_length_of_the_mate() {
        // a mate in 3 is named by its length and its first move; the line stays in the review
        let start = crate::model::START_FEN;
        let best = "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 d2d3 f8c5";
        let card = manual(
            start,
            "d2d3",
            best,
            "e7e5",
            Eval::Mate(3),
            Eval::Mate(8),
            Grade::Miss,
            Rule::MissMate,
            None,
        );
        assert!(card[2].ends_with("score mate in 3 → mate in 8"), "{card:?}");
        // the saved line does not end in mate, so it is only its start
        assert_eq!(
            card[4],
            "Better: e4, checkmate in 3 moves whatever they play. It starts like this:"
        );
    }

    #[test]
    fn s10z_mutants_the_side_is_named_as_you_only_for_your_own_moves() {
        let mate = "4k3/1R6/8/8/8/8/8/R3K3 w - - 0 1";
        let say = |me, rule, grade, before| {
            manual_as(
                me,
                mate,
                "a1a8",
                "a1a8",
                "",
                before,
                Eval::Mate(0),
                grade,
                rule,
                None,
            )
        };
        assert_eq!(
            say(Some(C::White), Rule::BestMate, Grade::Best, Eval::Mate(2))[1],
            "Checkmate: you won."
        );
        assert_eq!(
            say(Some(C::Black), Rule::BestMate, Grade::Best, Eval::Mate(2))[1..3],
            [
                "Checkmate: you lost.",
                "Your chance to win: stays 0%, score they mate in 2 → checkmate"
            ]
        );
        assert_eq!(
            say(None, Rule::BestMate, Grade::Best, Eval::Mate(2))[1],
            "Checkmate: White won."
        );
        // a weak move says "you" and "your" for the person's side, "your opponent" for the other
        // side's, and the colours only when no side is known (Ng4 hangs the queen on d8)
        let hung = |me| {
            manual_as(
                me,
                "rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3",
                "f6g4",
                "h7h6 g5h4",
                "g5d8 h7h5",
                Eval::Cp(-22),
                Eval::Cp(998),
                Grade::Blunder,
                Rule::Blunder,
                None,
            )
        };
        assert_eq!(
            hung(Some(C::Black))[3],
            "Why: Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8."
        );
        assert_eq!(
            hung(Some(C::White))[3],
            "Why: Ng4 leaves your opponent's queen on d8 hanging: you take it with Bxd8."
        );
        assert_eq!(
            hung(None)[3],
            "Why: Ng4 leaves Black's queen on d8 hanging: White takes it with Bxd8."
        );
        // one and the same move, from the two chairs (Step 10br)
        assert_eq!(
            hung(Some(C::Black))[1..3],
            [
                "The game was level. Now you are losing.",
                "Your chance to win: 52% → 2%, score −0.2 → +10.0"
            ]
        );
        assert_eq!(
            hung(Some(C::White))[1..3],
            [
                "The game was level. Now you are winning.",
                "Your chance to win: 48% → 98%, score −0.2 → +10.0"
            ]
        );
    }

    #[test]
    fn s10av_a_weak_move_has_a_main_point_and_a_fix_and_a_good_move_has_neither_without_a_fact() {
        // queens face each other; a quiet pawn move is a weak move, black's answer takes the queen
        let fen = "3qk3/8/8/8/8/8/P7/3QK3 w - - 0 1";
        let best = "d1d8 e8d8";
        let reply = "d8d1 e1d1";
        let two = manual(
            fen,
            "a2a3",
            best,
            reply,
            Eval::Cp(0),
            Eval::Cp(-25),
            Grade::Inaccuracy,
            Rule::Inaccuracy,
            None,
        );
        assert_eq!(two.len(), 5, "{two:?}");
        assert_eq!(two[1], "The game was level, and it still is.");
        // the queens trade evenly, so this is not an ignored threat: said by what the board shows
        assert!(two[3].contains("Qxd8+"), "{two:?}");
        assert_eq!(two[4], "Better: Qxd8+. Best play trades the queens:");
        // no better move to name: the main point stays and there is no fix
        let three = manual(
            fen,
            "a2a3",
            "",
            reply,
            Eval::Cp(0),
            Eval::Cp(-25),
            Grade::Inaccuracy,
            Rule::Inaccuracy,
            None,
        );
        assert_eq!(three.len(), 4, "{three:?}");
        assert_eq!(three[3], "Why: No single reason stands out.", "{three:?}");
        // a good move is not weak: no main point without a fact, no fix, only the numbers
        let good = manual(
            fen,
            "a2a3",
            best,
            reply,
            Eval::Cp(0),
            Eval::Cp(0),
            Grade::Good,
            Rule::Good,
            None,
        );
        // it keeps the level and the board has no fact: how it stands and the numbers are the card
        assert_eq!(
            good[1..],
            [
                "The game was level, and it still is.",
                "Your chance to win: stays 50%, score 0.0"
            ]
        );
    }

    #[test]
    fn s10ba_5_a_good_move_that_keeps_the_level_says_what_it_does_not_x_to_x() {
        // Qxd5 takes a knight and the game stays winning: the first fact is the card's point
        let taking = manual(
            "4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1",
            "d1d5",
            "d1d5 e8e7",
            "e8e7 d5a8",
            Eval::Cp(500),
            Eval::Cp(480),
            Grade::Best,
            Rule::BestMove,
            None,
        );
        // what a good move does stands without "Why:"
        assert_eq!(
            taking[1..],
            [
                "You were winning, and you still are.",
                "Your chance to win: 86% → 85%, score +5.0 → +4.8",
                "Qxd5 takes the knight on d5."
            ]
        );
        // the level word changes
        let drops = manual(
            "4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1",
            "d1d5",
            "d1a4 e8e7",
            "e8e7 d5a8",
            Eval::Cp(500),
            Eval::Cp(0),
            Grade::Good,
            Rule::Good,
            None,
        );
        assert_eq!(drops[1], "You were winning. Now it is level.");
    }

    #[test]
    fn s10z_mutants_a_weak_move_that_missed_a_mate_names_the_mate_that_was_there() {
        // not a missed-mate rule: a blunder where the best move was a forced mate in 1
        let fen = "4k3/1R6/8/8/8/8/8/R3K3 w - - 0 1";
        let card = manual(
            fen,
            "e1e2",
            "a1a8",
            "e8d8",
            Eval::Mate(1),
            Eval::Cp(900),
            Grade::Blunder,
            Rule::Blunder,
            None,
        );
        assert_eq!(card[4], "Better: Ra8#. It gives checkmate.");
    }

    #[test]
    fn s10z_mutants_a_good_move_with_a_better_one_but_no_fact_has_no_better_line() {
        let fen = "3qk3/8/8/8/8/8/P7/3QK3 w - - 0 1";
        let good = manual(
            fen,
            "a2a3",
            "d1d2",
            "e8e7",
            Eval::Cp(0),
            Eval::Cp(0),
            Grade::Good,
            Rule::Good,
            None,
        );
        assert_eq!(good.len(), 3, "{good:?}");
    }

    #[test]
    fn s10z_mutants_a_whole_game_has_one_card_per_move_with_the_charts_numbers() {
        use crate::grades::grade_game_with;
        use crate::model::{Ply, PlyEval};
        use crate::winchance::GradeThresholds;
        let start = Fen(crate::model::START_FEN.into());
        let after_e4 = start.after_uci("e2e4").unwrap();
        let plies = vec![
            Ply {
                san: "e4".into(),
                uci: "e2e4".into(),
                fen_before: start.clone(),
                clock_ms: None,
            },
            Ply {
                san: "e5".into(),
                uci: "e7e5".into(),
                fen_before: after_e4,
                clock_ms: None,
            },
        ];
        let mut rows: Vec<PlyEval> = [0, 0, 900]
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval::bare(i as u32, Eval::Cp(*cp)))
            .collect();
        rows[0].best_uci = Some("e2e4".into());
        rows[0].pv = strings("e2e4 e7e5");
        rows[1].best_uci = Some("c7c5".into());
        rows[1].pv = strings("c7c5 g1f3");
        let seconds = vec![None; 3];
        let graded = grade_game_with(
            &rows,
            &plies,
            C::White,
            &seconds,
            &GradeThresholds::default(),
        );
        let cards = explain_game(&rows, &plies, &graded, &[], Some(C::White));
        assert_eq!(cards.len(), 2);
        let first = cards[0].as_ref().expect("a card for e4");
        assert_eq!(first.chance, "Your chance to win: stays 50%");
        assert_eq!(first.score, "score 0.0");
        // black's e5 lets white's score jump to +9: the reader is White, so it goes up (Step 10br)
        let second = cards[1].as_ref().expect("a card for e5");
        assert_eq!(second.chance, "Your chance to win: 50% → 96%");
        assert_eq!((second.chance_before, second.chance_after), (50, 96));
        assert_eq!(second.score, "score 0.0 → +9.0");
        assert_eq!(second.situation, "The game was level. Now you are winning.");
        // and the same two moves for Black, and for nobody
        let black = explain_game(&rows, &plies, &graded, &[], Some(C::Black));
        let black = black[1].as_ref().expect("a card for e5");
        assert_eq!(black.chance, "Your chance to win: 50% → 4%");
        assert_eq!(black.situation, "The game was level. Now you are losing.");
        let study = explain_game(&rows, &plies, &graded, &[], None);
        let study = study[1].as_ref().expect("a card for e5");
        assert_eq!(study.chance, "White's chance to win: 50% → 96%");
        assert_eq!(study.situation, "The game was level. Now White is winning.");
        // not fully analysed: one row too few or too many, or no plies, gives no cards
        assert!(explain_game(&rows[..2], &plies, &graded, &[], None).is_empty());
        let mut more = rows.clone();
        more.push(PlyEval::bare(3, Eval::Cp(0)));
        assert!(explain_game(&more, &plies, &graded, &[], None).is_empty());
        assert!(explain_game(&rows, &[], &graded, &[], None).is_empty());
        // the answer for a move comes from the next row's line
        assert!(cards.iter().all(Option::is_some));
    }

    #[test]
    fn s10z_mutants_a_fork_of_three_names_the_two_biggest() {
        let f = facts_of("q3k3/8/4r3/3N4/8/8/8/6K1 w - - 0 1", "d5c7", false);
        let fork = f
            .iter()
            .find(|x| matches!(x, Fact::Fork { .. }))
            .expect("a fork");
        assert!(
            matches!(
                fork,
                Fact::Fork {
                    first: (Role::King, _),
                    second: (Role::Queen, _),
                    ..
                }
            ),
            "{fork:?}"
        );
    }

    #[test]
    fn s10z_mutants_a_good_move_is_not_told_about_a_mate_it_did_not_miss_by_rule() {
        // the score says a mate in 1 but the stored best move is quiet and this move is graded Good (not a
        // missed-mate rule): nothing is said about a better move
        let fen = "4k3/1R6/8/8/8/8/8/R3K3 w - - 0 1";
        let card = manual(
            fen,
            "e1e2",
            "a1a2",
            "e8d8",
            Eval::Mate(1),
            Eval::Cp(900),
            Grade::Good,
            Rule::Good,
            None,
        );
        assert!(!card.iter().any(|l| l.starts_with("Better: ")), "{card:?}");
    }

    #[test]
    fn s10bl_10_under_two_points_is_no_real_change_whatever_the_grade() {
        let start = crate::model::START_FEN;
        let at = |grade, rule| {
            manual(
                start,
                "a2a3",
                "e2e4 e7e5",
                "e7e5 g1f3",
                Eval::Cp(20),
                Eval::Cp(10),
                grade,
                rule,
                None,
            )
        };
        for (grade, rule) in [
            (Grade::Inaccuracy, Rule::Inaccuracy),
            (Grade::Miss, Rule::MissMaterial),
            (Grade::Blunder, Rule::Blunder),
        ] {
            let card = at(grade, rule);
            assert_eq!(card.len(), 4, "{card:?}");
            // it is no reason, so "Why:" does not stand before it
            assert_eq!(card[3], "It changed almost nothing.");
            assert!(card.iter().all(|l| !l.contains("Better: ")), "{card:?}");
        }
    }

    #[test]
    fn s10bl_12_the_words_before_and_after_are_one_scale() {
        let card = manual(
            crate::model::START_FEN,
            "a2a3",
            "e2e4 e7e5",
            "e7e5 g1f3",
            Eval::Cp(60),
            Eval::Cp(-150),
            Grade::Mistake,
            Rule::Mistake,
            None,
        );
        assert_eq!(card[1], "You were slightly better. Now you are worse.");
        // how the mover stands is said once, up there, and not again with the better move (10br)
        assert_eq!(card[4], "Better: e4. Best play puts a pawn on e4:");
    }

    #[test]
    fn s10bl_13_a_slower_mate_that_is_no_weak_move_is_a_fine_move_with_the_bars_number() {
        let card = manual(
            crate::model::START_FEN,
            "d2d3",
            "e2e4 e7e5",
            "e7e5",
            Eval::Mate(2),
            Eval::Mate(3),
            Grade::Good,
            Rule::GoodMate,
            None,
        );
        assert_eq!(
            card[1..4],
            [
                "You were winning, and you still are.",
                "Your chance to win: stays 100%, score mate in 2 → mate in 3",
                "Still a forced mate, only slower."
            ]
        );
    }

    #[test]
    fn s10bl_16_the_fix_does_not_say_the_reason_again() {
        // Rh8+ skewers the king and the rook behind it; the move played misses that
        let card = manual(
            "r3k3/8/8/8/8/8/8/4K2R w - - 0 1",
            "e1e2",
            "h1h8 e8d7 h8a8 d7c6",
            "e8e7 e2e3",
            Eval::Cp(500),
            Eval::Cp(0),
            Grade::Miss,
            Rule::MissMaterial,
            None,
        );
        assert_eq!(
            card[3..],
            [
                "Why: Ke2 misses Rh8+, which wins a rook's worth within 2 moves.",
                "Better: Rh8+. Best play goes on like this:"
            ]
        );
    }

    #[test]
    fn s10z_mutants_a_games_card_answers_with_the_next_positions_line() {
        use crate::grades::GradedMove;
        use crate::model::{Ply, PlyEval};
        let fen = Fen("3qk3/8/8/8/8/8/P7/3QK3 w - - 0 1".into());
        let plies = vec![Ply {
            san: "a3".into(),
            uci: "a2a3".into(),
            fen_before: fen.clone(),
            clock_ms: None,
        }];
        let mut rows = vec![PlyEval::bare(0, Eval::Cp(0)), PlyEval::bare(1, Eval::Cp(0))];
        rows[0].pv = strings("a2a3 a7a6");
        rows[1].pv = strings("d8d1 e1d1");
        let graded = vec![GradedMove {
            ply: 0,
            color: C::White,
            grade: Grade::Inaccuracy,
            rule: Rule::Inaccuracy,
            label: None,
            drop: 0.0,
            accuracy: 100.0,
        }];
        // the stored reason of the move is the card's main point, and the answer is the next
        // position's stored line
        let facts = vec![MoveFacts {
            ply: 0,
            piece: crate::movefacts::Piece::Pawn,
            kinds: crate::movefacts::MoveKinds::default(),
            phase: crate::movefacts::Phase::Opening,
            clock_share: None,
            gap: None,
            difficulty: 2,
            only_move: false,
            reason: Some(MistakeReason::IgnoredThreat),
            turning_point: false,
            themes: 0,
        }];
        let cards = explain_game(&rows, &plies, &graded, &facts, None);
        let card = cards[0].as_ref().expect("a card");
        assert_eq!(
            card.main.as_deref(),
            Some("a3 ignores the threat to White's queen on d1: Black takes it with Qxd1+.")
        );
        // without the facts the move falls back to what changed
        let bare = explain_game(&rows, &plies, &graded, &[], None);
        assert_eq!(
            bare[0].as_ref().and_then(|c| c.main.as_deref()),
            Some("No single reason stands out.")
        );
    }
    /// S10av-6, changed in Step 10bo: a weak card's sentence is a reason. The stored reasons that
    /// need no board fact had a line of their own that named nothing ("passes up a chance", "short
    /// of time"); only "the only good move" keeps its line, with the reason after it.
    #[test]
    fn s10bo_1_a_reason_that_names_nothing_is_never_the_sentence() {
        let fen = Fen(crate::model::START_FEN.into());
        let (best, rest) = (strings("e2e4 e7e5"), strings("e7e5"));
        let main_of = |reason: MistakeReason, rule: Rule, chance_before: f64| -> String {
            let input = ExplainInput {
                fen_before: &fen,
                played: "a2a4",
                best_line: &best,
                played_rest: &rest,
                before: Eval::Cp(if chance_before >= 75.0 { 400 } else { 30 }),
                next: Eval::Cp(-250),
                second: None,
                second_uci: None,
                grade: Grade::Mistake,
                rule,
                chance_before,
                chance_after: 20.0,
                me: Some(C::White),
                reason: Some(reason),
            };
            explain(&input)
                .expect("a card")
                .main
                .expect("a main sentence")
        };
        assert_eq!(
            main_of(MistakeReason::MissedOnlyMove, Rule::Mistake, 52.0),
            "a4 misses the only good move here. e4 takes more space for your pawns than a4."
        );
        for (reason, rule, before) in [
            (MistakeReason::MissedWin, Rule::MissMaterial, 52.0),
            (MistakeReason::MissedWin, Rule::MissGift, 80.0),
            (MistakeReason::MissedWin, Rule::MissGift, 36.0),
            (MistakeReason::TimeTrouble, Rule::Mistake, 52.0),
            (MistakeReason::Silly, Rule::Mistake, 52.0),
            (MistakeReason::Other, Rule::Mistake, 52.0),
            // the evidence of these is not on this board: they had no line of their own to say
            (MistakeReason::MissedMate, Rule::Mistake, 52.0),
            (MistakeReason::HungPiece, Rule::Mistake, 52.0),
            (MistakeReason::GreedyCapture, Rule::Mistake, 52.0),
        ] {
            assert_eq!(
                main_of(reason, rule, before),
                "e4 takes more space for your pawns than a4.",
                "{reason:?}"
            );
        }
    }

    /// The card of a move that is not weak, from the start: a3 while e4 was the engine's choice.
    fn quiet(played: &str, rest: &str, next: i32, after: f64) -> MoveExplanation {
        let fen = Fen(crate::model::START_FEN.into());
        let (best, rest) = (strings("e2e4 e7e5"), strings(rest));
        explain(&ExplainInput {
            fen_before: &fen,
            played,
            best_line: &best,
            played_rest: &rest,
            before: Eval::Cp(30),
            next: Eval::Cp(next),
            second: None,
            second_uci: None,
            grade: Grade::Good,
            rule: Rule::Good,
            chance_before: 52.8,
            chance_after: after,
            me: Some(C::White),
            reason: None,
        })
        .expect("a card")
    }

    #[test]
    fn s10bo_5_a_small_loss_names_the_better_move_and_why() {
        let card = quiet("a2a4", "e7e5", 0, 49.8);
        let little = card.little.clone().expect("a better move");
        assert_eq!((little.uci.as_str(), little.san.as_str()), ("e2e4", "e4"));
        assert_eq!(little.why, "It takes more space for your pawns than a4.");
        assert_eq!(card.fix, None);
        assert_eq!(card.note, None);
        assert!(!card.calm && !card.small);
        assert!(
            lines(&card).contains(
                &"A little better: e4. It takes more space for your pawns than a4.".to_owned()
            ),
            "{:?}",
            lines(&card)
        );
    }

    #[test]
    fn s10bo_7_under_two_points_and_the_engines_own_move_are_no_real_change_and_say_why() {
        // 1.9 points: no better move, no change of words, and why the number still moved
        let card = quiet("a2a4", "e7e5", 25, 50.9);
        assert!(card.calm && card.small);
        assert_eq!(card.little, None);
        assert_eq!(
            card.situation,
            "You were slightly better, and you still are."
        );
        assert_eq!(card.note, None);
        // the engine's own move is no loss, whatever a deeper look says of the next position
        let own = quiet("e2e4", "e7e5", -20, 48.0);
        assert!(own.calm && !own.small);
        assert_eq!(own.chance, "Your chance to win: 53% → 48%");
        assert_eq!(own.little, None);
        let note = "The move itself changed nothing: the computer saw further once it was played.";
        assert_eq!(own.note.as_deref(), Some(note));
        assert_eq!(lines(&own)[3], note);
        // two points come and go with every search, three are explained (Step 10br)
        assert_eq!(quiet("e2e4", "e7e5", 10, 48.0).note, None);
        assert!(quiet("e2e4", "e7e5", 0, 48.0).note.is_some());
        // exactly two points is a small loss
        assert!(quiet("a2a4", "e7e5", 0, 50.8).little.is_some());
    }

    /// A game that was won already and a rook given away: graded by material, no change to say.
    #[test]
    fn s10bo_7_a_weak_move_in_a_decided_game_says_what_was_given_and_that_it_changed_nothing() {
        let card = |rule| {
            manual(
                "4k3/8/8/8/8/2n5/8/QQ2K2R w - - 0 1",
                "a1a4",
                "a1c3 e8d7 c3c5",
                "c3a4 e1e2 e8d7",
                Eval::Cp(1500),
                Eval::Cp(1450),
                Grade::Mistake,
                rule,
                None,
            )
        };
        let decided = card(Rule::MistakeMaterial);
        assert_eq!(
            decided[1..],
            [
                "You were winning, and you still are.",
                "Your chance to win: stays 100%, score +15.0 → +14.5",
                "Why: Qa4+ gives your queen away: your opponent takes it with Nxa4.",
            ]
        );
    }

    #[test]
    fn s10bo_9_a_side_that_is_mated_anyway_reads_lost_either_way() {
        let card = |rule, played: &str| {
            manual(
                "6k1/8/8/8/8/2q5/r5PP/6K1 w - - 0 1",
                played,
                "g1h1 a2a1",
                "a2a1 g1f2",
                Eval::Mate(-4),
                Eval::Mate(-3),
                Grade::Good,
                rule,
                None,
            )
        };
        assert_eq!(card(Rule::GoodMate, "h2h3")[3], "Lost either way.");
        // the longest defence is told as that
        let held = card(Rule::BestDefence, "g1h1");
        assert!(
            held.iter().all(|l| !l.contains("Lost either way.")),
            "{held:?}"
        );
    }

    // Step 10bo: the better move does something of its own, or stops what the played one allowed
    #[test]
    fn s10bo_3_the_better_move_line_says_what_it_does_or_stops() {
        // the knight forks queen and rook on c2, which the better move guards
        let stops = manual(
            "6k1/8/8/8/3n4/8/8/R2Q2K1 w - - 0 1",
            "d1e1",
            "d1c1 g8g7",
            "d4c2 e1e7",
            Eval::Cp(320),
            Eval::Cp(-150),
            Grade::Blunder,
            Rule::Blunder,
            None,
        );
        assert_eq!(
            stops[3..5],
            [
                "Why: Qe1 lets them play Nc2, which forks the queen on e1 and the rook on a1.",
                "Better: Qc1. It stops that. Best play goes on like this:"
            ]
        );
        // the pawn on f2 is lost; the better move does something this one does not
        let does = manual(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "f2f4 a7b6 e1e2",
            "a7b6 d1c2 b6f2 c2d3",
            Eval::Cp(-50),
            Eval::Cp(-250),
            Grade::Mistake,
            Rule::Mistake,
            None,
        );
        assert_eq!(
            does[3..5],
            [
                "Why: Kd1 loses a pawn within 2 moves.",
                "Better: f4. It takes space in the centre. Best play goes on like this:"
            ]
        );
    }

    /// A real move of the three approved pictures of Step 10br, from the engine's stored rows.
    #[allow(clippy::too_many_arguments)]
    fn pictured(
        fen: &str,
        (played, best, rest): (&str, &str, &str),
        (before, next): (Eval, Eval),
        (grade, rule): (Grade, Rule),
        me: C,
        reason: Option<MistakeReason>,
    ) -> MoveExplanation {
        let fen = Fen(fen.into());
        let mover = if fen.white_to_move() {
            C::White
        } else {
            C::Black
        };
        let (best, rest) = (strings(best), strings(rest));
        let chance = mover_chance(mover, before);
        explain(&ExplainInput {
            fen_before: &fen,
            played,
            best_line: &best,
            played_rest: &rest,
            before,
            next,
            second: None,
            second_uci: None,
            grade,
            rule,
            chance_before: chance,
            chance_after: chance - (chance - mover_chance(mover, next)).max(0.0),
            me: Some(me),
            reason,
        })
        .expect("a card")
    }

    /// The moves the board plays for the main sentence, and whose line they are from.
    fn played_out(card: &MoveExplanation) -> Option<(bool, Vec<&str>)> {
        card.film
            .as_ref()
            .map(|f| (f.better, f.steps.iter().map(|s| s.san.as_str()).collect()))
    }

    // Step 10br, the approved picture 2-card-now-and-new, word for word: their 7... Bxg4 let the
    // user's king off, and every number is the user's
    #[test]
    fn s10br_2_and_11_the_card_of_a_king_let_off() {
        let card = pictured(
            "rnb1k2r/ppp2pp1/5q1p/2bPp3/6P1/3P1P2/PPP4P/RN1QKBNR b KQkq - 0 7",
            (
                "c8g4",
                "f6h4 e1d2 h4g5 d2c3 c5d4 c3b3 g5f6 c2c3 d4g1 d3d4 f6b6 b3c2 g1e3 d4e5 c7c6 d1e2 c6d5",
                "d1e2 g4f5 b1c3 f6h4 e1d2 e8g8 e2e5 h4g5 d2d1 c5g1 h2h4 g5g6 h4h5 g6g5 f3f4 g5g3",
            ),
            (Eval::Cp(-592), Eval::Cp(-327)),
            (Grade::Mistake, Rule::Mistake),
            C::White,
            None,
        );
        assert_eq!(
            lines(&card),
            [
                "Mistake: a clear error",
                "You were losing, and you still are.",
                "Your chance to win: 10% → 23%, score −5.9 → −3.3",
                "Why: Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.",
                "Better: Qh4+. Best play goes on like this:",
            ]
        );
        assert_eq!(
            played_out(&card),
            Some((true, vec!["Qh4+", "Kd2", "Qg5+", "Kc3", "Bd4+", "Kb3"]))
        );
    }

    // the approved picture 4-mate-card: the whole mate is there for Explore
    #[test]
    fn s10br_7_the_card_of_a_long_mate() {
        let mate = "f3e5 d8e7 c6b7 e7f6 b7f7 f6g5 f2f4 g5h4 e5f3 h4g4 f7e6 g4f4 e6e5 f4g4 h2h3";
        let card = |best: &str| {
            pictured(
                "B2k1b1r/5ppp/2Q5/3p4/3Pn3/1PP2N2/P4PPP/4RRK1 w - - 5 18",
                ("c6d5", best, "f8d6 d5a5"),
                (Eval::Mate(8), Eval::Cp(2406)),
                (Grade::Inaccuracy, Rule::InaccuracyMate),
                C::White,
                Some(MistakeReason::MissedMate),
            )
        };
        let whole = card(mate);
        assert_eq!(
            lines(&whole)[1..],
            [
                "You were winning, and you still are.",
                "Your chance to win: stays 100%, score mate in 8 → +24.1",
                "Why: Qxd5+ lets a forced checkmate go.",
                "Better: Ne5, checkmate in 8 moves whatever they play. It starts like this:",
            ]
        );
        let (better, moves) = played_out(&whole).expect("the mate");
        assert!(better);
        assert_eq!((moves.len(), moves[0], moves[14]), (15, "Ne5", "h3#"));
        // a saved line that stops on the way is no whole mate to show
        let cut = card("f3e5 d8e7 c6b7 e7f6");
        assert_eq!(played_out(&cut), None);
        assert!(lines(&cut)[4].ends_with("It starts like this:"));
    }

    // the approved picture 5-moves-in-between: thirteen half-moves behind one sentence
    #[test]
    fn s10br_8_the_card_of_a_slow_loss_has_the_moves_in_between() {
        let card = pictured(
            "4k1n1/2p2pp1/2P5/3p3p/3NpPq1/2P1P1P1/rP4BP/r1B2RK1 w - - 1 22",
            (
                "d4c2",
                "c3c4 d5c4 g2e4 h5h4 d4c2 a1c1 f1c1 g4e2 c1e1 e2d2 e1f1 a2b2",
                "a1c1 f1c1 g4e2 g2h3 e2d2 c1f1 d2c2 f1f2 a2a1 f2f1 a1f1 h3f1 c2b2 f1h3 b2a1 h3f1",
            ),
            (Eval::Cp(-749), Eval::Cp(-818)),
            (Grade::Inaccuracy, Rule::InaccuracyMaterial),
            C::Black,
            None,
        );
        assert_eq!(
            lines(&card)[1..],
            [
                "You were winning, and you still are.",
                "Your chance to win: 94% → 95%, score −7.5 → −8.2",
                "Why: Nc2 loses 2 points of material within 7 moves.",
            ]
        );
        let (better, moves) = played_out(&card).expect("the moves in between");
        assert!(!better);
        assert_eq!((moves.len(), moves[0], moves[12]), (13, "Rxc1", "Qxb2"));
        let first = &card.film.as_ref().unwrap().steps[0];
        assert_eq!(
            first.does.as_deref(),
            Some("takes the bishop on c1 and attacks the knight on c2.")
        );
        // it ends where the one picture of the sentence stood until now
        let last = card.film.as_ref().unwrap().steps[12].fen.0.clone();
        let shown = card.main_show.unwrap().fen.0;
        assert_eq!(last.split(' ').next(), shown.split(' ').next());
    }

    /// The main sentence of a card for `reason`, with the opponent's stored answer `reply`.
    fn main_with_reply(fen: &str, played: &str, reply: &str, reason: MistakeReason) -> String {
        let fen = Fen(fen.into());
        let (best, rest) = (strings("e1e2"), strings(reply));
        let input = ExplainInput {
            fen_before: &fen,
            played,
            best_line: &best,
            played_rest: &rest,
            before: Eval::Cp(30),
            next: Eval::Cp(-250),
            second: None,
            second_uci: None,
            grade: Grade::Mistake,
            rule: Rule::Mistake,
            chance_before: 52.0,
            chance_after: 20.0,
            me: Some(C::White),
            reason: Some(reason),
        };
        explain(&input)
            .expect("a card")
            .main
            .expect("a main sentence")
    }

    /// Mutants: an answer that takes something else is not "taking it back", for a greedy capture
    /// and for a hung piece alike.
    #[test]
    fn an_answer_that_takes_elsewhere_is_not_the_answer_to_the_move() {
        // the queen takes a pawn on d5 and the rook answers by taking a pawn on a2
        let greedy = main_with_reply(
            "r3k3/8/8/3p4/8/8/P7/3QK3 w - - 0 1",
            "d1d5",
            "a8a2",
            MistakeReason::GreedyCapture,
        );
        assert!(greedy.contains("the exchange costs your queen"), "{greedy}");
        assert!(!greedy.contains("back with"), "{greedy}");
        // the queen steps to d3 where the rook on d8 could take it; the stored answer takes a2 instead
        let hung = main_with_reply(
            "r2rk3/8/8/8/8/8/P7/3QK3 w - - 0 1",
            "d1d3",
            "a8a2",
            MistakeReason::HungPiece,
        );
        assert_eq!(hung, "Qd3 gives your queen away.");
        // and when the answer does take it, the sentence says how
        let taken = main_with_reply(
            "r2rk3/8/8/8/8/8/P7/3QK3 w - - 0 1",
            "d1d3",
            "d8d3",
            MistakeReason::HungPiece,
        );
        assert_eq!(
            taken,
            "Qd3 gives your queen away: your opponent takes it with Rxd3."
        );
    }

    /// Step 10bq: the better move's sentence repeats what it wins only when that is another amount.
    #[test]
    fn s10bq_4_what_the_better_move_wins_is_not_said_twice() {
        let sooner = Because::Sooner {
            best: "Nf5".into(),
            points: 1,
            moves: 3,
        };
        let wins = |what| crate::why::Reason::WinsMaterial { what, in_moves: 5 };
        assert!(says_again(Some(&sooner), &wins(1)));
        assert!(!says_again(Some(&sooner), &wins(4)));
    }

    /// Step 10bq: 5. Nxe5 gives the knight for an attack that wins it back (Stockfish, depth 16):
    /// "that costs your knight" was false of it.
    #[test]
    fn s10bq_4_a_piece_the_line_wins_back_was_not_lost() {
        let fen = "rnbqkbnr/1ppp2p1/p4p1p/4p3/4P3/P4N1P/1PPP1PP1/RNBQKB1R w KQkq - 0 5";
        let regained = "f6e5 d1h5 e8e7 h5e5 e7f7 f1c4 d7d5 c4d5 f7g6 d5b7 f8d6 e5a5 a8a7";
        let said = main_with_reply(fen, "f3e5", regained, MistakeReason::GreedyCapture);
        assert!(!said.contains("costs"), "{said}");
        // the same capture with a line that stops before anything comes back
        let lost = main_with_reply(
            fen,
            "f3e5",
            "f6e5 d2d4 d7d6 b1c3",
            MistakeReason::GreedyCapture,
        );
        assert_eq!(
            lost,
            "Nxe5 takes the pawn on e5, but your opponent takes back with fxe5: that costs your knight."
        );
    }

    /// Step 10bq: 7... Nd4 puts the knight where White can take it and lose the queen for it, so White
    /// does not: "gives your knight away" was false (a real game, Stockfish, depth 16).
    #[test]
    fn s10bq_4_a_piece_the_other_side_leaves_alone_was_not_given_away() {
        let fen = "r2qkb1r/ppp2ppp/2np1n2/8/2P1PNb1/5N2/PP1P2PP/R1BQKB1R b KQkq - 0 7";
        let said = |line: &str| main_with_reply(fen, "c6d4", line, MistakeReason::HungPiece);
        let alone = said("f1e2 g4f3 e2f3 d6d5 c4d5 f8c5");
        assert!(!alone.contains("away"), "{alone}");
        // it is taken a move later: that is given away
        let later = said("h2h3 g4h5 f3d4 h5d1 e1d1");
        assert!(later.contains("knight away"), "{later}");
        // a line that stops at once shows nothing
        let short = said("f1e2 g4f3");
        assert!(short.contains("knight away"), "{short}");
    }

    /// Mutants: what a greedy capture costs follows the exchange: a knight that takes a bishop and is
    /// taken back by a pawn costs the knight; a knight that takes an undefended bishop costs nothing.
    #[test]
    fn a_capture_of_equal_value_costs_the_piece_only_when_it_is_taken_back() {
        // the knight takes the bishop on d5, which a pawn on e6 defends
        let defended = main_with_reply(
            "4k3/8/4p3/3b4/8/2N5/8/4K3 w - - 0 1",
            "c3d5",
            "e6d5",
            MistakeReason::GreedyCapture,
        );
        assert!(
            defended.contains("the exchange costs your knight")
                || defended.contains("that costs your knight"),
            "{defended}"
        );
        // nothing defends the bishop: the exchange wins a piece, so no piece is given
        let free = main_with_reply(
            "4k3/8/8/3b4/8/2N5/8/4K3 w - - 0 1",
            "c3d5",
            "e8e7",
            MistakeReason::GreedyCapture,
        );
        assert!(!free.contains("costs your knight"), "{free}");
    }

    // ---- Step 10ba: what the engine's line is for, from the app's own move facts ----
}
