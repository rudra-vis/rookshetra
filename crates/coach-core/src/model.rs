//! Plain data types shared by every crate.

use crate::details::GameDetails;
use serde::{Deserialize, Serialize};
pub use time::Date; // re-exported so the API crate can name a date without its own `time` dependency
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UserId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameId(pub i64);

/// A position as a FEN string. Syntax is only checked shallowly here;
/// rules-level validation arrives with shakmaty in Step 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fen(pub String);

impl Fen {
    /// A FEN has six space-separated fields and a board of eight ranks.
    pub fn looks_valid(&self) -> bool {
        let fields: Vec<&str> = self.0.split_whitespace().collect();
        fields.len() == 6 && fields[0].split('/').count() == 8
    }
}

impl Fen {
    /// True when shakmaty accepts the text as a legal standard-chess position (kings present,
    /// side not to move not in check, ...). A position that fails this must never reach an engine.
    pub fn is_legal_position(&self) -> bool {
        self.0
            .parse::<shakmaty::fen::Fen>()
            .ok()
            .and_then(|f| {
                f.into_position::<shakmaty::Chess>(shakmaty::CastlingMode::Standard)
                    .ok()
            })
            .is_some()
    }
}

impl Fen {
    /// The position without its move counters: the first four FEN fields (board, side to move,
    /// castling, en passant). Two FENs of the same position with different clocks share a key.
    pub fn position_key(&self) -> String {
        self.0
            .split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// How the position ends by itself, if it does: a checkmate (the side that cannot move has
    /// lost), a stalemate or a position nobody can win from. `None` while the game goes on. The
    /// 50-move rule and repetition need the game's history, not one position (Step 10k).
    pub fn finished(&self) -> Option<Finish> {
        use shakmaty::Position;
        let position = self.position()?;
        match position.outcome() {
            shakmaty::Outcome::Known(shakmaty::KnownOutcome::Decisive { winner }) => {
                Some(Finish::Win(match winner {
                    shakmaty::Color::White => Color::White,
                    shakmaty::Color::Black => Color::Black,
                }))
            }
            shakmaty::Outcome::Known(shakmaty::KnownOutcome::Draw) => Some(Finish::Draw),
            _ => None,
        }
    }

    /// True when `color` could still checkmate by some series of legal moves (shakmaty's
    /// material rule: a lone king, or a king with one minor piece, cannot).
    pub fn can_still_mate(&self, color: Color) -> bool {
        let side = match color {
            Color::White => shakmaty::Color::White,
            Color::Black => shakmaty::Color::Black,
        };
        self.position()
            .is_some_and(|p| !shakmaty::Position::has_insufficient_material(&p, side))
    }

    /// True when the side to move is in check.
    pub fn in_check(&self) -> bool {
        self.position()
            .is_some_and(|p| shakmaty::Position::is_check(&p))
    }

    /// True when White moves next (the FEN's second field is not `b`).
    pub fn white_to_move(&self) -> bool {
        self.0.split_whitespace().nth(1) != Some("b")
    }

    /// The position after playing the UCI move `uci` here; `None` when either is not legal.
    pub fn after_uci(&self, uci: &str) -> Option<Fen> {
        let pos = self.position()?;
        let mv = uci
            .parse::<shakmaty::uci::UciMove>()
            .ok()?
            .to_move(&pos)
            .ok()?;
        let next = shakmaty::Position::play(pos, mv).ok()?;
        Some(Fen(shakmaty::fen::Fen::from_position(
            &next,
            shakmaty::EnPassantMode::Legal,
        )
        .to_string()))
    }

    /// The UCI form of the move written `san` here (`Nf3`, `exd5+`); `None` when it is not legal.
    pub fn uci_of_san(&self, san: &str) -> Option<String> {
        let pos = self.position()?;
        let mv = san.parse::<shakmaty::san::San>().ok()?.to_move(&pos).ok()?;
        Some(shakmaty::uci::UciMove::from_standard(mv).to_string())
    }

    /// The UCI move `uci` written in standard algebraic notation (`Nf3`, `exd5+`); `None`
    /// when the position or the move is not legal.
    pub fn san_of(&self, uci: &str) -> Option<String> {
        let pos = self.position()?;
        let mv = uci
            .parse::<shakmaty::uci::UciMove>()
            .ok()?
            .to_move(&pos)
            .ok()?;
        Some(shakmaty::san::SanPlus::from_move(pos, mv).to_string())
    }

    /// Every legal move here in UCI notation (`e2e4`, `e7e8q`), sorted; empty when the FEN is not
    /// a legal position or the game is over.
    pub fn legal_ucis(&self) -> Vec<String> {
        let Some(pos) = self.position() else {
            return Vec::new();
        };
        let mut moves: Vec<String> = shakmaty::Position::legal_moves(&pos)
            .iter()
            .map(|m| {
                shakmaty::uci::UciMove::from_move(*m, shakmaty::CastlingMode::Standard).to_string()
            })
            .collect();
        moves.sort_unstable();
        moves
    }

    /// The position without move counters (board, side to move, castling, en passant), the key
    /// that makes transpositions equal. `None` when the FEN is not a legal position.
    pub fn epd(&self) -> Option<String> {
        let pos = self.position()?;
        Some(shakmaty::fen::Epd::from_position(&pos, shakmaty::EnPassantMode::Legal).to_string())
    }

    pub(crate) fn position(&self) -> Option<shakmaty::Chess> {
        self.0
            .parse::<shakmaty::fen::Fen>()
            .ok()?
            .into_position(shakmaty::CastlingMode::Standard)
            .ok()
    }
}

/// A tablebase's exact result for the side to move. A cursed win and a blessed loss are draws
/// under the 50-move rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TbResult {
    Win,
    CursedWin,
    Draw,
    BlessedLoss,
    Loss,
}

