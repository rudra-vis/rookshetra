//! Move facts (Step 10an): for every move of an analysed game, what kind of move it was, in what
//! part of the game, how much clock was left, how hard the position was and, for a weak move, why
//! it went wrong. Pure: stored rows, plies and grades in, one row per ply out. No engine search.
//!
//! Every rule is written down in `docs/how-the-numbers-work.md`. A change to one needs a new
//! `FACTS_VERSION`, so stored rows are built again when a store is opened.

use crate::control::threatened;
use crate::details::Origin;
use crate::endgames;
use crate::error::StoreError;
use crate::explain::{Fact, facts};
use crate::grades::{Grade, GradedMove, Rule, grade_game_with, mover_chance, mover_view};
use crate::labels::{first_mover, mover};
use crate::material::{exchange, exchange_on, find_move, position};
use crate::model::{Color, Eval, Fen, GameId, GameResult, PlyEval, StoredGame, TimeControl};
use crate::ports::Store;
use crate::themes::{Themes, themes};
use crate::winchance::GradeThresholds;
use shakmaty::{Chess, Move, Position, Role};
use std::collections::HashSet;

/// Bumped whenever a rule below changes meaning.
pub const FACTS_VERSION: u32 = 5;
/// The oldest facts a bot's profile may be built with: version 5 changed only the turning point,
/// which no profile reads, so a profile made with version 4 plays the same and stays.
pub const PROFILE_FACTS_VERSION: u32 = 4;
/// The endgame starts at this many knights, bishops, rooks and queens or fewer (the 10l rule).
const ENDGAME_PIECES: usize = endgames::MAX_PIECES;
/// A move before this ply is still the opening (when it is not yet an endgame).
const OPENING_PLIES: u32 = 20;
/// Under this share of the base time a move was made in time trouble.
pub const TIME_TROUBLE_SHARE: f64 = 0.10;
/// The best move is the only good one when the runner-up gives up this much win chance.
pub const ONLY_MOVE_GAP: f64 = 20.0;
/// The gap that adds a point of difficulty.
const HARD_GAP: f64 = 10.0;
/// This many legal moves add a point of difficulty.
const MANY_MOVES: usize = 30;
/// A capture that wins this much by static exchange is worth the name.
const WINNING_EXCHANGE: i32 = 2;
/// The win chance from which a player is not yet worse.
const EVEN: f64 = 50.0;

/// The piece that moved. Castling is the king's move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Piece {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Piece {
    pub const ALL: [Piece; 6] = [
        Piece::Pawn,
        Piece::Knight,
        Piece::Bishop,
        Piece::Rook,
        Piece::Queen,
        Piece::King,
    ];

    /// The name stored in the database and printed.
    pub fn name(self) -> &'static str {
        match self {
            Piece::Pawn => "pawn",
            Piece::Knight => "knight",
            Piece::Bishop => "bishop",
            Piece::Rook => "rook",
            Piece::Queen => "queen",
            Piece::King => "king",
        }
    }

    pub fn from_name(name: &str) -> Option<Piece> {
        Piece::ALL.into_iter().find(|p| p.name() == name)
    }

    pub(crate) fn of(role: Role) -> Piece {
        match role {
            Role::Pawn => Piece::Pawn,
            Role::Knight => Piece::Knight,
            Role::Bishop => Piece::Bishop,
            Role::Rook => Piece::Rook,
            Role::Queen => Piece::Queen,
            Role::King => Piece::King,
        }
    }
}

/// What a move did, as bits: capture, check (a mate is a check), castle, promotion. A move with
/// none of them is quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MoveKinds(u8);

impl MoveKinds {
    pub const CAPTURE: MoveKinds = MoveKinds(1);
    pub const CHECK: MoveKinds = MoveKinds(2);
    pub const CASTLE: MoveKinds = MoveKinds(4);
    pub const PROMOTION: MoveKinds = MoveKinds(8);
    /// Each kind with its word (also the words of the moment search, Step 10ar).
    pub const NAMED_WORDS: [(MoveKinds, &'static str); 4] = [
        (MoveKinds::CAPTURE, "capture"),
        (MoveKinds::CHECK, "check"),
        (MoveKinds::CASTLE, "castle"),
        (MoveKinds::PROMOTION, "promotion"),
    ];

    pub fn bits(self) -> u8 {
        self.0
    }

    /// The kinds a stored number names; `None` for a number with an unknown bit.
    pub fn from_bits(bits: u8) -> Option<MoveKinds> {
        (bits < 16).then_some(MoveKinds(bits))
    }

    pub fn with(self, other: MoveKinds) -> MoveKinds {
        MoveKinds(self.0 | other.0)
    }

    pub fn has(self, other: MoveKinds) -> bool {
        self.0 & other.0 == other.0
    }

    /// "capture check", or "quiet".
    pub fn words(self) -> String {
        let names: Vec<&str> = MoveKinds::NAMED_WORDS
            .iter()
            .filter(|(k, _)| self.has(*k))
            .map(|(_, n)| *n)
            .collect();
        if names.is_empty() {
            "quiet".to_owned()
        } else {
            names.join(" ")
        }
    }
}

/// The part of the game a move was made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Opening,
    Middlegame,
    Endgame,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::Opening, Phase::Middlegame, Phase::Endgame];

    pub fn name(self) -> &'static str {
        match self {
            Phase::Opening => "opening",
            Phase::Middlegame => "middlegame",
            Phase::Endgame => "endgame",
        }
    }

    pub fn from_name(name: &str) -> Option<Phase> {
        Phase::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// Why an Inaccuracy, Mistake, Miss or Blunder went wrong. The order is the order the rules are
/// tried in: the first that applies is the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MistakeReason {
    MissedMate,
    /// A capture that loses material by the static exchange on that square (Step 10aj).
    GreedyCapture,
    HungPiece,
    IgnoredThreat,
    MissedOnlyMove,
    MissedWin,
    TimeTrouble,
    Silly,
    Other,
}

impl MistakeReason {
    pub const ALL: [MistakeReason; 9] = [
        MistakeReason::MissedMate,
        MistakeReason::GreedyCapture,
        MistakeReason::HungPiece,
        MistakeReason::IgnoredThreat,
        MistakeReason::MissedOnlyMove,
        MistakeReason::MissedWin,
        MistakeReason::TimeTrouble,
        MistakeReason::Silly,
        MistakeReason::Other,
    ];

    /// The name stored in the database.
    pub fn name(self) -> &'static str {
        match self {
            MistakeReason::MissedMate => "missed_mate",
            MistakeReason::GreedyCapture => "greedy_capture",
            MistakeReason::HungPiece => "hung_piece",
            MistakeReason::IgnoredThreat => "ignored_threat",
            MistakeReason::MissedOnlyMove => "missed_only_move",
            MistakeReason::MissedWin => "missed_win",
            MistakeReason::TimeTrouble => "time_trouble",
            MistakeReason::Silly => "silly",
            MistakeReason::Other => "other",
        }
    }

    pub fn from_name(name: &str) -> Option<MistakeReason> {
        MistakeReason::ALL.into_iter().find(|r| r.name() == name)
    }

    /// The words a person reads.
    pub fn label(self) -> &'static str {
        match self {
            MistakeReason::MissedMate => "Missed a mate",
            MistakeReason::GreedyCapture => "Greedy capture",
            MistakeReason::HungPiece => "Hung a piece",
            MistakeReason::IgnoredThreat => "Ignored a threat",
            MistakeReason::MissedOnlyMove => "Missed the only good move",
            MistakeReason::MissedWin => "Missed a win",
            MistakeReason::TimeTrouble => "Time trouble",
            MistakeReason::Silly => "Silly (an easy position)",
            MistakeReason::Other => "Other",
        }
    }
}

