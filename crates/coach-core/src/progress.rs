//! What the Progress page adds to the weakness profile (Step 10s). Pure, no I/O.
//!
//! - [`rules`]: the move groups with a rate (reasons, missed themes, phases, clock, pieces, castling
//!   moves). One table, so the bars, the puzzle counts and the hub's group filter all use the same
//!   rule for "this move is in this group".
//! - [`compare`]: his newest 20 games against the 20 before, per group, with a noise guard. The 40
//!   games are split at random into two piles of 20, [`SPLITS`] times, with a fixed seed; the middle
//!   95% of the differences is the range. A difference outside the range says better or worse,
//!   inside it says "about the same".
//! - [`train_for`]: whether a group has a "Train this" button.

use crate::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
use crate::outside::OutsideTheme;
use crate::profile::{ClockBucket, ProfileGame, Section};
use crate::themes;

/// Games in each pile of the command line's comparison (the page lets him choose, see
/// [`WINDOW_CHOICES`]).
pub const PILE: usize = 20;
/// The pile sizes the Progress page offers (Step 10bb) and the one it starts with.
pub const WINDOW_CHOICES: [usize; 5] = [10, 25, 50, 100, 200];
pub const DEFAULT_WINDOW: usize = 25;
/// How many random splits make the range.
pub const SPLITS: usize = 2000;
/// The fixed seed: the same games always give the same answer. (Any seed gives the same verdicts on
/// his data; the range edges move by about 0.3. Step 10s tried six and kept the first that was
/// inside 0.3 of the entry's probe on all three examples.)
pub const SEED: u64 = 0x00A1;
/// A group has "Train this" with its own puzzles when this many of them fall in it.
pub const TRAIN_MIN_PUZZLES: u32 = 5;

/// What a rule counts and what it is a rate of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Every weak move.
    AllWeak,
    Reason(MistakeReason),
    Theme(u8),
    Phase(Phase),
    Clock(ClockBucket),
    Piece(Piece),
    Castle,
}

/// One group with a rate per 100 moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub key: String,
    pub section: Section,
    pub label: String,
    kind: Kind,
}

impl Rule {
    /// The move is one of the group's weak moves (what the rate counts).
    pub fn hit(&self, f: &MoveFacts) -> bool {
        let weak = f.reason.is_some();
        match self.kind {
            Kind::AllWeak => weak,
            Kind::Reason(r) => f.reason == Some(r),
            Kind::Theme(bit) => weak && f.themes & bit != 0,
            _ => weak && self.base(f),
        }
    }

    /// The move is one of what the rate is per 100 of: every move for a reason, a theme or all weak
    /// moves; the moves in the group for a phase, a clock bucket, a piece or castling.
    pub fn base(&self, f: &MoveFacts) -> bool {
        match self.kind {
            Kind::AllWeak | Kind::Reason(_) | Kind::Theme(_) => true,
            Kind::Phase(p) => f.phase == p,
            Kind::Clock(b) => f.clock_share.map(ClockBucket::of) == Some(b),
            Kind::Piece(p) => f.piece == p,
            Kind::Castle => f.kinds.has(MoveKinds::CASTLE),
        }
    }

    /// A weak move of his (a puzzle's move is one) falls in the group.
    pub fn holds(&self, f: &MoveFacts) -> bool {
        match self.kind {
            Kind::AllWeak | Kind::Reason(_) | Kind::Theme(_) => self.hit(f),
            _ => self.base(f),
        }
    }
}

/// Every rule, in the order the page shows them.
pub fn rules() -> Vec<Rule> {
    let mut out = vec![Rule {
        key: "weak:all".to_owned(),
        section: Section::Reasons,
        label: "All weak moves".to_owned(),
        kind: Kind::AllWeak,
    }];
    for r in MistakeReason::ALL {
        out.push(Rule {
            key: format!("reason:{}", r.name()),
            section: Section::Reasons,
            label: crate::plain::reason_title(r).to_owned(),
            kind: Kind::Reason(r),
        });
    }
    for (bit, key, label) in themes::ALL {
        out.push(Rule {
            key: format!("theme:{key}"),
            section: Section::Themes,
            label: format!("Missed {}", label.to_lowercase()),
            kind: Kind::Theme(bit),
        });
    }
    for p in Phase::ALL {
        out.push(Rule {
            key: format!("phase:{}", p.name()),
            section: Section::Phase,
            label: crate::plain::phase_phrase(p).to_owned(),
            kind: Kind::Phase(p),
        });
    }
    for b in ClockBucket::ALL {
        out.push(Rule {
            key: b.key().to_owned(),
            section: Section::Clock,
            label: crate::plain::clock_phrase(b.words()),
            kind: Kind::Clock(b),
        });
    }
    for p in Piece::ALL {
        out.push(Rule {
            key: format!("piece:{}", p.name()),
            section: Section::Piece,
            label: crate::plain::piece_phrase(p.name()),
            kind: Kind::Piece(p),
        });
    }
    out.push(Rule {
        key: "castle:moves".to_owned(),
        section: Section::Castling,
        label: "Castling moves".to_owned(),
        kind: Kind::Castle,
    });
    out
}

