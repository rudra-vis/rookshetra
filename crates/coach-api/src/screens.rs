//! The shapes behind the Step 8 screens (review, puzzles, due today, openings, dashboard) and the
//! conversions that build them from `coach-core` types. Pure: no I/O, no clock (callers pass
//! `today`).

use crate::{ApiError, GameSummary};
use coach_core::details::Origin;
use coach_core::grades::{Grade, accuracies, grade_game_with, mover_chance};
use coach_core::labels::{first_mover, judge_rows, mover};
use coach_core::material::{LineContext, material_facts};
use coach_core::model::{
    Color, Date, Eval, Fen, GameId, GameResult, MoveLabel, PlyEval, Puzzle, ReviewItem, StoredGame,
};
use coach_core::movefacts::{facts_graded, reason_counts};
use coach_core::movemap::move_sentence;
use coach_core::openings::OpeningRow as CoreOpeningRow;
use coach_core::winchance::{GradeThresholds, Thresholds};
use serde::{Deserialize, Serialize};

use ts_rs::TS;

/// `2026-11-17`, the way every date crosses the API.
pub fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

fn color_text(c: Color) -> String {
    match c {
        Color::White => "white".to_owned(),
        Color::Black => "black".to_owned(),
    }
}

fn label_text(l: MoveLabel) -> &'static str {
    match l {
        MoveLabel::Inaccuracy => "inaccuracy",
        MoveLabel::Mistake => "mistake",
        MoveLabel::Blunder => "blunder",
    }
}

/// One legal move of a position, in the two notations the UI needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LegalMove {
    pub uci: String,
    pub san: String,
}

/// Every legal move of `fen`, in UCI and SAN. Empty for a bad or finished position.
pub fn legal_moves(fen: &Fen) -> Vec<LegalMove> {
    fen.legal_ucis()
        .into_iter()
        .filter_map(|uci| {
            let san = fen.san_of(&uci)?;
            Some(LegalMove { uci, san })
        })
        .collect()
}

/// Where an Explore window starts (Step 10j): a position, the engine's line from it, the move the
/// game played and the side at the bottom. The desktop turns it into the window's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExploreStart {
    pub fen: String,
    /// The engine's line from `fen` in UCI; empty when the engine had nothing better to say.
    pub line: Vec<String>,
    /// The move the game played from `fen`, one click away in the window.
    pub played: Option<String>,
    /// `white` or `black`: whose side is at the bottom of the board.
    pub side: String,
    /// The window title, "Explore: vs Rival, move 22".
    pub title: String,
    /// The moves that led to `fen` in its game, so the window sees a repetition (Step 10am).
    pub history: Option<MoveHistory>,
    /// The place the window was opened from (`games` for a review, `play` for a game): it picks the
    /// window's soft colour (Step 10ax). Absent in an older caller.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub part: Option<String>,
}

/// One move of an Explore line: the move, its SAN and the position after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExploreStep {
    pub uci: String,
    pub san: String,
    pub fen: String,
}

/// Plays `ucis` one after the other from `fen`. Fails with `bad_position` for a position that
/// is not legal chess and `illegal_move` (naming the move) at the first move that cannot be played.
pub fn explore_steps(fen: &Fen, ucis: &[String]) -> Result<Vec<ExploreStep>, ApiError> {
    if !fen.is_legal_position() {
        return Err(ApiError::new(
            "bad_position",
            "That position is not a legal chess position.",
        ));
    }
    let mut at = fen.clone();
    let mut out = Vec::with_capacity(ucis.len());
    for uci in ucis {
        let (Some(san), Some(next)) = (at.san_of(uci), at.after_uci(uci)) else {
            return Err(ApiError::new(
                "illegal_move",
                format!("{uci} is not a legal move in that position."),
            ));
        };
        out.push(ExploreStep {
            uci: uci.clone(),
            san,
            fen: next.0.clone(),
        });
        at = next;
    }
    Ok(out)
}

/// How a new game against the engine starts (Step 10k).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayStart {
    /// The position to start from; `None` is the normal start.
    pub fen: Option<String>,
    /// `white`, `black` or `random`.
    pub color: String,
    /// 1 to 16 (`coach_core::levels`).
    pub level: u8,
    /// `full`, `coach`, `light`, `none` or `custom`; the last one used when `None` (Step 10af).
    #[serde(default)]
    pub assist: Option<String>,
    /// The helpers ticked for `custom` (`eval_bar`, `card`, `threats`, `hint`, `map`, `undo`).
    #[serde(default)]
    pub custom: Vec<String>,
    /// `unlimited` or "seconds+increment" ("600+5"); the last one used when `None` (Step 10ad).
    #[serde(default)]
    pub clock: Option<String>,
    /// The id of a book line to practise (`BookLineView.id`, Step 10ak); the game then starts
    /// from move 1.
    #[serde(default)]
    pub book_line: Option<String>,
    /// The engine's pace (Step 10ax): on with a clock and off without one when `None`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub pace: Option<bool>,
    /// Play from here (Step 10aw): the game `fen` was taken from, and the half-moves before it.
    #[serde(default)]
    #[ts(optional = nullable, type = "number | null")]
    pub from_game: Option<i64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub from_ply: Option<u32>,
}

/// One endgame drill of the list (Step 10l).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillView {
    #[ts(type = "number")]
    pub game_id: i64,
    /// The position before this ply of the game is where the drill starts.
    pub ply: u32,
    /// "vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)"
    pub text: String,
    /// The date of the game, `2026-11-24`.
    pub date: String,
    /// His side, `white` or `black`.
    pub color: String,
    /// His result was worse than the position deserved.
    pub spoiled: bool,
    pub due: bool,
    /// The day it comes back, once he has tried it.
    pub due_on: Option<String>,
    pub tries: u32,
    /// How many of the tries got the result the position deserved.
    pub converted: u32,
    /// Who he played in that game.
    pub opponent: String,
    /// The opening family of that game; empty when none is known.
    pub opening: String,
    /// The position the drill starts from.
    pub fen: String,
    /// The move number there.
    pub move_number: u32,
    /// `new`, `solved` (the last try got what the position deserved) or `wrong` (Step 10bf).
    pub state: String,
    /// When the last try ended, in unix seconds.
    #[ts(type = "number | null")]
    pub last_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillList {
    /// Spoiled first, the biggest gap first, then the rest, newest first.
    pub drills: Vec<DrillView>,
    pub due: u32,
    /// Games that reach an endgame but are not analysed yet.
    pub waiting: u32,
}

/// What starting a drill asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillStart {
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    /// `None` when not given.
    #[serde(default)]
    pub assist: Option<String>,
    #[serde(default)]
    pub custom: Vec<String>,
    /// `unlimited` when not given.
    #[serde(default)]
    pub clock: Option<String>,
}

/// The live game is a drill (Step 10l).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillState {
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    /// "The position was winning (engine estimate): win it."
    pub goal: String,
    /// Once the attempt is over and stored.
    pub outcome: Option<DrillOutcome>,
    /// The "Your task" card (Step 10aw).
    pub card: DrillCard,
    /// The move that led to the drill's first position, to mark before any move is made.
    pub last_move: Option<String>,
    /// The task as a heading: "You are winning. Finish it." (Step 10bs, with everything below).
    pub headline: String,
    /// The game it comes from: "vs loosepawn_rk, 13 Nov 2026".
    pub from: Option<String>,
    /// What each side has more of: "You have a rook more."
    pub balance: String,
    /// What let the result go in that game; the better move is named once the drill is over.
    pub wrong: Option<Sentence>,
    /// What to do in this position, at most three steps; empty without the card's help and once
    /// the drill is over.
    pub plan: Vec<Sentence>,
    /// How the position stands; `None` without the card's help and once the drill is over.
    pub standing: Option<DrillStanding>,
    /// The move of this drill that let the result go, while it is gone.
    pub slip: Option<DrillSlip>,
}

/// How a drill's position stands for the player (Step 10bs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillStanding {
    /// "Still winning", "Now it is level".
    pub words: String,
    /// The chance to win in percent, from the engine's score; `None` when the tables know the result.
    pub chance: Option<u8>,
    /// The drill's result is still to be had.
    pub holds: bool,
}

/// The own move that let a drill's result go, or how it went without one (Step 10bs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillSlip {
    pub said: Sentence,
    /// It can be tried again: `drill_back` takes the moves back to just before it.
    pub again: bool,
}

/// What the drill asks and how it ends, in words (Step 10aw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillCard {
    pub side: String,
    pub white: String,
    pub black: String,
    pub moves: String,
    pub ends: String,
    pub converted: String,
    /// "In your game you played Kd2 here and lost."
    pub then: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DrillOutcome {
    pub converted: bool,
    /// "You converted it. It comes back on 26 Nov 2026."
    pub text: String,
}

/// A book line to practise (Step 10ae). Names repeat ("Caro-Kann Defense" names 7 lines), so a
/// line is picked by its `id` (Step 10ak).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BookLineView {
    /// The line's moves in UCI joined by spaces: "e2e4 c7c6 d2d4".
    pub id: String,
    pub eco: String,
    pub name: String,
    /// The line's moves in SAN: ["e4", "c6", "d4"].
    pub moves: Vec<String>,
}

/// One of his most played openings, with the colour he played it with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OwnOpeningView {
    /// `white` or `black`.
    pub color: String,
    pub name: String,
    pub games: u32,
    /// The id of the line practised for it: the first line with that name (Step 10ak).
    pub line: String,
}

/// The book help of a game that practises a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BookView {
    /// The line chosen at the start.
    pub chosen: String,
    /// The deepest book name the game has reached, when it has one.
    pub reached: Option<String>,
    /// His book moves now, in SAN, with the squares they go to (empty when it is not his turn or
    /// the book has no move).
    pub moves: Vec<BookMoveView>,
    /// The chosen line's next move while the game follows the line and it is his turn: the one
    /// book dot on the board (Step 10ak). `None` off the line.
    pub next: Option<BookMoveView>,
    /// "You left the book here: book moves were Nf3, Nc3." once he has.
    pub left: Option<String>,
    /// The chosen line's moves in SAN from the start, for the card to list (Step 10ax).
    pub line: Vec<String>,
    /// How many half-moves of the game follow the line: the place in `line`. `None` off the line.
    pub at: Option<u32>,
    /// How many half-moves had been played when the book ended (the line played out, or he left it,
    /// or the book ran out): the card keeps "End of the line" or "You left the book" for his next
    /// move only (Step 10ba). `None` while the game is in the book.
    pub ended_at: Option<u32>,
}

/// One book move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BookMoveView {
    pub san: String,
    pub to: String,
}

/// The clocks of a timed game, as they stood when the state was made (Step 10ad).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ClockView {
    /// "600+5".
    pub control: String,
    #[ts(type = "number")]
    pub white_ms: u64,
    #[ts(type = "number")]
    pub black_ms: u64,
    /// `white` or `black` while that side's time runs; `None` when stopped.
    pub running: Option<String>,
    pub paused: bool,
}

/// One move of the game in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayMove {
    pub uci: String,
    pub san: String,
    /// "12." or "12..." in front of the move.
    pub number: String,
    /// True for the engine's moves.
    pub engine: bool,
    /// The position after this move, so an earlier position can be shown without asking again (Step 10ag).
    pub fen_after: String,
}

/// How a game against the engine ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayEnd {
    /// "Checkmate", "Stalemate", "Resignation", ... (`Termination::label`).
    pub by: String,
    /// `1-0`, `0-1` or `1/2-1/2`.
    pub result: String,
    /// `won`, `lost` or `drew`, from his side.
    pub you: String,
}

/// He is in check: his king's square and "You are in check from the rook on c1. Only your king can move."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct CheckView {
    pub square: String,
    pub text: String,
}

/// A piece of his that cannot move here, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StuckPiece {
    pub square: String,
    pub why: String,
}

/// The game in progress, or the one that has just ended and waits for Save or Discard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PlayState {
    pub fen: String,
    pub start_fen: String,
    /// `white` or `black`: his side, at the bottom of the board.
    pub my_color: String,
    pub level: u8,
    /// "Level 3" or "Level 9 (Stockfish 1320)".
    pub level_label: String,
    /// Easy, Mid and Best: the level and what plays it, "Mid · Natural" (Steps 10as, 10bp).
    /// `None` for a Stockfish level and for a game that kept no engine.
    pub played_with: Option<String>,
    /// The bot that plays it by its clock, "Rapid bot" (Step 10bh); `None` when `played_with` is,
    /// and for a game from before there was one for each speed.
    pub bot: Option<String>,
    /// The engine's pace (Step 10ax): `Some(true)` when it takes as long as its opponents did,
    /// `Some(false)` when it answers at once, `None` for a level that has no pace (Stockfish, a drill).
    pub pace: Option<bool>,
    /// The assist level: `full`, `coach`, `light`, `none` or `custom` (Step 10af).
    pub mode: String,
    /// The helpers that may be used now: the level's, or all of them once the game is over.
    pub helpers: Vec<String>,
    /// Hints asked for and moves taken back.
    pub hints: u32,
    pub undos: u32,
    /// True when there is a move of his to take back.
    pub can_undo: bool,
    /// True while he is in check (Show threats is not offered then).
    pub in_check: bool,
    /// The check he stands in, in words, with his king's square (Step 10bs). A rule and no advice, so
    /// every level has it; it stays when the check is mate.
    pub check: Option<CheckView>,
    /// His pieces that have no legal move, and why: said when he tries one (Step 10bs).
    pub stuck: Vec<StuckPiece>,
    /// True until his first move: the level can still be changed.
    pub level_open: bool,
    /// The score of the position, for the eval bar; `None` without that helper or before it is known.
    pub eval: Option<EvalPoint>,
    /// The grade and words of his last move; `None` without that helper or before it is known.
    pub card: Option<PlayCard>,
    /// `None` in an unlimited game.
    pub clock: Option<ClockView>,
    /// `None` without a book line, or in a level that leaves out the book help.
    pub book: Option<BookView>,
    /// Set when the game is an endgame drill.
    pub drill: Option<DrillState>,
    pub moves: Vec<PlayMove>,
    /// His legal moves; empty when it is not his turn or the game is over.
    pub legal: Vec<LegalMove>,
    pub my_turn: bool,
    /// Set once the game is over.
    pub ended: Option<PlayEnd>,
    /// The square pair of the engine's last move, for the board.
    pub last_engine_move: Option<String>,
    /// Set when the engine could not answer (its program is missing or died); `play_engine_move` tries again.
    pub problem: Option<String>,
}

/// The 10z card for his last move in the game in progress (Step 10af).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayCard {
    /// "4." or "4..." in front of the move.
    pub number: String,
    pub san: String,
    pub grade: ReviewGrade,
    pub words: String,
    pub fact: Option<String>,
    /// The same sentence by sentence, each with what it means on the board (Step 10bq).
    pub said: Vec<Sentence>,
}

/// The endgame tablebase files on this computer (Step 10al).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TablebaseStatus {
    /// Files here at their full size, of `total_files`.
    pub files: u32,
    pub total_files: u32,
    #[ts(type = "number")]
    pub bytes: u64,
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub downloading: bool,
    /// Why the last download stopped, when it failed.
    pub error: Option<String>,
}

/// The arrow Show threats draws: what the opponent threatens, when it threatens something
/// (Step 10al; without a threat there is none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayThreat {
    pub from: String,
    pub to: String,
}

/// A hint: the piece to move, and on the second click the square to move it to (Step 10af).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayHint {
    pub from: String,
    pub to: Option<String>,
    /// Hints counted in this game.
    pub hints: u32,
}

/// How many pieces of each side cover one square (Step 10ah).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SquareCountView {
    pub square: String,
    pub mine: u8,
    pub theirs: u8,
}

/// One of his pieces that can be taken for a gain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ThreatenedView {
    pub square: String,
    /// "knight", "bishop", ...
    pub piece: String,
}

/// A legal move after which nothing of his can be taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SquareFixView {
    pub uci: String,
    pub from: String,
    pub to: String,
    /// `move_away`, `defend` or `block`.
    pub kind: String,
    /// "Moves the bishop to safety", "Defends the knight", "Blocks the attack".
    pub words: String,
}

/// Whether a legal move leaves the moved piece safe where it lands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MoveSafetyView {
    pub uci: String,
    pub safe: bool,
}

/// The Square control layer of a position, from one side (Step 10ah).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SquareControl {
    pub squares: Vec<SquareCountView>,
    pub threatened: Vec<ThreatenedView>,
    pub fixes: Vec<SquareFixView>,
    pub moves: Vec<MoveSafetyView>,
}

/// The layer of `fen` seen from `side`; `None` when the position is not legal.
pub fn square_control_view(fen: &Fen, side: Color) -> Option<SquareControl> {
    let found = coach_core::control::square_control(fen, side)?;
    Some(SquareControl {
        squares: found
            .squares
            .into_iter()
            .map(|s| SquareCountView {
                square: s.square.to_string(),
                mine: s.mine,
                theirs: s.theirs,
            })
            .collect(),
        threatened: found
            .threatened
            .into_iter()
            .map(|t| ThreatenedView {
                square: t.square.to_string(),
                piece: coach_core::explain::words::role_name(t.piece).to_owned(),
            })
            .collect(),
        fixes: found
            .fixes
            .into_iter()
            .map(|f| SquareFixView {
                uci: f.uci,
                from: f.from.to_string(),
                to: f.to.to_string(),
                kind: f.kind.as_str().to_owned(),
                words: f.words,
            })
            .collect(),
        moves: found
            .moves
            .into_iter()
            .map(|m| MoveSafetyView {
                uci: m.uci,
                safe: m.safe,
            })
            .collect(),
    })
}

/// One level of the picker: its stored number, its name and the one plain line saying what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LevelChoice {
    pub level: u8,
    pub label: String,
    pub about: String,
}

/// The level the new-game panel marks, the levels it offers and whether three wins in a row at a
/// level offer the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlaySuggestion {
    pub level: u8,
    pub label: String,
    /// The levels a new game can have, weakest first (Step 10aj).
    pub levels: Vec<LevelChoice>,
    /// His latest own rating. The suggested level reads it only while his profile is the shipped one.
    pub rating: Option<u16>,
    /// Set after three wins in a row at one level: the level that wins offers.
    pub next_after_wins: Option<u8>,
    /// The name of that level.
    pub next_label: Option<String>,
    /// The assist level used last (`full` the first time) and the ticks of the last Custom game.
    pub assist: String,
    pub custom: Vec<String>,
    /// The time control used last (30 minutes the first time).
    pub clock: String,
    /// His score against each of the four opponents of the menu, in its order (Step 10ax).
    pub records: Vec<OpponentRecordView>,
}

/// What he has scored against one opponent: Easy, Mid, Best or Stockfish (all its strengths together).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OpponentRecordView {
    /// `easy`, `mid`, `best` or `stockfish`.
    pub opponent: String,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    /// The latest game against it; `None` before the first one.
    pub last: Option<LastGameView>,
}

/// The latest game against an opponent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LastGameView {
    /// `won`, `drawn` or `lost`, for him.
    pub outcome: String,
    /// The level it was played at: "Mid", "Stockfish 1320".
    pub label: String,
    /// Unix seconds, UTC.
    #[ts(type = "number")]
    pub played_at: i64,
}