impl TbResult {
    /// The word the Lichess tablebase API uses.
    pub fn from_category(word: &str) -> Option<TbResult> {
        match word {
            "win" => Some(TbResult::Win),
            "cursed-win" => Some(TbResult::CursedWin),
            "draw" => Some(TbResult::Draw),
            "blessed-loss" => Some(TbResult::BlessedLoss),
            "loss" => Some(TbResult::Loss),
            _ => None,
        }
    }
}

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Engine score from the side to move. Stored from White's view in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Eval {
    Cp(i32),
    Mate(i8),
}

// Ord is a trait you can implement by hand: a hand-written Ord, because the derived one would sort Mate(1) below Mate(5)
impl Eval {
    /// `Mate(n)` with n > 0 means the side to move delivers mate in n; n <= 0 means it is
    /// mated (`Mate(0)`: already checkmated). Sort key: losing mates < centipawns < winning mates. Among winning mates
    /// the shorter wins; among losing mates the longer resists better.
    fn rank(self) -> (u8, i32) {
        match self {
            Eval::Mate(n) if n > 0 => (2, -i32::from(n)),
            Eval::Cp(cp) => (1, cp),
            Eval::Mate(n) => (0, -i32::from(n)),
        }
    }
}

impl Eval {
    /// The same position seen from the other side. A mate in n for one side is a mate in -n for
    /// the other; `Mate(0)` (checkmated) becomes `Mate(1)`, a win by mate.
    pub fn flip(self) -> Eval {
        match self {
            Eval::Cp(cp) => Eval::Cp(cp.saturating_neg()),
            Eval::Mate(0) => Eval::Mate(1),
            Eval::Mate(n) => Eval::Mate(n.saturating_neg()),
        }
    }

    /// An engine score is from the side to move; this gives White's view.
    pub fn to_white_view(self, white_to_move: bool) -> Eval {
        if white_to_move { self } else { self.flip() }
    }
}