/// The keys of the groups a weak move of his falls in (for the hub's group filter).
pub fn groups_of(f: &MoveFacts) -> Vec<String> {
    rules()
        .into_iter()
        .filter(|r| r.key != "weak:all" && r.holds(f))
        .map(|r| r.key)
        .collect()
}

/// His own puzzles in each group: one count per rule key, from the facts of each puzzle's move.
pub fn puzzle_counts(facts: &[&MoveFacts]) -> std::collections::BTreeMap<String, u32> {
    let rules = rules();
    let mut out = std::collections::BTreeMap::new();
    for r in &rules {
        let n = facts.iter().filter(|f| r.holds(f)).count();
        out.insert(r.key.clone(), u32::try_from(n).unwrap_or(u32::MAX));
    }
    out
}

/// Which way a group moved, beyond chance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Better,
    Worse,
    Same,
    /// No rate in one of the piles (no moves of that kind).
    Unknown,
}

impl Trend {
    pub fn key(self) -> &'static str {
        match self {
            Trend::Better => "better",
            Trend::Worse => "worse",
            Trend::Same => "same",
            Trend::Unknown => "unknown",
        }
    }
}

/// One pile of games for one group: weak moves of the group, and what they are per 100 of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pile {
    pub hits: u32,
    pub base: u32,
}

impl Pile {
    pub fn rate(self) -> Option<f64> {
        (self.base > 0).then(|| f64::from(self.hits) * 100.0 / f64::from(self.base))
    }
}

/// One group, the newest N games against the N before.
#[derive(Debug, Clone, PartialEq)]
pub struct Compare {
    pub key: String,
    pub section: Section,
    pub label: String,
    pub recent: Pile,
    pub before: Pile,
    /// recent rate minus before rate, per 100 moves.
    pub diff: Option<f64>,
    /// The middle 95% of the differences random splits of the 2N games give.
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub trend: Trend,
}

/// splitmix64: a tiny seeded generator (no dependency, the same numbers everywhere).
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `n` (`n` > 0).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }
}

/// The random splits of the 2N games into two piles of N: the same for every number compared.
fn splits_of(pile: usize) -> Vec<Vec<usize>> {
    let mut rng = Rng(SEED);
    let mut splits: Vec<Vec<usize>> = Vec::with_capacity(SPLITS);
    let mut order: Vec<usize> = (0..2 * pile).collect();
    for _ in 0..SPLITS {
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        splits.push(order.clone());
    }
    splits
}

/// A number per pile: the sum of one column over the sum of the other, times `scale`; `None` with nothing to divide by.
fn ratio(num: &[f64], den: &[f64], scale: f64, at: &[usize]) -> Option<f64> {
    let n: f64 = at.iter().map(|i| num[*i]).sum();
    let d: f64 = at.iter().map(|i| den[*i]).sum();
    (d > 0.0).then(|| n * scale / d)
}

/// How one number moved: the newest pile minus the one before, the middle 95% of what random
/// splits give, and whether that is beyond them. `games` is the 2N games' two columns, oldest first.
struct Moved {
    diff: f64,
    low: f64,
    high: f64,
    /// `Better` or `Worse` in the sense of the number: a higher one is better when `higher_is_better`.
    trend: Trend,
}

