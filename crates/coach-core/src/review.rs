//! Spaced repetition with SM-2. Pure functions: the caller passes
//! today's date, so no clock is read here and every schedule can be tested with fixed dates.
//!
//! Quality runs 0 to 5. A puzzle solved first try is 5, solved after wrong answers is 3,
//! failed is 1 (`QUALITY_*`). Below 3 the item starts over; from 3 up the gaps grow.

use crate::model::ReviewItem;
use time::{Date, Duration};

/// Solved on the first try.
pub const QUALITY_FIRST_TRY: u8 = 5;
/// Solved, but only after wrong answers.
pub const QUALITY_WITH_RETRIES: u8 = 3;
/// Given up on: too many wrong answers.
pub const QUALITY_FAILED: u8 = 1;
/// The third wrong answer in a row fails the puzzle.
pub const MAX_MISSES: u32 = 3;
/// SM-2 never lets the ease factor fall below this.
pub const MIN_EASE: f64 = 1.3;
/// No gap is longer than about ten years, which also keeps dates in range.
pub const MAX_INTERVAL_DAYS: u32 = 3650;

/// The item after a review of this `quality` on `today`: new gap, ease, repetition count and due
/// date, and no pending misses.
///
/// SM-2: below quality 3 the item restarts (gap 1 day, repetitions 0, ease unchanged). From 3
/// up the gap is 1 day, then 6 days, then the last gap times the ease factor (rounded); the ease
/// factor moves by `0.1 - (5 - q) * (0.08 + (5 - q) * 0.02)` and stays at 1.3 or more.
// a pure function: same inputs, same output, no clock and no I/O, so tests use fixed dates
pub fn schedule(item: &ReviewItem, quality: u8, today: Date) -> ReviewItem {
    let q = quality.min(5);
    let (interval_days, ease, reps) = if q < 3 {
        (1, item.ease, 0)
    } else {
        let interval = match item.reps {
            0 => 1,
            1 => 6,
            _ => grown(item.interval_days, item.ease),
        };
        let miss = f64::from(5 - q);
        let ease = (item.ease + 0.1 - miss * (0.08 + miss * 0.02)).max(MIN_EASE);
        (interval, ease, item.reps + 1)
    };
    ReviewItem {
        due: today
            .checked_add(Duration::days(i64::from(interval_days)))
            .unwrap_or(Date::MAX),
        interval_days,
        ease,
        reps,
        misses: 0,
        ..*item
    }
}

/// `interval * ease`, rounded, at least 1 and at most `MAX_INTERVAL_DAYS`.
fn grown(interval: u32, ease: f64) -> u32 {
    let days = (f64::from(interval) * ease).round();
    // the value is between 0 and a few thousand here, so the conversion cannot lose anything
    (days as u32).clamp(1, MAX_INTERVAL_DAYS)
}

/// What happened to the review when the user answered a puzzle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Answered {
    pub item: ReviewItem,
    /// The quality the review was scheduled with; `None` while the puzzle is still being tried.
    pub quality: Option<u8>,
}

