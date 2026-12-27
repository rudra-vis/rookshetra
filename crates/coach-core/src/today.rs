//! Step 10t: what to do today, worked out from what is already stored: five new puzzles from the
//! weakness he can train, and one game worth a look. Pure: no clock, no I/O; the date comes in.
use std::collections::HashSet;

use time::Date;

use crate::model::{GameId, PuzzleId};
use crate::profile::ProfileGame;
use crate::progress::{Rng, TRAIN_MIN_PUZZLES};

/// New puzzles offered in one day.
pub const NEW_PER_DAY: usize = 5;
/// The game to look at comes from his newest this many analysed own games.
pub const GAME_WINDOW: usize = 10;
/// A move must give up at least this many win-chance points to make a game worth a look.
pub const MIN_DROP: f64 = 10.0;
/// Most puzzle reviews one session walks through; the rest stay due.
pub const SESSION_REVIEWS: usize = 20;

/// The new puzzles of the day: from which group, how that group ranks among his weaknesses, and the
/// puzzles themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPick {
    /// The group key, such as `reason:ignored_threat`.
    pub key: String,
    /// 1 for his biggest weakness, 2 for the second, and so on.
    pub rank: usize,
    pub ids: Vec<PuzzleId>,
}

/// The five new puzzles: from the highest-ranked weakness that has [`TRAIN_MIN_PUZZLES`] or more of
/// his own puzzles *and* a puzzle he has never answered. `all` lists the groups of every puzzle
/// (answered or not), `new` the never-answered mistake puzzles with their groups. The five are
/// chosen with the date as the seed, so a reload shows the same ones. Lichess puzzles never come in.
pub fn pick_new(
    ranked: &[String],
    all: &[Vec<String>],
    new: &[(PuzzleId, Vec<String>)],
    today: Date,
) -> Option<NewPick> {
    for (i, key) in ranked.iter().enumerate() {
        let own = all.iter().filter(|g| g.contains(key)).count();
        if own < usize::try_from(TRAIN_MIN_PUZZLES).unwrap_or(usize::MAX) {
            continue;
        }
        let mut pool: Vec<PuzzleId> = new
            .iter()
            .filter(|(_, g)| g.contains(key))
            .map(|(id, _)| *id)
            .collect();
        if pool.is_empty() {
            continue;
        }
        pool.sort_by_key(|id| id.0);
        // a seeded shuffle, so the same day always gives the same five
        let mut rng = Rng(u64::try_from(today.to_julian_day()).unwrap_or(0));
        for at in (1..pool.len()).rev() {
            pool.swap(at, rng.below(at + 1));
        }
        pool.truncate(NEW_PER_DAY);
        return Some(NewPick {
            key: key.clone(),
            rank: i + 1,
            ids: pool,
        });
    }
    None
}

/// The five kept for the day (Step 10ax) said as a pick again: the highest-ranked weakness that all
/// of them share (else one that some of them share), so "From your second weakness: ..." still reads
/// right after an answer took them out of the never-answered pool. When no ranked weakness matches
/// any of them (the profile moved on) the key is empty and the rank 0: the five still show, with no
/// weakness named. `None` only when nothing is kept.
pub fn pick_kept(ranked: &[String], kept: &[(PuzzleId, Vec<String>)]) -> Option<NewPick> {
    if kept.is_empty() {
        return None;
    }
    let shared = |all: bool| {
        ranked.iter().position(|key| {
            let mut hits = kept.iter().map(|(_, g)| g.contains(key));
            if all {
                hits.all(|h| h)
            } else {
                hits.any(|h| h)
            }
        })
    };
    let ids = kept.iter().map(|(id, _)| *id).collect();
    let at = shared(true).or_else(|| shared(false));
    Some(
        match at.and_then(|at| ranked.get(at).map(|key| (at, key))) {
            Some((at, key)) => NewPick {
                key: key.clone(),
                rank: at + 1,
                ids,
            },
            None => NewPick {
                key: String::new(),
                rank: 0,
                ids,
            },
        },
    )
}

/// The game to look at and the move in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GamePick {
    pub game: GameId,
    pub ply: u32,
    /// Win-chance points the move gave up.
    pub cost: f64,
}

