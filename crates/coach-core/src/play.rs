//! The live game against the engine (Step 10k): moves, the end of the game, and the PGN it is
//! saved as. Pure: the desktop holds one `LiveGame`, asks `levels::play_move` for the engine's
//! reply and saves the game through the store. Nothing played here counts in his numbers: a saved
//! game has the origin `engine` (`docs/play.md`).

use crate::assist::{AssistLevel, Helper};
pub use crate::clock::Clock;
use crate::clock::clk_text;
use crate::details::{GameDetails, Origin, Termination, read_details};
use crate::endgames::ATTEMPT_PLIES;
use crate::levels::{Outcome, label};
use crate::model::{
    Color, Fen, GameId, GameResult, Ply, START_FEN, SourceName, StoredGame, TimeControl, UserId,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Why a game against the engine is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    Checkmate,
    Stalemate,
    InsufficientMaterial,
    Threefold,
    FiftyMove,
    Resignation,
    /// A side's time ran out (a draw when the other side could not mate by any moves).
    Time,
    /// An endgame drill reached its 100 half-moves and the evaluation decided it (Step 10l).
    MoveLimit,
}

impl End {
    /// The text stored in `engine_games.ended_by`.
    pub fn as_str(self) -> &'static str {
        match self {
            End::Checkmate => "checkmate",
            End::Stalemate => "stalemate",
            End::InsufficientMaterial => "insufficient_material",
            End::Threefold => "threefold",
            End::FiftyMove => "fifty_move",
            End::Resignation => "resignation",
            End::Time => "time",
            End::MoveLimit => "move_limit",
        }
    }

    pub fn from_text(text: &str) -> Option<End> {
        [
            End::Checkmate,
            End::Stalemate,
            End::InsufficientMaterial,
            End::Threefold,
            End::FiftyMove,
            End::Resignation,
            End::Time,
            End::MoveLimit,
        ]
        .into_iter()
        .find(|e| e.as_str() == text)
    }

    fn termination(self) -> Termination {
        match self {
            End::Checkmate => Termination::Checkmate,
            End::Stalemate => Termination::Stalemate,
            End::InsufficientMaterial => Termination::InsufficientMaterial,
            End::Threefold => Termination::Repetition,
            End::FiftyMove => Termination::FiftyMove,
            End::Resignation => Termination::Resignation,
            End::Time => Termination::Time,
            // a drill is never saved as a game
            End::MoveLimit => Termination::Unknown,
        }
    }
}

/// The game and position a game against the engine was started from (Step 10aw, Play from
/// here). `ply` is the number of half-moves before that position: 0 is the game's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FromPosition {
    pub game: GameId,
    pub ply: u32,
}

/// One game played from a position of another one, as that game's review lists it (Step 10aw).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayedFrom {
    pub id: GameId,
    pub ply: u32,
    pub level: u8,
    pub my_color: Color,
    pub result: GameResult,
    pub played_at: OffsetDateTime,
}

/// The move number of a position (the sixth field of its FEN), 1 when it is missing.
pub fn move_number(fen: &Fen) -> u32 {
    fen.0
        .split_whitespace()
        .nth(5)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// Why a position cannot be played from (Step 10aw), by the same rule that refuses to start a
/// game there. `None` for a position with something left to play.
pub fn over_note(fen: &Fen) -> Option<&'static str> {
    let game = LiveGame::new(&fen.0, Color::White, 1, AssistLevel::NoHelp).ok()?;
    Some(match game.end()? {
        End::Checkmate => {
            "The game ends here in checkmate, so there is nothing to play from this position."
        }
        End::Stalemate => {
            "The game ends here in stalemate, so there is nothing to play from this position."
        }
        End::InsufficientMaterial => {
            "Neither side has enough left to mate here, so there is nothing to play from this \
             position."
        }
        _ => "This position is already the end of a game, so there is nothing to play from it.",
    })
}

/// What a saved game against the engine has besides its moves (`engine_games`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineGameInfo {
    pub level: u8,
    pub mode: AssistLevel,
    /// What he ticked for a Custom game (empty for the other levels).
    pub custom: Vec<Helper>,
    /// How many hints he asked for and moves he took back.
    pub hints: u32,
    pub undos: u32,
    pub start_fen: String,
    /// The game it was played from and the half-moves before that position (Step 10aw). Both
    /// are `None` for a game from the normal start, a book line, or once that game is gone.
    pub from_game: Option<GameId>,
    pub from_ply: Option<u32>,
    pub ended_by: End,
    /// The name of the book line practised (Step 10ae).
    pub book_line: Option<String>,
    /// The line's moves in UCI, its id (Step 10ak; `None` for games saved before it).
    pub book_moves: Option<String>,
    /// Which engine played Easy, Mid or Best (Step 10as); `None` for a Stockfish level and for
    /// games saved before it.
    pub human_engine: Option<crate::levels::HumanEngine>,
}

/// One finished game against the engine, for the level suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineResult {
    pub level: u8,
    pub my_color: Color,
    pub result: GameResult,
    /// When it was played, Unix seconds UTC (Step 10ax: the score under each opponent).
    pub played_at: i64,
}

impl EngineResult {
    /// How it went for him.
    pub fn outcome(self) -> Outcome {
        match (self.result, self.my_color) {
            (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => {
                Outcome::Win
            }
            (GameResult::WhiteWins, Color::Black) | (GameResult::BlackWins, Color::White) => {
                Outcome::Loss
            }
            _ => Outcome::Draw,
        }
    }
}

/// What a live game is when it is an endgame drill (Step 10l).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrillGoal {
    /// The game and ply the endgame comes from.
    pub game: GameId,
    pub ply: u32,
    /// What the position should end in: a result at least this good converts it.
    pub target: Outcome,
    /// Where `target` comes from (Step 10al).
    #[serde(default)]
    pub source: crate::endgames::VerdictSource,
    /// Where `decided` comes from.
    #[serde(default)]
    pub decided_by: crate::endgames::VerdictSource,
    /// His result when the move limit was reached.
    #[serde(default)]
    pub decided: Option<Outcome>,
    /// The attempt is stored and scheduled.
    #[serde(default)]
    pub recorded: bool,
    /// The day the drill comes back (a Julian day number), once recorded.
    #[serde(default)]
    pub back_on: Option<i32>,
    /// The drill was not due, so this attempt moved no date (Step 10bf).
    #[serde(default)]
    pub practice: bool,
}

/// What a drill shows about the game it came from (Step 10aw), kept with the live game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrillThen {
    /// The move that led to the drill's first position.
    pub before: Option<String>,
    /// "In your game you played Kd2 here and lost."
    pub story: Option<String>,
    /// "vs loosepawn_rk, 13 Nov 2026" (Step 10bs).
    #[serde(default)]
    pub from: Option<String>,
    /// The move of that game that let the result go, or how it did (Step 10bs).
    #[serde(default)]
    pub wrong: Option<crate::endgame_plan::WentWrong>,
}

/// Why a move was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayError {
    /// The start is not a legal chess position.
    BadStart(String),
    /// Not a legal move here.
    Illegal(String),
    /// The game is over.
    Over,
    /// The game is not over yet (it cannot be saved).
    NotOver,
    /// He has made a move, so the assist level stays.
    LevelFixed,
    /// It is not his turn.
    NotYourTurn,
    /// There is no move of his to take back.
    NothingToUndo,
    /// The clocks are stopped; resume first.
    Paused,
    /// The game has no clock to stop.
    Untimed,
}

