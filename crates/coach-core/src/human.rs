//! Human-like levels (Step 10aj): Easy, Mid and Best play like the opponents a player met in
//! their last 50 analysed games. A profile is counts: how often those opponents found a good move
//! in each kind of position, which kinds of mistake they made, how often they played a book move
//! and how long they thought. Every rule is written down in `docs/levels.md`.
//!
//! Nothing here is fitted and nothing is tuned to one person. A profile holds counts and shares
//! only: no names, no game ids, no positions.

use crate::book;
use crate::cards::{GameStats, RULES_VERSION};
use crate::details::Origin;
use crate::error::{EngineError, StoreError};
use crate::grades::{Grade, grade_game_with};
use crate::history;
use crate::human2::speeds::{Counts, SpeedBot};
use crate::labels::{first_mover, mover};
use crate::levels::SplitMix64;
use crate::material::{find_move, position};
use crate::model::{Color, Fen, GameId, Limits, MapLine, PlyEval, StoredGame, TimeControl, UserId};
use crate::movefacts::{
    FACTS_VERSION, MistakeReason, ONLY_MOVE_GAP, PROFILE_FACTS_VERSION, ReasonInput, reason,
};
use crate::movemap::{grade_map, lines_for_map, map_limits};
use crate::ports::{Engine, Store};
use crate::winchance::GradeThresholds;
use shakmaty::Position;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::task::Poll;

pub use text::{file_line, lines_text, parse_lines, saved_file};

pub mod check;
mod text;

/// The one search behind a profile and behind a move in play: every legal move to this depth ...
pub const SEARCH_DEPTH: u8 = 12;
/// ... stopped after this many nodes, since a rare position needs tens of millions to finish.
pub const SEARCH_NODES: u64 = 2_000_000;
/// The tiers come from this many of the newest analysed games.
pub const LAST_GAMES: usize = 50;
/// A position group with fewer moves than this in a tier uses the tier's overall share.
pub const MIN_GROUP_MOVES: u32 = 20;
/// Good-or-better moves (1, 2, 3 or 4, 5 or more) times a capture or quiet best move.
pub const GROUPS: usize = 8;
/// A think is never longer than this part of the clock that is left.
pub const THINK_CAP_PARTS: u64 = 10;
/// Think shares are kept as whole numbers of this many parts of the base time.
pub const SHARE_PARTS: u32 = 100_000;
/// How many moves of each searched line are kept: the grade rules read 8.
pub const KEPT_PV: usize = 10;

/// Why a profile could not be built or read.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum HumanError {
    #[error("a profile needs {LAST_GAMES} analysed games; there are {0}")]
    TooFew(usize),
    #[error("a profile of the new human levels needs 100 analysed games; there are {0}")]
    TooFewNew(usize),
    #[error("a position has no saved search that fits it: {0}")]
    Missing(String),
    #[error("the engine failed: {0}")]
    Engine(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the saved profile cannot be read: {0}")]
    Damaged(String),
}

/// One of the three opponents a profile plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Easy,
    Mid,
    Best,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Easy, Tier::Mid, Tier::Best];

    pub fn name(self) -> &'static str {
        match self {
            Tier::Easy => "easy",
            Tier::Mid => "mid",
            Tier::Best => "best",
        }
    }

    /// The name the screens show.
    pub fn label(self) -> &'static str {
        match self {
            Tier::Easy => "Easy",
            Tier::Mid => "Mid",
            Tier::Best => "Best",
        }
    }

    pub fn from_name(name: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.name() == name)
    }

    pub fn index(self) -> usize {
        match self {
            Tier::Easy => 0,
            Tier::Mid => 1,
            Tier::Best => 2,
        }
    }

    /// Its games, as places among the last 50 sorted by the opponent's accuracy, worst first:
    /// ranks 1 to 30, 11 to 40 and 21 to 50.
    fn places(self) -> std::ops::Range<usize> {
        let from = self.index() * 10;
        from..from + 30
    }
}

/// A kind of mistake, as the profile's table counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    MissedMate,
    HungPiece,
    IgnoredThreat,
    MissedOnlyMove,
    MissedWin,
    GreedyCapture,
    /// Every other weak move: the move facts' "silly", "other" and "time trouble" together.
    Slip,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::MissedMate,
        Kind::HungPiece,
        Kind::IgnoredThreat,
        Kind::MissedOnlyMove,
        Kind::MissedWin,
        Kind::GreedyCapture,
        Kind::Slip,
    ];

    pub fn from_reason(reason: MistakeReason) -> Kind {
        match reason {
            MistakeReason::MissedMate => Kind::MissedMate,
            MistakeReason::GreedyCapture => Kind::GreedyCapture,
            MistakeReason::HungPiece => Kind::HungPiece,
            MistakeReason::IgnoredThreat => Kind::IgnoredThreat,
            MistakeReason::MissedOnlyMove => Kind::MissedOnlyMove,
            MistakeReason::MissedWin => Kind::MissedWin,
            MistakeReason::TimeTrouble | MistakeReason::Silly | MistakeReason::Other => Kind::Slip,
        }
    }

    /// The word in the profile file.
    pub fn name(self) -> &'static str {
        match self {
            Kind::MissedMate => MistakeReason::MissedMate.name(),
            Kind::HungPiece => MistakeReason::HungPiece.name(),
            Kind::IgnoredThreat => MistakeReason::IgnoredThreat.name(),
            Kind::MissedOnlyMove => MistakeReason::MissedOnlyMove.name(),
            Kind::MissedWin => MistakeReason::MissedWin.name(),
            Kind::GreedyCapture => MistakeReason::GreedyCapture.name(),
            Kind::Slip => "slip",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::MissedMate => MistakeReason::MissedMate.label(),
            Kind::HungPiece => MistakeReason::HungPiece.label(),
            Kind::IgnoredThreat => MistakeReason::IgnoredThreat.label(),
            Kind::MissedOnlyMove => MistakeReason::MissedOnlyMove.label(),
            Kind::MissedWin => MistakeReason::MissedWin.label(),
            Kind::GreedyCapture => MistakeReason::GreedyCapture.label(),
            Kind::Slip => "Slip",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    pub fn index(self) -> usize {
        match self {
            Kind::MissedMate => 0,
            Kind::HungPiece => 1,
            Kind::IgnoredThreat => 2,
            Kind::MissedOnlyMove => 3,
            Kind::MissedWin => 4,
            Kind::GreedyCapture => 5,
            Kind::Slip => 6,
        }
    }
}

