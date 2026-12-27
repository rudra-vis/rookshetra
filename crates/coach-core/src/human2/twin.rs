//! Twin games (Step 10as, part 3): a level of the opponents' profile plays the same level of a
//! profile made from the player's own moves. Every move of those games and of the real ones is
//! judged the same way and read into the same numbers, which `sections` compares row by row.
//! A report, never a gate: nothing here passes or fails anything.

mod rows;
mod tags;

pub use rows::{
    DRAW_SEED, DRAWS, Section, Sides, Stat, TwinRow, Verdict, row, sections, sections_of,
};
pub use tags::{TagRead, tag_read, tag_rows};

use super::pick1::Picker;
use super::selfplay::{self, Bot, End, Record};
use super::{LAST_GAMES, OptKind, Profile2, Step, Turn, step, tiers_of, turn};
use crate::error::EngineError;
use crate::grades::{Grade, game_accuracy, move_accuracy};
use crate::human::{Counted, HumanError, ProfileGame, Tier, Wanted, Whose, move_number};
use crate::material::{find_move, position};
use crate::model::{Color, Eval, Fen, GameResult, MapLine, Ply, START_FEN};
use crate::movemap::grade_map;
use crate::openings;
use crate::ports::{Engine, Store};
use crate::winchance::{GradeThresholds, grade_chance};
use shakmaty::{Position, Role};
use std::collections::HashMap;

/// Twin games of each level, when the time allows: one for each of its real games.
pub const GAMES: u64 = 60;
/// A side this many pawns of material ahead, to the end, has decided the game.
pub const AHEAD: i32 = 3;
/// The move numbers material is read at.
pub const MATERIAL_AT: [u32; 3] = [10, 20, 30];

/// The real game a twin game is paired with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub seed: u64,
    /// Its place among the games, newest first.
    pub game: usize,
    /// The player's colour in it, and in the twin game.
    pub you: Color,
    /// Its length: the per-move rows read the twin game's first this many plies.
    pub plies: usize,
}

/// Pairs each of the seeds 1 to `count` with a real game of the level: seed `s` takes the level's
/// game number `(s - 1) * n / count` of its `n` in ranked order, as the spread report does.
pub fn pairs(games: &[Counted], tier: Tier, count: u64) -> Vec<Pair> {
    // one for every game, in the same order: a counted game has the opponent's moves
    let ranked: Vec<ProfileGame> = games
        .iter()
        .take(LAST_GAMES)
        .filter_map(|c| c.profile(Whose::Opponents))
        .collect();
    let level = tiers_of(&ranked)
        .into_iter()
        .nth(tier.index())
        .unwrap_or_default();
    (1..=count)
        .filter_map(|seed| {
            let place = (seed - 1) * level.len() as u64 / count;
            let at = *level.get(usize::try_from(place).ok()?)?;
            let real = games.get(at)?;
            Some(Pair {
                seed,
                game: at,
                you: real.me,
                plies: real.game.plies.len(),
            })
        })
        .collect()
}

/// The twin game of a pair: your level on the colour you had, the opponents' on the other, played
/// to its end (no resigning) or 300 plies.
pub async fn play<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    yours: &Profile2,
    theirs: &Profile2,
    tier: Tier,
    pair: &Pair,
) -> Result<Record, HumanError> {
    play_with(store, engine, yours, theirs, tier, pair, None).await
}

/// `play` with both bots choosing their moves by `picker` (`None`: the roll, New).
pub async fn play_with<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    yours: &Profile2,
    theirs: &Profile2,
    tier: Tier,
    pair: &Pair,
    picker: Option<Picker>,
) -> Result<Record, HumanError> {
    let bot = |profile| Bot {
        profile,
        tier,
        picker,
    };
    let (you, them) = (bot(yours), bot(theirs));
    let (white, black) = match pair.you {
        Color::White => (you, them),
        Color::Black => (them, you),
    };
    selfplay::bot_game(store, engine, white, black, pair.seed).await
}

/// The plies of a game from the normal start; `None` when a move is not legal.
pub fn plies_of(moves: &[String]) -> Option<Vec<Ply>> {
    let mut at = Fen(START_FEN.to_owned());
    moves
        .iter()
        .map(|uci| {
            let ply = Ply {
                san: at.san_of(uci)?,
                uci: uci.clone(),
                fen_before: at.clone(),
                clock_ms: None,
            };
            at = at.after_uci(uci)?;
            Some(ply)
        })
        .collect()
}