impl std::fmt::Display for PlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlayError::BadStart(fen) => write!(f, "{fen} is not a legal chess position"),
            PlayError::Illegal(uci) => write!(f, "{uci} is not a legal move here"),
            PlayError::Over => write!(f, "the game is over"),
            PlayError::NotOver => write!(f, "the game is not over yet"),
            PlayError::LevelFixed => write!(f, "the assist level is fixed at the first move"),
            PlayError::NotYourTurn => write!(f, "it is not your turn"),
            PlayError::NothingToUndo => write!(f, "there is no move to take back"),
            PlayError::Paused => write!(f, "the game is paused"),
            PlayError::Untimed => write!(f, "this game has no clock"),
        }
    }
}

impl std::error::Error for PlayError {}

/// One game in progress. It is saved as it stands after every move (`serde`), so closing the app
/// mid-game and coming back shows the game where it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveGame {
    pub start_fen: String,
    /// Every move so far in UCI.
    pub moves: Vec<String>,
    /// The side he plays.
    pub my_color: Color,
    /// 1 to 16 (`levels`).
    pub level: u8,
    pub mode: AssistLevel,
    /// What he ticked for a Custom game.
    #[serde(default)]
    pub custom: Vec<Helper>,
    /// Hints asked for and moves taken back.
    #[serde(default)]
    pub hints: u32,
    #[serde(default)]
    pub undos: u32,
    /// The position the last hint was for: a second click there is the same hint.
    #[serde(default)]
    pub hint_for: Option<String>,
    /// Set when he resigns.
    pub resigned: bool,
    /// The time control and both sides' time; `None` is an unlimited game (Step 10ad).
    #[serde(default)]
    pub clock: Option<Clock>,
    /// What the mover had left after each move, for the PGN's `[%clk]` (empty without a clock).
    #[serde(default)]
    pub clocks: Vec<u64>,
    /// The side whose time ran out.
    #[serde(default)]
    pub flag: Option<Color>,
    /// The book line being practised (Step 10ae).
    #[serde(default)]
    pub book: Option<crate::book::BookLine>,
    /// Set when this is an endgame drill, which is never saved as a game (Step 10l).
    #[serde(default)]
    pub drill: Option<DrillGoal>,
    /// The game and position it was started from (Step 10aw, Play from here).
    #[serde(default)]
    pub from: Option<FromPosition>,
    /// For a drill: what the game it came from did there (Step 10aw).
    #[serde(default)]
    pub drill_then: Option<DrillThen>,
    /// For a drill: what the engine said of its positions while it looked for its replies (Step
    /// 10bs). It costs no search of its own.
    #[serde(default)]
    pub drill_log: Vec<crate::endgame_plan::DrillMark>,
    /// The engine an Easy, Mid or Best game started with (Step 10as); `None` for a Stockfish level
    /// and for a game started before there were two.
    #[serde(default)]
    pub human_engine: Option<crate::levels::HumanEngine>,
    /// The second engine's bot it started with (Step 10bh): by the clock, kept for the whole game.
    #[serde(default)]
    pub bot: crate::human2::speeds::GameBot,
    /// What the second human engine keeps of each of its moves, to rebuild the game's memory.
    #[serde(default)]
    pub marks: Vec<crate::human2::Mark>,
    /// Easy, Mid and Best take as long as their opponents did (Step 10ax: the engine's pace).
    /// Off, they answer at the floor. The start of a game sets it (on with a clock, off without)
    /// and it can change at any moment. A game kept from before the switch existed keeps its old way.
    #[serde(default = "pace_before_the_switch")]
    pub pace: bool,
}

/// What a game saved before there was a pace switch did: the bot took its time.
fn pace_before_the_switch() -> bool {
    true
}

impl LiveGame {
    /// A new game from `start_fen`. No draw offers; taking a move back (`undo`) is a helper.
    pub fn new(
        start_fen: &str,
        my_color: Color,
        level: u8,
        mode: AssistLevel,
    ) -> Result<LiveGame, PlayError> {
        let fen = Fen(start_fen.trim().to_owned());
        if !fen.is_legal_position() {
            return Err(PlayError::BadStart(start_fen.to_owned()));
        }
        Ok(LiveGame {
            start_fen: fen.0,
            moves: Vec::new(),
            my_color,
            level,
            mode,
            custom: Vec::new(),
            hints: 0,
            undos: 0,
            hint_for: None,
            resigned: false,
            clock: None,
            clocks: Vec::new(),
            flag: None,
            book: None,
            drill: None,
            from: None,
            drill_then: None,
            drill_log: Vec::new(),
            human_engine: None,
            bot: crate::human2::speeds::GameBot::default(),
            marks: Vec::new(),
            pace: false,
        })
    }

    /// A game from the normal start.
    pub fn from_start(my_color: Color, level: u8, mode: AssistLevel) -> LiveGame {
        LiveGame {
            start_fen: START_FEN.to_owned(),
            moves: Vec::new(),
            my_color,
            level,
            mode,
            custom: Vec::new(),
            hints: 0,
            undos: 0,
            hint_for: None,
            resigned: false,
            clock: None,
            clocks: Vec::new(),
            flag: None,
            book: None,
            drill: None,
            from: None,
            drill_then: None,
            drill_log: Vec::new(),
            human_engine: None,
            bot: crate::human2::speeds::GameBot::default(),
            marks: Vec::new(),
            pace: false,
        }
    }

    /// True when a drill has its 100 half-moves and waits for the evaluation to decide it.
    pub fn needs_verdict(&self) -> bool {
        self.drill.is_some() && self.moves.len() >= ATTEMPT_PLIES && self.end().is_none()
    }

    /// Ends a drill that reached the move limit with his result and where that came from.
    pub fn decide(&mut self, outcome: Outcome, by: crate::endgames::VerdictSource) {
        if self.needs_verdict()
            && let Some(drill) = self.drill.as_mut()
        {
            drill.decided = Some(outcome);
            drill.decided_by = by;
        }
    }

    /// How the finished game went for him.
    pub fn my_outcome(&self) -> Option<Outcome> {
        crate::endgames::outcome_for(self.result()?, self.my_color)
    }

    /// Gives the game a clock (`base` seconds, `increment` seconds a move), stopped until
    /// `resume`.
    pub fn set_clock(&mut self, base_secs: u32, increment_secs: u32) {
        self.clock = Some(Clock::new(base_secs, increment_secs));
        self.clocks.clear();
        self.flag = None;
    }

    /// True while a timed game's clocks are stopped.
    pub fn paused(&self) -> bool {
        self.end().is_none() && self.clock.as_ref().is_some_and(|c| !c.running())
    }

    /// Takes the time off the side to move up to `now`; true when that side's time has run out
    /// (now or before). The game is then over.
    pub fn tick(&mut self, now: u64) -> bool {
        if self.flag.is_some() {
            return true;
        }
        if self.end().is_some() {
            return false;
        }
        let side = self.to_move();
        let Some(clock) = self.clock.as_mut() else {
            return false;
        };
        if clock.running() && clock.settle(side, now) {
            clock.pause(side, now);
            self.flag = Some(side);
            return true;
        }
        false
    }

    /// Stops both clocks (also at the end of a game).
    pub fn stop_clock(&mut self, now: u64) {
        let side = self.to_move();
        if let Some(clock) = self.clock.as_mut() {
            clock.pause(side, now);
        }
    }

