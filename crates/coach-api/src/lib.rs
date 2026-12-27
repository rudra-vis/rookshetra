//! The data shapes shared by the desktop commands (Tauri) and the TypeScript UI. They are plain
//! serde types; `ts-rs` generates the matching
//! TypeScript (`ui/src/api/types.gen.ts`, see `typescript`), so the two sides cannot drift.
//!
//! No behaviour lives here except conversions from `coach-core` types.

pub mod screens;

use coach_core::cards::GameCardData;
use coach_core::details::Termination;
use coach_core::grades::Grade;
use coach_core::model::{Color, GameResult, SourceName, StoredGame, TimeControl};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The user's saved settings. An empty string means "not set".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Settings {
    pub lichess_username: String,
    pub chesscom_username: String,
    /// Sent to Lichess and Chess.com in the User-Agent so they can reach you if the app misbehaves.
    pub contact_email: String,
    /// How deep the engine searches each position: higher is slower and more accurate.
    #[serde(default = "default_engine_depth")]
    pub engine_depth: u8,
    /// How deep the move map searches a position (Step 10d). One search scores every legal move,
    /// so it is lower than `engine_depth`.
    #[serde(default = "default_move_map_depth")]
    pub move_map_depth: u8,
    /// Whether a clicked piece's squares get a dot (Step 10ag). The frame on the piece is always shown.
    #[serde(default = "default_show_legal_moves")]
    pub show_legal_moves: bool,
    /// The assist level of the last game started, and the ticks of the last Custom one (Step 10af).
    #[serde(default = "default_last_assist")]
    pub last_assist: String,
    #[serde(default)]
    pub last_custom: Vec<String>,
    /// The time control of the last game started: "1800+0" the first time (Step 10ad).
    #[serde(default = "default_last_clock")]
    pub last_clock: String,
    /// Which engine plays Easy, Mid and Best in the games started from now on. The Play menu offers
    /// "one-pick-habits" (Natural) and "one-pick-habits-plain" (Unpredictable), the first until the
    /// other is chosen (Step 10bp); a stored "new", "one-pick", "one-pick-control" or "10aj" is read as
    /// "one-pick-habits-plain".
    #[serde(default = "default_human_engine")]
    pub human_engine: String,
    /// The colour theme (Step 10ax): "system" follows the computer (the default, so nothing changes
    /// until the person chooses), "dark" or "light".
    #[serde(default = "default_theme")]
    pub theme: String,
    /// "Analyse on its own" (Step 10ba): the engine analyses the newest this many of your games by
    /// itself, whatever the size of the account: 10, 50, 100 (the default), 200, or 0 for all.
    #[serde(default = "default_analyse_newest")]
    pub analyse_newest: u32,
    /// Games added to that window by "Analyse more" on the Games screen; back to 0 when
    /// `analyse_newest` changes.
    #[serde(default)]
    pub analyse_extra: u32,
    /// How many games make each pile on the Progress page (Step 10bb): the newest N against the N
    /// before. 10, 25 (the default), 50, 100 or 200; changed only on that page.
    #[serde(default = "default_progress_window")]
    pub progress_window: u32,
    /// The speed Progress counts (Step 10bi): `all`, a speed key, or empty for the one with most
    /// games.
    #[serde(default)]
    pub progress_speed: String,
}

/// The choices of "Analyse on its own"; 0 is all.
pub const ANALYSE_CHOICES: [u32; 5] = [10, 50, 100, 200, 0];

fn default_analyse_newest() -> u32 {
    100
}

/// The pile sizes of the Progress page (Step 10bb).
pub const PROGRESS_WINDOWS: [u32; 5] = [10, 25, 50, 100, 200];

fn default_progress_window() -> u32 {
    25
}

fn default_theme() -> String {
    "system".to_owned()
}

fn default_human_engine() -> String {
    "one-pick-habits".to_owned()
}

/// 30 minutes: 165 of the owner's 282 games are 1800+0.
fn default_last_clock() -> String {
    "1800+0".to_owned()
}

fn default_last_assist() -> String {
    "full".to_owned()
}

fn default_show_legal_moves() -> bool {
    true
}

/// The move map's default search depth (about 1.5 to 2.5 s a position, measured in Step 10d).
pub const DEFAULT_MOVE_MAP_DEPTH: u8 = 12;

fn default_move_map_depth() -> u8 {
    DEFAULT_MOVE_MAP_DEPTH
}

/// The depth the config file also defaults to.
pub const DEFAULT_ENGINE_DEPTH: u8 = 16;

fn default_engine_depth() -> u8 {
    DEFAULT_ENGINE_DEPTH
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lichess_username: String::new(),
            chesscom_username: String::new(),
            contact_email: String::new(),
            engine_depth: DEFAULT_ENGINE_DEPTH,
            move_map_depth: DEFAULT_MOVE_MAP_DEPTH,
            show_legal_moves: default_show_legal_moves(),
            last_assist: default_last_assist(),
            last_custom: Vec::new(),
            last_clock: default_last_clock(),
            human_engine: default_human_engine(),
            theme: default_theme(),
            analyse_newest: default_analyse_newest(),
            analyse_extra: 0,
            progress_window: default_progress_window(),
            progress_speed: String::new(),
        }
    }
}

/// A game site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Lichess,
    ChessCom,
    /// A PGN file the user opened.
    File,
    /// A game played against the engine in the app (Step 10k).
    Engine,
}

impl From<SourceName> for Site {
    fn from(s: SourceName) -> Self {
        match s {
            SourceName::Lichess => Site::Lichess,
            SourceName::ChessCom => Site::ChessCom,
            SourceName::File => Site::File,
            SourceName::Engine => Site::Engine,
        }
    }
}

/// One line of the games list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GameSummary {
    #[ts(type = "number")]
    pub id: i64,
    pub site: Site,
    /// Unix seconds, UTC.
    #[ts(type = "number")]
    pub played_at: i64,
    pub white: String,
    pub black: String,
    /// The side the user played, when known.
    pub my_color: Option<String>,
    /// `1-0`, `0-1`, `1/2-1/2` or `*`.
    pub result: String,
    /// The clock as a PGN writes it ("1800+0"), to work out the time a move took. The screens show
    /// `clock` instead.
    pub time_control: String,
    /// "30+0", "3 days per move"; `None` when the game has no clock or it is not known (Step 10bj).
    pub clock: Option<String>,
    pub my_rating: Option<u32>,
    pub opening_eco: Option<String>,
    /// The opening family ("Sicilian Defense"), when the book knows it (Step 10i, Find similar).
    pub opening_family: Option<String>,
    /// `bullet`, `blitz`, `rapid`, `classical`, `daily` or `unknown` (Step 10i, Find similar).
    pub speed: String,
    pub plies: u32,
    /// True for a study game (Step 10w): both sides are marked and no move is "yours".
    pub study: bool,
    /// True for a game he played against the engine (Step 10k): reviewed like his own, never in his numbers.
    pub engine: bool,
}