/// The position after the last ply.
pub fn final_position(plies: &[Ply]) -> Option<Fen> {
    plies.last().and_then(|p| p.fen_before.after_uci(&p.uci))
}

/// For each ply the search that judges it, as a profile asks for it: `None` for a Book move (by
/// the app's rule, the opening-book match) and where only one move was legal.
pub fn searches(plies: &[Ply]) -> Vec<Option<Wanted>> {
    let book = openings::book_plies(plies);
    let positions: Vec<Fen> = plies.iter().map(|p| p.fen_before.clone()).collect();
    let moves: Vec<String> = plies.iter().map(|p| p.uci.clone()).collect();
    plies
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (i >= book && p.fen_before.legal_ucis().len() > 1).then(|| Wanted {
                positions: positions.get(..=i).unwrap_or_default().to_vec(),
                moves: moves.get(..i).unwrap_or_default().to_vec(),
            })
        })
        .collect()
}

/// The cheapest enemy piece that attacks a square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lands {
    Pawn,
    /// A knight or a bishop.
    Minor,
    Rook,
    Queen,
    King,
    Nothing,
}

impl Lands {
    pub const ALL: [Lands; 6] = [
        Lands::Pawn,
        Lands::Minor,
        Lands::Rook,
        Lands::Queen,
        Lands::King,
        Lands::Nothing,
    ];
}

/// What can take a knight, bishop, rook or queen where `uci` puts it, on the board after the move;
/// `None` for a pawn or king move.
pub fn lands(fen: &Fen, uci: &str) -> Option<Lands> {
    let pos = position(fen)?;
    let mv = find_move(&pos, uci)?;
    if !matches!(
        mv.role(),
        Role::Knight | Role::Bishop | Role::Rook | Role::Queen
    ) {
        return None;
    }
    let (to, mover) = (mv.to(), pos.turn());
    let after = pos.play(mv).ok()?;
    let board = after.board();
    let attackers = board.attacks_to(to, !mover, board.occupied());
    let any = |role: Role| (attackers & board.by_role(role)).any();
    Some(if any(Role::Pawn) {
        Lands::Pawn
    } else if any(Role::Knight) || any(Role::Bishop) {
        Lands::Minor
    } else if any(Role::Rook) {
        Lands::Rook
    } else if any(Role::Queen) {
        Lands::Queen
    } else if any(Role::King) {
        Lands::King
    } else {
        Lands::Nothing
    })
}

/// One ply, judged.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    pub color: Color,
    pub number: u32,
    /// Book moves and only moves are not searched.
    pub book: bool,
    pub only: bool,
    pub grade: Grade,
    /// 0 to 100, by the app's formula.
    pub accuracy: f64,
    /// The key of the search that judged it.
    pub key: Option<String>,
    /// The searched position and the place of the move played in it: a move a profile counts.
    pub turn: Option<(Turn, usize)>,
    /// For a Hung a piece move (Step 10aj's kind) of a knight, bishop, rook or queen.
    pub hung_on: Option<Lands>,
}

/// Judges every ply of a game from its saved searches, by `Wanted::key`: the real games and the
/// twin games alike. Grades and mistake kinds are the profile's; the accuracy of a move is the
/// app's formula on the win chance the same search says it gave up (100 for Book and only moves).
pub fn judge_game(
    plies: &[Ply],
    answers: &HashMap<String, Vec<MapLine>>,
) -> Result<Vec<Judged>, HumanError> {
    judge(plies, answers, None)
}

/// `judge_game` for a game of which only `side`'s positions were searched: the other side's
/// moves are left unjudged.
pub fn judge_side(
    plies: &[Ply],
    answers: &HashMap<String, Vec<MapLine>>,
    side: Color,
) -> Result<Vec<Judged>, HumanError> {
    judge(plies, answers, Some(side))
}