/// One legal move of a searched position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub uci: String,
    pub grade: Grade,
    /// Graded Good or better.
    pub good: bool,
    /// Why it is weak; `None` for a good move.
    pub kind: Option<Kind>,
}

/// Every legal move of a position after the one search, best first for the side to move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// The best move takes something.
    pub capture: bool,
    pub moves: Vec<Candidate>,
}

impl Judged {
    pub fn good_count(&self) -> usize {
        self.moves.iter().filter(|m| m.good).count()
    }

    /// The position's group.
    pub fn group(&self) -> usize {
        group(self.good_count(), self.capture)
    }
}

/// The group of a position with `good` good-or-better moves whose best move takes something or not.
pub fn group(good: usize, capture: bool) -> usize {
    let size = match good {
        0 | 1 => 0,
        2 => 1,
        3 | 4 => 2,
        _ => 3,
    };
    size * 2 + usize::from(capture)
}

/// "1 good move, quiet".
pub fn group_name(group: usize) -> String {
    let size = [
        "1 good move",
        "2 good moves",
        "3-4 good moves",
        "5+ good moves",
    ]
    .get(group / 2)
    .copied()
    .unwrap_or("?");
    let best = if group % 2 == 1 { "capture" } else { "quiet" };
    format!("{size}, {best}")
}

/// What the engine is asked about a position: every legal move, to the profile's depth and node
/// cap. `None` when there is no legal move.
pub fn search_limits(fen: &Fen) -> Option<Limits> {
    map_limits(fen, SEARCH_DEPTH).map(|limits| Limits {
        nodes: Some(SEARCH_NODES),
        ..limits
    })
}

/// The one search of the last of `positions`, which `moves` lead to from the first: the same for
/// a profile and for a move in play. Empty when it has no legal move.
pub async fn search<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
) -> Result<Vec<MapLine>, EngineError> {
    let Some((fen, limits)) = positions
        .last()
        .and_then(|fen| Some((fen, search_limits(fen)?)))
    else {
        return Ok(Vec::new());
    };
    let analysis = history::search(engine, positions, moves, limits).await?;
    let mut lines = lines_for_map(fen, &analysis);
    for line in &mut lines {
        line.pv.truncate(KEPT_PV);
    }
    Ok(lines)
}

/// Grades every move of one search of `fen` and gives each weak one its kind, by the move facts'
/// rule: its reply is the next move of its own line. No book and no earlier move are told to the
/// grade rules, so a profile and a game judge alike. `None` when no line is a legal move.
pub fn judge(fen: &Fen, lines: &[MapLine]) -> Option<Judged> {
    let thresholds = GradeThresholds::default();
    let graded = grade_map(fen, lines, None, false, &thresholds);
    let pos = position(fen)?;
    let best = graded.first()?;
    let capture = find_move(&pos, &best.uci)?.is_capture();
    let gap = graded
        .get(1)
        .filter(|_| pos.legal_moves().len() > 1)
        .map(|second| best.before - second.after);
    let only_move = gap.is_some_and(|g| g >= ONLY_MOVE_GAP);
    let moves = graded
        .iter()
        .filter_map(|m| {
            let mv = find_move(&pos, &m.uci)?;
            let line = lines.iter().find(|l| l.uci == m.uci)?;
            // the clock and the difficulty only choose between kinds that are all a Slip
            let kind = reason(&ReasonInput {
                grade: m.grade,
                rule: m.rule,
                before: &pos,
                played: &mv,
                reply: line.pv.get(1).map(String::as_str),
                only_move,
                clock_share: None,
                difficulty: 0,
            })
            .map(Kind::from_reason);
            Some(Candidate {
                uci: m.uci.clone(),
                grade: m.grade,
                good: kind.is_none(),
                kind,
            })
        })
        .collect();
    Some(Judged { capture, moves })
}

/// Cases of one thing, and how many of them it happened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Count {
    pub moves: u32,
    /// Good-or-better moves of a group, or book moves of a move number.
    pub hit: u32,
}

impl Count {
    fn add(&mut self, hit: bool) {
        self.moves += 1;
        self.hit += u32::from(hit);
    }

    fn share(self) -> f64 {
        if self.moves == 0 {
            0.0
        } else {
            f64::from(self.hit) / f64::from(self.moves)
        }
    }
}