fn moved(
    num: &[f64],
    den: &[f64],
    scale: f64,
    higher_is_better: bool,
    splits: &[Vec<usize>],
) -> Option<Moved> {
    let pile = num.len() / 2;
    let before: Vec<usize> = (0..pile).collect();
    let recent: Vec<usize> = (pile..2 * pile).collect();
    let diff = ratio(num, den, scale, &recent)? - ratio(num, den, scale, &before)?;
    let mut diffs: Vec<f64> = splits
        .iter()
        .filter_map(|s| {
            Some(ratio(num, den, scale, &s[pile..])? - ratio(num, den, scale, &s[..pile])?)
        })
        .collect();
    diffs.sort_by(f64::total_cmp);
    let at = |q: f64| -> f64 {
        let last = diffs.len().saturating_sub(1);
        let i = (q * last as f64).round();
        diffs.get(i as usize).copied().unwrap_or(0.0)
    };
    let (low, high) = (at(0.025), at(0.975));
    let trend = if diff > high {
        if higher_is_better {
            Trend::Better
        } else {
            Trend::Worse
        }
    } else if diff < low {
        if higher_is_better {
            Trend::Worse
        } else {
            Trend::Better
        }
    } else {
        Trend::Same
    };
    Some(Moved {
        diff,
        low,
        high,
        trend,
    })
}

fn count_where<T>(items: &[T], keep: impl Fn(&T) -> bool) -> f64 {
    items.iter().filter(|x| keep(x)).count() as f64
}

/// The newest `pile` games against the `pile` before them, group by group. `games` is oldest
/// first (as `profile::window_of` gives). `None` when there are fewer than two piles of games, or
/// the pile is 0.
pub fn compare(games: &[ProfileGame], pile: usize) -> Option<Vec<Compare>> {
    if pile == 0 || games.len() < 2 * pile {
        return None;
    }
    let forty = &games[games.len() - 2 * pile..];
    let splits = splits_of(pile);
    let mut out = Vec::new();
    for rule in rules() {
        let hits: Vec<f64> = forty
            .iter()
            .map(|g| count_where(&g.moves, |m| rule.hit(&m.facts)))
            .collect();
        let base: Vec<f64> = forty
            .iter()
            .map(|g| count_where(&g.moves, |m| rule.base(&m.facts)))
            .collect();
        let pile_of = |half: std::ops::Range<usize>| Pile {
            hits: hits[half.clone()].iter().sum::<f64>() as u32,
            base: base[half].iter().sum::<f64>() as u32,
        };
        let recent = pile_of(pile..2 * pile);
        let before = pile_of(0..pile);
        let m = moved(&hits, &base, 100.0, false, &splits);
        out.push(Compare {
            key: rule.key,
            section: rule.section,
            label: rule.label,
            recent,
            before,
            diff: m.as_ref().map(|m| m.diff),
            low: m.as_ref().map(|m| m.low),
            high: m.as_ref().map(|m| m.high),
            trend: m.map_or(Trend::Unknown, |m| m.trend),
        });
    }
    Some(out)
}

/// Which way one row of All the numbers went (Step 10bk): the number itself (up or down) and
/// whether that is better, worse or could be luck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrow {
    /// `accuracy`, `weak:all`, `cost:reason:*`, `phase:*`, the clock keys, `piece:*`,
    /// `castle:kingside`, `castle:queenside`, `lost:*`, `convert:won`, `convert:saved` or `puzzles:right`.
    pub key: String,
    pub up: bool,
    pub trend: Trend,
}

