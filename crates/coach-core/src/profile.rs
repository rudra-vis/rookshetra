//! The weakness profile (Step 10r): what the stored move facts say about a person's own games,
//! grouped, counted, costed and ranked. Pure: it reads `ProfileGame` rows (one `Store::profile_rows`
//! call) and does no I/O and no engine search.
//!
//! Rules (docs/how-the-numbers-work.md has them word for word):
//! - The cost of a weak move is the win-chance points the played move lost, from the mover's side,
//!   never below 0. A reason's rate is its cost per 100 of all the person's moves in the window.
//! - A group needs [`MIN_MOVES`] moves and [`MIN_GAMES`] games, else it says "too few to say". For
//!   move groups (piece, phase, clock, castling moves) the moves are the person's moves in it; for
//!   mistake groups (reason, theme) their weak moves in it.
//! - Every group has a stable key (`reason:silly`, `theme:fork`, `phase:endgame`, `clock:3-10`,
//!   `piece:queen`, `castle:never`, `convert:won`, `lost:hung_piece`); the search words (10ar) and
//!   Progress and Today (10s, 10t) use the keys.

use crate::grades::Grade;
use crate::model::{Color, GameId, GameResult, Page, TimeControl};
use crate::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
use crate::plain;
use crate::themes;
use std::collections::{BTreeMap, BTreeSet};
use time::OffsetDateTime;

/// A group needs this many moves ...
pub const MIN_MOVES: u32 = 30;
/// ... in this many games.
pub const MIN_GAMES: u32 = 5;
/// The newest games the default window holds.
pub const LAST_GAMES: u32 = 100;
/// A game counts as won-position when the person had this win chance at one of their turns ...
pub const WON_AT: f64 = 90.0;
/// ... and as lost-position at this one or less (the edges of Lichess's top and bottom Win% ranges).
pub const LOST_AT: f64 = 10.0;
/// "Never castled" counts only games with this many of the person's moves.
pub const NEVER_CASTLED_MOVES: u32 = 15;
/// A week gets a point on the trend with this many games.
pub const WEEK_GAMES: u32 = 5;

/// One of the person's moves, with its stored facts.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileMove {
    pub ply: u32,
    pub san: String,
    /// The stored grade (a book or good move has one too).
    pub grade: Option<Grade>,
    pub facts: MoveFacts,
    /// The person's win chance with the best move, before the move (0 to 100).
    pub chance_before: f64,
    /// Their win chance after the move they played.
    pub chance_after: f64,
}

impl ProfileMove {
    /// An Inaccuracy, Mistake, Miss or Blunder: the moves that have a reason.
    pub fn weak(&self) -> bool {
        self.facts.reason.is_some()
    }

    /// The win-chance points the move lost, never below 0.
    pub fn cost(&self) -> f64 {
        (self.chance_before - self.chance_after).max(0.0)
    }
}

/// One own, analysed game with the person's moves in it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileGame {
    pub id: GameId,
    pub played_at: OffsetDateTime,
    pub color: Color,
    pub result: GameResult,
    pub time_control: TimeControl,
    /// The speed the site names (Step 10ar: the moment words "rapid", "blitz").
    pub speed: crate::details::Speed,
    /// The person's rating in the game, when the site gave it (Step 10ax: the rating line).
    pub rating: Option<u16>,
    /// The opening family ("Sicilian Defense"), when one is known (Step 10ar).
    pub family: Option<String>,
    /// The person's own accuracy in the game.
    pub accuracy: Option<f64>,
    /// The opponent's name on the site (Step 10bb: the card of a dot on the Progress chart).
    pub opponent: String,
    /// Only the person's moves, in order.
    pub moves: Vec<ProfileMove>,
}

impl ProfileGame {
    /// Win 1, draw 0.5, loss or unfinished 0; `None` for an unfinished game.
    pub(crate) fn score(&self) -> Option<f64> {
        let mine = match self.color {
            Color::White => GameResult::WhiteWins,
            Color::Black => GameResult::BlackWins,
        };
        match self.result {
            GameResult::Draw => Some(0.5),
            GameResult::Unfinished => None,
            r if r == mine => Some(1.0),
            _ => Some(0.0),
        }
    }

    pub(crate) fn won(&self) -> bool {
        self.score() == Some(1.0)
    }

    pub(crate) fn drawn(&self) -> bool {
        self.score() == Some(0.5)
    }

    pub(crate) fn lost(&self) -> bool {
        self.score() == Some(0.0)
    }

    /// "kingside", "queenside" or `None`: the side of the person's castling move.
    pub(crate) fn castled(&self) -> Option<Castle> {
        self.moves
            .iter()
            .find(|m| m.facts.kinds.has(MoveKinds::CASTLE))
            .map(|m| {
                if m.san.starts_with("O-O-O") {
                    Castle::Queenside
                } else {
                    Castle::Kingside
                }
            })
    }

    pub(crate) fn best_chance(&self) -> f64 {
        self.moves
            .iter()
            .map(|m| m.chance_before)
            .fold(f64::MIN, f64::max)
    }

    pub(crate) fn worst_chance(&self) -> f64 {
        self.moves
            .iter()
            .map(|m| m.chance_before)
            .fold(f64::MAX, f64::min)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Castle {
    Kingside,
    Queenside,
}

/// Which games the profile was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// The newest `n` analysed own games.
    Last(u32),
    All,
}

/// The part of the profile a group belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Reasons,
    Themes,
    Phase,
    Clock,
    Piece,
    Castling,
    Conversion,
    Lost,
}

impl Section {
    pub const ALL: [Section; 8] = [
        Section::Reasons,
        Section::Themes,
        Section::Phase,
        Section::Clock,
        Section::Piece,
        Section::Castling,
        Section::Conversion,
        Section::Lost,
    ];

    /// Stable name for the other screens and the API.
    pub fn key(self) -> &'static str {
        match self {
            Section::Reasons => "reasons",
            Section::Themes => "themes",
            Section::Phase => "phase",
            Section::Clock => "clock",
            Section::Piece => "piece",
            Section::Castling => "castling",
            Section::Conversion => "conversion",
            Section::Lost => "lost",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Reasons => "Why your moves went wrong",
            Section::Themes => "What you missed",
            Section::Phase => "By phase of the game",
            Section::Clock => "By time left on your clock",
            Section::Piece => "By piece moved",
            Section::Castling => "Castling",
            Section::Conversion => "Winning and saving games",
            Section::Lost => "What lost you games",
        }
    }
}

