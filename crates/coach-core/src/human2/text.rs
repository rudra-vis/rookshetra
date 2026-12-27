//! The profile file of Step 10as: counts, shares, the replayed numbers and (format 4, part 4) the
//! weights of the two pickers, tab separated. Format 5 (Step 10ay) adds the rating band of the
//! habits and the weights of One pick + habits. Format 6 (Step 10bh) gives every think the clock of
//! its game. Formats 3 to 5 are read too: 3 has no weights, 4 none for the habits, 5 no clocks.

use super::habits::BANDS;
use super::pick1::{self, Picker, Weights};
use super::{Opt, OptKind, Piece, Profile2, Tally, Weight};
use crate::grades::Grade;
use crate::human::{Count, Think, Tier};
use std::fmt::Write as _;

/// The format of the profile file; Step 10aj's is 1, and 2 had no "Pawn takes it" kinds.
const FORMAT: u32 = 6;
/// The format whose thinks only say whether their game had the most common clock.
const NO_CLOCKS: u32 = 5;
/// The format with the weights of the first two pickers and no band.
const NO_HABITS: u32 = 4;
/// The format before the pickers' weights: everything else is the same.
const NO_WEIGHTS: u32 = 3;

const GRADES: [Grade; 10] = [
    Grade::Brilliant,
    Grade::Great,
    Grade::Best,
    Grade::Excellent,
    Grade::Good,
    Grade::Book,
    Grade::Inaccuracy,
    Grade::Mistake,
    Grade::Miss,
    Grade::Blunder,
];

fn option(kind: &str, piece: &str, stage: &str) -> Option<Opt> {
    let stage = stage.parse().ok().filter(|s| *s <= 2)?;
    Some(Opt {
        kind: OptKind::from_name(kind)?,
        piece: Piece::from_name(piece)?,
        stage,
    })
}

fn tally(possible: &str, made: &str) -> Option<Tally> {
    Some(Tally {
        possible: possible.parse().ok()?,
        made: made.parse().ok()?,
    })
}

fn weight(chosen: &str, expected: &str) -> Option<Weight> {
    Some(Weight {
        chosen: chosen.parse().ok()?,
        expected: expected.parse().ok().filter(|e: &f64| e.is_finite())?,
    })
}

fn number(text: &str) -> Option<f64> {
    text.parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
}

impl Profile2 {
    /// The profile as its file (`parse` reads it back unchanged). Counts and shares only.
    pub fn write(&self) -> String {
        let mut out = String::from(
            "# Chess Coach human profile, second engine: how the opponents in one player's last 100\n\
             # games played (docs/levels.md). Counts and shares only: no names, no game ids, no\n\
             # positions.\n",
        );
        let weighted = self.levels.iter().all(|l| l.weights.is_some());
        let habits = weighted && pick1::has_habits(self);
        let clocked = self
            .levels
            .iter()
            .flat_map(|l| &l.habits.think)
            .all(|t| t.clock.is_some());
        let format = if habits && clocked {
            FORMAT
        } else if habits {
            NO_CLOCKS
        } else if weighted {
            NO_HABITS
        } else {
            NO_WEIGHTS
        };
        let _ = writeln!(out, "profile2\t{format}");
        let _ = writeln!(out, "built\t{}", self.built);
        let _ = writeln!(out, "games\t{}", self.games);
        let _ = writeln!(out, "rules\t{}", self.rules_version);
        let _ = writeln!(out, "facts\t{}", self.facts_version);
        let _ = writeln!(out, "depth\t{}", self.depth);
        let _ = writeln!(out, "nodes\t{}", self.nodes);
        match self.clock {
            Some((base, increment)) => {
                let _ = writeln!(out, "clock\t{base}\t{increment}");
            }
            None => out.push_str("clock\t-\t-\n"),
        }
        if let Some(band) = self.band.as_ref().filter(|_| habits) {
            let _ = writeln!(out, "band\t{band}");
        }
        for (o, t) in &self.all.options {
            let _ = writeln!(
                out,
                "all-option\t{}\t{}\t{}\t{}\t{}",
                o.kind.name(),
                o.piece.name(),
                o.stage,
                t.possible,
                t.made
            );
        }
        for ((kind, piece), t) in &self.all.pairs {
            let _ = writeln!(
                out,
                "all-pair\t{}\t{}\t{}\t{}",
                kind.name(),
                piece.name(),
                t.possible,
                t.made
            );
        }
        for (kind, t) in &self.all.kinds {
            let _ = writeln!(out, "all-kind\t{}\t{}\t{}", kind.name(), t.possible, t.made);
        }
        for (tier, level) in Tier::ALL.into_iter().zip(&self.levels) {
            let name = tier.name();
            let h = &level.habits;
            let _ = writeln!(out, "tier\t{name}\t{}\t{}\t{}", h.games, h.moves, h.good);
            let c = &level.calib;
            let _ = writeln!(
                out,
                "calib\t{name}\t{}\t{}\t{}\t{}",
                c.kappa, c.depth, c.step, c.scale
            );
            let [a, b, d, e] = c.danger;
            let _ = writeln!(out, "danger\t{name}\t{a}\t{b}\t{d}\t{e}");
            for (o, t) in &level.options {
                let _ = writeln!(
                    out,
                    "option\t{name}\t{}\t{}\t{}\t{}\t{}",
                    o.kind.name(),
                    o.piece.name(),
                    o.stage,
                    t.possible,
                    t.made
                );
            }
            for ((stage, piece), w) in &level.pieces {
                let _ = writeln!(
                    out,
                    "piece\t{name}\t{stage}\t{}\t{}\t{}",
                    piece.name(),
                    w.chosen,
                    w.expected
                );
            }
            for (grade, w) in &level.grades {
                let _ = writeln!(
                    out,
                    "grade\t{name}\t{}\t{}\t{}",
                    grade.name(),
                    w.chosen,
                    w.expected
                );
            }
            for (number, c) in (1..).zip(&h.book) {
                let _ = writeln!(out, "book\t{name}\t{number}\t{}\t{}", c.moves, c.hit);
            }
            for s in &h.think {
                let (share, count) = (s.share, s.count);
                let _ = match (s.clock, s.common) {
                    (Some((base, increment)), _) => {
                        writeln!(out, "think\t{name}\t{base}\t{increment}\t{share}\t{count}")
                    }
                    (None, true) => writeln!(out, "think\t{name}\tcommon\t{share}\t{count}"),
                    (None, false) => writeln!(out, "think\t{name}\tother\t{share}\t{count}"),
                };
            }
            if let Some(weights) = level.weights.as_ref().filter(|_| weighted) {
                for picker in Picker::FITTED {
                    for (tag, w) in pick1::tag_names().zip(weights.of(picker)) {
                        let _ = writeln!(out, "weight\t{name}\t{}\t{tag}\t{w}", picker.name());
                    }
                }
            }
        }
        out
    }