impl PartialOrd for Eval {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Eval {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

/// How a position ends by itself (`Fen::finished`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Win(Color),
    /// Stalemate, or too little material for either side to win.
    Draw,
}

/// How hard the engine plays (Step 10ac). `Full` is the engine at its best; `Elo` is Stockfish's own
/// strength limit (UCI_LimitStrength with UCI_Elo), which cannot go below `MIN_ELO`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strength {
    #[default]
    Full,
    Elo(u16),
}

impl Strength {
    /// The weakest setting Stockfish has (its `UCI_Elo` range starts here).
    pub const MIN_ELO: u16 = 1320;
    /// The strongest `UCI_Elo` setting.
    pub const MAX_ELO: u16 = 3190;

    /// An Elo limit, kept inside what Stockfish accepts.
    pub fn elo(rating: u16) -> Self {
        Self::Elo(rating.clamp(Self::MIN_ELO, Self::MAX_ELO))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub depth: u8,
    pub multipv: u8,
    /// Every caller that wants the engine's best keeps `Strength::Full`.
    pub strength: Strength,
    /// Stop after this many nodes (`go depth D nodes N`). With a cap the engine answers with the
    /// highest depth that has a line for every one of the `multipv` lines, so a capped search
    /// asks for no more lines than there are legal moves (Step 10aj). `None`: depth alone.
    pub nodes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineLine {
    pub eval: Eval,
    /// Moves in UCI notation, best first.
    pub pv: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub lines: Vec<EngineLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceName {
    Lichess,
    ChessCom,
    /// A PGN file the user opened (Step 10w).
    File,
    /// A game played against the engine in the app (Step 10k).
    Engine,
}

/// A game as a site returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawGame {
    pub source_id: String,
    pub pgn: String,
    pub played_at: OffsetDateTime,
}

/// The one user of a desktop or command-line database.
pub const LOCAL_USER: &str = "local";

/// A game as the store keeps it: the columns of the `games` table plus its plies.
/// `(user, source, source_id)` identifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredGame {
    pub user: UserId,
    pub source: SourceName,
    pub source_id: String,
    pub pgn: String,
    pub played_at: OffsetDateTime,
    pub white: String,
    pub black: String,
    /// The side the user played, when the user's site name matches White or Black.
    pub my_color: Option<Color>,
    pub result: GameResult,
    pub time_control: TimeControl,
    /// The user's rating in this game, when known.
    pub my_rating: Option<u16>,
    pub opening_eco: Option<String>,
    /// Ratings, how it ended, speed, opening family and whose game it is (Step 10e).
    pub details: GameDetails,
    pub plies: Vec<Ply>,
}

/// What `Store::save_game` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedGame {
    pub id: GameId,
    /// False when the game was already stored and nothing changed.
    pub is_new: bool,
}

/// Where an incremental import left off for one user and site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncState {
    pub source: SourceName,
    pub username: String,
    /// The newest `played_at` imported so far; the next import asks for games after it.
    pub last_played_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub offset: u32,
    pub limit: u32,
}

/// What the engine said about one position of a game. A game with n plies has n + 1 positions:
/// `ply` p is the position before ply p, so `ply == n` is the final position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlyEval {
    pub ply: u32,
    /// From White's view, whoever is to move (`Eval::to_white_view`).
    pub eval: Eval,
    /// The engine's best move here, in UCI notation; `None` when the game is over.
    pub best_uci: Option<String>,
    /// The engine's line from here, best first.
    pub pv: Vec<String>,
    /// The runner-up move (MultiPV 2); not filled before Step 6.
    pub second_best_uci: Option<String>,
    /// The runner-up's score from White's view (Analysis v2, Step 10b); `None` on a row from
    /// before v2 or where the position has no second move.
    pub second: Option<Eval>,
    /// Grade of the move played from this position, for either side (Step 10a grades, saved by
    /// Analysis v2).
    pub grade: Option<crate::grades::Grade>,
    /// Search depth the engine was asked for.
    pub depth: u8,
    /// Label of the move played from this position, only when it is one of the user's moves.
    pub label: Option<MoveLabel>,
    /// The search was told the moves before this position, so a repetition counted (Step 10am).
    /// False on a row searched from the position alone.
    pub with_history: bool,
}

