//! Step 10aj: the "Human levels" part of the correctness report. Two things the profile promises
//! are checked on searches of real positions: no tier opens with 1.g4 (no opponent in the games
//! the profile came from did), and Easy plays more moves that are not good-or-better than Best
//! does, as the real opponents did.

use super::report::Check;
use crate::human::{self, Profile, Tier, check};
use crate::model::{Fen, MapLine, START_FEN};

/// Seeded starts of each tier from the start position.
pub const STARTS: u64 = 1_000;

/// The saved searches of the check: the start position, then the opponents' positions of the
/// profile's games (one seeded move is made at each).
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub start: Vec<MapLine>,
    pub positions: Vec<(Fen, Vec<MapLine>)>,
}

impl Recording {
    /// Reads a file of saved searches (`human::file_line`) whose first line is the start position.
    pub fn parse(text: &str) -> Result<Recording, String> {
        let mut found = human::saved_file(text).into_iter();
        let (key, start) = found.next().ok_or("no saved search in the file")?;
        if key != START_FEN {
            return Err(format!(
                "the first search is of {key}, not of the start position"
            ));
        }
        let positions = found
            .map(|(key, lines)| {
                (
                    Fen(key.split(" after ").next().unwrap_or(&key).to_owned()),
                    lines,
                )
            })
            .collect();
        Ok(Recording { start, positions })
    }

    /// The positions to search again: the start position first.
    pub fn fens(&self) -> Vec<Fen> {
        std::iter::once(Fen(START_FEN.to_owned()))
            .chain(self.positions.iter().map(|(fen, _)| fen.clone()))
            .collect()
    }
}

/// The two checks, one case each: 1.g4 for each tier, and Easy above Best.
pub fn human_check(profile: &Profile, recording: &Recording) -> Check {
    let mut check = Check::new(
        "human-levels",
        "Human levels: no tier opens with 1.g4 in 1,000 seeded starts, and Easy plays more moves that are not good-or-better than Best on the positions the profile came from",
        "every case",
        Some(1.0),
    );
    let start = Fen(START_FEN.to_owned());
    let mut firsts = Vec::new();
    for tier in Tier::ALL {
        let counts = check::first_moves(profile.tier(tier), &start, &recording.start, STARTS);
        let g4 = counts.get("g2g4").copied().unwrap_or(0);
        check.count(g4 == 0, || {
            format!(
                "{}: 1.g4 was played {g4} times in {STARTS} starts",
                tier.label()
            )
        });
        let mut sorted: Vec<(&String, &u32)> = counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let words: Vec<String> = sorted
            .iter()
            .map(|(uci, n)| {
                format!(
                    "{} {n}",
                    start.san_of(uci).unwrap_or_else(|| (*uci).clone())
                )
            })
            .collect();
        firsts.push(format!("{}: {}", tier.label(), words.join(", ")));
    }
    let shares = check::non_good_shares(profile, &recording.positions);
    check.count(shares[0] > shares[2], || {
        format!(
            "Easy plays {:.1}% moves that are not good-or-better and Best {:.1}%",
            shares[0] * 100.0,
            shares[2] * 100.0
        )
    });
    check.notes.push(format!(
        "first moves as White, {STARTS} starts each: {}",
        firsts.join("; ")
    ));
    check.notes.push(format!(
        "moves that are not good-or-better, one seeded move at each of {} positions: Easy {:.1}%, Mid {:.1}%, Best {:.1}% (the real opponents: {:.1}%, {:.1}%, {:.1}%)",
        recording.positions.len(),
        shares[0] * 100.0,
        shares[1] * 100.0,
        shares[2] * 100.0,
        100.0 - profile.tier(Tier::Easy).good_share() * 100.0,
        100.0 - profile.tier(Tier::Mid).good_share() * 100.0,
        100.0 - profile.tier(Tier::Best).good_share() * 100.0,
    ));
    check
}