impl GameSummary {
    /// The list line for a stored game with this id.
    pub fn from_stored(id: i64, g: &StoredGame) -> Self {
        Self {
            id,
            site: g.source.into(),
            played_at: g.played_at.unix_timestamp(),
            white: coach_core::levels::shown_player(&g.white),
            black: coach_core::levels::shown_player(&g.black),
            my_color: g.my_color.map(|c| match c {
                Color::White => "white".to_owned(),
                Color::Black => "black".to_owned(),
            }),
            result: match g.result {
                GameResult::WhiteWins => "1-0",
                GameResult::BlackWins => "0-1",
                GameResult::Draw => "1/2-1/2",
                GameResult::Unfinished => "*",
            }
            .to_owned(),
            time_control: g.time_control.as_pgn(),
            clock: clock_words(g.time_control),
            my_rating: g.my_rating.map(u32::from),
            opening_eco: g.opening_eco.clone(),
            opening_family: g.details.opening_family.clone(),
            speed: g.details.speed.as_str().to_owned(),
            plies: u32::try_from(g.plies.len()).unwrap_or(u32::MAX),
            study: g.details.origin == coach_core::details::Origin::Study,
            engine: g.details.origin == coach_core::details::Origin::Engine,
        }
    }
}

/// Which games to list: `limit` games after skipping `offset`, newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GamePage {
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GameList {
    pub games: Vec<GameSummary>,
    /// All games of the user, not only this page.
    pub total: u32,
}

/// Where a game stands in the analysis queue, as a card says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum CardState {
    Analysed,
    Waiting,
    /// The analysis stopped with an error in this run; Retry is on the status line.
    Failed,
    /// Not analysed and not queued: older than the newest games "Analyse on its own" takes
    /// (Step 10ba). "Analyse this game" on Review and "Analyse more" on Games start it.
    Older,
}

/// The mistakes of one side, by grade. Their sum is the card's mistake count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MistakeCounts {
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub misses: u32,
    pub blunders: u32,
}

/// One game of the Games screen, with everything its card shows (Step 10g). The numbers about
/// the user are `None` while the game is not analysed or the user's side is unknown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct GameCard {
    #[ts(type = "number")]
    pub id: i64,
    /// For a saved game against Easy, Mid or Best: the level and what played it (Step 10as).
    pub played_with: Option<String>,
    pub site: Site,
    /// Unix seconds, UTC.
    #[ts(type = "number")]
    pub played_at: i64,
    pub white: String,
    pub black: String,
    pub my_color: Option<String>,
    /// `1-0`, `0-1`, `1/2-1/2` or `*`.
    pub result: String,
    /// The clock as people say it: `3+2` (minutes plus seconds), `30s+0`, `3 days per move`.
    pub clock: Option<String>,
    /// `bullet`, `blitz`, `rapid`, `classical`, `daily` or `unknown`.
    pub speed: String,
    pub white_rating: Option<u32>,
    pub black_rating: Option<u32>,
    /// How it ended in words ("Checkmate", "On time"); `None` when unknown.
    pub ending: Option<String>,
    pub opening_family: Option<String>,
    pub opening_eco: Option<String>,
    pub state: CardState,
    /// The user's accuracy, 0 to 100.
    pub accuracy: Option<f64>,
    pub mistakes: Option<MistakeCounts>,
    /// The position after the last move; `None` for a game with no moves.
    pub final_fen: Option<String>,
    pub plies: u32,
    /// The game on its site (https only); `None` for a file game.
    pub site_url: Option<String>,
    /// True for a study game (Step 10w): a game from a file, kept apart from the user's own.
    pub study: bool,
    /// True for a game he played against the engine (Step 10k).
    pub engine: bool,
    /// Both sides' accuracy, for a study game only (no side is "yours").
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    /// How exactly `played_at` is known: `day`, `month`, `year` or `unknown` (a file may give
    /// only a year, or none; then the card says so and `played_at` is the import time).
    pub date_precision: String,
    /// For a game played from a position of another one: "from <white> vs <black>, move N"
    /// (Step 10aw).
    pub from: Option<String>,
    /// The user put a star on it (Step 10br).
    pub starred: bool,
}

fn clock_words(tc: TimeControl) -> Option<String> {
    match tc {
        TimeControl::Clock {
            base_secs,
            increment_secs,
        } if base_secs >= 60 && base_secs % 60 == 0 => {
            Some(format!("{}+{increment_secs}", base_secs / 60))
        }
        TimeControl::Clock {
            base_secs,
            increment_secs,
        } => Some(format!(
            "{}:{:02}+{increment_secs}",
            base_secs / 60,
            base_secs % 60
        )),
        TimeControl::Correspondence { secs_per_move } => {
            let days = secs_per_move / 86_400;
            Some(match days {
                0 if secs_per_move >= 3600 && secs_per_move % 3600 == 0 => {
                    let hours = secs_per_move / 3600;
                    format!("{hours} hour{} per move", if hours == 1 { "" } else { "s" })
                }
                0 => format!("{secs_per_move}s per move"),
                1 => "1 day per move".to_owned(),
                n => format!("{n} days per move"),
            })
        }
        TimeControl::Unknown => None,
    }
}

impl GameCard {
    /// The card for one game. `failed` is true when this run's analysis of the game failed.
    pub fn from_data(d: &GameCardData, failed: bool) -> Self {
        let state = if d.analysed() {
            CardState::Analysed
        } else if failed {
            CardState::Failed
        } else {
            CardState::Waiting
        };
        // numbers belong to a finished analysis: stats saved before the version is set (a failed
        // write in between) are not shown next to Waiting or Failed
        let mine = d
            .my_color
            .zip(d.stats)
            .filter(|_| state == CardState::Analysed);
        let study_card = d.details.origin == coach_core::details::Origin::Study;
        let study_stats = d
            .stats
            .filter(|_| study_card && state == CardState::Analysed);
        let ending = match d.details.termination {
            Termination::Unknown => None,
            t => Some(t.label().to_owned()),
        };
        let from = d.from.as_ref().map(|f| {
            let at = match f.move_number {
                0 => "the start".to_owned(),
                n => format!("move {n}"),
            };
            format!(
                "from {} vs {}, {at}",
                coach_core::levels::shown_player(&f.white),
                coach_core::levels::shown_player(&f.black)
            )
        });
        Self {
            id: d.id.0,
            from,
            starred: d.starred,
            played_with: None,
            site: d.source.into(),
            played_at: d.played_at.unix_timestamp(),
            white: coach_core::levels::shown_player(&d.white),
            black: coach_core::levels::shown_player(&d.black),
            my_color: d.my_color.map(|c| match c {
                Color::White => "white".to_owned(),
                Color::Black => "black".to_owned(),
            }),
            result: match d.result {
                GameResult::WhiteWins => "1-0",
                GameResult::BlackWins => "0-1",
                GameResult::Draw => "1/2-1/2",
                GameResult::Unfinished => "*",
            }
            .to_owned(),
            clock: clock_words(d.time_control),
            speed: d.details.speed.as_str().to_owned(),
            white_rating: d.details.white_elo.map(u32::from),
            black_rating: d.details.black_elo.map(u32::from),
            ending,
            opening_family: d.details.opening_family.clone(),
            opening_eco: d.opening_eco.clone(),
            state,
            accuracy: mine.and_then(|(c, s)| s.accuracy(c)),
            mistakes: mine.map(|(c, s)| {
                let n = s.counts(c);
                let at = |g: Grade| n.get(g as usize).copied().unwrap_or(0);
                MistakeCounts {
                    inaccuracies: at(Grade::Inaccuracy),
                    mistakes: at(Grade::Mistake),
                    misses: at(Grade::Miss),
                    blunders: at(Grade::Blunder),
                }
            }),
            final_fen: d.final_fen().map(|f| f.0),
            plies: d.ply_count,
            site_url: d.site_url(),
            study: study_card,
            engine: d.details.origin == coach_core::details::Origin::Engine,
            white_accuracy: study_stats.and_then(|s| s.white_accuracy),
            black_accuracy: study_stats.and_then(|s| s.black_accuracy),
            date_precision: if d.source == SourceName::File {
                coach_core::study::date_precision(d.pgn_date.as_deref())
                    .as_str()
                    .to_owned()
            } else {
                "day".to_owned()
            },
        }
    }
}