/// How a Remake is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RemakeView {
    /// `idle`, `running`, `done` or `failed`.
    pub state: String,
    pub done: u32,
    pub total: u32,
    /// Positions searched now (the rest were saved before).
    pub searched: u32,
    /// What went wrong, or a line about what was made.
    pub message: Option<String>,
    /// The bot it makes or made: `bullet`, `blitz`, `rapid`, `classical` or `mixed` (Step 10bh).
    pub speed: Option<String>,
}

/// One bot of the Bot window (Step 10bh): whether it is made, and who plays its speed when it is not (Step 10bp).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BotLine {
    /// `bullet`, `blitz`, `rapid`, `classical` or `mixed`.
    pub speed: String,
    /// "Rapid".
    pub name: String,
    /// It is made and plays its own speed.
    pub ready: bool,
    /// "From your last 100 games, 23 Dec 2026", or "8 of 100 games" while it is not made.
    pub text: String,
    /// "Rapid bot plays instead", while it is not ready.
    pub instead: Option<String>,
    /// "Make it" or "Make again" when it can be made and there is a reason to.
    pub button: Option<String>,
}

/// Which bot plays a game of one speed, as the Play page says it before Start (Step 10bh).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ClockPlays {
    /// `bullet`, `blitz`, `rapid`, `classical`, or `none` for a game without a clock.
    pub speed: String,
    pub text: String,
}

/// Whose opponents Easy, Mid and Best play like, for the engine Settings picks, and the Remake
/// button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HumanStatus {
    /// The profile is the player's own, built from their last analysed games.
    pub own: bool,
    /// The bots by speed; empty for the engine of Step 10aj, which has one profile.
    pub bots: Vec<BotLine>,
    /// Who plays each speed, for the line under the picked clock; empty for 10aj.
    pub plays: Vec<ClockPlays>,
    /// What else there is to say, or nothing: the rating band of Natural (One pick + habits); for 10aj, whose
    /// games the levels come from.
    pub note: String,
    /// Their analysed own games, counted no further than `needed`.
    pub games: u32,
    /// The analysed games a profile of the chosen engine needs (100; 10aj: 50).
    pub needed: u32,
    /// The profile was built with other grade rules or move facts than this version has.
    pub outdated: bool,
    /// There are enough games to make one.
    pub can_remake: bool,
    pub remake: RemakeView,
}

/// The moves that led to a position (Step 10am): `start` and then `moves` in UCI. With them the
/// engine can see a repetition. They count only when they end at the position asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MoveHistory {
    pub start: String,
    pub moves: Vec<String>,
}

/// Where a move map is asked for inside a game: the position before `ply` of game `game_id`.
/// With it the map knows what the opponent's last move was (for the Miss rule). Without it the
/// position stands alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MapContext {
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
}

/// One candidate move of a move map and the grade it would get.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MapMoveView {
    pub uci: String,
    pub san: String,
    pub grade: ReviewGrade,
    /// Win-chance points the move gives up (negative: it gains); shown on hover only.
    pub drop_points: f64,
    /// The mover's win chance, 0 to 100, on the best line and after this move; hover only.
    pub chance_before: f64,
    pub chance_after: f64,
    /// The sentence without the grade's name: "The best move keeps 56%, this one 50% (-5.9)." or
    /// "It keeps 56%." for the best moves, plus "It loses about a knight." when material goes.
    /// The screen puts the grade's name in front.
    pub words: String,
    /// What the move does and the answer the engine expects, from the facts on the board
    /// (Step 10z): "Nxe5 takes the knight on e5; White's best answer: Qxe5, taking the knight."
    /// `None` when there is nothing worth saying.
    pub fact: Option<String>,
    /// The same sentence by sentence, each with what it means on the board (Step 10bq).
    pub said: Vec<Sentence>,
    /// Why a weak move is not the one, told to the player who tried it in a lesson (Step 10br): what it
    /// costs, never the better move. `None` for a move that is not weak.
    pub why_not: Option<String>,
}

/// Every legal move of a position with its would-be grade, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MoveMapView {
    pub fen: String,
    /// The search depth these grades come from.
    pub depth: u8,
    /// True when the map came from the saved ones (no search ran).
    pub cached: bool,
    pub moves: Vec<MapMoveView>,
}

/// Builds the map for the screen from the stored search lines.
pub fn move_map_view(
    fen: &Fen,
    lines: &[coach_core::model::MapLine],
    opponent: Option<&coach_core::movemap::OpponentMove>,
    in_book: bool,
    t: &GradeThresholds,
    depth: u8,
    cached: bool,
) -> MoveMapView {
    let moves = coach_core::movemap::grade_map(fen, lines, opponent, in_book, t)
        .into_iter()
        .filter_map(|m| {
            let san = fen.san_of(&m.uci)?;
            // a weak move says why it is weak, next to the engine's line of the position (10bq)
            let best = lines
                .first()
                .filter(|_| is_mistake_grade(m.grade))
                .map(|l| l.pv.as_slice());
            let line = lines.iter().find(|l| l.uci == m.uci);
            let why_not = line.zip(best).map(|(l, best)| {
                coach_core::explain::why_not(fen, &l.pv, best, (m.before, m.after), m.material_lost)
            });
            let said: Vec<Sentence> = line
                .map(|l| coach_core::explain::map_said(fen, &l.pv, l.eval, best))
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect();
            Some(MapMoveView {
                fact: joined(&said),
                said,
                why_not,
                words: coach_core::movemap::sentence_body(
                    m.grade,
                    m.before,
                    m.after,
                    m.material_lost,
                ),
                uci: m.uci,
                san,
                grade: m.grade.into(),
                drop_points: m.drop,
                chance_before: m.before,
                chance_after: m.after,
            })
        })
        .collect();
    MoveMapView {
        fen: fen.0.clone(),
        depth,
        cached,
        moves,
    }
}

/// The ten move grades, best first. A mirror of `coach_core::grades::Grade`: coach-core may not
/// use ts-rs (the layer check), so the API crate carries the TypeScript-generating copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ReviewGrade {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

impl From<Grade> for ReviewGrade {
    fn from(g: Grade) -> Self {
        match g {
            Grade::Brilliant => ReviewGrade::Brilliant,
            Grade::Great => ReviewGrade::Great,
            Grade::Best => ReviewGrade::Best,
            Grade::Excellent => ReviewGrade::Excellent,
            Grade::Good => ReviewGrade::Good,
            Grade::Book => ReviewGrade::Book,
            Grade::Inaccuracy => ReviewGrade::Inaccuracy,
            Grade::Mistake => ReviewGrade::Mistake,
            Grade::Miss => ReviewGrade::Miss,
            Grade::Blunder => ReviewGrade::Blunder,
        }
    }
}

/// Each side's accuracy over the game, 0 to 100; `None` until the game is analysed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct ReviewAccuracy {
    pub white: Option<f64>,
    pub black: Option<f64>,
}

/// One move of a game under review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ReviewMove {
    /// Index of the move; the position before it has the same index.
    pub ply: u32,
    /// Move number as players count it (`12` for White's and Black's 12th move).
    pub number: u32,
    pub color: String,
    pub san: String,
    pub uci: String,
    pub fen_before: String,
    pub fen_after: String,
    /// True for the user's own moves; only those are labelled.
    pub mine: bool,
    /// `inaccuracy`, `mistake` or `blunder`.
    pub label: Option<String>,
    /// The label in plain words with what was better, for example "Mistake. Better was Nf3 (wins about a pawn)."
    pub words: Option<String>,
    /// The sentence for the move's grade, the same one the move map shows on hover: "Good. The
    /// best move keeps 56%, this one 50% (-5.9)." A Better-was part is added for mistake grades.
    /// `None` until the game is analysed.
    pub sentence: Option<String>,
    pub better_san: Option<String>,
    /// Win-chance points the move gave up; shown on hover only.
    pub drop_points: Option<f64>,
    /// The move's grade, for either side; `None` until the game is analysed.
    pub grade: Option<ReviewGrade>,
    /// The engine's better move, for every Inaccuracy, Mistake, Miss and Blunder of either side.
    pub better: Option<BetterMove>,
    /// The move's card, in plain words from facts on the board; `None` until the game is analysed.
    pub explanation: Option<MoveExplanation>,
    /// What the mover had left after the move, when the game has clocks (Step 10ad).
    pub clock_ms: Option<u32>,
    /// The mover's chance on the engine's best move over its chance on the next one, in points
    /// (Step 10bm); `None` without a second line, with one legal move or before analysis.
    pub gap: Option<f64>,
    /// Something looks free after this move (or after the better one, for a weak move) and the
    /// engine does not take it: `can_take` says why (Step 10bq).
    pub asks: bool,
    /// The line of a move that took something that was not free, where the card names a better
    /// move (Step 10bq).
    pub taken: Option<Trap>,
}

/// A position the board shows while a sentence is pointed at, with arrows (Step 10bq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardPicture {
    pub fen: String,
    /// The move that led to it, for the tinted squares.
    pub uci: Option<String>,
    pub arrows: Vec<PictureArrow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PictureArrow {
    pub from: String,
    pub to: String,
}

impl From<coach_core::show::Picture> for BoardPicture {
    fn from(p: coach_core::show::Picture) -> Self {
        Self {
            fen: p.fen.0,
            uci: p.uci,
            arrows: p
                .arrows
                .into_iter()
                .map(|(from, to)| PictureArrow {
                    from: from.to_string(),
                    to: to.to_string(),
                })
                .collect(),
        }
    }
}

/// A sentence about a move, and what it means on the board (Step 10bq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Sentence {
    pub text: String,
    pub show: Option<BoardPicture>,
    /// It names the better move: the card of a game in progress leaves it out.
    pub better: bool,
}

impl From<coach_core::explain::Said> for Sentence {
    fn from(s: coach_core::explain::Said) -> Self {
        Self {
            text: s.text,
            show: s.show.map(Into::into),
            better: s.better,
        }
    }
}

/// The sentences as one text; `None` when there are none.
pub fn joined(said: &[Sentence]) -> Option<String> {
    let texts: Vec<&str> = said.iter().map(|s| s.text.as_str()).collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}

/// A capture that looks free and is not, with its line (Step 10bq): "Can you take the knight? No:
/// fxe5 wins it, but then you lose a pawn and a rook."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Trap {
    /// Shown in bold: "Can you take the knight?", or "After fxe5" when it was played.
    pub lead: String,
    /// What follows it, with the space or comma before it.
    pub text: String,
    /// The position the line starts from, the move number there and the side to move.
    pub fen: String,
    pub number: u32,
    pub color: String,
    /// The move that leads to `fen` from the position before the card's move; `None` when the line
    /// starts from there itself.
    pub after: Option<String>,
    pub line_uci: Vec<String>,
    pub steps: Vec<LineStep>,
    /// The step that shows why, counted from 0.
    pub key: u32,
}

impl Trap {
    pub fn new(trap: coach_core::bait::Trap, after: Option<String>) -> Self {
        let color = if trap.fen.white_to_move() {
            Color::White
        } else {
            Color::Black
        };
        Self {
            lead: trap.lead,
            text: trap.text,
            number: fullmove(&trap.fen),
            color: color_text(color),
            fen: trap.fen.0,
            after,
            line_uci: trap.steps.iter().map(|s| s.uci.clone()).collect(),
            steps: trap.steps.into_iter().map(Into::into).collect(),
            key: u32::try_from(trap.key).unwrap_or(0),
        }
    }
}

/// The card under the board for one move (Step 10z, rewritten in Step 10av): lines in plain words
/// made only from facts the app can check on the board and the stored engine lines, in the order
/// they are shown. Since Step 10br its numbers are the chart's, for the user's side whoever moved
/// (White's in a study game).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MoveExplanation {
    /// "Blunder: a serious error".
    pub verdict: String,
    /// "You were losing, and you still are.", "You were winning. Now it is level.", or
    /// "Checkmate: you won."
    pub situation: String,
    /// "Your chance to win: 10% → 23%", or "stays 100%".
    pub chance: String,
    /// "score −5.9 → −3.3", as the eval bar has it.
    pub score: String,
    /// The two chances of `chance` in whole points, for the box beside the squares (Step 10bo).
    pub chance_before: u8,
    pub chance_after: u8,
    /// Said under the numbers of a move that is not weak: that the computer only saw further,
    /// "Still a forced mate, only slower." or "Lost either way."
    pub note: Option<String>,
    /// The main point: why the move was weak, or what a good move did.
    pub main: Option<String>,
    /// `main` says why the move was weak: "Why:" stands before it (Step 10br).
    pub why: bool,
    /// What `main` means, on the board (Step 10bq).
    pub main_show: Option<BoardPicture>,
    /// The moves `main` is about, when they are more than one: the board plays them (Step 10br).
    pub film: Option<Film>,
    /// For a weaker move, after "Better:": "Nf3. It brings the knight out. Best play goes on like
    /// this:"
    pub fix: Option<String>,
    /// For a move that is not weak and still lost 2 points or more: the engine's move and why it
    /// is a little better (Step 10bo).
    pub little: Option<LittleBetter>,
    /// No real change of win chance: the engine's own move, or under 2 points.
    pub calm: bool,
}

/// The moves behind a sentence, each with its position (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Film {
    /// They are the first moves of the better line, from the position before the move; else they
    /// follow the move that was played.
    pub better: bool,
    pub steps: Vec<LineStep>,
}

/// The better move of a small loss (Step 10bo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LittleBetter {
    pub uci: String,
    pub san: String,
    /// One reason, able to stand alone.
    pub why: String,
}

impl From<coach_core::explain::MoveExplanation> for MoveExplanation {
    fn from(c: coach_core::explain::MoveExplanation) -> Self {
        Self {
            verdict: c.verdict,
            situation: c.situation,
            chance: c.chance,
            score: c.score,
            chance_before: c.chance_before,
            chance_after: c.chance_after,
            note: c.note,
            main: c.main,
            why: c.why,
            main_show: c.main_show.map(Into::into),
            film: c.film.map(|f| Film {
                better: f.better,
                steps: f.steps.into_iter().map(Into::into).collect(),
            }),
            fix: c.fix,
            little: c.little.map(|l| LittleBetter {
                uci: l.uci,
                san: l.san,
                why: l.why,
            }),
            calm: c.calm,
        }
    }
}

/// What the engine would have played instead, for the arrow and the engine line (Step 10c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BetterMove {
    /// The move in UCI notation (`d2d4`), for the arrow.
    pub uci: String,
    pub san: String,
    /// The engine's line from the position in UCI, starting with `uci`, for an Explore window
    /// (Step 10j): its first `LINE_MOVES` moves, or as many as the card is about, a forced mate to
    /// its end (Step 10br).
    pub line_uci: Vec<String>,
    /// Its first `LINE_MOVES` moves, each with what it does.
    pub steps: Vec<LineStep>,
    /// The line goes on after `steps` and ends in checkmate: "See the whole mate in Explore".
    pub mate: bool,
}

/// One move of the engine's line (Step 10bl).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LineStep {
    pub san: String,
    pub uci: String,
    /// The position after it, so the board can show it.
    pub fen: String,
    /// "takes space in the centre.", when the board says so.
    pub does: Option<String>,
}

impl From<coach_core::route::Step> for LineStep {
    fn from(s: coach_core::route::Step) -> Self {
        Self {
            san: s.san,
            uci: s.uci,
            fen: s.fen.0,
            does: s.does,
        }
    }
}

/// How many moves of the engine line a review shows.
pub const LINE_MOVES: usize = coach_core::explain::SHOWN;

/// One point of the eval graph: the position before move `ply` (the last one is the final position).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EvalPoint {
    pub ply: u32,
    /// White's chance to win, 0 to 100.
    pub white_chance: f64,
    /// The engine score in numbers, for hover only.
    pub hover: String,
    /// The score as the eval bar prints it, from White's view: "+0.3", "-10.0", "M3" (White mates
    /// in 3) or "-M2" (Black mates in 2). Step 10y.
    pub score: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LabelCounts {
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub blunders: u32,
}

/// How many of the user's weak moves in a game had one reason (Step 10an).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ReasonCount {
    /// The reason's stored name ("hung_piece").
    pub reason: String,
    /// The words shown ("Hung a piece").
    pub label: String,
    pub count: u32,
}

/// The loser's move after which they never got back to an even game (Step 10an).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TurningPoint {
    pub ply: u32,
    /// The move number as printed in the move list.
    pub number: u32,
    /// "white" or "black": who made it.
    pub color: String,
    pub san: String,
    /// The side that made it stood at 50% or more just before it (Step 10bl): only then had it
    /// been doing well until that move.
    pub was_level: bool,
}

/// The game a game was played from (Step 10aw): "Played from move N of <game, date>".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FromGame {
    #[ts(type = "number")]
    pub game_id: i64,
    /// Half-moves before the position; the review opens there.
    pub ply: u32,
    /// The number of the move that led to the position; 0 at the start.
    pub move_number: u32,
    /// "white vs black"
    pub game: String,
    pub date: String,
}

/// One game played from a position of the game being reviewed (Step 10aw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlayedFromRow {
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    pub move_number: u32,
    /// "white" or "black": his side in that game.
    pub side: String,
    pub level_label: String,
    /// "you won", "you drew", "you lost" or "not finished".
    pub outcome: String,
    pub date: String,
}

/// A whole game, ready to step through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct GameReview {
    pub game: GameSummary,
    /// For a saved book practice game: "Left the book at move 3; book moves were ..." (Step 10ae).
    pub book_note: Option<String>,
    /// For a saved game against Easy, Mid or Best: the level and what played it (Step 10as).
    pub played_with: Option<String>,
    /// The game this one was played from (Step 10aw).
    pub from: Option<FromGame>,
    /// The games played from positions of this one, in move order (Step 10aw).
    pub played_from: Vec<PlayedFromRow>,
    /// Why nothing can be played from the last position (mate, stalemate).
    pub final_note: Option<String>,
    /// False until every position has an engine score.
    pub analysed: bool,
    pub start_fen: String,
    pub moves: Vec<ReviewMove>,
    pub graph: Vec<EvalPoint>,
    pub counts: LabelCounts,
    /// Both players' accuracy (Step 10a).
    pub accuracy: ReviewAccuracy,
    /// While the game waits in the analysis queue: how many games the queue reaches first.
    /// `None` once analysed (and wherever the caller does not know the queue).
    pub queue_ahead: Option<u32>,
    /// The game has a star (Step 10br).
    pub starred: bool,
    /// Why the user's weak moves went wrong, one entry per reason that happened (empty: no weak
    /// move). `None` until analysed, for a study game and when the user's side is not known.
    pub why: Option<Vec<ReasonCount>>,
    /// `None` until analysed, for a draw, and when the loser was never at 50% or better.
    pub turning_point: Option<TurningPoint>,
}

fn mover_view(color: Color, white_view: Eval) -> Eval {
    match color {
        Color::White => white_view,
        Color::Black => white_view.flip(),
    }
}

fn pawns(cp: i32) -> f64 {
    f64::from(cp) / 100.0
}

/// What the better move would have changed, in words, from the mover's view (`before` is the
/// score after the best move, `after` the score after the move played).
pub fn swing_words(before: Eval, after: Eval) -> String {
    match (before, after) {
        (Eval::Mate(n), _) if n > 0 && !matches!(after, Eval::Mate(m) if m > 0) => {
            "keeps a forced checkmate".to_owned()
        }
        (_, Eval::Mate(m)) if m <= 0 => "avoids being checkmated".to_owned(),
        (_, Eval::Mate(m)) if m > 0 => "keeps a small edge".to_owned(),
        (Eval::Cp(b), Eval::Cp(a)) => {
            let d = pawns(b - a);
            if d < 0.5 {
                "keeps a small edge".to_owned()
            } else if d < 1.5 {
                "wins about a pawn".to_owned()
            } else if d < 2.5 {
                "wins about two pawns".to_owned()
            } else if d < 4.5 {
                "wins a piece".to_owned()
            } else {
                "wins by a lot".to_owned()
            }
        }
        _ => "keeps a small edge".to_owned(),
    }
}