fn judge(
    plies: &[Ply],
    answers: &HashMap<String, Vec<MapLine>>,
    only: Option<Color>,
) -> Result<Vec<Judged>, HumanError> {
    let book = openings::book_plies(plies);
    let thresholds = GradeThresholds::default();
    plies
        .iter()
        .zip(searches(plies))
        .enumerate()
        .map(|(i, (ply, wanted))| {
            let fen = &ply.fen_before;
            let mut judged = Judged {
                color: if fen.white_to_move() {
                    Color::White
                } else {
                    Color::Black
                },
                number: move_number(fen),
                book: i < book,
                only: i >= book && wanted.is_none(),
                grade: if i < book { Grade::Book } else { Grade::Best },
                accuracy: 100.0,
                key: None,
                turn: None,
                hung_on: None,
            };
            let Some(wanted) = wanted.filter(|_| only.is_none_or(|side| side == judged.color))
            else {
                return Ok(judged);
            };
            let key = wanted.key();
            let missing = || HumanError::Missing(key.clone());
            let lines = answers.get(&key).ok_or_else(missing)?;
            let found = turn(fen, lines).ok_or_else(missing)?;
            let at = found
                .moves
                .iter()
                .position(|m| m.uci == ply.uci)
                .ok_or_else(missing)?;
            let (grade, hung) = found
                .moves
                .get(at)
                .map(|m| (m.grade, m.hung))
                .ok_or_else(missing)?;
            let drop = grade_map(fen, lines, None, false, &thresholds)
                .iter()
                .find(|m| m.uci == ply.uci)
                .map(|m| m.drop)
                .ok_or_else(missing)?;
            judged.grade = grade;
            judged.accuracy = move_accuracy(drop);
            judged.hung_on = if hung { lands(fen, &ply.uci) } else { None };
            judged.turn = Some((found, at));
            judged.key = Some(key);
            Ok(judged)
        })
        .collect()
}

/// Each side's material in pawns (1, 3, 3, 5, 9): White's, Black's.
pub fn material(fen: &Fen) -> [u32; 2] {
    let mut found = [0, 0];
    for c in fen.0.split(' ').next().unwrap_or_default().chars() {
        let value = match c.to_ascii_lowercase() {
            'p' => 1,
            'n' | 'b' => 3,
            'r' => 5,
            'q' => 9,
            _ => continue,
        };
        if let Some(side) = found.get_mut(usize::from(c.is_ascii_lowercase())) {
            *side += value;
        }
    }
    found
}

/// The side that gets `AHEAD` pawns of material ahead and stays there to the last of `positions`,
/// and the move number where that unbroken run begins.
pub fn ahead(positions: &[Fen]) -> Option<(Color, u32)> {
    let lead = |fen: &Fen| {
        let [white, black] = material(fen);
        i64::from(white) - i64::from(black)
    };
    let last = lead(positions.last()?);
    if last.abs() < i64::from(AHEAD) {
        return None;
    }
    let sign = last.signum();
    let from = positions
        .iter()
        .rposition(|f| lead(f) * sign < i64::from(AHEAD))
        .map_or(0, |at| at + 1);
    let color = if sign > 0 { Color::White } else { Color::Black };
    positions.get(from).map(|f| (color, move_number(f)))
}

/// The player's score of a finished game, in percent.
pub fn score_of_result(result: GameResult, you: Color) -> Option<f64> {
    match result {
        GameResult::WhiteWins => Some(if you == Color::White { 100.0 } else { 0.0 }),
        GameResult::BlackWins => Some(if you == Color::Black { 100.0 } else { 0.0 }),
        GameResult::Draw => Some(50.0),
        GameResult::Unfinished => None,
    }
}

/// The player's score of a twin game; one stopped at its length limit counts the win chance the
/// last position's eval (White's view) gives them.
pub fn score_of_end(end: End, last: Option<Eval>, you: Color) -> Option<f64> {
    match end {
        End::Won(color) => Some(if color == you { 100.0 } else { 0.0 }),
        End::Drawn | End::Repetition | End::FiftyMoves => Some(50.0),
        End::Unfinished => last.map(|eval| {
            grade_chance(if you == Color::White {
                eval
            } else {
                eval.flip()
            })
        }),
    }
}

/// What one side of one game did.
#[derive(Debug, Clone, PartialEq)]
pub struct SideRead {
    pub white: bool,
    /// Over all its plies in the window.
    pub accuracy: Option<f64>,
    /// Its counted moves in the window, as the checks measure them.
    pub steps: Vec<Step>,
    /// Counted moves by grade (`Grade::ALL`) and by mistake kind (`OptKind::ALL`).
    pub grades: [u32; 10],
    pub kinds: [u32; 10],
    /// Hung a piece moves by what can take the moved piece (`Lands::ALL`).
    pub hung_on: [u32; 6],
    /// Its material as each of `MATERIAL_AT` begins, where the window reaches it.
    pub material: [Option<u32>; 3],
    /// Its first move.
    pub first: Option<String>,
}