/// "easy" (difficulty 0 or 1), "medium" (2) or "hard" (3 or 4).
pub fn bucket(difficulty: u8) -> &'static str {
    match difficulty {
        0 | 1 => "easy",
        2 => "medium",
        _ => "hard",
    }
}

/// What is known about one move.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveFacts {
    pub ply: u32,
    pub piece: Piece,
    pub kinds: MoveKinds,
    pub phase: Phase,
    /// The mover's clock before the move over the base time; `None` without clocks.
    pub clock_share: Option<f64>,
    /// Win chance of the best move over the runner-up's, in points.
    pub gap: Option<f64>,
    /// 0 to 4.
    pub difficulty: u8,
    /// The runner-up gives up `ONLY_MOVE_GAP` points or more.
    pub only_move: bool,
    /// Only for an Inaccuracy, Mistake, Miss or Blunder.
    pub reason: Option<MistakeReason>,
    /// The loser's move after which they never got back to an even game.
    pub turning_point: bool,
    /// The themes of the better move's line (a `themes::Themes` bit set), only for a weak move;
    /// what was there to be played (Step 10o).
    pub themes: u8,
}

/// The position after `mv`; `mv` is legal wherever this is called.
fn after(before: &Chess, mv: &Move) -> Option<Chess> {
    before.clone().play(*mv).ok()
}

fn kinds(before: &Chess, mv: &Move) -> MoveKinds {
    [
        (mv.is_capture(), MoveKinds::CAPTURE),
        (
            after(before, mv).is_some_and(|a| a.is_check()),
            MoveKinds::CHECK,
        ),
        (matches!(mv, Move::Castle { .. }), MoveKinds::CASTLE),
        (mv.promotion().is_some(), MoveKinds::PROMOTION),
    ]
    .into_iter()
    .filter(|(is, _)| *is)
    .fold(MoveKinds::default(), |all, (_, kind)| all.with(kind))
}

pub(crate) fn phase(fen: &Fen, grade: Grade, ply: u32) -> Phase {
    if endgames::pieces(fen) <= ENDGAME_PIECES {
        Phase::Endgame
    } else if grade == Grade::Book || ply < OPENING_PLIES {
        Phase::Opening
    } else {
        Phase::Middlegame
    }
}

/// Lichess's estimated length of a game: the base time plus 40 moves of increment, in
/// milliseconds (Step 10r; the share used to be over the base time alone).
fn estimated_total_ms(base_secs: u32, increment_secs: u32) -> f64 {
    (f64::from(base_secs) + 40.0 * f64::from(increment_secs)) * 1000.0
}

/// The mover's clock before ply `ply` over the estimated length of the game (Lichess's rule,
/// `base + 40 x increment`), at most 1.
fn clock_share(game: &StoredGame, ply: usize) -> Option<f64> {
    // let-else leaves early when the value does not have the shape we need
    let TimeControl::Clock {
        base_secs,
        increment_secs,
    } = game.time_control
    else {
        return None;
    };
    // a game with no base time has no share, whatever its increment
    if base_secs == 0 {
        return None;
    }
    let total = estimated_total_ms(base_secs, increment_secs);
    let base = f64::from(base_secs) * 1000.0;
    let before = match ply.checked_sub(2) {
        // the same side's clock after its move before this one
        Some(last) => f64::from(game.plies.get(last)?.clock_ms?),
        // a side's first move starts with the base time, in a game that records clocks
        None => game.plies.get(ply)?.clock_ms.map(|_| base)?,
    };
    Some((before / total).min(1.0))
}

/// The mover's chance on the best line over its chance on the runner-up's; `None` without a
/// runner-up or with only one legal move.
fn gap(color: Color, row: &PlyEval, legal: usize) -> Option<f64> {
    let second = row.second.filter(|_| legal > 1)?;
    Some(mover_chance(color, row.eval) - mover_chance(color, second))
}

/// 0 to 4: a quiet best move, a gap of 10 or more, a piece of the mover's that can be taken
/// now, 30 or more legal moves. 0 when the best move wins material at once or mates in 1.
pub(crate) fn difficulty(pos: &Chess, best: Option<&Move>, gap: Option<f64>) -> u8 {
    let mut quiet = false;
    if let Some(mv) = best
        && let Some(next) = after(pos, mv)
    {
        let wins = mv.is_capture() && exchange(pos, mv) >= WINNING_EXCHANGE;
        if wins || next.is_checkmate() {
            return 0;
        }
        quiet = !mv.is_capture() && !next.is_check();
    }
    let points = [
        quiet,
        gap.is_some_and(|g| g >= HARD_GAP),
        !threatened(pos.board(), pos.turn()).is_empty(),
        pos.legal_moves().len() >= MANY_MOVES,
    ];
    points.into_iter().map(u8::from).sum()
}

/// What the reason of one weak move is read from.
pub(crate) struct ReasonInput<'a> {
    pub(crate) grade: Grade,
    pub(crate) rule: Rule,
    pub(crate) before: &'a Chess,
    pub(crate) played: &'a Move,
    /// The stored best move of the position after the played move.
    pub(crate) reply: Option<&'a str>,
    pub(crate) only_move: bool,
    pub(crate) clock_share: Option<f64>,
    pub(crate) difficulty: u8,
}

/// The move itself leaves a piece of the mover's to be taken: the card's own fact
/// (`explain::Fact::LeavesPiece`) in the form that leaves out a piece that could be taken before
/// the move too. A piece that was already hanging is an ignored threat, not a hung piece (B-151).
fn hangs_a_piece(before: &Chess, played: &Move) -> bool {
    facts(before, played, false).iter().any(|f| {
        let Fact::LeavesPiece { square, .. } = f else {
            return false;
        };
        // in check the card cannot hand the other side the move to see what hung before, so it
        // is counted on the board: a piece that stayed put and could be won already (B-154)
        let hung_already = before.is_check()
            && *square != played.to()
            && exchange_on(before.board(), *square, !before.turn()) >= WINNING_EXCHANGE;
        !hung_already
    })
}

/// A capture that loses material when both sides take back on the square (Step 10aj). The
/// static exchange ignores pins and checks, as everywhere else.
fn grabs_greedily(before: &Chess, played: &Move) -> bool {
    played.is_capture() && exchange(before, played) < 0
}

/// Something of the mover's could be taken, the move did not stop that (it is none of Square
/// control's fixes), and the engine's reply wins material.
fn ignores_a_threat(input: &ReasonInput<'_>) -> bool {
    let mover = input.before.turn();
    if threatened(input.before.board(), mover).is_empty() {
        return false;
    }
    let Some(next) = after(input.before, input.played) else {
        return false;
    };
    !threatened(next.board(), mover).is_empty()
        && input
            .reply
            .and_then(|uci| find_move(&next, uci))
            .is_some_and(|reply| exchange(&next, &reply) >= WINNING_EXCHANGE)
}

pub(crate) fn reason(input: &ReasonInput<'_>) -> Option<MistakeReason> {
    if !matches!(
        input.grade,
        Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
    ) {
        return None;
    }
    Some(
        if matches!(input.rule, Rule::MissMate | Rule::InaccuracyMate) {
            MistakeReason::MissedMate
        } else if grabs_greedily(input.before, input.played) {
            MistakeReason::GreedyCapture
        } else if hangs_a_piece(input.before, input.played) {
            MistakeReason::HungPiece
        } else if ignores_a_threat(input) {
            MistakeReason::IgnoredThreat
        } else if input.only_move {
            MistakeReason::MissedOnlyMove
        } else if matches!(input.rule, Rule::MissGift | Rule::MissMaterial) {
            MistakeReason::MissedWin
        } else if input.clock_share.is_some_and(|s| s < TIME_TROUBLE_SHARE) {
            MistakeReason::TimeTrouble
        } else if bucket(input.difficulty) == "easy" {
            MistakeReason::Silly
        } else {
            MistakeReason::Other
        },
    )
}