/// The eval as numbers, from White's view, for hover text.
pub fn eval_hover(e: Eval) -> String {
    match e {
        Eval::Cp(cp) => format!("{:+.2} (White's view)", pawns(cp)),
        Eval::Mate(n) if n > 0 => format!("White mates in {n}"),
        Eval::Mate(0) => "checkmate".to_owned(),
        Eval::Mate(n) => format!("Black mates in {}", -i32::from(n)),
    }
}

/// The eval bar's point for a score from White's view.
pub fn eval_point(ply: u32, white: Eval) -> EvalPoint {
    EvalPoint {
        ply,
        // a forced mate is 100, as on the move's card: the graph and the box said 98 (Step 10bo)
        white_chance: mover_chance(Color::White, white),
        hover: eval_hover(white),
        score: eval_label(white),
    }
}

/// The score for the eval bar, from White's view: pawns with one decimal, or the mate.
pub fn eval_label(e: Eval) -> String {
    match e {
        Eval::Cp(cp) => format!("{:+.1}", pawns(cp)),
        Eval::Mate(n) if n > 0 => format!("M{n}"),
        Eval::Mate(n) => format!("-M{}", -i32::from(n)),
    }
}

fn sentence(name: &str, better: Option<&str>, swing: &str) -> String {
    let head = format!("{}{}.", name[..1].to_uppercase(), &name[1..]);
    match better {
        Some(b) => format!("{head} Better was {b} ({swing})."),
        None => head,
    }
}

/// The grades the review draws an arrow and a "Better was" sentence for.
fn is_mistake_grade(g: Grade) -> bool {
    matches!(
        g,
        Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
    )
}

fn grade_name(g: Grade) -> &'static str {
    match g {
        Grade::Brilliant => "brilliant",
        Grade::Great => "great",
        Grade::Best => "best",
        Grade::Excellent => "excellent",
        Grade::Good => "good",
        Grade::Book => "book",
        Grade::Inaccuracy => "inaccuracy",
        Grade::Mistake => "mistake",
        Grade::Miss => "miss",
        Grade::Blunder => "blunder",
    }
}

/// The engine's first choice at `row` and its line, when it differs from the move that was played.
/// `about`: how many moves of it the card's sentence is about. `None` when the engine named no move.
fn better_move(
    fen: &Fen,
    row: &PlyEval,
    played: &str,
    me: Option<Color>,
    about: usize,
) -> Option<BetterMove> {
    let uci = row.best_uci.as_deref().filter(|u| *u != played)?;
    let san = fen.san_of(uci)?;
    // the stored line starts with the best move; if it does not, show just the move
    let line = if row.pv.first().map(String::as_str) == Some(uci) {
        row.pv.clone()
    } else {
        vec![uci.to_owned()]
    };
    let mate = line.len() > LINE_MOVES && coach_core::show::line_mates(fen, &line);
    let upto = if mate {
        line.len()
    } else {
        LINE_MOVES.max(about)
    };
    // only as far as its moves can be played
    let mut at = fen.clone();
    let mut line_uci = Vec::new();
    for m in line.into_iter().take(upto) {
        let Some(next) = at.after_uci(&m) else {
            break;
        };
        line_uci.push(m);
        at = next;
    }
    let shown = &line_uci[..line_uci.len().min(LINE_MOVES)];
    let steps = coach_core::bait::steps(fen, shown, me)
        .into_iter()
        .map(Into::into)
        .collect();
    Some(BetterMove {
        uci: uci.to_owned(),
        san,
        line_uci,
        steps,
        mate,
    })
}

impl GameReview {
    /// The review of `game`. Labels come from `judge_rows`, the same function behind
    /// `coach report`, with the same thresholds, so the two cannot disagree.
    pub fn build(
        id: GameId,
        game: &StoredGame,
        evals: &[PlyEval],
        thresholds: &Thresholds,
    ) -> Self {
        let analysed = !game.plies.is_empty() && evals.len() == game.plies.len() + 1;
        let first = first_mover(&game.plies);
        let judgements = if analysed {
            judge_rows(evals, &game.plies, first, game.my_color, thresholds)
        } else {
            Vec::new()
        };
        // grades for both sides, from the same labels, with the runner-up each row stored (the
        // same call the analysis made when it saved the grades, so the two cannot differ)
        let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
        let grade_thresholds = GradeThresholds {
            labels: *thresholds,
            ..GradeThresholds::default()
        };
        let graded = if analysed {
            grade_game_with(evals, &game.plies, first, &seconds, &grade_thresholds)
        } else {
            Vec::new()
        };
        // the move facts (Step 10an), from the same grades the analysis saved them from
        let facts = if analysed {
            facts_graded(evals, game, &graded).unwrap_or_default()
        } else {
            Vec::new()
        };
        // the cards (Step 10av): their main point is the move's stored reason
        let cards = if analysed {
            coach_core::explain::explain_game(evals, &game.plies, &graded, &facts, game.my_color)
        } else {
            Vec::new()
        };
        // a study game is nobody's: it never counts, so it has no reasons of the user's
        let mine = game
            .my_color
            .filter(|_| !facts.is_empty() && game.details.origin != Origin::Study);
        let why = mine.map(|color| {
            reason_counts(&facts, first, color)
                .into_iter()
                .map(|(reason, count)| ReasonCount {
                    reason: reason.name().to_owned(),
                    label: reason.label().to_owned(),
                    count,
                })
                .collect()
        });
        let turning_point = facts.iter().find(|f| f.turning_point).and_then(|f| {
            let ply = game.plies.get(usize::try_from(f.ply).ok()?)?;
            let side = mover(first, f.ply);
            let before = evals.get(usize::try_from(f.ply).ok()?)?.eval;
            Some(TurningPoint {
                ply: f.ply,
                number: fullmove(&ply.fen_before),
                color: color_text(side),
                san: ply.san.clone(),
                was_level: coach_core::grades::mover_chance(side, before) >= 50.0,
            })
        });
        let mut counts = LabelCounts::default();
        let moves: Vec<ReviewMove> = game
            .plies
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let ply = u32::try_from(i).unwrap_or(u32::MAX);
                let color = mover(first, ply);
                let judged = judgements.iter().find(|j| j.ply == ply);
                let label = judged.and_then(|j| j.label);
                match label {
                    Some(MoveLabel::Inaccuracy) => counts.inaccuracies += 1,
                    Some(MoveLabel::Mistake) => counts.mistakes += 1,
                    Some(MoveLabel::Blunder) => counts.blunders += 1,
                    None => {}
                }
                let card = cards.get(i).and_then(Option::as_ref);
                // under two points no other move is named as better, beside the card either (10bl)
                let small = card.is_some_and(|c| c.small);
                let about = card
                    .and_then(|c| c.film.as_ref())
                    .filter(|f| f.better)
                    .map_or(0, |f| f.steps.len());
                let row = evals.get(i).filter(|_| analysed);
                let other = row.filter(|_| !small);
                let better_san = label
                    .and(other)
                    .and_then(|r| r.best_uci.as_deref())
                    .and_then(|u| p.fen_before.san_of(u));
                let grade = graded.get(i).map(|g| g.grade);
                let better = grade
                    .filter(|g| is_mistake_grade(*g))
                    .and(other)
                    .and_then(|r| better_move(&p.fen_before, r, &p.uci, game.my_color, about));
                let mine = game.my_color == Some(color);
                let asks = grade.is_some()
                    && !coach_core::bait::questions(evals, &game.plies, i, better.is_some(), mine)
                        .is_empty();
                // a book move is not graded weak, but its card names a better move all the same
                let better_named = better.is_some() || card.is_some_and(|c| c.little.is_some());
                let taken = match (row, evals.get(i + 1)) {
                    (Some(before), Some(after)) if better_named => coach_core::bait::taken(
                        &p.fen_before,
                        &p.uci,
                        &after.pv,
                        &before.pv,
                        game.my_color,
                    )
                    .map(|t| Trap::new(t, None)),
                    _ => None,
                };
                // the sentence names the shown grade when it is a mistake grade (a Miss says "Miss",
                // not its label), for either side; a user's labelled move that shows as Book keeps
                // the sentence of its label
                let name = match grade.filter(|g| is_mistake_grade(*g)) {
                    Some(g) => Some(grade_name(g)),
                    None => label.map(label_text),
                };
                let words = name.map(|n| {
                    let swing = match (row, evals.get(i + 1)) {
                        (Some(before), Some(after)) => swing_words(
                            mover_view(color, before.eval),
                            mover_view(color, after.eval),
                        ),
                        _ => "keeps a small edge".to_owned(),
                    };
                    let shown = better
                        .as_ref()
                        .map(|b| b.san.as_str())
                        .or(better_san.as_deref());
                    sentence(n, shown, &swing)
                });
                let sentence = match (grade, row, evals.get(i + 1)) {
                    (Some(g), Some(before), Some(after)) => {
                        let lost = material_facts(&LineContext {
                            fen_before: &p.fen_before,
                            played: &p.uci,
                            best_line: &before.pv,
                            played_rest: &after.pv,
                            last: None,
                            plies: grade_thresholds.line_plies,
                        })
                        .behind();
                        // the numbers are the grade's own: before is the best line, after is
                        // before minus the drop the grade was made from, so the note, the chip's
                        // hover and the grade always agree
                        let best = mover_chance(color, before.eval);
                        let drop = graded.get(i).map_or(0.0, |m| m.drop);
                        // a move of yours that shows as Book but has a label underneath keeps the
                        // sentence of its label, as before (a Book move that lost 38 points reads
                        // "Blunder", not "Book")
                        let g = match (g, label) {
                            (Grade::Book, Some(MoveLabel::Inaccuracy)) => Grade::Inaccuracy,
                            (Grade::Book, Some(MoveLabel::Mistake)) => Grade::Mistake,
                            (Grade::Book, Some(MoveLabel::Blunder)) => Grade::Blunder,
                            _ => g,
                        };
                        let mut text = move_sentence(g, best, best - drop, lost);
                        if is_mistake_grade(g) {
                            let shown = better
                                .as_ref()
                                .map(|b| b.san.as_str())
                                .or(better_san.as_deref());
                            if let Some(b) = shown {
                                text.push_str(&format!(" Better was {b}."));
                            }
                        }
                        Some(text)
                    }
                    _ => None,
                };
                ReviewMove {
                    ply,
                    number: fullmove(&p.fen_before),
                    color: color_text(color),
                    clock_ms: p.clock_ms,
                    san: p.san.clone(),
                    uci: p.uci.clone(),
                    fen_before: p.fen_before.0.clone(),
                    fen_after: p
                        .fen_before
                        .after_uci(&p.uci)
                        .map_or_else(|| p.fen_before.0.clone(), |f| f.0),
                    mine: game.my_color == Some(color),
                    label: label.map(|l| label_text(l).to_owned()),
                    words,
                    sentence,
                    better_san,
                    drop_points: judged.filter(|j| j.label.is_some()).map(|j| j.drop),
                    grade: grade.map(Into::into),
                    better,
                    explanation: card.cloned().map(Into::into),
                    gap: facts.iter().find(|f| f.ply == ply).and_then(|f| f.gap),
                    asks,
                    taken,
                }
            })
            .collect();
        let graph = if analysed {
            evals.iter().map(|r| eval_point(r.ply, r.eval)).collect()
        } else {
            Vec::new()
        };
        Self {
            game: GameSummary::from_stored(id.0, game),
            book_note: None,
            played_with: None,
            from: None,
            played_from: Vec::new(),
            final_note: game
                .plies
                .last()
                .and_then(|p| p.fen_before.after_uci(&p.uci))
                .and_then(|f| coach_core::play::over_note(&f))
                .map(str::to_owned),
            analysed,
            start_fen: game.plies.first().map_or_else(
                || coach_core::model::START_FEN.to_owned(),
                |p| p.fen_before.0.clone(),
            ),
            moves,
            graph,
            counts,
            accuracy: {
                let a = accuracies(&graded);
                ReviewAccuracy {
                    white: a.white,
                    black: a.black,
                }
            },
            queue_ahead: None,
            starred: false,
            why,
            turning_point,
        }
    }
}

/// What the analysis job reports while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnalysisProgress {
    /// Asking the engine about the positions of game `game_id`.
    Analysing {
        #[ts(type = "number")]
        game_id: i64,
        done: u32,
        total: u32,
    },
    /// Looking for puzzles among your mistakes.
    FindingPuzzles {
        done: u32,
        total: u32,
    },
    Finished {
        summary: AnalysisSummary,
    },
    Failed {
        error: ApiError,
    },
}

/// Where the background analysis queue is (Step 10b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum QueueState {
    /// The engine is working through the games.
    Running,
    /// The user paused it; the engine is idle.
    Paused,
    /// Nothing to do: every game is analysed.
    Idle,
    /// The chess engine is missing or does not start.
    NoEngine,
}

/// The status line "Analysing 41 of 282 · about 2 h left": how many games are analysed with
/// Analysis v2, out of all of them, and what the queue is doing now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueueStatus {
    pub state: QueueState,
    /// Games analysed with Analysis v2.
    pub done: u32,
    /// All games.
    pub total: u32,
    /// The game being analysed now.
    #[ts(type = "number | null")]
    pub current_game: Option<i64>,
    /// Positions of the current game that are finished, and how many it has.
    pub game_done: u32,
    pub game_total: u32,
    /// Whole seconds left; `None` until the first game of this session is finished.
    pub seconds_left: Option<u32>,
    /// `seconds_left` in words: "about 2 h left".
    pub time_left: Option<String>,
    /// Games that failed in this run and wait for a retry (Step 10f).
    pub failed: u32,
    /// Study games (Step 10w) still waiting; they are analysed after every own game and are not
    /// part of `done` or `total`.
    pub study_waiting: u32,
    /// Games of yours older than the newest ones "Analyse on its own" takes (Step 10ba) that are not
    /// analysed. With that setting at "all" it is 0. `done` and `total` count the newest ones only.
    pub older: u32,
    /// How many games "Analyse more" would add now: the setting's number, or what is left of
    /// `older`, whichever is less; 0 when nothing is left.
    pub more: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnalysisSummary {
    #[ts(type = "number")]
    pub game_id: i64,
    pub positions: u32,
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub blunders: u32,
    pub puzzles_created: u32,
}

/// One puzzle with its place in the review schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleSummary {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    /// `White` or `Black`: who has to find the move.
    pub side: String,
    /// The day the review is due, `2026-11-17`.
    pub due: String,
    pub due_today: bool,
    /// Whether the puzzle has been answered at least once.
    pub tried: bool,
    /// Whether the last scheduled review was solved.
    pub solved: bool,
    /// `mistake`, `missed_win` or `punish` (Step 10n).
    pub kind: String,
    /// The theme keys of the puzzle (`fork`, `mate_in_2`, ...), for the hub's filters (Step 10o).
    /// The puzzle screen itself shows them only after the puzzle ends.
    pub themes: Vec<String>,
    /// `opening`, `middlegame` or `endgame`; empty when the game's facts are not built yet.
    pub phase: String,
    /// The opening family of the game ("Sicilian Defense"); empty when none is known.
    pub family: String,
    /// The weakness groups the puzzle's move falls in (`reason:silly`, `phase:endgame`, ...), for the
    /// hub's group filter (Step 10s); empty when the game's facts are not built yet.
    pub groups: Vec<String>,
    /// The position the puzzle starts from, for its small board (Step 10ax).
    pub fen: String,
    /// The opponent's move that led to it (`e2e4`), for the tint on the small board; `None` when
    /// the game cannot be read.
    pub last_move: Option<String>,
    /// Some scheduled answer of it was right (Step 10ax). Unlike `solved`, a later slip does not
    /// take it back.
    pub ever_solved: bool,
    /// `new` (never tried), `solved` or `wrong`: what the last try did (Step 10bf).
    pub state: String,
    /// The day of the last try, `2026-12-22`; `None` for a new one.
    pub last_day: Option<String>,
    /// When the last try ended, in unix seconds; `None` for a new one and for tries from before
    /// times were kept.
    #[ts(type = "number | null")]
    pub last_at: Option<i64>,
    /// How many tries are kept.
    pub tries: u32,
    /// Who he played in the game the puzzle is from; empty when the game cannot be read.
    pub opponent: String,
    /// When that game was played, in unix seconds, for "Newest game first" (Step 10bj); `None` when
    /// the game cannot be read.
    #[ts(type = "number | null")]
    pub played_at: Option<i64>,
}

/// What the hub's filters know about one puzzle: the themes of its ply, the phase and the
/// family of its game (Step 10o).
#[derive(Debug, Clone, Default)]
pub struct PuzzleFacts {
    pub themes: u8,
    pub phase: Option<coach_core::movefacts::Phase>,
    pub family: Option<String>,
    /// The weakness groups of the puzzle's move (Step 10s).
    pub groups: Vec<String>,
    /// The opponent's move that led to the position (Step 10ax).
    pub last_move: Option<String>,
    /// What the answer log says (Step 10ax); `None` before its first scheduled answer.
    pub answers: Option<coach_core::puzzles::AnswerFacts>,
    /// The other side of the game (Step 10bf); empty when the game cannot be read.
    pub opponent: String,
    /// When the game was played, in unix seconds (Step 10bj).
    pub played_at: Option<i64>,
    /// The tries so far (Step 10bf); `None` for a new puzzle.
    pub history: Option<coach_core::puzzles::History>,
}

/// One filter chip of the hub: a theme, a family or a phase with the puzzles that have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleChip {
    pub key: String,
    pub label: String,
    pub count: u32,
}

/// The hub's filter chips, only values at least one puzzle has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleFilters {
    pub themes: Vec<PuzzleChip>,
    pub families: Vec<PuzzleChip>,
    pub phases: Vec<PuzzleChip>,
    /// The weakness groups the puzzles fall in (Step 10s), the rule the Progress page counts with.
    pub groups: Vec<PuzzleChip>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleList {
    /// Today's date as the app sees it.
    pub today: String,
    /// Due first (oldest first), then the later ones in date order.
    pub puzzles: Vec<PuzzleSummary>,
    /// The hub's sections (Step 10n): answered before and due, oldest first.
    pub reviews_due: Vec<PuzzleSummary>,
    /// Never answered, mistake puzzles.
    pub new_puzzles: Vec<PuzzleSummary>,
    /// Never answered, missed wins.
    pub missed_wins: Vec<PuzzleSummary>,
    /// Never answered, Punish it puzzles (Step 10ap): find what the opponent missed.
    pub punish: Vec<PuzzleSummary>,
    /// Answered before and not due yet.
    pub later: u32,
    /// The ids "Next" walks: reviews due, then new and missed wins in turn.
    #[ts(type = "Array<number>")]
    pub order: Vec<i64>,
    /// Days in a row with at least one puzzle answered.
    pub streak: u32,
    /// Endgame drills due today (they live under Play).
    pub endgames_due: u32,
    /// The filter chips with their counts over every puzzle (Step 10o).
    pub filters: PuzzleFilters,
    /// The hub's numbers (Step 10ax).
    pub numbers: PuzzleNumbers,
    /// The mistakes his puzzles come from, each with how many are solved (Step 10ax).
    pub reasons: Vec<MistakeKind>,
}