/// One think that was seen `count` times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Think {
    /// The time used, in `SHARE_PARTS` of the game's base time.
    pub share: u32,
    /// The game had the profile's most common time control.
    pub common: bool,
    /// The clock of its game, base and increment in seconds (Step 10bh); `None` in a profile that
    /// does not keep it.
    pub clock: Option<(u32, u32)>,
    pub count: u32,
}

/// What one tier's opponents did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TierProfile {
    pub games: u32,
    /// Their moves outside the book where more than one move was legal.
    pub moves: u32,
    /// How many of those were Good or better.
    pub good: u32,
    pub groups: [Count; GROUPS],
    /// The weak ones by `Kind::ALL`.
    pub kinds: [u32; 7],
    /// By move number (the first entry is move 1): all their moves, and the book ones.
    pub book: Vec<Count>,
    /// Their thinks, shortest first.
    pub think: Vec<Think>,
}

impl TierProfile {
    /// The share of their moves that were Good or better, 0 to 1.
    pub fn good_share(&self) -> f64 {
        Count {
            moves: self.moves,
            hit: self.good,
        }
        .share()
    }

    /// The chance of a good-or-better move in a group: the group's own share, or the tier's when
    /// the group has fewer than 20 moves.
    pub fn group_share(&self, group: usize) -> f64 {
        match self.groups.get(group) {
            Some(count) if count.moves >= MIN_GROUP_MOVES => count.share(),
            _ => self.good_share(),
        }
    }

    /// The chance of a book move at a move number; 0 where none was seen.
    pub fn book_chance(&self, number: u32) -> f64 {
        number
            .checked_sub(1)
            .and_then(|i| self.book.get(i as usize))
            .map_or(0.0, |c| c.share())
    }

    /// The middle think, in `SHARE_PARTS`; `None` without any.
    pub fn think_median(&self) -> Option<u32> {
        let total: u32 = self.think.iter().map(|t| t.count).sum();
        let middle = total.div_ceil(2);
        let mut sorted = self.think.clone();
        sorted.sort_by_key(|t| t.share);
        let mut seen = 0;
        sorted
            .iter()
            .find(|t| {
                seen += t.count;
                seen >= middle
            })
            .map(|t| t.share)
    }
}

/// Everything a profile file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// The day it was built.
    pub built: String,
    pub games: u32,
    /// The grade rules and move facts it was built with.
    pub rules_version: u32,
    pub facts_version: u32,
    /// The limits of its searches.
    pub depth: u8,
    pub nodes: u64,
    /// The most common time control of its games: base and increment in seconds.
    pub clock: Option<(u32, u32)>,
    /// By `Tier::ALL`.
    pub tiers: [TierProfile; 3],
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            built: String::new(),
            games: 0,
            rules_version: RULES_VERSION,
            facts_version: FACTS_VERSION,
            depth: SEARCH_DEPTH,
            nodes: SEARCH_NODES,
            clock: None,
            tiers: Default::default(),
        }
    }
}

impl Profile {
    pub fn tier(&self, tier: Tier) -> &TierProfile {
        let [easy, mid, best] = &self.tiers;
        match tier {
            Tier::Easy => easy,
            Tier::Mid => mid,
            Tier::Best => best,
        }
    }

    /// Built with other grade rules or move facts than the code has now.
    pub fn outdated(&self) -> bool {
        self.rules_version != RULES_VERSION
            || !(PROFILE_FACTS_VERSION..=FACTS_VERSION).contains(&self.facts_version)
    }
}

/// One position a profile searches: the positions from the game's start up to it, and the moves
/// between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub positions: Vec<Fen>,
    pub moves: Vec<String>,
}

impl Wanted {
    /// What the answer depends on, and so the key it is saved under: the position, and the moves
    /// to it once it has repeated (Step 10am: only then is the engine told them).
    pub fn key(&self) -> String {
        let position = self.positions.last().map_or("", |f| f.0.as_str());
        match self.positions.first() {
            Some(start) if history::first_repeat(&self.positions).is_some() => {
                format!(
                    "{position} after {} moves {}",
                    start.0,
                    self.moves.join(" ")
                )
            }
            _ => position.to_owned(),
        }
    }
}

/// One move of an opponent, as a profile reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct GameMove {
    /// The move number, as players count it.
    pub number: u32,
    /// It was graded Book.
    pub book: bool,
    pub played: String,
    /// The position to search; `None` for a book move and where one move was legal.
    pub search: Option<Wanted>,
    /// The time it took, as a share of the base time; `None` without clocks.
    pub think: Option<f64>,
}

/// Whose moves a profile counts. The levels are the same games either way: they are ranked by the
/// opponent's accuracy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Whose {
    /// The opponents the player met: what the levels play like.
    #[default]
    Opponents,
    /// The player's own moves (the twin games of Step 10as).
    Own,
}

/// One analysed own game: the opponent's accuracy, and the moves of the side a profile counts.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileGame {
    /// The opponent's, whoever's moves are counted.
    pub accuracy: f64,
    pub clock: Option<(u32, u32)>,
    pub moves: Vec<GameMove>,
}

