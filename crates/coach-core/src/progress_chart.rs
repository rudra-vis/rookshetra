//! The Progress chart (Step 10bb): one point per analysed game, the newest N games and the N
//! before them as two bands, and the three facts under the chart. Pure: the same games and the
//! same N always give the same chart.

use crate::details::Speed;
use crate::model::GameId;
use crate::movefacts::MistakeReason;
use crate::profile::{LAST_GAMES, ProfileGame};
use time::OffsetDateTime;

/// Which pile of the comparison a game is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// One of the newest N games.
    Recent,
    /// One of the N games before them.
    Before,
    /// Older, or the account has fewer than 2N games and there is no comparison.
    Older,
}

impl Band {
    pub fn key(self) -> &'static str {
        match self {
            Band::Recent => "recent",
            Band::Before => "before",
            Band::Older => "older",
        }
    }
}

/// How his game ended, from his side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Drawn,
    Lost,
    Unfinished,
}

impl Outcome {
    pub fn key(self) -> &'static str {
        match self {
            Outcome::Won => "won",
            Outcome::Drawn => "drawn",
            Outcome::Lost => "lost",
            Outcome::Unfinished => "unfinished",
        }
    }
}

/// One game on the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub game: GameId,
    pub played_at: OffsetDateTime,
    pub opponent: String,
    pub outcome: Outcome,
    pub accuracy: Option<f64>,
    /// His rating in this game, only in the speed the rating line uses.
    pub rating: Option<u16>,
    /// His weak moves in the game.
    pub weak: u32,
    pub band: Band,
    /// The average accuracy of the last 10 games up to this one (3 or more needed).
    pub trailing: Option<f64>,
    /// His moves in the game, and how many of them were weak for each reason (the order of
    /// `MistakeReason::ALL`), for the line of one kind of mistake (Step 10bk).
    pub moves: u32,
    pub reasons: Vec<u32>,
    /// The same, summed over the last 10 games up to this one; 0 moves before the third game.
    pub last_ten_moves: u32,
    pub last_ten_reasons: Vec<u32>,
}

/// His moves in a set of games, and how many were weak for each reason.
fn counts<'a>(games: impl Iterator<Item = &'a ProfileGame>) -> (u32, Vec<u32>) {
    let mut moves = 0;
    let mut reasons = vec![0; MistakeReason::ALL.len()];
    for m in games.flat_map(|g| g.moves.iter()) {
        moves += 1;
        if let Some(r) = m.facts.reason
            && let Some(i) = MistakeReason::ALL.iter().position(|x| *x == r)
        {
            reasons[i] += 1;
        }
    }
    (moves, reasons)
}

impl Point {
    /// The day he played it, `2026-03-14`.
    pub fn day(&self) -> String {
        let d = self.played_at.date();
        format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
    }
}

/// The chart and its facts. `best`, `worst`, `rating_high` and `rating_low` are game ids.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub pile: usize,
    /// The speed the rating line is in: the one he plays most among the rated games.
    pub speed: Option<Speed>,
    /// There are 2N analysed games, so the two piles exist.
    pub comparable: bool,
    pub points: Vec<Point>,
    pub recent_accuracy: Option<f64>,
    pub before_accuracy: Option<f64>,
    pub recent_rating: Option<f64>,
    pub before_rating: Option<f64>,
    pub best: Option<GameId>,
    pub worst: Option<GameId>,
    pub rating_high: Option<GameId>,
    pub rating_low: Option<GameId>,
    /// Rating at the newest rated game of the last N minus the one at the newest of the N before.
    pub rating_change: Option<i32>,
}

/// The speed he played most among the games that carry a rating (the first one on a tie).
pub fn main_speed(games: &[ProfileGame]) -> Option<Speed> {
    let mut counts: Vec<(Speed, usize)> = Vec::new();
    for g in games.iter().filter(|g| g.rating.is_some()) {
        match counts.iter_mut().find(|(s, _)| *s == g.speed) {
            Some((_, n)) => *n += 1,
            None => counts.push((g.speed, 1)),
        }
    }
    counts
        .iter()
        .fold(None::<(Speed, usize)>, |best, &(s, n)| match best {
            Some((_, m)) if m >= n => best,
            _ => Some((s, n)),
        })
        .map(|(s, _)| s)
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}