/// Among his newest [`GAME_WINDOW`] analysed own games, those he has not opened the review of, the
/// game with the move that gave up the most win chance (at least [`MIN_DROP`] points; a tie goes to
/// the newer game, then the earlier move). `None` when every one of them was reviewed or no move
/// dropped that far.
pub fn pick_game(rows: &[ProfileGame], reviewed: &HashSet<GameId>) -> Option<GamePick> {
    let mut newest: Vec<&ProfileGame> = rows.iter().collect();
    newest.sort_by_key(|g| std::cmp::Reverse((g.played_at, g.id.0)));
    newest.truncate(GAME_WINDOW);
    let mut best: Option<GamePick> = None;
    for game in newest.into_iter().filter(|g| !reviewed.contains(&g.id)) {
        for m in &game.moves {
            let cost = m.cost();
            if cost < MIN_DROP {
                continue;
            }
            // `>` keeps the first found on a tie: the newer game, then the earlier move
            if best.is_none_or(|b| cost > b.cost) {
                best = Some(GamePick {
                    game: game.id,
                    ply: m.ply,
                    cost,
                });
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, GameResult, TimeControl};
    use crate::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
    use crate::profile::ProfileMove;
    use time::{Month, OffsetDateTime};

    fn day(d: u8) -> Date {
        Date::from_calendar_date(2026, Month::December, d).expect("date")
    }

    fn g(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    fn ranked() -> Vec<String> {
        g(&["reason:silly", "reason:ignored_threat", "reason:hung_piece"])
    }

    /// 2 silly puzzles, 12 ignored-threat ones (10 never answered), 6 hung-piece ones.
    type Pool = (Vec<Vec<String>>, Vec<(PuzzleId, Vec<String>)>);

    fn puzzles() -> Pool {
        let mut all = Vec::new();
        let mut new = Vec::new();
        for i in 0..20_i64 {
            let key = match i {
                0 | 1 => "reason:silly",
                2..=13 => "reason:ignored_threat",
                _ => "reason:hung_piece",
            };
            all.push(g(&[key]));
            // the first two ignored-threat puzzles were answered before
            if i != 2 && i != 3 {
                new.push((PuzzleId(i), g(&[key])));
            }
        }
        (all, new)
    }

    #[test]
    fn s10t_2_the_five_come_from_the_highest_weakness_with_enough_puzzles() {
        let (all, new) = puzzles();
        let pick = pick_new(&ranked(), &all, &new, day(10)).expect("a pick");
        // silly has 2 puzzles (< 5), so the second weakness is used
        assert_eq!(pick.key, "reason:ignored_threat");
        assert_eq!(pick.rank, 2);
        assert_eq!(pick.ids.len(), NEW_PER_DAY);
        for id in &pick.ids {
            assert!(
                (4..=13).contains(&id.0),
                "{id:?} is a never-answered ignored-threat puzzle"
            );
        }
    }

    #[test]
    fn s10t_10_the_same_day_gives_the_same_five_and_another_day_another_five() {
        let (all, new) = puzzles();
        let a = pick_new(&ranked(), &all, &new, day(10)).expect("a");
        let b = pick_new(&ranked(), &all, &new, day(10)).expect("b");
        assert_eq!(a, b, "a reload shows the same five");
        let days: Vec<Vec<PuzzleId>> = (11..=16)
            .map(|d| pick_new(&ranked(), &all, &new, day(d)).expect("pick").ids)
            .collect();
        assert!(
            days.iter().any(|ids| *ids != a.ids),
            "the date is the seed, so other days differ"
        );
    }

    #[test]
    fn s10ax_10_the_kept_five_keep_their_weakness_after_answers() {
        let kept: Vec<(PuzzleId, Vec<String>)> = (4..9)
            .map(|i| (PuzzleId(i), g(&["reason:ignored_threat"])))
            .collect();
        let pick = pick_kept(&ranked(), &kept).expect("a pick");
        assert_eq!((pick.key.as_str(), pick.rank), ("reason:ignored_threat", 2));
        let ids: Vec<i64> = pick.ids.iter().map(|id| id.0).collect();
        assert_eq!(ids, vec![4, 5, 6, 7, 8], "the order is the kept order");
        // one puzzle also fits a higher weakness, but not all of them: the shared one wins
        let mut mixed = kept.clone();
        mixed[0].1 = g(&["reason:silly", "reason:ignored_threat"]);
        assert_eq!(pick_kept(&ranked(), &mixed).expect("pick").rank, 2);
        // no shared weakness: the highest one that some of them have
        mixed[1].1 = g(&["reason:hung_piece"]);
        assert_eq!(pick_kept(&ranked(), &mixed).expect("pick").rank, 1);
        // the profile moved on, or nothing is kept
        let moved = pick_kept(&g(&["reason:other"]), &kept).expect("still shown");
        assert_eq!(
            (moved.key.as_str(), moved.rank, moved.ids.len()),
            ("", 0, 5)
        );
        assert_eq!(pick_kept(&ranked(), &[]), None);
    }

    #[test]
    fn a_group_with_no_new_puzzle_is_skipped_and_none_left_gives_none() {
        let (all, mut new) = puzzles();
        new.retain(|(_, g)| !g.contains(&"reason:ignored_threat".to_owned()));
        let pick = pick_new(&ranked(), &all, &new, day(10)).expect("a pick");
        assert_eq!((pick.key.as_str(), pick.rank), ("reason:hung_piece", 3));
        new.clear();
        assert_eq!(pick_new(&ranked(), &all, &new, day(10)), None);
        assert_eq!(pick_new(&[], &all, &puzzles().1, day(10)), None);
    }

    fn facts(reason: Option<MistakeReason>) -> MoveFacts {
        MoveFacts {
            ply: 0,
            piece: Piece::Pawn,
            kinds: MoveKinds::default(),
            phase: Phase::Middlegame,
            clock_share: None,
            gap: None,
            difficulty: 2,
            only_move: false,
            reason,
            turning_point: false,
            themes: 0,
        }
    }

    fn game(id: i64, age: i64, costs: &[f64]) -> ProfileGame {
        ProfileGame {
            opponent: String::new(),
            id: GameId(id),
            played_at: OffsetDateTime::UNIX_EPOCH + time::Duration::days(1_000 - age),
            color: Color::White,
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            speed: crate::details::Speed::Rapid,
            rating: None,
            family: None,
            accuracy: None,
            moves: costs
                .iter()
                .enumerate()
                .map(|(i, c)| ProfileMove {
                    ply: u32::try_from(i).unwrap_or(0) * 2,
                    san: "e4".into(),
                    grade: None,
                    facts: facts((*c > 0.0).then_some(MistakeReason::Other)),
                    chance_before: 60.0,
                    chance_after: 60.0 - c,
                })
                .collect(),
        }
    }

    #[test]
    fn s10t_3_the_game_is_the_biggest_drop_among_the_newest_ten_not_yet_reviewed() {
        let mut rows = vec![game(1, 50, &[0.0, 90.0])]; // older than the newest ten
        for i in 0..10 {
            rows.push(game(
                10 + i,
                i,
                &[0.0, 5.0 + f64::from(i32::try_from(i).unwrap_or(0))],
            ));
        }
        rows.push(game(99, 3, &[0.0, 0.0, 81.0]));
        rows.push(game(98, 4, &[77.0]));
        let none = HashSet::new();
        let pick = pick_game(&rows, &none).expect("a game");
        assert_eq!(
            (pick.game, pick.ply),
            (GameId(99), 4),
            "the 90-point game is too old"
        );
        assert!((pick.cost - 81.0).abs() < 1e-9);
        // once it is reviewed, the next one is offered
        let seen: HashSet<GameId> = [GameId(99)].into_iter().collect();
        assert_eq!(pick_game(&rows, &seen).map(|p| p.game), Some(GameId(98)));
        // every one reviewed: nothing to offer
        let all: HashSet<GameId> = rows.iter().map(|r| r.id).collect();
        assert_eq!(pick_game(&rows, &all), None);
        assert_eq!(pick_game(&[], &none), None);
        // a small drop is not worth a look
        assert_eq!(pick_game(&[game(5, 0, &[0.0, 9.9])], &none), None);
    }

    /// Mutants: exactly five own puzzles are enough, four are not; and the five are the ones the
    /// date seeds (the expected ids come from an independent Python port of the generator).
    #[test]
    fn five_own_puzzles_are_enough_and_the_date_fixes_the_five() {
        let key = g(&["reason:silly"]);
        let five: Vec<Vec<String>> = (0..5).map(|_| key.clone()).collect();
        let new: Vec<(PuzzleId, Vec<String>)> =
            (0..5).map(|i| (PuzzleId(i), key.clone())).collect();
        let only = g(&["reason:silly"]);
        assert_eq!(
            pick_new(&only, &five, &new, day(10)).map(|p| p.ids.len()),
            Some(5)
        );
        assert_eq!(pick_new(&only, &five[..4], &new, day(10)), None);
        let (all, new) = puzzles();
        let ids = |d: u8| -> Vec<i64> {
            pick_new(&ranked(), &all, &new, day(d))
                .expect("pick")
                .ids
                .iter()
                .map(|i| i.0)
                .collect()
        };
        assert_eq!(ids(10), vec![11, 6, 4, 12, 9]);
        assert_eq!(ids(11), vec![8, 11, 6, 9, 12]);
    }

    /// Mutants: a later, bigger drop wins; a tie keeps the newer game, then the earlier move; a drop of
    /// exactly the minimum is worth a look.
    #[test]
    fn the_biggest_drop_wins_a_tie_keeps_the_first_and_the_minimum_counts() {
        let none = HashSet::new();
        let pick = |rows: &[ProfileGame]| pick_game(rows, &none).map(|p| (p.game, p.ply));
        // the newer game drops 20, the older one 30: the older one is offered
        assert_eq!(
            pick(&[game(1, 0, &[0.0, 20.0]), game(2, 1, &[0.0, 30.0])]),
            Some((GameId(2), 2))
        );
        // equal drops in two games: the newer game
        assert_eq!(
            pick(&[game(1, 0, &[0.0, 40.0]), game(2, 1, &[0.0, 40.0])]),
            Some((GameId(1), 2))
        );
        // equal drops in one game: the earlier move
        assert_eq!(
            pick(&[game(3, 0, &[0.0, 40.0, 40.0])]),
            Some((GameId(3), 2))
        );
        // exactly the minimum is offered; just under is not
        assert_eq!(pick(&[game(4, 0, &[0.0, MIN_DROP])]), Some((GameId(4), 2)));
        assert_eq!(pick(&[game(4, 0, &[0.0, MIN_DROP - 0.1])]), None);
    }
}