    /// Reads what `write` wrote. The error names the line that could not be read; a file that
    /// lacks a part is refused.
    pub fn parse(text: &str) -> Result<Profile2, String> {
        let mut p = Profile2::default();
        let mut seen: Vec<&str> = Vec::new();
        let mut format = FORMAT;
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if let ["profile2", found] = fields.as_slice()
                && let Ok(found) = found.parse::<u32>()
            {
                if found < NO_WEIGHTS {
                    return Err(format!(
                        "format {found}, made by an earlier version; this one reads formats {NO_WEIGHTS} to {FORMAT}"
                    ));
                }
                format = found;
            }
            p.read_line(&fields)
                .ok_or_else(|| format!("line {}: cannot read \"{line}\"", n + 1))?;
            seen.extend(fields.first());
        }
        for (tag, times) in [
            ("profile2", 1),
            ("built", 1),
            ("games", 1),
            ("rules", 1),
            ("facts", 1),
            ("depth", 1),
            ("nodes", 1),
            ("clock", 1),
            ("tier", 3),
            ("calib", 3),
            ("danger", 3),
            ("band", usize::from(format >= NO_CLOCKS)),
        ] {
            let found = seen.iter().filter(|t| **t == tag).count();
            if found != times {
                return Err(format!("{found} \"{tag}\" lines, {times} expected"));
            }
        }
        // formats 5 and 6 have every weight of every level and picker, format 4 those of the first two
        // pickers; format 3 has none
        let per_level =
            |count: usize| -> usize { Picker::FITTED.iter().take(count).map(|p| p.width()).sum() };
        let times = match format {
            FORMAT | NO_CLOCKS => 3 * per_level(3),
            NO_HABITS => 3 * per_level(2),
            _ => 0,
        };
        let found = seen.iter().filter(|t| **t == "weight").count();
        let missing = p.levels.iter().any(|l| {
            l.weights.as_ref().is_some_and(|w| {
                w.one
                    .iter()
                    .chain(&w.control)
                    .chain(&w.habits)
                    .any(|v| !v.is_finite())
            })
        });
        if found != times || missing {
            return Err(format!(
                "{found} \"weight\" lines, {times} expected, each tag once"
            ));
        }
        Ok(p)
    }

    /// Puts one line of the file into the profile; `None` when it cannot be read.
    fn read_line(&mut self, fields: &[&str]) -> Option<()> {
        match fields {
            ["profile2", format] => format
                .parse()
                .is_ok_and(|f: u32| (NO_WEIGHTS..=FORMAT).contains(&f))
                .then_some(())?,
            ["band", name] => {
                self.band = Some(BANDS.iter().find(|b| *b == name)?.to_string());
            }
            ["built", day] => self.built = (*day).to_owned(),
            ["games", n] => self.games = n.parse().ok()?,
            ["rules", n] => self.rules_version = n.parse().ok()?,
            ["facts", n] => self.facts_version = n.parse().ok()?,
            ["depth", n] => self.depth = n.parse().ok()?,
            ["nodes", n] => self.nodes = n.parse().ok()?,
            ["clock", "-", "-"] => self.clock = None,
            ["clock", base, increment] => {
                self.clock = Some((base.parse().ok()?, increment.parse().ok()?));
            }
            ["all-option", kind, piece, stage, possible, made] => {
                self.all
                    .options
                    .insert(option(kind, piece, stage)?, tally(possible, made)?);
            }
            ["all-pair", kind, piece, possible, made] => {
                let key = (OptKind::from_name(kind)?, Piece::from_name(piece)?);
                self.all.pairs.insert(key, tally(possible, made)?);
            }
            ["all-kind", kind, possible, made] => {
                self.all
                    .kinds
                    .insert(OptKind::from_name(kind)?, tally(possible, made)?);
            }
            ["weight", name, picker, tag, value] => {
                let level = self.levels.get_mut(Tier::from_name(name)?.index())?;
                let picker = Picker::from_name(picker)?;
                let at = pick1::tag_at(tag)?;
                // not a number until its line is read
                let weights = level.weights.get_or_insert_with(|| Weights {
                    one: vec![f64::NAN; Picker::One.width()],
                    control: vec![f64::NAN; Picker::Control.width()],
                    habits: Vec::new(),
                });
                if picker == Picker::Habits && weights.habits.is_empty() {
                    weights.habits = vec![f64::NAN; Picker::Habits.width()];
                }
                let row = match picker {
                    Picker::One => &mut weights.one,
                    Picker::Control => &mut weights.control,
                    Picker::Habits => &mut weights.habits,
                    // it plays with the weights of `Habits`: a file has none under its name
                    Picker::HabitsPlain => return None,
                };
                *row.get_mut(at)? = value.parse().ok().filter(|v: &f64| v.is_finite())?;
            }
            [tag, name, rest @ ..] => {
                let level = self.levels.get_mut(Tier::from_name(name)?.index())?;
                match (*tag, rest) {
                    ("tier", [games, moves, good]) => {
                        level.habits.games = games.parse().ok()?;
                        level.habits.moves = moves.parse().ok()?;
                        level.habits.good = good.parse().ok()?;
                    }
                    ("calib", [kappa, depth, step, scale]) => {
                        level.calib.kappa = kappa.parse().ok()?;
                        level.calib.depth = depth.parse().ok()?;
                        level.calib.step = step.parse().ok()?;
                        level.calib.scale = number(scale)?;
                    }
                    ("danger", [a, b, c, d]) => {
                        level.calib.danger = [number(a)?, number(b)?, number(c)?, number(d)?];
                    }
                    ("option", [kind, piece, stage, possible, made]) => {
                        level
                            .options
                            .insert(option(kind, piece, stage)?, tally(possible, made)?);
                    }
                    ("piece", [stage, piece, chosen, expected]) => {
                        let stage = stage.parse().ok().filter(|s: &u8| *s <= 2)?;
                        let key = (stage, Piece::from_name(piece)?);
                        level.pieces.insert(key, weight(chosen, expected)?);
                    }
                    ("grade", [grade, chosen, expected]) => {
                        let grade = GRADES.into_iter().find(|g| g.name() == *grade)?;
                        level.grades.insert(grade, weight(chosen, expected)?);
                    }
                    // the move numbers come in order, without gaps
                    ("book", [number, moves, hit]) => {
                        if number.parse() != Ok(level.habits.book.len() + 1) {
                            return None;
                        }
                        level.habits.book.push(Count {
                            moves: moves.parse().ok()?,
                            hit: hit.parse().ok()?,
                        });
                    }
                    ("think", [common, share, n]) => level.habits.think.push(Think {
                        share: share.parse().ok()?,
                        common: match *common {
                            "common" => true,
                            "other" => false,
                            _ => return None,
                        },
                        clock: None,
                        count: n.parse().ok()?,
                    }),
                    // the clock line stands above the levels
                    ("think", [base, increment, share, n]) => {
                        let clock = Some((base.parse().ok()?, increment.parse().ok()?));
                        level.habits.think.push(Think {
                            share: share.parse().ok()?,
                            common: clock == self.clock,
                            clock,
                            count: n.parse().ok()?,
                        });
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some(())
    }
}