/// One line of the profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Stable, for the search words and the other screens.
    pub key: String,
    pub section: Section,
    /// The words that name the group ("Silly moves in easy positions").
    pub label: String,
    /// The person's moves the group's rule counts (move groups), or their weak moves in it
    /// (mistake groups), or their games in it (game groups).
    pub moves: u32,
    /// Games that have at least one such move (or, for a game group, the same as `moves`).
    pub games: u32,
    /// Weak moves in a move group, the games reached in a conversion group, the turning points in
    /// a lost group; otherwise the same as `moves`.
    pub count: u32,
    /// The rate, or `None` when the group is too small or has no rate.
    pub rate: Option<f64>,
    /// Win-chance points the group's weak moves lost.
    pub cost: f64,
    pub too_few: bool,
    /// The games a conversion or castling group is out of (169, 146).
    pub of: Option<u32>,
    /// The score of the games in a castling group, 0 to 100.
    pub score: Option<f64>,
    /// Won, drawn, lost: a conversion group's results.
    pub results: Option<(u32, u32, u32)>,
    /// One sentence from `plain.rs`, at most 20 words, with its counts.
    pub sentence: String,
}

/// One week of the accuracy trend.
#[derive(Debug, Clone, PartialEq)]
pub struct Week {
    /// ISO week of the stored date (UTC): `2026` and `49`.
    pub year: i32,
    pub week: u8,
    /// Games with an accuracy that week.
    pub games: u32,
    /// The mean of the person's accuracy; only for a week with `WEEK_GAMES` games or more.
    pub mean: Option<f64>,
}

/// The profile of one window of games.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub window: Window,
    pub games: u32,
    pub moves: u32,
    pub weak: u32,
    pub groups: Vec<Group>,
    /// Reason keys, biggest cost rate first; "other" and groups with too few moves are left out.
    pub ranked: Vec<String>,
    /// "Your biggest weakness lately: ...", or a sentence saying there is too little to say.
    pub top: String,
    pub weeks: Vec<Week>,
    /// The mean accuracy over the games, when any has one.
    pub accuracy: Option<f64>,
}

impl Profile {
    pub fn group(&self, key: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.key == key)
    }

    /// The groups of one section, in the order they were made.
    pub fn section(&self, section: Section) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(move |g| g.section == section)
    }
}

/// The Lichess clock buckets, from the share of the estimated game time left (0 to 1): the lower
/// edge belongs to the bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClockBucket {
    Under3,
    From3,
    From10,
    From25,
    From50,
}

impl ClockBucket {
    pub const ALL: [ClockBucket; 5] = [
        ClockBucket::Under3,
        ClockBucket::From3,
        ClockBucket::From10,
        ClockBucket::From25,
        ClockBucket::From50,
    ];

    pub fn of(share: f64) -> ClockBucket {
        let pct = share * 100.0;
        if pct < 3.0 {
            ClockBucket::Under3
        } else if pct < 10.0 {
            ClockBucket::From3
        } else if pct < 25.0 {
            ClockBucket::From10
        } else if pct < 50.0 {
            ClockBucket::From25
        } else {
            ClockBucket::From50
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ClockBucket::Under3 => "clock:0-3",
            ClockBucket::From3 => "clock:3-10",
            ClockBucket::From10 => "clock:10-25",
            ClockBucket::From25 => "clock:25-50",
            ClockBucket::From50 => "clock:50-100",
        }
    }

    /// "under 3", "3 to 10", "10 to 25", "25 to 50", "50 or more": percent of the time left.
    pub fn words(self) -> &'static str {
        match self {
            ClockBucket::Under3 => "under 3",
            ClockBucket::From3 => "3 to 10",
            ClockBucket::From10 => "10 to 25",
            ClockBucket::From25 => "25 to 50",
            ClockBucket::From50 => "50 or more",
        }
    }
}

/// A group of moves is big enough to be read.
fn enough(moves: u32, games: u32) -> bool {
    moves >= MIN_MOVES && games >= MIN_GAMES
}

/// The window's games: the newest `n` by date (then id), oldest first.
pub fn window_of(mut games: Vec<ProfileGame>, window: Window) -> Vec<ProfileGame> {
    games.sort_by_key(|g| (g.played_at, g.id.0));
    if let Window::Last(n) = window {
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        if games.len() > n {
            games.drain(..games.len() - n);
        }
    }
    games
}

/// How many distinct games hold at least one of these moves.
fn games_with<'a>(games: &'a [ProfileGame], keep: impl Fn(&ProfileMove) -> bool + 'a) -> u32 {
    let n = games.iter().filter(|g| g.moves.iter().any(&keep)).count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn count<'a>(games: &'a [ProfileGame], keep: impl Fn(&ProfileMove) -> bool + 'a) -> u32 {
    let n = games
        .iter()
        .flat_map(|g| g.moves.iter())
        .filter(|m| keep(m))
        .count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn cost<'a>(games: &'a [ProfileGame], keep: impl Fn(&ProfileMove) -> bool + 'a) -> f64 {
    games
        .iter()
        .flat_map(|g| g.moves.iter())
        .filter(|m| keep(m))
        .map(ProfileMove::cost)
        .sum()
}

fn per_100(part: u32, whole: u32) -> Option<f64> {
    (whole > 0).then(|| f64::from(part) * 100.0 / f64::from(whole))
}

fn n32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A group made from a set of moves: `keep` picks them; `denominator` is what the rate is per
/// 100 of (all the person's moves for a reason, the moves in the group for a move group).
struct MoveGroup<'a> {
    key: String,
    section: Section,
    label: String,
    keep: Box<dyn Fn(&ProfileMove) -> bool + 'a>,
}