/// How his puzzles are going, in numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleNumbers {
    /// Every puzzle he has.
    pub total: u32,
    /// How many have been answered right at some scheduled answer.
    pub solved: u32,
    /// Of the puzzles answered, the share right the first time; `None` before any answer.
    pub first_try_percent: Option<u32>,
}

/// One kind of mistake with how many of its puzzles are solved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MistakeKind {
    /// The weakness group, such as `reason:ignored_threat` (the hub's `?group=`).
    pub key: String,
    pub label: String,
    pub total: u32,
    pub solved: u32,
}

fn side_text(fen: &Fen) -> String {
    if fen.white_to_move() {
        "White"
    } else {
        "Black"
    }
    .to_owned()
}

/// A review item has been answered when it is not in its starting state.
fn tried(item: &ReviewItem) -> bool {
    !coach_core::puzzles::is_new(item)
}

impl PuzzleSummary {
    pub fn build(p: &Puzzle, item: &ReviewItem, today: Date) -> Self {
        Self {
            id: p.id.0,
            game_id: p.game.0,
            ply: p.ply,
            side: side_text(&p.fen),
            due: date_text(item.due),
            due_today: item.due <= today,
            tried: tried(item),
            solved: item.reps > 0,
            kind: p.kind.as_str().to_owned(),
            themes: Vec::new(),
            phase: String::new(),
            family: String::new(),
            groups: Vec::new(),
            fen: p.fen.0.clone(),
            last_move: None,
            ever_solved: false,
            state: "new".to_owned(),
            last_day: None,
            last_at: None,
            tries: 0,
            opponent: String::new(),
            played_at: None,
        }
    }

    /// The same puzzle with what the filters need to know.
    fn with_facts(mut self, facts: &PuzzleFacts) -> Self {
        self.themes = coach_core::themes::Themes(facts.themes)
            .keys()
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.phase = facts.phase.map(|p| p.name().to_owned()).unwrap_or_default();
        self.family = facts.family.clone().unwrap_or_default();
        self.groups = facts.groups.clone();
        self.last_move = facts.last_move.clone();
        self.ever_solved = facts.answers.is_some_and(|a| a.solved);
        self.opponent = facts.opponent.clone();
        self.played_at = facts.played_at;
        if let Some(h) = facts.history {
            self.state = if h.solved { "solved" } else { "wrong" }.to_owned();
            self.last_day = Some(date_text(h.day));
            self.last_at = h.at.map(|at| at.unix_timestamp());
            self.tries = h.tries;
        }
        self
    }
}

/// The chips of every theme, family and phase that at least one puzzle has.
fn filter_chips(summaries: &[PuzzleSummary]) -> PuzzleFilters {
    use coach_core::themes::ALL;
    let count = |f: &dyn Fn(&PuzzleSummary) -> bool| -> u32 {
        u32::try_from(summaries.iter().filter(|s| f(s)).count()).unwrap_or(u32::MAX)
    };
    let themes = ALL
        .iter()
        .map(|(_, key, label)| PuzzleChip {
            key: (*key).to_owned(),
            label: (*label).to_owned(),
            count: count(&|s| s.themes.iter().any(|t| t == key)),
        })
        .filter(|c| c.count > 0)
        .collect();
    let mut names: Vec<&str> = summaries
        .iter()
        .map(|s| s.family.as_str())
        .filter(|f| !f.is_empty())
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut families: Vec<PuzzleChip> = names
        .into_iter()
        .map(|name| PuzzleChip {
            key: name.to_owned(),
            label: name.to_owned(),
            count: count(&|s| s.family == name),
        })
        .collect();
    families.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    let phases = [
        ("opening", "Opening"),
        ("middlegame", "Middlegame"),
        ("endgame", "Endgame"),
    ]
    .into_iter()
    .map(|(key, label)| PuzzleChip {
        key: key.to_owned(),
        label: label.to_owned(),
        count: count(&|s| s.phase == key),
    })
    .filter(|c| c.count > 0)
    .collect();
    let mut groups: Vec<PuzzleChip> = coach_core::progress::rules()
        .into_iter()
        .filter(|r| r.key != "weak:all")
        .map(|r| PuzzleChip {
            count: count(&|s| s.groups.contains(&r.key)),
            label: r.label,
            key: r.key,
        })
        .filter(|c| c.count > 0)
        .collect();
    groups.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    PuzzleFilters {
        themes,
        families,
        phases,
        groups,
    }
}

/// Puzzles sorted for the queue: due ones first, then by date, then by id; and the hub's
/// sections (Step 10n).
pub fn puzzle_list(
    puzzles: &[(Puzzle, ReviewItem)],
    today: Date,
    streak: u32,
    endgames_due: u32,
    facts: &std::collections::HashMap<i64, PuzzleFacts>,
) -> PuzzleList {
    let summary = |p: &Puzzle, r: &ReviewItem| {
        let built = PuzzleSummary::build(p, r, today);
        match facts.get(&p.id.0) {
            Some(f) => built.with_facts(f),
            None => built,
        }
    };
    let mut rows: Vec<(Date, PuzzleSummary)> = puzzles
        .iter()
        .map(|(p, r)| (r.due, summary(p, r)))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
    let sections = coach_core::puzzles::sections(puzzles, today);
    let pick = |ids: &[coach_core::model::PuzzleId]| -> Vec<PuzzleSummary> {
        ids.iter()
            .filter_map(|id| {
                puzzles
                    .iter()
                    .find(|(p, _)| p.id == *id)
                    .map(|(p, r)| summary(p, r))
            })
            .collect()
    };
    let summaries: Vec<PuzzleSummary> = rows.iter().map(|(_, s)| s.clone()).collect();
    let filters = filter_chips(&summaries);
    let answered: std::collections::HashMap<i64, coach_core::puzzles::AnswerFacts> = facts
        .iter()
        .filter_map(|(id, f)| f.answers.map(|a| (*id, a)))
        .collect();
    let numbers = PuzzleNumbers {
        total: u32::try_from(summaries.len()).unwrap_or(u32::MAX),
        solved: u32::try_from(summaries.iter().filter(|s| s.ever_solved).count())
            .unwrap_or(u32::MAX),
        first_try_percent: coach_core::puzzles::first_try_percent(answered.values()),
    };
    let reasons = reasons_of(&summaries);
    PuzzleList {
        today: date_text(today),
        puzzles: rows.into_iter().map(|(_, s)| s).collect(),
        reviews_due: pick(&sections.reviews_due),
        new_puzzles: pick(&sections.new),
        missed_wins: pick(&sections.missed_wins),
        punish: pick(&sections.punish),
        later: sections.later,
        order: sections.order().iter().map(|id| id.0).collect(),
        streak,
        endgames_due,
        filters,
        numbers,
        reasons,
    }
}

/// The kinds of mistake his puzzles come from, the ones with the most puzzles not yet solved first.
fn reasons_of(summaries: &[PuzzleSummary]) -> Vec<MistakeKind> {
    let mut out: Vec<MistakeKind> = coach_core::progress::rules()
        .into_iter()
        .filter(|r| r.key.starts_with("reason:"))
        .map(|r| {
            let mine = || summaries.iter().filter(|s| s.groups.contains(&r.key));
            MistakeKind {
                total: u32::try_from(mine().count()).unwrap_or(u32::MAX),
                solved: u32::try_from(mine().filter(|s| s.ever_solved).count()).unwrap_or(u32::MAX),
                label: r.label.clone(),
                key: r.key.clone(),
            }
        })
        .filter(|c| c.total > 0)
        .collect();
    out.sort_by(|a, b| {
        (b.total - b.solved)
            .cmp(&(a.total - a.solved))
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

/// A puzzle to solve: the position (never the answer). The board asks `legal_moves` for its moves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PuzzleView {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    pub fen: String,
    pub side: String,
    /// `12.` for White's 12th move, `12...` for Black's.
    pub move_text: String,
    /// Wrong answers so far and how many end the puzzle.
    pub misses: u32,
    pub misses_allowed: u32,
    pub due: String,
    pub due_today: bool,
    /// Where the position comes from: the game, the date and what he played (Step 10m).
    pub story: String,
    /// How many moves he plays before the puzzle is over, 1 to 3 (Step 10m).
    pub solver_moves: u32,
    /// `mistake`, `missed_win` or `punish` (Step 10ap shows a Punish it puzzle from the other side).
    pub kind: String,
    /// The picture shown: `as_played`, `colour_swap` or `mirror` (Step 10ap). The screen names a
    /// swapped or mirrored one after the puzzle ends.
    pub look: String,
    /// The opponent's move that led here, in the picture shown (Step 10aw).
    pub last_move: Option<String>,
    /// "Mate in 2", "Win decisively"... shown behind "Show the goal" (Step 10aw).
    pub goal: String,
}

/// The move number in a FEN (its sixth field), 1 when missing.
fn fullmove(fen: &Fen) -> u32 {
    fen.0
        .split_whitespace()
        .nth(5)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1)
}

fn move_text(fen: &Fen) -> String {
    let n = fullmove(fen);
    format!("{n}{}", if fen.white_to_move() { "." } else { "..." })
}

impl PuzzleView {
    pub fn build(
        p: &Puzzle,
        item: &ReviewItem,
        today: Date,
        misses_allowed: u32,
        story: String,
        look: coach_core::model::Look,
        last_move: Option<String>,
    ) -> Self {
        Self {
            id: p.id.0,
            game_id: p.game.0,
            ply: p.ply,
            fen: p.fen.0.clone(),
            side: side_text(&p.fen),
            move_text: move_text(&p.fen),
            misses: item.misses,
            misses_allowed,
            due: date_text(item.due),
            due_today: item.due <= today,
            story,
            solver_moves: u32::try_from(coach_core::puzzles::solver_moves(&p.fen, &p.line))
                .unwrap_or(1),
            kind: p.kind.as_str().to_owned(),
            look: look.as_str().to_owned(),
            last_move,
            goal: coach_core::goal::of_own(&p.fen, &p.line, p.best_eval).words(),
        }
    }
}

/// The piece to move, for the hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleHint {
    /// The square of the piece that makes the best move, such as `g1`.
    pub from: String,
}

/// The answer, after the person gave up or wants to see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PuzzleSolution {
    pub best_san: String,
    pub best_uci: String,
    /// The engine's line from the puzzle position, in SAN.
    pub line_san: Vec<String>,
    /// The themes of the puzzle in words; the answer is shown, so they give nothing away.
    pub themes: Vec<String>,
}

/// One band of one practice theme: how many Lichess puzzles he solved of how many (Step 10aq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PracticeBand {
    /// The ratings, such as `399-799`.
    pub label: String,
    pub solved: u32,
    pub total: u32,
    /// True for the band he practises in now.
    pub current: bool,
}

/// One theme of practice with its three bands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PracticeTheme {
    pub key: String,
    pub label: String,
    pub bands: Vec<PracticeBand>,
}

/// "Train this theme": the five themes, easiest band first (Step 10aq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PracticeHub {
    pub themes: Vec<PracticeTheme>,
}

/// One Lichess puzzle to solve (never its answer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PracticeView {
    /// The Lichess puzzle id.
    pub id: String,
    pub theme: String,
    pub theme_label: String,
    /// The band the puzzle is in, such as `399-799`.
    pub band: String,
    /// The position he faces, after the opponent's first move.
    pub fen: String,
    /// `White` or `Black`: who he plays.
    pub side: String,
    /// "From the Lichess puzzle database" and the id.
    pub story: String,
    pub solver_moves: u32,
    pub misses_allowed: u32,
    /// The opponent's first move, which the board marks (Step 10aw).
    pub last_move: Option<String>,
    /// Shown behind "Show the goal" (Step 10aw).
    pub goal: String,
    /// The last ten answers of this theme, oldest first; `true` is solved (Step 10bi).
    pub recent: Vec<bool>,
}

/// "More like this" on one of his own puzzles: the practice theme it opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PracticeLink {
    pub theme: String,
    pub label: String,
}

/// What happened to one answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct PuzzleAnswer {
    /// `best`, `acceptable` or `wrong`.
    pub verdict: String,
    pub solved: bool,
    /// True when the puzzle is over (solved, or out of tries).
    pub finished: bool,
    /// False for practice on a puzzle that is not due: judged, schedule unchanged.
    pub scheduled: bool,
    pub misses: u32,
    pub misses_allowed: u32,
    pub best_san: String,
    /// Plain words about the answer.
    pub message: String,
    /// The next review, when the answer scheduled one.
    pub next_due: Option<String>,
    /// How many of his moves are done after this answer: it grows by one on a right move of a
    /// puzzle that goes on, and stays the same on a wrong one (Step 10m).
    pub step: u32,
    /// The themes of the puzzle, in words, once it is over (Step 10o); empty while it goes on, so a
    /// theme never gives the answer away, and empty for a puzzle with no theme.
    pub themes: Vec<String>,
    /// The app's move after his right one, in UCI, when the puzzle goes on.
    pub reply_uci: Option<String>,
    /// The position after his move and the app's reply, when the puzzle goes on (the screen has no
    /// chess rules of its own).
    pub next_fen: Option<String>,
    /// The try this visit is kept in (Step 10bf), once there is one; the screen sends it back.
    #[ts(type = "number | null")]
    pub try_id: Option<i64>,
}

/// One line of the weakness profile (Step 10r): the group's words with its counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct WeaknessGroup {
    pub key: String,
    /// `reasons`, `themes`, `phase`, `clock`, `piece`, `castling`, `conversion` or `lost`.
    pub section: String,
    pub label: String,
    pub moves: u32,
    pub games: u32,
    pub count: u32,
    /// Win-chance points lost per 100 moves, or weak moves per 100; `None` when too few.
    pub rate: Option<f64>,
    pub too_few: bool,
    pub of: Option<u32>,
    /// A castling group's score, 0 to 100.
    pub score: Option<f64>,
    /// Won, drawn, lost (a conversion group).
    pub results: Option<Vec<u32>>,
    /// One sentence of at most 20 words, with its counts.
    pub sentence: String,
}

/// One week of the accuracy trend: a week with too few games has no mean and shows grey.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct WeaknessWeek {
    pub year: i32,
    pub week: u8,
    pub games: u32,
    pub mean: Option<f64>,
}

/// Your weakness profile over the newest 100 analysed games, or all of them (Step 10r).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct WeaknessProfile {
    /// True when it covers every analysed game.
    pub all: bool,
    pub games: u32,
    pub moves: u32,
    pub weak: u32,
    pub accuracy: Option<f64>,
    /// "Your biggest weakness lately: ..." or a sentence saying there is too little to say.
    pub top: String,
    pub groups: Vec<WeaknessGroup>,
    /// Reason keys, biggest cost first.
    pub ranked: Vec<String>,
    pub weeks: Vec<WeaknessWeek>,
}

impl From<&coach_core::profile::Profile> for WeaknessProfile {
    fn from(p: &coach_core::profile::Profile) -> Self {
        Self {
            all: matches!(p.window, coach_core::profile::Window::All),
            games: p.games,
            moves: p.moves,
            weak: p.weak,
            accuracy: p.accuracy,
            top: p.top.clone(),
            groups: p
                .groups
                .iter()
                .map(|g| WeaknessGroup {
                    key: g.key.clone(),
                    section: g.section.key().to_owned(),
                    label: g.label.clone(),
                    moves: g.moves,
                    games: g.games,
                    count: g.count,
                    rate: g.rate,
                    too_few: g.too_few,
                    of: g.of,
                    score: g.score,
                    results: g.results.map(|(w, d, l)| vec![w, d, l]),
                    sentence: g.sentence.clone(),
                })
                .collect(),
            ranked: p.ranked.clone(),
            weeks: p
                .weeks
                .iter()
                .map(|w| WeaknessWeek {
                    year: w.year,
                    week: w.week,
                    games: w.games,
                    mean: w.mean,
                })
                .collect(),
        }
    }
}

/// "Train this": where it goes and what is behind it (Step 10s).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressTrain {
    /// `own` (his own puzzles in the group, in the hub) or `lichess` (the 10aq practice).
    pub kind: String,
    /// His own puzzles in the group; 0 for `lichess`.
    pub puzzles: u32,
    /// The address inside the app.
    pub to: String,
    /// "Train this (32 puzzles)" or "Train this (Lichess puzzles)".
    pub label: String,
}

/// One bar: a group's rate in his newest N games beside the N before, with the counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressBar {
    pub key: String,
    pub section: String,
    pub section_title: String,
    pub label: String,
    /// One sentence from `plain.rs`, at most 20 words, with the counts.
    pub sentence: String,
    pub recent_hits: u32,
    pub recent_base: u32,
    pub before_hits: u32,
    pub before_base: u32,
    /// Percent, `None` when the pile has no such moves.
    pub recent_rate: Option<f64>,
    pub before_rate: Option<f64>,
    /// `better`, `worse`, `same` or `unknown` (beyond what chance gives).
    pub trend: String,
    pub low: Option<f64>,
    pub high: Option<f64>,
    /// The moment-search words of the group; empty when it has none.
    pub show_me: String,
    /// What those words find in all his games, and in what (`moves` or `games`).
    pub show_count: u32,
    pub show_unit: String,
    pub train: Option<ProgressTrain>,
}

/// A game group (castling, winning and saving, what lost him games) as a short line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressGameGroup {
    pub key: String,
    pub section: String,
    pub section_title: String,
    pub label: String,
    pub sentence: String,
    pub count: u32,
    pub show_me: String,
    pub show_count: u32,
    pub show_unit: String,
    /// Castling groups: the score of those games, 0 to 100 (Step 10ba, the numbers view).
    pub score: Option<f64>,
    /// "Never castled": the games it is out of; `None` for the other groups.
    pub of: Option<u32>,
}

/// One weak-move rate of the numbers view (Step 10ba): by part of the game, by time left on the
/// clock, by piece moved. Over the games the page counts (the newest 100, or all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressRate {
    pub key: String,
    /// `phase`, `clock` or `piece`.
    pub section: String,
    pub label: String,
    /// Weak moves in 100 of his moves in the group; `None` when the group is too small to say.
    pub rate: Option<f64>,
    /// Weak moves in the group, and all of his moves in it.
    pub weak: u32,
    pub moves: u32,
    pub show_me: String,
    pub show_count: u32,
    pub show_unit: String,
}

/// "Am I getting better?": the verdict on all his weak moves, the newest N games against the N before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressBetter {
    /// `better`, `worse`, `same` or `unknown`.
    pub trend: String,
    pub title: String,
    pub sentence: String,
}

/// One row of "What costs me most?": a kind of mistake and what it costs in 100 moves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressCost {
    pub key: String,
    pub label: String,
    /// Win-chance points lost in 100 moves.
    pub rate: f64,
    pub train: Option<ProgressTrain>,
    /// The weak moves of this kind, and the games they are in (Step 10ba, the numbers view).
    pub moves: u32,
    pub games: u32,
    /// The Moments words of the kind and what they find; empty when it has none.
    pub show_me: String,
    pub show_count: u32,
    pub show_unit: String,
}

/// "Do I win my won games?": the games that reached a won or a lost position and how they ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressWon {
    pub reached: u32,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    /// Games that reached a lost position, and how many of them he saved (won or drew).
    pub lost_reached: u32,
    pub saved: u32,
    /// Too few games reached a won position to say a share.
    pub too_few: bool,
    pub show_me: String,
    pub show_count: u32,
    pub show_unit: String,
}

