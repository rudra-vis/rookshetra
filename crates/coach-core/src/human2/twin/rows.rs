//! The rows of the twin report: real games against twin games, each with the range the ratio of
//! two sets drawn from the real games alone falls in 95% of the time.

use super::{GameRead, Lands, MATERIAL_AT, SideRead};
use crate::grades::Grade;
use crate::human2::{OptKind, PawnTake, Piece, Step, measure, replay::SINCE};
use crate::levels::SplitMix64;
use std::collections::BTreeMap;

/// Draws behind a row's range, and their seed.
pub const DRAWS: usize = 2_000;
pub const DRAW_SEED: u64 = 7;
/// A first move one side or the other used in at least this share of its games gets a row.
const OPENING_SHARE: f64 = 5.0;
/// Room for rounding.
const ROUNDING: f64 = 1e-9;

/// How a row reads a set of games. Each game gives a numerator and a denominator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    /// The numerators' sum over the denominators' sum.
    Share,
    /// The sample standard deviation, between the games, of numerator over denominator.
    Spread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Inside,
    Out,
    /// One of the two sets has no case to read.
    NoCase,
}

/// One row: real, twin, twin over real, and the range real games give. Reported, never gated.
#[derive(Debug, Clone, PartialEq)]
pub struct TwinRow {
    pub name: String,
    pub real: Option<f64>,
    pub twin: Option<f64>,
    /// `None` when the real games never show it.
    pub ratio: Option<f64>,
    pub range: Option<(f64, f64)>,
    pub verdict: Verdict,
}

/// A group of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<TwinRow>,
}

type Cell = (f64, f64);

fn value<'a>(stat: Stat, cells: impl Iterator<Item = &'a Cell>) -> Option<f64> {
    match stat {
        Stat::Share => {
            let (n, d) = cells.fold((0.0, 0.0), |(n, d), c| (n + c.0, d + c.1));
            (d > 0.0).then(|| n / d)
        }
        Stat::Spread => {
            let values: Vec<f64> = cells.filter(|c| c.1 > 0.0).map(|c| c.0 / c.1).collect();
            if values.len() < 2 {
                return None;
            }
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
            let found = (squares / (values.len() - 1) as f64).sqrt();
            // games that are all alike must not read as a spread of rounding errors
            Some(if found < ROUNDING { 0.0 } else { found })
        }
    }
}

/// The 2.5th and 97.5th percentile of the ratio of two sets drawn (with replacement) from the real
/// games: one of as many games as the twin set, over one of as many as the real set.
fn range(stat: Stat, real: &[Cell], twins: usize) -> Option<(f64, f64)> {
    if real.is_empty() || twins == 0 {
        return None;
    }
    let mut rng = SplitMix64::new(DRAW_SEED);
    let mut ratios = Vec::with_capacity(DRAWS);
    for _ in 0..DRAWS {
        let mut draw = |n: usize| {
            let places: Vec<usize> = (0..n).map(|_| rng.below(real.len())).collect();
            value(stat, places.iter().filter_map(|at| real.get(*at)))
        };
        if let (Some(a), Some(b)) = (draw(twins), draw(real.len())) {
            ratios.push(if b != 0.0 {
                a / b
            } else if a == 0.0 {
                1.0
            } else {
                f64::INFINITY
            });
        }
    }
    ratios.sort_by(f64::total_cmp);
    let at = |share: f64| ratios.get((share * ratios.len() as f64) as usize).copied();
    Some((at(0.025)?, at(0.975)?))
}

/// One row from a numerator and denominator per game. The range comes from `real` alone.
pub fn row(
    name: impl Into<String>,
    stat: Stat,
    real: &[(f64, f64)],
    twin: &[(f64, f64)],
) -> TwinRow {
    let mut found = TwinRow {
        name: name.into(),
        real: value(stat, real.iter()),
        twin: value(stat, twin.iter()),
        ratio: None,
        range: None,
        verdict: Verdict::NoCase,
    };
    let (Some(r), Some(t)) = (found.real, found.twin) else {
        return found;
    };
    if r == 0.0 {
        found.verdict = if t == 0.0 {
            Verdict::Inside
        } else {
            Verdict::Out
        };
        return found;
    }
    let ratio = t / r;
    found.ratio = Some(ratio);
    found.range = range(stat, real, twin.len());
    if let Some((low, high)) = found.range {
        found.verdict = if ratio >= low - ROUNDING && ratio <= high + ROUNDING {
            Verdict::Inside
        } else {
            Verdict::Out
        };
    }
    found
}