/// Makes the profile of these games (already the window's games).
pub fn weaknesses(games: &[ProfileGame], window: Window) -> Profile {
    let total = count(games, |_| true);
    let weak = count(games, ProfileMove::weak);
    let mut groups: Vec<Group> = Vec::new();

    // reasons: weak moves in the group; the rate is the cost per 100 of all the moves
    for reason in MistakeReason::ALL {
        let keep = move |m: &ProfileMove| m.facts.reason == Some(reason);
        let moves = count(games, keep);
        let in_games = games_with(games, keep);
        let lost = cost(games, keep);
        let too_few = !enough(moves, in_games);
        let rate = (!too_few).then(|| per_100_f(lost, total)).flatten();
        groups.push(Group {
            key: format!("reason:{}", reason.name()),
            section: Section::Reasons,
            label: plain::reason_phrase(reason).to_owned(),
            moves,
            games: in_games,
            count: moves,
            rate,
            cost: lost,
            too_few,
            of: None,
            score: None,
            results: None,
            sentence: plain::profile_reason(reason, moves, in_games, rate),
        });
    }

    // themes the better line had, on weak moves
    for (bit, key, label) in themes::ALL {
        let keep = move |m: &ProfileMove| m.weak() && m.facts.themes & bit != 0;
        let moves = count(games, keep);
        let in_games = games_with(games, keep);
        let too_few = !enough(moves, in_games);
        groups.push(Group {
            key: format!("theme:{key}"),
            section: Section::Themes,
            label: label.to_owned(),
            moves,
            games: in_games,
            count: moves,
            rate: None,
            cost: cost(games, keep),
            too_few,
            of: None,
            score: None,
            results: None,
            sentence: plain::profile_theme(label, moves, in_games, too_few),
        });
    }

    // move groups: weak moves per 100 of the moves in the group
    let mut move_groups: Vec<MoveGroup<'_>> = Vec::new();
    for phase in Phase::ALL {
        move_groups.push(MoveGroup {
            key: format!("phase:{}", phase.name()),
            section: Section::Phase,
            label: plain::phase_phrase(phase).to_owned(),
            keep: Box::new(move |m| m.facts.phase == phase),
        });
    }
    for bucket in ClockBucket::ALL {
        move_groups.push(MoveGroup {
            key: bucket.key().to_owned(),
            section: Section::Clock,
            label: plain::clock_phrase(bucket.words()),
            keep: Box::new(move |m| m.facts.clock_share.map(ClockBucket::of) == Some(bucket)),
        });
    }
    for piece in Piece::ALL {
        move_groups.push(MoveGroup {
            key: format!("piece:{}", piece.name()),
            section: Section::Piece,
            label: plain::piece_phrase(piece.name()),
            keep: Box::new(move |m| m.facts.piece == piece),
        });
    }
    move_groups.push(MoveGroup {
        key: "castle:moves".to_owned(),
        section: Section::Castling,
        label: "Castling moves".to_owned(),
        keep: Box::new(|m| m.facts.kinds.has(MoveKinds::CASTLE)),
    });
    for g in move_groups {
        let moves = count(games, &g.keep);
        let in_games = games_with(games, &g.keep);
        let weak_here = count(games, |m| (g.keep)(m) && m.weak());
        let too_few = !enough(moves, in_games);
        let rate = (!too_few).then(|| per_100(weak_here, moves)).flatten();
        let sentence = if g.key == "castle:moves" {
            plain::profile_castling_moves(moves, weak_here)
        } else {
            plain::profile_move_group(&g.label, moves, weak_here, rate)
        };
        groups.push(Group {
            key: g.key,
            section: g.section,
            label: g.label,
            moves,
            games: in_games,
            count: weak_here,
            rate,
            cost: cost(games, |m| (g.keep)(m) && m.weak()),
            too_few,
            of: None,
            score: None,
            results: None,
            sentence,
        });
    }

    // castling by game
    let longer: Vec<&ProfileGame> = games
        .iter()
        .filter(|g| n32(g.moves.len()) >= NEVER_CASTLED_MOVES)
        .collect();
    for (key, label, side) in [
        (
            "castle:kingside",
            "Castled kingside",
            Some(Castle::Kingside),
        ),
        (
            "castle:queenside",
            "Castled queenside",
            Some(Castle::Queenside),
        ),
        ("castle:never", "Never castled", None),
    ] {
        let pool: Vec<&ProfileGame> = if side.is_some() {
            games.iter().collect()
        } else {
            longer.clone()
        };
        let mine: Vec<&ProfileGame> = pool
            .iter()
            .copied()
            .filter(|g| g.castled() == side)
            .collect();
        let n = n32(mine.len());
        let moves: u32 = mine.iter().map(|g| n32(g.moves.len())).sum();
        let too_few = !enough(moves, n);
        let scored: Vec<f64> = mine.iter().filter_map(|g| g.score()).collect();
        let score = (!scored.is_empty() && !too_few)
            .then(|| scored.iter().sum::<f64>() * 100.0 / scored.len() as f64);
        let of = side.is_none().then(|| n32(pool.len()));
        groups.push(Group {
            key: key.to_owned(),
            section: Section::Castling,
            label: label.to_owned(),
            moves,
            games: n,
            count: n,
            rate: None,
            cost: 0.0,
            too_few,
            of,
            score,
            results: None,
            sentence: plain::profile_castle_games(
                side.map(|s| s == Castle::Kingside),
                n,
                of,
                score,
                too_few,
            ),
        });
    }

    // winning and saving games
    let reached_won: Vec<&ProfileGame> = games
        .iter()
        .filter(|g| !g.moves.is_empty() && g.best_chance() >= WON_AT)
        .collect();
    let reached_lost: Vec<&ProfileGame> = games
        .iter()
        .filter(|g| !g.moves.is_empty() && g.worst_chance() <= LOST_AT)
        .collect();
    let tally = |set: &[&ProfileGame]| -> (u32, u32, u32) {
        (
            n32(set.iter().filter(|g| g.won()).count()),
            n32(set.iter().filter(|g| g.drawn()).count()),
            n32(set.iter().filter(|g| g.lost()).count()),
        )
    };
    let (won_w, won_d, won_l) = tally(&reached_won);
    let (sav_w, sav_d, _) = tally(&reached_lost);
    for (key, set, results) in [
        ("convert:won", &reached_won, (won_w, won_d, won_l)),
        ("convert:saved", &reached_lost, (sav_w, sav_d, 0)),
    ] {
        let n = n32(set.len());
        let moves: u32 = set.iter().map(|g| n32(g.moves.len())).sum();
        let too_few = !enough(moves, n);
        let saved = key == "convert:saved";
        groups.push(Group {
            key: key.to_owned(),
            section: Section::Conversion,
            label: if saved {
                "Saving lost positions".to_owned()
            } else {
                "Converting won positions".to_owned()
            },
            moves,
            games: n,
            count: n,
            rate: None,
            cost: 0.0,
            too_few,
            of: Some(n),
            score: None,
            results: Some(results),
            sentence: plain::profile_conversion(saved, n, results, too_few),
        });
    }

    // what lost him games: the person's turning-point moves, by reason
    let turning = |m: &ProfileMove| m.facts.turning_point;
    let turning_total = count(games, turning);
    let mut lost_keys: Vec<(String, Option<MistakeReason>)> = MistakeReason::ALL
        .iter()
        .map(|r| (format!("lost:{}", r.name()), Some(*r)))
        .collect();
    lost_keys.push(("lost:not_weak".to_owned(), None));
    for (key, reason) in lost_keys {
        let keep = move |m: &ProfileMove| m.facts.turning_point && m.facts.reason == reason;
        let moves = count(games, keep);
        let in_games = games_with(games, keep);
        groups.push(Group {
            key,
            section: Section::Lost,
            label: plain::lost_phrase(reason).to_owned(),
            moves,
            games: in_games,
            count: moves,
            rate: None,
            cost: 0.0,
            too_few: false,
            of: Some(turning_total),
            score: None,
            results: None,
            sentence: plain::profile_lost(reason, moves, turning_total),
        });
    }

    // the ranking: reasons by cost rate, "other" never first, too few never ranked
    let mut ranked: Vec<(&Group, f64)> = groups
        .iter()
        .filter(|g| g.section == Section::Reasons && g.key != "reason:other")
        .filter_map(|g| g.rate.map(|r| (g, r)))
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.key.cmp(&b.0.key))
    });
    let top = match ranked.first().and_then(|(g, rate)| {
        MistakeReason::from_name(g.key.trim_start_matches("reason:")).map(|r| (r, *rate))
    }) {
        Some((reason, rate)) => plain::profile_top(reason, rate, matches!(window, Window::Last(_))),
        None => plain::profile_top_none(),
    };
    let ranked = ranked.iter().map(|(g, _)| g.key.clone()).collect();

    let accuracies: Vec<f64> = games.iter().filter_map(|g| g.accuracy).collect();
    let accuracy =
        (!accuracies.is_empty()).then(|| accuracies.iter().sum::<f64>() / accuracies.len() as f64);
    Profile {
        window,
        games: n32(games.len()),
        moves: total,
        weak,
        groups,
        ranked,
        top,
        weeks: weeks(games),
        accuracy,
    }
}