/// The move number of a position, as players count it.
pub fn move_number(fen: &Fen) -> u32 {
    fen.0
        .split_whitespace()
        .nth(5)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// The time the move at `i` took, as a share of the base time: the clock before it (the mover's
/// previous clock, or the base time on the first move) less the clock after it, plus the
/// increment. A clock that went up by more than the increment counts as 0.
fn think_share(game: &StoredGame, i: usize) -> Option<f64> {
    let TimeControl::Clock {
        base_secs,
        increment_secs,
    } = game.time_control
    else {
        return None;
    };
    let base = f64::from(base_secs) * 1000.0;
    if base <= 0.0 {
        return None;
    }
    let before = match i.checked_sub(2) {
        Some(previous) => f64::from(game.plies.get(previous)?.clock_ms?),
        None => base,
    };
    let after = f64::from(game.plies.get(i)?.clock_ms?);
    let used = before - after + f64::from(increment_secs) * 1000.0;
    Some(used.max(0.0) / base)
}

/// What makes two thinks the same one: share of the base time, the common clock or not, its clock.
type ThinkKey = (u32, bool, Option<(u32, u32)>);

/// The base time and increment of a clock, in seconds; `None` without one.
fn clock_of(control: TimeControl) -> Option<(u32, u32)> {
    match control {
        TimeControl::Clock {
            base_secs,
            increment_secs,
        } if base_secs > 0 => Some((base_secs, increment_secs)),
        _ => None,
    }
}

/// One analysed own game as a profile reads it; `None` for a game that is not one, whose side is
/// unknown, or that lacks an eval for every position.
pub fn profile_game(game: &StoredGame, rows: &[PlyEval], accuracy: f64) -> Option<ProfileGame> {
    profile_game_of(game, rows, accuracy, Whose::Opponents)
}

/// `profile_game` with the moves of `whose` side. `accuracy` is the opponent's either way.
pub fn profile_game_of(
    game: &StoredGame,
    rows: &[PlyEval],
    accuracy: f64,
    whose: Whose,
) -> Option<ProfileGame> {
    let me = game.my_color?;
    if game.details.origin != Origin::Own
        || game.plies.is_empty()
        || rows.len() != game.plies.len() + 1
    {
        return None;
    }
    let first = first_mover(&game.plies);
    let seconds: Vec<_> = rows.iter().map(|r| r.second).collect();
    let thresholds = GradeThresholds::default();
    let graded = grade_game_with(rows, &game.plies, first, &seconds, &thresholds);
    let counted = match whose {
        Whose::Opponents => other(me),
        Whose::Own => me,
    };
    let positions: Vec<Fen> = game.plies.iter().map(|p| p.fen_before.clone()).collect();
    let played: Vec<String> = game.plies.iter().map(|p| p.uci.clone()).collect();
    let moves = game
        .plies
        .iter()
        .zip(&graded)
        .enumerate()
        .filter(|(i, _)| u32::try_from(*i).is_ok_and(|n| mover(first, n) == counted))
        .map(|(i, (ply, graded))| {
            let book = graded.grade == Grade::Book;
            let search = (!book && ply.fen_before.legal_ucis().len() > 1).then(|| Wanted {
                positions: positions.get(..=i).unwrap_or_default().to_vec(),
                moves: played.get(..i).unwrap_or_default().to_vec(),
            });
            GameMove {
                number: move_number(&ply.fen_before),
                book,
                played: ply.uci.clone(),
                search,
                think: think_share(game, i),
            }
        })
        .collect();
    let clock = clock_of(game.time_control);
    Some(ProfileGame {
        accuracy,
        clock,
        moves,
    })
}

/// One analysed own game of a player, as it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Counted {
    pub id: GameId,
    pub game: StoredGame,
    /// The player's side.
    pub me: Color,
    pub rows: Vec<PlyEval>,
    /// The app's stored numbers of the game.
    pub stats: GameStats,
    /// The opponent's stored accuracy: what the levels are ranked by.
    pub accuracy: f64,
}

impl Counted {
    /// The game as a profile reads the moves of `whose` side.
    pub fn profile(&self, whose: Whose) -> Option<ProfileGame> {
        profile_game_of(&self.game, &self.rows, self.accuracy, whose)
    }
}

fn other(color: Color) -> Color {
    match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    }
}

/// Every analysed own game of `user`, newest first (of two of one moment, the one saved last).
pub async fn load_games<S: Store>(
    store: &S,
    user: &UserId,
) -> Result<Vec<ProfileGame>, StoreError> {
    load_games_of(store, user, Whose::Opponents).await
}

/// `load_games` with the moves of `whose` side.
pub async fn load_games_of<S: Store>(
    store: &S,
    user: &UserId,
    whose: Whose,
) -> Result<Vec<ProfileGame>, StoreError> {
    Ok(load_counted(store, user)
        .await?
        .iter()
        .filter_map(|c| c.profile(whose))
        .collect())
}

/// The games behind `load_games`, in the same order, as they are stored.
pub async fn load_counted<S: Store>(store: &S, user: &UserId) -> Result<Vec<Counted>, StoreError> {
    let mut games = Vec::new();
    for id in store.game_ids(user).await? {
        if let Some(found) = counted_game(store, user, id).await? {
            games.push(found);
        }
    }
    games.sort_by_key(|c| std::cmp::Reverse((c.game.played_at, c.id.0)));
    Ok(games)
}

/// The newest `last` of `games` (newest first) that were played at `clock`.
pub fn newest_of_clock(games: Vec<Counted>, clock: TimeControl, last: usize) -> Vec<Counted> {
    games
        .into_iter()
        .filter(|c| c.game.time_control == clock)
        .take(last)
        .collect()
}