/// The real and the twin games of a level, as the rows read them.
struct Sets<'a> {
    real: Vec<&'a SideRead>,
    twin: Vec<&'a SideRead>,
}

impl Sets<'_> {
    fn row(
        &self,
        name: impl Into<String>,
        stat: Stat,
        cell: impl Fn(&SideRead) -> Cell,
    ) -> TwinRow {
        let real: Vec<Cell> = self.real.iter().map(|g| cell(g)).collect();
        let twin: Vec<Cell> = self.twin.iter().map(|g| cell(g)).collect();
        row(name, stat, &real, &twin)
    }

    /// Per 100 counted moves (equally: percent of them).
    fn per_100(&self, name: impl Into<String>, held: impl Fn(&SideRead) -> u32) -> TwinRow {
        self.row(name, Stat::Share, |g| {
            (100.0 * f64::from(held(g)), g.steps.len() as f64)
        })
    }
}

fn count(game: &SideRead, held: impl Fn(&Step) -> bool) -> u32 {
    u32::try_from(game.steps.iter().filter(|s| held(s)).count()).unwrap_or(u32::MAX)
}

fn one(value: Option<f64>) -> Cell {
    value.map_or((0.0, 0.0), |v| (v, 1.0))
}

fn accuracy_and_grades(sets: &Sets<'_>) -> Vec<TwinRow> {
    let accuracy = |g: &SideRead| one(g.accuracy);
    let mut rows = vec![
        sets.row("accuracy per game, average", Stat::Share, accuracy),
        sets.row("accuracy per game, spread", Stat::Spread, accuracy),
        sets.per_100("weak moves per 100", |g| count(g, |s| s.weak)),
    ];
    let listed = [
        (Grade::Best, "Best per 100"),
        (Grade::Excellent, "Excellent per 100"),
        (Grade::Good, "Good per 100"),
        (Grade::Inaccuracy, "Inaccuracy per 100"),
        (Grade::Mistake, "Mistake per 100"),
        (Grade::Blunder, "Blunder per 100"),
        (Grade::Brilliant, "Brilliant per 100 (also)"),
        (Grade::Great, "Great per 100 (also)"),
        (Grade::Miss, "Miss per 100 (also)"),
    ];
    for (grade, name) in listed {
        let at = Grade::ALL.iter().position(|g| *g == grade);
        rows.push(sets.per_100(name, |g| {
            at.and_then(|at| g.grades.get(at)).copied().unwrap_or(0)
        }));
    }
    rows
}

fn kinds(sets: &Sets<'_>) -> Vec<TwinRow> {
    OptKind::ALL
        .into_iter()
        .enumerate()
        .map(|(at, kind)| {
            sets.per_100(format!("{} per 100", kind.label()), move |g| {
                g.kinds.get(at).copied().unwrap_or(0)
            })
        })
        .collect()
}

fn pieces(sets: &Sets<'_>) -> Vec<TwinRow> {
    let mut rows = Vec::new();
    for piece in Piece::MOVERS.into_iter().filter(|p| *p != Piece::King) {
        rows.push(
            sets.per_100(format!("{} given away per 100", piece.name()), move |g| {
                count(g, |s| s.given == Some(piece))
            }),
        );
    }
    for (kind, name) in [
        (
            PawnTake::Quiet,
            "put where a pawn takes it, quiet move, per 100",
        ),
        (
            PawnTake::Capture,
            "put where a pawn takes it, after a capture, per 100",
        ),
    ] {
        rows.push(sets.per_100(name, move |g| count(g, |s| s.pawn_take == Some(kind))));
    }
    for (at, lands) in Lands::ALL.into_iter().enumerate() {
        let taker = match lands {
            Lands::Pawn => "a pawn takes it per 100",
            Lands::Minor => "a knight or bishop takes it per 100",
            Lands::Rook => "a rook takes it per 100",
            Lands::Queen => "a queen takes it per 100",
            Lands::King => "the king takes it per 100 (also)",
            Lands::Nothing => "nothing takes it per 100",
        };
        rows.push(sets.per_100(format!("hung, {taker}"), move |g| {
            g.hung_on.get(at).copied().unwrap_or(0)
        }));
    }
    for piece in Piece::MOVERS {
        rows.push(
            sets.per_100(format!("{}, % of moves", piece.name()), move |g| {
                count(g, |s| s.piece == piece)
            }),
        );
    }
    for piece in Piece::MOVERS {
        rows.push(sets.row(
            format!("spread of {} moves between games", piece.name()),
            Stat::Spread,
            move |g| {
                (
                    100.0 * f64::from(count(g, |s| s.piece == piece)),
                    g.steps.len() as f64,
                )
            },
        ));
    }
    rows.push(
        sets.row("spread of weak moves between games", Stat::Spread, |g| {
            (
                100.0 * f64::from(count(g, |s| s.weak)),
                g.steps.len() as f64,
            )
        }),
    );
    rows
}

