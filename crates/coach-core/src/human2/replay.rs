//! Replaying a level on its opponents' own positions: what is measured there, and the numbers
//! picked from it (Step 10as).

use super::{
    AllGames, Calib, DEPTHS, Faced, KAPPAS, Level, Memory, PawnTake, Piece, Player, STEPS, Turn,
};
use crate::grades::Grade;
use crate::levels::SplitMix64;

/// What is measured of one move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub number: u32,
    pub piece: Piece,
    pub weak: bool,
    pub hung: bool,
    /// Graded Best.
    pub best: bool,
    pub given: Option<Piece>,
    /// A weak move that puts a knight, bishop, rook or queen where a pawn takes it.
    pub pawn_take: Option<PawnTake>,
    /// The turn's group of pieces in danger.
    pub danger: usize,
}

/// The move at `at` of a turn, as measured.
pub fn step(turn: &Turn, at: usize) -> Option<Step> {
    let m = turn.moves.get(at)?;
    Some(Step {
        number: turn.number,
        piece: m.piece,
        weak: m.option.is_some(),
        hung: m.hung,
        best: m.grade == Grade::Best,
        given: m.given,
        pawn_take: m.option.and_then(|o| o.kind.pawn_take()),
        danger: turn.danger(),
    })
}

/// The moves the opponents played, game by game.
pub fn played_steps(games: &[&[Faced]]) -> Vec<Vec<Step>> {
    games
        .iter()
        .map(|g| g.iter().filter_map(|f| step(&f.turn, f.played)).collect())
        .collect()
}

fn replay_with(player: &Player<'_>, games: &[&[Faced]], seed: u64) -> Vec<Vec<Step>> {
    (0_u64..)
        .zip(games)
        .map(|(index, game)| {
            // each game has its own seeded stream and starts with an empty memory
            let mut rng = SplitMix64::new(seed.wrapping_mul(1_000_003).wrapping_add(index));
            let mut memory = Memory::default();
            game.iter()
                .filter_map(|f| {
                    let (at, _) = player.roll(&f.turn, &memory, &mut rng)?;
                    let found = step(&f.turn, at)?;
                    memory.record(found.piece, Some(found.weak));
                    Some(found)
                })
                .collect()
        })
        .collect()
}

/// A level plays every position its opponents faced, each game with its own memory.
pub fn replay(all: &AllGames, level: &Level, games: &[&[Faced]], seed: u64) -> Vec<Vec<Step>> {
    replay_with(&Player::new(all, level), games, seed)
}

/// A game of at least this many moves counts for the spread between games.
pub const LONG_GAME: usize = 12;
/// The moves since the last mistake, in the five groups they are read in.
pub const DANGER: [&str; 4] = ["0-1", "2", "3", "4+"];
pub const SINCE: [(u32, u32, &str); 5] = [
    (1, 1, "1"),
    (2, 2, "2"),
    (3, 3, "3"),
    (4, 5, "4-5"),
    (6, 9, "6-9"),
];

/// Cases, and how many of them held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Share {
    pub cases: u32,
    pub hits: u32,
}

impl Share {
    fn add(&mut self, hit: bool) {
        self.cases += 1;
        self.hits += u32::from(hit);
    }

    /// In percent; 0 with no case.
    pub fn percent(self) -> f64 {
        if self.cases == 0 {
            0.0
        } else {
            100.0 * f64::from(self.hits) / f64::from(self.cases)
        }
    }
}

/// What a set of games showed. Counts are over every run together; the spreads between games are
/// the average of each run's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Metrics {
    pub moves: Share,
    pub hung: Share,
    /// The moves that put a knight, bishop, rook or queen where a pawn takes it: with a quiet
    /// move, and after a capture.
    pub pawn_takes: [Share; 2],
    /// By `Piece::MOVERS`: the moves made with each piece, and given away.
    pub moved: [Share; 6],
    pub given: [Share; 6],
    /// The move after one made with a piece is made with it again (consecutive move numbers).
    pub same_piece: Share,
    pub after_weak: Share,
    pub after_good: Share,
    pub danger: [Share; 4],
    /// Good-or-better moves that are graded Best.
    pub best: Share,
    pub since: [Share; 5],
    /// The standard deviation between games of the share of weak moves, in points.
    pub weak_spread: f64,
    /// The same for each piece's share of the moves.
    pub piece_spread: [f64; 6],
    /// The games long enough for the spreads, in each run on average.
    pub long_games: f64,
    pub runs: u32,
}