/// An arrow for every row that can get better or worse, the newest `pile` games against the `pile`
/// before. A row with no number in either pile, or the same number in both, has none.
pub fn arrows(games: &[ProfileGame], pile: usize) -> Vec<Arrow> {
    if pile == 0 || games.len() < 2 * pile {
        return Vec::new();
    }
    let forty = &games[games.len() - 2 * pile..];
    let splits = splits_of(pile);
    let mut out = Vec::new();
    let mut add = |key: String,
                   scale: f64,
                   higher_is_better: bool,
                   column: &dyn Fn(&ProfileGame) -> (f64, f64)| {
        let (num, den): (Vec<f64>, Vec<f64>) = forty.iter().map(column).unzip();
        if let Some(m) = moved(&num, &den, scale, higher_is_better, &splits)
            && m.diff.abs() > 1e-9
        {
            out.push(Arrow {
                key,
                up: m.diff > 0.0,
                trend: m.trend,
            });
        }
    };

    add("accuracy".to_owned(), 1.0, true, &|g| match g.accuracy {
        Some(a) => (a, 1.0),
        None => (0.0, 0.0),
    });
    for rule in rules() {
        let shown = match rule.kind {
            Kind::AllWeak | Kind::Phase(_) | Kind::Clock(_) | Kind::Piece(_) => true,
            Kind::Reason(_) | Kind::Theme(_) | Kind::Castle => false,
        };
        if shown {
            add(rule.key.clone(), 100.0, false, &|g| {
                (
                    count_where(&g.moves, |m| rule.hit(&m.facts)),
                    count_where(&g.moves, |m| rule.base(&m.facts)),
                )
            });
        }
    }
    // the rows of "Why moves went wrong" show the winning chance lost in 100 moves
    for reason in MistakeReason::ALL {
        add(
            format!("cost:reason:{}", reason.name()),
            100.0,
            false,
            &|g| {
                let lost: f64 = g
                    .moves
                    .iter()
                    .filter(|m| m.facts.reason == Some(reason))
                    .map(crate::profile::ProfileMove::cost)
                    .sum();
                (lost, g.moves.len() as f64)
            },
        );
    }
    // the castling rows show points per game among the games castled that way
    for (key, side) in [
        ("castle:kingside", crate::profile::Castle::Kingside),
        ("castle:queenside", crate::profile::Castle::Queenside),
    ] {
        add(
            key.to_owned(),
            100.0,
            true,
            &|g| match (g.castled() == Some(side), g.score()) {
                (true, Some(points)) => (points, 1.0),
                _ => (0.0, 0.0),
            },
        );
    }
    // games lost by each kind of turning move, per 100 games
    let turned = MistakeReason::ALL
        .iter()
        .map(|r| (format!("lost:{}", r.name()), Some(*r)))
        .chain(std::iter::once(("lost:not_weak".to_owned(), None)));
    for (key, reason) in turned {
        add(key, 100.0, false, &|g| {
            let hit = g
                .moves
                .iter()
                .any(|m| m.facts.turning_point && m.facts.reason == reason);
            (f64::from(u8::from(hit)), 1.0)
        });
    }
    // games that reached a winning and a lost position, per 100 games
    add("convert:won".to_owned(), 100.0, true, &|g| {
        let hit = !g.moves.is_empty() && g.best_chance() >= crate::profile::WON_AT;
        (f64::from(u8::from(hit)), 1.0)
    });
    add("convert:saved".to_owned(), 100.0, false, &|g| {
        let hit = !g.moves.is_empty() && g.worst_chance() <= crate::profile::LOST_AT;
        (f64::from(u8::from(hit)), 1.0)
    });
    out
}

/// Fewer tries than this in a pile say nothing about getting better.
const MIN_TRIES: usize = 5;

/// The arrow of "Puzzles right" (Step 10bo): the share solved in the newest tries against the ones before them; `solved` is
/// oldest first. A pile holds as many tries as the page's pile holds games, or half of all tries while there are fewer.
/// With the size of a pile; `None` under [`MIN_TRIES`] in each, or when the share did not move.
pub fn puzzle_arrow(solved: &[bool], pile: usize) -> Option<(Arrow, usize)> {
    let n = pile.min(solved.len() / 2);
    if n < MIN_TRIES {
        return None;
    }
    let right: Vec<f64> = solved[solved.len() - 2 * n..]
        .iter()
        .map(|s| f64::from(u8::from(*s)))
        .collect();
    let m = moved(&right, &vec![1.0; 2 * n], 100.0, true, &splits_of(n))?;
    let arrow = Arrow {
        key: "puzzles:right".to_owned(),
        up: m.diff > 0.0,
        trend: m.trend,
    };
    (m.diff.abs() > 1e-9).then_some((arrow, n))
}

/// Where "Train this" goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Train {
    /// His own puzzles in the group (the hub, filtered by the group): this many.
    Own(u32),
    /// Lichess puzzles of this theme (10aq).
    Lichess(OutsideTheme),
}

/// The Lichess theme a group maps to: forks, pins, hanging pieces, back-rank mates, mates in 1 to 3
/// and the missed-mate reason. Nothing else has one.
pub fn lichess_theme(key: &str) -> Option<OutsideTheme> {
    match key {
        "theme:fork" => Some(OutsideTheme::Fork),
        "theme:pin" => Some(OutsideTheme::Pin),
        "theme:hanging_piece" => Some(OutsideTheme::HangingPiece),
        "theme:back_rank_mate" => Some(OutsideTheme::BackRankMate),
        "theme:mate_in_1" | "theme:mate_in_2" | "theme:mate_in_3" => Some(OutsideTheme::Mate),
        _ if key == format!("reason:{}", MistakeReason::MissedMate.name()) => {
            Some(OutsideTheme::Mate)
        }
        _ => None,
    }
}