fn streaks(sets: &Sets<'_>) -> Vec<TwinRow> {
    let share = |name: String, pick: &dyn Fn(&crate::human2::Metrics) -> crate::human2::Share| {
        let cell = |g: &&SideRead| {
            let found = pick(&measure(&[vec![g.steps.clone()]]));
            (100.0 * f64::from(found.hits), f64::from(found.cases))
        };
        let real: Vec<Cell> = sets.real.iter().map(cell).collect();
        let twin: Vec<Cell> = sets.twin.iter().map(cell).collect();
        row(name, Stat::Share, &real, &twin)
    };
    let mut rows = vec![
        share("same piece on the next move, %".to_owned(), &|m| {
            m.same_piece
        }),
        share("weak after weak, %".to_owned(), &|m| m.after_weak),
        share("weak after good, %".to_owned(), &|m| m.after_good),
    ];
    for (at, (_, _, group)) in SINCE.into_iter().enumerate() {
        let moves = if group == "1" { "move" } else { "moves" };
        rows.push(share(
            format!("weak {group} {moves} after a mistake, %"),
            &move |m| m.since.get(at).copied().unwrap_or_default(),
        ));
    }
    rows
}

fn material(sets: &Sets<'_>) -> Vec<TwinRow> {
    MATERIAL_AT
        .into_iter()
        .enumerate()
        .map(|(at, number)| {
            sets.row(
                format!("material at move {number}, pawns"),
                Stat::Share,
                move |g| one(g.material.get(at).copied().flatten().map(f64::from)),
            )
        })
        .collect()
}

/// The rows of a side's first moves, one colour at a time.
fn openings(sets: &Sets<'_>) -> Vec<TwinRow> {
    let mut rows = Vec::new();
    for (white, colour, noun) in [(true, "White", "move"), (false, "Black", "reply")] {
        let used = |games: &[&SideRead]| -> BTreeMap<String, f64> {
            let own: Vec<&&SideRead> = games
                .iter()
                .filter(|g| g.white == white && g.first.is_some())
                .collect();
            let mut found = BTreeMap::new();
            for first in own.iter().filter_map(|g| g.first.as_ref()) {
                *found.entry(first.clone()).or_insert(0.0) += 100.0 / own.len() as f64;
            }
            found
        };
        let (real, twin) = (used(&sets.real), used(&sets.twin));
        let mut moves: Vec<&String> = real
            .keys()
            .chain(twin.keys().filter(|k| !real.contains_key(*k)))
            .filter(|k| {
                let most = real
                    .get(*k)
                    .copied()
                    .unwrap_or(0.0)
                    .max(twin.get(*k).copied().unwrap_or(0.0));
                most >= OPENING_SHARE
            })
            .collect();
        let share = |k: &String| real.get(k).copied().unwrap_or(0.0);
        moves.sort_by(|a, b| share(b).total_cmp(&share(a)).then(a.cmp(b)));
        for first in moves {
            rows.push(sets.row(
                format!("as {colour}, first {noun} {first}, % of those games"),
                Stat::Share,
                |g| match &g.first {
                    Some(f) if g.white == white => (if f == first { 100.0 } else { 0.0 }, 1.0),
                    _ => (0.0, 0.0),
                },
            ));
        }
    }
    rows
}

/// The rows of a whole game that belong to one side.
fn stayed_ahead(real: &[GameRead], twin: &[GameRead], yours: bool) -> Vec<TwinRow> {
    let of = |games: &[GameRead], cell: &dyn Fn(&GameRead) -> Cell| -> Vec<Cell> {
        games.iter().map(cell).collect()
    };
    let got = move |g: &GameRead| g.ahead.filter(|(you, _)| *you == yours).map(|(_, n)| n);
    let share = move |g: &GameRead| (if got(g).is_some() { 100.0 } else { 0.0 }, 1.0);
    let at = move |g: &GameRead| one(got(g).map(f64::from));
    vec![
        row(
            "got 3 pawns ahead for good, % of games (whole game)",
            Stat::Share,
            &of(real, &share),
            &of(twin, &share),
        ),
        row(
            "the move it got there, in those games (whole game)",
            Stat::Share,
            &of(real, &at),
            &of(twin, &at),
        ),
    ]
}

