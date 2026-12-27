//! The chess clock of a game against the engine (Step 10ad). Pure: the caller gives the time in
//! milliseconds from any monotonic clock (the desktop an `Instant`, the tests plain numbers). The
//! clock knows no turns of its own; `LiveGame` tells it whose time runs.

use crate::model::Color;
use serde::{Deserialize, Serialize};

/// A time control and what each side has left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    /// Starting time and the seconds added after each move.
    pub base_secs: u32,
    pub increment_secs: u32,
    pub white_ms: u64,
    pub black_ms: u64,
    /// When the time of the side to move last started to run; `None` while paused. Not saved: a
    /// game read back is paused, and a time from another run of the program means nothing.
    #[serde(skip)]
    since: Option<u64>,
}

impl Clock {
    /// A new, paused clock.
    pub fn new(base_secs: u32, increment_secs: u32) -> Clock {
        let start = u64::from(base_secs) * 1000;
        Clock {
            base_secs,
            increment_secs,
            white_ms: start,
            black_ms: start,
            since: None,
        }
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    fn side(&mut self, color: Color) -> &mut u64 {
        match color {
            Color::White => &mut self.white_ms,
            Color::Black => &mut self.black_ms,
        }
    }

    fn stored(&self, color: Color) -> u64 {
        match color {
            Color::White => self.white_ms,
            Color::Black => self.black_ms,
        }
    }

    /// What `color` has left at `now`, when `to_move` is the side whose time runs.
    pub fn remaining(&self, color: Color, to_move: Color, now: u64) -> u64 {
        let used = match self.since {
            Some(since) if color == to_move => now.saturating_sub(since),
            _ => 0,
        };
        self.stored(color).saturating_sub(used)
    }

    /// Takes the time since the last call off `to_move`. True when that side has none left.
    pub fn settle(&mut self, to_move: Color, now: u64) -> bool {
        if let Some(since) = self.since {
            let used = now.saturating_sub(since);
            let left = self.side(to_move);
            *left = left.saturating_sub(used);
            self.since = Some(now.max(since));
        }
        self.stored(to_move) == 0
    }

    /// Stops both clocks, after taking the time off the side to move.
    pub fn pause(&mut self, to_move: Color, now: u64) {
        self.settle(to_move, now);
        self.since = None;
    }

    /// Starts the clock of the side to move at `now`, whether it was stopped or running (the time
    /// between the last settle and `now` is then nobody's).
    pub fn start_at(&mut self, now: u64) {
        self.since = Some(now);
    }

    /// Adds the increment for a move `mover` has just made and returns what that side has left.
    /// The caller has settled the mover's time first.
    pub fn moved(&mut self, mover: Color) -> u64 {
        let increment = u64::from(self.increment_secs) * 1000;
        let left = self.side(mover);
        *left = left.saturating_add(increment);
        *left
    }

    /// Takes back the increment of a move of `mover` that was undone.
    pub fn undone(&mut self, mover: Color) {
        let increment = u64::from(self.increment_secs) * 1000;
        let left = self.side(mover);
        *left = left.saturating_sub(increment);
    }
}

/// `h:mm:ss` (whole seconds, rounded down), the form of a PGN `[%clk]`.
pub fn clk_text(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Color::{Black, White};

    #[test]
    fn s10ad_1_time_runs_for_the_side_to_move_and_the_increment_comes_after_the_move() {
        let mut c = Clock::new(60, 2);
        assert_eq!(
            (c.white_ms, c.black_ms, c.running()),
            (60_000, 60_000, false)
        );
        // a paused clock loses nothing
        assert!(!c.settle(White, 5_000));
        assert_eq!(c.white_ms, 60_000);
        c.start_at(10_000);
        assert_eq!(c.remaining(White, White, 13_500), 56_500);
        assert_eq!(c.remaining(Black, White, 13_500), 60_000);
        assert!(!c.settle(White, 13_500));
        assert_eq!(c.moved(White), 58_500);
        // now Black's time runs, from the same moment
        assert_eq!(c.remaining(Black, Black, 14_500), 59_000);
    }

    #[test]
    fn s10ad_2_a_side_with_no_time_left_has_flagged() {
        let mut c = Clock::new(3, 0);
        c.start_at(0);
        assert!(!c.settle(Black, 2_999));
        assert!(c.settle(Black, 3_000));
        assert_eq!(c.black_ms, 0);
        // far past it stays at zero
        assert!(c.settle(Black, 9_000));
        assert_eq!(c.remaining(Black, Black, 20_000), 0);
    }

    #[test]
    fn s10ad_3_a_pause_stops_both_clocks_and_a_saved_clock_comes_back_paused() {
        let mut c = Clock::new(60, 0);
        c.start_at(0);
        c.pause(White, 4_000);
        assert_eq!((c.white_ms, c.running()), (56_000, false));
        // an hour of pause costs nothing
        assert_eq!(c.remaining(White, White, 3_600_000), 56_000);
        c.start_at(3_600_000);
        assert_eq!(c.remaining(White, White, 3_601_000), 55_000);
        let text = serde_json::to_string(&c).expect("writes");
        let back: Clock = serde_json::from_str(&text).expect("reads");
        assert_eq!(
            (back.white_ms, back.black_ms, back.running()),
            (56_000, 60_000, false)
        );
    }

    #[test]
    fn s10ad_4_the_increment_of_an_undone_move_is_taken_back_and_clock_text_is_h_mm_ss() {
        let mut c = Clock::new(10, 5);
        c.moved(Black);
        c.undone(Black);
        assert_eq!(c.black_ms, 10_000);
        assert_eq!(clk_text(0), "0:00:00");
        assert_eq!(clk_text(1_999), "0:00:01");
        assert_eq!(clk_text(599_000), "0:09:59");
        assert_eq!(clk_text(5_400_000 + 7_000), "1:30:07");
    }
}