impl PlyEval {
    /// A row with an eval and nothing else yet.
    pub fn bare(ply: u32, eval: Eval) -> Self {
        Self {
            ply,
            eval,
            best_uci: None,
            pv: Vec::new(),
            second_best_uci: None,
            second: None,
            grade: None,
            depth: 0,
            label: None,
            with_history: false,
        }
    }
}

/// What one search of a position said about one candidate move (Step 10d, the move map): the
/// move, the engine's score for the position after it, and the engine's line starting with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapLine {
    /// The candidate move, in UCI notation (the first move of `pv`).
    pub uci: String,
    /// From White's view, whoever is to move (`Eval::to_white_view`).
    pub eval: Eval,
    /// The engine's line, starting with `uci`.
    pub pv: Vec<String>,
}

/// The newest analysis version (Step 10b): two engine lines per position, plus grades.
pub const ANALYSIS_VERSION: u8 = 2;

/// A game waiting in the analysis queue: its version is below `ANALYSIS_VERSION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueuedGame {
    pub id: GameId,
    /// 0 = never analysed, 1 = analysed before Step 10b.
    pub version: u8,
    /// Moves in the game; the game has `plies + 1` positions to search.
    pub plies: u32,
}

/// How many of a user's games are at each analysis version.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnalysisCounts {
    pub never: u32,
    pub v1: u32,
    pub v2: u32,
}

impl AnalysisCounts {
    pub fn total(&self) -> u32 {
        self.never + self.v1 + self.v2
    }
}

/// A position the user should revisit on `due`, with its SM-2 state (see `review`).
// f64 has no `Eq` (NaN is not equal to itself), so this type derives only `PartialEq`
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReviewItem {
    pub game: GameId,
    pub ply: u32,
    pub due: Date,
    /// Days between the last two reviews; 0 before the first successful one.
    pub interval_days: u32,
    /// SM-2 ease factor, never below 1.3.
    pub ease: f64,
    /// Successful reviews in a row.
    pub reps: u32,
    /// Wrong answers since the last scheduled review.
    pub misses: u32,
}

/// The SM-2 starting ease factor.
pub const START_EASE: f64 = 2.5;

impl ReviewItem {
    /// A position never reviewed yet, due on `due`.
    pub fn new(game: GameId, ply: u32, due: Date) -> Self {
        Self {
            game,
            ply,
            due,
            interval_days: 0,
            ease: START_EASE,
            reps: 0,
            misses: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PuzzleId(pub i64);

/// A puzzle before the store has given it an id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPuzzle {
    pub kind: PuzzleKind,
    pub game: GameId,
    /// The position is the one before this ply of the game.
    pub ply: u32,
    pub fen: Fen,
    /// The one right move, in UCI notation.
    pub best_uci: String,
    /// The engine's line from the position, best move first.
    pub line: Vec<String>,
    /// The best move's score from the side to move.
    pub best_eval: Eval,
}

/// Where a puzzle comes from (Step 10n).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuzzleKind {
    /// A mistake or blunder of his with one clear better move.
    Mistake,
    /// A Miss of his: a win he did not take. Any move that keeps the win counts.
    MissedWin,
    /// A variant that punishes an opponent's mistake (Step 10ap; unused until then).
    Punish,
}

impl PuzzleKind {
    /// The text kept in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            PuzzleKind::Mistake => "mistake",
            PuzzleKind::MissedWin => "missed_win",
            PuzzleKind::Punish => "punish",
        }
    }

    /// The kind saved under `text`; `None` for text no step writes.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "mistake" => Some(PuzzleKind::Mistake),
            "missed_win" => Some(PuzzleKind::MissedWin),
            "punish" => Some(PuzzleKind::Punish),
            _ => None,
        }
    }
}