    /// Pauses a timed game.
    pub fn pause(&mut self, now: u64) -> Result<(), PlayError> {
        if self.clock.is_none() {
            return Err(PlayError::Untimed);
        }
        if self.tick(now) || self.end().is_some() {
            return Err(PlayError::Over);
        }
        self.stop_clock(now);
        Ok(())
    }

    /// Starts the clock of the side to move (a new game, or after a pause).
    pub fn resume(&mut self, now: u64) -> Result<(), PlayError> {
        if self.end().is_some() {
            return Err(PlayError::Over);
        }
        match self.clock.as_mut() {
            Some(clock) => {
                if !clock.running() {
                    clock.start_at(now);
                }
                Ok(())
            }
            None => Err(PlayError::Untimed),
        }
    }

    /// Plays `uci` in a game that may be timed. The mover's time runs to `thought_until`, the
    /// increment is added, and the other side's time starts at `shown_at` (later than
    /// `thought_until` when the move is held back so the person sees it). An untimed game only
    /// plays the move.
    pub fn play(&mut self, uci: &str, thought_until: u64, shown_at: u64) -> Result<(), PlayError> {
        if self.clock.is_none() {
            return self.apply(uci);
        }
        if self.paused() {
            return Err(PlayError::Paused);
        }
        if self.tick(thought_until) {
            return Err(PlayError::Over);
        }
        let mover = self.to_move();
        self.apply(uci)?;
        let ended = self.end().is_some();
        if let Some(clock) = self.clock.as_mut() {
            self.clocks.push(clock.moved(mover));
            clock.start_at(shown_at.max(thought_until));
            if ended {
                clock.pause(mover.other(), shown_at.max(thought_until));
            }
        }
        Ok(())
    }

    /// The helpers of the game's level.
    pub fn helpers(&self) -> Vec<Helper> {
        self.mode.helpers(&self.custom)
    }

    /// True when `helper` may be used now: the level has it, or the game is over (the lock lifts).
    pub fn allows(&self, helper: Helper) -> bool {
        self.end().is_some() || self.helpers().contains(&helper)
    }

    /// True once he has made a move of his own.
    pub fn has_moved(&self) -> bool {
        self.positions()
            .iter()
            .take(self.moves.len())
            .any(|before| side_to_move(before) == self.my_color)
    }

    /// Changes the level, only before his first move.
    pub fn set_assist(&mut self, mode: AssistLevel, custom: Vec<Helper>) -> Result<(), PlayError> {
        if self.end().is_some() {
            return Err(PlayError::Over);
        }
        if self.has_moved() {
            return Err(PlayError::LevelFixed);
        }
        self.mode = mode;
        self.custom = custom;
        Ok(())
    }

    /// Takes back his last move, and the engine's reply when it has answered, so it is his turn
    /// in the position before that move. A finished game is not reopened.
    pub fn undo(&mut self) -> Result<(), PlayError> {
        if self.end().is_some() {
            return Err(PlayError::Over);
        }
        let positions = self.positions();
        let his = positions
            .iter()
            .take(self.moves.len())
            .rposition(|before| side_to_move(before) == self.my_color)
            .ok_or(PlayError::NothingToUndo)?;
        // the increments of the moves taken back go too, so saved clocks never rise without one
        for (index, before) in positions
            .iter()
            .enumerate()
            .take(self.moves.len())
            .skip(his)
        {
            if index < self.clocks.len()
                && let Some(clock) = self.clock.as_mut()
            {
                clock.undone(side_to_move(before));
            }
        }
        self.moves.truncate(his);
        self.clocks.truncate(his);
        self.marks
            .retain(|m| usize::try_from(m.ply).is_ok_and(|ply| ply < his));
        // the position he is back at keeps what was said of it
        self.drill_log
            .retain(|m| usize::try_from(m.ply).is_ok_and(|ply| ply <= his));
        self.undos += 1;
        Ok(())
    }

    /// Takes his moves back until `moves` half-moves are left (Step 10bs: a drill's slip can be
    /// tried again).
    pub fn back_to(&mut self, moves: usize) -> Result<(), PlayError> {
        while self.moves.len() > moves {
            self.undo()?;
        }
        Ok(())
    }

    /// Keeps what a search said of the drill's positions, instead of anything older about them.
    pub fn note_drill(&mut self, marks: Vec<crate::endgame_plan::DrillMark>) {
        if let Some(first) = marks.iter().map(|m| m.ply).min() {
            self.drill_log.retain(|m| m.ply < first);
            self.drill_log.extend(marks);
        }
    }

    /// Keeps what the second human engine knows of the move just made (Step 10as): whether a
    /// rolled move was a mistake (`None` for a move that was not rolled).
    pub fn mark_engine_move(&mut self, weak: Option<bool>) {
        let Some(ply) = self
            .moves
            .len()
            .checked_sub(1)
            .and_then(|n| u32::try_from(n).ok())
        else {
            return;
        };
        self.marks.retain(|m| m.ply < ply);
        self.marks.push(crate::human2::Mark { ply, weak });
    }

    /// A click on Hint: true when it is the second click for this position (show the square to
    /// go to as well). The first click on a position counts as one hint.
    pub fn take_hint(&mut self) -> Result<bool, PlayError> {
        if self.end().is_some() {
            return Err(PlayError::Over);
        }
        if !self.my_turn() {
            return Err(PlayError::NotYourTurn);
        }
        let here = self.fen().position_key();
        if self.hint_for.as_deref() == Some(here.as_str()) {
            return Ok(true);
        }
        self.hint_for = Some(here);
        self.hints += 1;
        Ok(false)
    }

    /// Every position of the game, the start first (`moves.len() + 1` of them).
    pub fn positions(&self) -> Vec<Fen> {
        let mut at = Fen(self.start_fen.clone());
        let mut out = vec![at.clone()];
        for m in &self.moves {
            match at.after_uci(m) {
                Some(next) => at = next,
                None => break,
            }
            out.push(at.clone());
        }
        out
    }

    /// The position now.
    pub fn fen(&self) -> Fen {
        self.positions()
            .pop()
            .unwrap_or_else(|| Fen(self.start_fen.clone()))
    }

    pub fn to_move(&self) -> Color {
        side_to_move(&self.fen())
    }

    /// True when it is his turn and the game goes on.
    pub fn my_turn(&self) -> bool {
        self.end().is_none() && !self.needs_verdict() && self.to_move() == self.my_color
    }

    /// How the game ended, if it did: mate, stalemate, a dead position, the same position three
    /// times (board, side to move, castling rights and en passant), 100 half-moves without a
    /// capture or pawn move, or his resignation.
    pub fn end(&self) -> Option<End> {
        if self.resigned {
            return Some(End::Resignation);
        }
        if self.flag.is_some() {
            return Some(End::Time);
        }
        let positions = self.positions();
        let now = positions.last()?;
        match now.finished() {
            Some(crate::model::Finish::Win(_)) => return Some(End::Checkmate),
            Some(crate::model::Finish::Draw) => {
                // stalemate and a dead position are both draws: tell them apart by the moves left
                return Some(if now.legal_ucis().is_empty() {
                    End::Stalemate
                } else {
                    End::InsufficientMaterial
                });
            }
            None => {}
        }
        let key = now.position_key();
        if positions.iter().filter(|p| p.position_key() == key).count() >= 3 {
            return Some(End::Threefold);
        }
        let clock = now
            .0
            .split_whitespace()
            .nth(4)
            .and_then(|h| h.parse::<u32>().ok());
        if clock >= Some(100) {
            return Some(End::FiftyMove);
        }
        if self.drill.is_some_and(|d| d.decided.is_some()) {
            return Some(End::MoveLimit);
        }
        None
    }

