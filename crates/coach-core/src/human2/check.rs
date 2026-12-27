//! The checks of Step 10as, shared by `coach profile check` and the "Human levels v2" part of
//! `make oracle`: the table of checks (`docs/levels.md`), row by row, on a level against its own
//! opponents.

use super::{
    AllGames, Faced, LAST_GAMES, Level, Memory, Metrics, Piece, Profile2, Share, Step, calibrate,
    faced, measure, pick, played_steps, replay, tiers_of, turn,
};
use crate::book;
use crate::human::{HumanError, ProfileGame, Tier};
use crate::levels::SplitMix64;
use crate::model::{Color, Fen, MapLine};
use std::collections::{BTreeMap, HashMap};

/// A level replays its opponents' positions with the seeds 1 to this.
pub const SEEDS: u64 = 20;
/// Room for the rounding of shares that sit exactly on a bar.
const ROUNDING: f64 = 1e-9;

/// What a row asks of the bot's number against the opponents'.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bar {
    /// Between these times the opponents'.
    Times(f64, f64),
    /// At most this many times the opponents'.
    AtMost(f64),
    /// Within this many points of the opponents'.
    Within(f64),
}

impl Bar {
    fn holds(self, theirs: f64, ours: f64) -> bool {
        match self {
            // what the opponents never did the bot may not do either
            Bar::Times(..) if theirs == 0.0 => ours == 0.0,
            Bar::Times(low, high) => {
                ours >= low * theirs - ROUNDING && ours <= high * theirs + ROUNDING
            }
            Bar::AtMost(high) => ours <= high * theirs + ROUNDING,
            Bar::Within(points) => (ours - theirs).abs() <= points + ROUNDING,
        }
    }

