//! Picking the corpus from the sources, with fixed seeds so the same database gives the same
//! picks.

use super::sources::{Row, Web, each_puzzle};
use anyhow::{Result, bail};
use coach_core::levels::SplitMix64;
use coach_core::model::Fen;
use coach_core::testing::oracle::fixtures::{LichessGame, Puzzle};
use std::path::Path;

/// Rating bands: under 1000, 1000 to 1499, 1500 to 1999, 2000 and up; this many from each.
const PER_BAND: usize = 250;
const BANDS: [(u32, u32); 4] = [(0, 999), (1000, 1499), (1500, 1999), (2000, u32::MAX)];
/// Spare puzzles for the threat check, which cannot use a puzzle whose solver is in check.
const EXTRA: usize = 120;
/// Puzzles with more than one mating move at the end, for the answer checker.
const MATES: usize = 100;
const SEED: u64 = 0x10A1_C0DE;
/// (public account, how many of its games). The two bots play mostly amateurs.
pub const ACCOUNTS: [(&str, usize); 3] = [("maia1", 25), ("maia5", 15), ("DrNykterstein", 10)];
pub const SCORE_POSITIONS: usize = 500;

/// A random pick of fixed size from a stream of unknown length.
pub struct Reservoir<T> {
    wanted: usize,
    seen: usize,
    kept: Vec<T>,
    random: SplitMix64,
}

impl<T> Reservoir<T> {
    pub fn new(wanted: usize, seed: u64) -> Self {
        Reservoir {
            wanted,
            seen: 0,
            kept: Vec::new(),
            random: SplitMix64::new(seed),
        }
    }

    pub fn offer(&mut self, item: impl FnOnce() -> T) {
        self.seen += 1;
        if self.kept.len() < self.wanted {
            self.kept.push(item());
        } else {
            let at = self.random.below(self.seen);
            if let Some(slot) = self.kept.get_mut(at) {
                *slot = item();
            }
        }
    }

    pub fn into_vec(self) -> Vec<T> {
        self.kept
    }
}

/// Pieces on the board, kings and pawns included.
pub fn men(fen: &Fen) -> usize {
    fen.0
        .split(' ')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .count()
}

/// The position with its 50-move count at zero, when it has no castling rights left.
fn for_tables(fen: &Fen) -> Option<Fen> {
    let mut f: Vec<&str> = fen.0.split(' ').collect();
    if f.get(2) != Some(&"-") {
        return None;
    }
    *f.get_mut(4)? = "0";
    Some(Fen(f.join(" ")))
}

fn mating_moves(fen: &Fen) -> usize {
    fen.legal_ucis()
        .iter()
        .filter(|u| {
            fen.after_uci(u)
                .is_some_and(|a| a.in_check() && a.legal_ucis().is_empty())
        })
        .count()
}

/// What one pass over the puzzle database gives.
pub struct FromDatabase {
    pub rows: u64,
    pub puzzles: Vec<Puzzle>,
    /// Positions of four pieces or fewer, of five, and of six or seven.
    pub four: Vec<Fen>,
    pub five: Vec<Fen>,
    pub seven: Vec<Fen>,
}

pub fn from_database(database: &Path) -> Result<FromDatabase> {
    let mut bands: Vec<Reservoir<Puzzle>> = (0..BANDS.len())
        .map(|i| Reservoir::new(PER_BAND + EXTRA / BANDS.len(), SEED + i as u64))
        .collect();
    let mut mates = Reservoir::new(MATES, SEED + 10);
    let mut four = Reservoir::new(1500, SEED + 11);
    let mut five = Reservoir::new(400, SEED + 12);
    let mut seven = Reservoir::new(100, SEED + 13);
    let rows = each_puzzle(database, |row: Row| {
        if row.popularity < 90 || row.plays < 1000 {
            return;
        }
        let puzzle = row.puzzle;
        // the endgame positions: the one the solver sees
        let pieces = men(&puzzle.fen);
        if pieces <= 8
            && let Some(fen) = puzzle.position().and_then(|f| for_tables(&f))
        {
            match men(&fen) {
                0..=4 => four.offer(|| fen),
                5 => five.offer(|| fen),
                6 | 7 => seven.offer(|| fen),
                _ => {}
            }
        }
        if puzzle.themes.iter().any(|t| t == "mate")
            && puzzle
                .last_move()
                .is_some_and(|(fen, _)| mating_moves(&fen) >= 2)
        {
            mates.offer(|| Puzzle {
                set: "mate".to_owned(),
                ..puzzle.clone()
            });
        }
        if let Some(band) = BANDS
            .iter()
            .position(|(low, high)| (*low..=*high).contains(&puzzle.rating))
            && let Some(reservoir) = bands.get_mut(band)
        {
            reservoir.offer(|| puzzle);
        }
    })?;
    let mut puzzles = Vec::new();
    let mut extra = Vec::new();
    for band in bands {
        let mut picked = band.into_vec();
        if picked.len() < PER_BAND {
            bail!("a rating band has only {} puzzles", picked.len());
        }
        let spare = picked.split_off(PER_BAND);
        puzzles.extend(picked.into_iter().map(|p| Puzzle {
            set: "sample".to_owned(),
            ..p
        }));
        extra.extend(spare.into_iter().map(|p| Puzzle {
            set: "extra".to_owned(),
            ..p
        }));
    }
    puzzles.extend(extra);
    let sampled: Vec<String> = puzzles.iter().map(|p| p.id.clone()).collect();
    puzzles.extend(
        mates
            .into_vec()
            .into_iter()
            .filter(|p| !sampled.contains(&p.id)),
    );
    Ok(FromDatabase {
        rows,
        puzzles,
        four: four.into_vec(),
        five: five.into_vec(),
        seven: seven.into_vec(),
    })
}

