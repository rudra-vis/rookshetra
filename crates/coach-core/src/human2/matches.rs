//! Matches between any two bots (Step 10as, the test of part 4): a number of games, the colours
//! split half and half, a seed per game, played like twin games (to mate, stalemate, a draw rule
//! or 300 plies; no resigning). And what a rating gap says a match should score.

use super::selfplay::{self, Bot, End, Record};
use super::twin::score_of_end;
use crate::human::HumanError;
use crate::model::{Color, Eval};
use crate::ports::{Engine, Store};

/// One side of a match: the bot it plays White with and the bot it plays Black with.
#[derive(Debug, Clone, Copy)]
pub struct Player<'a> {
    pub white: Bot<'a>,
    pub black: Bot<'a>,
}

/// The colour of the match's first player in the game of `seed`: White in the odd ones.
pub fn colour_of_first(seed: u64) -> Color {
    if seed % 2 == 1 {
        Color::White
    } else {
        Color::Black
    }
}

/// The game of `seed` between `first` and `second`.
pub async fn game<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    first: &Player<'_>,
    second: &Player<'_>,
    seed: u64,
) -> Result<Record, HumanError> {
    let (white, black) = match colour_of_first(seed) {
        Color::White => (first.white, second.black),
        Color::Black => (second.white, first.black),
    };
    selfplay::bot_game(store, engine, white, black, seed).await
}

/// A match as one of its players saw it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tally {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Games stopped at 300 plies.
    pub stopped: u32,
    /// The scores of the games that have one, in percent, summed; and how many have one.
    points: f64,
    scored: u32,
    plies: u64,
}

impl Tally {
    /// Counts a game the player had `color` in. `last` is the eval (White's view) where a stopped
    /// game stopped: it scores the win chance that gives the player.
    pub fn add(&mut self, game: &Record, last: Option<Eval>, color: Color) {
        match game.end {
            End::Won(winner) if winner == color => self.wins += 1,
            End::Won(_) => self.losses += 1,
            End::Drawn | End::Repetition | End::FiftyMoves => self.draws += 1,
            End::Unfinished => self.stopped += 1,
        }
        if let Some(score) = score_of_end(game.end, last, color) {
            self.points += score;
            self.scored += 1;
        }
        self.plies += game.moves.len() as u64;
    }

    pub fn games(&self) -> u32 {
        self.wins + self.draws + self.losses + self.stopped
    }

    /// The player's score in percent.
    pub fn score(&self) -> Option<f64> {
        (self.scored > 0).then(|| self.points / f64::from(self.scored))
    }

    /// The games' average length in moves.
    pub fn average_moves(&self) -> Option<f64> {
        let games = self.games();
        (games > 0).then(|| self.plies as f64 / 2.0 / f64::from(games))
    }
}

/// The score (0 to 1) the Elo formula expects of a player rated `gap` points above the other.
pub fn expected(gap: f64) -> f64 {
    1.0 / (1.0 + 10_f64.powf(-gap / 400.0))
}