/// The ply of the loser's turning point: of their moves since the game was last level for them,
/// the one that lost the most (the earlier of equals). When there is no such move, or it lost
/// nothing, their last move up to the last level position. `None` for a draw or an unfinished
/// game, when the loser never stood at 50 or more, or still did at the end.
fn turning_ply(rows: &[PlyEval], first: Color, result: GameResult) -> Option<u32> {
    let loser = match result {
        GameResult::WhiteWins => Color::Black,
        GameResult::BlackWins => Color::White,
        GameResult::Draw | GameResult::Unfinished => return None,
    };
    let even = |row: &PlyEval| mover_chance(loser, row.eval) >= EVEN;
    let (last, before) = rows.split_last()?;
    if even(last) {
        return None;
    }
    let level = u32::try_from(before.iter().rposition(even)?).ok()?;
    let theirs = |ply: &u32| mover(first, *ply) == loser;
    let chance = |ply: u32| {
        rows.get(usize::try_from(ply).ok()?)
            .map(|row| mover_chance(loser, row.eval))
    };
    let mut worst: Option<(u32, f64)> = None;
    let plies = u32::try_from(before.len()).ok()?;
    for ply in (level..plies).filter(theirs) {
        let lost = chance(ply)? - chance(ply + 1)?;
        if worst.is_none_or(|(_, most)| lost > most) {
            worst = Some((ply, lost));
        }
    }
    match worst {
        Some((ply, lost)) if lost > 0.0 => Some(ply),
        _ => (0..=level).rev().find(theirs),
    }
}

/// An Inaccuracy, Mistake, Miss or Blunder.
fn is_weak(grade: Grade) -> bool {
    matches!(
        grade,
        Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
    )
}

/// The themes of the line the engine gave for the position before ply `i` (Step 10o): what the
/// better move was about. Read from the saved row alone, with no search; nothing when the row has
/// no line.
pub fn best_line_themes(rows: &[PlyEval], game: &StoredGame, i: usize) -> Themes {
    let (Some(row), Some(ply)) = (rows.get(i), game.plies.get(i)) else {
        return Themes::default();
    };
    let color = if ply.fen_before.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let previous = i
        .checked_sub(1)
        .and_then(|p| game.plies.get(p))
        .map(|p| p.uci.as_str());
    themes(
        &ply.fen_before,
        previous,
        &row.pv,
        mover_view(color, row.eval),
    )
}

/// The facts of every ply of an analysed game, from its saved evals; `None` when the game is not
/// fully analysed (no plies, or not one eval per position) or a move cannot be read.
pub fn facts_of(
    rows: &[PlyEval],
    game: &StoredGame,
    thresholds: &GradeThresholds,
) -> Option<Vec<MoveFacts>> {
    if game.plies.is_empty() || rows.len() != game.plies.len() + 1 {
        return None;
    }
    let first = first_mover(&game.plies);
    let seconds: Vec<Option<Eval>> = rows.iter().map(|r| r.second).collect();
    let graded = grade_game_with(rows, &game.plies, first, &seconds, thresholds);
    facts_graded(rows, game, &graded)
}

/// `facts_of` for a caller that has graded the game already.
pub fn facts_graded(
    rows: &[PlyEval],
    game: &StoredGame,
    graded: &[GradedMove],
) -> Option<Vec<MoveFacts>> {
    if rows.len() != game.plies.len() + 1 || graded.len() != game.plies.len() {
        return None;
    }
    let first = first_mover(&game.plies);
    let turning = turning_ply(rows, first, game.result);
    game.plies
        .iter()
        .zip(graded)
        .enumerate()
        .map(|(i, (ply, graded))| {
            let before = position(&ply.fen_before)?;
            let played = find_move(&before, &ply.uci)?;
            let (row, next) = (rows.get(i)?, rows.get(i + 1)?);
            let number = u32::try_from(i).ok()?;
            let gap = gap(mover(first, number), row, before.legal_moves().len());
            let best = row
                .best_uci
                .as_deref()
                .and_then(|uci| find_move(&before, uci));
            let difficulty = difficulty(&before, best.as_ref(), gap);
            let only_move = gap.is_some_and(|g| g >= ONLY_MOVE_GAP);
            let clock_share = clock_share(game, i);
            let reason = reason(&ReasonInput {
                grade: graded.grade,
                rule: graded.rule,
                before: &before,
                played: &played,
                reply: next.best_uci.as_deref(),
                only_move,
                clock_share,
                difficulty,
            });
            Some(MoveFacts {
                ply: number,
                piece: Piece::of(played.role()),
                kinds: kinds(&before, &played),
                phase: phase(&ply.fen_before, graded.grade, number),
                clock_share,
                gap,
                difficulty,
                only_move,
                reason,
                turning_point: turning == Some(number),
                themes: if is_weak(graded.grade) {
                    best_line_themes(rows, game, i).0
                } else {
                    0
                },
            })
        })
        .collect()
}

/// How many weak moves of `color` had each reason, in the order of the rules; reasons nobody
/// had are left out.
pub fn reason_counts(facts: &[MoveFacts], first: Color, color: Color) -> Vec<(MistakeReason, u32)> {
    MistakeReason::ALL
        .into_iter()
        .filter_map(|reason| {
            let n = facts
                .iter()
                .filter(|f| f.reason == Some(reason) && mover(first, f.ply) == color)
                .count();
            (n > 0).then(|| (reason, u32::try_from(n).unwrap_or(u32::MAX)))
        })
        .collect()
}

/// The user's reasons over many games.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// Own games with facts in which the user's side is known.
    pub games: u32,
    /// The user's moves in those games.
    pub moves: u32,
    /// The user's weak moves.
    pub weak: u32,
    /// Counts in the order of the rules, every reason listed.
    pub reasons: Vec<(MistakeReason, u32)>,
    /// Games where the turning point was the user's move.
    pub turning_points: u32,
    pub study_left_out: u32,
    pub engine_left_out: u32,
    /// Own games where the user's side is not known.
    pub sideless: u32,
}

/// Study and engine games never count (the 10w rule), and only the user's own moves do.
pub fn summary<'a>(games: impl IntoIterator<Item = (&'a StoredGame, &'a [MoveFacts])>) -> Summary {
    let mut out = Summary {
        reasons: MistakeReason::ALL.into_iter().map(|r| (r, 0)).collect(),
        ..Summary::default()
    };
    for (game, facts) in games {
        match (game.details.origin, game.my_color) {
            (Origin::Study, _) => out.study_left_out += 1,
            (Origin::Engine, _) => out.engine_left_out += 1,
            (Origin::Own, None) => out.sideless += 1,
            (Origin::Own, Some(color)) => {
                out.games += 1;
                let first = first_mover(&game.plies);
                for f in facts.iter().filter(|f| mover(first, f.ply) == color) {
                    out.moves += 1;
                    out.turning_points += u32::from(f.turning_point);
                    if let Some(reason) = f.reason {
                        out.weak += 1;
                        for (_, n) in out.reasons.iter_mut().filter(|(r, _)| *r == reason) {
                            *n += 1;
                        }
                    }
                }
            }
        }
    }
    out
}