fn per_100_f(points: f64, whole: u32) -> Option<f64> {
    (whole > 0).then(|| points * 100.0 / f64::from(whole))
}

/// The accuracy trend: one entry per ISO week that has a game with an accuracy, oldest first.
pub fn weeks(games: &[ProfileGame]) -> Vec<Week> {
    let mut by_week: BTreeMap<(i32, u8), Vec<f64>> = BTreeMap::new();
    for g in games {
        let Some(accuracy) = g.accuracy else { continue };
        let (year, week, _) = g.played_at.to_iso_week_date();
        by_week.entry((year, week)).or_default().push(accuracy);
    }
    by_week
        .into_iter()
        .map(|((year, week), v)| {
            let n = n32(v.len());
            Week {
                year,
                week,
                games: n,
                mean: (n >= WEEK_GAMES).then(|| v.iter().sum::<f64>() / v.len() as f64),
            }
        })
        .collect()
}

/// The rows `Store::profile_rows` returns: the person's own analysed games with their stored
/// move facts, the newest `last` of them by date (all when `None`), oldest first. A game with no
/// known side, with evals that do not cover every position, or with no facts yet is left out.
/// Study and engine games are never in `game_ids`, so they never count (the 10w hard rule).
///
/// With `accuracy` the games are graded again for their accuracy (the weekly trend) and each
/// move's grade is the recomputed one; without it (the moment search, Step 10ar) the stored grade
/// of the eval row is used and no accuracy is made, which saves a third of the read.
pub async fn load<S: crate::ports::Store + ?Sized>(
    store: &S,
    user: &crate::model::UserId,
    last: Option<u32>,
    accuracy: bool,
) -> Result<Vec<ProfileGame>, crate::error::StoreError> {
    use crate::grades::{accuracies, grade_game_with, mover_chance};
    use crate::labels::{first_mover, mover};
    use crate::winchance::GradeThresholds;
    // the dates first: a window needs the newest games only
    let mut dated = Vec::new();
    for id in store.game_ids(user).await? {
        let game = store.game(user, id).await?;
        if game.my_color.is_some() && !game.plies.is_empty() {
            dated.push((game.played_at, id.0, game));
        }
    }
    // newest first: the window is the newest `last` games that can be read, so a game still
    // waiting for its analysis or its facts never takes a place in it
    dated.sort_by_key(|(at, id, _)| std::cmp::Reverse((*at, *id)));
    let want = last.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let mut out = Vec::new();
    for (_, id, game) in dated {
        if out.len() >= want {
            break;
        }
        let id = GameId(id);
        let Some(color) = game.my_color else { continue };
        let rows = store.ply_evals(id).await?;
        let facts = store.move_facts(id).await?;
        if rows.len() != game.plies.len() + 1 || facts.len() != game.plies.len() {
            continue;
        }
        let first = first_mover(&game.plies);
        let graded = if accuracy {
            let seconds: Vec<Option<crate::model::Eval>> = rows.iter().map(|r| r.second).collect();
            grade_game_with(
                &rows,
                &game.plies,
                first,
                &seconds,
                &GradeThresholds::default(),
            )
        } else {
            Vec::new()
        };
        let acc = accuracies(&graded);
        let mut moves = Vec::new();
        for (i, (ply, fact)) in game.plies.iter().zip(facts).enumerate() {
            let number = n32(i);
            if mover(first, number) != color {
                continue;
            }
            let (Some(before), Some(after)) = (rows.get(i), rows.get(i + 1)) else {
                continue;
            };
            moves.push(ProfileMove {
                ply: number,
                san: ply.san.clone(),
                grade: if accuracy {
                    graded.get(i).map(|g| g.grade)
                } else {
                    before.grade
                },
                facts: fact,
                chance_before: mover_chance(color, before.eval),
                chance_after: mover_chance(color, after.eval),
            });
        }
        out.push(ProfileGame {
            opponent: match color {
                Color::White => game.black.clone(),
                Color::Black => game.white.clone(),
            },
            id,
            played_at: game.played_at,
            color,
            result: game.result,
            time_control: game.time_control,
            speed: game.details.speed,
            rating: game.my_rating,
            family: game.details.opening_family.clone(),
            accuracy: match color {
                Color::White => acc.white,
                Color::Black => acc.black,
            },
            moves,
        });
    }
    out.reverse();
    Ok(out)
}

/// The moment-search words of one group (Step 10ar): typed into the moment search they find the
/// moves (or, for the game groups, the games) the group counts. `None` for a key no group has.
pub fn words_of(key: &str) -> Option<String> {
    use crate::moments::{MomentFilter, Story};
    let word = |f: MomentFilter| Some(f.word());
    let (head, tail) = key.split_once(':')?;
    match head {
        "reason" => word(MomentFilter::Reason(Some(MistakeReason::from_name(tail)?))),
        "theme" => themes::ALL
            .iter()
            .find(|(_, k, _)| *k == tail)
            .and_then(|(bit, _, _)| word(MomentFilter::Theme(*bit))),
        "phase" => word(MomentFilter::Phase(Phase::from_name(tail)?)),
        "clock" => ClockBucket::ALL
            .iter()
            .find(|b| b.key() == key)
            .and_then(|b| word(MomentFilter::Clock(*b))),
        "piece" => word(MomentFilter::Piece(Piece::from_name(tail)?)),
        "castle" => match tail {
            "moves" => word(MomentFilter::Move(MoveKinds::CASTLE)),
            "kingside" => word(MomentFilter::Story(Story::CastledKingside)),
            "queenside" => word(MomentFilter::Story(Story::CastledQueenside)),
            "never" => word(MomentFilter::Story(Story::NeverCastled)),
            _ => None,
        },
        "convert" => match tail {
            "won" => word(MomentFilter::Story(Story::WasWinning)),
            "saved" => word(MomentFilter::Story(Story::WasLost)),
            _ => None,
        },
        "lost" => {
            let reason = if tail == "not_weak" {
                MomentFilter::Reason(None)
            } else {
                MomentFilter::Reason(Some(MistakeReason::from_name(tail)?))
            };
            Some(format!("turning point {}", reason.word()))
        }
        _ => None,
    }
}