/// How many games `load_games` would find, counting no further than `limit`: what the Play
/// screen needs to know is whether he has enough, so it does not read his whole library.
pub async fn count_games<S: Store>(
    store: &S,
    user: &UserId,
    limit: usize,
) -> Result<usize, StoreError> {
    let mut found = 0;
    for id in store.game_ids(user).await? {
        if found >= limit {
            break;
        }
        if counted_game(store, user, id).await?.is_some() {
            found += 1;
        }
    }
    Ok(found)
}

/// The own games of each speed: the analysed ones a profile counts, no further than `limit` of
/// each, and all of them. A game whose speed has enough is not read any further.
pub async fn count_speeds<S: Store>(
    store: &S,
    user: &UserId,
    limit: usize,
) -> Result<Counts, StoreError> {
    let mut counts = Counts::default();
    for id in store.game_ids(user).await? {
        let game = store.game(user, id).await?;
        if game.details.origin != Origin::Own {
            continue;
        }
        let clock = clock_of(game.time_control);
        counts.own.add(clock);
        counts
            .played
            .push((clock, game.played_at.date().to_string()));
        let full = SpeedBot::ALL
            .into_iter()
            .filter(|b| b.takes(clock))
            .all(|b| counts.analysed.of(b) >= limit);
        if !full && counted_from(store, id, game).await?.is_some() {
            counts.analysed.add(clock);
        }
    }
    counts.analysed.cap(limit);
    Ok(counts)
}

/// One game as the profile counts it; `None` when it does not count (not his own, not analysed,
/// or without what a profile reads).
async fn counted_game<S: Store>(
    store: &S,
    user: &UserId,
    id: GameId,
) -> Result<Option<Counted>, StoreError> {
    let game = store.game(user, id).await?;
    counted_from(store, id, game).await
}

/// `counted_game` of a game that is read already.
async fn counted_from<S: Store>(
    store: &S,
    id: GameId,
    game: StoredGame,
) -> Result<Option<Counted>, StoreError> {
    let (Origin::Own, Some(me)) = (game.details.origin, game.my_color) else {
        return Ok(None);
    };
    let Some(stats) = store.game_stats(id).await? else {
        return Ok(None);
    };
    let Some(accuracy) = stats.accuracy(other(me)) else {
        return Ok(None);
    };
    let rows = store.ply_evals(id).await?;
    let found = Counted {
        id,
        game,
        me,
        rows,
        stats,
        accuracy,
    };
    Ok(found.profile(Whose::Opponents).is_some().then_some(found))
}

/// The games of each tier, from `games` newest first: the last 50 ranked by the opponent's
/// accuracy, worst first, then ranks 1 to 30 (Easy), 11 to 40 (Mid) and 21 to 50 (Best).
pub fn tiers_of(games: &[ProfileGame]) -> [Vec<&ProfileGame>; 3] {
    let mut ranked: Vec<&ProfileGame> = games.iter().take(LAST_GAMES).collect();
    // a stable sort: of two equal accuracies the newer game ranks first
    ranked.sort_by(|a, b| a.accuracy.total_cmp(&b.accuracy));
    Tier::ALL.map(|tier| {
        ranked
            .iter()
            .skip(tier.places().start)
            .take(tier.places().len())
            .copied()
            .collect()
    })
}

/// The positions the last 50 games need searched, each once, in the games' order.
pub fn wanted(games: &[ProfileGame]) -> Vec<&Wanted> {
    wanted_of(games, LAST_GAMES)
}

/// The positions the newest `last` games need searched, each once, in the games' order.
pub fn wanted_of(games: &[ProfileGame], last: usize) -> Vec<&Wanted> {
    let mut seen = HashSet::new();
    games
        .iter()
        .take(last)
        .flat_map(|g| &g.moves)
        .filter_map(|m| m.search.as_ref())
        .filter(|w| seen.insert(w.key()))
        .collect()
}

/// The time control most of the newest `last` games have; of two as common, the one met first (the
/// newer).
pub(crate) fn common_clock(games: &[ProfileGame], last: usize) -> Option<(u32, u32)> {
    let mut counts: Vec<((u32, u32), u32)> = Vec::new();
    for clock in games.iter().take(last).filter_map(|g| g.clock) {
        match counts.iter_mut().find(|(c, _)| *c == clock) {
            Some((_, n)) => *n += 1,
            None => counts.push((clock, 1)),
        }
    }
    counts
        .iter()
        .rev()
        .max_by_key(|(_, n)| *n)
        .map(|(clock, _)| *clock)
}

/// What a level's games show besides their rolled moves: how many games, the book moves by move
/// number and the thinks. `clock` is the profile's most common time control. The rest of the
/// counts are left at zero. `keep_clocks`: each think keeps the clock of its game.
pub(crate) fn habits(
    games: &[&ProfileGame],
    clock: Option<(u32, u32)>,
    keep_clocks: bool,
) -> TierProfile {
    let mut counted = TierProfile {
        games: u32::try_from(games.len()).unwrap_or(u32::MAX),
        ..TierProfile::default()
    };
    let mut thinks: BTreeMap<ThinkKey, u32> = BTreeMap::new();
    for game in games {
        let common = game.clock.is_some() && game.clock == clock;
        let kept = game.clock.filter(|_| keep_clocks);
        for m in &game.moves {
            let at = m.number.max(1) as usize;
            // one count for every move number up to this one
            counted
                .book
                .resize(counted.book.len().max(at), Count::default());
            if let Some(count) = counted.book.get_mut(at - 1) {
                count.add(m.book);
            }
            if let Some(share) = m.think {
                let share = (share * f64::from(SHARE_PARTS))
                    .round()
                    .clamp(0.0, f64::from(u32::MAX));
                // whole and in range after the clamp
                *thinks.entry((share as u32, common, kept)).or_insert(0) += 1;
            }
        }
    }
    counted.think = thinks
        .into_iter()
        .map(|((share, common, clock), count)| Think {
            share,
            common,
            clock,
            count,
        })
        .collect();
    counted
}