/// One game on the Progress chart (Step 10bb): a dot with the card that opens on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressPoint {
    #[ts(type = "number")]
    pub game: i64,
    /// `2026-03-14`.
    pub date: String,
    pub opponent: String,
    /// `won`, `drawn`, `lost` or `unfinished`, from his side.
    pub result: String,
    pub accuracy: Option<f64>,
    /// His rating in this game, in the chart's speed; none when the game has no rating or another speed.
    pub rating: Option<u16>,
    pub weak: u32,
    /// `recent` (one of the newest N), `before` (the N before) or `older`.
    pub band: String,
    /// The average accuracy of his last 10 games up to this one; none before the third game.
    pub trailing: Option<f64>,
    /// His moves in the game and his weak ones by reason, in the order of the chart's `kinds`
    /// after "all weak moves" (Step 10bk).
    pub moves: u32,
    pub reasons: Vec<u32>,
    /// The same summed over his last 10 games up to this one; 0 moves before the third game.
    pub last_ten_moves: u32,
    pub last_ten_reasons: Vec<u32>,
}

/// Which way one row of All the numbers went (Step 10bk): the number went up or down, and that is
/// better, worse or could be luck (`same`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProgressArrow {
    /// The row's key: `accuracy`, `weak:all`, `cost:reason:*`, `phase:*`, the clock keys,
    /// `piece:*`, `castle:*`, `lost:*`, `convert:*` or `puzzles:right`.
    pub key: String,
    pub up: bool,
    pub trend: String,
}

/// A kind of mistake the chart can draw (Step 10bk): `weak:all` or `reason:*`, the keys of the bars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProgressKind {
    pub key: String,
    pub label: String,
}

/// The chart under "Am I getting better?": a dot per game, the two bands and the facts (Step 10bb).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressChart {
    /// The speed of the rating tab (`rapid`, `blitz`, ...); none when no game has a rating.
    pub speed: Option<String>,
    /// There are 2N analysed games, so the last N and the N before exist.
    pub comparable: bool,
    /// Oldest first.
    pub points: Vec<ProgressPoint>,
    /// All weak moves, then each reason (Step 10bk).
    pub kinds: Vec<ProgressKind>,
    /// The average accuracy and rating of the last N games and of the N before.
    pub recent_accuracy: Option<f64>,
    pub before_accuracy: Option<f64>,
    pub recent_rating: Option<f64>,
    pub before_rating: Option<f64>,
    /// Game ids: best and worst accuracy, highest and lowest rating among the last N.
    #[ts(type = "number | null")]
    pub best: Option<i64>,
    #[ts(type = "number | null")]
    pub worst: Option<i64>,
    #[ts(type = "number | null")]
    pub rating_high: Option<i64>,
    #[ts(type = "number | null")]
    pub rating_low: Option<i64>,
    /// Rating points gained over the last N games (negative when lost).
    pub rating_change: Option<i32>,
}

/// The group after the top one that has puzzles of his own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressTrainNow {
    pub key: String,
    pub sentence: String,
    pub train: ProgressTrain,
}

/// His biggest weakness, first on the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressTop {
    pub key: String,
    pub label: String,
    /// The `plain.rs` sentence with its cost and window.
    pub sentence: String,
    pub moves: u32,
    pub games: u32,
    pub show_me: String,
    pub show_count: u32,
    pub show_unit: String,
    pub train: Option<ProgressTrain>,
    /// "Few puzzles of this kind yet: look at the moments instead." when there is no train button.
    pub few_puzzles: Option<String>,
    pub train_now: Option<ProgressTrainNow>,
}

/// One speed of the choice at the top of Progress (Step 10bi).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProgressSpeed {
    pub key: String,
    /// "Rapid", "No clock".
    pub label: String,
    pub games: u32,
}

/// The Progress page (Step 10s): built around the weakness profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProgressPage {
    pub games_total: u32,
    pub games_analysed: u32,
    /// `last100` or `all`: which games the top card and the game lists count.
    pub window: String,
    /// The profile sentence ("Your biggest weakness lately: ..." or "Too few games ...").
    pub headline: String,
    pub top: Option<ProgressTop>,
    pub bars: Vec<ProgressBar>,
    /// Why there are no bars, when there are none.
    pub bars_note: Option<String>,
    /// Castling, winning and saving, and what lost him games.
    pub game_groups: Vec<ProgressGameGroup>,
    /// How many games make each pile: the newest N against the N before (Step 10bb).
    pub pile: u32,
    /// The analysed games the comparison can use, whatever the switch says.
    pub analysed_rows: u32,
    pub accuracy: Option<f64>,
    pub moves: u32,
    pub games: u32,
    /// The old numbers, kept as they were.
    pub numbers: Dashboard,
    /// Weak moves in the games the page counts (Step 10ba, the numbers view).
    pub weak: u32,
    /// Weak-move rates by part of the game, by clock and by piece (Step 10ba).
    pub rates: Vec<ProgressRate>,
    /// Every kind of mistake with what it costs, biggest first (the card shows the first six).
    pub all_costs: Vec<ProgressCost>,
    /// The four answers of the new page (Step 10ax).
    pub better: Option<ProgressBetter>,
    pub costs: Vec<ProgressCost>,
    pub won: Option<ProgressWon>,
    /// The chart: a dot per analysed game; none when no game is analysed.
    pub chart: Option<ProgressChart>,
    /// The speeds he has analysed games in, with how many (Step 10bi).
    pub speeds: Vec<ProgressSpeed>,
    /// The speed this page counts: a key of `speeds`, or `all`.
    pub speed: String,
    /// An arrow for every row of All the numbers that moved, the last N games against the N before (Step 10bk).
    pub arrows: Vec<ProgressArrow>,
    /// How many tries make each pile of the arrow of "Puzzles right"; 0 when that row has none (Step 10bo).
    pub puzzle_pile: u32,
}

impl ProgressPage {
    /// Gives "Puzzles right" its arrow (Step 10bo). `solved` is the tries that count, oldest first.
    pub fn compare_puzzles(&mut self, solved: &[bool]) {
        let pile = usize::try_from(self.pile).unwrap_or(usize::MAX);
        if let Some((arrow, tries)) = coach_core::progress::puzzle_arrow(solved, pile) {
            self.arrows.push(ProgressArrow::from(arrow));
            self.puzzle_pile = u32::try_from(tries).unwrap_or(u32::MAX);
        }
    }
}

impl From<coach_core::progress::Arrow> for ProgressArrow {
    fn from(a: coach_core::progress::Arrow) -> Self {
        Self {
            key: a.key,
            up: a.up,
            trend: a.trend.key().to_owned(),
        }
    }
}

fn progress_train(key: &str, own: u32) -> Option<ProgressTrain> {
    use coach_core::progress::{Train, train_for};
    match train_for(key, own)? {
        Train::Own(n) => Some(ProgressTrain {
            kind: "own".to_owned(),
            puzzles: n,
            to: format!("/puzzles?group={key}"),
            label: format!("Train this ({n} puzzles)"),
        }),
        Train::Lichess(theme) => Some(ProgressTrain {
            kind: "lichess".to_owned(),
            puzzles: 0,
            to: format!("/practice/{}", theme.key()),
            label: "Train this (Lichess puzzles)".to_owned(),
        }),
    }
}

/// The chart of the page (Step 10bb): the core chart in the words of the screen.
fn progress_chart(
    sorted: &[coach_core::profile::ProfileGame],
    all: bool,
    pile: usize,
) -> ProgressChart {
    use coach_core::progress_chart::chart;
    let c = chart(sorted, all, pile);
    ProgressChart {
        speed: c.speed.map(|s| s.as_str().to_owned()),
        comparable: c.comparable,
        points: c
            .points
            .iter()
            .map(|p| ProgressPoint {
                game: p.game.0,
                date: p.day(),
                opponent: p.opponent.clone(),
                result: p.outcome.key().to_owned(),
                accuracy: p.accuracy,
                rating: p.rating,
                weak: p.weak,
                band: p.band.key().to_owned(),
                trailing: p.trailing,
                moves: p.moves,
                reasons: p.reasons.clone(),
                last_ten_moves: p.last_ten_moves,
                last_ten_reasons: p.last_ten_reasons.clone(),
            })
            .collect(),
        kinds: coach_core::progress::rules()
            .into_iter()
            .filter(|r| r.key == "weak:all" || r.key.starts_with("reason:"))
            .map(|r| ProgressKind {
                key: r.key,
                label: r.label,
            })
            .collect(),
        recent_accuracy: c.recent_accuracy,
        before_accuracy: c.before_accuracy,
        recent_rating: c.recent_rating,
        before_rating: c.before_rating,
        best: c.best.map(|g| g.0),
        worst: c.worst.map(|g| g.0),
        rating_high: c.rating_high.map(|g| g.0),
        rating_low: c.rating_low.map(|g| g.0),
        rating_change: c.rating_change,
    }
}

/// The words of a "Show me" with the speed the page counts, so it opens the games it counted.
/// Correspondence has no search word, so it offers none.
fn speed_words(words: String, speed: Option<coach_core::details::Speed>) -> Option<String> {
    use coach_core::details::Speed;
    match speed {
        None => Some(words),
        Some(Speed::Daily | Speed::Unknown) => None,
        Some(s) => Some(format!("{words} {}", s.as_str())),
    }
}

/// Builds the page from his own analysed games (`rows`, any order), the count of his own puzzles in
/// each group, and the old dashboard numbers. `all` picks the games the top card and the game lists
/// count (the newest 100 or all); the bars and the trend do not depend on it. `pile` is the number
/// of games in each pile of the comparison (Step 10bb: 10, 25, 50, 100 or 200).
pub fn progress_page(
    rows: &[coach_core::profile::ProfileGame],
    all: bool,
    own_puzzles: &std::collections::BTreeMap<String, u32>,
    numbers: Dashboard,
    pile: usize,
    speed: Option<coach_core::details::Speed>,
) -> ProgressPage {
    use coach_core::profile::{
        LAST_GAMES, Section, Window, weaknesses, window_of, words_check, words_of,
    };
    let sorted = window_of(rows.to_vec(), Window::All);
    let whole = weaknesses(&sorted, Window::All);
    let shown = if all {
        whole.clone()
    } else {
        let last = Window::Last(LAST_GAMES);
        weaknesses(&window_of(sorted.clone(), last), last)
    };
    // what each group's words find in all his games: what the Show me buttons will open
    let found: std::collections::BTreeMap<String, (u32, String)> = words_check(&sorted)
        .into_iter()
        .map(|c| (c.key.clone(), (c.found, c.unit.to_owned())))
        .collect();
    let show = |key: &str| -> (String, u32, String) {
        match (words_of(key), found.get(key)) {
            (Some(words), Some((n, unit))) => match speed_words(words, speed) {
                Some(words) => (words, *n, unit.clone()),
                None => (String::new(), 0, String::new()),
            },
            _ => (String::new(), 0, String::new()),
        }
    };
    let own = |key: &str| own_puzzles.get(key).copied().unwrap_or(0);

    let top = shown
        .ranked
        .first()
        .and_then(|key| shown.group(key))
        .map(|g| {
            let (show_me, show_count, show_unit) = show(&g.key);
            let train = progress_train(&g.key, own(&g.key));
            let label = coach_core::movefacts::MistakeReason::from_name(
                g.key.trim_start_matches("reason:"),
            )
            .map_or_else(
                || g.label.clone(),
                |r| coach_core::plain::reason_title(r).to_owned(),
            );
            let few_puzzles = train
                .is_none()
                .then(|| coach_core::plain::progress_few_puzzles().to_owned());
            // the next group in his ranking that has puzzles of his own
            let train_now = if train.as_ref().is_some_and(|t| t.kind == "own") {
                None
            } else {
                shown.ranked.iter().skip(1).find_map(|key| {
                    let n = own(key);
                    let t = progress_train(key, n).filter(|t| t.kind == "own")?;
                    let reason = coach_core::movefacts::MistakeReason::from_name(
                        key.trim_start_matches("reason:"),
                    )?;
                    Some(ProgressTrainNow {
                        key: key.clone(),
                        sentence: coach_core::plain::progress_train_now(
                            coach_core::plain::reason_title(reason),
                            n,
                        ),
                        train: t,
                    })
                })
            };
            ProgressTop {
                key: g.key.clone(),
                label,
                sentence: shown.top.clone(),
                moves: g.moves,
                games: g.games,
                show_me,
                show_count,
                show_unit,
                train,
                few_puzzles,
                train_now,
            }
        });

    let (bars, bars_note) = match coach_core::progress::compare(&sorted, pile) {
        Some(items) => (
            items
                .iter()
                .map(|c| {
                    let (show_me, show_count, show_unit) = show(&c.key);
                    ProgressBar {
                        key: c.key.clone(),
                        section: c.section.key().to_owned(),
                        section_title: c.section.title().to_owned(),
                        label: c.label.clone(),
                        sentence: coach_core::plain::progress_bar(
                            &c.label,
                            (c.recent.hits, c.recent.base),
                            (c.before.hits, c.before.base),
                            c.trend.key(),
                        ),
                        recent_hits: c.recent.hits,
                        recent_base: c.recent.base,
                        before_hits: c.before.hits,
                        before_base: c.before.base,
                        recent_rate: c.recent.rate(),
                        before_rate: c.before.rate(),
                        trend: c.trend.key().to_owned(),
                        low: c.low,
                        high: c.high,
                        show_me,
                        show_count,
                        show_unit,
                        train: progress_train(&c.key, own(&c.key)),
                    }
                })
                .collect(),
            None,
        ),
        None => (
            Vec::new(),
            Some(coach_core::plain::progress_no_compare(
                u32::try_from(sorted.len()).unwrap_or(u32::MAX),
                u32::try_from(pile).unwrap_or(u32::MAX),
            )),
        ),
    };

    let game_groups = shown
        .groups
        .iter()
        .filter(|g| {
            matches!(g.section, Section::Conversion | Section::Lost)
                || (g.section == Section::Castling && g.key != "castle:moves")
        })
        .map(|g| {
            let (show_me, show_count, show_unit) = show(&g.key);
            ProgressGameGroup {
                key: g.key.clone(),
                section: g.section.key().to_owned(),
                section_title: g.section.title().to_owned(),
                label: g.label.clone(),
                sentence: g.sentence.clone(),
                count: g.count,
                show_me,
                show_count,
                show_unit,
                score: g.score,
                of: g.of,
            }
        })
        .collect();

    let rates = shown
        .groups
        .iter()
        .filter(|g| matches!(g.section, Section::Phase | Section::Clock | Section::Piece))
        .map(|g| {
            let (show_me, show_count, show_unit) = show(&g.key);
            ProgressRate {
                key: g.key.clone(),
                section: g.section.key().to_owned(),
                label: g.label.clone(),
                rate: g.rate,
                weak: g.count,
                moves: g.moves,
                show_me,
                show_count,
                show_unit,
            }
        })
        .collect();

    let better = coach_core::progress::compare(&sorted, pile).and_then(|items| {
        let all_weak = items.into_iter().find(|c| c.key == "weak:all")?;
        let trend = all_weak.trend.key();
        Some(ProgressBetter {
            trend: trend.to_owned(),
            title: coach_core::plain::progress_better_title(trend).to_owned(),
            sentence: coach_core::plain::progress_better_line(
                all_weak.recent.rate(),
                all_weak.before.rate(),
                trend,
                u32::try_from(pile).unwrap_or(u32::MAX),
            ),
        })
    });
    let cost_of = |g: &coach_core::profile::Group| {
        let (show_me, show_count, show_unit) = show(&g.key);
        ProgressCost {
            key: g.key.clone(),
            label: coach_core::movefacts::MistakeReason::from_name(
                g.key.trim_start_matches("reason:"),
            )
            .map_or_else(
                || g.label.clone(),
                |r| coach_core::plain::reason_title(r).to_owned(),
            ),
            rate: g.rate.unwrap_or(0.0),
            train: progress_train(&g.key, own(&g.key)),
            moves: g.moves,
            games: g.games,
            show_me,
            show_count,
            show_unit,
        }
    };
    let all_costs: Vec<ProgressCost> = shown
        .ranked
        .iter()
        .filter_map(|key| shown.group(key))
        .map(cost_of)
        .collect();
    let costs: Vec<ProgressCost> = all_costs.iter().take(6).cloned().collect();
    let won = match (shown.group("convert:won"), shown.group("convert:saved")) {
        (Some(w), Some(s)) => {
            let (won, drawn, lost) = w.results.unwrap_or((0, 0, 0));
            let (saved_won, saved_drawn, _) = s.results.unwrap_or((0, 0, 0));
            let (show_me, show_count, show_unit) = show("convert:won");
            Some(ProgressWon {
                reached: w.games,
                won,
                drawn,
                lost,
                lost_reached: s.games,
                saved: saved_won + saved_drawn,
                too_few: w.too_few,
                show_me,
                show_count,
                show_unit,
            })
        }
        _ => None,
    };
    let chart = (!sorted.is_empty()).then(|| progress_chart(&sorted, all, pile));

    ProgressPage {
        games_total: numbers.games_total,
        games_analysed: numbers.games_analysed,
        window: if all { "all" } else { "last100" }.to_owned(),
        headline: shown.top.clone(),
        top,
        bars,
        bars_note,
        game_groups,
        pile: u32::try_from(pile).unwrap_or(u32::MAX),
        analysed_rows: u32::try_from(sorted.len()).unwrap_or(u32::MAX),
        accuracy: whole.accuracy,
        moves: shown.moves,
        games: shown.games,
        numbers,
        weak: shown.weak,
        rates,
        all_costs,
        better,
        costs,
        won,
        chart,
        arrows: coach_core::progress::arrows(&sorted, pile)
            .into_iter()
            .map(ProgressArrow::from)
            .collect(),
        puzzle_pile: 0,
        speeds: Vec::new(),
        speed: speed.map_or_else(|| "all".to_owned(), |s| s.as_str().to_owned()),
    }
}

/// One site he fetches from, and the newest game saved from it (Step 10t).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TodaySite {
    /// `Lichess` or `Chess.com`.
    pub site: String,
    pub username: String,
    /// The date of the newest game imported from this site.
    pub newest_game: Option<String>,
}

/// What is due today, by kind. A new puzzle is never due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TodayReviews {
    pub puzzles: u32,
    pub endgames: u32,
    pub lines: u32,
    /// Openings the user learned that come back today (Step 10br).
    pub lessons: u32,
}

/// The new puzzles of the day: from which weakness, in words, and which puzzles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TodayNew {
    pub key: String,
    /// "From your second weakness: Ignored a threat".
    pub line: String,
    #[ts(type = "Array<number>")]
    pub ids: Vec<i64>,
    /// How many of the five are answered already (Step 10ax: the squares that turn on).
    pub done: u32,
    /// The weakness's goal as a heading ("Spot the threat before you move"); empty when it has none.
    pub goal: String,
}

/// The one game to look at, as a move card, and where its review opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct TodayGame {
    pub moment: MomentView,
    pub to: String,
}

/// One stop of the session: where it goes and what it is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TodayStep {
    /// `review`, `endgames`, `line`, `lesson`, `new` or `game`.
    pub kind: String,
    pub to: String,
    pub label: String,
}