/// One group's words against the group's own count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordsCheck {
    pub key: String,
    pub words: String,
    /// "moves" or "games": what the words are compared in.
    pub unit: &'static str,
    pub expected: u32,
    pub found: u32,
}

impl WordsCheck {
    pub fn ok(&self) -> bool {
        self.expected == self.found
    }
}

/// Every group of the profile of `rows` (all of them), found again by its words: reasons, themes
/// and the turning points count moves the way the group does; phase, clock, piece and castling
/// moves count all his moves in the group; the games groups count games.
pub fn words_check(rows: &[ProfileGame]) -> Vec<WordsCheck> {
    let profile = weaknesses(rows, Window::All);
    let big = Page {
        offset: 0,
        limit: u32::MAX,
    };
    profile
        .groups
        .iter()
        .filter_map(|g| {
            let words = words_of(&g.key)?;
            let page = crate::moments::search(rows, &crate::moments::parse(&words), big);
            let (unit, expected, found) = match g.section {
                Section::Reasons | Section::Themes | Section::Lost => {
                    ("moves", g.count, page.total)
                }
                Section::Phase | Section::Clock | Section::Piece => ("moves", g.moves, page.total),
                Section::Castling if g.key == "castle:moves" => ("moves", g.moves, page.total),
                Section::Castling | Section::Conversion => ("games", g.count, page.games),
            };
            Some(WordsCheck {
                key: g.key.clone(),
                words,
                unit,
                expected,
                found,
            })
        })
        .collect()
}