/// Counts a profile from the games (newest first) and the saved searches, by `Wanted::key`.
pub fn build(
    games: &[ProfileGame],
    answers: &HashMap<String, Vec<MapLine>>,
    built: &str,
) -> Result<Profile, HumanError> {
    if games.len() < LAST_GAMES {
        return Err(HumanError::TooFew(games.len()));
    }
    let clock = common_clock(games, LAST_GAMES);
    let mut profile = Profile {
        built: built.to_owned(),
        games: u32::try_from(LAST_GAMES).unwrap_or(u32::MAX),
        clock,
        ..Profile::default()
    };
    for (counted, games) in profile.tiers.iter_mut().zip(tiers_of(games)) {
        *counted = habits(&games, clock, false);
        for m in games.iter().flat_map(|game| &game.moves) {
            let Some(wanted) = &m.search else { continue };
            let key = wanted.key();
            let found = wanted
                .positions
                .last()
                .zip(answers.get(&key))
                .and_then(|(fen, lines)| judge(fen, lines))
                .and_then(|judged| {
                    let played = judged.moves.iter().find(|c| c.uci == m.played)?;
                    Some((judged.group(), played.good, played.kind))
                });
            let Some((group, good, kind)) = found else {
                return Err(HumanError::Missing(key));
            };
            counted.moves += 1;
            counted.good += u32::from(good);
            if let Some(count) = counted.groups.get_mut(group) {
                count.add(good);
            }
            if let Some(n) = kind.and_then(|k| counted.kinds.get_mut(k.index())) {
                *n += 1;
            }
        }
    }
    Ok(profile)
}

/// How far a remake has got, in positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub total: usize,
    /// Answered so far, from the saved searches or searched now.
    pub done: usize,
    /// Searched now.
    pub searched: usize,
}

/// What a remake made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remade {
    pub profile: Profile,
    pub positions: usize,
    pub searched: usize,
}

/// Runs every future at once and returns when all are done.
pub(crate) async fn all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    // a future is polled until it is ready; here several share one task, so no runtime is needed
    let mut waiting: Vec<Option<Pin<Box<F>>>> =
        futures.into_iter().map(|f| Some(Box::pin(f))).collect();
    let mut done = Vec::with_capacity(waiting.len());
    std::future::poll_fn(move |context| {
        for slot in &mut waiting {
            if let Some(future) = slot
                && let Poll::Ready(output) = future.as_mut().poll(context)
            {
                done.push(output);
                *slot = None;
            }
        }
        if waiting.iter().all(Option::is_none) {
            Poll::Ready(std::mem::take(&mut done))
        } else {
            Poll::Pending
        }
    })
    .await
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The search of every wanted position: saved ones are read, the others searched (at most `jobs`
/// at once) and saved as they arrive, so a run that stops goes on from where it was.
pub async fn answers<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    wanted: &[&Wanted],
    jobs: usize,
    on_progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<(HashMap<String, Vec<MapLine>>, Progress), HumanError> {
    let mut answers = HashMap::new();
    let mut missing = VecDeque::new();
    for position in wanted {
        let key = position.key();
        match store.human_search(&key, SEARCH_DEPTH, SEARCH_NODES).await? {
            Some(lines) => {
                answers.insert(key, lines);
            }
            None => missing.push_back((key, *position)),
        }
    }
    let total = wanted.len();
    let progress = Progress {
        total,
        done: answers.len(),
        searched: 0,
    };
    on_progress(progress);
    let queue = Mutex::new(missing);
    // the answers so far, the progress, and the first failure (which stops every worker)
    let state = Mutex::new((answers, progress, None::<HumanError>));
    let workers = (0..jobs.max(1))
        .map(|_| async {
            loop {
                if locked(&state).2.is_some() {
                    break;
                }
                let next = locked(&queue).pop_front();
                let Some((key, position)) = next else { break };
                let found = one(store, engine, &key, position).await;
                let mut held = locked(&state);
                match found {
                    Ok(lines) => {
                        held.0.insert(key, lines);
                        held.1.done += 1;
                        held.1.searched += 1;
                        on_progress(held.1);
                    }
                    Err(e) => {
                        held.2.get_or_insert(e);
                    }
                }
            }
        })
        .collect();
    all(workers).await;
    let (answers, progress, failed) = state.into_inner().unwrap_or_else(PoisonError::into_inner);
    match failed {
        Some(error) => Err(error),
        None => Ok((answers, progress)),
    }
}

/// Rebuilds the profile of `user` from their last 50 analysed games and saves it. A position that
/// was searched before is not searched again; each new answer is saved as it arrives, so a run
/// that stops goes on from where it was. At most `jobs` searches run at once.
pub async fn remake<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    jobs: usize,
    built: &str,
    on_progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<Remade, HumanError> {
    let games = load_games(store, user).await?;
    if games.len() < LAST_GAMES {
        return Err(HumanError::TooFew(games.len()));
    }
    let wanted = wanted(&games);
    let (answers, progress) = answers(store, engine, &wanted, jobs, on_progress).await?;
    let total = wanted.len();
    let profile = build(&games, &answers, built)?;
    store.save_human_profile(user, &profile.write()).await?;
    Ok(Remade {
        profile,
        positions: total,
        searched: progress.searched,
    })
}

/// Searches one position and saves the answer.
pub(crate) async fn one<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    key: &str,
    position: &Wanted,
) -> Result<Vec<MapLine>, HumanError> {
    let lines = search(engine, &position.positions, &position.moves)
        .await
        .map_err(|e| HumanError::Engine(e.to_string()))?;
    if lines.is_empty() {
        return Err(HumanError::Engine(format!("no move found in {key}")));
    }
    store
        .save_human_search(key, SEARCH_DEPTH, SEARCH_NODES, &lines)
        .await?;
    Ok(lines)
}