/// True only for a game page on Lichess or Chess.com: `https://lichess.org/<id>` or
/// `https://www.chess.com/game/<live|daily>/<id>`, nothing after the id. The desktop shell asks
/// this before it hands an address to the system browser, so a card can never open anything else.
pub fn is_game_link(url: &str) -> bool {
    let plain = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric());
    if let Some(id) = url.strip_prefix("https://lichess.org/") {
        return plain(id);
    }
    url.strip_prefix("https://www.chess.com/game/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(kind, id)| matches!(kind, "live" | "daily") && plain(id))
}

/// Where to find the maker (the card "About me"). Only exactly these: on LinkedIn, on X and in an
/// email address, one more letter would be somebody else.
const MAKER_LINKS: [&str; 3] = [
    "https://www.linkedin.com/in/rudranil-bhowmik-a23057433/",
    "https://x.com/4rkh4ng31",
    "mailto:contact@rudranilbhowmik.dev",
];

/// True for a page on one of the sites the app's own text links to (About and "How the numbers are
/// worked out"), and an opening's page: GitHub, the maker's website, the Lichess
/// open database, Wikibooks, the pictures of the chess pieces on Wikimedia Commons and the Creative
/// Commons licences, or one of `MAKER_LINKS`. No query, so nothing can be smuggled along.
pub fn is_site_link(url: &str) -> bool {
    let plain = |rest: &str| {
        rest.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._/#".contains(&b))
    };
    [
        "https://github.com/",
        "https://rudranilbhowmik.dev/",
        "https://database.lichess.org/",
        "https://en.wikibooks.org/wiki/",
        "https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces/",
        "https://creativecommons.org/licenses/",
    ]
    .iter()
    .any(|site| url.strip_prefix(site).is_some_and(plain))
        || MAKER_LINKS.contains(&url)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct GameCardList {
    pub cards: Vec<GameCard>,
    /// All games of the user, not only this page.
    pub total: u32,
}

/// What a search found (Step 10h): one page of cards, how many games matched in all, and what
/// each word turned into, so the search bar can show a chip per understood filter and say which
/// words were not understood.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct GameSearchResult {
    pub cards: Vec<GameCard>,
    /// All matching games, not only this page.
    pub total: u32,
    /// "own" (my games) or "study".
    pub view: String,
    /// One phrase per understood filter, in the order typed ("lost", "as Black").
    pub understood: Vec<String>,
    /// The words no parser understood, as typed, in order.
    pub not_understood: Vec<String>,
}

/// One value of a group in the filter panel (Step 10ab): a checkbox with its count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FacetValueView {
    /// The words that tick it: typing them gives the same filter.
    pub word: String,
    pub label: String,
    /// Games it would show with the filters of the other groups kept.
    pub count: u32,
    pub selected: bool,
}

/// The lowest and highest value of a slider group, and where the search already cuts it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct FacetRangeView {
    pub min: f64,
    pub max: f64,
    pub from: Option<f64>,
    pub to: Option<f64>,
}

/// One group of the filter panel: checkboxes (`values`) or a slider (`range`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FacetGroupView {
    /// "result", "colour", "speed", "opening", "ending", "date", "accuracy", "rating", "rival",
    /// "moves", "analysed" or "has".
    pub kind: String,
    pub title: String,
    pub values: Vec<FacetValueView>,
    pub range: Option<FacetRangeView>,
}

/// A filter the search has, with its canonical words, so the panel can rebuild the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AppliedFilter {
    pub kind: String,
    pub word: String,
}

/// What the filter panel shows for one search (Step 10ab).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SearchFacets {
    /// Games that pass every filter.
    pub total: u32,
    /// Games in the view, with no filter.
    pub all: u32,
    /// "own" or "study".
    pub view: String,
    pub applied: Vec<AppliedFilter>,
    pub not_understood: Vec<String>,
    pub groups: Vec<FacetGroupView>,
}

impl SearchFacets {
    /// The panel's numbers made from the core's counts and the parsed search.
    pub fn from_core(
        f: &coach_core::search::Facets,
        query: &coach_core::search::SearchQuery,
    ) -> Self {
        let groups = f
            .groups
            .iter()
            .map(|g| {
                let own: Vec<&coach_core::search::Filter> = query
                    .filters
                    .iter()
                    .filter(|x| x.kind() == g.kind)
                    .collect();
                let bounds = own.iter().find_map(|x| x.bounds());
                FacetGroupView {
                    kind: g.kind.key().to_owned(),
                    title: g.kind.title().to_owned(),
                    values: g
                        .values
                        .iter()
                        .filter_map(|v| {
                            Some(FacetValueView {
                                word: v.filter.word()?,
                                label: v.filter.label(),
                                count: v.count,
                                selected: v.selected,
                            })
                        })
                        .collect(),
                    range: g.range.map(|r| FacetRangeView {
                        min: r.min,
                        max: r.max,
                        from: bounds.and_then(|(a, _)| a),
                        to: bounds.and_then(|(_, b)| b),
                    }),
                }
            })
            .collect();
        SearchFacets {
            total: f.total,
            all: f.all,
            view: query.view.as_str().to_owned(),
            applied: query
                .filters
                .iter()
                .filter_map(|x| {
                    Some(AppliedFilter {
                        kind: x.kind().key().to_owned(),
                        word: x.word()?,
                    })
                })
                .collect(),
            not_understood: query.unknown.clone(),
            groups,
        }
    }
}

/// A game of an imported file that could not be saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PgnFailure {
    /// Its place in the file, 1 for the first.
    pub game: u32,
    pub reason: String,
}

/// What importing a PGN file did (Step 10w).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PgnImportResult {
    pub added: u32,
    pub already_there: u32,
    pub failed: Vec<PgnFailure>,
    /// The whole result in one sentence: "12 added, 3 already there, 1 could not be read (...)".
    pub summary: String,
}

impl PgnImportResult {
    pub fn from_report(report: &coach_core::study::ImportReport) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        Self {
            added: n(report.added),
            already_there: n(report.already_there),
            failed: report
                .failed
                .iter()
                .map(|f| PgnFailure {
                    game: n(f.game),
                    reason: f.reason.clone(),
                })
                .collect(),
            summary: report.summary(),
        }
    }
}

/// What one site's import did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SiteSummary {
    pub site: Site,
    pub fetched: u32,
    pub new: u32,
    /// Games that cannot be stored: variants, very short games, unreadable PGN.
    pub skipped: u32,
}

/// A site whose import failed while another site's went through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SiteFailure {
    pub site: Site,
    pub error: ApiError,
}

/// What an import did. `failures` is only filled when at least one site succeeded; an import
/// where every site failed is an error instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ImportSummary {
    pub sites: Vec<SiteSummary>,
    pub failures: Vec<SiteFailure>,
}

/// A failure the UI can show: a stable `code` to switch on and a sentence for the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