/// The keys of every group a profile has, in the order they are made (for the search words).
pub fn all_keys() -> BTreeSet<String> {
    weaknesses(&[], Window::All)
        .groups
        .into_iter()
        .map(|g| g.key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movefacts::MoveKinds;
    use time::{Date, Month};

    fn facts(reason: Option<MistakeReason>) -> MoveFacts {
        MoveFacts {
            ply: 0,
            piece: Piece::Pawn,
            kinds: MoveKinds::default(),
            phase: Phase::Middlegame,
            clock_share: None,
            gap: None,
            difficulty: 2,
            only_move: false,
            reason,
            turning_point: false,
            themes: 0,
        }
    }

    fn mv(reason: Option<MistakeReason>, before: f64, after: f64) -> ProfileMove {
        ProfileMove {
            ply: 0,
            san: "e4".into(),
            grade: None,
            facts: facts(reason),
            chance_before: before,
            chance_after: after,
        }
    }

    fn game(id: i64, day: u8, moves: Vec<ProfileMove>) -> ProfileGame {
        ProfileGame {
            opponent: String::new(),
            id: GameId(id),
            played_at: Date::from_calendar_date(2026, Month::January, day)
                .unwrap()
                .with_hms(12, 0, 0)
                .unwrap()
                .assume_utc(),
            color: Color::White,
            result: GameResult::WhiteWins,
            time_control: TimeControl::Unknown,
            speed: crate::details::Speed::Unknown,
            rating: None,
            family: None,
            accuracy: Some(70.0),
            moves,
        }
    }

    #[test]
    fn cost_is_the_points_lost_and_never_below_zero() {
        assert_eq!(mv(Some(MistakeReason::Silly), 80.0, 50.0).cost(), 30.0);
        // a move that gained win chance costs nothing
        assert_eq!(mv(Some(MistakeReason::Silly), 50.0, 60.0).cost(), 0.0);
        assert!(mv(Some(MistakeReason::Silly), 50.0, 60.0).weak());
        assert!(!mv(None, 50.0, 40.0).weak());
    }

    /// S10r-10: 29 moves or 4 games say too few; 30 moves and 5 games give a rate.
    #[test]
    fn s10r_10_a_group_needs_30_moves_and_5_games() {
        let silly = |n_games: i64, per_game: usize| -> Profile {
            let games: Vec<ProfileGame> = (1..=n_games)
                .map(|i| {
                    game(
                        i,
                        u8::try_from(i).unwrap(),
                        (0..per_game)
                            .map(|_| mv(Some(MistakeReason::Silly), 60.0, 50.0))
                            .collect(),
                    )
                })
                .collect();
            weaknesses(&games, Window::All)
        };
        // 5 games of 6 = 30 moves: enough
        let ok = silly(5, 6);
        let g = ok.group("reason:silly").unwrap();
        assert!(!g.too_few, "{g:?}");
        // 30 weak moves of 10 points each over all 30 moves: 300 points per 30 moves = 1,000 per 100
        assert_eq!(g.rate, Some(1000.0));
        // 29 moves in 5 games: too few
        let few_moves = silly(5, 5);
        assert!(few_moves.group("reason:silly").unwrap().moves == 25);
        let mut games: Vec<ProfileGame> = (1..=5)
            .map(|i| {
                game(
                    i,
                    u8::try_from(i).unwrap(),
                    (0..6)
                        .map(|_| mv(Some(MistakeReason::Silly), 60.0, 50.0))
                        .collect(),
                )
            })
            .collect();
        games[0].moves.pop();
        let p = weaknesses(&games, Window::All);
        let g = p.group("reason:silly").unwrap();
        assert_eq!((g.moves, g.games, g.too_few, g.rate), (29, 5, true, None));
        // 30 moves in 4 games: too few
        let four = silly(4, 8);
        let g = four.group("reason:silly").unwrap();
        assert_eq!((g.moves, g.games, g.too_few, g.rate), (32, 4, true, None));
        // a too-few group is never ranked
        assert!(!p.ranked.contains(&"reason:silly".to_owned()));
        assert!(p.top.contains("Too few"), "{}", p.top);
    }

    #[test]
    fn the_ranking_is_by_cost_per_100_moves_and_other_is_never_first() {
        // 6 games: each has 10 silly moves (5 points) and 10 hung pieces (50 points) and 80 good
        // moves; "other" costs the most of all
        let games: Vec<ProfileGame> = (1..=6)
            .map(|i| {
                let mut moves = Vec::new();
                for _ in 0..10 {
                    moves.push(mv(Some(MistakeReason::Silly), 60.0, 55.0));
                    moves.push(mv(Some(MistakeReason::HungPiece), 60.0, 10.0));
                    moves.push(mv(Some(MistakeReason::Other), 90.0, 0.0));
                }
                for _ in 0..70 {
                    moves.push(mv(None, 50.0, 50.0));
                }
                game(i, u8::try_from(i).unwrap(), moves)
            })
            .collect();
        let p = weaknesses(&games, Window::Last(100));
        assert_eq!(p.moves, 600);
        assert_eq!(p.ranked[0], "reason:hung_piece");
        assert_eq!(p.ranked[1], "reason:silly");
        // "other" is listed with its rate but never ranked
        assert!(p.group("reason:other").unwrap().rate.is_some());
        assert!(!p.ranked.contains(&"reason:other".to_owned()));
        // 60 hung pieces x 50 points over 600 moves = 500 per 100
        assert_eq!(p.group("reason:hung_piece").unwrap().rate, Some(500.0));
        assert!(
            p.top
                .starts_with("Your biggest weakness lately: hung pieces."),
            "{}",
            p.top
        );
        // over all games the line does not say lately
        let all = weaknesses(&games, Window::All);
        assert!(
            all.top
                .starts_with("Your biggest weakness over all your games: hung pieces."),
            "{}",
            all.top
        );
    }

    #[test]
    fn the_window_is_the_newest_n_games_by_date_then_id() {
        let games: Vec<ProfileGame> = [(3, 5), (1, 9), (2, 9), (4, 1)]
            .into_iter()
            .map(|(id, day)| game(id, day, vec![mv(None, 50.0, 50.0)]))
            .collect();
        let w = window_of(games.clone(), Window::Last(3));
        assert_eq!(w.iter().map(|g| g.id.0).collect::<Vec<_>>(), [3, 1, 2]);
        let all = window_of(games, Window::All);
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].id.0, 4);
    }

    #[test]
    fn clock_buckets_include_their_lower_edge() {
        for (share, bucket) in [
            (0.0, ClockBucket::Under3),
            (0.0299, ClockBucket::Under3),
            (0.03, ClockBucket::From3),
            (0.0999, ClockBucket::From3),
            (0.10, ClockBucket::From10),
            (0.2499, ClockBucket::From10),
            (0.25, ClockBucket::From25),
            (0.4999, ClockBucket::From25),
            (0.50, ClockBucket::From50),
            (1.0, ClockBucket::From50),
        ] {
            assert_eq!(ClockBucket::of(share), bucket, "{share}");
        }
        assert_eq!(ClockBucket::From3.key(), "clock:3-10");
    }

    #[test]
    fn weeks_are_iso_weeks_and_a_week_needs_five_games_for_a_point() {
        // 2026-01-05 is a Monday (week 2); 2026-01-04 a Sunday (week 1)
        let mut games: Vec<ProfileGame> = (0..5)
            .map(|i| game(i, 5 + u8::try_from(i).unwrap(), vec![]))
            .collect();
        games.push(game(9, 4, vec![]));
        games[1].accuracy = Some(80.0);
        let w = weeks(&games);
        assert_eq!(w.len(), 2);
        assert_eq!(
            (w[0].year, w[0].week, w[0].games, w[0].mean),
            (2026, 1, 1, None)
        );
        assert_eq!((w[1].week, w[1].games), (2, 5));
        assert_eq!(w[1].mean, Some(72.0));
        // a game with no accuracy is not in a week
        let mut none = game(1, 5, vec![]);
        none.accuracy = None;
        assert!(weeks(&[none]).is_empty());
    }

    #[test]
    fn castling_conversion_and_turning_points_are_counted_by_game() {
        let castle = |san: &str| {
            let mut m = mv(None, 50.0, 50.0);
            m.san = san.into();
            m.facts.kinds = MoveKinds::CASTLE;
            m
        };
        let quiet =
            |n: usize| -> Vec<ProfileMove> { (0..n).map(|_| mv(None, 50.0, 50.0)).collect() };
        let mut games: Vec<ProfileGame> = Vec::new();
        // 5 kingside castlers with 7 moves each (35 moves; the first has 15), 3 wins, 1 draw, 1 loss
        for i in 0..5 {
            let mut moves = quiet(if i == 0 { 14 } else { 6 });
            moves.push(castle("O-O+"));
            let mut g = game(i, 1 + u8::try_from(i).unwrap(), moves);
            g.result = match i {
                0..=2 => GameResult::WhiteWins,
                3 => GameResult::Draw,
                _ => GameResult::BlackWins,
            };
            games.push(g);
        }
        // 5 queenside castlers
        for i in 5..10 {
            let mut moves = quiet(6);
            moves.push(castle("O-O-O"));
            games.push(game(i, 1 + u8::try_from(i).unwrap(), moves));
        }
        // 5 long games (15 moves) that never castled, and 2 short ones that did not either
        for i in 10..15 {
            games.push(game(i, 1 + u8::try_from(i).unwrap(), quiet(15)));
        }
        for i in 15..17 {
            games.push(game(i, 1 + u8::try_from(i).unwrap(), quiet(4)));
        }
        let p = weaknesses(&games, Window::All);
        let king = p.group("castle:kingside").unwrap();
        assert_eq!((king.games, king.too_few), (5, false));
        // 3 wins and 1 draw of 5 games: (3 + 0.5) / 5
        assert_eq!(king.score, Some(70.0));
        assert_eq!(p.group("castle:queenside").unwrap().games, 5);
        // never castled counts only the games with 15 moves or more: 5 long ones that never castled,
        // out of 6 long games (the 5 plus the first castler); the 2 short games are not in the pool
        let never = p.group("castle:never").unwrap();
        assert_eq!((never.games, never.of), (5, Some(6)));
        assert_eq!(p.group("castle:moves").unwrap().moves, 10);
    }

    #[test]
    fn conversion_counts_games_that_reached_a_won_or_lost_position() {
        let at = |before: f64| mv(None, before, before);
        let mut games: Vec<ProfileGame> = Vec::new();
        // 6 games that reached 90% or more; results: 3 won, 1 drawn, 2 lost
        for i in 0..6 {
            let mut moves: Vec<ProfileMove> = (0..5).map(|_| at(50.0)).collect();
            moves.push(at(90.0));
            let mut g = game(i, 1 + u8::try_from(i).unwrap(), moves);
            g.result = match i {
                0..=2 => GameResult::WhiteWins,
                3 => GameResult::Draw,
                _ => GameResult::BlackWins,
            };
            games.push(g);
        }
        // 5 games that reached 10% or less: 2 saved (1 won, 1 drawn), 3 lost; one never got to 10 (11)
        for i in 6..11 {
            let mut moves: Vec<ProfileMove> = (0..5).map(|_| at(50.0)).collect();
            moves.push(at(10.0));
            let mut g = game(i, 1 + u8::try_from(i).unwrap(), moves);
            g.result = match i {
                6 => GameResult::WhiteWins,
                7 => GameResult::Draw,
                _ => GameResult::BlackWins,
            };
            games.push(g);
        }
        let mut near = game(11, 12, (0..6).map(|_| at(10.5)).collect());
        near.result = GameResult::BlackWins;
        games.push(near);
        let p = weaknesses(&games, Window::All);
        let won = p.group("convert:won").unwrap();
        assert_eq!((won.games, won.results), (6, Some((3, 1, 2))));
        let saved = p.group("convert:saved").unwrap();
        assert_eq!((saved.games, saved.results), (5, Some((1, 1, 0))));
        // the edge: exactly 90 counts as won, exactly 10 as lost, 10.5 is neither
        assert!(!games.is_empty());
    }

    #[test]
    fn what_lost_games_splits_the_turning_points_by_reason() {
        let turning = |reason: Option<MistakeReason>| {
            let mut m = mv(reason, 60.0, 20.0);
            m.facts.turning_point = true;
            m
        };
        let games = vec![game(
            1,
            1,
            vec![
                turning(Some(MistakeReason::HungPiece)),
                turning(Some(MistakeReason::HungPiece)),
                turning(None),
                mv(Some(MistakeReason::Silly), 60.0, 50.0),
            ],
        )];
        let p = weaknesses(&games, Window::All);
        assert_eq!(p.group("lost:hung_piece").unwrap().count, 2);
        assert_eq!(p.group("lost:not_weak").unwrap().count, 1);
        assert_eq!(p.group("lost:silly").unwrap().count, 0);
        assert_eq!(p.group("lost:hung_piece").unwrap().of, Some(3));
    }

    #[test]
    fn every_group_has_a_unique_stable_key() {
        let keys = all_keys();
        for k in [
            "reason:silly",
            "reason:time_trouble",
            "theme:fork",
            "theme:back_rank_mate",
            "phase:endgame",
            "clock:3-10",
            "piece:queen",
            "castle:moves",
            "castle:never",
            "convert:won",
            "convert:saved",
            "lost:hung_piece",
            "lost:not_weak",
        ] {
            assert!(keys.contains(k), "{k}");
        }
        let n = weaknesses(&[], Window::All).groups.len();
        assert_eq!(keys.len(), n, "no two groups share a key");
    }

    fn at(san: &str, facts: MoveFacts, before: f64, after: f64) -> ProfileMove {
        ProfileMove {
            ply: 0,
            san: san.into(),
            grade: None,
            facts,
            chance_before: before,
            chance_after: after,
        }
    }

    /// Six games, all White. Games 1 to 5: a castle (O-O, from a won position), six weak Silly moves
    /// that also carry the castle kind and the Fork theme (two of them in games 1 and 2 also the Pin),
    /// and one move that is not weak (80 to 20 in games 1, 3 and 4; 10 to 5 in games 2 and 5). Game 6:
    /// O-O-O and a quiet move. Results: four wins (games 1, 2, 3, 6), a draw (4), a loss (5).
    /// Accuracy 60, 70, 80, none, 90, 100.
    fn world() -> Vec<ProfileGame> {
        use crate::themes::{FORK, PIN};
        let castle = |reason: Option<MistakeReason>, phase: Phase, themes: u8| MoveFacts {
            kinds: MoveKinds::CASTLE,
            phase,
            themes,
            ..facts(reason)
        };
        (1..=6_i64)
            .map(|id| {
                let mut moves = Vec::new();
                if id <= 5 {
                    moves.push(at("O-O", castle(None, Phase::Opening, 0), 95.0, 95.0));
                    for k in 0..6 {
                        let themes = if id <= 2 && k < 2 { FORK | PIN } else { FORK };
                        moves.push(at(
                            "a3",
                            castle(Some(MistakeReason::Silly), Phase::Middlegame, themes),
                            60.0,
                            50.0,
                        ));
                    }
                    let (before, after) = if id == 2 || id == 5 {
                        (10.0, 5.0)
                    } else {
                        (80.0, 20.0)
                    };
                    moves.push(at("h3", facts(None), before, after));
                } else {
                    moves.push(at("O-O-O", castle(None, Phase::Opening, 0), 50.0, 50.0));
                    moves.push(at("h3", facts(None), 50.0, 50.0));
                }
                let mut g = game(id, u8::try_from(id).unwrap(), moves);
                g.result = match id {
                    4 => GameResult::Draw,
                    5 => GameResult::BlackWins,
                    _ => GameResult::WhiteWins,
                };
                g.accuracy = [
                    Some(60.0),
                    Some(70.0),
                    Some(80.0),
                    None,
                    Some(90.0),
                    Some(100.0),
                ][usize::try_from(id - 1).unwrap()];
                g
            })
            .collect()
    }

    /// Mutants: the numbers of a whole profile, worked out by hand from `world()`.
    #[test]
    fn the_profile_of_a_small_world_is_what_the_arithmetic_says() {
        let p = weaknesses(&world(), Window::All);
        assert_eq!((p.games, p.moves, p.weak), (6, 42, 30));
        // the accuracy is the mean of the games that have one
        assert_eq!(p.accuracy, Some(80.0));
        // reasons: 30 Silly moves in 5 games are enough; the rate is points lost per 100 of all moves
        let silly = p.group("reason:silly").unwrap();
        assert_eq!((silly.moves, silly.games, silly.too_few), (30, 5, false));
        assert!((silly.cost - 300.0).abs() < 1e-9);
        assert!((silly.rate.unwrap() - 300.0 * 100.0 / 42.0).abs() < 1e-9);
        assert_eq!(p.ranked, ["reason:silly"]);
        let hung = p.group("reason:hung_piece").unwrap();
        assert_eq!((hung.moves, hung.too_few, hung.rate), (0, true, None));
        // themes: Fork in 30 weak moves is enough, Pin in 4 weak moves in 2 games is not
        let fork = p.group("theme:fork").unwrap();
        assert_eq!((fork.moves, fork.games, fork.too_few), (30, 5, false));
        assert!((fork.cost - 300.0).abs() < 1e-9);
        let pin = p.group("theme:pin").unwrap();
        assert_eq!((pin.moves, pin.games, pin.too_few), (4, 2, true));
        // move groups: the rate is weak moves per 100 of the moves in the group, the cost is the cost
        // of the weak ones only (the non-weak 80-to-20 moves are not in it)
        let middle = p.group("phase:middlegame").unwrap();
        assert_eq!(
            (middle.moves, middle.games, middle.count, middle.too_few),
            (36, 6, 30, false)
        );
        assert!((middle.rate.unwrap() - 30.0 * 100.0 / 36.0).abs() < 1e-9);
        assert!((middle.cost - 300.0).abs() < 1e-9, "{}", middle.cost);
        let opening = p.group("phase:opening").unwrap();
        assert_eq!(
            (opening.moves, opening.too_few, opening.rate),
            (6, true, None)
        );
        let pawn = p.group("piece:pawn").unwrap();
        assert_eq!((pawn.moves, pawn.count), (42, 30));
        assert!((pawn.rate.unwrap() - 30.0 * 100.0 / 42.0).abs() < 1e-9);
        assert_eq!(p.group("piece:queen").unwrap().moves, 0);
        // the castling moves have their own sentence
        let moves = p.group("castle:moves").unwrap();
        assert_eq!((moves.moves, moves.count, moves.too_few), (36, 30, false));
        assert_eq!(moves.sentence, "Castling moves: 30 of 36 were weak.");
        // castling by game: five games on the king's side are enough and have a score; one on the
        // queen's side is too few, so it has no score
        let king = p.group("castle:kingside").unwrap();
        assert_eq!(
            (king.games, king.moves, king.too_few, king.score),
            (5, 40, false, Some(70.0))
        );
        assert_eq!(
            king.sentence,
            "Castled kingside in 5 games: you scored 70.0%."
        );
        let queen = p.group("castle:queenside").unwrap();
        assert_eq!((queen.games, queen.too_few, queen.score), (1, true, None));
        assert_eq!(
            queen.sentence,
            "Castled queenside in 1 game: too few to say."
        );
        let never = p.group("castle:never").unwrap();
        assert_eq!((never.games, never.of), (0, Some(0)));
        assert_eq!(
            never.sentence,
            "Never castled in 0 of 0 games of 15 or more moves."
        );
        // winning and saving: five games reached 90 and had 3 wins, a draw and a loss; two reached 10
        let won = p.group("convert:won").unwrap();
        assert_eq!(
            (won.games, won.moves, won.too_few, won.results),
            (5, 40, false, Some((3, 1, 1)))
        );
        assert_eq!(
            won.sentence,
            "Reached a won position in 5 games: you won 3, drew 1 and lost 1."
        );
        let saved = p.group("convert:saved").unwrap();
        assert_eq!(
            (saved.games, saved.moves, saved.too_few, saved.results),
            (2, 16, true, Some((1, 0, 0)))
        );
        assert_eq!(
            saved.sentence,
            "Reached a lost position in 2 games: too few to say."
        );
        assert_eq!(p.group("lost:silly").unwrap().of, Some(0));
    }

    /// Mutants: the helpers of the profile.
    #[test]
    fn the_small_helpers_of_the_profile() {
        // a score is 1, 0.5 or 0 for the person's side, and an unfinished game has none
        let mut g = game(1, 1, Vec::new());
        for (color, result, score) in [
            (Color::White, GameResult::WhiteWins, Some(1.0)),
            (Color::White, GameResult::BlackWins, Some(0.0)),
            (Color::Black, GameResult::BlackWins, Some(1.0)),
            (Color::Black, GameResult::WhiteWins, Some(0.0)),
            (Color::White, GameResult::Draw, Some(0.5)),
            (Color::White, GameResult::Unfinished, None),
        ] {
            g.color = color;
            g.result = result;
            assert_eq!(g.score(), score, "{color:?} {result:?}");
        }
        // rates need something to divide by
        assert_eq!(per_100(1, 4), Some(25.0));
        assert_eq!(per_100(0, 5), Some(0.0));
        assert_eq!(per_100(3, 0), None);
        assert_eq!(per_100_f(30.0, 120), Some(25.0));
        assert_eq!(per_100_f(5.0, 0), None);
        // the window keeps the newest games, oldest first
        let five: Vec<ProfileGame> = (1..=5)
            .map(|i| game(i, u8::try_from(i).unwrap(), Vec::new()))
            .collect();
        let ids = |w: Window| {
            window_of(five.clone(), w)
                .iter()
                .map(|g| g.id.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(Window::Last(2)), [4, 5]);
        assert_eq!(ids(Window::Last(5)), [1, 2, 3, 4, 5]);
        assert_eq!(ids(Window::Last(9)), [1, 2, 3, 4, 5]);
        assert_eq!(ids(Window::All), [1, 2, 3, 4, 5]);
        // sections: a name and a title each, and the groups of one section
        let names = [
            (Section::Reasons, "reasons", "Why your moves went wrong"),
            (Section::Themes, "themes", "What you missed"),
            (Section::Phase, "phase", "By phase of the game"),
            (Section::Clock, "clock", "By time left on your clock"),
            (Section::Piece, "piece", "By piece moved"),
            (Section::Castling, "castling", "Castling"),
            (
                Section::Conversion,
                "conversion",
                "Winning and saving games",
            ),
            (Section::Lost, "lost", "What lost you games"),
        ];
        for (section, key, title) in names {
            assert_eq!((section.key(), section.title()), (key, title));
        }
        let p = weaknesses(&world(), Window::All);
        assert_eq!(p.section(Section::Phase).count(), 3);
        assert!(
            p.section(Section::Phase)
                .all(|g| g.section == Section::Phase)
        );
        assert_eq!(p.section(Section::Conversion).count(), 2);
    }

    /// Mutants: the search words of every kind of group, and the check that finds each group again by
    /// them.
    #[test]
    fn each_group_has_its_words_and_the_words_find_the_group() {
        let clock = ClockBucket::ALL[0];
        let expected = [
            ("reason:silly", Some("silly")),
            ("reason:hung_piece", Some("hung piece")),
            ("theme:fork", Some("missed fork")),
            ("phase:opening", Some("opening")),
            ("piece:queen", Some("queen")),
            ("castle:moves", Some("castle")),
            ("castle:kingside", Some("castled kingside")),
            ("castle:queenside", Some("castled queenside")),
            ("castle:never", Some("never castled")),
            ("convert:won", Some("was winning")),
            ("convert:saved", Some("was lost")),
            ("lost:silly", Some("turning point silly")),
            ("lost:not_weak", Some("turning point not weak")),
            ("reason:bogus", None),
            ("theme:bogus", None),
            ("phase:bogus", None),
            ("piece:bogus", None),
            ("castle:bogus", None),
            ("convert:bogus", None),
            ("lost:bogus", None),
            ("nothing", None),
            ("clock:bogus", None),
            ("bogus:silly", None),
        ];
        for (key, words) in expected {
            assert_eq!(words_of(key).as_deref(), words, "{key}");
        }
        assert_eq!(
            words_of(clock.key()),
            Some(format!("clock {}", clock.words()))
        );
        // every group of the world is found again by its words, in the unit it is counted in
        let checks = words_check(&world());
        assert!(!checks.is_empty());
        assert!(
            checks.iter().all(WordsCheck::ok),
            "{:?}",
            checks.iter().filter(|c| !c.ok()).collect::<Vec<_>>()
        );
        let unit = |key: &str| {
            checks
                .iter()
                .find(|c| c.key == key)
                .map(|c| (c.unit, c.expected, c.found))
        };
        assert_eq!(unit("reason:silly"), Some(("moves", 30, 30)));
        assert_eq!(unit("phase:middlegame"), Some(("moves", 36, 36)));
        assert_eq!(unit("castle:moves"), Some(("moves", 36, 36)));
        assert_eq!(unit("castle:kingside"), Some(("games", 5, 5)));
        assert_eq!(unit("convert:won"), Some(("games", 5, 5)));
        assert_eq!(unit("convert:saved"), Some(("games", 2, 2)));
        let off = WordsCheck {
            key: "x".into(),
            words: "x".into(),
            unit: "moves",
            expected: 3,
            found: 4,
        };
        assert!(!off.ok());
        assert!(WordsCheck { found: 3, ..off }.ok());
    }
}
