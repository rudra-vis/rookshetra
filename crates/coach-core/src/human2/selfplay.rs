//! Whole games of Step 10as, for its checks: a level against itself, and against Stockfish's
//! weakest level. Every search is saved, so a seed plays the same game again without searching.

use super::pick1::Picker;
use super::{Memory, Piece, Profile2, Step, before_of, check::Pair, pick, pick_drawn, step, turn};
use crate::book;
use crate::history;
use crate::human::{self, HumanError, Profile, SEARCH_DEPTH, SEARCH_NODES, Tier, Wanted};
use crate::levels::{self, SplitMix64};
use crate::material::{find_move, position};
use crate::model::{Color, Fen, Finish, MapLine, START_FEN};
use crate::ports::{Engine, Store};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The games of a level against itself the checks play, with the seeds 1 to this.
pub const GAMES: u64 = 10;
/// The games of a level against Stockfish's weakest level, with the seeds 1 to this.
pub const VERSUS_GAMES: u64 = 30;
/// A game stops here.
pub const MAX_PLIES: usize = 300;
/// Halfmoves without a capture or a pawn move that end a game.
const FIFTY_MOVES: u32 = 100;

/// How a game ended. There is no resigning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Won(Color),
    /// Stalemate, or too little material for either side.
    Drawn,
    Repetition,
    FiftyMoves,
    /// Stopped at `MAX_PLIES`.
    Unfinished,
}

impl End {
    pub fn label(self) -> &'static str {
        match self {
            End::Won(Color::White) => "1-0",
            End::Won(Color::Black) => "0-1",
            End::Drawn | End::Repetition | End::FiftyMoves => "1/2-1/2",
            End::Unfinished => "*",
        }
    }
}

/// A game that was played.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub seed: u64,
    pub moves: Vec<String>,
    pub san: Vec<String>,
    pub end: End,
    /// The rolled moves of White and of Black as the checks measure them; empty for a side that
    /// was not a level.
    pub sides: [Vec<Step>; 2],
}

impl Record {
    /// "1. e4 e5 2. Nf3 ... 0-1".
    pub fn movetext(&self) -> String {
        let mut out = String::new();
        for (number, pair) in (1..).zip(self.san.chunks(2)) {
            let _ = write!(out, "{number}. {} ", pair.join(" "));
        }
        out.push_str(self.end.label());
        out
    }
}

/// How many of the games have moves no other has.
pub fn distinct(games: &[Record]) -> usize {
    games
        .iter()
        .map(|g| g.moves.as_slice())
        .collect::<BTreeSet<_>>()
        .len()
}

/// The saved search of the last of `positions`, else a new one, saved.
pub(super) async fn searched<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    positions: &[Fen],
    moves: &[String],
) -> Result<Vec<MapLine>, HumanError> {
    let wanted = Wanted {
        positions: positions.to_vec(),
        moves: moves.to_vec(),
    };
    let key = wanted.key();
    match store.human_search(&key, SEARCH_DEPTH, SEARCH_NODES).await? {
        Some(lines) => Ok(lines),
        None => human::one(store, engine, &key, &wanted).await,
    }
}

/// The result of the last position, if the game is over there.
fn ended(positions: &[Fen]) -> Option<End> {
    let last = positions.last()?;
    if let Some(finish) = last.finished() {
        return Some(match finish {
            Finish::Win(color) => End::Won(color),
            Finish::Draw => End::Drawn,
        });
    }
    if history::third_occurrence(positions) {
        return Some(End::Repetition);
    }
    let quiet: u32 = last.0.split_whitespace().nth(4)?.parse().ok()?;
    (quiet >= FIFTY_MOVES).then_some(End::FiftyMoves)
}

/// A bot: a level of a profile, and the picker that chooses its moves (`None`: the roll, New).
#[derive(Debug, Clone, Copy)]
pub struct Bot<'a> {
    pub profile: &'a Profile2,
    pub tier: Tier,
    pub picker: Option<Picker>,
}

/// Who plays a side: a bot, or Stockfish's weakest level (`None`).
type Seat<'a> = Option<Bot<'a>>;

/// A level that plays by the roll.
fn rolls(profile: &Profile2, tier: Tier) -> Bot<'_> {
    Bot {
        profile,
        tier,
        picker: None,
    }
}

