//! The two checks of the human levels (Step 10aj), shared by `coach profile check` and the
//! "Human levels" part of `make oracle`: what a tier plays first as White, and how often it errs
//! on the positions the profile was counted from.

use super::{Judged, Profile, Tier, TierProfile, judge, move_number, pick};
use crate::book;
use crate::levels::SplitMix64;
use crate::model::{Fen, MapLine};
use std::collections::BTreeMap;

/// The position as a game would face it with no book line practised: judged, with its book moves.
fn facing(fen: &Fen, lines: &[MapLine]) -> Option<(Judged, Vec<String>)> {
    Some((judge(fen, lines)?, book::book_moves(fen, &[], &[])))
}

/// One seeded move of a tier: the book branch, then the roll. The move, and whether it is
/// good-or-better.
fn one_move(
    tier: &TierProfile,
    (judged, book): &(Judged, Vec<String>),
    number: u32,
    seed: u64,
) -> Option<(String, bool)> {
    let chosen = pick(tier, judged, book, number, &mut SplitMix64::new(seed))?;
    let good = judged.moves.iter().find(|m| m.uci == chosen.uci)?.good;
    Some((chosen.uci, good))
}

/// How often each first move is played over `seeds` seeded starts of a tier, from one search of
/// the position (the start position as White, or any other).
pub fn first_moves(
    tier: &TierProfile,
    fen: &Fen,
    lines: &[MapLine],
    seeds: u64,
) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    if let Some(found) = facing(fen, lines) {
        for seed in 0..seeds {
            if let Some((uci, _)) = one_move(tier, &found, move_number(fen), seed) {
                *counts.entry(uci).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// The share of moves that are not good-or-better, 0 to 1, for each tier (`Tier::ALL`): one
/// seeded move at each of the positions.
pub fn non_good_shares(profile: &Profile, positions: &[(Fen, Vec<MapLine>)]) -> [f64; 3] {
    let mut bad = [0_u32; 3];
    let mut all = [0_u32; 3];
    for (i, (fen, lines)) in (0_u64..).zip(positions) {
        let Some(found) = facing(fen, lines) else {
            continue;
        };
        for tier in Tier::ALL {
            if let Some((_, good)) = one_move(profile.tier(tier), &found, move_number(fen), i) {
                all[tier.index()] += 1;
                bad[tier.index()] += u32::from(!good);
            }
        }
    }
    [0, 1, 2].map(|i| {
        if all[i] == 0 {
            0.0
        } else {
            f64::from(bad[i]) / f64::from(all[i])
        }
    })
}
