//! Sets of outside games (Step 10as, the test of part 4): the file a judged set is kept as, the
//! bot made from one colour's moves in it, and the pairing of its twin games. Pure: the file's
//! text and the saved searches are handed in.

use super::{Profile2, one_level, twin};
use crate::human::{GameMove, HumanError, ProfileGame, Wanted, move_number};
use crate::model::{Color, Fen, GameResult, MapLine, Ply, START_FEN};
use std::collections::HashMap;

/// One game of a set.
#[derive(Debug, Clone, PartialEq)]
pub struct SetGame {
    pub id: u64,
    /// Whether White's and Black's moves are studied.
    pub studied: [bool; 2],
    pub white_elo: u32,
    pub black_elo: u32,
    pub result: GameResult,
    pub plies: Vec<Ply>,
}

impl SetGame {
    pub fn studies(&self, color: Color) -> bool {
        self.studied
            .get(usize::from(color == Color::Black))
            .copied()
            .unwrap_or(false)
    }
}

/// The plies of a game written as SAN (or UCI) from the normal start.
fn plies_of_san(sans: &str) -> Result<Vec<Ply>, String> {
    let mut at = Fen(START_FEN.to_owned());
    let mut moves = Vec::new();
    for san in sans.split_whitespace() {
        let uci = at
            .uci_of_san(san)
            .or_else(|| at.legal_ucis().into_iter().find(|u| u == san))
            .ok_or_else(|| format!("cannot read the move {san}"))?;
        at = at
            .after_uci(&uci)
            .ok_or_else(|| format!("cannot play the move {san}"))?;
        moves.push(uci);
    }
    twin::plies_of(&moves).ok_or_else(|| "a move is not legal".to_owned())
}

fn game_of(line: &str) -> Result<SetGame, String> {
    let cells: Vec<&str> = line.split('\t').collect();
    let [id, sides, _, _, white, black, result, sans] = cells.as_slice() else {
        return Err("a line of a set has 8 columns".to_owned());
    };
    let id: u64 = id.parse().map_err(|_| format!("no game id in {id}"))?;
    let broken = |why: String| format!("game {id}: {why}");
    let elo = |text: &str| {
        text.parse::<u32>()
            .map_err(|_| broken(format!("no rating in {text}")))
    };
    Ok(SetGame {
        id,
        studied: [sides.contains('w'), sides.contains('b')],
        white_elo: elo(white)?,
        black_elo: elo(black)?,
        result: match *result {
            "1-0" => GameResult::WhiteWins,
            "0-1" => GameResult::BlackWins,
            "1/2-1/2" => GameResult::Draw,
            _ => GameResult::Unfinished,
        },
        plies: plies_of_san(sans).map_err(broken)?,
    })
}

/// A set's `games.tsv`: id, sides studied (`w`, `b` or `wb`), speed, time control, White's and
/// Black's rating, result, SAN moves. The games, and why each line that was left out was.
pub fn parse(text: &str) -> (Vec<SetGame>, Vec<String>) {
    let mut games = Vec::new();
    let mut skipped = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match game_of(line) {
            Ok(game) => games.push(game),
            Err(why) => skipped.push(why),
        }
    }
    (games, skipped)
}

/// The games that study `color`, in the file's order.
pub fn studying(games: &[SetGame], color: Color) -> Vec<&SetGame> {
    games.iter().filter(|g| g.studies(color)).collect()
}

/// A game as a profile reads `color`'s moves: Book by the opening-book match, no clocks.
pub fn profile_game(game: &SetGame, color: Color) -> ProfileGame {
    let moves = game
        .plies
        .iter()
        .zip(twin::searches(&game.plies))
        .enumerate()
        .filter(|(_, (ply, _))| ply.fen_before.white_to_move() == (color == Color::White))
        .map(
            |(i, (ply, search)): (usize, (&Ply, Option<Wanted>))| GameMove {
                number: move_number(&ply.fen_before),
                book: i < crate::openings::book_plies(&game.plies),
                played: ply.uci.clone(),
                search,
                think: None,
            },
        )
        .collect();
    ProfileGame {
        accuracy: 0.0,
        clock: None,
        moves,
    }
}

/// The bot of one colour of a set: one level, counted from that colour's moves in every game that
/// studies it. `answers` holds the saved searches by `Wanted::key`.
pub fn bot(
    games: &[SetGame],
    color: Color,
    answers: &HashMap<String, Vec<MapLine>>,
    built: &str,
) -> Result<Profile2, HumanError> {
    let read: Vec<ProfileGame> = studying(games, color)
        .into_iter()
        .map(|g| profile_game(g, color))
        .collect();
    one_level(&read, answers, built)
}

/// The real game a twin game of a set is paired with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetPair {
    pub seed: u64,
    /// Its place in the set.
    pub game: usize,
    /// Its length: the per-move rows read the twin game's first this many plies.
    pub plies: usize,
}

/// Pairs the seeds 1 to `count` with games of the set as `twin::pairs` does: seed `s` takes game
/// number `(s - 1) * n / count` of its `n`.
pub fn pairs(games: &[SetGame], count: u64) -> Vec<SetPair> {
    (1..=count)
        .filter_map(|seed| {
            let place = (seed - 1) * games.len() as u64 / count;
            let at = usize::try_from(place).ok()?;
            Some(SetPair {
                seed,
                game: at,
                plies: games.get(at)?.plies.len(),
            })
        })
        .collect()
}