/// "Train this" for a group: his own puzzles when [`TRAIN_MIN_PUZZLES`] or more fall in it, else a
/// Lichess theme when the group maps to one, else nothing.
pub fn train_for(key: &str, own_puzzles: u32) -> Option<Train> {
    if own_puzzles >= TRAIN_MIN_PUZZLES {
        Some(Train::Own(own_puzzles))
    } else {
        lichess_theme(key).map(Train::Lichess)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Color, GameId, GameResult, TimeControl};
    use crate::profile::{ProfileMove, Window, weaknesses};
    use time::{Date, Month};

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

    fn mv(f: MoveFacts) -> ProfileMove {
        ProfileMove {
            ply: 0,
            san: "e4".into(),
            grade: None,
            facts: f,
            chance_before: 60.0,
            chance_after: 50.0,
        }
    }

    fn game(i: i64, moves: Vec<ProfileMove>) -> ProfileGame {
        ProfileGame {
            opponent: String::new(),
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
            speed: crate::details::Speed::Unknown,
            rating: None,
            family: None,
            accuracy: Some(70.0),
            moves,
        }
    }

    /// 40 games of 100 moves: the older 20 have `old` silly moves a game on average, the newer 20
    /// `new`. Games differ from each other by `step` times -2 to +2 (it adds up to the mean).
    fn forty_with(old: usize, new: usize, step: usize) -> Vec<ProfileGame> {
        (0..40)
            .map(|i| {
                let mean = if i < 20 { old } else { new };
                let silly =
                    (mean + step * usize::try_from(i % 5).unwrap()).saturating_sub(2 * step);
                game(
                    i64::from(i),
                    (0..100)
                        .map(|k| mv(facts((k < silly).then_some(MistakeReason::Silly))))
                        .collect(),
                )
            })
            .collect()
    }

    fn forty(old: usize, new: usize) -> Vec<ProfileGame> {
        forty_with(old, new, 1)
    }

    fn silly(c: &[Compare]) -> &Compare {
        c.iter().find(|c| c.key == "reason:silly").unwrap()
    }

    /// S10s-4: a planted doubling says worse, a halving says better, no change says the same, and the
    /// same seed always gives the same answer.
    #[test]
    fn s10s_4_the_noise_guard_says_worse_better_or_about_the_same() {
        let worse = compare(&forty(5, 10), PILE).unwrap();
        assert_eq!(silly(&worse).trend, Trend::Worse, "{:?}", silly(&worse));
        assert_eq!(
            silly(&worse).recent,
            Pile {
                hits: 200,
                base: 2000
            }
        );
        assert_eq!(
            silly(&worse).before,
            Pile {
                hits: 100,
                base: 2000
            }
        );
        let better = compare(&forty(10, 5), PILE).unwrap();
        assert_eq!(silly(&better).trend, Trend::Better);
        let same = compare(&forty(7, 7), PILE).unwrap();
        assert_eq!(silly(&same).trend, Trend::Same);
        // the same seed, the same answer, down to the range
        assert_eq!(compare(&forty(5, 10), PILE), Some(worse.clone()));
        // a group that never happens has no change to report, and no range to be outside of
        let none = worse.iter().find(|c| c.key == "reason:missed_win").unwrap();
        assert_eq!(none.trend, Trend::Same);
        // fewer than two piles of games: no comparison
        assert!(compare(&forty(5, 10)[1..], PILE).is_none());
        // a group with no moves in a pile has no rate
        let mut games = forty(5, 10);
        for g in &mut games[20..] {
            g.moves.retain(|m| m.facts.piece != Piece::Pawn);
        }
        let c = compare(&games, PILE).unwrap();
        let pawn = c.iter().find(|c| c.key == "piece:pawn").unwrap();
        assert_eq!((pawn.trend, pawn.diff), (Trend::Unknown, None));
    }

    /// S10bb-1: the pile size is the caller's. The newest 2N games are the two piles, whatever came
    /// before; fewer than 2N games, or a pile of 0, give no comparison.
    #[test]
    fn s10bb_1_the_pile_is_the_callers() {
        let games: Vec<ProfileGame> = (0..60)
            .map(|i| {
                let silly = if i < 40 { 4 } else { 12 };
                game(
                    i64::from(i),
                    (0..100)
                        .map(|k| mv(facts((k < silly).then_some(MistakeReason::Silly))))
                        .collect(),
                )
            })
            .collect();
        // pile 10: the newest 20 games (ids 40..60 are all silly 12, so recent = before = 12)
        let ten = compare(&games, 10).unwrap();
        assert_eq!(
            silly(&ten).recent,
            Pile {
                hits: 120,
                base: 1000
            }
        );
        assert_eq!(
            silly(&ten).before,
            Pile {
                hits: 120,
                base: 1000
            }
        );
        assert_eq!(silly(&ten).trend, Trend::Same);
        // pile 25: games 35..60 (5 at 4 silly, 20 at 12) against games 10..35 (all 4)
        let big = compare(&games, 25).unwrap();
        assert_eq!(silly(&big).recent.base, 2500);
        assert_eq!(silly(&big).recent.hits, 5 * 4 + 20 * 12);
        assert_eq!(silly(&big).before.hits, 25 * 4);
        assert_eq!(silly(&big).trend, Trend::Worse);
        // the pile sizes of the page, and the edge cases
        assert!(compare(&games, 30).is_some());
        assert!(
            compare(&games, 31).is_none(),
            "62 games are needed, 60 given"
        );
        assert!(compare(&games, 0).is_none());
    }

    /// A small change is inside the range: 6 against 5 silly moves per 100 is chance, not a trend.
    #[test]
    fn a_small_change_is_about_the_same() {
        let c = compare(&forty_with(5, 6, 2), PILE).unwrap();
        assert_eq!(silly(&c).trend, Trend::Same, "{:?}", silly(&c));
        let range = silly(&c);
        assert!(range.low.unwrap() < 0.0 && range.high.unwrap() > 0.0);
    }

    /// S10s-5: the Train-this rule.
    #[test]
    fn s10s_5_train_this_needs_five_puzzles_or_a_lichess_theme() {
        // Silly has 3 puzzles and no Lichess theme: nothing
        assert_eq!(train_for("reason:silly", 3), None);
        assert_eq!(train_for("reason:silly", 4), None);
        assert_eq!(train_for("reason:silly", 5), Some(Train::Own(5)));
        assert_eq!(train_for("reason:ignored_threat", 32), Some(Train::Own(32)));
        // through Lichess when his own puzzles are too few
        assert_eq!(
            train_for("theme:fork", 0),
            Some(Train::Lichess(OutsideTheme::Fork))
        );
        assert_eq!(
            train_for("theme:pin", 2),
            Some(Train::Lichess(OutsideTheme::Pin))
        );
        assert_eq!(
            train_for("theme:hanging_piece", 1),
            Some(Train::Lichess(OutsideTheme::HangingPiece))
        );
        assert_eq!(
            train_for("theme:back_rank_mate", 0),
            Some(Train::Lichess(OutsideTheme::BackRankMate))
        );
        for key in [
            "theme:mate_in_1",
            "theme:mate_in_2",
            "theme:mate_in_3",
            "reason:missed_mate",
        ] {
            assert_eq!(
                train_for(key, 0),
                Some(Train::Lichess(OutsideTheme::Mate)),
                "{key}"
            );
        }
        // mate in 4 or more has no set, a phase has none
        assert_eq!(train_for("theme:mate_in_4_plus", 0), None);
        assert_eq!(train_for("phase:endgame", 4), None);
        // his own puzzles win over Lichess when there are enough
        assert_eq!(train_for("theme:fork", 6), Some(Train::Own(6)));
    }

    /// Every rule counts what its profile group counts, so the bars, the puzzle counts and the
    /// profile cannot disagree.
    #[test]
    fn each_rule_counts_what_the_profile_group_counts() {
        let mut games = Vec::new();
        for i in 0..8 {
            let mut moves = Vec::new();
            for k in 0..60 {
                let mut f = facts((k % 3 != 0).then_some(MistakeReason::ALL[k % 9]));
                f.phase = Phase::ALL[k % 3];
                f.piece = Piece::ALL[(k + i as usize) % 6];
                f.clock_share = (k % 4 != 0).then_some([0.01, 0.05, 0.2, 0.4, 0.9][k % 5]);
                f.themes = if k % 7 == 0 {
                    themes::FORK | themes::MATE_IN_2
                } else {
                    0
                };
                if k % 11 == 0 {
                    f.kinds = MoveKinds::CASTLE;
                }
                moves.push(mv(f));
            }
            games.push(game(i, moves));
        }
        let profile = weaknesses(&games, Window::All);
        for rule in rules() {
            let hits: usize = games
                .iter()
                .flat_map(|g| &g.moves)
                .filter(|m| rule.hit(&m.facts))
                .count();
            let base: usize = games
                .iter()
                .flat_map(|g| &g.moves)
                .filter(|m| rule.base(&m.facts))
                .count();
            if rule.key == "weak:all" {
                assert_eq!(hits as u32, profile.weak);
                continue;
            }
            let g = profile
                .group(&rule.key)
                .unwrap_or_else(|| panic!("no group {}", rule.key));
            assert_eq!(hits as u32, g.count, "{}", rule.key);
            if rule.section != Section::Reasons && rule.section != Section::Themes {
                assert_eq!(base as u32, g.moves, "{}", rule.key);
            }
        }
    }

    #[test]
    fn a_weak_move_falls_in_the_groups_that_describe_it() {
        let mut f = facts(Some(MistakeReason::Silly));
        f.phase = Phase::Endgame;
        f.piece = Piece::Queen;
        f.themes = themes::FORK;
        let keys = groups_of(&f);
        for want in ["reason:silly", "theme:fork", "phase:endgame", "piece:queen"] {
            assert!(keys.contains(&want.to_owned()), "{want} in {keys:?}");
        }
        assert!(!keys.contains(&"phase:opening".to_owned()));
        assert!(!keys.contains(&"castle:moves".to_owned()));
        let counts = puzzle_counts(&[&f, &f, &facts(Some(MistakeReason::HungPiece))]);
        assert_eq!(counts["reason:silly"], 2);
        assert_eq!(counts["reason:hung_piece"], 1);
        assert_eq!(counts["phase:middlegame"], 1);
        assert_eq!(counts["weak:all"], 3);
    }

    /// Mutants: the generator gives the published splitmix64 numbers for seed 0 (so the same seed
    /// gives the same splits on every machine), and `below` stays under its limit.
    #[test]
    fn the_generator_is_splitmix64() {
        let mut rng = Rng(0);
        assert_eq!(rng.next(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.next(), 0x06C4_5D18_8009_454F);
        let mut rng = Rng(7);
        assert!((0..200).all(|_| rng.below(5) < 5));
    }

    /// Mutants: no moves of a kind is "no rate", not 0 and not a division by zero.
    #[test]
    fn a_rate_needs_moves_to_divide_by() {
        assert_eq!(ratio(&[3.0, 0.0], &[0.0, 0.0], 100.0, &[0, 1]), None);
        assert_eq!(ratio(&[1.0, 0.0], &[4.0, 0.0], 100.0, &[0, 1]), Some(25.0));
        assert_eq!(ratio(&[1.0, 1.0], &[1.0, 3.0], 100.0, &[0, 1]), Some(50.0));
    }

    /// Mutants: the two ends of the range are fixed by the seed. The numbers come from an
    /// independent Python port of splitmix64 and the split logic (2,000 splits of 40 games).
    #[test]
    fn the_range_is_the_one_the_seed_gives() {
        let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
        let small = compare(&forty_with(5, 6, 2), PILE).unwrap();
        assert!(near(silly(&small).low, -1.8), "{:?}", silly(&small));
        assert!(near(silly(&small).high, 1.8), "{:?}", silly(&small));
        let big = compare(&forty(5, 10), PILE).unwrap();
        assert!(near(silly(&big).low, -1.8), "{:?}", silly(&big));
        assert!(near(silly(&big).high, 1.9), "{:?}", silly(&big));
        assert_eq!(silly(&big).diff.map(|d| (d * 10.0).round()), Some(50.0));
    }

    /// Mutants: each verdict has its own key (the page and the tests read them).
    #[test]
    fn each_trend_has_its_own_key() {
        let keys = [Trend::Better, Trend::Worse, Trend::Same, Trend::Unknown].map(Trend::key);
        assert_eq!(keys, ["better", "worse", "same", "unknown"]);
    }

    fn arrow<'a>(list: &'a [Arrow], key: &str) -> Option<&'a Arrow> {
        list.iter().find(|a| a.key == key)
    }

    #[test]
    fn s10bk_9_the_arrow_follows_the_number_and_its_colour_says_better_or_worse() {
        // the newer 20 games have more silly moves and more accuracy
        let mut games = forty_with(2, 20, 0);
        for (i, g) in games.iter_mut().enumerate() {
            g.accuracy = Some(if i < 20 { 60.0 } else { 80.0 });
        }
        let a = arrows(&games, 20);
        let accuracy = arrow(&a, "accuracy").unwrap();
        assert_eq!((accuracy.up, accuracy.trend), (true, Trend::Better));
        let weak = arrow(&a, "weak:all").unwrap();
        assert_eq!((weak.up, weak.trend), (true, Trend::Worse));
        let cost = arrow(&a, "cost:reason:silly").unwrap();
        assert_eq!((cost.up, cost.trend), (true, Trend::Worse));
        // the same rates the other way round: fewer is better, the arrow goes down
        let fewer = arrows(&forty_with(20, 2, 0), 20);
        let weak = arrow(&fewer, "weak:all").unwrap();
        assert_eq!((weak.up, weak.trend), (false, Trend::Better));
    }

    #[test]
    fn s10bk_10_no_games_before_or_no_change_means_no_arrow() {
        let games = forty_with(2, 20, 0);
        assert!(arrows(&games, 21).is_empty());
        assert!(arrows(&games, 0).is_empty());
        let same = arrows(&forty_with(5, 5, 0), 20);
        assert!(arrow(&same, "weak:all").is_none());
        // no game castled: no row, no arrow
        assert!(arrow(&same, "castle:kingside").is_none());
        // the totals and the count of games never castled have no arrow at all
        for key in ["games", "moves", "castle:never", "reason:silly"] {
            assert!(arrow(&arrows(&games, 20), key).is_none(), "{key}");
        }
    }

    fn tries(before: [bool; 10], recent: [bool; 10]) -> Vec<bool> {
        before.into_iter().chain(recent).collect()
    }

    /// `n` right answers, then wrong ones.
    fn right(n: usize) -> [bool; 10] {
        std::array::from_fn(|i| i < n)
    }

    #[test]
    fn s10bo_24_puzzles_right_has_an_arrow_when_the_share_moved() {
        let (up, pile) = puzzle_arrow(&tries(right(1), right(10)), 10).unwrap();
        assert_eq!(
            (up.key.as_str(), up.up, up.trend, pile),
            ("puzzles:right", true, Trend::Better, 10)
        );
        let (down, _) = puzzle_arrow(&tries(right(10), right(1)), 10).unwrap();
        assert_eq!((down.up, down.trend), (false, Trend::Worse));
        let (luck, _) = puzzle_arrow(&tries(right(5), right(6)), 10).unwrap();
        assert_eq!((luck.up, luck.trend), (true, Trend::Same));
        // the same share in both piles did not move
        assert!(puzzle_arrow(&tries(right(5), right(5)), 10).is_none());
    }

    #[test]
    fn s10bo_24_the_piles_are_the_newest_tries_never_more_than_there_are_and_never_under_five() {
        // the page compares 25 games, only 20 tries are there: 10 against 10
        assert_eq!(
            puzzle_arrow(&tries(right(1), right(10)), 25).map(|(_, n)| n),
            Some(10)
        );
        // an odd one out is the oldest: wrong once, then 5 wrong, then 5 right
        let eleven: Vec<bool> = [vec![false; 6], vec![true; 5]].concat();
        let (a, n) = puzzle_arrow(&eleven, 25).unwrap();
        assert_eq!((a.up, n), (true, 5));
        // a smaller pile reads only the newest: the last 10 of 20 are all right
        assert!(puzzle_arrow(&tries(right(1), right(10)), 5).is_none());
        assert!(puzzle_arrow(&eleven[2..], 25).is_none(), "4 against 4");
        assert!(puzzle_arrow(&[], 25).is_none());
        assert!(puzzle_arrow(&tries(right(1), right(10)), 0).is_none());
    }

    #[test]
    fn s10bk_9_lost_games_by_kind_and_winning_positions_are_counted_per_game() {
        let mut games = forty_with(0, 0, 0);
        for (i, g) in games.iter_mut().enumerate() {
            g.result = GameResult::BlackWins;
            // the newer half: every game lost by a silly move, after standing winning
            if i >= 20 {
                let mut m = mv(facts(Some(MistakeReason::Silly)));
                m.facts.turning_point = true;
                m.chance_before = 95.0;
                g.moves.push(m);
            }
        }
        let a = arrows(&games, 20);
        let lost = arrow(&a, "lost:silly").unwrap();
        assert_eq!((lost.up, lost.trend), (true, Trend::Worse));
        let won = arrow(&a, "convert:won").unwrap();
        assert_eq!((won.up, won.trend), (true, Trend::Better));
        assert!(arrow(&a, "lost:not_weak").is_none());
    }
}