/// What an import reports while it runs, one event at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImportProgress {
    /// Asking `site` for games.
    Fetching { site: Site },
    /// `site` answered with `total` games.
    Fetched { site: Site, total: u32 },
    /// `done` of `total` games from `site` are saved or skipped.
    Saving { site: Site, done: u32, total: u32 },
    /// Everything finished.
    Finished { summary: ImportSummary },
    /// The import stopped.
    Failed { error: ApiError },
}

/// Every type above as TypeScript, one file, newest generation first. `cargo xtask types` writes
/// it to `ui/src/api/types.gen.ts`; `cargo xtask types-check` fails when that file differs.
pub fn typescript() -> String {
    let mut out = String::from(
        "// Generated by `cargo xtask types` from the Rust types in crates/coach-api. Do not edit.\n\n",
    );
    let decls = [
        Site::decl(),
        Settings::decl(),
        GameSummary::decl(),
        GamePage::decl(),
        GameList::decl(),
        CardState::decl(),
        MistakeCounts::decl(),
        GameCard::decl(),
        GameCardList::decl(),
        GameSearchResult::decl(),
        FacetValueView::decl(),
        FacetRangeView::decl(),
        FacetGroupView::decl(),
        AppliedFilter::decl(),
        SearchFacets::decl(),
        PgnFailure::decl(),
        PgnImportResult::decl(),
        SiteSummary::decl(),
        ApiError::decl(),
        SiteFailure::decl(),
        ImportSummary::decl(),
        ImportProgress::decl(),
        screens::LegalMove::decl(),
        screens::ExploreStart::decl(),
        screens::ExploreStep::decl(),
        screens::PlayStart::decl(),
        screens::ClockView::decl(),
        screens::DrillView::decl(),
        screens::DrillList::decl(),
        screens::DrillStart::decl(),
        screens::DrillState::decl(),
        screens::DrillCard::decl(),
        screens::DrillOutcome::decl(),
        screens::DrillStanding::decl(),
        screens::DrillSlip::decl(),
        screens::BookLineView::decl(),
        screens::OwnOpeningView::decl(),
        screens::BookView::decl(),
        screens::BookMoveView::decl(),
        screens::PlayMove::decl(),
        screens::PlayEnd::decl(),
        screens::PlayState::decl(),
        screens::PlaySuggestion::decl(),
        screens::LevelChoice::decl(),
        screens::OpponentRecordView::decl(),
        screens::LastGameView::decl(),
        screens::HumanStatus::decl(),
        screens::BotLine::decl(),
        screens::ClockPlays::decl(),
        screens::RemakeView::decl(),
        screens::PlayCard::decl(),
        screens::CheckView::decl(),
        screens::StuckPiece::decl(),
        screens::PlayThreat::decl(),
        screens::TablebaseStatus::decl(),
        screens::PlayHint::decl(),
        screens::SquareCountView::decl(),
        screens::ThreatenedView::decl(),
        screens::SquareFixView::decl(),
        screens::MoveSafetyView::decl(),
        screens::SquareControl::decl(),
        screens::MoveHistory::decl(),
        screens::MapContext::decl(),
        screens::MapMoveView::decl(),
        screens::MoveMapView::decl(),
        screens::ReviewGrade::decl(),
        screens::ReviewAccuracy::decl(),
        screens::BetterMove::decl(),
        screens::Film::decl(),
        screens::LineStep::decl(),
        screens::ReviewMove::decl(),
        screens::EvalPoint::decl(),
        screens::PictureArrow::decl(),
        screens::BoardPicture::decl(),
        screens::Sentence::decl(),
        screens::Trap::decl(),
        screens::LittleBetter::decl(),
        screens::MoveExplanation::decl(),
        screens::LabelCounts::decl(),
        screens::ReasonCount::decl(),
        screens::TurningPoint::decl(),
        screens::FromGame::decl(),
        screens::PlayedFromRow::decl(),
        screens::GameReview::decl(),
        screens::AnalysisProgress::decl(),
        screens::AnalysisSummary::decl(),
        screens::QueueState::decl(),
        screens::QueueStatus::decl(),
        screens::PuzzleSummary::decl(),
        screens::PuzzleChip::decl(),
        screens::PuzzleNumbers::decl(),
        screens::MistakeKind::decl(),
        screens::PuzzleFilters::decl(),
        screens::PuzzleList::decl(),
        screens::PuzzleView::decl(),
        screens::PuzzleHint::decl(),
        screens::PuzzleSolution::decl(),
        screens::PracticeBand::decl(),
        screens::PracticeTheme::decl(),
        screens::PracticeHub::decl(),
        screens::PracticeView::decl(),
        screens::PracticeLink::decl(),
        screens::PuzzleAnswer::decl(),
        screens::OpeningRow::decl(),
        screens::WeaknessProfile::decl(),
        screens::WeaknessGroup::decl(),
        screens::WeaknessWeek::decl(),
        screens::ProgressPage::decl(),
        screens::ProgressTop::decl(),
        screens::ProgressBar::decl(),
        screens::ProgressGameGroup::decl(),
        screens::ProgressRate::decl(),
        screens::ProgressTrain::decl(),
        screens::ProgressTrainNow::decl(),
        screens::ProgressBetter::decl(),
        screens::ProgressCost::decl(),
        screens::ProgressWon::decl(),
        screens::ProgressPoint::decl(),
        screens::ProgressKind::decl(),
        screens::ProgressSpeed::decl(),
        screens::ProgressArrow::decl(),
        screens::ProgressChart::decl(),
        screens::TodayPage::decl(),
        screens::TodaySite::decl(),
        screens::TodayReviews::decl(),
        screens::TodayNew::decl(),
        screens::TodayGame::decl(),
        screens::TodayStep::decl(),
        screens::MomentView::decl(),
        screens::MomentList::decl(),
        screens::MomentFacetValue::decl(),
        screens::MomentFacetGroup::decl(),
        screens::MomentFacets::decl(),
        screens::FamilyView::decl(),
        screens::OpeningFamilies::decl(),
        screens::LineMoveView::decl(),
        screens::GameMention::decl(),
        screens::VariationView::decl(),
        screens::OpeningPage::decl(),
        screens::AnswersView::decl(),
        screens::AnswerView::decl(),
        screens::IdeaView::decl(),
        screens::BookOpeningView::decl(),
        screens::LessonMoveView::decl(),
        screens::LessonView::decl(),
        screens::LessonRow::decl(),
        screens::OpeningHit::decl(),
        screens::SlipMark::decl(),
        screens::TreeNodeView::decl(),
        screens::OpeningTree::decl(),
        screens::DrillStepView::decl(),
        screens::DrillLineRow::decl(),
        screens::DrillLines::decl(),
        screens::DrillLineView::decl(),
        screens::DrillAnswer::decl(),
        screens::GameTrendPoint::decl(),
        screens::Dashboard::decl(),
        screens::AppInfo::decl(),
        screens::UpdateInfo::decl(),
    ];
    for d in decls {
        out.push_str("export ");
        out.push_str(&d);
        out.push_str("\n\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::{Ply, START_FEN, TimeControl, UserId};
    use time::OffsetDateTime;

    fn stored(color: Option<Color>, result: GameResult) -> StoredGame {
        StoredGame {
            user: UserId("local".into()),
            source: SourceName::ChessCom,
            source_id: "x".into(),
            pgn: "*".into(),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_123).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: color,
            result,
            time_control: TimeControl::Unknown,
            my_rating: Some(1500),
            opening_eco: Some("C50".into()),
            details: coach_core::details::GameDetails::default(),
            plies: vec![
                Ply {
                    san: "e4".into(),
                    uci: "e2e4".into(),
                    fen_before: coach_core::model::Fen(START_FEN.into()),
                    clock_ms: None,
                };
                3
            ],
        }
    }

    fn card_data(
        my: Option<Color>,
        version: u8,
        stats: Option<coach_core::cards::GameStats>,
    ) -> GameCardData {
        GameCardData {
            starred: false,
            assist: None,
            from: None,
            id: coach_core::model::GameId(5),
            source: SourceName::Lichess,
            source_id: "AbCd1234".into(),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: my,
            result: GameResult::WhiteWins,
            time_control: TimeControl::Clock {
                base_secs: 180,
                increment_secs: 2,
            },
            my_rating: Some(1500),
            opening_eco: Some("C50".into()),
            details: coach_core::details::GameDetails {
                white_elo: Some(1500),
                black_elo: Some(1612),
                termination: Termination::Resignation,
                speed: coach_core::details::Speed::Blitz,
                opening_family: Some("Italian Game".into()),
                origin: coach_core::details::Origin::Own,
            },
            ply_count: 2,
            last_ply: Some((coach_core::model::Fen(START_FEN.into()), "e2e4".into())),
            start: vec!["e4".into()],
            analysis_version: version,
            stats,
            pgn_date: None,
        }
    }

    #[test]
    fn s10g_6_a_card_carries_the_numbers_for_the_users_side() {
        let mut stats = coach_core::cards::GameStats {
            white_accuracy: Some(91.5),
            black_accuracy: Some(70.0),
            white_counts: [0; 10],
            black_counts: [0; 10],
            white_has: 0,
            black_has: 0,
            rules_version: coach_core::cards::RULES_VERSION,
        };
        stats.black_counts[Grade::Inaccuracy as usize] = 2;
        stats.black_counts[Grade::Blunder as usize] = 1;
        stats.black_counts[Grade::Good as usize] = 20;
        let black = GameCard::from_data(&card_data(Some(Color::Black), 2, Some(stats)), false);
        assert_eq!(black.accuracy, Some(70.0));
        assert_eq!(
            black.mistakes,
            Some(MistakeCounts {
                inaccuracies: 2,
                mistakes: 0,
                misses: 0,
                blunders: 1
            })
        );
        assert_eq!(black.state, CardState::Analysed);
        assert_eq!(black.clock.as_deref(), Some("3+2"));
        assert_eq!(black.speed, "blitz");
        assert_eq!(
            (black.white_rating, black.black_rating),
            (Some(1500), Some(1612))
        );
        assert_eq!(black.ending.as_deref(), Some("Resignation"));
        assert_eq!(black.opening_family.as_deref(), Some("Italian Game"));
        assert_eq!(
            black.site_url.as_deref(),
            Some("https://lichess.org/AbCd1234")
        );
        assert!(
            black
                .final_fen
                .as_deref()
                .is_some_and(|f| f.starts_with("rnbqkbnr/pppppppp/8/8/4P3/"))
        );
        let white = GameCard::from_data(&card_data(Some(Color::White), 2, Some(stats)), false);
        assert_eq!(white.accuracy, Some(91.5));
        assert_eq!(white.mistakes.map(|m| m.blunders), Some(0));
    }

    #[test]
    fn s10w_9_a_study_card_is_marked_shows_both_accuracies_and_no_numbers_about_you() {
        let mut stats = coach_core::cards::GameStats {
            white_accuracy: Some(91.5),
            black_accuracy: Some(70.0),
            white_counts: [0; 10],
            black_counts: [0; 10],
            white_has: 0,
            black_has: 0,
            rules_version: coach_core::cards::RULES_VERSION,
        };
        stats.white_counts[Grade::Blunder as usize] = 1;
        let mut data = card_data(None, 2, Some(stats));
        data.source = SourceName::File;
        data.details.origin = coach_core::details::Origin::Study;
        data.pgn_date = Some("1930.??.??".into());
        let card = GameCard::from_data(&data, false);
        assert!(card.study);
        assert_eq!((card.accuracy, card.mistakes), (None, None));
        assert_eq!(
            (card.white_accuracy, card.black_accuracy),
            (Some(91.5), Some(70.0))
        );
        assert_eq!(card.date_precision, "year");
        assert_eq!(card.site_url, None);
        data.pgn_date = None;
        assert_eq!(GameCard::from_data(&data, false).date_precision, "unknown");
        // an own game: not study, no side-by-side accuracies, a day-exact date
        let own = GameCard::from_data(&card_data(Some(Color::White), 2, Some(stats)), false);
        assert!(!own.study);
        assert_eq!((own.white_accuracy, own.black_accuracy), (None, None));
        assert_eq!(own.date_precision, "day");
    }

    #[test]
    fn s10w_9_a_file_import_result_reads_like_the_report() {
        let report = coach_core::study::ImportReport {
            added: 12,
            already_there: 3,
            failed: vec![coach_core::study::Failed {
                game: 7,
                reason: "illegal move".into(),
            }],
        };
        let result = PgnImportResult::from_report(&report);
        assert_eq!((result.added, result.already_there), (12, 3));
        assert_eq!(result.failed.len(), 1);
        assert_eq!(
            (result.failed[0].game, result.failed[0].reason.as_str()),
            (7, "illegal move")
        );
        assert!(result.summary.starts_with("12 added, 3 already there"));
    }

    #[test]
    fn s10g_7_card_states_waiting_failed_unknown_colour_and_no_details() {
        let waiting = GameCard::from_data(&card_data(Some(Color::White), 0, None), false);
        assert_eq!(
            (waiting.state, waiting.accuracy, waiting.mistakes),
            (CardState::Waiting, None, None)
        );
        let failed = GameCard::from_data(&card_data(Some(Color::White), 0, None), true);
        assert_eq!(failed.state, CardState::Failed);
        // analysed but the user's side is unknown: no numbers "about you"
        let stats = coach_core::cards::GameStats {
            white_accuracy: Some(80.0),
            black_accuracy: Some(80.0),
            white_counts: [0; 10],
            black_counts: [0; 10],
            white_has: 0,
            black_has: 0,
            rules_version: coach_core::cards::RULES_VERSION,
        };
        let unknown = GameCard::from_data(&card_data(None, 2, Some(stats)), false);
        assert_eq!(
            (unknown.state, unknown.accuracy, unknown.mistakes),
            (CardState::Analysed, None, None)
        );
        // stats saved but the analysis never finished: no numbers next to Waiting
        let half = GameCard::from_data(&card_data(Some(Color::White), 1, Some(stats)), false);
        assert_eq!(
            (half.state, half.accuracy, half.mistakes),
            (CardState::Waiting, None, None)
        );
        // an analysed game whose stats are not written yet shows no numbers
        let unwritten = GameCard::from_data(&card_data(Some(Color::White), 2, None), false);
        assert_eq!(
            (unwritten.state, unwritten.accuracy),
            (CardState::Analysed, None)
        );
        let mut bare = card_data(Some(Color::White), 0, None);
        bare.details = coach_core::details::GameDetails::default();
        bare.time_control = TimeControl::Unknown;
        bare.result = GameResult::Unfinished;
        bare.last_ply = None;
        let bare = GameCard::from_data(&bare, false);
        assert_eq!(
            (bare.ending, bare.clock, bare.final_fen, bare.white_rating),
            (None, None, None, None)
        );
        assert_eq!(bare.result, "*");
    }

    /// An analysed game of eight quiet moves where Black loses ground on moves 2 and 4.
    fn swung(result: GameResult) -> (StoredGame, Vec<coach_core::model::PlyEval>) {
        use coach_core::model::{Eval, Fen, PlyEval};
        let ucis = [
            "a2a3", "a7a6", "b2b3", "b7b6", "c2c3", "c7c6", "d2d3", "d7d6",
        ];
        let mut fen = Fen(START_FEN.into());
        let mut plies = Vec::new();
        for u in ucis {
            let next = fen.after_uci(u).unwrap();
            plies.push(Ply {
                san: u.into(),
                uci: u.into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = next;
        }
        // White's view: Black is a little ahead before its second move, then far behind
        let evals = [20, 25, -10, -10, 330, 335, 340, 345, 740]
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval {
                second: Some(Eval::Cp(cp - 10)),
                depth: 12,
                ..PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp))
            })
            .collect();
        let mut game = stored(Some(Color::Black), result);
        game.plies = plies;
        (game, evals)
    }

    fn review_of(game: &StoredGame, evals: &[coach_core::model::PlyEval]) -> screens::GameReview {
        screens::GameReview::build(
            coach_core::model::GameId(5),
            game,
            evals,
            &coach_core::winchance::Thresholds::default(),
        )
    }

    /// S10aw-4: the review of a game that ends on the board says why nothing can be played there.
    #[test]
    fn s10aw_4_the_review_says_why_nothing_can_be_played_from_a_mate() {
        let ply = |uci: &str, fen: &str| coach_core::model::Ply {
            san: uci.into(),
            uci: uci.into(),
            fen_before: coach_core::model::Fen(fen.into()),
            clock_ms: None,
        };
        let mut game = stored(Some(Color::Black), GameResult::BlackWins);
        game.plies = vec![ply(
            "d8h4",
            "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2",
        )];
        let note = review_of(&game, &[]).final_note.expect("a note");
        assert!(note.contains("checkmate"), "{note}");
        game.plies[0].uci = "g8f6".into();
        assert_eq!(review_of(&game, &[]).final_note, None);
    }

    /// S10an-25: the Numbers tab's reasons are the facts of the user's side, in words, with the
    /// loser's turning point.
    #[test]
    fn s10an_25_the_review_says_why_it_went_wrong_and_where_it_turned() {
        use coach_core::movefacts::{facts_of, reason_counts};
        use coach_core::winchance::GradeThresholds;
        let (game, evals) = swung(GameResult::WhiteWins);
        let review = review_of(&game, &evals);
        let facts = facts_of(&evals, &game, &GradeThresholds::default()).unwrap();
        let want: Vec<(String, String, u32)> = reason_counts(&facts, Color::White, Color::Black)
            .into_iter()
            .map(|(r, n)| (r.name().to_owned(), r.label().to_owned(), n))
            .collect();
        assert!(!want.is_empty(), "Black made weak moves");
        let got: Vec<(String, String, u32)> = review
            .why
            .clone()
            .unwrap()
            .into_iter()
            .map(|r| (r.reason, r.label, r.count))
            .collect();
        assert_eq!(got, want);
        // Black was even until its second move (ply 3)
        let turned = review.turning_point.unwrap();
        assert_eq!(
            (
                turned.ply,
                turned.number,
                turned.color.as_str(),
                turned.san.as_str()
            ),
            (3, 2, "black", "b7b6")
        );
        assert!(turned.was_level, "Black stood level just before it");
        // White made no weak move: the list is there and empty
        let mut as_white = game.clone();
        as_white.my_color = Some(Color::White);
        assert_eq!(review_of(&as_white, &evals).why, Some(Vec::new()));
    }

    /// S10bm-8: a move carries how far the engine's best move stood above the next one, which is
    /// how the Stats tab picks one "best move" among several.
    #[test]
    fn s10bm_8_a_move_carries_the_lead_of_the_best_move_over_the_next() {
        let (game, mut evals) = swung(GameResult::WhiteWins);
        for row in &mut evals {
            row.eval = coach_core::model::Eval::Cp(0);
            row.second = Some(coach_core::model::Eval::Cp(0));
        }
        evals[2].second = Some(coach_core::model::Eval::Cp(-300));
        let moves = review_of(&game, &evals).moves;
        assert_eq!(moves[0].gap, Some(0.0));
        assert!(moves[2].gap.is_some_and(|g| g > 20.0), "{:?}", moves[2].gap);
        let waiting = review_of(&game, &evals[..3]).moves;
        assert_eq!(waiting[2].gap, None, "nothing before the analysis is whole");
    }

    /// S10bl-3: the card may only say "doing well until then" when that was so just before the move.
    #[test]
    fn s10bl_3_a_turning_point_from_a_worse_game_says_it_was_already_worse() {
        let (game, mut evals) = swung(GameResult::WhiteWins);
        for (row, cp) in evals
            .iter_mut()
            .zip([20, 25, -10, -10, 100, 105, 110, 115, 900])
        {
            row.eval = coach_core::model::Eval::Cp(cp);
            row.second = Some(coach_core::model::Eval::Cp(cp - 10));
        }
        let turned = review_of(&game, &evals).turning_point.unwrap();
        assert_eq!((turned.ply, turned.was_level), (7, false));
    }

    /// S10an-26: a draw has no turning point, a study game no reasons (it is nobody's), and a
    /// game not yet analysed neither.
    #[test]
    fn s10an_26_a_draw_has_no_turning_point_and_a_study_game_no_reasons() {
        let (game, evals) = swung(GameResult::Draw);
        let drawn = review_of(&game, &evals);
        assert_eq!(drawn.turning_point, None);
        assert!(drawn.why.is_some());
        let (mut study, evals) = swung(GameResult::WhiteWins);
        study.details.origin = coach_core::details::Origin::Study;
        for color in [None, Some(Color::Black)] {
            study.my_color = color;
            let review = review_of(&study, &evals);
            assert_eq!(review.why, None, "{color:?}");
            assert!(review.turning_point.is_some(), "a fact of the game itself");
        }
        let (game, evals) = swung(GameResult::WhiteWins);
        let waiting = review_of(&game, &evals[..3]);
        assert_eq!((waiting.why, waiting.turning_point), (None, None));
    }

    /// S10g-1: the number on a card is the review's number, because both come from one grading
    /// call. A game with a real swing: Black drops a lot on move 3.
    #[test]
    fn s10g_1_a_card_and_its_review_show_the_same_accuracy_and_mistakes() {
        use coach_core::model::{Eval, Fen, PlyEval};
        use coach_core::winchance::{GradeThresholds, Thresholds};
        let ucis = [
            "a2a3", "a7a6", "b2b3", "b7b6", "c2c3", "c7c6", "d2d3", "d7d6",
        ];
        let mut fen = Fen(START_FEN.into());
        let mut plies = Vec::new();
        for u in ucis {
            let next = fen.after_uci(u).unwrap();
            plies.push(Ply {
                san: u.into(),
                uci: u.into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = next;
        }
        // White-view evals before each ply and after the last: Black's b6 (ply 3) and d6 (ply 7) each lose a lot
        let cps = [20, 25, 20, 20, 330, 335, 340, 345, 740];
        let evals: Vec<PlyEval> = cps
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval {
                second: Some(Eval::Cp(cp - 10)),
                depth: 12,
                ..PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp))
            })
            .collect();
        let mut game = stored(Some(Color::Black), GameResult::WhiteWins);
        game.plies = plies;
        let review = screens::GameReview::build(
            coach_core::model::GameId(5),
            &game,
            &evals,
            &Thresholds::default(),
        );
        let stats =
            coach_core::cards::stats_of(&evals, &game, &GradeThresholds::default()).unwrap();
        let mut data = card_data(Some(Color::Black), 2, Some(stats));
        data.my_color = Some(Color::Black);
        let card = GameCard::from_data(&data, false);
        assert_eq!(
            card.accuracy, review.accuracy.black,
            "accuracy: card equals review"
        );
        assert!(card.accuracy.unwrap() < review.accuracy.white.unwrap());
        let m = card.mistakes.unwrap();
        let on_card = m.inaccuracies + m.mistakes + m.blunders;
        let in_review =
            review.counts.inaccuracies + review.counts.mistakes + review.counts.blunders;
        assert!(on_card >= 1, "the swings are mistakes: {m:?}");
        assert_eq!(
            on_card, in_review,
            "mistake count: card equals review ({m:?} vs {:?})",
            review.counts
        );
    }

    /// S10z-7: every move of an analysed review has a card whose first line names the move's
    /// grade; a review that is not analysed has none; the side the person played is "your".
    #[test]
    fn s10z_7_every_analysed_move_has_a_card_and_an_unanalysed_review_has_none() {
        use coach_core::model::{Eval, Fen, PlyEval};
        use coach_core::winchance::Thresholds;
        let ucis = ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"];
        let mut fen = Fen(START_FEN.into());
        let mut plies = Vec::new();
        for u in ucis {
            let next = fen.after_uci(u).unwrap();
            plies.push(Ply {
                san: u.into(),
                uci: u.into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = next;
        }
        let cps = [20, 25, 20, 25, 20, 30];
        let evals: Vec<PlyEval> = cps
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval {
                depth: 12,
                ..PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp))
            })
            .collect();
        let mut game = stored(Some(Color::White), GameResult::WhiteWins);
        game.plies = plies;
        let review = screens::GameReview::build(
            coach_core::model::GameId(7),
            &game,
            &evals,
            &Thresholds::default(),
        );
        assert!(review.analysed);
        for m in &review.moves {
            let card = m.explanation.as_ref().expect("a card for every move");
            let grade = m.grade.expect("graded");
            let name = format!("{grade:?}");
            assert!(card.verdict.starts_with(&name), "{} / {name}", card.verdict);
            // the first line is words only; the percentages are on the line of the chance (10av)
            assert!(card.situation.ends_with('.'), "{}", card.situation);
            assert!(!card.situation.contains('%'), "{}", card.situation);
            assert!(card.chance.ends_with('%'), "{}", card.chance);
            assert!(card.score.starts_with("score "), "{}", card.score);
        }
        let none = screens::GameReview::build(
            coach_core::model::GameId(7),
            &game,
            &[],
            &Thresholds::default(),
        );
        assert!(!none.analysed);
        assert!(none.moves.iter().all(|m| m.explanation.is_none()));
    }

    /// S10w-6: a study game (no side is yours) is graded and marked for both sides, has an
    /// accuracy for both, and the review says it is a study game.
    #[test]
    fn s10w_6_a_study_review_grades_both_sides_and_marks_none_as_yours() {
        use coach_core::model::{Eval, Fen, PlyEval};
        use coach_core::winchance::Thresholds;
        let ucis = [
            "a2a3", "a7a6", "b2b3", "b7b6", "c2c3", "c7c6", "d2d3", "d7d6",
        ];
        let mut fen = Fen(START_FEN.into());
        let mut plies = Vec::new();
        for u in ucis {
            let next = fen.after_uci(u).unwrap();
            plies.push(Ply {
                san: u.into(),
                uci: u.into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = next;
        }
        // White loses a lot on b3 (the 3rd ply) and Black loses a lot on c6 (the 6th)
        let cps = [20, 25, 20, -320, -315, -310, 290, 295, 300];
        let evals: Vec<PlyEval> = cps
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval {
                second: Some(Eval::Cp(cp - 10)),
                depth: 12,
                // the engine's best move where each side goes wrong
                best_uci: match i {
                    2 => Some("c2c4".to_owned()),
                    5 => Some("g8f6".to_owned()),
                    _ => None,
                },
                pv: match i {
                    2 => vec!["c2c4".to_owned()],
                    5 => vec!["g8f6".to_owned()],
                    _ => Vec::new(),
                },
                ..PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp))
            })
            .collect();
        let mut game = stored(None, GameResult::WhiteWins);
        game.source = SourceName::File;
        game.details.origin = coach_core::details::Origin::Study;
        game.plies = plies;
        let review = screens::GameReview::build(
            coach_core::model::GameId(5),
            &game,
            &evals,
            &Thresholds::default(),
        );
        assert!(review.game.study && review.game.my_color.is_none());
        assert!(review.moves.iter().all(|m| !m.mine), "no move is yours");
        let graded = |color: &str| {
            review
                .moves
                .iter()
                .filter(|m| m.color == color && m.grade.is_some())
                .count()
        };
        assert_eq!(
            (graded("white"), graded("black")),
            (4, 4),
            "both sides graded"
        );
        assert!(review.accuracy.white.is_some() && review.accuracy.black.is_some());
        assert!(
            review
                .moves
                .iter()
                .any(|m| m.color == "black" && m.better.is_some())
                && review
                    .moves
                    .iter()
                    .any(|m| m.color == "white" && m.better.is_some()),
            "both sides get a better move on their mistakes"
        );
    }

    #[test]
    fn s10g_10_only_game_pages_on_the_two_sites_may_be_opened() {
        for ok in [
            "https://lichess.org/AbCd1234",
            "https://www.chess.com/game/live/1234567",
            "https://www.chess.com/game/daily/77",
        ] {
            assert!(is_game_link(ok), "{ok}");
        }
        for bad in [
            "",
            "http://lichess.org/AbCd1234",
            "https://lichess.org/",
            "https://lichess.org/AbCd1234/black",
            "https://lichess.org/AbCd1234?x=1",
            "https://lichess.org.evil.com/AbCd1234",
            "https://lichess.org@evil.com/AbCd1234",
            "https://evil.com/https://lichess.org/AbCd1234",
            "https://www.chess.com/game/live/",
            "https://www.chess.com/game/other/12",
            "https://www.chess.com/member/someone",
            "https://chess.com/game/live/12",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://lichess.org/a b",
        ] {
            assert!(!is_game_link(bad), "{bad}");
        }
    }

    #[test]
    fn s10bi_12_only_the_sites_the_app_links_to_may_be_opened() {
        // every `https` link the screens ship with must pass, or it would be refused when clicked
        let shipped = [
            include_str!("../../../ui/src/screens/About.tsx"),
            include_str!("../../../ui/src/screens/AboutMe.tsx"),
            include_str!("../../../docs/numbers-in-short.md"),
        ];
        let mut found = 0;
        for text in shipped {
            for (at, _) in text.match_indices("https://") {
                let url: String = text[at..]
                    .chars()
                    .take_while(|c| !matches!(c, '"' | '\'' | ')' | '<' | ' ' | '\n' | '`'))
                    .collect();
                assert!(is_site_link(url.trim_end_matches('.')), "{url}");
                found += 1;
            }
        }
        assert!(found >= 5, "About has its links");
        // the maker's own addresses pass exactly as they are, and nothing that only begins like them
        for own in MAKER_LINKS {
            assert!(shipped[1].contains(own), "{own} is on the card");
            assert!(is_site_link(own), "{own}");
            for more in ["x", "/x", "?x=1", ",ann@evil.example"] {
                assert!(!is_site_link(&format!("{own}{more}")), "{own}{more}");
            }
        }
        // the page behind the idea of every opening (Step 10br)
        for opening in coach_core::opening_pages::every_opening() {
            if let Some(idea) = coach_core::opening_ideas::idea(opening.family) {
                assert!(is_site_link(&idea.url()), "{}", idea.url());
                found += 1;
            }
        }
        assert!(found > 100, "{found}");
        for bad in [
            "",
            "http://github.com/rudra-vis",
            "https://github.com.evil.example/x",
            "https://rudranilbhowmik.dev.evil.example/",
            "https://rudranilbhowmik.dev@evil.example/",
            "http://rudranilbhowmik.dev/",
            "https://x.com/",
            "https://www.linkedin.com/in/somebody-else/",
            "mailto:ann@evil.example",
            "https://github.com@evil.example/x",
            "https://evil.example/https://github.com/x",
            "https://github.com/a b",
            "https://github.com/x?next=https://evil.example",
            "https://en.wikibooks.org.evil.example/wiki/Chess",
            "https://en.wikibooks.org/w/index.php",
            "https://commons.wikimedia.org/wiki/Special:UserLogin",
            "https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces/../x?y",
            "file:///etc/passwd",
            "javascript:alert(1)",
        ] {
            assert!(!is_site_link(bad), "{bad}");
        }
    }

    #[test]
    fn s10g_6_the_clock_reads_like_people_say_it() {
        let c = |tc| clock_words(tc);
        assert_eq!(
            c(TimeControl::Clock {
                base_secs: 600,
                increment_secs: 0
            })
            .as_deref(),
            Some("10+0")
        );
        assert_eq!(
            c(TimeControl::Clock {
                base_secs: 30,
                increment_secs: 1
            })
            .as_deref(),
            Some("0:30+1")
        );
        assert_eq!(
            c(TimeControl::Clock {
                base_secs: 90,
                increment_secs: 0
            })
            .as_deref(),
            Some("1:30+0")
        );
        assert_eq!(
            c(TimeControl::Correspondence {
                secs_per_move: 86_400
            })
            .as_deref(),
            Some("1 day per move")
        );
        assert_eq!(
            c(TimeControl::Correspondence {
                secs_per_move: 259_200
            })
            .as_deref(),
            Some("3 days per move")
        );
        assert_eq!(
            c(TimeControl::Correspondence {
                secs_per_move: 43_200
            })
            .as_deref(),
            Some("12 hours per move")
        );
        assert_eq!(
            c(TimeControl::Correspondence {
                secs_per_move: 3_600
            })
            .as_deref(),
            Some("1 hour per move")
        );
        assert_eq!(
            c(TimeControl::Correspondence {
                secs_per_move: 5_400
            })
            .as_deref(),
            Some("5400s per move")
        );
        assert_eq!(c(TimeControl::Unknown), None);
    }

    #[test]
    fn s7_4_a_stored_game_becomes_a_list_line() {
        let g = GameSummary::from_stored(7, &stored(Some(Color::Black), GameResult::BlackWins));
        assert_eq!(g.id, 7);
        assert_eq!(g.site, Site::ChessCom);
        assert_eq!(g.played_at, 1_700_000_123);
        assert_eq!((g.white.as_str(), g.black.as_str()), ("ann", "bob"));
        assert_eq!(g.my_color.as_deref(), Some("black"));
        assert_eq!(g.result, "0-1");
        assert_eq!(g.my_rating, Some(1500));
        assert_eq!(g.opening_eco.as_deref(), Some("C50"));
        assert_eq!(g.plies, 3);
    }

    #[test]
    fn s10i_12_a_list_line_carries_the_family_and_speed_for_find_similar() {
        let mut game = stored(Some(Color::White), GameResult::WhiteWins);
        game.details.speed = coach_core::details::Speed::Rapid;
        game.details.opening_family = Some("Sicilian Defense".into());
        let g = GameSummary::from_stored(1, &game);
        assert_eq!(g.speed, "rapid");
        assert_eq!(g.opening_family.as_deref(), Some("Sicilian Defense"));
        let plain = GameSummary::from_stored(1, &stored(None, GameResult::Draw));
        assert_eq!(
            (plain.speed.as_str(), plain.opening_family),
            ("unknown", None)
        );
    }

    #[test]
    fn s7_4_every_colour_and_result_has_its_text() {
        let white = GameSummary::from_stored(1, &stored(Some(Color::White), GameResult::WhiteWins));
        assert_eq!(
            (white.my_color.as_deref(), white.result.as_str()),
            (Some("white"), "1-0")
        );
        let draw = GameSummary::from_stored(1, &stored(None, GameResult::Draw));
        assert_eq!((draw.my_color, draw.result.as_str()), (None, "1/2-1/2"));
        let open = GameSummary::from_stored(1, &stored(None, GameResult::Unfinished));
        assert_eq!(open.result, "*");
        assert_eq!(Site::from(SourceName::Lichess), Site::Lichess);
    }

    #[test]
    fn s7_4_json_shapes_are_what_the_ui_expects() {
        assert_eq!(
            serde_json::to_string(&Site::ChessCom).unwrap(),
            "\"chesscom\""
        );
        let started = ImportProgress::Saving {
            site: Site::Lichess,
            done: 2,
            total: 5,
        };
        assert_eq!(
            serde_json::to_string(&started).unwrap(),
            r#"{"kind":"saving","site":"lichess","done":2,"total":5}"#
        );
        let failed = ImportProgress::Failed {
            error: ApiError::new("no_contact_email", "set one"),
        };
        assert_eq!(
            serde_json::to_string(&failed).unwrap(),
            r#"{"kind":"failed","error":{"code":"no_contact_email","message":"set one"}}"#
        );
        let back: ImportProgress =
            serde_json::from_str(&serde_json::to_string(&failed).unwrap()).unwrap();
        assert_eq!(back, failed);
        let empty = Settings::default();
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            r#"{"lichess_username":"","chesscom_username":"","contact_email":"","engine_depth":16,"move_map_depth":12,"show_legal_moves":true,"last_assist":"full","last_custom":[],"last_clock":"1800+0","human_engine":"one-pick-habits","theme":"system","analyse_newest":100,"analyse_extra":0,"progress_window":25,"progress_speed":""}"#
        );
    }

    #[test]
    fn s7_4_api_errors_print_their_code_and_message() {
        let e = ApiError::new("invalid_settings", "Lichess names have 2 to 30 letters");
        assert_eq!(
            e.to_string(),
            "invalid_settings: Lichess names have 2 to 30 letters"
        );
        let boxed: Box<dyn std::error::Error> = Box::new(e);
        assert!(boxed.to_string().starts_with("invalid_settings"));
    }

    #[test]
    fn s7_23_the_generated_typescript_declares_every_type() {
        let ts = typescript();
        for name in [
            "Site",
            "Settings",
            "GameSummary",
            "GamePage",
            "GameList",
            "SiteSummary",
            "SiteFailure",
            "ImportSummary",
            "ApiError",
            "ImportProgress",
        ] {
            assert!(ts.contains(&format!("export type {name} =")), "{name}");
        }
        assert!(
            ts.contains("played_at: number"),
            "i64 fields are plain numbers, not bigint"
        );
        assert!(!ts.contains("bigint"));
    }
}