/// The Today page (Step 10t): what is due, five new puzzles, one game, the fetch status, and the
/// steps one Start session walks through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct TodayPage {
    pub today: String,
    /// How many of his own games are analysed; Start stays the Welcome page while this is 0.
    pub analysed: u32,
    pub reviews: TodayReviews,
    pub new_puzzles: Option<TodayNew>,
    pub game: Option<TodayGame>,
    pub sites: Vec<TodaySite>,
    pub steps: Vec<TodayStep>,
    /// "8 reviews, 5 new puzzles, 1 game": the session's done screen.
    pub done_line: String,
    /// Games of his whose review he opened today (Step 10ax); `game` is then the next one to offer.
    pub games_today: u32,
}

/// Everything the Today page is made of, read by the caller.
pub struct TodayInputs<'a> {
    pub today: Date,
    pub analysed: u32,
    /// Puzzles answered before and due today or earlier, oldest first (never the new ones).
    pub reviews_due: &'a [coach_core::model::PuzzleId],
    pub endgames_due: u32,
    pub lines_due: &'a [String],
    /// Learned openings that come back today (Step 10br).
    pub lessons_due: &'a [LessonRow],
    pub new: Option<&'a coach_core::today::NewPick>,
    /// Which of the day's new puzzles are answered already (Step 10ax): they stay in the day's
    /// five, marked done, and the session does not walk them again.
    pub new_answered: &'a [coach_core::model::PuzzleId],
    /// Games whose review was opened today.
    pub games_today: u32,
    /// The game to look at: the pick, its profile row, the stored game and its evals.
    pub game: Option<TodayGameInputs<'a>>,
    pub sites: Vec<TodaySite>,
    pub thresholds: &'a Thresholds,
}

/// The picked game with what the move card needs.
pub struct TodayGameInputs<'a> {
    pub pick: coach_core::today::GamePick,
    pub row: &'a coach_core::profile::ProfileGame,
    pub stored: &'a coach_core::model::StoredGame,
    pub evals: &'a [PlyEval],
}

/// Builds the page and its session steps: the due puzzles (at most [`SESSION_REVIEWS`]), the
/// endgame drills as one stop under Play, the due lines, the new puzzles, then the game.
pub fn today_page(i: &TodayInputs<'_>) -> TodayPage {
    use coach_core::today::SESSION_REVIEWS;
    let mut steps = Vec::new();
    let shown = i.reviews_due.len().min(SESSION_REVIEWS);
    for id in i.reviews_due.iter().take(shown) {
        steps.push(TodayStep {
            kind: "review".into(),
            to: format!("/puzzles/{}", id.0),
            label: "Puzzle review".into(),
        });
    }
    if i.endgames_due > 0 {
        steps.push(TodayStep {
            kind: "endgames".into(),
            to: "/play".into(),
            label: format!("Endgame drills ({} due)", i.endgames_due),
        });
    }
    for id in i.lines_due {
        steps.push(TodayStep {
            kind: "line".into(),
            to: format!("/drill/{id}"),
            label: "Opening line".into(),
        });
    }
    for l in i.lessons_due {
        steps.push(TodayStep {
            kind: "lesson".into(),
            to: format!("/learn/{}", l.id),
            label: l.family.clone(),
        });
    }
    let new_puzzles = i.new.map(|n| {
        let label = coach_core::progress::rules()
            .into_iter()
            .find(|r| r.key == n.key)
            .map_or_else(|| n.key.clone(), |r| r.label);
        for id in n.ids.iter().filter(|id| !i.new_answered.contains(id)) {
            steps.push(TodayStep {
                kind: "new".into(),
                to: format!("/puzzles/{}", id.0),
                label: "New puzzle".into(),
            });
        }
        TodayNew {
            key: n.key.clone(),
            // no weakness to name when the profile has moved on from the kept five
            line: if n.key.is_empty() {
                String::new()
            } else {
                coach_core::plain::today_new_line(n.rank, &label)
            },
            ids: n.ids.iter().map(|id| id.0).collect(),
            goal: coach_core::plain::goal_line(&n.key)
                .unwrap_or_default()
                .to_owned(),
            done: u32::try_from(
                n.ids
                    .iter()
                    .filter(|id| i.new_answered.contains(id))
                    .count(),
            )
            .unwrap_or(u32::MAX),
        }
    });
    let game = i.game.as_ref().and_then(|g| {
        let m = g.row.moves.iter().find(|m| m.ply == g.pick.ply)?;
        let moment = coach_core::moments::Moment {
            game: g.row.id,
            played_at: g.row.played_at,
            color: g.row.color,
            result: g.row.result,
            ply: m.ply,
            san: m.san.clone(),
            grade: m.grade,
            reason: m.facts.reason,
            turning_point: m.facts.turning_point,
            swing: g.pick.cost,
        };
        let page = coach_core::moments::MomentPage {
            total: 1,
            games: 1,
            moments: vec![moment],
        };
        let data = [(g.row.id, g.stored.clone(), g.evals.to_vec())];
        let view = moment_list(
            &coach_core::moments::parse(""),
            &page,
            0,
            &data,
            i.thresholds,
        )
        .moments
        .into_iter()
        .next()?;
        let to = format!("/games/{}?move={}", g.row.id.0, g.pick.ply + 1);
        steps.push(TodayStep {
            kind: "game".into(),
            to: to.clone(),
            label: "Game to look at".into(),
        });
        Some(TodayGame { moment: view, to })
    });
    let counts = |kind: &str| {
        u32::try_from(steps.iter().filter(|s| s.kind == kind).count()).unwrap_or(u32::MAX)
    };
    let reviews_walked = counts("review") + i.endgames_due + counts("line") + counts("lesson");
    TodayPage {
        today: date_text(i.today),
        analysed: i.analysed,
        reviews: TodayReviews {
            puzzles: u32::try_from(i.reviews_due.len()).unwrap_or(u32::MAX),
            endgames: i.endgames_due,
            lines: u32::try_from(i.lines_due.len()).unwrap_or(u32::MAX),
            lessons: u32::try_from(i.lessons_due.len()).unwrap_or(u32::MAX),
        },
        new_puzzles,
        game,
        sites: i.sites.clone(),
        done_line: coach_core::plain::today_done_line(
            reviews_walked,
            counts("new"),
            counts("game"),
        ),
        games_today: i.games_today,
        steps,
    }
}

/// One found move of the moment search (Step 10ar): enough to draw a small board, say what
/// happened in the 10av sentence and open the review at that move.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MomentView {
    #[ts(type = "number")]
    pub game_id: i64,
    pub ply: u32,
    /// "19... gxf4": the move number and the move.
    pub number: String,
    pub san: String,
    pub uci: String,
    /// The position before the move, for the small board.
    pub fen_before: String,
    /// `white` or `black`: the side he played, so the board faces him.
    pub color: String,
    /// The grade's name ("blunder"), when the move has one.
    pub grade: Option<String>,
    /// The main sentence of the move's card (Step 10av); empty when the board has nothing to say.
    pub sentence: String,
    /// Win-chance points the move gave up.
    pub swing: f64,
    pub turning_point: bool,
    /// "vs <opponent> · 2026-11-23 · lost".
    pub game_line: String,
}

/// One page of the moments a typed search found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MomentList {
    pub total: u32,
    pub games: u32,
    /// Where the next page starts: the page's offset plus the moves the search returned (a move
    /// that cannot be drawn is left out of `moments` but still counts here, so paging never repeats).
    pub next: u32,
    /// The words that were read, each as it prints back (the chips).
    pub read: Vec<String>,
    /// Words that mean nothing and were left out, as typed (shown, never silent).
    pub skipped: Vec<String>,
    /// Words no rule knows, as typed.
    pub unknown: Vec<String>,
    pub moments: Vec<MomentView>,
}

/// One word of the Moments filter panel with how many moves it would find.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MomentFacetValue {
    pub word: String,
    /// What the word stands for ("20 to 40"), when it does not say so itself (Step 10bj).
    pub note: Option<String>,
    pub count: u32,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MomentFacetGroup {
    pub key: String,
    pub title: String,
    pub values: Vec<MomentFacetValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct MomentFacets {
    pub groups: Vec<MomentFacetGroup>,
}

impl MomentFacets {
    pub fn from_core(groups: &[coach_core::moments::FacetGroup]) -> Self {
        Self {
            groups: groups
                .iter()
                .map(|g| MomentFacetGroup {
                    key: g.kind.key().to_owned(),
                    title: g.kind.title().to_owned(),
                    values: g
                        .values
                        .iter()
                        .map(|v| MomentFacetValue {
                            word: v.word.clone(),
                            note: v.note.map(str::to_owned),
                            count: v.count,
                            selected: v.selected,
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

/// The moment list of one page: the read words, and each found move with its small board, its
/// sentence and its game line. `games` pairs each moment's game with its stored game and evals
/// (the desktop command loads only the games on the page).
pub fn moment_list(
    query: &coach_core::moments::MomentQuery,
    page: &coach_core::moments::MomentPage,
    offset: u32,
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &Thresholds,
) -> MomentList {
    let mut cards: std::collections::HashMap<
        i64,
        Vec<Option<coach_core::explain::MoveExplanation>>,
    > = std::collections::HashMap::new();
    for (id, game, evals) in games {
        let analysed = !game.plies.is_empty() && evals.len() == game.plies.len() + 1;
        if !analysed {
            continue;
        }
        let first = first_mover(&game.plies);
        let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
        let grade_thresholds = GradeThresholds {
            labels: *thresholds,
            ..GradeThresholds::default()
        };
        let graded = grade_game_with(evals, &game.plies, first, &seconds, &grade_thresholds);
        let facts = facts_graded(evals, game, &graded).unwrap_or_default();
        cards.insert(
            id.0,
            coach_core::explain::explain_game(evals, &game.plies, &graded, &facts, game.my_color),
        );
    }
    let moments =
        page.moments
            .iter()
            .filter_map(|m| {
                let (_, game, _) = games.iter().find(|(id, _, _)| *id == m.game)?;
                let ply = game.plies.get(usize::try_from(m.ply).ok()?)?;
                // the number follows who moved first in this game, not the parity of the ply
                let black_first = first_mover(&game.plies) == Color::Black;
                let number = (m.ply + u32::from(black_first)) / 2 + 1;
                let dots = if m.color == Color::White { "." } else { "..." };
                let opponent = match m.color {
                    Color::White => &game.black,
                    Color::Black => &game.white,
                };
                let outcome = match (m.result, m.color) {
                    (GameResult::Draw, _) => "drawn",
                    (GameResult::WhiteWins, Color::White)
                    | (GameResult::BlackWins, Color::Black) => "won",
                    (GameResult::Unfinished, _) => "unfinished",
                    _ => "lost",
                };
                let sentence = cards
                    .get(&m.game.0)
                    .and_then(|c| c.get(usize::try_from(m.ply).ok()?))
                    .and_then(|c| c.as_ref())
                    .and_then(|c| c.main.clone())
                    .unwrap_or_default();
                Some(MomentView {
                    game_id: m.game.0,
                    ply: m.ply,
                    number: format!("{number}{dots} {}", m.san),
                    san: m.san.clone(),
                    uci: ply.uci.clone(),
                    fen_before: ply.fen_before.0.clone(),
                    color: color_text(m.color),
                    grade: m.grade.map(|g| g.name().to_owned()),
                    sentence,
                    swing: m.swing,
                    turning_point: m.turning_point,
                    game_line: format!(
                        "vs {opponent} \u{b7} {} \u{b7} {outcome}",
                        date_text(m.played_at.date())
                    ),
                })
            })
            .collect();
    MomentList {
        total: page.total,
        games: page.games,
        next: offset.saturating_add(u32::try_from(page.moments.len()).unwrap_or(u32::MAX)),
        read: query
            .filters
            .iter()
            .map(coach_core::moments::MomentFilter::word)
            .collect(),
        skipped: query.skipped.clone(),
        unknown: query.unknown.clone(),
        moments,
    }
}

/// One row of the openings table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpeningRow {
    pub eco: String,
    pub name: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// Win-chance points your first 10 moves gave up on average; `None` before any analysis.
    pub avg_loss: Option<f64>,
}

impl From<&CoreOpeningRow> for OpeningRow {
    fn from(r: &CoreOpeningRow) -> Self {
        Self {
            eco: r.eco.clone(),
            name: r.name.clone(),
            games: r.games,
            wins: r.wins,
            draws: r.draws,
            losses: r.losses,
            score: r.score(),
            avg_loss: r.avg_loss,
        }
    }
}

/// One opening family of yours with one colour (Step 10p): how you score and the named openings
/// inside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FamilyView {
    pub family: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// Win-chance points your first 10 moves gave up on average; `None` before any analysis.
    pub avg_loss: Option<f64>,
    /// The named openings inside the family, most played first.
    pub variations: Vec<OpeningRow>,
    /// The family's own line, for the small board of the list and the big board of its page; empty
    /// until the command fills it (Step 10ax).
    pub line: Vec<LineMoveView>,
    /// The opening that costs him most: the list shows it first as "Work on this one" (Step 10ax).
    pub work_on: bool,
}

impl From<&coach_core::openings::FamilyRow> for FamilyView {
    fn from(r: &coach_core::openings::FamilyRow) -> Self {
        Self {
            family: r.family.clone(),
            games: r.games,
            wins: r.wins,
            draws: r.draws,
            losses: r.losses,
            score: r.score(),
            avg_loss: r.avg_loss,
            variations: r.variations.iter().map(OpeningRow::from).collect(),
            line: Vec::new(),
            work_on: false,
        }
    }
}

/// One move of a book line (Step 10ax): the move, the position after it and what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LineMoveView {
    pub san: String,
    pub uci: String,
    /// The position after the move.
    pub fen: String,
    /// "opens the way for the bishop and takes space in the centre." It never names a move.
    pub says: String,
}

impl From<&coach_core::opening_pages::LineMove> for LineMoveView {
    fn from(m: &coach_core::opening_pages::LineMove) -> Self {
        Self {
            san: m.san.clone(),
            uci: m.uci.clone(),
            fen: m.fen.clone(),
            says: m.says.clone(),
        }
    }
}

/// One of his games named as his best or worst in an opening (Step 10ax).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct GameMention {
    #[ts(type = "number")]
    pub game_id: i64,
    pub opponent: String,
    /// `2026-11-17`.
    pub played_at: String,
    /// `won`, `drawn` or `lost`; `None` for a game with no result.
    pub result: Option<String>,
    /// His accuracy in the game, 0 to 100.
    pub accuracy: f64,
}

impl From<&coach_core::opening_pages::Mention> for GameMention {
    fn from(m: &coach_core::opening_pages::Mention) -> Self {
        Self {
            game_id: m.game.0,
            opponent: m.opponent.clone(),
            played_at: date_text(m.played_at.date()),
            result: m.outcome.map(|o| o.as_str().to_owned()),
            accuracy: m.accuracy,
        }
    }
}

/// One variation of an opening on its page (Step 10ax).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct VariationView {
    pub name: String,
    pub line: Vec<LineMoveView>,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// The engine's word for his side: `good`, `level` or `bad`.
    pub word: Option<String>,
    /// The score of the end of the line for his side, in centipawns.
    pub cp: Option<i32>,
    /// The line is good for him because the other side slipped on the way (Step 10bk).
    pub their_slip: bool,
    /// Only when he played it more than once.
    pub best: Option<GameMention>,
    pub worst: Option<GameMention>,
}

fn score_of(wins: u32, draws: u32, losses: u32) -> Option<f64> {
    let finished = wins + draws + losses;
    (finished > 0).then(|| (f64::from(wins) + f64::from(draws) / 2.0) / f64::from(finished))
}

impl From<&coach_core::opening_pages::VariationPage> for VariationView {
    fn from(v: &coach_core::opening_pages::VariationPage) -> Self {
        Self {
            name: v.name.clone(),
            line: v.line.iter().map(LineMoveView::from).collect(),
            games: v.games,
            wins: v.wins,
            draws: v.draws,
            losses: v.losses,
            score: score_of(v.wins, v.draws, v.losses),
            word: v.word.map(|w| w.as_str().to_owned()),
            cp: v.cp,
            their_slip: v.their_slip,
            best: v.best.as_ref().map(GameMention::from),
            worst: v.worst.as_ref().map(GameMention::from),
        }
    }
}

/// One opening with one colour, as its own page (Step 10ax): the line that plays on the board, how
/// he scores, his best and worst game, the variations he played and the ones he never did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpeningPage {
    pub family: String,
    /// "white" or "black".
    pub side: String,
    pub line: Vec<LineMoveView>,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// Win-chance points his first 10 moves gave up on average; `None` before any analysis.
    pub avg_loss: Option<f64>,
    /// The engine's word on the family's own line for his side.
    pub word: Option<String>,
    pub cp: Option<i32>,
    pub their_slip: bool,
    pub best: Option<GameMention>,
    pub worst: Option<GameMention>,
    /// The named variations he played, most played first.
    pub variations: Vec<VariationView>,
    /// Every other named variation of the book, the shortest first (Step 10br: all of them).
    pub never: Vec<VariationView>,
    /// "white" or "black": who makes the last move of the opening's line (Step 10br). `None` for a
    /// name the book lacks.
    pub chooser: Option<String>,
    /// "1 in N games" of players under 1000; `None` for one too rare to say.
    pub one_in: Option<u32>,
    /// The user's own rating is under 1000 too, so "at your level" is true.
    pub at_level: bool,
    /// The user's best move after the opening, when the other side chose it.
    pub reply: Option<LineMoveView>,
    /// What the other side then answers; `None` when too few games are known.
    pub answers: Option<AnswersView>,
    /// What the opening is about; `None` when Wikibooks has no page on it.
    pub idea: Option<IdeaView>,
}

/// What players answer to an opening, the most usual first (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnswersView {
    /// "under1000", or "everyone" when too few players under 1000 were counted.
    pub who: String,
    /// The games that were counted.
    pub games: u32,
    pub rows: Vec<AnswerView>,
}

/// One answer: how many of 100 players make it, and the user's best move after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnswerView {
    pub san: String,
    pub of_100: u32,
    pub reply: Option<String>,
}

/// One line on the idea of an opening, shortened from its Wikibooks page (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IdeaView {
    pub text: String,
    pub url: String,
}

impl From<&coach_core::opening_pages::FamilyPage> for OpeningPage {
    fn from(p: &coach_core::opening_pages::FamilyPage) -> Self {
        Self {
            family: p.family.clone(),
            side: color_text(p.color),
            line: p.line.iter().map(LineMoveView::from).collect(),
            games: p.games,
            wins: p.wins,
            draws: p.draws,
            losses: p.losses,
            score: score_of(p.wins, p.draws, p.losses),
            avg_loss: p.avg_loss,
            word: p.word.map(|w| w.as_str().to_owned()),
            cp: p.cp,
            their_slip: p.their_slip,
            best: p.best.as_ref().map(GameMention::from),
            worst: p.worst.as_ref().map(GameMention::from),
            variations: p.variations.iter().map(VariationView::from).collect(),
            never: p.never.iter().map(VariationView::from).collect(),
            chooser: p.chooser.map(color_text),
            one_in: p.one_in,
            at_level: p.at_level,
            reply: p.after.reply.as_ref().map(|m| LineMoveView {
                san: m.san.clone(),
                uci: m.uci.clone(),
                fen: m.fen.clone(),
                says: m.says.clone(),
            }),
            answers: p.after.answers.as_ref().map(|a| AnswersView {
                who: a.who.as_str().to_owned(),
                games: a.games,
                rows: a
                    .rows
                    .iter()
                    .map(|r| AnswerView {
                        san: r.san.clone(),
                        of_100: r.of_100,
                        reply: r.reply.clone(),
                    })
                    .collect(),
            }),
            idea: p.idea.map(|i| IdeaView {
                text: i.text.to_owned(),
                url: i.url(),
            }),
        }
    }
}

