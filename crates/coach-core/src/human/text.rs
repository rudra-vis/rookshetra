//! The two texts a human profile is kept in: the profile file (counts and shares, tab
//! separated) and one saved search (a score and a line for every move).

use super::{Count, Kind, Profile, Think, Tier};
use crate::model::{Eval, MapLine};
use std::fmt::Write as _;

/// The format of the profile file.
const FORMAT: u32 = 1;

fn eval_token(eval: Eval) -> String {
    match eval {
        Eval::Cp(cp) => format!("cp{cp}"),
        Eval::Mate(n) => format!("m{n}"),
    }
}

fn parse_eval(token: &str) -> Option<Eval> {
    if let Some(cp) = token.strip_prefix("cp") {
        return cp.parse().ok().map(Eval::Cp);
    }
    token.strip_prefix('m')?.parse().ok().map(Eval::Mate)
}

/// One search as text: `cp31 e2e4 e7e5;m-2 f2f3 d8h4` (scores from White's view).
pub fn lines_text(lines: &[MapLine]) -> String {
    let parts: Vec<String> = lines
        .iter()
        .map(|l| format!("{} {}", eval_token(l.eval), l.pv.join(" ")))
        .collect();
    parts.join(";")
}

/// Reads what `lines_text` wrote; `None` when any part cannot be read.
pub fn parse_lines(text: &str) -> Option<Vec<MapLine>> {
    text.split(';')
        .map(|part| {
            let mut words = part.split_whitespace();
            let eval = parse_eval(words.next()?)?;
            let pv: Vec<String> = words.map(str::to_owned).collect();
            Some(MapLine {
                uci: pv.first()?.clone(),
                eval,
                pv,
            })
        })
        .collect()
}

/// One line of a file of saved searches. The closing dot says the line was written whole.
pub fn file_line(key: &str, lines: &[MapLine]) -> String {
    format!("{key}\t{}\t.\n", lines_text(lines))
}

/// The searches of a file, by key. A line cut off by a crash is left out.
pub fn saved_file(text: &str) -> Vec<(String, Vec<MapLine>)> {
    text.lines()
        .filter_map(|line| {
            let (key, rest) = line.strip_suffix("\t.")?.split_once('\t')?;
            Some((key.to_owned(), parse_lines(rest)?))
        })
        .collect()
}

fn common_word(common: bool) -> &'static str {
    if common { "common" } else { "other" }
}

impl Profile {
    /// The profile as its file (`parse` reads it back unchanged). Counts and shares only.
    pub fn write(&self) -> String {
        let mut out = String::from(
            "# Chess Coach human profile: how the opponents in one player's last 50 games played\n\
             # (docs/levels.md). Counts and shares only: no names, no game ids, no positions.\n",
        );
        let _ = writeln!(out, "profile\t{FORMAT}");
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
        for (tier, t) in Tier::ALL.into_iter().zip(&self.tiers) {
            let name = tier.name();
            let _ = writeln!(out, "tier\t{name}\t{}\t{}\t{}", t.games, t.moves, t.good);
            for (group, c) in t.groups.iter().enumerate() {
                let _ = writeln!(out, "group\t{name}\t{group}\t{}\t{}", c.moves, c.hit);
            }
            for (kind, n) in Kind::ALL.into_iter().zip(t.kinds) {
                let _ = writeln!(out, "kind\t{name}\t{}\t{n}", kind.name());
            }
            for (number, c) in (1..).zip(&t.book) {
                let _ = writeln!(out, "book\t{name}\t{number}\t{}\t{}", c.moves, c.hit);
            }
            for s in &t.think {
                let common = common_word(s.common);
                let _ = writeln!(out, "think\t{name}\t{common}\t{}\t{}", s.share, s.count);
            }
        }
        out
    }

    /// Reads what `write` wrote. The error names the line that could not be read; a file that
    /// lacks a part is refused.
    pub fn parse(text: &str) -> Result<Profile, String> {
        let mut p = Profile::default();
        let mut seen: Vec<&str> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            p.read_line(&fields)
                .ok_or_else(|| format!("line {}: cannot read \"{line}\"", n + 1))?;
            seen.extend(fields.first());
        }
        for (tag, times) in [
            ("profile", 1),
            ("built", 1),
            ("games", 1),
            ("rules", 1),
            ("facts", 1),
            ("depth", 1),
            ("nodes", 1),
            ("clock", 1),
            ("tier", 3),
            ("group", 3 * super::GROUPS),
            ("kind", 3 * Kind::ALL.len()),
        ] {
            let found = seen.iter().filter(|t| **t == tag).count();
            if found != times {
                return Err(format!("{found} \"{tag}\" lines, {times} expected"));
            }
        }
        Ok(p)
    }

    /// Puts one line of the file into the profile; `None` when it cannot be read.
    fn read_line(&mut self, fields: &[&str]) -> Option<()> {
        let count = |moves: &str, hit: &str| {
            Some(Count {
                moves: moves.parse().ok()?,
                hit: hit.parse().ok()?,
            })
        };
        match fields {
            ["profile", format] => (format.parse() == Ok(FORMAT)).then_some(())?,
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
            [tag, name, rest @ ..] => {
                let tier = self.tiers.get_mut(Tier::from_name(name)?.index())?;
                match (*tag, rest) {
                    ("tier", [games, moves, good]) => {
                        tier.games = games.parse().ok()?;
                        tier.moves = moves.parse().ok()?;
                        tier.good = good.parse().ok()?;
                    }
                    ("group", [group, moves, hit]) => {
                        *tier.groups.get_mut(group.parse::<usize>().ok()?)? = count(moves, hit)?;
                    }
                    ("kind", [kind, n]) => {
                        *tier.kinds.get_mut(Kind::from_name(kind)?.index())? = n.parse().ok()?;
                    }
                    // the move numbers come in order, without gaps
                    ("book", [number, moves, hit]) => {
                        if number.parse() != Ok(tier.book.len() + 1) {
                            return None;
                        }
                        tier.book.push(count(moves, hit)?);
                    }
                    ("think", [common, share, n]) => tier.think.push(Think {
                        clock: None,
                        share: share.parse().ok()?,
                        common: match *common {
                            "common" => true,
                            "other" => false,
                            _ => return None,
                        },
                        count: n.parse().ok()?,
                    }),
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some(())
    }
}