    /// The result of the game, once it is over.
    pub fn result(&self) -> Option<GameResult> {
        let end = self.end()?;
        Some(match end {
            End::Resignation => win_for(self.my_color.other()),
            End::Time => {
                let winner = self.flag?.other();
                if self.fen().can_still_mate(winner) {
                    win_for(winner)
                } else {
                    GameResult::Draw
                }
            }
            End::Checkmate => win_for(match self.to_move() {
                // the side to move is the one who was mated
                Color::White => Color::Black,
                Color::Black => Color::White,
            }),
            End::MoveLimit => match self.drill?.decided? {
                Outcome::Win => win_for(self.my_color),
                Outcome::Loss => win_for(self.my_color.other()),
                Outcome::Draw => GameResult::Draw,
            },
            _ => GameResult::Draw,
        })
    }

    /// Plays `uci` for the side to move. Refused when the move is not legal or the game is over.
    pub fn apply(&mut self, uci: &str) -> Result<(), PlayError> {
        if self.end().is_some() || self.needs_verdict() {
            return Err(PlayError::Over);
        }
        let fen = self.fen();
        if !fen.legal_ucis().iter().any(|m| m == uci) {
            return Err(PlayError::Illegal(uci.to_owned()));
        }
        self.moves.push(uci.to_owned());
        Ok(())
    }

    /// He resigns; the game ends at once.
    pub fn resign(&mut self) -> Result<(), PlayError> {
        if self.end().is_some() {
            return Err(PlayError::Over);
        }
        self.resigned = true;
        Ok(())
    }

    /// The time control as the PGN and the store name it (`Unknown` writes "-": unlimited).
    pub fn time_control(&self) -> TimeControl {
        self.clock
            .as_ref()
            .map_or(TimeControl::Unknown, |c| TimeControl::Clock {
                base_secs: c.base_secs,
                increment_secs: c.increment_secs,
            })
    }

    /// The game as PGN: "You" against "Coach Level 3", `SetUp` and `FEN` when it did not start from
    /// the normal position, `TimeControl "-"` (Step 10ad adds clocks), the result and how it ended.
    pub fn pgn(&self, date: &str) -> String {
        let coach = format!("Coach {}", label(self.level));
        let (white, black) = match self.my_color {
            Color::White => ("You".to_owned(), coach),
            Color::Black => (coach, "You".to_owned()),
        };
        let result = self.result().map_or("*", GameResult::as_pgn);
        let control = self.time_control().as_pgn();
        let mut pgn = format!(
            "[Event \"Practice game\"]\n[Site \"Rookshetra\"]\n[Date \"{date}\"]\n[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n[TimeControl \"{control}\"]\n"
        );
        if let Some(end) = self.end() {
            pgn.push_str(&format!(
                "[Termination \"{}\"]\n",
                end.termination().label()
            ));
        }
        if self.start_fen != START_FEN {
            pgn.push_str(&format!("[SetUp \"1\"]\n[FEN \"{}\"]\n", self.start_fen));
        }
        pgn.push('\n');
        let positions = self.positions();
        let mut text = String::new();
        for (i, m) in self.moves.iter().enumerate() {
            let Some(before) = positions.get(i) else {
                break;
            };
            let Some(san) = before.san_of(m) else { break };
            let white_moves = before.white_to_move();
            let number = before
                .0
                .split_whitespace()
                .nth(5)
                .and_then(|n| n.parse::<u32>().ok())
                .unwrap_or(1);
            if white_moves {
                text.push_str(&format!("{number}. {san} "));
            } else if i == 0 {
                text.push_str(&format!("{number}... {san} "));
            } else {
                text.push_str(&format!("{san} "));
            }
            if let Some(left) = self.clocks.get(i) {
                text.push_str(&format!("{{[%clk {}]}} ", clk_text(*left)));
            }
        }
        text.push_str(result);
        pgn.push_str(&text);
        pgn.push('\n');
        pgn
    }

    /// The stored form of a finished game: origin `engine`, source `engine`, an id of its own
    /// (`source_id`), the ending read from how the game really ended. `Err` while it is not over.
    pub fn to_stored(
        &self,
        user: &UserId,
        source_id: &str,
        now: OffsetDateTime,
        date: &str,
    ) -> Result<StoredGame, PlayError> {
        let Some(end) = self.end() else {
            return Err(PlayError::NotOver);
        };
        let pgn = self.pgn(date);
        // built from the moves themselves, not read back from the PGN: a game that ends after two
        // moves is a game here, though the PGN reader skips games that short
        let positions = self.positions();
        let plies: Vec<Ply> = self
            .moves
            .iter()
            .enumerate()
            .filter_map(|(i, uci)| {
                let before = positions.get(i)?;
                Some(Ply {
                    san: before.san_of(uci)?,
                    uci: uci.clone(),
                    fen_before: before.clone(),
                    clock_ms: self.clocks.get(i).and_then(|ms| u32::try_from(*ms).ok()),
                })
            })
            .collect();
        let result = self.result().unwrap_or(GameResult::Unfinished);
        let coach = format!("Coach {}", label(self.level));
        let (white, black) = match self.my_color {
            Color::White => ("You".to_owned(), coach),
            Color::Black => (coach, "You".to_owned()),
        };
        let mut details: GameDetails = read_details(
            SourceName::Engine,
            &pgn,
            &plies,
            result,
            self.time_control(),
            (None, None),
            Origin::Engine,
        );
        details.termination = end.termination();
        let opening_eco = crate::details::opening_code(&pgn, &plies);
        Ok(StoredGame {
            user: user.clone(),
            source: SourceName::Engine,
            source_id: source_id.to_owned(),
            pgn,
            played_at: now,
            white,
            black,
            my_color: Some(self.my_color),
            result,
            time_control: self.time_control(),
            my_rating: None,
            opening_eco,
            details,
            plies,
        })
    }
}

fn side_to_move(fen: &Fen) -> Color {
    if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    }
}