/// One row of the Openings search (Step 10ax): an opening of the book, or one variation of one,
/// with what he scores in it when he played it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpeningHit {
    pub family: String,
    /// The variation that matched; `None` when the family's name did.
    pub variation: Option<String>,
    pub games: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// Win-chance points his first 10 moves gave up on average; `None` before any analysis.
    pub avg_loss: Option<f64>,
}

/// The Openings screen: the user's own openings "As White" and "As Black", and every opening of the
/// book (Step 10br).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpeningFamilies {
    pub white: Vec<FamilyView>,
    pub black: Vec<FamilyView>,
    /// Every opening of the book, the most common first.
    pub all: Vec<BookOpeningView>,
    /// The games by players under 1000 behind "1 in N".
    pub counted: u32,
}

/// One opening of the book in the list of all of them (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BookOpeningView {
    pub family: String,
    /// Its own line: "1. e4 e5 2. Nf3 Nc6 3. d4".
    pub moves: String,
    /// "white" or "black": who makes the last move of the line, and so chooses the opening.
    pub chooser: String,
    /// "1 in N games" of players under 1000; `None` for one too rare to say.
    pub one_in: Option<u32>,
}

impl From<&coach_core::opening_pages::BookOpening> for BookOpeningView {
    fn from(o: &coach_core::opening_pages::BookOpening) -> Self {
        Self {
            family: o.family.to_owned(),
            moves: o.moves.to_owned(),
            chooser: color_text(o.chooser),
            one_in: o.one_in,
        }
    }
}

/// One move of a lesson (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonMoveView {
    pub san: String,
    pub uci: String,
    /// The position after the move.
    pub fen: String,
    /// What it does: "takes the pawn on d4."
    pub says: String,
    /// For a move of the user, what to look for: "Take the pawn back."
    pub ask: Option<String>,
    /// For a move of the user, the hint: "Your knight on f3 moves."
    pub hint: Option<String>,
    /// For an answer of the other side, how many of 100 players make it.
    pub of_100: Option<u32>,
    /// Whose games say so: "under1000" or "everyone".
    pub who: Option<String>,
}

impl From<&coach_core::learn::LessonMove> for LessonMoveView {
    fn from(m: &coach_core::learn::LessonMove) -> Self {
        Self {
            san: m.san.clone(),
            uci: m.uci.clone(),
            fen: m.fen.clone(),
            says: m.says.clone(),
            ask: m.ask.clone(),
            hint: m.hint.clone(),
            of_100: m.usual.map(|(n, _)| n),
            who: m.usual.map(|(_, w)| w.as_str().to_owned()),
        }
    }
}

/// "Learn it" on one opening with one colour (Step 10br): the way in, then the usual answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonView {
    /// "white:Scotch Game", as the address has it.
    pub id: String,
    pub family: String,
    /// The variation it teaches; `None` for the opening's own line.
    pub variation: Option<String>,
    pub side: String,
    pub line: Vec<LessonMoveView>,
    /// One for each usual answer; each starts where `line` ends.
    pub rounds: Vec<Vec<LessonMoveView>>,
    /// How often it was played from memory on its day.
    pub done: u32,
    /// The last of those days, `2026-12-25`.
    pub last_done: Option<String>,
    /// Never learned, or due on or before today: a run from memory counts.
    pub due: bool,
    /// The day it comes back, once it was learned.
    pub due_on: Option<String>,
}

impl LessonView {
    /// `answered` are the days it was played from memory, as the store lists them.
    pub fn from_core(
        subject: &coach_core::learn::Subject,
        lesson: &coach_core::learn::Lesson,
        review: Option<&ReviewItem>,
        today: Date,
        answered: &[Date],
    ) -> Self {
        let moves = |list: &[coach_core::learn::LessonMove]| {
            list.iter().map(LessonMoveView::from).collect()
        };
        Self {
            id: subject.id(),
            family: subject.family.clone(),
            variation: subject.variation.clone(),
            side: color_text(subject.color),
            line: moves(&lesson.line),
            rounds: lesson.rounds.iter().map(|r| moves(r)).collect(),
            done: u32::try_from(answered.len()).unwrap_or(u32::MAX),
            last_done: answered.iter().max().map(|d| date_text(*d)),
            due: coach_core::opening_drills::is_due(review, today),
            due_on: review.map(|r| date_text(r.due)),
        }
    }
}

/// An opening the user has learned, and when it comes back (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LessonRow {
    pub id: String,
    pub family: String,
    pub variation: Option<String>,
    pub side: String,
    pub due: bool,
    pub due_on: String,
}

/// The lessons among the review keys, those due first and the earliest day first; a drill's key and
/// a name the book no longer has are left out.
pub fn lesson_rows(reviews: &[(String, ReviewItem)], today: Date) -> Vec<LessonRow> {
    let mut out: Vec<LessonRow> = reviews
        .iter()
        .filter_map(|(key, item)| {
            let s = coach_core::learn::Subject::of_key(key)?;
            coach_core::opening_pages::in_book(&s.family, s.variation.as_deref()).then(|| {
                LessonRow {
                    id: s.id(),
                    side: color_text(s.color),
                    family: s.family,
                    variation: s.variation,
                    due: item.due <= today,
                    due_on: date_text(item.due),
                }
            })
        })
        .collect();
    out.sort_by(|a, b| a.due_on.cmp(&b.due_on).then(a.id.cmp(&b.id)));
    out
}

/// One move of an opening tree (Step 10p).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct TreeNodeView {
    pub uci: String,
    pub san: String,
    /// The half-move's index in the game: 0 is White's first move.
    pub ply: u32,
    /// "white" or "black": who plays it.
    pub mover: String,
    /// Games that played this move after the same moves.
    pub games: u32,
    /// Games that reached the position before this move ("14 of 24").
    pub of: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Points per finished game, 0 to 1.
    pub score: Option<f64>,
    /// The position after the move is one the opening book names.
    pub book: bool,
    /// The position after the move.
    pub fen: String,
    /// What the move does, in a few words (Step 10ax); it never names a move.
    pub says: String,
    /// The words that list exactly these games on the Games screen.
    pub search: String,
    /// His first Inaccuracy-or-worse is this move in 2 or more games (Step 10q).
    pub slip: Option<SlipMark>,
    pub children: Vec<TreeNodeView>,
}

/// "You often slip here: 3 of 5 games" on a node of his own moves, with the drill that fixes it
/// (Step 10q).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SlipMark {
    /// Games whose first slip is this move.
    pub games: u32,
    /// Games that reached the position before it.
    pub of: u32,
    /// The drill line's id.
    pub drill: String,
}

/// The tree of one family with one colour (Step 10p).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpeningTree {
    pub family: String,
    /// "white" or "black".
    pub side: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub score: Option<f64>,
    /// The words that list the family's games with this colour.
    pub search: String,
    pub children: Vec<TreeNodeView>,
}

/// One move of a drill line (Step 10q).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DrillStepView {
    pub uci: String,
    pub san: String,
}

/// One drill line in a list: where he slips and what the better move is not told.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DrillLineRow {
    pub id: String,
    pub family: String,
    /// "white" or "black".
    pub side: String,
    /// "After 1.e4 d5 2.exd5 Qxd5 3.Nc3 you often play 3...Qa5." (the better move is not shown)
    pub text: String,
    pub slip_games: u32,
    pub of_games: u32,
    /// Never practised, or due on or before today.
    pub due: bool,
    /// The day it is due again, when it has been practised.
    pub due_on: Option<String>,
}

/// The drill lines of his games, the ones to do now first (Step 10q).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DrillLines {
    pub due: Vec<DrillLineRow>,
    pub later: Vec<DrillLineRow>,
}

/// One drill line to play: his usual moves, the position of the question, and the line the
/// screen judges his moves against (Step 10q).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DrillLineView {
    pub id: String,
    pub family: String,
    pub side: String,
    /// His usual moves, both sides, from the start to the question.
    pub path: Vec<DrillStepView>,
    /// The position of the question.
    pub fen: String,
    /// What he usually plays there.
    pub slip: DrillStepView,
    pub slip_games: u32,
    pub of_games: u32,
    /// The better move he must find.
    pub answer: DrillStepView,
    /// "book" or "engine".
    pub source: String,
    /// After the answer: their reply first, then his move, and so on.
    pub follow: Vec<DrillStepView>,
    /// The position after each move of `path`: the screen replays his usual moves without an engine.
    pub path_fens: Vec<String>,
    /// The position after the answer, then after each move of `follow`: the screen never needs an
    /// engine to move on.
    pub fens: Vec<String>,
    /// Not due today: the run is practice and does not move the schedule.
    pub practice: bool,
    pub due_on: Option<String>,
    /// How often it was answered on its day (Step 10bi); practice runs are not counted.
    pub done: u32,
    /// The last of those days, `2026-12-10`.
    pub last_done: Option<String>,
}

/// What a finished run did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct DrillAnswer {
    pub quality: u8,
    pub practice: bool,
    /// When the line comes back (unchanged for practice).
    pub next_due: String,
}

/// "1.e4 d5 2.exd5": the SAN moves of a line from the start, with move numbers.
pub fn numbered_line(sans: &[&str]) -> String {
    let mut out = Vec::new();
    for (i, san) in sans.iter().enumerate() {
        if i.is_multiple_of(2) {
            out.push(format!("{}.{san}", i / 2 + 1));
        } else {
            out.push((*san).to_owned());
        }
    }
    out.join(" ")
}

/// "3...Qa5" or "4.Qb3": one move with its number, at half-move `ply`.
pub fn numbered_move(ply: usize, san: &str) -> String {
    if ply.is_multiple_of(2) {
        format!("{}.{san}", ply / 2 + 1)
    } else {
        format!("{}...{san}", ply / 2 + 1)
    }
}

fn step_view(s: &coach_core::opening_drills::Step) -> DrillStepView {
    DrillStepView {
        uci: s.uci.clone(),
        san: s.san.clone(),
    }
}

fn side_name(color: coach_core::model::Color) -> &'static str {
    if color == coach_core::model::Color::White {
        "white"
    } else {
        "black"
    }
}

impl DrillLineRow {
    pub fn from_core(
        d: &coach_core::opening_drills::Drill,
        review: Option<&coach_core::model::ReviewItem>,
        today: Date,
    ) -> Self {
        let sans: Vec<&str> = d.path.iter().map(|s| s.san.as_str()).collect();
        let text = if sans.is_empty() {
            format!(
                "From the start you often play {}.",
                numbered_move(0, &d.slip.san)
            )
        } else {
            format!(
                "After {} you often play {}.",
                numbered_line(&sans),
                numbered_move(sans.len(), &d.slip.san)
            )
        };
        Self {
            id: d.id.clone(),
            family: d.family.clone(),
            side: side_name(d.color).to_owned(),
            text,
            slip_games: d.slip_games,
            of_games: d.of_games,
            due: coach_core::opening_drills::is_due(review, today),
            due_on: review.map(|r| date_text(r.due)),
        }
    }
}

impl DrillLineView {
    pub fn from_core(
        d: &coach_core::opening_drills::Drill,
        review: Option<&coach_core::model::ReviewItem>,
        today: Date,
        answered: &[Date],
    ) -> Self {
        Self {
            done: u32::try_from(answered.len()).unwrap_or(u32::MAX),
            last_done: answered.last().copied().map(date_text),
            id: d.id.clone(),
            family: d.family.clone(),
            side: side_name(d.color).to_owned(),
            path: d.path.iter().map(step_view).collect(),
            fen: d.fen.0.clone(),
            slip: step_view(&d.slip),
            slip_games: d.slip_games,
            of_games: d.of_games,
            answer: step_view(&d.answer),
            source: match d.source {
                coach_core::opening_drills::Source::Book => "book",
                coach_core::opening_drills::Source::Engine => "engine",
            }
            .to_owned(),
            follow: d.follow.iter().map(step_view).collect(),
            path_fens: {
                let mut at = coach_core::model::Fen(coach_core::model::START_FEN.into());
                let mut out = Vec::new();
                for step in &d.path {
                    let Some(next) = at.after_uci(&step.uci) else {
                        break;
                    };
                    out.push(next.0.clone());
                    at = next;
                }
                out
            },
            fens: {
                let mut at = d.fen.clone();
                let mut out = Vec::new();
                for uci in std::iter::once(&d.answer.uci).chain(d.follow.iter().map(|s| &s.uci)) {
                    let Some(next) = at.after_uci(uci) else { break };
                    out.push(next.0.clone());
                    at = next;
                }
                out
            },
            practice: !coach_core::opening_drills::is_due(review, today),
            due_on: review.map(|r| date_text(r.due)),
        }
    }
}

/// The words that list a family's games with a colour, and the first moves of a node: they parse
/// to the family, colour and starts-with filters.
pub fn tree_search(family: &str, side: &str, path: &[String]) -> String {
    let mut words = format!(
        "opening {} {side}",
        family.to_lowercase().replace('\u{2019}', "'")
    );
    if !path.is_empty() {
        words.push_str(" starts with ");
        words.push_str(&path.join(" "));
    }
    words
}

fn tree_node(
    node: &coach_core::tree::Node,
    before: &Fen,
    of: u32,
    family: &str,
    side: &str,
    path: &mut Vec<String>,
) -> TreeNodeView {
    path.push(coach_core::search::san_key(&node.san).to_owned());
    let games = u32::try_from(node.games.len()).unwrap_or(u32::MAX);
    let view = TreeNodeView {
        uci: node.uci.clone(),
        san: node.san.clone(),
        ply: node.ply,
        mover: match node.mover {
            coach_core::model::Color::White => "white",
            coach_core::model::Color::Black => "black",
        }
        .to_owned(),
        games,
        of,
        wins: node.wins,
        draws: node.draws,
        losses: node.losses,
        score: node.score(),
        book: node.book,
        fen: node.fen_after.0.clone(),
        says: coach_core::move_says::does(before, &node.uci).unwrap_or_default(),
        search: tree_search(family, side, path),
        slip: None,
        children: node
            .children
            .iter()
            .map(|c| tree_node(c, &node.fen_after, games, family, side, path))
            .collect(),
    };
    path.pop();
    view
}

impl OpeningTree {
    /// The view of a core tree.
    pub fn from_core(tree: &coach_core::tree::Tree) -> Self {
        let side = match tree.color {
            coach_core::model::Color::White => "white",
            coach_core::model::Color::Black => "black",
        };
        let games = u32::try_from(tree.games.len()).unwrap_or(u32::MAX);
        let finished = tree.wins + tree.draws + tree.losses;
        let mut path = Vec::new();
        Self {
            family: tree.family.clone(),
            side: side.to_owned(),
            games,
            wins: tree.wins,
            draws: tree.draws,
            losses: tree.losses,
            score: (finished > 0).then(|| {
                (f64::from(tree.wins) + f64::from(tree.draws) / 2.0) / f64::from(finished)
            }),
            search: tree_search(&tree.family, side, &[]),
            children: tree
                .children
                .iter()
                .map(|c| {
                    tree_node(
                        c,
                        &Fen(coach_core::model::START_FEN.into()),
                        games,
                        &tree.family,
                        side,
                        &mut path,
                    )
                })
                .collect(),
        }
    }
}

impl OpeningTree {
    /// Put the slip marks of `drills` on the nodes they belong to: a drill's id is his side and the
    /// moves up to and including the slip, which is the path to its node.
    pub fn mark_slips(&mut self, drills: &[coach_core::opening_drills::Drill]) {
        fn walk(
            nodes: &mut [TreeNodeView],
            side: &str,
            path: &mut Vec<String>,
            drills: &[coach_core::opening_drills::Drill],
        ) {
            for node in nodes {
                path.push(node.uci.clone());
                let id = format!("{side}:{}", path.join(" "));
                node.slip = drills.iter().find(|d| d.id == id).map(|d| SlipMark {
                    games: d.slip_games,
                    of: d.of_games,
                    drill: d.id.clone(),
                });
                walk(&mut node.children, side, path, drills);
                path.pop();
            }
        }
        let side = self.side.clone();
        walk(&mut self.children, &side, &mut Vec::new(), drills);
    }
}

/// Mistakes in one analysed game, for the trend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GameTrendPoint {
    #[ts(type = "number")]
    pub game_id: i64,
    #[ts(type = "number")]
    pub played_at: i64,
    /// Your mistakes and blunders in this game.
    pub mistakes: u32,
}

/// The five things on the dashboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Dashboard {
    pub games_total: u32,
    /// 1. Games with an engine score for every position.
    pub games_analysed: u32,
    /// 2. Mistakes per game, oldest first, the last 20 analysed games.
    pub mistakes_per_game: Vec<GameTrendPoint>,
    /// 3. Share of tried puzzles that are solved, 0 to 100; `None` before the first answer.
    pub puzzle_accuracy: Option<f64>,
    pub puzzles_tried: u32,
    /// 4. Reviews due today.
    pub reviews_due: u32,
    /// 5. The opening where your first moves lose the most.
    pub weakest_opening: Option<OpeningRow>,
}

const TREND_GAMES: usize = 20;

impl Dashboard {
    pub fn build(
        games: &[(GameId, StoredGame, Vec<PlyEval>)],
        reviews: &[ReviewItem],
        openings: &[CoreOpeningRow],
        today: Date,
        thresholds: &Thresholds,
    ) -> Self {
        let mut trend: Vec<GameTrendPoint> = Vec::new();
        for (id, game, evals) in games {
            let review = GameReview::build(*id, game, evals, thresholds);
            if review.analysed {
                trend.push(GameTrendPoint {
                    game_id: id.0,
                    played_at: game.played_at.unix_timestamp(),
                    mistakes: review.counts.mistakes + review.counts.blunders,
                });
            }
        }
        trend.sort_by_key(|t| (t.played_at, t.game_id));
        let games_analysed = u32::try_from(trend.len()).unwrap_or(u32::MAX);
        let skip = trend.len().saturating_sub(TREND_GAMES);
        let tried_items: Vec<&ReviewItem> = reviews.iter().filter(|r| tried(r)).collect();
        let solved = tried_items.iter().filter(|r| r.reps > 0).count();
        let puzzle_accuracy =
            (!tried_items.is_empty()).then(|| solved as f64 * 100.0 / tried_items.len() as f64);
        let weakest = openings
            .iter()
            .filter(|o| o.avg_loss.is_some())
            .max_by(|a, b| {
                a.avg_loss
                    .partial_cmp(&b.avg_loss)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.games.cmp(&b.games))
            });
        Self {
            games_total: u32::try_from(games.len()).unwrap_or(u32::MAX),
            games_analysed,
            mistakes_per_game: trend.into_iter().skip(skip).collect(),
            puzzle_accuracy,
            puzzles_tried: u32::try_from(tried_items.len()).unwrap_or(u32::MAX),
            reviews_due: u32::try_from(reviews.iter().filter(|r| r.due <= today).count())
                .unwrap_or(u32::MAX),
            weakest_opening: weakest.map(OpeningRow::from),
        }
    }
}