/// How many games the facts backfill reads from the store at a time.
const BACKFILL_BATCH: u32 = 200;

/// What a backfill did.
#[derive(Debug, Default)]
pub struct Backfilled {
    /// Games whose facts were written.
    pub written: u32,
    /// Games whose saved rows could not be read, and why. A shell logs them.
    pub unreadable: Vec<(GameId, StoreError)>,
}

/// Writes the facts of every analysed game that has none under `FACTS_VERSION`, from the evals
/// already saved (no engine). Idempotent and resumable.
pub async fn backfill_facts<S: Store>(store: &S) -> Result<Backfilled, StoreError> {
    backfill_facts_in(store, BACKFILL_BATCH).await
}

/// `backfill_facts` with the batch size as a parameter (a test uses a small one). A game whose
/// facts cannot be made stays listed; it is remembered and the next read asks for that many
/// more, so the games behind it are still reached (as the card stats backfill does). A game
/// whose saved rows cannot be read is reported and skipped: facts are made from stored data, so
/// one damaged game must not keep the database closed (B-155).
pub async fn backfill_facts_in<S: Store>(
    store: &S,
    batch_size: u32,
) -> Result<Backfilled, StoreError> {
    let mut done = Backfilled::default();
    let mut skipped: HashSet<GameId> = HashSet::new();
    let mut saved: HashSet<GameId> = HashSet::new();
    loop {
        let asked = batch_size.saturating_add(u32::try_from(skipped.len()).unwrap_or(u32::MAX));
        let batch = store.games_needing_facts(FACTS_VERSION, asked).await?;
        let fresh: Vec<_> = batch
            .iter()
            .filter(|(id, _)| !skipped.contains(id))
            .collect();
        if fresh.is_empty() {
            return Ok(done);
        }
        for (id, game) in fresh {
            let rows = match store.ply_evals(*id).await {
                Ok(rows) => rows,
                Err(e) => {
                    done.unreadable.push((*id, e));
                    skipped.insert(*id);
                    continue;
                }
            };
            // grades read only the grade thresholds, which no setting changes (the configured
            // label thresholds touch puzzle labels, never a grade or its rule)
            match facts_of(&rows, game, &GradeThresholds::default()) {
                Some(facts) => {
                    if !saved.insert(*id) {
                        return Err(StoreError::Backend(format!(
                            "the move facts of game {} were not kept",
                            id.0
                        )));
                    }
                    store.save_move_facts(*id, FACTS_VERSION, &facts).await?;
                    // the stats read the same facts (the themes of a missed move), so a rebuild
                    // of the facts refills them from the same rows (Step 10r)
                    if let Some((stats, _)) =
                        crate::cards::regrade(&rows, game, &GradeThresholds::default())
                    {
                        store.save_game_stats(*id, &stats).await?;
                    }
                    done.written += 1;
                }
                None => {
                    skipped.insert(*id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::GameDetails;
    use crate::model::{Ply, START_FEN, SourceName, UserId};
    use time::OffsetDateTime;

    fn pos(fen: &str) -> Chess {
        position(&Fen(fen.to_owned())).expect("a legal position")
    }

    fn mv(p: &Chess, uci: &str) -> Move {
        find_move(p, uci).expect("a legal move")
    }

    /// A game from the start position with these moves and clocks (milliseconds after each move).
    fn game(moves: &[&str], clocks: &[Option<u32>], tc: TimeControl) -> StoredGame {
        let mut fen = Fen(START_FEN.to_owned());
        let mut plies = Vec::new();
        for (i, uci) in moves.iter().enumerate() {
            plies.push(Ply {
                san: fen.san_of(uci).expect("legal"),
                uci: (*uci).to_owned(),
                fen_before: fen.clone(),
                clock_ms: clocks.get(i).copied().flatten(),
            });
            fen = fen.after_uci(uci).expect("legal");
        }
        StoredGame {
            user: UserId("ann".into()),
            source: SourceName::File,
            source_id: "g".into(),
            pgn: String::new(),
            played_at: OffsetDateTime::UNIX_EPOCH,
            white: "ann".into(),
            black: "bob".into(),
            my_color: Some(Color::White),
            result: GameResult::BlackWins,
            time_control: tc,
            my_rating: None,
            opening_eco: None,
            details: GameDetails::default(),
            plies,
        }
    }

    const BLITZ: TimeControl = TimeControl::Clock {
        base_secs: 100,
        increment_secs: 2,
    };

    /// One row per position, from White-view centipawns.
    fn rows(cps: &[i32]) -> Vec<PlyEval> {
        cps.iter()
            .enumerate()
            .map(|(i, cp)| PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp)))
            .collect()
    }

    const FOUR: [&str; 4] = ["e2e4", "e7e5", "g1f3", "b8c6"];

    /// A game of one ply from this position (White to move), for the themes of its best line.
    fn one_ply_game(fen: &str) -> StoredGame {
        let mut g = game(&["e2e4"], &[], TimeControl::Unknown);
        g.plies[0].fen_before = Fen(fen.to_owned());
        g
    }

    #[test]
    fn s10o_6_the_themes_of_a_weak_moves_row_are_those_of_its_best_line() {
        // the best line is Nc7+ (a fork of the king and the rook), the king moves, Nxa8
        let g = one_ply_game("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1");
        let mut r = rows(&[500, 500]);
        r[0].pv = ["d5c7", "e8d7", "c7a8"].map(str::to_owned).to_vec();
        r[0].best_uci = Some("d5c7".to_owned());
        assert_eq!(best_line_themes(&r, &g, 0).keys(), vec!["fork"]);
        // no line saved, no theme
        r[0].pv.clear();
        assert!(best_line_themes(&r, &g, 0).is_empty());
        // a row or ply that is not there has none either
        assert!(best_line_themes(&r, &g, 7).is_empty());
        // only a weak move carries them
        assert!(is_weak(Grade::Mistake) && is_weak(Grade::Inaccuracy));
        assert!(!is_weak(Grade::Good) && !is_weak(Grade::Best) && !is_weak(Grade::Brilliant));
    }

    #[test]
    fn s10an_1_one_row_per_ply_with_the_piece_and_its_kinds() {
        // 1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. O-O Nf6 5. Bxf7+
        let moves = [
            "e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5", "e1g1", "g8f6", "c4f7",
        ];
        let g = game(&moves, &[], TimeControl::Unknown);
        let found = facts_of(&rows(&[0; 10]), &g, &GradeThresholds::default()).expect("facts");
        assert_eq!(found.len(), 9);
        assert_eq!(
            found.iter().map(|f| f.ply).collect::<Vec<_>>(),
            (0..9).collect::<Vec<_>>()
        );
        let of = |i: usize| (found[i].piece, found[i].kinds.words());
        assert_eq!(of(0), (Piece::Pawn, "quiet".to_owned()));
        assert_eq!(of(2), (Piece::Knight, "quiet".to_owned()));
        assert_eq!(of(6), (Piece::King, "castle".to_owned()));
        assert_eq!(of(8), (Piece::Bishop, "capture check".to_owned()));
        // a promotion that mates, and en passant
        let p = pos("7k/P7/6K1/8/8/8/8/8 w - - 0 1");
        assert_eq!(kinds(&p, &mv(&p, "a7a8q")).words(), "check promotion");
        let p = pos("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
        assert_eq!(kinds(&p, &mv(&p, "e5d6")).words(), "capture");
        // a game that is not fully analysed has no facts
        assert_eq!(
            facts_of(&rows(&[0; 9]), &g, &GradeThresholds::default()),
            None
        );
    }

    #[test]
    fn s10an_2_phase_is_endgame_by_pieces_else_opening_while_book_or_early() {
        let full = Fen(START_FEN.to_owned());
        assert_eq!(phase(&full, Grade::Best, 19), Phase::Opening);
        assert_eq!(phase(&full, Grade::Best, 20), Phase::Middlegame);
        assert_eq!(phase(&full, Grade::Book, 30), Phase::Opening);
        // two rooks, two bishops, two knights: 6 pieces is an endgame, even early or in the book
        let six = Fen("1nb1k2r/pppppppp/8/8/8/8/PPPPPPPP/1NB1K2R w - - 0 1".to_owned());
        assert_eq!(phase(&six, Grade::Book, 4), Phase::Endgame);
        let seven = Fen("1nbqk2r/pppppppp/8/8/8/8/PPPPPPPP/1NB1K2R w - - 0 1".to_owned());
        assert_eq!(phase(&seven, Grade::Best, 40), Phase::Middlegame);
    }

    #[test]
    fn s10an_3_clock_share_is_the_clock_before_the_move_over_the_estimated_game() {
        // base 100 s + 2 s: the estimated game is 100 + 40 x 2 = 180 s
        // White 101 s after move 1, then 8 s; Black 50 s after move 1
        let g = game(
            &FOUR,
            &[Some(101_000), Some(50_000), Some(8_000), Some(51_000)],
            BLITZ,
        );
        // the first move of each side is made with the whole base time
        assert_eq!(clock_share(&g, 0), Some(100.0 / 180.0));
        assert_eq!(clock_share(&g, 1), Some(100.0 / 180.0));
        assert_eq!(clock_share(&g, 2), Some(101.0 / 180.0));
        assert_eq!(clock_share(&g, 3), Some(50.0 / 180.0));
        let low = game(
            &FOUR,
            &[Some(17_999), None, Some(8_000), Some(10_000)],
            BLITZ,
        );
        assert!(clock_share(&low, 2).is_some_and(|s| s < TIME_TROUBLE_SHARE));
    }

    /// S10r-1: Lichess's rule: the clock over `base + 40 x increment`, capped at 1.
    #[test]
    fn s10r_1_the_clock_share_follows_lichess_and_is_capped_at_one() {
        let at = |base_secs, increment_secs, clock_ms: u32| {
            let g = game(
                &FOUR,
                &[Some(clock_ms), None, Some(clock_ms), None],
                TimeControl::Clock {
                    base_secs,
                    increment_secs,
                },
            );
            clock_share(&g, 2)
        };
        // 180+2: 260 s in all
        assert_eq!(estimated_total_ms(180, 2), 260_000.0);
        assert_eq!(at(180, 2, 130_000), Some(0.5));
        // 600+0: no increment, the base itself
        assert_eq!(estimated_total_ms(600, 0), 600_000.0);
        assert_eq!(at(600, 0, 150_000), Some(0.25));
        // 900+10: 1,300 s in all
        assert_eq!(estimated_total_ms(900, 10), 1_300_000.0);
        assert_eq!(at(900, 10, 650_000), Some(0.5));
        // a clock over the whole estimate (increments piled up) is 100%, never more
        assert_eq!(at(180, 2, 400_000), Some(1.0));
        // a first move starts at the base over the estimate: 900+10 is 900 / 1,300
        let first = game(
            &FOUR,
            &[Some(905_000), None, None, None],
            TimeControl::Clock {
                base_secs: 900,
                increment_secs: 10,
            },
        );
        assert_eq!(clock_share(&first, 0), Some(900.0 / 1300.0));
    }

    #[test]
    fn s10an_4_no_clock_share_without_clocks_or_a_base_time() {
        let clocks = [Some(50_000); 4];
        for tc in [
            TimeControl::Unknown,
            TimeControl::Correspondence {
                secs_per_move: 86_400,
            },
            TimeControl::Clock {
                base_secs: 0,
                increment_secs: 1,
            },
        ] {
            let g = game(&FOUR, &clocks, tc);
            assert_eq!(
                (clock_share(&g, 0), clock_share(&g, 2)),
                (None, None),
                "{tc:?}"
            );
        }
        // a game with a time control and no clocks: not even the first move has a share
        let none = game(&FOUR, &[], BLITZ);
        assert_eq!(clock_share(&none, 0), None);
        // the previous clock of the same side is missing
        let hole = game(&FOUR, &[None, Some(1), Some(1), Some(1)], BLITZ);
        assert_eq!(clock_share(&hole, 2), None);
    }

    #[test]
    fn s10an_5_gap_is_best_over_runner_up_and_only_move_starts_at_20() {
        let row = |best: i32, second: Option<Eval>| PlyEval {
            second,
            ..PlyEval::bare(0, Eval::Cp(best))
        };
        let g = gap(Color::White, &row(200, Some(Eval::Cp(0))), 20).expect("a gap");
        assert!((g - 17.6).abs() < 0.1, "{g}");
        // the same scores for Black: its best is the lower number from White's view
        let b = gap(Color::Black, &row(-200, Some(Eval::Cp(0))), 20).expect("a gap");
        assert!((b - g).abs() < 1e-9);
        assert_eq!(
            gap(Color::White, &row(0, Some(Eval::Mate(-2))), 20),
            Some(50.0)
        );
        assert_eq!(gap(Color::White, &row(200, None), 20), None);
        assert_eq!(gap(Color::White, &row(200, Some(Eval::Cp(0))), 1), None);
        // in a game: 400 against 0 is an only move, 100 against 0 is not
        let g = game(&FOUR, &[], TimeControl::Unknown);
        let mut r = rows(&[400, 100, 0, 0, 0]);
        r[0].second = Some(Eval::Cp(0));
        r[2].second = Some(Eval::Cp(-50));
        let f = facts_of(&r, &g, &GradeThresholds::default()).expect("facts");
        assert!(f[0].only_move && f[0].gap.is_some_and(|g| g >= ONLY_MOVE_GAP));
        assert!(!f[1].only_move && f[1].gap.is_none());
        assert!(!f[2].only_move && f[2].gap.is_some_and(|g| g < ONLY_MOVE_GAP));
    }

    #[test]
    fn s10an_6_difficulty_has_one_point_for_each_of_four_things() {
        // a pawn takes a defended pawn: not quiet, wins nothing, 20-odd moves, nothing hanging
        let even = pos("4k3/8/2p5/3p4/4P3/3P4/8/4K3 w - - 0 1");
        let take = mv(&even, "e4d5");
        assert!(even.legal_moves().len() < MANY_MOVES);
        // the pawn on e4 can itself be taken, but the trade is even: nothing is threatened
        assert_eq!(difficulty(&even, Some(&take), None), 0);
        // quiet best move
        let start = pos(START_FEN);
        assert_eq!(difficulty(&start, Some(&mv(&start, "e2e4")), None), 1);
        // no best move known: no point for quiet
        assert_eq!(difficulty(&start, None, None), 0);
        // gap of 10 or more
        assert_eq!(difficulty(&even, Some(&take), Some(10.0)), 1);
        assert_eq!(difficulty(&even, Some(&take), Some(9.99)), 0);
        // a threatened piece: the knight d4 hangs to the bishop g7
        let hang = pos("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1");
        assert!(hang.legal_moves().len() < MANY_MOVES);
        assert_eq!(difficulty(&hang, Some(&mv(&hang, "d4f3")), None), 2);
        // 30 or more legal moves; the capture Bxf7+ is not quiet and wins nothing
        let open = pos("r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/3P1N2/PPP2PPP/RNBQK2R w KQkq - 0 5");
        assert!(open.legal_moves().len() >= MANY_MOVES);
        assert_eq!(difficulty(&open, Some(&mv(&open, "c4f7")), None), 1);
        let quiet = difficulty(&open, Some(&mv(&open, "e1g1")), None);
        assert_eq!(quiet, 2, "quiet and many moves");
        // all four
        let all = pos("r1bqk2r/pppp1ppp/2n2n2/2b1p3/2BNP3/8/PPPP1PPP/RNBQK2R w KQkq - 0 5");
        assert!(all.legal_moves().len() >= MANY_MOVES);
        assert_eq!(difficulty(&all, Some(&mv(&all, "c2c3")), Some(30.0)), 4);
    }

    #[test]
    fn s10an_7_a_free_win_or_a_mate_in_one_is_easy_and_the_buckets() {
        // the queen takes a free rook, with everything else that makes a position hard
        let free = pos("4k3/6b1/8/7r/3N4/8/5PP1/3QK3 w - - 0 1");
        assert_eq!(difficulty(&free, Some(&mv(&free, "d1h5")), Some(60.0)), 0);
        // mate in 1 (a quiet-looking back-rank move is a check, so it is a mate)
        let mate = pos("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
        assert_eq!(difficulty(&mate, Some(&mv(&mate, "d1d8")), Some(60.0)), 0);
        // winning only 1 is not enough: the gap and the hanging pawn still count
        let pawn = pos("4k3/6b1/8/3p4/4P3/8/5PP1/4K3 w - - 0 1");
        assert_eq!(difficulty(&pawn, Some(&mv(&pawn, "e4d5")), Some(60.0)), 2);
        assert_eq!(
            [0, 1, 2, 3, 4].map(bucket),
            ["easy", "easy", "medium", "hard", "hard"]
        );
    }

    /// A weak move with nothing else to say: quiet position, no reply, medium.
    fn plain<'a>(before: &'a Chess, played: &'a Move) -> ReasonInput<'a> {
        ReasonInput {
            grade: Grade::Mistake,
            rule: Rule::Mistake,
            before,
            played,
            reply: None,
            only_move: false,
            clock_share: None,
            difficulty: 2,
        }
    }

    #[test]
    fn s10an_8_missed_mate_comes_from_the_two_mate_rules() {
        let p = pos("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1");
        let quiet = mv(&p, "g1f1");
        for (grade, rule) in [
            (Grade::Miss, Rule::MissMate),
            (Grade::Inaccuracy, Rule::InaccuracyMate),
        ] {
            let found = reason(&ReasonInput {
                grade,
                rule,
                ..plain(&p, &quiet)
            });
            assert_eq!(found, Some(MistakeReason::MissedMate), "{rule:?}");
        }
    }

    #[test]
    fn s10aj_4_greedy_capture_on_a_pawn_grab_and_on_game_282() {
        // the queen takes the e5 pawn, which the d6 pawn defends
        let p = pos("4k3/8/3p4/4p3/8/8/8/4QK2 w - - 0 1");
        let grab = mv(&p, "e1e5");
        for grade in [
            Grade::Inaccuracy,
            Grade::Mistake,
            Grade::Blunder,
            Grade::Miss,
        ] {
            let found = reason(&ReasonInput {
                grade,
                ..plain(&p, &grab)
            });
            assert_eq!(found, Some(MistakeReason::GreedyCapture), "{grade:?}");
        }
        // 26... Qxe3+ (the queen is simply taken back): greedy, although a piece was already
        // hanging and the reply wins material
        let p = pos("4k1n1/2p2pp1/2P5/3p3p/3NpP2/2P1P1PP/rP2q1B1/1rB2RK1 b - - 2 26");
        let check = mv(&p, "e2e3");
        let found = reason(&ReasonInput {
            grade: Grade::Blunder,
            rule: Rule::Blunder,
            reply: Some("c1e3"),
            ..plain(&p, &check)
        });
        assert_eq!(found, Some(MistakeReason::GreedyCapture));
        // a missed mate is still read first
        let mate = reason(&ReasonInput {
            grade: Grade::Miss,
            rule: Rule::MissMate,
            ..plain(&p, &check)
        });
        assert_eq!(mate, Some(MistakeReason::MissedMate));
    }

    #[test]
    fn s10aj_4_greedy_capture_never_on_a_winning_or_level_capture_or_a_good_move() {
        // the same grab with no defender wins a pawn
        let p = pos("4k3/8/8/4p3/8/8/8/4QK2 w - - 0 1");
        let wins = mv(&p, "e1e5");
        assert_ne!(
            reason(&plain(&p, &wins)),
            Some(MistakeReason::GreedyCapture)
        );
        // a defended knight taken by a knight is an even trade
        let p = pos("4k3/8/3p4/4n3/8/3N4/8/4K3 w - - 0 1");
        let even = mv(&p, "d3e5");
        assert_ne!(
            reason(&plain(&p, &even)),
            Some(MistakeReason::GreedyCapture)
        );
        // a quiet move that hangs a piece is not a capture
        let p = pos("4k3/8/4p3/8/8/2N5/8/4K3 w - - 0 1");
        let hang = mv(&p, "c3d5");
        assert_eq!(reason(&plain(&p, &hang)), Some(MistakeReason::HungPiece));
        // a move graded Good or better has no reason, whatever it took
        let p = pos("4k3/8/3p4/4p3/8/8/8/4QK2 w - - 0 1");
        let grab = mv(&p, "e1e5");
        for grade in [Grade::Brilliant, Grade::Good, Grade::Book] {
            let found = reason(&ReasonInput {
                grade,
                ..plain(&p, &grab)
            });
            assert_eq!(found, None, "{grade:?}");
        }
        assert_eq!(MistakeReason::GreedyCapture.name(), "greedy_capture");
        assert_eq!(MistakeReason::GreedyCapture.label(), "Greedy capture");
        assert_eq!(MistakeReason::ALL[1], MistakeReason::GreedyCapture);
    }

    #[test]
    fn s10an_9_hung_piece_when_the_move_leaves_one_to_be_taken() {
        // the knight steps where the e6 pawn takes it
        let p = pos("4k3/8/4p3/8/8/2N5/8/4K3 w - - 0 1");
        let hang = mv(&p, "c3d5");
        assert_eq!(reason(&plain(&p, &hang)), Some(MistakeReason::HungPiece));
        // the e4 knight leaves the d-file open: the rook behind can take the queen
        let p = pos("3rk3/8/8/8/3N4/8/8/3QK3 w - - 0 1");
        let open = mv(&p, "d4b5");
        assert_eq!(reason(&plain(&p, &open)), Some(MistakeReason::HungPiece));
    }

    #[test]
    fn s10an_10_ignored_threat_when_something_hung_and_the_reply_takes_it() {
        // the knight d4 already hangs to the bishop g7; White plays a king move, Black takes it
        let p = pos("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1");
        let ignores = mv(&p, "e1e2");
        let with_reply = ReasonInput {
            reply: Some("g7d4"),
            ..plain(&p, &ignores)
        };
        assert_eq!(reason(&with_reply), Some(MistakeReason::IgnoredThreat));
        // the engine's reply does not win anything: no ignored threat
        let quiet_reply = ReasonInput {
            reply: Some("e8e7"),
            ..plain(&p, &ignores)
        };
        assert_eq!(reason(&quiet_reply), Some(MistakeReason::Other));
        // a move that is a fix (the knight leaves) is never an ignored threat
        let fixes = mv(&p, "d4f3");
        let fixed = ReasonInput {
            reply: Some("g7b2"),
            ..plain(&p, &fixes)
        };
        assert_ne!(reason(&fixed), Some(MistakeReason::IgnoredThreat));
    }

    #[test]
    fn b154_in_check_a_piece_already_hanging_is_ignored_not_hung() {
        // the rook a1 gives check and the bishop g7 already attacks the knight d4; the king steps
        // away and the knight stays
        let p = pos("4k3/6b1/8/8/3N4/8/8/r3K3 w - - 0 1");
        let king = mv(&p, "e1e2");
        let found = reason(&ReasonInput {
            reply: Some("g7d4"),
            ..plain(&p, &king)
        });
        assert_eq!(found, Some(MistakeReason::IgnoredThreat));
        // blocking the check by putting a knight where the rook takes it is still a hung piece
        let p = pos("4k3/8/8/8/8/8/3N4/r3K3 w - - 0 1");
        let block = mv(&p, "d2b1");
        assert_eq!(reason(&plain(&p, &block)), Some(MistakeReason::HungPiece));
    }

    #[test]
    fn s10an_11_missed_only_move() {
        let p = pos(START_FEN);
        let quiet = mv(&p, "a2a3");
        let found = reason(&ReasonInput {
            only_move: true,
            ..plain(&p, &quiet)
        });
        assert_eq!(found, Some(MistakeReason::MissedOnlyMove));
    }

    #[test]
    fn s10an_12_missed_win_for_the_other_miss_rules() {
        let p = pos(START_FEN);
        let quiet = mv(&p, "a2a3");
        for rule in [Rule::MissGift, Rule::MissMaterial] {
            let found = reason(&ReasonInput {
                grade: Grade::Miss,
                rule,
                ..plain(&p, &quiet)
            });
            assert_eq!(found, Some(MistakeReason::MissedWin), "{rule:?}");
        }
    }

    #[test]
    fn s10an_13_time_trouble_under_a_tenth_of_the_base_time() {
        let p = pos(START_FEN);
        let quiet = mv(&p, "a2a3");
        let at = |share| {
            reason(&ReasonInput {
                clock_share: Some(share),
                difficulty: 0,
                ..plain(&p, &quiet)
            })
        };
        assert_eq!(at(0.099), Some(MistakeReason::TimeTrouble));
        assert_eq!(at(0.10), Some(MistakeReason::Silly));
    }

    #[test]
    fn s10an_14_silly_in_an_easy_position_and_other_for_the_rest() {
        let p = pos(START_FEN);
        let quiet = mv(&p, "a2a3");
        let at = |difficulty| {
            reason(&ReasonInput {
                difficulty,
                ..plain(&p, &quiet)
            })
        };
        assert_eq!(
            [at(0), at(1)],
            [Some(MistakeReason::Silly), Some(MistakeReason::Silly)]
        );
        assert_eq!(
            [at(2), at(4)],
            [Some(MistakeReason::Other), Some(MistakeReason::Other)]
        );
    }

    #[test]
    fn s10an_15_the_first_reason_wins_and_a_good_move_has_none() {
        // every later rule also applies: only move, a Miss rule, time trouble, easy
        let p = pos("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1");
        let walks_in = mv(&p, "h1h8");
        let ignore = mv(&p, "e1e2");
        let all = |played| ReasonInput {
            grade: Grade::Miss,
            rule: Rule::MissGift,
            reply: Some("g7d4"),
            only_move: true,
            clock_share: Some(0.01),
            difficulty: 0,
            ..plain(&p, played)
        };
        let mate = ReasonInput {
            rule: Rule::MissMate,
            ..all(&ignore)
        };
        assert_eq!(reason(&mate), Some(MistakeReason::MissedMate));
        assert_eq!(reason(&all(&ignore)), Some(MistakeReason::IgnoredThreat));
        let quiet = pos(START_FEN);
        let a3 = mv(&quiet, "a2a3");
        let only = ReasonInput {
            reply: None,
            before: &quiet,
            played: &a3,
            ..all(&ignore)
        };
        assert_eq!(reason(&only), Some(MistakeReason::MissedOnlyMove));
        let gift = ReasonInput {
            only_move: false,
            reply: None,
            before: &quiet,
            played: &a3,
            ..all(&ignore)
        };
        assert_eq!(reason(&gift), Some(MistakeReason::MissedWin));
        let clock = ReasonInput {
            grade: Grade::Mistake,
            rule: Rule::Mistake,
            only_move: false,
            reply: None,
            before: &quiet,
            played: &a3,
            ..all(&ignore)
        };
        assert_eq!(reason(&clock), Some(MistakeReason::TimeTrouble));
        // a newly hung piece comes before an ignored threat: the rook walks into the bishop
        assert_eq!(reason(&all(&walks_in)), Some(MistakeReason::HungPiece));
        for grade in [
            Grade::Brilliant,
            Grade::Great,
            Grade::Best,
            Grade::Excellent,
            Grade::Good,
            Grade::Book,
        ] {
            let found = reason(&ReasonInput {
                grade,
                ..all(&ignore)
            });
            assert_eq!(found, None, "{grade:?}");
        }
    }

    #[test]
    fn s10an_16_turning_point_is_the_losers_last_move_from_an_even_game() {
        // White loses: level, level, White blunders on ply 2, and never gets back
        let r = rows(&[0, 20, 10, -400, -350, -900]);
        assert_eq!(
            turning_ply(&r, Color::White, GameResult::BlackWins),
            Some(2)
        );
        // White gets back to even once: the later fall counts
        let r = rows(&[0, -300, 50, 40, 20, -500]);
        assert_eq!(
            turning_ply(&r, Color::White, GameResult::BlackWins),
            Some(4)
        );
        // the fall shows only after the winner's reply: the loser's move before it
        let r = rows(&[0, 0, 0, 0, -500, -500]);
        assert_eq!(
            turning_ply(&r, Color::White, GameResult::BlackWins),
            Some(2)
        );
        // Black loses: ply 3 is Black's
        let r = rows(&[0, 0, 0, 0, 500, 600]);
        assert_eq!(
            turning_ply(&r, Color::White, GameResult::WhiteWins),
            Some(3)
        );
        // a game with Black to move first: Black's one move since level that lost anything
        // (the rule of 10bl: the biggest mistake, not the last move from a level position)
        assert_eq!(
            turning_ply(&r, Color::Black, GameResult::WhiteWins),
            Some(4)
        );
        // it is the one flagged row of the game
        let g = game(&FOUR, &[], TimeControl::Unknown);
        let f = facts_of(
            &rows(&[0, 0, 0, -600, -600]),
            &g,
            &GradeThresholds::default(),
        )
        .expect("facts");
        assert_eq!(
            f.iter().map(|m| m.turning_point).collect::<Vec<_>>(),
            [false, false, true, false]
        );
    }

    #[test]
    fn s10bl_1_lost_at_is_the_losers_biggest_mistake_since_the_game_was_last_level() {
        let white_loses =
            |cps: &[i32]| turning_ply(&rows(cps), Color::White, GameResult::BlackWins);
        // already worse when it happens: the big mistake (ply 4), not the last move from level
        assert_eq!(white_loses(&[0, 0, -100, -100, -150, -900]), Some(4));
        // the slip that left level (ply 2) is small, the one after it is big
        assert_eq!(white_loses(&[0, 0, 0, -100, -100, -900]), Some(4));
        // two mistakes of the same size (plies 2 and 4): the earlier one
        assert_eq!(white_loses(&[0, -100, -100, -300, -100, -300]), Some(2));
        // no move of the loser's after the last level position: their last move up to there
        assert_eq!(white_loses(&[0, 0, -900]), Some(0));
        // their moves after it lost nothing: their last move up to there
        assert_eq!(white_loses(&[0, 0, -600, -600]), Some(0));
    }

    #[test]
    fn s10an_17_no_turning_point_on_a_draw_or_when_the_loser_was_never_even() {
        let fall = rows(&[0, 0, -500, -500]);
        assert_eq!(turning_ply(&fall, Color::White, GameResult::Draw), None);
        assert_eq!(
            turning_ply(&fall, Color::White, GameResult::Unfinished),
            None
        );
        // White was worse from the first position to the last
        let never = rows(&[-100, -200, -500, -900]);
        assert_eq!(
            turning_ply(&never, Color::White, GameResult::BlackWins),
            None
        );
        // lost on time while still ahead
        let flagged = rows(&[0, -500, 300, 300]);
        assert_eq!(
            turning_ply(&flagged, Color::White, GameResult::BlackWins),
            None
        );
        // Black was even only before White's first move: their mistake after it is the answer
        // (the rule of 10bl: their moves from the last level position on)
        let r = rows(&[0, 300, 600]);
        assert_eq!(
            turning_ply(&r, Color::White, GameResult::WhiteWins),
            Some(1)
        );
        // and no answer when they made no move at all after standing level
        let r = rows(&[0, 600]);
        assert_eq!(turning_ply(&r, Color::White, GameResult::WhiteWins), None);
    }

    fn facts_with(ply: u32, reason: Option<MistakeReason>, turning_point: bool) -> MoveFacts {
        MoveFacts {
            ply,
            piece: Piece::Pawn,
            kinds: MoveKinds::default(),
            phase: Phase::Opening,
            clock_share: None,
            gap: None,
            difficulty: 0,
            only_move: false,
            reason,
            turning_point,
            themes: 0,
        }
    }

    #[test]
    fn s10an_22_the_summary_counts_own_games_and_the_users_side_only() {
        use MistakeReason::{HungPiece, Silly};
        let facts = vec![
            facts_with(0, Some(Silly), false),
            facts_with(1, Some(HungPiece), false),
            facts_with(2, Some(HungPiece), true),
            facts_with(3, None, false),
        ];
        let own = game(&FOUR, &[], TimeControl::Unknown);
        let with = |origin, my_color| StoredGame {
            details: GameDetails {
                origin,
                ..GameDetails::default()
            },
            my_color,
            ..own.clone()
        };
        let study = with(Origin::Study, None);
        let engine = with(Origin::Engine, Some(Color::White));
        let sideless = with(Origin::Own, None);
        let black = with(Origin::Own, Some(Color::Black));
        let all = [&own, &study, &engine, &sideless, &black];
        let found = summary(all.into_iter().map(|g| (g, facts.as_slice())));
        assert_eq!((found.games, found.moves, found.weak), (2, 4, 3));
        assert_eq!(
            found.reasons.len(),
            9,
            "every reason is listed, zeros included"
        );
        let count = |r| found.reasons.iter().find(|(x, _)| *x == r).map(|(_, n)| *n);
        // White: Silly on ply 0, HungPiece on ply 2. Black: HungPiece on ply 1
        assert_eq!((count(Silly), count(HungPiece)), (Some(1), Some(2)));
        assert_eq!(found.turning_points, 1, "only White's ply 2 was the user's");
        assert_eq!(
            (found.study_left_out, found.engine_left_out, found.sideless),
            (1, 1, 1)
        );
        assert_eq!(
            reason_counts(&facts, Color::White, Color::White),
            vec![(HungPiece, 1), (Silly, 1)]
        );
        assert_eq!(
            reason_counts(&facts, Color::White, Color::Black),
            vec![(HungPiece, 1)]
        );
    }

    #[test]
    fn s10an_mutants_the_summary_counts_the_users_moves_of_a_game_with_an_odd_number_of_plies() {
        use MistakeReason::{HungPiece, Silly};
        // White moved twice and Black once: only White's two are the user's
        let facts = vec![
            facts_with(0, Some(Silly), false),
            facts_with(1, Some(HungPiece), true),
            facts_with(2, None, false),
        ];
        let own = game(&FOUR[..3], &[], TimeControl::Unknown);
        let found = summary([(&own, facts.as_slice())]);
        assert_eq!((found.games, found.moves, found.weak), (1, 2, 1));
        assert_eq!(found.turning_points, 0, "Black's turning point is not his");
        let black = StoredGame {
            my_color: Some(Color::Black),
            ..own
        };
        let found = summary([(&black, facts.as_slice())]);
        assert_eq!((found.moves, found.weak, found.turning_points), (1, 1, 1));
    }

    #[test]
    fn s10an_mutants_facts_need_one_eval_more_than_there_are_plies() {
        let g = game(&FOUR, &[], TimeControl::Unknown);
        let t = GradeThresholds::default();
        assert!(facts_of(&rows(&[0, 0, 0, 0, 0]), &g, &t).is_some());
        // an eval missing, or one too many, with the moves there
        assert_eq!(facts_of(&rows(&[0, 0, 0, 0]), &g, &t), None);
        assert_eq!(facts_of(&rows(&[0, 0, 0, 0, 0, 0]), &g, &t), None);
        // no moves at all, with the one eval of the start position
        let none = game(&[], &[], TimeControl::Unknown);
        assert_eq!(facts_of(&rows(&[0]), &none, &t), None);
        // graded moves are asked the same way: rows and grades must both fit the plies
        let graded = grade_game_with(
            &rows(&[0, 0, 0, 0, 0]),
            &g.plies,
            first_mover(&g.plies),
            &[None; 5],
            &t,
        );
        assert!(facts_graded(&rows(&[0, 0, 0, 0, 0]), &g, &graded).is_some());
        assert_eq!(facts_graded(&rows(&[0, 0, 0, 0]), &g, &graded), None);
        assert_eq!(
            facts_graded(&rows(&[0, 0, 0, 0, 0]), &g, &graded[..3]),
            None
        );
        assert_eq!(facts_graded(&rows(&[0, 0, 0, 0]), &g, &graded[..3]), None);
    }

    #[test]
    fn s10an_mutants_a_king_step_out_of_check_that_leaves_a_piece_nobody_attacked_hung_it() {
        // the black queen on c4 gives check; stepping to e3 leaves a piece to be taken that no
        // capture reached before, so it is a hung piece and not an ignored threat
        let p = pos("r1b1k2r/p1n1b1pp/3p4/1ppP4/2qP2pP/QP4B1/P3KP2/RN3BNR w kq - 1 18");
        assert!(p.is_check());
        assert!(hangs_a_piece(&p, &mv(&p, "e2e3")));
    }

    #[test]
    fn s10an_mutants_a_move_kind_set_does_not_lose_a_kind_it_already_has() {
        let capture = MoveKinds::CAPTURE;
        let check = MoveKinds::CHECK;
        assert_eq!(capture.with(capture), capture);
        let both = capture.with(check);
        assert_eq!(both.with(check), both);
        assert_eq!(both.with(capture).bits(), capture.bits() | check.bits());
    }

    #[test]
    fn s10an_18_names_read_back() {
        for r in MistakeReason::ALL {
            assert_eq!(MistakeReason::from_name(r.name()), Some(r));
            assert!(!r.label().is_empty());
        }
        for p in Piece::ALL {
            assert_eq!(Piece::from_name(p.name()), Some(p));
        }
        for p in Phase::ALL {
            assert_eq!(Phase::from_name(p.name()), Some(p));
        }
        for bits in 0..16 {
            assert_eq!(MoveKinds::from_bits(bits).map(MoveKinds::bits), Some(bits));
        }
        assert_eq!(MoveKinds::from_bits(16), None);
        assert_eq!(Piece::from_name("x"), None);
    }
}