/// The picture a puzzle is shown in (Step 10ap): as it was played, with the colours swapped
/// (the board turned over and the sides exchanged) or mirrored (files a to h swapped).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    AsPlayed,
    ColourSwap,
    Mirror,
}

impl Look {
    /// The text kept in the database and sent to the screens.
    pub fn as_str(self) -> &'static str {
        match self {
            Look::AsPlayed => "as_played",
            Look::ColourSwap => "colour_swap",
            Look::Mirror => "mirror",
        }
    }

    /// The look saved under `text`; `None` for text no step writes.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "as_played" => Some(Look::AsPlayed),
            "colour_swap" => Some(Look::ColourSwap),
            "mirror" => Some(Look::Mirror),
            _ => None,
        }
    }
}

/// A variant of a puzzle that the engine has been asked about once (Step 10ap). A look that the
/// engine did not confirm is kept with `kept = false`, so it is not searched again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PuzzleLook {
    pub puzzle: PuzzleId,
    /// Never `AsPlayed`: that one is the puzzle itself.
    pub look: Look,
    pub kept: bool,
    pub fen: Fen,
    pub best_uci: String,
    pub line: Vec<String>,
    /// The puzzle's own best score: both pictures are the same position.
    pub best_eval: Eval,
}

/// One try at a puzzle (Step 10bf). Every try is kept and shown; the schedule, the streak and the
/// first-try share never read them, so trying a puzzle again changes none of those.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PuzzleTry {
    pub game: GameId,
    pub ply: u32,
    pub day: Date,
    /// When the try ended; `None` for tries copied from before times were kept.
    pub at: Option<OffsetDateTime>,
    pub solved: bool,
    /// Wrong moves in the try; `None` when an old row did not say.
    pub misses: Option<u32>,
    /// The puzzle was not due, so the try moved no date.
    pub practice: bool,
}

/// A mistake turned into a question: find the best move in `fen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Puzzle {
    pub id: PuzzleId,
    pub kind: PuzzleKind,
    pub game: GameId,
    pub ply: u32,
    pub fen: Fen,
    pub best_uci: String,
    pub line: Vec<String>,
    pub best_eval: Eval,
}