/// Where the app keeps things, for the Settings screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AppInfo {
    /// The folder with the database and settings. Changed with `COACH_DATA_DIR`, then restart.
    pub data_dir: String,
    /// The engine program the app will run.
    pub engine_path: String,
    /// Whether that program exists.
    pub engine_found: bool,
    /// The app's version, for Settings and About.
    pub version: String,
    /// The commit the app is built from and its day, "88b9137 of 24 Dec 2026" (Step 10bo): two builds of one version looked
    /// the same. `None` in a test build, and when there was no git.
    pub build: Option<String>,
    /// A sentence saying what is wrong when the engine is missing or does not start; `None` when it works.
    pub engine_problem: Option<String>,
}

/// The answer to "is there a newer version?" (Settings, About).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct UpdateInfo {
    /// The running version.
    pub current: String,
    /// The newer version, when there is one.
    pub available: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Step 10bb part 2 (missed mutants): the score of a player's results, and the kinds of mistake
    // Step 10bo: the box said "win chance 98%" beside a card that said 100%
    #[test]
    fn s10bo_8_a_forced_mate_is_the_whole_chance_on_the_graph_as_on_the_card() {
        assert_eq!(eval_point(0, Eval::Mate(3)).white_chance, 100.0);
        assert_eq!(eval_point(0, Eval::Mate(-3)).white_chance, 0.0);
        let level = eval_point(0, Eval::Cp(0)).white_chance;
        assert!((level - 50.0).abs() < 1e-9, "{level}");
        assert!(eval_point(0, Eval::Cp(-900)).white_chance > 0.0);
    }

    #[test]
    fn s10ax_the_score_counts_a_win_one_and_a_draw_half() {
        assert_eq!(score_of(0, 0, 0), None);
        assert_eq!(score_of(1, 0, 0), Some(1.0));
        assert_eq!(score_of(0, 0, 2), Some(0.0));
        assert_eq!(score_of(0, 2, 0), Some(0.5));
        let s = score_of(3, 2, 1).unwrap();
        assert!((s - 4.0 / 6.0).abs() < 1e-9, "{s}");
    }

    // Step 10bb part 2 (missed mutants): the day's new puzzles that are answered already leave the session
    #[test]
    fn s10ax_the_session_walks_only_the_new_puzzles_not_answered_yet() {
        use coach_core::model::PuzzleId;
        let ids = [PuzzleId(1), PuzzleId(2), PuzzleId(3)];
        let pick = coach_core::today::NewPick {
            key: "reason:silly".into(),
            rank: 1,
            ids: ids.to_vec(),
        };
        let thresholds = coach_core::config::Config::default().thresholds();
        let page = today_page(&TodayInputs {
            today: time::Date::from_calendar_date(2026, time::Month::December, 19).unwrap(),
            analysed: 10,
            reviews_due: &[],
            endgames_due: 0,
            lines_due: &[],
            lessons_due: &[],
            new: Some(&pick),
            new_answered: &[PuzzleId(2)],
            games_today: 0,
            game: None,
            sites: vec![],
            thresholds: &thresholds,
        });
        let to: Vec<&str> = page.steps.iter().map(|s| s.to.as_str()).collect();
        assert_eq!(to, ["/puzzles/1", "/puzzles/3"]);
        let new = page.new_puzzles.unwrap();
        assert_eq!((new.ids.len(), new.done), (3, 1));
        // the key names the weakness in the line; two drills due make one stop under Play
        assert_eq!(new.line, "From your biggest weakness: Silly move");
        assert!(!page.steps.iter().any(|s| s.kind == "endgames"));
        let busy = today_page(&TodayInputs {
            today: time::Date::from_calendar_date(2026, time::Month::December, 19).unwrap(),
            analysed: 10,
            reviews_due: &[PuzzleId(7), PuzzleId(8), PuzzleId(9)],
            endgames_due: 2,
            lines_due: &["e4".to_owned()],
            lessons_due: &[],
            new: None,
            new_answered: &[],
            games_today: 0,
            game: None,
            sites: vec![],
            thresholds: &thresholds,
        });
        let stop: Vec<&TodayStep> = busy.steps.iter().filter(|s| s.kind == "endgames").collect();
        assert_eq!(stop.len(), 1);
        assert_eq!(stop[0].label, "Endgame drills (2 due)");
        // 3 puzzles, 2 drills and 1 line are 6 reviews walked
        assert_eq!(busy.done_line, "6 reviews, 0 new puzzles, 0 games");
    }

    #[test]
    fn s10br_14_learned_openings_that_are_due_are_steps_after_the_lines_and_count_as_reviews() {
        use coach_core::learn::Subject;
        let day = |n| time::Date::from_calendar_date(2026, time::Month::December, n).unwrap();
        let item = |due| ReviewItem {
            due,
            ..coach_core::opening_drills::finish(None, 0, day(1)).item
        };
        let key = |id: &str| Subject::read(id).unwrap().key();
        let reviews = [
            (key("white:Scotch Game"), item(day(25))),
            (key("black:Caro-Kann Defense"), item(day(20))),
            (key("white:Ruy Lopez"), item(day(26))),
            // a drill of the user's own slip, and an opening the book no longer has
            ("white:e2e4 e7e5".to_owned(), item(day(20))),
            (key("white:Gone Opening"), item(day(20))),
        ];
        let rows = lesson_rows(&reviews, day(25));
        let seen: Vec<(&str, bool)> = rows.iter().map(|r| (r.id.as_str(), r.due)).collect();
        assert_eq!(
            seen,
            [
                ("black:Caro-Kann Defense", true),
                ("white:Scotch Game", true),
                ("white:Ruy Lopez", false)
            ]
        );
        let thresholds = coach_core::config::Config::default().thresholds();
        let page = today_page(&TodayInputs {
            today: day(25),
            analysed: 10,
            reviews_due: &[],
            endgames_due: 0,
            lines_due: &["white:e2e4 e7e5".to_owned()],
            lessons_due: &rows[..2],
            new: None,
            new_answered: &[],
            games_today: 0,
            game: None,
            sites: vec![],
            thresholds: &thresholds,
        });
        let steps: Vec<(&str, &str)> = page
            .steps
            .iter()
            .map(|s| (s.kind.as_str(), s.to.as_str()))
            .collect();
        assert_eq!(
            steps,
            [
                ("line", "/drill/white:e2e4 e7e5"),
                ("lesson", "/learn/black:Caro-Kann Defense"),
                ("lesson", "/learn/white:Scotch Game")
            ]
        );
        assert_eq!((page.reviews.lines, page.reviews.lessons), (1, 2));
        assert_eq!(page.done_line, "3 reviews, 0 new puzzles, 0 games");
    }

    #[test]
    fn s10ax_the_kinds_with_most_left_to_solve_come_first_whatever_was_solved() {
        let keys: Vec<String> = coach_core::progress::rules()
            .into_iter()
            .map(|r| r.key)
            .filter(|k| k.starts_with("reason:"))
            .collect();
        let puzzle = |group: &str, solved: bool| PuzzleSummary {
            id: 0,
            game_id: 0,
            ply: 0,
            side: "White".into(),
            due: "2026-12-19".into(),
            due_today: false,
            tried: solved,
            solved,
            kind: "mistake".into(),
            themes: vec![],
            phase: String::new(),
            family: String::new(),
            groups: vec![group.to_owned()],
            fen: String::new(),
            last_move: None,
            ever_solved: solved,
            state: "new".into(),
            last_day: None,
            last_at: None,
            tries: 0,
            opponent: String::new(),
            played_at: None,
        };
        // the earlier kind has 3 left of 3; the later one 2 left of 4: the earlier is first
        // (and the other way round for the second pair), so a wrong sum or difference shows
        let mut list = vec![];
        for _ in 0..3 {
            list.push(puzzle(&keys[0], false));
        }
        for i in 0..4 {
            list.push(puzzle(&keys[1], i < 2));
        }
        let kinds = reasons_of(&list);
        assert_eq!(kinds[0].key, keys[0]);
        assert_eq!(kinds[1].key, keys[1]);
        // the later kind has 3 left of 6, the earlier 1 left of 2: the later is first
        let mut list = vec![];
        for i in 0..2 {
            list.push(puzzle(&keys[0], i < 1));
        }
        for i in 0..6 {
            list.push(puzzle(&keys[1], i < 3));
        }
        // 1 left vs 3 left
        let kinds = reasons_of(&list);
        assert_eq!(kinds[0].key, keys[1]);
        assert_eq!(kinds[1].key, keys[0]);
    }

    #[test]
    fn s10ax_the_kinds_of_mistake_are_listed_with_the_most_unsolved_first() {
        let keys: Vec<String> = coach_core::progress::rules()
            .into_iter()
            .map(|r| r.key)
            .filter(|k| k.starts_with("reason:"))
            .collect();
        let (a, b, c) = (&keys[0], &keys[1], &keys[2]);
        let puzzle = |group: &str, solved: bool| PuzzleSummary {
            id: 0,
            game_id: 0,
            ply: 0,
            side: "White".into(),
            due: "2026-12-19".into(),
            due_today: false,
            tried: solved,
            solved,
            kind: "mistake".into(),
            themes: vec![],
            phase: String::new(),
            family: String::new(),
            groups: vec![group.to_owned()],
            fen: String::new(),
            last_move: None,
            ever_solved: solved,
            state: "new".into(),
            last_day: None,
            last_at: None,
            tries: 0,
            opponent: String::new(),
            played_at: None,
        };
        // a: 3 puzzles, all solved (0 left); b: 2 puzzles, none solved (2 left); c: none at all
        let list = vec![
            puzzle(a, true),
            puzzle(a, true),
            puzzle(a, true),
            puzzle(b, false),
            puzzle(b, false),
        ];
        let kinds = reasons_of(&list);
        assert_eq!(kinds.len(), 2, "a kind with no puzzle is left out ({c})");
        assert_eq!(
            (kinds[0].key.as_str(), kinds[0].total, kinds[0].solved),
            (b.as_str(), 2, 0)
        );
        assert_eq!(
            (kinds[1].key.as_str(), kinds[1].total, kinds[1].solved),
            (a.as_str(), 3, 3)
        );
        assert!(kinds.iter().all(|k| !k.label.is_empty()));
    }

    /// Step 10bl: the engine line says what each move does (where it leads is on the card's better
    /// move since Step 10br).
    #[test]
    fn s10bl_11_the_engine_line_says_what_each_move_does() {
        let mut row = PlyEval::bare(0, Eval::Cp(300));
        // Qxd5 takes an undefended knight
        let fen = Fen("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1".into());
        row.best_uci = Some("d1d5".into());
        row.pv = vec!["d1d5".into(), "e8e7".into(), "e1e2".into()];
        let better = better_move(&fen, &row, "e1e2", None, 0).unwrap();
        assert_eq!(better.line_uci, ["d1d5", "e8e7", "e1e2"]);
        assert!(!better.mate);
        let said: Vec<&str> = better.steps.iter().map(|s| s.san.as_str()).collect();
        assert_eq!(said, ["Qxd5", "Ke7", "Ke2"]);
        assert!(
            better.steps[0]
                .does
                .as_deref()
                .unwrap()
                .starts_with("takes the knight on d5")
        );
        assert!(better.steps[0].fen.starts_with("4k3/8/8/3Q4/"));
        // the move that was played is not a better one, and a line that starts elsewhere is not its
        assert_eq!(better_move(&fen, &row, "d1d5", None, 0), None);
        row.best_uci = Some("d1a4".into());
        let other = better_move(&fen, &row, "e1e2", None, 0).unwrap();
        assert_eq!(other.line_uci, ["d1a4"]);
    }

    /// S10br-7 and 8: the card shows six moves, Explore gets the whole mate, or as many moves as the
    /// card's sentence is about.
    #[test]
    fn s10br_7_explore_gets_the_whole_mate_and_the_card_its_first_six_moves() {
        let mut row = PlyEval::bare(0, Eval::Mate(8));
        let fen = Fen("B2k1b1r/5ppp/2Q5/3p4/3Pn3/1PP2N2/P4PPP/4RRK1 w - - 5 18".into());
        let mate = "f3e5 d8e7 c6b7 e7f6 b7f7 f6g5 f2f4 g5h4 e5f3 h4g4 f7e6 g4f4 e6e5 f4g4 h2h3";
        row.best_uci = Some("f3e5".into());
        row.pv = mate.split(' ').map(str::to_owned).collect();
        let better = better_move(&fen, &row, "c6d5", Some(Color::White), 0).unwrap();
        assert_eq!((better.steps.len(), better.line_uci.len()), (6, 15));
        assert!(better.mate);
        // the same line saved without its last move is no mate: six moves, or what the card is about
        row.pv.pop();
        let cut = |about| better_move(&fen, &row, "c6d5", None, about).unwrap();
        assert_eq!((cut(0).line_uci.len(), cut(0).mate), (6, false));
        assert_eq!((cut(3).line_uci.len(), cut(3).steps.len()), (6, 6));
        assert_eq!((cut(9).line_uci.len(), cut(9).steps.len()), (9, 6));
        assert_eq!(cut(40).line_uci.len(), 14);
        // a mate that fits on the card needs no way to the rest of it
        let short = Fen("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1".into());
        row.best_uci = Some("a1a8".into());
        row.pv = vec!["a1a8".into()];
        assert!(!better_move(&short, &row, "e1e2", None, 0).unwrap().mate);
    }

    #[test]
    fn s8_4_swings_are_worded_by_size_and_never_bare_numbers() {
        let cases = [
            (Eval::Cp(50), Eval::Cp(20), "keeps a small edge"),
            (Eval::Cp(100), Eval::Cp(0), "wins about a pawn"),
            (Eval::Cp(200), Eval::Cp(0), "wins about two pawns"),
            (Eval::Cp(300), Eval::Cp(0), "wins a piece"),
            (Eval::Cp(900), Eval::Cp(0), "wins by a lot"),
            (Eval::Mate(3), Eval::Cp(100), "keeps a forced checkmate"),
            (Eval::Mate(3), Eval::Mate(-2), "keeps a forced checkmate"),
            (Eval::Cp(0), Eval::Mate(-1), "avoids being checkmated"),
            (Eval::Mate(2), Eval::Mate(4), "keeps a small edge"),
            (Eval::Cp(0), Eval::Mate(4), "keeps a small edge"),
            (Eval::Mate(-2), Eval::Cp(0), "keeps a small edge"),
        ];
        for (before, after, want) in cases {
            assert_eq!(swing_words(before, after), want, "{before:?} -> {after:?}");
        }
    }

    #[test]
    fn s8_4_hover_text_carries_the_numbers() {
        assert_eq!(eval_hover(Eval::Cp(-180)), "-1.80 (White's view)");
        assert_eq!(eval_hover(Eval::Mate(3)), "White mates in 3");
        assert_eq!(eval_hover(Eval::Mate(-2)), "Black mates in 2");
        assert_eq!(eval_hover(Eval::Mate(0)), "checkmate");
    }

    #[test]
    fn s10y_5_the_bar_label_is_pawns_with_one_decimal_or_the_mate() {
        assert_eq!(eval_label(Eval::Cp(1000)), "+10.0");
        assert_eq!(eval_label(Eval::Cp(-34)), "-0.3");
        assert_eq!(eval_label(Eval::Cp(0)), "+0.0");
        assert_eq!(eval_label(Eval::Mate(3)), "M3");
        assert_eq!(eval_label(Eval::Mate(-2)), "-M2");
        assert_eq!(eval_label(Eval::Mate(0)), "-M0");
    }

    #[test]
    fn s10a_16_the_grade_mirror_has_the_same_names_in_the_same_order() {
        for g in Grade::ALL {
            let core = serde_json::to_string(&g).unwrap();
            let api = serde_json::to_string(&ReviewGrade::from(g)).unwrap();
            assert_eq!(core, api);
        }
        let ts = crate::typescript();
        assert!(
            ts.contains(
                "export type ReviewGrade = \"brilliant\" | \"great\" | \"best\" | \"excellent\" | \"good\" | \"book\" | \"inaccuracy\" | \"mistake\" | \"miss\" | \"blunder\";"
            ),
            "{ts}"
        );
    }

    #[test]
    fn s10j_explore_steps_play_a_line_and_name_each_position() {
        let start = Fen(coach_core::model::START_FEN.to_owned());
        let line: Vec<String> = ["e2e4", "e7e5", "g1f3"].map(String::from).to_vec();
        let steps = explore_steps(&start, &line).unwrap();
        let sans: Vec<&str> = steps.iter().map(|s| s.san.as_str()).collect();
        assert_eq!(sans, ["e4", "e5", "Nf3"]);
        assert_eq!(
            steps[2].fen,
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
        );
        // no moves, no steps
        assert!(explore_steps(&start, &[]).unwrap().is_empty());
    }

    #[test]
    fn s10j_explore_steps_refuse_an_illegal_move_and_a_bad_position() {
        let start = Fen(coach_core::model::START_FEN.to_owned());
        let err = explore_steps(&start, &["e2e5".to_owned()]).unwrap_err();
        assert_eq!(err.code, "illegal_move");
        assert!(err.message.contains("e2e5"));
        // the second move is the bad one: the first is not returned half-way
        let line = ["e2e4", "e2e4"].map(String::from).to_vec();
        assert_eq!(
            explore_steps(&start, &line).unwrap_err().code,
            "illegal_move"
        );
        let err = explore_steps(&Fen("not a fen".to_owned()), &[]).unwrap_err();
        assert_eq!(err.code, "bad_position");
    }

    #[test]
    fn s8_11_dates_cross_the_api_as_iso_text() {
        let d = Date::from_calendar_date(2026, time::Month::March, 5).unwrap();
        assert_eq!(date_text(d), "2026-03-05");
    }

    #[test]
    fn s8_11_the_typescript_declares_the_screen_types() {
        let ts = crate::typescript();
        for name in [
            "GameReview",
            "ReviewMove",
            "BetterMove",
            "LittleBetter",
            "BoardPicture",
            "PictureArrow",
            "Sentence",
            "Trap",
            "ReviewGrade",
            "ReviewAccuracy",
            "AnalysisProgress",
            "QueueStatus",
            "QueueState",
            "PuzzleList",
            "PuzzleView",
            "PuzzleAnswer",
            "OpeningRow",
            "FamilyView",
            "OpeningFamilies",
            "LineMoveView",
            "GameMention",
            "VariationView",
            "OpeningPage",
            "AnswersView",
            "AnswerView",
            "IdeaView",
            "BookOpeningView",
            "LessonMoveView",
            "LessonView",
            "LessonRow",
            "OpeningHit",
            "TreeNodeView",
            "OpeningTree",
            "DrillStepView",
            "DrillLineRow",
            "DrillLines",
            "DrillLineView",
            "DrillAnswer",
            "Dashboard",
            "AppInfo",
            "UpdateInfo",
            "LegalMove",
            "MoveMapView",
            "MapMoveView",
            "MoveHistory",
            "MapContext",
            "ExploreStart",
            "ExploreStep",
            "WeaknessProfile",
            "MomentList",
            "MomentView",
            "MomentFacets",
            "WeaknessGroup",
            "WeaknessWeek",
            "ProgressPage",
            "ProgressChart",
            "ProgressPoint",
            "ProgressKind",
            "ProgressArrow",
            "ProgressSpeed",
            "ProgressTop",
            "ProgressBar",
            "ProgressGameGroup",
            "ProgressTrain",
            "ProgressTrainNow",
            "TodayPage",
            "TodaySite",
            "TodayReviews",
            "TodayNew",
            "TodayGame",
            "TodayStep",
        ] {
            assert!(ts.contains(&format!("export type {name} =")), "{name}");
        }
    }
}