/// One game; `seats` says who plays White and Black. With `cut`, the game stops once that side
/// (0 White, 1 Black) has made so many rolled moves.
async fn play_out<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    seats: [Seat<'_>; 2],
    seed: u64,
    cut: Option<(usize, usize)>,
) -> Result<Record, HumanError> {
    let mut rng = SplitMix64::new(seed);
    let stockfish = Profile::default();
    let mut memory = [Memory::default(), Memory::default()];
    let mut positions = vec![Fen(START_FEN.to_owned())];
    let mut record = Record {
        seed,
        moves: Vec::new(),
        san: Vec::new(),
        end: End::Unfinished,
        sides: Default::default(),
    };
    while record.moves.len() < MAX_PLIES {
        if let Some((side, moves)) = cut
            && record.sides.get(side).is_some_and(|s| s.len() >= moves)
        {
            break;
        }
        if let Some(end) = ended(&positions) {
            record.end = end;
            break;
        }
        let Some(fen) = positions.last().cloned() else {
            break;
        };
        let broken = || HumanError::Engine(format!("no move in {}", fen.0));
        let side = usize::from(!fen.white_to_move());
        let uci = if let Some(bot) = seats.get(side).copied().flatten() {
            let memory = memory.get_mut(side).ok_or_else(broken)?;
            if let [only] = fen.legal_ucis().as_slice() {
                let piece = position(&fen)
                    .and_then(|pos| find_move(&pos, only))
                    .map_or(Piece::Nothing, |m| Piece::of(m.role()));
                memory.record(piece, None);
                only.clone()
            } else {
                let lines = searched(store, engine, &positions, &record.moves).await?;
                let found = turn(&fen, &lines).ok_or_else(broken)?;
                let book = book::book_moves(&fen, &[], &[]);
                let chosen = match bot.picker {
                    None => pick(bot.profile, bot.tier, &found, &book, memory, &mut rng),
                    Some(picker) => {
                        let before = before_of(&positions, &record.moves, memory);
                        pick_drawn(
                            bot.profile,
                            bot.tier,
                            picker,
                            &fen,
                            &before,
                            &found,
                            &book,
                            &mut rng,
                        )?
                    }
                }
                .ok_or_else(broken)?;
                if chosen.weak.is_some() {
                    let measured = found
                        .moves
                        .iter()
                        .position(|m| m.uci == chosen.uci)
                        .and_then(|at| step(&found, at));
                    if let (Some(measured), Some(steps)) = (measured, record.sides.get_mut(side)) {
                        steps.push(measured);
                    }
                }
                memory.record(chosen.piece, chosen.weak);
                chosen.uci
            }
        } else {
            levels::play_move_after(
                engine,
                &positions,
                &record.moves,
                levels::FIRST_STOCKFISH,
                &stockfish,
                false,
                &mut rng,
            )
            .await
            .map_err(|e| HumanError::Engine(e.to_string()))?
            .ok_or_else(broken)?
        };
        let san = fen.san_of(&uci).ok_or_else(broken)?;
        let next = fen.after_uci(&uci).ok_or_else(broken)?;
        record.san.push(san);
        record.moves.push(uci);
        positions.push(next);
    }
    if record.end == End::Unfinished
        && let Some(end) = ended(&positions)
    {
        record.end = end;
    }
    Ok(record)
}

/// A level against itself, each side with its own memory.
pub async fn game<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    profile: &Profile2,
    tier: Tier,
    seed: u64,
) -> Result<Record, HumanError> {
    let seat = Some(rolls(profile, tier));
    play_out(store, engine, [seat, seat], seed, None).await
}

/// A game between two levels, of one profile or two: `white` against `black`, each with its own
/// memory.
pub async fn twin_game<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    white: (&Profile2, Tier),
    black: (&Profile2, Tier),
    seed: u64,
) -> Result<Record, HumanError> {
    let (white, black) = (rolls(white.0, white.1), rolls(black.0, black.1));
    bot_game(store, engine, white, black, seed).await
}

/// A game between any two bots, each with its own memory, to its end or `MAX_PLIES`.
pub async fn bot_game<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    white: Bot<'_>,
    black: Bot<'_>,
    seed: u64,
) -> Result<Record, HumanError> {
    play_out(store, engine, [Some(white), Some(black)], seed, None).await
}

/// The same game as `game` with the pair's seed, stopped once the paired side has made as many
/// rolled moves as the opponent in the real game; only that side is read.
pub async fn spread_game<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    profile: &Profile2,
    tier: Tier,
    pair: &Pair,
) -> Result<Record, HumanError> {
    let cut = Some((usize::from(pair.side == Color::Black), pair.moves));
    let seat = Some(rolls(profile, tier));
    play_out(store, engine, [seat, seat], pair.seed, cut).await
}

/// A level as `bot` against Stockfish's weakest level.
pub async fn versus<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    profile: &Profile2,
    tier: Tier,
    seed: u64,
    bot: Color,
) -> Result<Record, HumanError> {
    let seat = |color: Color| (bot == color).then(|| rolls(profile, tier));
    play_out(
        store,
        engine,
        [seat(Color::White), seat(Color::Black)],
        seed,
        None,
    )
    .await
}