/// Why a level played its move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The only legal move.
    Only,
    /// A book move.
    Book,
    /// The roll said good.
    Good,
    /// The roll said bad, and this kind of mistake was picked.
    Mistake(Kind),
    /// The roll said bad and no kind of the table was possible here.
    Inaccuracy,
    /// Nothing the roll asked for was there.
    Fallback,
}

/// A move a level chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub uci: String,
    pub why: Why,
}

/// One of `moves`, each as likely as the others.
fn any<'a>(moves: &[&'a Candidate], rng: &mut SplitMix64) -> Option<&'a Candidate> {
    moves.get(rng.below(moves.len())).copied()
}

/// The move a tier plays in a searched position. `book` are the position's book moves (none when
/// a line is practised), `number` the move number.
///
/// With the tier's chance of a book move at this number, a random book move is played if it is
/// good-or-better. Else the roll: with the group's share a random good-or-better move; otherwise
/// a kind of mistake from the tier's table, among the kinds that have a move here (a Slip only
/// from the better half of all moves), and a random move of that kind. With no such kind, a
/// random Inaccuracy.
pub fn pick(
    tier: &TierProfile,
    judged: &Judged,
    book: &[String],
    number: u32,
    rng: &mut SplitMix64,
) -> Option<Pick> {
    let chosen = |m: &Candidate, why| {
        Some(Pick {
            uci: m.uci.clone(),
            why,
        })
    };
    if let [only] = judged.moves.as_slice() {
        return chosen(only, Why::Only);
    }
    if !book.is_empty() && rng.next_f64() < tier.book_chance(number) {
        let wanted = book.get(rng.below(book.len()))?;
        if let Some(m) = judged.moves.iter().find(|m| m.uci == *wanted && m.good) {
            return chosen(m, Why::Book);
        }
    }
    let good: Vec<&Candidate> = judged.moves.iter().filter(|m| m.good).collect();
    if rng.next_f64() < tier.group_share(judged.group())
        && let Some(m) = any(&good, rng)
    {
        return chosen(m, Why::Good);
    }
    let better_half = judged.moves.len().div_ceil(2);
    let pools = Kind::ALL.map(|kind| {
        judged
            .moves
            .iter()
            .enumerate()
            .filter(|(rank, m)| m.kind == Some(kind) && (kind != Kind::Slip || *rank < better_half))
            .map(|(_, m)| m)
            .collect::<Vec<_>>()
    });
    let weights: Vec<usize> = pools
        .iter()
        .zip(tier.kinds)
        .map(|(pool, n)| if pool.is_empty() { 0 } else { n as usize })
        .collect();
    let total: usize = weights.iter().sum();
    if total > 0 {
        let mut at = rng.below(total);
        for ((kind, pool), weight) in Kind::ALL.into_iter().zip(&pools).zip(weights) {
            if at < weight {
                return chosen(any(pool, rng)?, Why::Mistake(kind));
            }
            at -= weight;
        }
    }
    let inaccurate: Vec<&Candidate> = judged
        .moves
        .iter()
        .filter(|m| m.grade == Grade::Inaccuracy)
        .collect();
    if let Some(m) = any(&inaccurate, rng) {
        return chosen(m, Why::Inaccuracy);
    }
    let every: Vec<&Candidate> = judged.moves.iter().collect();
    let pool = if good.is_empty() { &every } else { &good };
    chosen(any(pool, rng)?, Why::Fallback)
}

/// The move a tier plays in a game: the last of `positions`, which `moves` lead to from the
/// first. `use_book` is false while a book line is practised. A single legal move needs no
/// search. `Ok(None)` when there is no legal move.
pub async fn play<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
    profile: &Profile,
    tier: Tier,
    use_book: bool,
    rng: &mut SplitMix64,
) -> Result<Option<Pick>, EngineError> {
    let Some(fen) = positions.last() else {
        return Ok(None);
    };
    if let [only] = fen.legal_ucis().as_slice() {
        return Ok(Some(Pick {
            uci: only.clone(),
            why: Why::Only,
        }));
    }
    let lines = search(engine, positions, moves).await?;
    Ok(pick_from(fen, &lines, profile.tier(tier), use_book, rng))
}

/// `pick` for a position from its search: judged, with the position's book moves.
pub fn pick_from(
    fen: &Fen,
    lines: &[MapLine],
    tier: &TierProfile,
    use_book: bool,
    rng: &mut SplitMix64,
) -> Option<Pick> {
    let judged = judge(fen, lines)?;
    let book = if use_book {
        book::book_moves(fen, &[], &[])
    } else {
        Vec::new()
    };
    pick(tier, &judged, &book, move_number(fen), rng)
}