fn win_for(color: Color) -> GameResult {
    match color {
        Color::White => GameResult::WhiteWins,
        Color::Black => GameResult::BlackWins,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10ax_pace_is_off_in_a_new_game_and_on_in_a_game_saved_before_the_switch_existed() {
        let game = LiveGame::from_start(Color::White, 18, AssistLevel::Full);
        assert!(
            !game.pace,
            "the start of a game decides it, not the constructor"
        );
        let mut value = serde_json::to_value(&game).expect("json");
        value.as_object_mut().expect("object").remove("pace");
        let old: LiveGame = serde_json::from_value(value).expect("an old game");
        assert!(
            old.pace,
            "a game kept from before keeps its old way: the bot takes its time"
        );
        let own = LiveGame::new(START_FEN, Color::Black, 18, AssistLevel::Full).expect("game");
        assert!(!own.pace);
    }

    use crate::model::LOCAL_USER;

    fn game() -> LiveGame {
        LiveGame::from_start(Color::White, 3, AssistLevel::Full)
    }

    fn play(g: &mut LiveGame, moves: &str) {
        for m in moves.split_whitespace() {
            g.apply(m).unwrap_or_else(|e| panic!("{m}: {e}"));
        }
    }

    #[test]
    fn s10k_1_a_new_game_starts_from_a_legal_position_only() {
        let g = LiveGame::new(START_FEN, Color::Black, 2, AssistLevel::Full).unwrap();
        assert_eq!((g.moves.len(), g.my_color, g.level), (0, Color::Black, 2));
        assert_eq!(g.to_move(), Color::White);
        assert!(!g.my_turn(), "Black plays second");
        assert_eq!(
            LiveGame::new("nonsense", Color::White, 1, AssistLevel::Full),
            Err(PlayError::BadStart("nonsense".into()))
        );
        // a position with Black to move is a game of its own
        let g = LiveGame::new(
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
            Color::Black,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        assert!(g.my_turn());
    }

    #[test]
    fn s10k_2_an_illegal_move_is_refused_and_changes_nothing() {
        let mut g = game();
        assert_eq!(g.apply("e2e5"), Err(PlayError::Illegal("e2e5".into())));
        assert_eq!(
            g.apply("e7e5"),
            Err(PlayError::Illegal("e7e5".into())),
            "the other side's move"
        );
        assert!(g.moves.is_empty());
        play(&mut g, "e2e4 e7e5");
        assert_eq!(g.moves, ["e2e4", "e7e5"]);
        assert_eq!(
            g.fen().0,
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"
        );
    }

    #[test]
    fn s10k_3_checkmate_ends_the_game_and_the_mated_side_loses() {
        let mut g = game();
        play(&mut g, "f2f3 e7e5 g2g4 d8h4");
        assert_eq!(g.end(), Some(End::Checkmate));
        assert_eq!(g.result(), Some(GameResult::BlackWins));
        assert_eq!(g.apply("a2a3"), Err(PlayError::Over));
        assert!(!g.my_turn());
        // when he mates
        let mut me = LiveGame::from_start(Color::Black, 3, AssistLevel::Full);
        play(&mut me, "f2f3 e7e5 g2g4 d8h4");
        assert_eq!(me.result(), Some(GameResult::BlackWins));
        assert_eq!(
            me.to_stored(
                &UserId(LOCAL_USER.into()),
                "x",
                OffsetDateTime::UNIX_EPOCH,
                "2026.11.24"
            )
            .unwrap()
            .my_color,
            Some(Color::Black)
        );
    }

    #[test]
    fn s10k_4_stalemate_and_a_dead_position_are_draws() {
        let stale = LiveGame::new(
            "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
            Color::White,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        assert_eq!(
            (stale.end(), stale.result()),
            (Some(End::Stalemate), Some(GameResult::Draw))
        );
        let dead = LiveGame::new(
            "8/8/4k3/8/8/4K3/8/8 w - - 0 1",
            Color::White,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        assert_eq!(
            (dead.end(), dead.result()),
            (Some(End::InsufficientMaterial), Some(GameResult::Draw))
        );
    }

    #[test]
    fn s10k_5_the_same_position_three_times_is_a_draw_and_two_times_is_not() {
        let mut g = game();
        play(&mut g, "g1f3 g8f6 f3g1 f6g8");
        assert_eq!(g.end(), None, "the start position has now come twice");
        play(&mut g, "g1f3 g8f6 f3g1");
        assert_eq!(g.end(), None);
        play(&mut g, "f6g8");
        assert_eq!(g.end(), Some(End::Threefold));
        assert_eq!(g.result(), Some(GameResult::Draw));
    }

    #[test]
    fn s10k_6_a_position_that_only_looks_the_same_is_not_a_repetition() {
        // the same pieces with different castling rights are not the same position
        let mut g = LiveGame::new(
            "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
            Color::White,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        play(&mut g, "a1b1 a8b8 b1a1 b8a8 a1b1 a8b8 b1a1 b8a8");
        assert_eq!(g.end(), None, "the rights changed, so the positions differ");
    }

    #[test]
    fn s10k_7_the_fifty_move_rule_ends_the_game_at_100_half_moves() {
        let mut g = LiveGame::new(
            "4k3/8/8/8/8/8/R7/4K3 w - - 98 80",
            Color::White,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        assert_eq!(g.end(), None);
        play(&mut g, "a2a3 e8d8");
        assert_eq!(g.end(), Some(End::FiftyMove));
        assert_eq!(g.result(), Some(GameResult::Draw));
        // a capture or a pawn move resets the clock
        let mut p = LiveGame::new(
            "4k3/8/8/8/8/8/4P3/4K3 w - - 99 80",
            Color::White,
            1,
            AssistLevel::Full,
        )
        .unwrap();
        play(&mut p, "e2e4");
        assert_eq!(p.end(), None);
    }

    #[test]
    fn s10k_8_resigning_ends_the_game_with_a_loss_and_only_once() {
        let mut g = game();
        play(&mut g, "e2e4");
        g.resign().unwrap();
        assert_eq!(
            (g.end(), g.result()),
            (Some(End::Resignation), Some(GameResult::BlackWins))
        );
        assert_eq!(g.resign(), Err(PlayError::Over));
        assert_eq!(g.apply("e7e5"), Err(PlayError::Over));
        let mut black = LiveGame::from_start(Color::Black, 1, AssistLevel::Full);
        black.resign().unwrap();
        assert_eq!(black.result(), Some(GameResult::WhiteWins));
    }

    #[test]
    fn s10k_9_the_game_survives_being_saved_as_text_and_read_back() {
        let mut g = game();
        play(&mut g, "e2e4 e7e5 g1f3");
        let text = serde_json::to_string(&g).unwrap();
        let back: LiveGame = serde_json::from_str(&text).unwrap();
        assert_eq!(back, g);
        assert_eq!(back.fen(), g.fen());
        for e in [
            End::Checkmate,
            End::Stalemate,
            End::InsufficientMaterial,
            End::Threefold,
            End::FiftyMove,
            End::Resignation,
        ] {
            assert_eq!(End::from_text(e.as_str()), Some(e));
        }
        assert_eq!(End::from_text("x"), None);
    }

    #[test]
    fn s10k_10_the_pgn_names_you_and_the_coach_and_reads_back() {
        let mut g = LiveGame::from_start(Color::White, 18, AssistLevel::Full);
        play(&mut g, "f2f3 e7e5 g2g4 d8h4");
        let pgn = g.pgn("2026.11.24");
        assert!(
            pgn.contains("[White \"You\"]") && pgn.contains("[Black \"Coach Mid\"]"),
            "{pgn}"
        );
        assert!(
            pgn.contains("[Result \"0-1\"]")
                && pgn.contains("[TimeControl \"-\"]")
                && pgn.contains("[Termination \"Checkmate\"]"),
            "{pgn}"
        );
        assert!(
            pgn.contains("1. f3 e5 2. g4 Qh4# 0-1") || pgn.contains("1. f3 e5 2. g4 Qh4 0-1"),
            "{pgn}"
        );
        assert!(!pgn.contains("[FEN"));
        let black = LiveGame::from_start(Color::Black, 9, AssistLevel::Full);
        assert!(
            black
                .pgn("2026.11.24")
                .contains("[White \"Coach Stockfish 1320\"]")
        );
        // a game still at a level that is gone is named as old
        let old = LiveGame::from_start(Color::White, 3, AssistLevel::Full).pgn("2026.11.24");
        assert!(old.contains("[Black \"Coach Level 3 (old)\"]"), "{old}");
        // in progress: no result and no Termination
        let open = LiveGame::from_start(Color::White, 1, AssistLevel::Full).pgn("2026.11.24");
        assert!(open.contains("[Result \"*\"]") && !open.contains("Termination"));
    }

    #[test]
    fn s10k_11_a_game_from_a_position_has_setup_and_fen_and_reviews_correctly() {
        let from = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 2 3";
        let mut g = LiveGame::new(from, Color::Black, 4, AssistLevel::Full).unwrap();
        play(&mut g, "g8f6 f1c4");
        g.resign().unwrap();
        let pgn = g.pgn("2026.11.24");
        assert!(
            pgn.contains("[SetUp \"1\"]") && pgn.contains(&format!("[FEN \"{from}\"]")),
            "{pgn}"
        );
        assert!(
            pgn.contains("3... Nf6 4. Bc4"),
            "a game that starts with Black's move is numbered 3...: {pgn}"
        );
        let stored = g
            .to_stored(
                &UserId(LOCAL_USER.into()),
                "engine-1",
                OffsetDateTime::UNIX_EPOCH,
                "2026.11.24",
            )
            .unwrap();
        // the plies carry the position before each move, starting at the given position
        assert_eq!(stored.plies.len(), 2);
        assert_eq!(stored.plies[0].fen_before.0, from);
        assert_eq!(stored.plies[0].san, "Nf6");
        assert_eq!(stored.plies[1].uci, "f1c4");
    }

    #[test]
    fn s10k_12_a_finished_game_is_stored_as_an_engine_game_and_an_unfinished_one_is_not() {
        let user = UserId(LOCAL_USER.into());
        let mut g = game();
        play(&mut g, "e2e4");
        assert!(
            g.to_stored(&user, "x", OffsetDateTime::UNIX_EPOCH, "2026.11.24")
                .is_err(),
            "not over yet"
        );
        g.resign().unwrap();
        let s = g
            .to_stored(&user, "engine-42", OffsetDateTime::UNIX_EPOCH, "2026.11.24")
            .unwrap();
        assert_eq!(
            (s.source, s.source_id.as_str()),
            (SourceName::Engine, "engine-42")
        );
        assert_eq!(s.details.origin, Origin::Engine);
        assert_eq!(s.details.termination, Termination::Resignation);
        assert_eq!(
            (s.white.as_str(), s.black.as_str(), s.my_color),
            ("You", "Coach Level 3 (old)", Some(Color::White))
        );
        assert_eq!(s.result, GameResult::BlackWins);
        assert_eq!(s.my_rating, None);
        assert!(s.pgn.contains("[Termination \"Resignation\"]"));
    }

    #[test]
    fn s10k_13_the_result_of_an_engine_game_is_a_win_loss_or_draw_for_him() {
        use crate::levels::Outcome;
        let r = |result, my_color| {
            EngineResult {
                level: 1,
                my_color,
                result,
                played_at: 0,
            }
            .outcome()
        };
        assert_eq!(r(GameResult::WhiteWins, Color::White), Outcome::Win);
        assert_eq!(r(GameResult::BlackWins, Color::Black), Outcome::Win);
        assert_eq!(r(GameResult::WhiteWins, Color::Black), Outcome::Loss);
        assert_eq!(r(GameResult::BlackWins, Color::White), Outcome::Loss);
        assert_eq!(r(GameResult::Draw, Color::White), Outcome::Draw);
        assert_eq!(r(GameResult::Unfinished, Color::White), Outcome::Draw);
    }

    #[test]
    fn s10k_14_errors_say_what_is_wrong() {
        assert!(
            PlayError::Illegal("e2e5".into())
                .to_string()
                .contains("e2e5")
        );
        assert!(
            PlayError::BadStart("x".into())
                .to_string()
                .contains("not a legal chess position")
        );
        assert_eq!(PlayError::Over.to_string(), "the game is over");
    }

    #[test]
    fn s10af_5_a_live_game_has_its_level_helpers_and_everything_once_it_is_over() {
        use crate::assist::Helper;
        let mut g = LiveGame::from_start(Color::White, 3, AssistLevel::Light);
        assert_eq!(g.helpers(), vec![Helper::Card]);
        assert!(g.allows(Helper::Card));
        assert!(!g.allows(Helper::Map) && !g.allows(Helper::Undo));
        g.resign().unwrap();
        assert!(
            Helper::ALL.iter().all(|h| g.allows(*h)),
            "the lock lifts at the end"
        );
        let mut custom = LiveGame::from_start(Color::White, 3, AssistLevel::Custom);
        custom.custom = vec![Helper::Hint];
        assert!(custom.allows(Helper::Hint) && !custom.allows(Helper::Card));
    }

    #[test]
    fn s10af_6_the_level_can_change_until_his_first_move_and_never_after() {
        use crate::assist::Helper;
        // as Black the engine has moved, he has not
        let mut black = LiveGame::from_start(Color::Black, 1, AssistLevel::Full);
        black.apply("e2e4").unwrap();
        assert!(!black.has_moved());
        black
            .set_assist(AssistLevel::Custom, vec![Helper::Undo])
            .unwrap();
        assert_eq!(black.helpers(), vec![Helper::Undo]);
        black.apply("e7e5").unwrap();
        assert!(black.has_moved());
        // neither up nor down: the level is fixed
        assert_eq!(
            black.set_assist(AssistLevel::Full, Vec::new()),
            Err(PlayError::LevelFixed)
        );
        assert_eq!(
            black.set_assist(AssistLevel::NoHelp, Vec::new()),
            Err(PlayError::LevelFixed)
        );
        assert_eq!(black.helpers(), vec![Helper::Undo]);
        let mut over = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
        over.resign().unwrap();
        assert_eq!(
            over.set_assist(AssistLevel::Light, Vec::new()),
            Err(PlayError::Over)
        );
    }

    #[test]
    fn s10bs_14_a_position_has_one_mark_and_undo_takes_the_marks_of_later_ones() {
        use crate::endgame_plan::DrillMark;
        use crate::model::Eval;
        let mark = |ply, cp| DrillMark {
            ply,
            eval: Eval::Cp(cp),
            best: None,
            table: None,
        };
        let said = |g: &LiveGame| {
            g.drill_log
                .iter()
                .map(|m| (m.ply, m.eval))
                .collect::<Vec<_>>()
        };
        let mut g = game();
        play(&mut g, "e2e4 e7e5 g1f3 b8c6");
        g.note_drill(vec![mark(0, 30)]);
        g.note_drill(vec![mark(1, 20), mark(2, 25)]);
        g.note_drill(vec![mark(3, 10), mark(4, 15)]);
        g.note_drill(Vec::new());
        assert_eq!(said(&g).len(), 5, "nothing said changes nothing");
        // a second search of the same position takes the place of the first
        g.note_drill(vec![mark(3, -400), mark(4, -390)]);
        assert_eq!(
            said(&g)[3..],
            [(3, Eval::Cp(-400)), (4, Eval::Cp(-390))],
            "the newest word on a position is the only one"
        );
        // back at the position after two half-moves: what was said of it stays, the rest goes
        g.undo().expect("a move to take back");
        assert_eq!(
            said(&g),
            [(0, Eval::Cp(30)), (1, Eval::Cp(20)), (2, Eval::Cp(25))]
        );
    }

    #[test]
    fn s10af_7_undo_takes_back_his_move_and_the_reply_and_only_his_move_while_the_engine_thinks() {
        let mut g = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
        assert_eq!(g.undo(), Err(PlayError::NothingToUndo));
        g.apply("e2e4").unwrap();
        g.apply("e7e5").unwrap();
        let before_second = g.fen();
        g.apply("g1f3").unwrap();
        g.apply("b8c6").unwrap();
        g.undo().unwrap();
        assert_eq!((g.fen(), g.moves.len(), g.undos), (before_second, 2, 1));
        assert!(g.my_turn());
        // the engine has not answered yet: only his move goes
        g.apply("g1f3").unwrap();
        g.undo().unwrap();
        assert_eq!((g.moves.len(), g.undos), (2, 2));
        g.undo().unwrap();
        assert_eq!((g.moves.len(), g.fen().0.as_str()), (0, START_FEN));
        // as Black, the engine's first move stays
        let mut black = LiveGame::from_start(Color::Black, 1, AssistLevel::Full);
        black.apply("e2e4").unwrap();
        assert_eq!(black.undo(), Err(PlayError::NothingToUndo));
        black.apply("e7e5").unwrap();
        black.apply("g1f3").unwrap();
        black.undo().unwrap();
        assert_eq!(black.moves, vec!["e2e4".to_owned()]);
        black.resign().unwrap();
        assert_eq!(black.undo(), Err(PlayError::Over));
    }

    #[test]
    fn s10af_8_a_hint_is_counted_once_a_position_and_the_second_click_asks_for_the_square() {
        let mut g = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
        assert_eq!((g.take_hint(), g.hints), (Ok(false), 1));
        assert_eq!((g.take_hint(), g.hints), (Ok(true), 1));
        assert_eq!((g.take_hint(), g.hints), (Ok(true), 1));
        g.apply("e2e4").unwrap();
        assert_eq!(g.take_hint(), Err(PlayError::NotYourTurn));
        g.apply("e7e5").unwrap();
        assert_eq!((g.take_hint(), g.hints), (Ok(false), 2));
        g.resign().unwrap();
        assert_eq!(g.take_hint(), Err(PlayError::Over));
    }

    #[test]
    fn s10af_9_a_game_saved_by_step_10k_still_reads() {
        let old = r#"{"start_fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","moves":["e2e4"],"my_color":"White","level":3,"mode":"Assisted","resigned":false}"#;
        let g: LiveGame = serde_json::from_str(old).unwrap();
        assert_eq!((g.mode, g.hints, g.undos), (AssistLevel::Full, 0, 0));
    }

    #[test]
    fn s10ad_5_moves_take_time_add_the_increment_and_keep_each_clock() {
        let mut g = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        g.set_clock(60, 2);
        assert!(g.paused());
        assert_eq!(g.play("e2e4", 0, 0), Err(PlayError::Paused));
        g.resume(1_000).unwrap();
        g.play("e2e4", 4_000, 4_000).unwrap();
        // the engine thought for 1 s; the move is shown 0.5 s later and costs him nothing
        g.play("e7e5", 5_000, 5_500).unwrap();
        g.play("g1f3", 6_500, 6_500).unwrap();
        assert_eq!(g.clocks, vec![59_000, 61_000, 60_000]);
        let c = g.clock.as_ref().unwrap();
        assert_eq!((c.white_ms, c.black_ms), (60_000, 61_000));
        // an untimed game just plays
        let mut open = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        open.play("e2e4", 1_000_000, 1_000_000).unwrap();
        assert_eq!((open.clocks.len(), open.paused()), (0, false));
        assert_eq!(open.pause(0), Err(PlayError::Untimed));
        assert_eq!(open.resume(0), Err(PlayError::Untimed));
    }

    #[test]
    fn s10ad_6_a_flag_ends_the_game_as_a_loss_and_as_a_draw_when_the_other_side_cannot_mate() {
        let mut g = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        g.set_clock(10, 0);
        g.resume(0).unwrap();
        assert!(!g.tick(9_999));
        assert!(g.tick(10_000));
        assert_eq!(
            (g.end(), g.result()),
            (Some(End::Time), Some(GameResult::BlackWins))
        );
        assert_eq!(g.play("e2e4", 10_001, 10_001), Err(PlayError::Over));
        assert_eq!(g.resume(11_000), Err(PlayError::Over));
        // White's time runs out against a lone king: Black can never mate, a draw
        let mut g = LiveGame::new(
            "4k3/8/8/8/8/8/PPP5/4K3 w - - 0 1",
            Color::White,
            3,
            AssistLevel::Full,
        )
        .unwrap();
        g.set_clock(1, 0);
        g.resume(0).unwrap();
        assert!(g.tick(2_000));
        assert_eq!(
            (g.end(), g.result()),
            (Some(End::Time), Some(GameResult::Draw))
        );
        // a king and one bishop could still mate White's king boxed in by its own pawns (a legal
        // series of moves exists), so shakmaty counts it and the flag is a loss
        let mut g = LiveGame::new(
            "4kb2/8/8/8/8/8/PPP5/4K3 w - - 0 1",
            Color::White,
            3,
            AssistLevel::Full,
        )
        .unwrap();
        g.set_clock(1, 0);
        g.resume(0).unwrap();
        assert!(g.tick(2_000));
        assert_eq!(g.result(), Some(GameResult::BlackWins));
        // a lone rook can mate: a loss
        let mut g = LiveGame::new(
            "4kr2/8/8/8/8/8/PPP5/4K3 w - - 0 1",
            Color::White,
            3,
            AssistLevel::Full,
        )
        .unwrap();
        g.set_clock(1, 0);
        g.resume(0).unwrap();
        assert!(g.tick(2_000));
        assert_eq!(g.result(), Some(GameResult::BlackWins));
        // a move made after the time ran out is not made
        let mut late = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        late.set_clock(1, 5);
        late.resume(0).unwrap();
        assert_eq!(late.play("e2e4", 1_500, 1_500), Err(PlayError::Over));
        assert!(late.moves.is_empty());
    }

    #[test]
    fn s10ad_7_a_timed_game_round_trips_through_its_pgn_with_both_clocks() {
        let mut g = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        g.set_clock(600, 5);
        g.resume(0).unwrap();
        // the PGN reader wants ten half-moves at least
        for (i, m) in [
            "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "e1g1", "f8e7",
        ]
        .iter()
        .enumerate()
        {
            let at = (i as u64 + 1) * 7_000;
            g.play(m, at, at).unwrap();
        }
        g.stop_clock(75_000);
        g.resign().unwrap();
        // a mate stops the clock by itself
        let mut mate = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        mate.set_clock(60, 0);
        mate.resume(0).unwrap();
        for m in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            mate.play(m, 1_000, 1_000).unwrap();
        }
        assert_eq!(mate.end(), Some(End::Checkmate));
        assert!(!mate.clock.as_ref().unwrap().running());
        let pgn = g.pgn("2026.11.25");
        assert!(pgn.contains("[TimeControl \"600+5\"]"), "{pgn}");
        assert!(
            pgn.contains("1. e4 {[%clk 0:09:58]} e5 {[%clk 0:09:58]}"),
            "{pgn}"
        );
        let parsed = crate::pgn::parse_games(&pgn)
            .remove(0)
            .expect("the PGN reader takes it");
        let clocks: Vec<Option<u32>> = parsed.plies.iter().map(|p| p.clock_ms).collect();
        let kept: Vec<Option<u32>> = g
            .clocks
            .iter()
            .map(|ms| u32::try_from(ms / 1000 * 1000).ok())
            .collect();
        assert_eq!(clocks, kept);
        let user = crate::model::UserId("local".into());
        let stored = g
            .to_stored(&user, "engine-1", OffsetDateTime::UNIX_EPOCH, "2026.11.25")
            .unwrap();
        assert_eq!(
            stored.plies.iter().map(|p| p.clock_ms).collect::<Vec<_>>(),
            g.clocks
                .iter()
                .map(|ms| u32::try_from(*ms).ok())
                .collect::<Vec<_>>()
        );
        assert_eq!(stored.details.speed, crate::details::Speed::Rapid);
        // without a clock the game is Unlimited
        let mut open = LiveGame::from_start(Color::White, 3, AssistLevel::Full);
        open.apply("e2e4").unwrap();
        open.resign().unwrap();
        let stored = open
            .to_stored(&user, "engine-2", OffsetDateTime::UNIX_EPOCH, "2026.11.25")
            .unwrap();
        assert!(stored.pgn.contains("[TimeControl \"-\"]"));
        assert_eq!(stored.details.speed, crate::details::Speed::Unlimited);
    }

    #[test]
    fn s10ad_8_a_pause_stops_both_clocks_and_a_saved_game_comes_back_paused() {
        let mut g = LiveGame::from_start(Color::Black, 3, AssistLevel::Full);
        g.set_clock(60, 0);
        g.resume(0).unwrap();
        g.play("e2e4", 2_000, 2_000).unwrap();
        g.pause(3_000).unwrap();
        assert!(g.paused());
        assert_eq!(g.play("e7e5", 4_000, 4_000), Err(PlayError::Paused));
        let back: LiveGame = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert!(back.paused());
        let mut back = back;
        back.resume(1_000_000).unwrap();
        back.play("e7e5", 1_004_000, 1_004_000).unwrap();
        let c = back.clock.as_ref().unwrap();
        assert_eq!((c.white_ms, c.black_ms), (58_000, 55_000));
    }

    // over random games with undos, no saved clock rises by more than the increment
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]
        #[test]
        fn s10ad_9_saved_clocks_never_rise_without_an_increment(
            increment in 0u32..4,
            steps in proptest::collection::vec((0usize..30, 0u64..3_000, 0u8..10), 1..60),
        ) {
            let mut g = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
            g.set_clock(600, increment);
            g.resume(0).unwrap();
            let mut now = 0;
            for (pick, spent, undo) in steps {
                now += spent;
                if undo == 0 {
                    g.tick(now);
                    // refused when there is nothing to take back
                    let _ = g.undo();
                    continue;
                }
                let legal = g.fen().legal_ucis();
                if g.end().is_some() || legal.is_empty() {
                    break;
                }
                g.play(&legal[pick % legal.len()], now, now).unwrap();
            }
            let step = u64::from(increment) * 1000;
            for (i, left) in g.clocks.iter().enumerate().skip(2) {
                let before = g.clocks[i - 2];
                proptest::prop_assert!(*left <= before + step, "{:?}", g.clocks);
            }
            proptest::prop_assert_eq!(g.clocks.len(), g.moves.len());
        }
    }

    #[test]
    fn s10l_6_a_drill_stops_at_a_hundred_half_moves_and_the_evaluation_decides_it() {
        // two kings shuffling with a pawn moved now and then, so neither draw rule ends it first
        let mut game = LiveGame::new(
            "4k3/8/8/8/8/8/PPPPPPPP/4K3 w - - 0 1",
            Color::White,
            16,
            AssistLevel::NoHelp,
        )
        .unwrap();
        game.drill = Some(DrillGoal {
            game: GameId(1),
            ply: 40,
            target: Outcome::Win,
            source: Default::default(),
            decided_by: Default::default(),
            decided: None,
            recorded: false,
            back_on: None,
            practice: false,
        });
        let mut at = 0usize;
        // bounded, so a move that is not made fails the test instead of looping
        for _ in 0..100 {
            assert!(!game.needs_verdict());
            let fen = game.fen();
            let legal = fen.legal_ucis();
            // the first move that keeps the game going
            let next = legal
                .iter()
                .cycle()
                .skip(at % legal.len())
                .take(legal.len())
                .find(|m| {
                    let mut probe = game.clone();
                    probe.apply(m).is_ok() && probe.end().is_none()
                })
                .cloned()
                .expect("a move that goes on");
            game.apply(&next).unwrap();
            at += 7;
        }
        assert_eq!(game.moves.len(), 100);
        assert!(game.needs_verdict());
        assert_eq!(game.end(), None);
        assert!(!game.my_turn());
        let next = game.fen().legal_ucis().remove(0);
        assert_eq!(game.apply(&next), Err(PlayError::Over));
        game.decide(Outcome::Draw, crate::endgames::VerdictSource::Tablebase);
        assert_eq!(
            game.drill.map(|d| d.decided_by),
            Some(crate::endgames::VerdictSource::Tablebase)
        );
        assert_eq!(game.end(), Some(End::MoveLimit));
        assert_eq!(game.result(), Some(GameResult::Draw));
        assert_eq!(game.my_outcome(), Some(Outcome::Draw));
        for (decided, result) in [
            (Outcome::Win, GameResult::WhiteWins),
            (Outcome::Loss, GameResult::BlackWins),
        ] {
            let mut other = game.clone();
            other.drill = other.drill.map(|d| DrillGoal {
                decided: Some(decided),
                ..d
            });
            assert_eq!(other.result(), Some(result));
        }
        // an ordinary game has no limit
        let mut plain = game.clone();
        plain.drill = None;
        assert!(!plain.needs_verdict());
        assert_eq!(plain.end(), None);
    }

    #[test]
    fn s10_b4_14_a_finished_game_does_not_pause_and_undo_gives_back_only_recorded_increments() {
        let mut game = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
        game.set_clock(60, 5);
        game.resume(0).unwrap();
        game.resign().unwrap();
        assert_eq!(game.pause(10), Err(PlayError::Over));

        let mut game = LiveGame::from_start(Color::White, 1, AssistLevel::Full);
        game.set_clock(60, 5);
        game.resume(0).unwrap();
        game.play("e2e4", 1_000, 1_000).unwrap();
        // a move with no clock record (as from a game saved before clocks)
        game.apply("e7e5").unwrap();
        let theirs = game.clock.as_ref().unwrap().black_ms;
        let mine = game.clock.as_ref().unwrap().white_ms;
        game.undo().unwrap();
        let clock = game.clock.as_ref().unwrap();
        assert_eq!(clock.black_ms, theirs, "no increment to take back");
        assert_eq!(clock.white_ms, mine - 5_000);
    }

    #[test]
    fn s10aw_4_a_position_that_is_over_says_why() {
        let note = |fen: &str| over_note(&Fen(fen.into()));
        let mate = "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3";
        assert!(note(mate).unwrap().contains("checkmate"));
        assert!(
            note("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1")
                .unwrap()
                .contains("stalemate")
        );
        assert!(
            note("7k/8/6K1/8/8/8/8/8 b - - 0 1")
                .unwrap()
                .contains("enough left")
        );
        assert_eq!(note(START_FEN), None);
    }
}