/// What one game showed, from the player's side.
#[derive(Debug, Clone, PartialEq)]
pub struct GameRead {
    pub you: SideRead,
    pub opponent: SideRead,
    /// Whole game: the player's score in percent.
    pub score: Option<f64>,
    /// Whole game: its length in move numbers.
    pub length: u32,
    /// Whole game: who got `AHEAD` pawns ahead for good (true: the player), and at which move.
    pub ahead: Option<(bool, u32)>,
}

fn side(plies: &[Ply], judged: &[Judged], color: Color, window: usize) -> SideRead {
    let within = plies.get(..window.min(plies.len())).unwrap_or_default();
    let mine = || {
        judged
            .iter()
            .take(within.len())
            .filter(|j| j.color == color)
    };
    let accuracies: Vec<f64> = mine().map(|j| j.accuracy).collect();
    let mut read = SideRead {
        white: color == Color::White,
        accuracy: game_accuracy(&accuracies),
        steps: Vec::new(),
        grades: [0; 10],
        kinds: [0; 10],
        hung_on: [0; 6],
        material: [None; 3],
        first: plies
            .iter()
            .find(|p| p.fen_before.white_to_move() == (color == Color::White))
            .map(|p| p.san.clone()),
    };
    for j in mine() {
        let Some((turn, at)) = &j.turn else { continue };
        let Some(found) = step(turn, *at) else {
            continue;
        };
        read.steps.push(found);
        let grade = Grade::ALL.iter().position(|g| *g == j.grade);
        if let Some(count) = grade.and_then(|g| read.grades.get_mut(g)) {
            *count += 1;
        }
        let kind = turn.moves.get(*at).and_then(|m| m.option).map(|o| o.kind);
        let kind = kind.and_then(|k| OptKind::ALL.iter().position(|o| *o == k));
        if let Some(count) = kind.and_then(|k| read.kinds.get_mut(k)) {
            *count += 1;
        }
        let hung = j
            .hung_on
            .and_then(|l| Lands::ALL.iter().position(|o| *o == l));
        if let Some(count) = hung.and_then(|h| read.hung_on.get_mut(h)) {
            *count += 1;
        }
    }
    for (slot, number) in read.material.iter_mut().zip(MATERIAL_AT) {
        *slot = within
            .iter()
            .find(|p| p.fen_before.white_to_move() && move_number(&p.fen_before) == number)
            .and_then(|p| {
                material(&p.fen_before)
                    .get(usize::from(color == Color::Black))
                    .copied()
            });
    }
    read
}

/// Reads a judged game: the per-move numbers over its first `window` plies, the whole-game ones
/// over all of it. `you` is the player's colour.
pub fn read(
    plies: &[Ply],
    judged: &[Judged],
    you: Color,
    window: usize,
    score: impl Into<Option<f64>>,
) -> GameRead {
    let them = match you {
        Color::White => Color::Black,
        Color::Black => Color::White,
    };
    let positions: Vec<Fen> = plies
        .iter()
        .map(|p| p.fen_before.clone())
        .chain(final_position(plies))
        .collect();
    GameRead {
        you: side(plies, judged, you, window),
        opponent: side(plies, judged, them, window),
        score: score.into(),
        length: plies.last().map_or(0, |p| move_number(&p.fen_before)),
        ahead: ahead(&positions).map(|(color, number)| (color == you, number)),
    }
}

/// The eval (White's view) of a game's last position, searched like every other (and saved), for
/// a twin game that stopped at its length limit.
pub async fn last_eval<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    record: &Record,
) -> Result<Option<Eval>, HumanError> {
    let plies = plies_of(&record.moves)
        .ok_or_else(|| EngineError::Failed("an illegal move was played".into()))
        .map_err(|e| HumanError::Engine(e.to_string()))?;
    let Some(last) = final_position(&plies) else {
        return Ok(None);
    };
    if last.finished().is_some() {
        return Ok(None);
    }
    let positions: Vec<Fen> = plies
        .iter()
        .map(|p| p.fen_before.clone())
        .chain(std::iter::once(last.clone()))
        .collect();
    let lines = selfplay::searched(store, engine, &positions, &record.moves).await?;
    let white = last.white_to_move();
    // the best line for the side to move
    Ok(lines.iter().map(|l| l.eval).max_by(|a, b| {
        let of = |e: &Eval| grade_chance(if white { *e } else { e.flip() });
        of(a).total_cmp(&of(b))
    }))
}