/// The clock of the game a think is wanted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameClock {
    pub base_secs: u32,
    pub increment_secs: u32,
    /// What is left on the mover's clock.
    pub left_ms: u64,
}

/// A base time is trusted for its thinks from this many of them on: the middle of 200 thinks is
/// within about a fifth of the middle of all of them (`docs/levels.md`, "Thinking time").
pub const ENOUGH_THINKS: u32 = 200;
/// From this length of a game on (base + 40 increments, in seconds) people think only a little
/// longer on a longer clock; under it, thinking shrinks faster.
pub const LONG_CLOCK_SECS: f64 = 600.0;
/// Three times the clock, 1.25 times the think: 7.7 s at 30 minutes, 6.3 s at 10.
pub const LONG_CLOCK_POWER: f64 = 0.2;
/// Half the clock, 0.73 times the think: 6.3 s at 10 minutes, 4.6 s at 5, 2.1 s at 1.
pub const SHORT_CLOCK_POWER: f64 = 0.45;

/// A clock's length as `Speed::of` counts it: the base time and 40 increments.
fn clock_length((base, increment): (u32, u32)) -> f64 {
    (f64::from(base) + 40.0 * f64::from(increment)).max(1.0)
}

/// How long people think on a clock, against a 10-minute one.
fn pace_of(clock: (u32, u32)) -> f64 {
    let length = clock_length(clock) / LONG_CLOCK_SECS;
    length.powf(if length >= 1.0 {
        LONG_CLOCK_POWER
    } else {
        SHORT_CLOCK_POWER
    })
}

/// What a think made on the clock `from` is multiplied by in a game on the clock `to`.
pub fn think_ratio(from: (u32, u32), to: (u32, u32)) -> f64 {
    pace_of(to) / pace_of(from)
}

/// How long a tier thinks, in milliseconds: `think_of` with the tier's thinks.
pub fn think_ms(
    profile: &Profile,
    tier: Tier,
    clock: Option<GameClock>,
    rng: &mut SplitMix64,
) -> u64 {
    think_of(profile.tier(tier), profile.clock, clock, rng)
}

/// The thinks a game on `here` draws from: those made at its base time when there are enough, else
/// those of the closest base time that has enough, else all of them.
fn trusted(known: Vec<(Think, (u32, u32))>, here: (u32, u32)) -> Vec<(Think, (u32, u32))> {
    let mut bases: BTreeMap<u32, u32> = BTreeMap::new();
    for (think, (base, _)) in &known {
        *bases.entry(*base).or_insert(0) += think.count;
    }
    let far = |base: u32| {
        (f64::from(base.max(1)) / f64::from(here.0.max(1)))
            .ln()
            .abs()
    };
    let closest = bases
        .iter()
        .filter(|(_, count)| **count >= ENOUGH_THINKS)
        .map(|(base, _)| *base)
        .min_by(|a, b| far(*a).total_cmp(&far(*b)));
    match closest {
        Some(base) => known.into_iter().filter(|(_, c)| c.0 == base).collect(),
        None => known,
    }
}

/// How long a level thinks, in milliseconds: one of its real thinks, brought from the clock it was
/// made on to this game's (`think_ratio`), at most a tenth of what is left. `common_control` is the
/// most common time control of the profile: the clock of the thinks a profile from before Step 10bh
/// calls common (it does not know the others', so they are left out). Without a clock the thinks
/// of that time control are used, in seconds.
pub fn think_of(
    habits: &TierProfile,
    common_control: Option<(u32, u32)>,
    clock: Option<GameClock>,
    rng: &mut SplitMix64,
) -> u64 {
    let samples: Vec<(Think, (u32, u32))> = match (clock, common_control) {
        (Some(clock), _) => {
            let here = (clock.base_secs, clock.increment_secs);
            let known: Vec<_> = habits
                .think
                .iter()
                .filter_map(|t| {
                    let own = t.clock.or(common_control.filter(|_| t.common))?;
                    Some((*t, own))
                })
                .collect();
            if known.is_empty() {
                let from = common_control.unwrap_or(here);
                habits.think.iter().map(|t| (*t, from)).collect()
            } else {
                trusted(known, here)
            }
        }
        (None, Some(common)) => {
            let any = !habits.think.iter().any(|t| t.common);
            habits
                .think
                .iter()
                .filter(|t| any || t.common)
                .map(|t| (*t, common))
                .collect()
        }
        (None, None) => return 0,
    };
    let total: usize = samples.iter().map(|(t, _)| t.count as usize).sum();
    let mut at = rng.below(total);
    for (sample, from) in samples {
        if at < sample.count as usize {
            let ms = u64::from(sample.share).saturating_mul(u64::from(from.0) * 1000)
                / u64::from(SHARE_PARTS);
            return match clock {
                Some(clock) => {
                    let here = (clock.base_secs, clock.increment_secs);
                    // milliseconds of one think: far inside what an f64 holds whole
                    let brought = (ms as f64 * think_ratio(from, here)).round() as u64;
                    brought.min(clock.left_ms / THINK_CAP_PARTS)
                }
                None => ms,
            };
        }
        at -= sample.count as usize;
    }
    0
}

static DEFAULT: LazyLock<Result<Profile, String>> =
    LazyLock::new(|| Profile::parse(include_str!("../data/human-profile.tsv")));

/// The profile that ships with the app (`data/human-profile.tsv`).
pub fn default_profile() -> Result<&'static Profile, HumanError> {
    DEFAULT.as_ref().map_err(|e| HumanError::Damaged(e.clone()))
}