impl NewPuzzle {
    /// The same puzzle with the id the store gave it.
    pub fn with_id(self, id: PuzzleId) -> Puzzle {
        Puzzle {
            id,
            kind: self.kind,
            game: self.game,
            ply: self.ply,
            fen: self.fen,
            best_uci: self.best_uci,
            line: self.line,
            best_eval: self.best_eval,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmRequest {
    pub system: String,
    pub prompt: String,
    pub max_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmResponse {
    pub text: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub fn other(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

/// How a game ended, as the PGN says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameResult {
    WhiteWins,
    BlackWins,
    Draw,
    Unfinished,
}

impl GameResult {
    /// Reads the PGN result token (`1-0`, `0-1`, `1/2-1/2`, anything else is unfinished).
    pub fn from_pgn(token: &str) -> GameResult {
        match token.trim() {
            "1-0" => GameResult::WhiteWins,
            "0-1" => GameResult::BlackWins,
            "1/2-1/2" => GameResult::Draw,
            _ => GameResult::Unfinished,
        }
    }

    pub fn as_pgn(self) -> &'static str {
        match self {
            GameResult::WhiteWins => "1-0",
            GameResult::BlackWins => "0-1",
            GameResult::Draw => "1/2-1/2",
            GameResult::Unfinished => "*",
        }
    }
}

/// The clock setting of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeControl {
    /// `base+increment`, both in seconds. Chess.com writes `600`, Lichess `180+2`.
    Clock { base_secs: u32, increment_secs: u32 },
    /// `1/86400`: one move per this many seconds.
    Correspondence { secs_per_move: u32 },
    /// Missing, `-` or something we do not know.
    Unknown,
}

impl TimeControl {
    /// The PGN `TimeControl` text: `600+2`, `1/86400` or `-`. `from_pgn` reads it back.
    pub fn as_pgn(self) -> String {
        match self {
            TimeControl::Clock {
                base_secs,
                increment_secs,
            } => format!("{base_secs}+{increment_secs}"),
            TimeControl::Correspondence { secs_per_move } => format!("1/{secs_per_move}"),
            TimeControl::Unknown => "-".to_owned(),
        }
    }

    pub fn from_pgn(value: &str) -> TimeControl {
        let value = value.trim();
        if let Some(rest) = value.strip_prefix("1/") {
            return rest
                .parse()
                .map(|secs_per_move| TimeControl::Correspondence { secs_per_move })
                .unwrap_or(TimeControl::Unknown);
        }
        let (base, inc) = value.split_once('+').unwrap_or((value, "0"));
        match (base.parse(), inc.parse()) {
            (Ok(base_secs), Ok(increment_secs)) => TimeControl::Clock {
                base_secs,
                increment_secs,
            },
            _ => TimeControl::Unknown,
        }
    }
}

/// Which site a game came from and its id there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub source: SourceName,
    pub id: String,
}

/// One half-move. `fen_before` is the position the move was played from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ply {
    pub san: String,
    pub uci: String,
    pub fen_before: Fen,
    /// Time left on the mover's clock after the move, in milliseconds, when the PGN has `%clk`.
    pub clock_ms: Option<u32>,
}

/// A parsed game: players, result and every ply with its position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub source: Option<SourceRef>,
    pub white: String,
    pub black: String,
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    pub result: GameResult,
    pub time_control: TimeControl,
    pub played_at: Option<OffsetDateTime>,
    pub plies: Vec<Ply>,
    /// The position after the last move.
    pub final_fen: Fen,
}

impl Game {
    /// The side that played ply `index` (0-based), given the starting colour from its FEN.
    pub fn mover_of(&self, index: usize) -> Option<Color> {
        let ply = self.plies.get(index)?;
        match ply.fen_before.0.split_whitespace().nth(1) {
            Some("w") => Some(Color::White),
            Some("b") => Some(Color::Black),
            _ => None,
        }
    }
}