/// The games of the corpus from the public accounts, each once.
pub async fn games(web: &Web) -> Result<Vec<LichessGame>> {
    let mut out: Vec<LichessGame> = Vec::new();
    for (user, wanted) in ACCOUNTS {
        let found = web.games_of(user, wanted * 3).await?;
        let new: Vec<LichessGame> = found
            .into_iter()
            .filter(|g| out.iter().all(|o| o.id != g.id))
            .take(wanted)
            .collect();
        println!("{user}: {} of {wanted} games", new.len());
        if new.len() < wanted {
            bail!(
                "{user} gave only {} analysed games, wanted {wanted}",
                new.len()
            );
        }
        out.extend(new);
    }
    Ok(out)
}

/// Every `n`th item so that `wanted` are taken, spread over the list.
fn spread<T: Clone>(list: &[T], wanted: usize) -> Vec<T> {
    if list.is_empty() || wanted == 0 {
        return Vec::new();
    }
    let step = (list.len() / wanted).max(1);
    list.iter().step_by(step).take(wanted).cloned().collect()
}

/// The positions whose scores are compared: 300 from the games and 200 from the puzzles, among
/// them mates for the side to move, mates against it and finished checkmates.
pub fn score_positions(games: &[Fen], puzzles: &[Puzzle]) -> Vec<Fen> {
    let has = |p: &Puzzle, theme: &str| p.themes.iter().any(|t| t == theme);
    let mating: Vec<Fen> = puzzles
        .iter()
        .filter(|p| has(p, "mate"))
        .filter_map(Puzzle::position)
        .collect();
    // two moves further on, the other side faces the mate
    let mated: Vec<Fen> = puzzles
        .iter()
        .filter(|p| has(p, "mate") && p.moves.len() >= 4)
        .filter_map(|p| p.position()?.after_uci(p.moves.get(1)?))
        .collect();
    let over: Vec<Fen> = puzzles
        .iter()
        .filter(|p| has(p, "mate"))
        .filter_map(|p| p.last_move().and_then(|(f, m)| f.after_uci(&m)))
        .collect();
    let quiet: Vec<Fen> = puzzles
        .iter()
        .filter(|p| !has(p, "mate"))
        .filter_map(Puzzle::position)
        .collect();
    let mut out = spread(games, 300);
    out.extend(spread(&mating, 60));
    out.extend(spread(&mated, 60));
    out.extend(spread(&over, 10));
    let rest = SCORE_POSITIONS.saturating_sub(out.len());
    out.extend(spread(&quiet, rest));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10al_2_picks_are_repeatable_and_spread() {
        let pick = |seed| {
            let mut r = Reservoir::new(5, seed);
            for i in 0..100 {
                r.offer(|| i);
            }
            r.into_vec()
        };
        assert_eq!(pick(1), pick(1));
        assert_ne!(pick(1), pick(2));
        assert_eq!(pick(1).len(), 5);
        assert_eq!(spread(&[1, 2, 3, 4, 5, 6], 3), vec![1, 3, 5]);
        assert!(spread::<u8>(&[], 3).is_empty());
        assert_eq!(men(&Fen(coach_core::model::START_FEN.to_owned())), 32);
        let castling = Fen("4k3/8/8/8/8/8/8/R3K3 w Q - 3 1".to_owned());
        assert_eq!(for_tables(&castling), None);
        let counted = Fen("4k3/8/8/8/8/8/8/R3K3 w - - 3 1".to_owned());
        assert_eq!(
            for_tables(&counted).map(|f| f.0),
            Some("4k3/8/8/8/8/8/8/R3K3 w - - 0 1".to_owned())
        );
    }
}