fn whole_games(first: &str, real: &[GameRead], twin: &[GameRead]) -> Vec<TwinRow> {
    let both = |name: &str, cell: &dyn Fn(&GameRead) -> Cell| {
        let r: Vec<Cell> = real.iter().map(cell).collect();
        let t: Vec<Cell> = twin.iter().map(cell).collect();
        row(name, Stat::Share, &r, &t)
    };
    let length = |g: &GameRead| (f64::from(g.length), 1.0);
    let decided = |g: &GameRead| (f64::from(g.ahead.map_or(g.length, |(_, n)| n)), 1.0);
    let lengths: Vec<Cell> = real.iter().map(length).collect();
    let decisions: Vec<Cell> = twin.iter().map(decided).collect();
    vec![
        both(
            &format!("{first} score, % (a stopped twin counts the eval there)"),
            &|g| one(g.score),
        ),
        both("game length in moves", &length),
        both(
            "move where the game was decided (3 pawns ahead for good, else the whole length)",
            &decided,
        ),
        row(
            "real game length against the twin's decided move",
            Stat::Share,
            &lengths,
            &decisions,
        ),
        both("games where one side got 3 pawns ahead for good, %", &|g| {
            (if g.ahead.is_some() { 100.0 } else { 0.0 }, 1.0)
        }),
        both("the move it got there, in those games", &|g| {
            one(g.ahead.map(|(_, n)| f64::from(n)))
        }),
    ]
}

/// The two sides a comparison reads, each with its own real games and twin games.
#[derive(Debug, Clone, Copy)]
pub struct Sides<'a> {
    /// "you" and "opponent", or "White" and "Black".
    pub names: [&'a str; 2],
    pub real: [&'a [SideRead]; 2],
    pub twin: [&'a [SideRead]; 2],
}

/// Every row of a level: for the player's side and the opponent's, then the whole games.
pub fn sections(real: &[GameRead], twin: &[GameRead]) -> Vec<Section> {
    let side = |games: &[GameRead], yours: bool| -> Vec<SideRead> {
        games
            .iter()
            .map(|g| {
                if yours {
                    g.you.clone()
                } else {
                    g.opponent.clone()
                }
            })
            .collect()
    };
    let (ry, ro) = (side(real, true), side(real, false));
    let (ty, to) = (side(twin, true), side(twin, false));
    let sides = Sides {
        names: ["you", "opponent"],
        real: [&ry, &ro],
        twin: [&ty, &to],
    };
    sections_of(&sides, real, twin)
}

/// The rows of two sides and then of the whole games; `real_games` and `twin_games` are read from
/// the first side's view (its score, who got ahead).
pub fn sections_of(
    sides: &Sides<'_>,
    real_games: &[GameRead],
    twin_games: &[GameRead],
) -> Vec<Section> {
    let mut found = Vec::new();
    for (at, yours) in [true, false].into_iter().enumerate() {
        let pick = |of: [&'_ [SideRead]; 2]| -> Vec<SideRead> {
            of.get(at).map(|s| s.to_vec()).unwrap_or_default()
        };
        let (r, t) = (pick(sides.real), pick(sides.twin));
        let sets = Sets {
            real: r.iter().collect(),
            twin: t.iter().collect(),
        };
        let who = sides.names.get(at).copied().unwrap_or_default();
        let mut ahead = material(&sets);
        ahead.extend(stayed_ahead(real_games, twin_games, yours));
        for (title, rows) in [
            ("accuracy and grades", accuracy_and_grades(&sets)),
            ("mistake kinds", kinds(&sets)),
            ("pieces", pieces(&sets)),
            ("streaks", streaks(&sets)),
            ("material", ahead),
            ("openings", openings(&sets)),
        ] {
            found.push(Section {
                title: format!("{who}: {title}"),
                rows,
            });
        }
    }
    let first = match sides.names[0] {
        "you" => "your".to_owned(),
        name => format!("{name}'s"),
    };
    found.push(Section {
        title: "the whole games".to_owned(),
        rows: whole_games(&first, real_games, twin_games),
    });
    found
}