fn deviation(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

impl Metrics {
    /// The share of moves that are mistakes, in percent.
    pub fn weak(&self) -> f64 {
        self.moves.percent()
    }

    /// The average over the six pieces of their spread between games.
    pub fn mean_piece_spread(&self) -> f64 {
        self.piece_spread.iter().sum::<f64>() / 6.0
    }

    fn count_game(&mut self, game: &[Step]) {
        let mut since: Option<u32> = None;
        let mut before: Option<&Step> = None;
        for s in game {
            self.moves.add(s.weak);
            self.hung.add(s.hung);
            for (share, kind) in self
                .pawn_takes
                .iter_mut()
                .zip([PawnTake::Quiet, PawnTake::Capture])
            {
                share.add(s.pawn_take == Some(kind));
            }
            for piece in Piece::MOVERS {
                if let Some(share) = self.moved.get_mut(piece.index()) {
                    share.add(s.piece == piece);
                }
                if let Some(share) = self.given.get_mut(piece.index()) {
                    share.add(s.given == Some(piece));
                }
            }
            if let Some(share) = self.danger.get_mut(s.danger) {
                share.add(s.weak);
            }
            if !s.weak {
                self.best.add(s.best);
            }
            if let Some(n) = since {
                let group = SINCE
                    .iter()
                    .position(|(lo, hi, _)| (*lo..=*hi).contains(&n));
                if let Some(share) = group.and_then(|g| self.since.get_mut(g)) {
                    share.add(s.weak);
                }
            }
            if let Some(last) = before.filter(|last| s.number == last.number.saturating_add(1)) {
                self.same_piece.add(s.piece == last.piece);
                if last.weak {
                    self.after_weak.add(s.weak);
                } else {
                    self.after_good.add(s.weak);
                }
            }
            since = if s.weak {
                Some(1)
            } else {
                since.map(|n| n.saturating_add(1))
            };
            before = Some(s);
        }
    }
}

/// Measures one or more runs of the same set of games.
pub fn measure(runs: &[Vec<Vec<Step>>]) -> Metrics {
    let mut found = Metrics::default();
    for run in runs {
        let mut weak = Vec::new();
        let mut pieces: [Vec<f64>; 6] = Default::default();
        for game in run {
            found.count_game(game);
            if game.len() < LONG_GAME {
                continue;
            }
            let n = game.len() as f64;
            weak.push(100.0 * game.iter().filter(|s| s.weak).count() as f64 / n);
            for (piece, shares) in Piece::MOVERS.into_iter().zip(&mut pieces) {
                shares.push(100.0 * game.iter().filter(|s| s.piece == piece).count() as f64 / n);
            }
        }
        found.long_games += weak.len() as f64;
        found.weak_spread += deviation(&weak);
        for (sum, shares) in found.piece_spread.iter_mut().zip(&pieces) {
            *sum += deviation(shares);
        }
        found.runs += 1;
    }
    let n = f64::from(found.runs.max(1));
    found.long_games /= n;
    found.weak_spread /= n;
    for s in &mut found.piece_spread {
        *s /= n;
    }
    found
}

/// The rounds in which the danger factors are counted.
const DANGER_ROUNDS: u64 = 3;
/// The seed of the first danger round; each round has the next.
const DANGER_SEED: u64 = 100;
/// The seeds a pick is read from; the first also sets the scale.
const PICK_SEEDS: [u64; 2] = [1, 2];
const SCALE_ROUNDS: usize = 2;

/// Counts a level's numbers by replaying its own positions with fixed seeds.
///
/// Danger: in three rounds with only the counted chances, each group's factor is multiplied by
/// the opponents' share of mistakes there over the bot's. Then for every steadiness and every
/// depth and step of the PRNG from the short lists, a scale holds the bot's share of mistakes at
/// the opponents' (two rounds), and the pick is the one closest to the opponents in the spread of
/// that share between games and in the chance of a mistake by moves since the last one.
pub fn calibrate(all: &AllGames, level: &Level, games: &[&[Faced]]) -> Calib {
    let real = measure(&[played_steps(games)]);
    let factor = level.factor(all);
    let run = |calib: &Calib, seed: u64| {
        replay_with(&Player::with(all, level, calib, factor), games, seed)
    };
    let mut base = Calib::default();
    for round in 0..DANGER_ROUNDS {
        let bot = measure(&[run(&base, DANGER_SEED + round)]);
        for (group, f) in base.danger.iter_mut().enumerate() {
            let (theirs, ours) = (real.danger.get(group), bot.danger.get(group));
            if let (Some(theirs), Some(ours)) = (theirs, ours)
                && ours.hits > 0
            {
                *f *= theirs.percent() / ours.percent();
            }
        }
    }
    let picks = std::iter::once((3, 0)).chain(
        DEPTHS
            .into_iter()
            .flat_map(|depth| STEPS.into_iter().map(move |step| (depth, step))),
    );
    let picks: Vec<(u32, u32)> = picks.collect();
    let mut best: Option<(f64, Calib)> = None;
    for kappa in KAPPAS {
        for &(depth, step) in &picks {
            let mut calib = Calib {
                kappa,
                depth,
                step,
                scale: 1.0,
                danger: base.danger,
            };
            for _ in 0..SCALE_ROUNDS {
                let bot = measure(&[run(&calib, PICK_SEEDS[0])]);
                if bot.weak() > 0.0 {
                    calib.scale *= real.weak() / bot.weak();
                }
            }
            let bot = measure(&PICK_SEEDS.map(|seed| run(&calib, seed)));
            // one point of spread weighs as much as three of a chance by moves since a mistake
            let loss = (bot.weak_spread - real.weak_spread).powi(2)
                + bot
                    .since
                    .iter()
                    .zip(&real.since)
                    .map(|(b, r)| {
                        let b = if b.cases == 0 { 0.0 } else { b.percent() };
                        ((b - r.percent()) / 3.0).powi(2)
                    })
                    .sum::<f64>();
            if best.as_ref().is_none_or(|(least, _)| loss < *least) {
                best = Some((loss, calib));
            }
        }
    }
    best.map_or(base, |(_, calib)| calib)
}