/// Quality label for a move, from how much win chance it gave up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveLabel {
    Inaccuracy,
    Mistake,
    Blunder,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s4_12_legal_position_check() {
        assert!(Fen(START_FEN.into()).is_legal_position());
        assert!(Fen("4k3/8/8/8/8/8/4R3/4K3 b - - 0 1".into()).is_legal_position());
        for bad in [
            "",
            "garbage",
            "8/8/8/8/8/8/8/8 w - - 0 1",
            "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBKR w KQkq - 0 1",
        ] {
            assert!(!Fen(bad.into()).is_legal_position(), "{bad:?}");
        }
    }

    #[test]
    fn s6_5_legal_moves_are_listed_in_uci_and_sorted() {
        let start = Fen(START_FEN.into()).legal_ucis();
        assert_eq!(start.len(), 20);
        assert_eq!((start[0].as_str(), start[19].as_str()), ("a2a3", "h2h4"));
        assert!(start.contains(&"g1f3".to_owned()));
        // castling is written king-two-squares, a promotion has its piece letter
        let castle = Fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1".into()).legal_ucis();
        assert!(castle.contains(&"e1g1".to_owned()) && castle.contains(&"e1c1".to_owned()));
        let promo = Fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1".into()).legal_ucis();
        for p in ["a7a8q", "a7a8r", "a7a8b", "a7a8n"] {
            assert!(promo.contains(&p.to_owned()), "{p}");
        }
        // checkmate has no moves, and a broken FEN gives none
        assert!(
            Fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1".into())
                .legal_ucis()
                .is_empty()
        );
        assert!(Fen("garbage".into()).legal_ucis().is_empty());
    }

    #[test]
    fn s6_6_epd_drops_the_move_counters_and_keeps_the_rest() {
        let a = Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into());
        let b = Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 7 40".into());
        assert_eq!(
            a.epd().unwrap(),
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq -"
        );
        assert_eq!(a.epd(), b.epd());
        let other_side = Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1".into());
        assert_ne!(a.epd(), other_side.epd());
        assert_eq!(Fen("garbage".into()).epd(), None);
        // an en passant square only counts when the capture is legal
        let capture = Fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2".into());
        assert!(capture.epd().unwrap().ends_with("w - d6"));
        let none = Fen("4k3/8/8/4p3/8/8/8/4K3 w - e6 0 2".into());
        assert!(none.epd().unwrap().ends_with("w - -"));
    }

    #[test]
    fn fen_start_position_is_valid() {
        assert!(Fen(START_FEN.into()).looks_valid());
    }

    #[test]
    fn fen_rejects_wrong_field_count_and_rank_count() {
        assert!(!Fen(String::new()).looks_valid());
        assert!(!Fen("8/8/8/8/8/8/8/8 w".into()).looks_valid());
        assert!(!Fen("8/8/8/8/8/8/8 w - - 0 1".into()).looks_valid());
        assert!(!Fen("8/8/8/8/8/8/8/8/8 w - - 0 1".into()).looks_valid());
        assert!(Fen("8/8/8/8/8/8/8/8 w - - 0 1".into()).looks_valid());
    }

    #[test]
    fn s1_12_eval_ordering_table() {
        // worst to best, from the side to move's view
        let ascending = [
            Eval::Mate(0),
            Eval::Mate(-1),
            Eval::Mate(-5),
            Eval::Cp(-100_000),
            Eval::Cp(-1),
            Eval::Cp(0),
            Eval::Cp(1),
            Eval::Cp(100_000),
            Eval::Mate(9),
            Eval::Mate(2),
            Eval::Mate(1),
        ];
        for (i, a) in ascending.iter().enumerate() {
            for (j, b) in ascending.iter().enumerate() {
                assert_eq!(a.cmp(b), i.cmp(&j), "{a:?} vs {b:?}");
            }
        }
        assert_eq!(Eval::Cp(30).max(Eval::Mate(1)), Eval::Mate(1));
        // the comparison operators go through partial_cmp
        assert!(Eval::Mate(-3) < Eval::Cp(-900));
        assert!(Eval::Cp(5) > Eval::Cp(4));
        assert_eq!(
            Eval::Cp(1).partial_cmp(&Eval::Cp(2)),
            Some(std::cmp::Ordering::Less)
        );
    }

    #[test]
    fn time_control_parses_both_sites_formats() {
        assert_eq!(
            TimeControl::from_pgn("600"),
            TimeControl::Clock {
                base_secs: 600,
                increment_secs: 0
            }
        );
        assert_eq!(
            TimeControl::from_pgn("180+2"),
            TimeControl::Clock {
                base_secs: 180,
                increment_secs: 2
            }
        );
        assert_eq!(
            TimeControl::from_pgn("1/86400"),
            TimeControl::Correspondence {
                secs_per_move: 86_400
            }
        );
        assert_eq!(TimeControl::from_pgn("-"), TimeControl::Unknown);
        assert_eq!(TimeControl::from_pgn("1/x"), TimeControl::Unknown);
        assert_eq!(TimeControl::from_pgn("5+x"), TimeControl::Unknown);
    }

    #[test]
    fn game_result_round_trips_and_unknown_is_unfinished() {
        for r in [
            GameResult::WhiteWins,
            GameResult::BlackWins,
            GameResult::Draw,
            GameResult::Unfinished,
        ] {
            assert_eq!(GameResult::from_pgn(r.as_pgn()), r);
        }
        assert_eq!(GameResult::from_pgn(" 1-0 "), GameResult::WhiteWins);
        assert_eq!(GameResult::from_pgn("what"), GameResult::Unfinished);
    }

    #[test]
    fn color_other_flips() {
        assert_eq!(Color::White.other(), Color::Black);
        assert_eq!(Color::Black.other(), Color::White);
    }

    #[test]
    fn mover_of_reads_the_side_from_the_fen_and_rejects_bad_indexes() {
        let ply = |fen: &str| Ply {
            san: "e4".into(),
            uci: "e2e4".into(),
            fen_before: Fen(fen.into()),
            clock_ms: None,
        };
        let game = Game {
            source: None,
            white: "w".into(),
            black: "b".into(),
            white_elo: None,
            black_elo: None,
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            played_at: None,
            plies: vec![
                ply(START_FEN),
                ply("8/8/8/8/8/8/8/8 b - - 0 1"),
                ply("garbage"),
            ],
            final_fen: Fen(START_FEN.into()),
        };
        assert_eq!(game.mover_of(0), Some(Color::White));
        assert_eq!(game.mover_of(1), Some(Color::Black));
        assert_eq!(game.mover_of(2), None);
        assert_eq!(game.mover_of(3), None); // 'x' is not a colour
        assert_eq!(game.mover_of(4), None);
    }

    #[test]
    fn b062_position_key_is_the_first_four_fen_fields() {
        let a = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into());
        let b = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 7 30".into());
        assert_eq!(
            a.position_key(),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -"
        );
        assert_eq!(
            a.position_key(),
            b.position_key(),
            "the clocks are left out"
        );
        assert_ne!(
            a.position_key(),
            Fen("8/8/8/8/8/8/8/K6k b - - 0 1".into()).position_key()
        );
    }

    #[test]
    fn s10ac_a_position_ends_by_itself_in_mate_stalemate_or_a_dead_position() {
        // fool's mate: Black has mated White
        let mate = Fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3".into());
        assert_eq!(mate.finished(), Some(Finish::Win(Color::Black)));
        // a stalemate: Black to move, no legal move, not in check
        let stale = Fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1".into());
        assert_eq!(stale.finished(), Some(Finish::Draw));
        // king against king: nobody can win
        assert_eq!(
            Fen("8/8/4k3/8/8/4K3/8/8 w - - 0 1".into()).finished(),
            Some(Finish::Draw)
        );
        // an ordinary position, and text that is not a position
        assert_eq!(Fen(START_FEN.into()).finished(), None);
        assert_eq!(Fen("nonsense".into()).finished(), None);
    }

    #[test]
    fn s10_b4_13_check_is_told_from_no_check() {
        assert!(!Fen(START_FEN.into()).in_check());
        assert!(Fen("4k3/8/8/8/8/8/8/r3K3 w - - 0 1".into()).in_check());
    }

    /// Mutants (Batch 6 checkpoint): the texts kept in the database are exactly these, and each
    /// reads back as itself.
    #[test]
    fn s10n_mut_puzzle_kind_and_look_texts_round_trip() {
        for (kind, text) in [
            (PuzzleKind::Mistake, "mistake"),
            (PuzzleKind::MissedWin, "missed_win"),
            (PuzzleKind::Punish, "punish"),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(PuzzleKind::parse(text), Some(kind));
        }
        assert_eq!(PuzzleKind::parse("other"), None);
        for (look, text) in [
            (Look::AsPlayed, "as_played"),
            (Look::ColourSwap, "colour_swap"),
            (Look::Mirror, "mirror"),
        ] {
            assert_eq!(look.as_str(), text);
            assert_eq!(Look::parse(text), Some(look));
        }
        assert_eq!(Look::parse("other"), None);
    }
}