/// Applies one answer. A correct answer schedules the review: quality 5 with no wrong answers
/// before it, 3 after some. A wrong answer is counted and the item stays due; the third one fails
/// the puzzle (quality 1) and schedules it.
pub fn answer(item: &ReviewItem, correct: bool, today: Date) -> Answered {
    let quality = if correct {
        Some(if item.misses == 0 {
            QUALITY_FIRST_TRY
        } else {
            QUALITY_WITH_RETRIES
        })
    } else if item.misses + 1 >= MAX_MISSES {
        Some(QUALITY_FAILED)
    } else {
        None
    };
    match quality {
        Some(q) => Answered {
            item: schedule(item, q, today),
            quality: Some(q),
        },
        None => Answered {
            item: ReviewItem {
                misses: item.misses + 1,
                ..*item
            },
            quality: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GameId;
    use proptest::prelude::*;
    use time::Month;

    fn day(n: i64) -> Date {
        Date::from_calendar_date(2026, Month::November, 1).unwrap() + Duration::days(n)
    }

    fn fresh() -> ReviewItem {
        ReviewItem::new(GameId(1), 4, day(0))
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn s6_8_first_reviews_follow_the_sm2_table() {
        let a = schedule(&fresh(), 5, day(0));
        assert_eq!((a.interval_days, a.reps, a.due), (1, 1, day(1)));
        assert!(near(a.ease, 2.6));
        let b = schedule(&a, 5, day(1));
        assert_eq!((b.interval_days, b.reps, b.due), (6, 2, day(7)));
        assert!(near(b.ease, 2.7));
        // 6 days * the ease before this review (2.7) = 16.2 -> 16
        let c = schedule(&b, 5, day(7));
        assert_eq!((c.interval_days, c.reps, c.due), (16, 3, day(23)));
        assert!(near(c.ease, 2.8));
        // 16 * 2.8 = 44.8 -> 45
        let d = schedule(&c, 5, day(23));
        assert_eq!((d.interval_days, d.due), (45, day(68)));
    }

    #[test]
    fn s6_8_the_quality_changes_the_ease_by_the_sm2_formula() {
        let base = fresh();
        for (q, want) in [(5, 2.6), (4, 2.5), (3, 2.36)] {
            assert!(near(schedule(&base, q, day(0)).ease, want), "q{q}");
        }
        // below 3 the ease factor stays as it was and the item starts over
        for q in 0..3 {
            let s = schedule(&base, q, day(0));
            assert!(near(s.ease, 2.5), "q{q}");
            assert_eq!((s.interval_days, s.reps, s.due), (1, 0, day(1)), "q{q}");
        }
    }

    #[test]
    fn s6_8_ease_never_falls_below_the_floor() {
        let mut item = fresh();
        for _ in 0..30 {
            item = schedule(&item, 3, day(0));
            assert!(item.ease >= MIN_EASE);
        }
        assert!(near(item.ease, MIN_EASE));
        // a quality above 5 is treated as 5
        assert_eq!(schedule(&fresh(), 9, day(0)), schedule(&fresh(), 5, day(0)));
    }

    #[test]
    fn s6_8_a_failure_restarts_the_item_and_clears_the_misses() {
        let mut item = fresh();
        for d in [0, 1, 7] {
            item = schedule(&item, 5, day(d));
        }
        assert_eq!(item.reps, 3);
        let failed = schedule(&ReviewItem { misses: 2, ..item }, 1, day(23));
        assert_eq!(
            (failed.interval_days, failed.reps, failed.misses, failed.due),
            (1, 0, 0, day(24))
        );
        assert!(near(failed.ease, item.ease));
        // and it climbs again from 1 and 6 days
        let again = schedule(&failed, 5, day(24));
        assert_eq!(again.interval_days, 1);
    }

    #[test]
    fn s6_8_the_gap_is_capped_and_at_least_a_day() {
        let big = ReviewItem {
            interval_days: 3000,
            ease: 3.0,
            reps: 9,
            ..fresh()
        };
        assert_eq!(schedule(&big, 5, day(0)).interval_days, MAX_INTERVAL_DAYS);
        let small = ReviewItem {
            interval_days: 1,
            ease: MIN_EASE,
            reps: 2,
            ..fresh()
        };
        assert_eq!(schedule(&small, 3, day(0)).interval_days, 1);
        let zero = ReviewItem {
            interval_days: 0,
            reps: 5,
            ..fresh()
        };
        assert_eq!(schedule(&zero, 5, day(0)).interval_days, 1);
    }

    #[test]
    fn s6_8_a_date_that_would_overflow_stops_at_the_last_date() {
        let item = ReviewItem {
            interval_days: 3000,
            ease: 3.0,
            reps: 9,
            ..fresh()
        };
        assert_eq!(schedule(&item, 5, Date::MAX).due, Date::MAX);
    }

    #[test]
    fn s6_8_answers_map_to_quality_5_3_and_1() {
        let first = answer(&fresh(), true, day(0));
        assert_eq!(first.quality, Some(QUALITY_FIRST_TRY));
        assert_eq!(first.item, schedule(&fresh(), 5, day(0)));

        let miss1 = answer(&fresh(), false, day(0));
        assert_eq!(miss1.quality, None);
        assert_eq!((miss1.item.misses, miss1.item.due), (1, day(0)));
        let retry = answer(&miss1.item, true, day(0));
        assert_eq!(retry.quality, Some(QUALITY_WITH_RETRIES));
        assert_eq!(retry.item, schedule(&miss1.item, 3, day(0)));
        assert_eq!(retry.item.misses, 0);

        let miss2 = answer(&miss1.item, false, day(0));
        assert_eq!((miss2.quality, miss2.item.misses), (None, 2));
        let failed = answer(&miss2.item, false, day(0));
        assert_eq!(failed.quality, Some(QUALITY_FAILED));
        assert_eq!(failed.item, schedule(&miss2.item, 1, day(0)));
        assert_eq!((failed.item.misses, failed.item.due), (0, day(1)));
    }

    /// Plays a puzzle every day it is due with `quality_on(day)`; returns the days it was reviewed
    /// and the item afterwards.
    fn simulate(days: i64, quality_on: impl Fn(i64) -> u8) -> (Vec<i64>, ReviewItem) {
        let mut item = fresh();
        let mut reviewed = Vec::new();
        for d in 0..days {
            if item.due <= day(d) {
                reviewed.push(d);
                item = schedule(&item, quality_on(d), day(d));
            }
        }
        (reviewed, item)
    }

    #[test]
    fn s6_10_sixty_days_of_perfect_answers() {
        let (reviewed, item) = simulate(60, |_| 5);
        assert_eq!(reviewed, vec![0, 1, 7, 23]);
        assert_eq!(item.due, day(68));
        assert_eq!(item.reps, 4);
    }

    #[test]
    fn s6_10_sixty_days_with_a_failure_in_the_middle() {
        // fail on day 23, then answer perfectly again
        let (reviewed, item) = simulate(60, |d| if d == 23 { 1 } else { 5 });
        // the failure restarts the climb: 1 day, 6 days, then 6 * 3.0 = 18; the last gap is
        // 18 * 3.1 = 55.8 -> 56 days
        assert_eq!(reviewed, vec![0, 1, 7, 23, 24, 25, 31, 49]);
        assert_eq!(item.due, day(49 + 56));
    }

    #[test]
    fn s6_10_sixty_days_of_shaky_answers() {
        // quality 3 every time: the ease sinks 2.5, 2.36, 2.22, 2.08 and the gaps are
        // 1, 6, 6 * 2.22 = 13.3 -> 13 and 13 * 2.08 = 27.0 -> 27 days
        let (reviewed, item) = simulate(60, |_| 3);
        assert_eq!(reviewed, vec![0, 1, 7, 20, 47]);
        assert!(item.ease < 2.5);
    }

    proptest! {
        #[test]
        fn s6_9_the_interval_never_shrinks_after_quality_5(
            history in proptest::collection::vec(0u8..=5, 0..40)
        ) {
            let mut item = fresh();
            for q in history {
                item = schedule(&item, q, day(0));
            }
            let next = schedule(&item, 5, day(0));
            prop_assert!(
                next.interval_days >= item.interval_days,
                "{} -> {}", item.interval_days, next.interval_days
            );
        }

        #[test]
        fn s6_8_ease_stays_in_range_and_due_is_never_before_today(
            history in proptest::collection::vec(0u8..=5, 1..60)
        ) {
            let mut item = fresh();
            for q in history {
                item = schedule(&item, q, day(0));
                prop_assert!(item.ease >= MIN_EASE);
                prop_assert!(item.due > day(0));
                prop_assert!(item.interval_days >= 1);
            }
        }
    }
}