    pub fn label(self) -> String {
        match self {
            Bar::Times(low, high) => format!("{low}-{high}x"),
            Bar::AtMost(high) => format!("at most {high}x"),
            Bar::Within(points) => format!("within {points}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub theirs: f64,
    pub ours: f64,
    pub bar: Bar,
    pub pass: bool,
}

impl Row {
    fn new(name: String, theirs: f64, ours: f64, bar: Bar) -> Row {
        Row {
            pass: bar.holds(theirs, ours),
            name,
            theirs,
            ours,
            bar,
        }
    }

    fn shares(name: impl Into<String>, theirs: Share, ours: Share, bar: Bar) -> Row {
        Row::new(name.into(), theirs.percent(), ours.percent(), bar)
    }
}

/// The 27 rows read from a level's positions: what its opponents played there against what the
/// bot played. Shares are in percent.
pub fn rows(real: &Metrics, bot: &Metrics) -> Vec<Row> {
    let mut rows = Vec::new();
    for (piece, (theirs, ours)) in Piece::MOVERS
        .into_iter()
        .zip(real.given.into_iter().zip(bot.given))
        .filter(|(piece, _)| *piece != Piece::King)
    {
        let name = format!("{}s given away", piece.name());
        rows.push(Row::shares(name, theirs, ours, Bar::Times(0.5, 1.5)));
    }
    for (piece, (theirs, ours)) in Piece::MOVERS
        .into_iter()
        .zip(real.moved.into_iter().zip(bot.moved))
    {
        let name = format!("{} moves", piece.name());
        rows.push(Row::shares(name, theirs, ours, Bar::Within(4.0)));
    }
    rows.push(Row::shares(
        "hung pieces",
        real.hung,
        bot.hung,
        Bar::AtMost(1.3),
    ));
    for (name, (theirs, ours)) in ["quiet move", "after a capture"]
        .into_iter()
        .zip(real.pawn_takes.into_iter().zip(bot.pawn_takes))
    {
        // in percent of the moves, which is per 100 moves
        let name = format!("pieces put where a pawn takes them, {name}");
        rows.push(Row::shares(name, theirs, ours, Bar::Times(0.5, 1.5)));
    }
    rows.push(Row::shares(
        "same piece on the next move",
        real.same_piece,
        bot.same_piece,
        Bar::Within(3.0),
    ));
    rows.push(Row::shares(
        "weak move after a weak move",
        real.after_weak,
        bot.after_weak,
        Bar::Within(4.0),
    ));
    rows.push(Row::shares(
        "weak move after a good move",
        real.after_good,
        bot.after_good,
        Bar::Within(4.0),
    ));
    for (group, (theirs, ours)) in super::replay::DANGER
        .into_iter()
        .zip(real.danger.into_iter().zip(bot.danger))
    {
        let name = format!("weak moves with {group} pieces in danger");
        rows.push(Row::shares(name, theirs, ours, Bar::Within(10.0)));
    }
    rows.push(Row::shares(
        "best move among good moves",
        real.best,
        bot.best,
        Bar::Within(5.0),
    ));
    for ((low, _, group), (theirs, ours)) in super::replay::SINCE
        .into_iter()
        .zip(real.since.into_iter().zip(bot.since))
    {
        let moves = if low == 1 && group == "1" {
            "move"
        } else {
            "moves"
        };
        let name = format!("weak move {group} {moves} after a mistake");
        rows.push(Row::shares(name, theirs, ours, Bar::Within(5.0)));
    }
    rows
}

/// The games of a level the spread report plays, one for each reading.
pub const SPREAD_GAMES: u64 = 40;
/// Draws behind the range a perfect copy's ratio falls in, and their seed.
const DRAWS: usize = 2_000;
const DRAW_SEED: u64 = 7;

/// The real game a spread game is cut to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub seed: u64,
    /// The opponent's colour in it: the side of the spread game that is read.
    pub side: Color,
    /// The opponent's rolled moves in it: the spread game stops once that side has made as many.
    pub moves: usize,
}

/// Pairs each of the seeds 1 to `count` with a real game of the level: seed `s` takes the level's
/// game number `(s - 1) * n / count` of its `n` in ranked order, so the pairs spread over all of
/// them. A game in which the opponent had no rolled move is left out.
pub fn pairs(games: &[ProfileGame], rolled: &[Vec<Faced>], tier: Tier, count: u64) -> Vec<Pair> {
    let places: Vec<(Color, usize)> = tiers_of(games)
        .into_iter()
        .nth(tier.index())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|at| {
            let moves = rolled.get(at)?.len();
            // the opponent is the side to move in every position they faced
            let fen = games
                .get(at)?
                .moves
                .iter()
                .find_map(|m| m.search.as_ref()?.positions.last())?;
            let side = if fen.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            (moves > 0).then_some((side, moves))
        })
        .collect();
    (1..=count)
        .filter_map(|seed| {
            let place = (seed - 1) * places.len() as u64 / count;
            let (side, moves) = *places.get(usize::try_from(place).ok()?)?;
            Some(Pair { seed, side, moves })
        })
        .collect()
}

/// How much games differ from one another in one share, the bot's against the opponents'.
/// Reported, never gated: even the opponents' own games fail a fixed bar (docs/levels.md).
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadRow {
    pub name: String,
    /// The standard deviation between the opponents' games, in points, and between the bot's.
    pub theirs: f64,
    pub ours: f64,
    /// The bot's over the opponents'.
    pub ratio: f64,
    /// The ratio of two sets drawn from the opponents' own games falls in this range 95% of the
    /// time: what a perfect copy would show.
    pub low: f64,
    pub high: f64,
}

impl SpreadRow {
    pub fn inside(&self) -> bool {
        self.ratio >= self.low - ROUNDING && self.ratio <= self.high + ROUNDING
    }
}

/// A game's share of weak moves and of each piece's moves, in percent; `None` for a game without
/// a move.
fn shares(game: &[Step]) -> Option<[f64; 7]> {
    if game.is_empty() {
        return None;
    }
    let of = |held: &dyn Fn(&Step) -> bool| {
        100.0 * game.iter().filter(|s| held(s)).count() as f64 / game.len() as f64
    };
    let mut out = [of(&|s| s.weak); 7];
    for (share, piece) in out.iter_mut().skip(1).zip(Piece::MOVERS) {
        *share = of(&|s| s.piece == piece);
    }
    Some(out)
}

/// The sample standard deviation of share `at` between the games.
fn deviation(games: &[&[f64; 7]], at: usize) -> f64 {
    if games.len() < 2 {
        return 0.0;
    }
    let values = || games.iter().map(|g| g.get(at).copied().unwrap_or(0.0));
    let mean = values().sum::<f64>() / games.len() as f64;
    (values().map(|v| (v - mean).powi(2)).sum::<f64>() / (games.len() - 1) as f64).sqrt()
}

fn ratio(ours: f64, theirs: f64) -> f64 {
    ours / theirs.max(1e-9)
}

/// The 7 spread rows: how much the bot's games differ from one another, in the share of weak moves
/// and of each piece's moves, against the opponents' games, with the range the ratio of two sets
/// of as many games drawn (with replacement) from the opponents' own falls in 95% of the time.
pub fn spread_report(real: &[Vec<Step>], bot: &[Vec<Step>]) -> Vec<SpreadRow> {
    let real: Vec<[f64; 7]> = real.iter().filter_map(|g| shares(g)).collect();
    let bot: Vec<[f64; 7]> = bot.iter().filter_map(|g| shares(g)).collect();
    let mut rng = SplitMix64::new(DRAW_SEED);
    let mut draw = |n: usize| -> Vec<&[f64; 7]> {
        (0..n)
            .filter_map(|_| real.get(rng.below(real.len())))
            .collect()
    };
    let mut ratios: [Vec<f64>; 7] = Default::default();
    for _ in 0..DRAWS {
        let (ours, theirs) = (draw(bot.len()), draw(real.len()));
        for (at, found) in ratios.iter_mut().enumerate() {
            found.push(ratio(deviation(&ours, at), deviation(&theirs, at)));
        }
    }
    let (real, bot): (Vec<_>, Vec<_>) = (real.iter().collect(), bot.iter().collect());
    let names = std::iter::once("spread of weak moves between games".to_owned()).chain(
        Piece::MOVERS
            .into_iter()
            .map(|p| format!("spread of {} moves between games", p.name())),
    );
    names
        .zip(ratios)
        .enumerate()
        .map(|(at, (name, mut found))| {
            found.sort_by(f64::total_cmp);
            let quantile = |share: f64| {
                found
                    .get((share * DRAWS as f64) as usize)
                    .copied()
                    .unwrap_or(0.0)
            };
            let (theirs, ours) = (deviation(&real, at), deviation(&bot, at));
            SpreadRow {
                name,
                theirs,
                ours,
                ratio: ratio(ours, theirs),
                low: quantile(0.025),
                high: quantile(0.975),
            }
        })
        .collect()
}

/// The games of a level, from the rolled moves of the newest 100.
pub fn level_games<'a>(
    games: &[ProfileGame],
    rolled: &'a [Vec<Faced>],
    tier: Tier,
) -> Vec<&'a [Faced]> {
    tiers_of(games)
        .into_iter()
        .nth(tier.index())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|at| rolled.get(at).map(Vec::as_slice))
        .collect()
}