/// The id of the point whose `key` is highest (`high`) or lowest, the newer one on a tie.
fn pick(points: &[&Point], high: bool, key: impl Fn(&Point) -> Option<f64>) -> Option<GameId> {
    let mut found: Option<(f64, GameId)> = None;
    for p in points {
        let Some(v) = key(p) else { continue };
        let better = match found {
            None => true,
            Some((best, _)) => {
                if high {
                    v >= best
                } else {
                    v <= best
                }
            }
        };
        if better {
            found = Some((v, p.game));
        }
    }
    found.map(|(_, id)| id)
}

/// The chart of `games` (oldest first, all his analysed games). `all` shows every game; otherwise
/// the newest 100, or more when the N before the last N reach further back.
pub fn chart(games: &[ProfileGame], all: bool, pile: usize) -> Chart {
    let total = games.len();
    let comparable = pile > 0 && total >= 2 * pile;
    let speed = main_speed(games);
    let start = if all {
        0
    } else {
        total.saturating_sub(usize::try_from(LAST_GAMES).unwrap_or(100).max(2 * pile))
    };
    let accuracy_of = |g: &ProfileGame| g.accuracy;
    let points: Vec<Point> = games
        .iter()
        .enumerate()
        .skip(start)
        .map(|(i, g)| {
            let band = if !comparable {
                Band::Older
            } else if i >= total - pile {
                Band::Recent
            } else if i >= total - 2 * pile {
                Band::Before
            } else {
                Band::Older
            };
            let window = &games[i.saturating_sub(9)..=i];
            let known: Vec<f64> = window.iter().filter_map(accuracy_of).collect();
            let (moves, reasons) = counts(std::iter::once(g));
            let (last_ten_moves, last_ten_reasons) = if window.len() >= 3 {
                counts(window.iter())
            } else {
                (0, vec![0; MistakeReason::ALL.len()])
            };
            Point {
                game: g.id,
                played_at: g.played_at,
                opponent: g.opponent.clone(),
                outcome: if g.won() {
                    Outcome::Won
                } else if g.drawn() {
                    Outcome::Drawn
                } else if g.lost() {
                    Outcome::Lost
                } else {
                    Outcome::Unfinished
                },
                accuracy: g.accuracy,
                rating: if Some(g.speed) == speed {
                    g.rating
                } else {
                    None
                },
                weak: u32::try_from(g.moves.iter().filter(|m| m.facts.reason.is_some()).count())
                    .unwrap_or(u32::MAX),
                band,
                trailing: (known.len() >= 3)
                    .then(|| known.iter().sum::<f64>() / known.len() as f64),
                moves,
                reasons,
                last_ten_moves,
                last_ten_reasons,
            }
        })
        .collect();
    // the facts are about the last N and the N before, wherever the chart starts
    let in_band =
        |band: Band| -> Vec<&Point> { points.iter().filter(|p| p.band == band).collect() };
    let recent = in_band(Band::Recent);
    let before = in_band(Band::Before);
    let accuracy = |v: &[&Point]| mean(v.iter().filter_map(|p| p.accuracy));
    let rating = |v: &[&Point]| mean(v.iter().filter_map(|p| p.rating.map(f64::from)));
    let newest_rating = |v: &[&Point]| v.iter().rev().find_map(|p| p.rating);
    let rating_change = match (newest_rating(&recent), newest_rating(&before)) {
        (Some(now), Some(then)) => Some(i32::from(now) - i32::from(then)),
        _ => None,
    };
    let rated = |p: &Point| p.rating.map(f64::from);
    Chart {
        pile,
        speed,
        comparable,
        recent_accuracy: accuracy(&recent),
        before_accuracy: accuracy(&before),
        recent_rating: rating(&recent),
        before_rating: rating(&before),
        best: pick(&recent, true, |p| p.accuracy),
        worst: pick(&recent, false, |p| p.accuracy),
        rating_high: pick(&recent, true, rated),
        rating_low: pick(&recent, false, rated),
        rating_change,
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Step 10bb part 2 (missed mutants): the words the page sends for a dot's pile and result
    #[test]
    fn the_keys_of_a_pile_and_a_result_are_the_words_the_screen_reads() {
        assert_eq!(
            [Band::Recent, Band::Before, Band::Older].map(Band::key),
            ["recent", "before", "older"]
        );
        assert_eq!(
            [
                Outcome::Won,
                Outcome::Drawn,
                Outcome::Lost,
                Outcome::Unfinished
            ]
            .map(Outcome::key),
            ["won", "drawn", "lost", "unfinished"]
        );
    }
    use crate::model::{Color, GameResult, TimeControl};
    use crate::movefacts::{MoveFacts, MoveKinds, Phase, Piece};
    use crate::profile::ProfileMove;
    use time::{Date, Month};

    fn weak_move(weak: bool) -> ProfileMove {
        ProfileMove {
            ply: 0,
            san: "e4".into(),
            grade: None,
            facts: MoveFacts {
                ply: 0,
                piece: Piece::Pawn,
                kinds: MoveKinds::default(),
                phase: Phase::Middlegame,
                clock_share: None,
                gap: None,
                difficulty: 2,
                only_move: false,
                reason: weak.then_some(MistakeReason::Silly),
                turning_point: false,
                themes: 0,
            },
            chance_before: 60.0,
            chance_after: 50.0,
        }
    }

    /// Game `i` (days after 2026-01-01): accuracy `60 + i % 7`, rating `1500 + i` in rapid.
    fn game(i: i64) -> ProfileGame {
        ProfileGame {
            id: GameId(i),
            played_at: Date::from_calendar_date(2026, Month::January, 1)
                .unwrap()
                .with_hms(12, 0, 0)
                .unwrap()
                .assume_utc()
                + time::Duration::days(i),
            color: Color::White,
            result: GameResult::WhiteWins,
            time_control: TimeControl::Unknown,
            speed: Speed::Rapid,
            rating: Some(u16::try_from(1500 + i).unwrap()),
            family: None,
            accuracy: Some(60.0 + (i % 7) as f64),
            opponent: format!("opp{i}"),
            moves: (0..10).map(|k| weak_move(k < i % 4)).collect(),
        }
    }

    fn games(n: i64) -> Vec<ProfileGame> {
        (0..n).map(game).collect()
    }

    // Step 10bb part 2 (missed mutants in main_speed and chart): the speed played most among rated games
    #[test]
    fn the_main_speed_is_the_one_played_most_among_rated_games_first_on_a_tie() {
        let with = |speed: Speed, rating: Option<u16>, id: i64| ProfileGame {
            speed,
            rating,
            ..game(id)
        };
        // one blitz first, then three rapid: rapid wins (a tally that did not count, or a first-wins rule, would say blitz)
        let mixed = vec![
            with(Speed::Blitz, Some(1400), 1),
            with(Speed::Rapid, Some(1500), 2),
            with(Speed::Rapid, Some(1510), 3),
            with(Speed::Rapid, Some(1520), 4),
        ];
        assert_eq!(main_speed(&mixed), Some(Speed::Rapid));
        // games without a rating do not count: five unrated bullet games lose to two rated blitz ones
        let mut unrated: Vec<ProfileGame> =
            (10..15).map(|i| with(Speed::Bullet, None, i)).collect();
        unrated.push(with(Speed::Blitz, Some(1400), 20));
        unrated.push(with(Speed::Blitz, Some(1410), 21));
        assert_eq!(main_speed(&unrated), Some(Speed::Blitz));
        // a tie goes to the speed seen first
        let tie = vec![
            with(Speed::Blitz, Some(1400), 1),
            with(Speed::Rapid, Some(1500), 2),
        ];
        assert_eq!(main_speed(&tie), Some(Speed::Blitz));
        assert_eq!(main_speed(&[]), None);
    }

    #[test]
    fn a_pile_of_none_makes_no_comparison_and_every_game_is_older() {
        let c = chart(&games(30), false, 0);
        assert!(!c.comparable);
        assert!(c.points.iter().all(|p| p.band == Band::Older));
    }

    fn bands(c: &Chart) -> String {
        c.points
            .iter()
            .map(|p| match p.band {
                Band::Recent => 'r',
                Band::Before => 'b',
                Band::Older => 'o',
            })
            .collect()
    }

    /// S10bb-3: the range. Last 100 shows the newest 100 games, or the newest 2N when that is more;
    /// All shows every game. The two newest piles are always the newest 2N analysed games.
    #[test]
    fn s10bb_3_the_range_follows_the_choice_and_reaches_back_for_the_before_pile() {
        let g = games(300);
        let c = chart(&g, false, 25);
        assert_eq!(c.points.len(), 100);
        assert_eq!(c.points[0].game, GameId(200));
        assert_eq!(
            bands(&c),
            format!("{}{}{}", "o".repeat(50), "b".repeat(25), "r".repeat(25))
        );
        // N = 100 under Last 100: the 100 before reach back to game 100
        let c = chart(&g, false, 100);
        assert_eq!(c.points.len(), 200);
        assert_eq!(c.points[0].game, GameId(100));
        assert_eq!(bands(&c), format!("{}{}", "b".repeat(100), "r".repeat(100)));
        // N = 200 needs 400 games: with 300 there is no comparison, and no band
        let c = chart(&g, false, 200);
        assert!(!c.comparable);
        assert_eq!(c.points.len(), 300);
        assert!(bands(&c).chars().all(|b| b == 'o'));
        // All shows every game
        let c = chart(&g, true, 10);
        assert_eq!(c.points.len(), 300);
        assert_eq!(c.points.last().unwrap().game, GameId(299));
        // fewer than 100 games: all of them
        assert_eq!(chart(&games(30), false, 10).points.len(), 30);
        assert!(chart(&[], false, 25).points.is_empty());
    }

    /// S10bb-3: a point carries what its card shows.
    #[test]
    fn s10bb_3_a_point_has_the_opponent_result_accuracy_rating_and_weak_moves() {
        let mut g = games(60);
        g[59].result = GameResult::BlackWins;
        g[58].result = GameResult::Draw;
        g[57].accuracy = None;
        let c = chart(&g, false, 25);
        let last = c.points.last().unwrap();
        assert_eq!(last.opponent, "opp59");
        assert_eq!(last.outcome, Outcome::Lost);
        assert_eq!(last.rating, Some(1559));
        assert_eq!(last.weak, 59 % 4);
        assert_eq!(last.accuracy, Some(60.0 + (59 % 7) as f64));
        assert_eq!(c.points[c.points.len() - 2].outcome, Outcome::Drawn);
        assert_eq!(c.points[c.points.len() - 3].accuracy, None);
        assert_eq!(c.points[0].outcome, Outcome::Won);
        assert_eq!(last.day(), "2026-03-01", "59 days after 1 January");
    }

    /// S10bb-3: the trailing average needs 3 games with an accuracy and looks back over 10.
    #[test]
    fn s10bb_3_the_trailing_average_is_over_the_last_10_games() {
        let g = games(40);
        let c = chart(&g, true, 10);
        assert_eq!(c.points[0].trailing, None);
        assert_eq!(c.points[1].trailing, None);
        let third: f64 = (0..3).map(|i| 60.0 + f64::from(i % 7)).sum::<f64>() / 3.0;
        assert!((c.points[2].trailing.unwrap() - third).abs() < 1e-9);
        let last: f64 = (30..40).map(|i| 60.0 + f64::from(i % 7)).sum::<f64>() / 10.0;
        assert!((c.points[39].trailing.unwrap() - last).abs() < 1e-9);
        // the average looks back past the start of a shorter range
        let c = chart(&games(150), false, 10);
        let want: f64 = (41..=50).map(|i| 60.0 + f64::from(i % 7)).sum::<f64>() / 10.0;
        assert!((c.points[0].trailing.unwrap() - want).abs() < 1e-9);
    }

    /// S10bb-6: the facts come from the last N games only.
    #[test]
    fn s10bb_6_best_worst_and_the_averages_are_the_last_n() {
        let mut g = games(60);
        // the best and worst game of the whole account are in the N before: they must not count
        g[10].accuracy = Some(99.0);
        g[20].accuracy = Some(1.0);
        g[40].accuracy = Some(90.0);
        g[50].accuracy = Some(30.0);
        let c = chart(&g, false, 25);
        assert!(c.comparable);
        assert_eq!(c.best, Some(GameId(40)));
        assert_eq!(c.worst, Some(GameId(50)));
        let recent: Vec<f64> = g[35..].iter().filter_map(|x| x.accuracy).collect();
        let before: Vec<f64> = g[10..35].iter().filter_map(|x| x.accuracy).collect();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        assert!((c.recent_accuracy.unwrap() - mean(&recent)).abs() < 1e-9);
        assert!((c.before_accuracy.unwrap() - mean(&before)).abs() < 1e-9);
    }

    /// S10bb-6: a tie goes to the newer game; a game with no accuracy is never best or worst.
    #[test]
    fn s10bb_6_a_tie_goes_to_the_newer_game() {
        let mut g = games(20);
        for x in &mut g {
            x.accuracy = Some(70.0);
        }
        g[19].accuracy = None;
        let c = chart(&g, false, 10);
        assert_eq!(c.best, Some(GameId(18)));
        assert_eq!(c.worst, Some(GameId(18)));
    }

    /// S10bb-6: the rating facts: highest, lowest, and the change over the last N.
    #[test]
    fn s10bb_6_rating_high_low_and_change() {
        let mut g = games(60);
        for (i, x) in g.iter_mut().enumerate() {
            x.rating = Some(1500);
            if i == 50 {
                x.rating = Some(1600);
            }
            if i == 40 {
                x.rating = Some(1400);
            }
        }
        g[34].rating = Some(1480); // the last of the N before
        g[59].rating = Some(1530); // the newest game
        let c = chart(&g, false, 25);
        assert_eq!(c.speed, Some(Speed::Rapid));
        assert_eq!(c.rating_high, Some(GameId(50)));
        assert_eq!(c.rating_low, Some(GameId(40)));
        assert_eq!(c.rating_change, Some(50));
        assert!(c.recent_rating.unwrap() > c.before_rating.unwrap());
    }

    /// S10bb-4: the rating line is in the one speed he plays most; games of another speed or with
    /// no rating have no rating point and nothing is made up for them.
    #[test]
    fn s10bb_4_other_speeds_and_unrated_games_have_no_rating_point() {
        let mut g = games(40);
        g[5].speed = Speed::Blitz;
        g[6].rating = None;
        let c = chart(&g, true, 10);
        assert_eq!(c.speed, Some(Speed::Rapid));
        assert_eq!(c.points[5].rating, None);
        assert_eq!(c.points[6].rating, None);
        assert_eq!(c.points[7].rating, Some(1507));
        assert_eq!(main_speed(&g), Some(Speed::Rapid));
        // no game with a rating: no speed, no rating facts
        for x in &mut g {
            x.rating = None;
        }
        let c = chart(&g, false, 10);
        assert_eq!(c.speed, None);
        assert_eq!(
            (c.rating_high, c.rating_low, c.rating_change),
            (None, None, None)
        );
        // a tie of speeds goes to the one that came first
        let mut t = games(4);
        t[2].speed = Speed::Blitz;
        t[3].speed = Speed::Blitz;
        assert_eq!(main_speed(&t), Some(Speed::Rapid));
    }

    /// S10bb-9: with fewer than 2N games there is no comparison, no band and no fact; the dots are
    /// still there. One game, no game.
    #[test]
    fn s10bb_9_thin_data_has_dots_but_no_facts() {
        let c = chart(&games(30), false, 25);
        assert!(!c.comparable);
        assert_eq!(c.points.len(), 30);
        assert_eq!(
            (c.best, c.worst, c.recent_accuracy, c.rating_change),
            (None, None, None, None)
        );
        let one = chart(&games(1), false, 10);
        assert_eq!(one.points.len(), 1);
        assert!(!one.comparable);
        let none = chart(&[], false, 10);
        assert!(none.points.is_empty() && !none.comparable);
        // exactly 2N is enough
        assert!(chart(&games(20), false, 10).comparable);
        assert!(!chart(&games(19), false, 10).comparable);
    }

    fn silly() -> usize {
        MistakeReason::ALL
            .iter()
            .position(|r| *r == MistakeReason::Silly)
            .unwrap()
    }

    #[test]
    fn s10bk_7_a_point_counts_his_moves_of_each_kind_and_the_last_ten_games_together() {
        let c = chart(&games(30), false, 10);
        let p = &c.points[12];
        assert_eq!((p.moves, p.reasons[silly()]), (10, 0));
        assert_eq!(p.reasons.len(), MistakeReason::ALL.len());
        assert_eq!(p.weak, p.reasons.iter().sum::<u32>());
        // games 3 to 12: i % 4 weak moves each, summed, over ten games of ten moves
        let hits: u32 = (3..=12u32).map(|i| i % 4).sum();
        assert_eq!((p.last_ten_moves, p.last_ten_reasons[silly()]), (100, hits));
        assert_eq!(c.points[1].last_ten_moves, 0);
        assert_eq!(c.points[2].last_ten_moves, 30);
    }

    #[test]
    fn s10bk_8_the_points_of_a_band_add_up_to_the_row_of_all_the_numbers() {
        let g = games(60);
        let rows = crate::progress::compare(&g, 25).unwrap();
        let c = chart(&g, false, 25);
        let row = rows.iter().find(|r| r.key == "reason:silly").unwrap();
        for (band, pile) in [(Band::Recent, row.recent), (Band::Before, row.before)] {
            let points: Vec<&Point> = c.points.iter().filter(|p| p.band == band).collect();
            let hits: u32 = points.iter().map(|p| p.reasons[silly()]).sum();
            let moves: u32 = points.iter().map(|p| p.moves).sum();
            assert_eq!((hits, moves), (pile.hits, pile.base), "{band:?}");
        }
    }
}