/// What a level's opponents did on their positions, and what the level does on the same ones.
pub fn replayed(profile: &Profile2, tier: Tier, games: &[&[Faced]]) -> (Metrics, Metrics) {
    let level = profile.level(tier);
    let runs: Vec<_> = (1..=SEEDS)
        .map(|seed| replay(&profile.all, level, games, seed))
        .collect();
    (measure(&[played_steps(games)]), measure(&runs))
}

/// The same rows on games the level was not built from: every other of the newest 100 games, by
/// age, builds the tables and the level, the others are read; then the halves change places and
/// the two readings are averaged.
pub fn held_out(
    games: &[ProfileGame],
    answers: &HashMap<String, Vec<MapLine>>,
) -> Result<[Vec<Row>; 3], HumanError> {
    if games.len() < LAST_GAMES {
        return Err(HumanError::TooFewNew(games.len()));
    }
    let rolled = faced(games, answers)?;
    let tiers = tiers_of(games);
    // `games` comes newest first; the oldest game is in the first half
    let half = |at: usize| (LAST_GAMES - 1).saturating_sub(at) % 2;
    let mut found: [Vec<Vec<Row>>; 3] = Default::default();
    for fold in 0..2 {
        let mut all = AllGames::default();
        for (_, game) in rolled
            .iter()
            .enumerate()
            .filter(|(at, _)| half(*at) == fold)
        {
            for f in game {
                all.count(&f.turn, f.played);
            }
        }
        for (places, found) in tiers.iter().zip(&mut found) {
            let of = |wanted: bool| -> Vec<&[Faced]> {
                places
                    .iter()
                    .filter(|at| (half(**at) == fold) == wanted)
                    .filter_map(|at| rolled.get(*at).map(Vec::as_slice))
                    .collect()
            };
            let (train, test) = (of(true), of(false));
            let mut level = Level::default();
            for f in train.iter().copied().flatten() {
                level.count(f);
            }
            level.calib = calibrate(&all, &level, &train);
            let runs: Vec<_> = (1..=SEEDS)
                .map(|seed| replay(&all, &level, &test, seed))
                .collect();
            found.push(rows(&measure(&[played_steps(&test)]), &measure(&runs)));
        }
    }
    Ok(found.map(|folds| average(&folds)))
}

/// The rows of two readings, each number averaged and judged again.
fn average(folds: &[Vec<Row>]) -> Vec<Row> {
    let Some(first) = folds.first() else {
        return Vec::new();
    };
    let n = folds.len() as f64;
    first
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let (theirs, ours) = folds
                .iter()
                .filter_map(|f| f.get(at))
                .fold((0.0, 0.0), |(t, o), r| (t + r.theirs, o + r.ours));
            Row::new(row.name.clone(), theirs / n, ours / n, row.bar)
        })
        .collect()
}

/// How often each first move is played over `seeds` seeded starts of a level, from one search of
/// the position (the start position as White, or any other), with no book line practised.
pub fn first_moves(
    profile: &Profile2,
    tier: Tier,
    fen: &Fen,
    lines: &[MapLine],
    seeds: u64,
) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    if let Some(found) = turn(fen, lines) {
        let book = book::book_moves(fen, &[], &[]);
        for seed in 0..seeds {
            let mut rng = SplitMix64::new(seed);
            let memory = Memory::default();
            if let Some(chosen) = pick(profile, tier, &found, &book, &memory, &mut rng) {
                *counts.entry(chosen.uci).or_insert(0) += 1;
            }
        }
    }
    counts
}
