//! What players really play in the openings (Step 10br): how common each opening is and what the
//! other side answers, counted once from Lichess's public games (CC0) by `coach openings-played`,
//! with the engine's best move for each of those positions. The app only reads the shipped file
//! `data/openings-played.tsv`; it never counts or searches here.

use crate::model::Fen;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

/// The shipped counts, as [`format`] writes them.
const PLAYED: &str = include_str!("../data/openings-played.tsv");
/// The header line of the file.
const HEADER: &str = "what\tkey\tbest\twho\tgames\tanswers";
/// The counted games are by players under this rating.
pub const UNDER: u16 = 1000;
/// Fewer games than this and an opening is not "1 in N" but very rare.
const COUNTED: u32 = 10;

/// Whose games an answer was counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// The two ratings average below 1000.
    Under1000,
    /// Players of every level: for a position that too few players under 1000 reached.
    Everyone,
}

impl Who {
    pub fn as_str(self) -> &'static str {
        match self {
            Who::Under1000 => "under1000",
            Who::Everyone => "everyone",
        }
    }

    fn read(text: &str) -> Option<Who> {
        [Who::Under1000, Who::Everyone]
            .into_iter()
            .find(|w| w.as_str() == text)
    }
}

/// One move players answer with, and in how many games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub san: String,
    pub games: u32,
}

/// What is known about one position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// The engine's best move here, in SAN; `None` when the game is over.
    pub best: Option<String>,
    pub who: Who,
    /// Games that went on from here; 0 when only the best move is known.
    pub games: u32,
    /// The usual moves here, the most played first.
    pub answers: Vec<Answer>,
}

/// The most answers a lesson plays.
const ROUNDS: usize = 3;
/// A second or third answer is worth learning when at least this many of 100 players make it.
const WORTH_LEARNING: u32 = 10;

impl Spot {
    /// The answers a lesson plays: the most usual one, and the next two when they are common enough.
    pub fn usual(&self) -> impl Iterator<Item = &Answer> {
        self.answers
            .iter()
            .take(ROUNDS)
            .enumerate()
            .filter(|(i, a)| *i == 0 || self.of_100(a) >= WORTH_LEARNING)
            .map(|(_, a)| a)
    }

    /// How many of 100 players make this move here.
    pub fn of_100(&self, answer: &Answer) -> u32 {
        let games = u64::from(self.games.max(1));
        u32::try_from((u64::from(answer.games) * 100 + games / 2) / games).unwrap_or(100)
    }
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Played {
    /// Games by players under 1000 that were counted.
    pub total: u32,
    /// Opening -> games.
    pub openings: HashMap<String, u32>,
    /// Position (EPD) -> what is known there.
    pub spots: HashMap<String, Spot>,
}

/// The file's text: the openings by name, then the positions, so two runs give the same file.
pub fn format(played: &Played) -> String {
    let mut out = format!("{HEADER}\nall\t\t\tunder1000\t{}\t\n", played.total);
    let mut openings: Vec<(&String, &u32)> = played.openings.iter().collect();
    openings.sort();
    for (name, games) in openings {
        let _ = writeln!(out, "opening\t{name}\t\tunder1000\t{games}\t");
    }
    let mut spots: Vec<(&String, &Spot)> = played.spots.iter().collect();
    spots.sort_by_key(|(epd, _)| *epd);
    for (epd, s) in spots {
        let answers: Vec<String> = s
            .answers
            .iter()
            .map(|a| format!("{} {}", a.san, a.games))
            .collect();
        let _ = writeln!(
            out,
            "position\t{epd}\t{}\t{}\t{}\t{}",
            s.best.as_deref().unwrap_or_default(),
            s.who.as_str(),
            s.games,
            answers.join(", ")
        );
    }
    out
}

/// Reads what [`format`] wrote; a line that does not read is left out.
pub fn parse(text: &str) -> Played {
    let mut out = Played::default();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        let [what, key, best, who, games, answers] = cols[..] else {
            continue;
        };
        let (Some(who), Ok(games)) = (Who::read(who), games.parse::<u32>()) else {
            continue;
        };
        match what {
            "all" => out.total = games,
            "opening" => {
                out.openings.insert(key.to_owned(), games);
            }
            "position" => {
                let answers = answers
                    .split(", ")
                    .filter_map(|a| {
                        let (san, n) = a.split_once(' ')?;
                        Some(Answer {
                            san: san.to_owned(),
                            games: n.parse().ok()?,
                        })
                    })
                    .collect();
                out.spots.insert(
                    key.to_owned(),
                    Spot {
                        best: (!best.is_empty()).then(|| best.to_owned()),
                        who,
                        games,
                        answers,
                    },
                );
            }
            _ => {}
        }
    }
    out
}

fn shipped() -> &'static Played {
    static MAP: OnceLock<Played> = OnceLock::new();
    MAP.get_or_init(|| parse(PLAYED))
}

/// Games by players under 1000 behind the "1 in N" of the openings.
pub fn total() -> u32 {
    shipped().total
}

/// How many of those games were this opening.
pub fn games(family: &str) -> u32 {
    shipped().openings.get(family).copied().unwrap_or_default()
}

/// "1 in N games" of players under 1000 is this opening; `None` for one too rare to say.
pub fn one_in(family: &str) -> Option<u32> {
    let games = games(family);
    (games >= COUNTED).then(|| (total() + games / 2) / games)
}

/// What is known about a position; `None` for most of them.
pub fn spot(fen: &Fen) -> Option<&'static Spot> {
    shipped().spots.get(&fen.epd()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot_of(games: u32, answers: &[(&str, u32)]) -> Spot {
        Spot {
            best: Some("Nxd4".into()),
            who: Who::Under1000,
            games,
            answers: answers
                .iter()
                .map(|(san, games)| Answer {
                    san: (*san).into(),
                    games: *games,
                })
                .collect(),
        }
    }

    #[test]
    fn s10br_12_the_file_reads_back_as_it_was_written() {
        let mut played = Played {
            total: 100,
            ..Played::default()
        };
        played.openings.insert("Scotch Game".into(), 7);
        played.openings.insert("Amar Opening".into(), 0);
        played
            .spots
            .insert("a b - -".into(), spot_of(10, &[("exd4", 6), ("d6", 3)]));
        played.spots.insert(
            "c w - -".into(),
            Spot {
                best: None,
                who: Who::Everyone,
                games: 0,
                answers: Vec::new(),
            },
        );
        let text = format(&played);
        assert_eq!(
            text,
            "what\tkey\tbest\twho\tgames\tanswers\n\
             all\t\t\tunder1000\t100\t\n\
             opening\tAmar Opening\t\tunder1000\t0\t\n\
             opening\tScotch Game\t\tunder1000\t7\t\n\
             position\ta b - -\tNxd4\tunder1000\t10\texd4 6, d6 3\n\
             position\tc w - -\t\teveryone\t0\t\n"
        );
        assert_eq!(parse(&text), played);
        // lines that do not read are left out, not guessed at
        assert_eq!(
            parse("head\nposition\tx\tNf3\tnobody\t3\t\nopening\ty\nall\t\t\tunder1000\tmany\t\n"),
            Played::default()
        );
    }

    #[test]
    fn s10br_12_of_100_is_rounded_and_a_lesson_takes_the_answers_that_are_common_enough() {
        let s = spot_of(1000, &[("exd4", 474), ("d6", 170), ("Nf6", 95), ("f6", 94)]);
        let hundred: Vec<u32> = s.answers.iter().map(|a| s.of_100(a)).collect();
        assert_eq!(hundred, [47, 17, 10, 9]);
        let usual: Vec<&str> = s.usual().map(|a| a.san.as_str()).collect();
        assert_eq!(usual, ["exd4", "d6", "Nf6"]);
        // the most usual one always, however many others there are; a rare second one is not learned
        let wide = spot_of(1000, &[("e5", 90), ("d5", 89), ("c5", 88)]);
        assert_eq!(wide.usual().count(), 1);
        assert_eq!(spot_of(0, &[]).usual().count(), 0);
    }

    #[test]
    fn s10br_12_the_shipped_counts_name_every_opening_of_the_book() {
        let book: std::collections::HashSet<&str> =
            crate::book_eval::lines().map(|l| l.family()).collect();
        let counted: std::collections::HashSet<&str> =
            shipped().openings.keys().map(String::as_str).collect();
        assert_eq!(counted, book);
        assert_eq!((total(), book.len()), (227_737, 149));
        // a game has one opening, and a few leave the book before they have any
        let named: u32 = shipped().openings.values().sum();
        assert!(named <= total() && named > total() / 100 * 99, "{named}");
        // the ones the approved picture shows, now from four times as many games
        for (family, n) in [
            ("King's Pawn Game", 9),
            ("Scandinavian Defense", 17),
            ("Italian Game", 19),
            ("Caro-Kann Defense", 31),
            ("Scotch Game", 52),
        ] {
            assert_eq!(one_in(family), Some(n), "{family}");
        }
        // fewer than ten games say nothing about how common it is
        assert_eq!(games("Queen's Indian Defense, with e3"), 0);
        assert_eq!(one_in("Queen's Indian Defense, with e3"), None);
        assert_eq!(one_in("No Such Opening"), None);
    }

    #[test]
    fn s10br_12_every_shipped_move_can_be_played() {
        assert!(shipped().spots.len() > 10_000, "{}", shipped().spots.len());
        for (epd, s) in &shipped().spots {
            let fen = Fen(format!("{epd} 0 1"));
            assert_eq!(fen.epd().as_ref(), Some(epd));
            for san in s.answers.iter().map(|a| &a.san).chain(&s.best) {
                let uci = fen
                    .uci_of_san(san)
                    .unwrap_or_else(|| panic!("{san} at {epd}"));
                assert_eq!(fen.san_of(&uci).as_ref(), Some(san), "{epd}");
            }
            // the most played first, none of them rare, and never more than were counted
            assert!(
                s.answers.windows(2).all(|w| w[0].games >= w[1].games),
                "{epd}"
            );
            assert!(
                s.answers.iter().map(|a| a.games).sum::<u32>() <= s.games,
                "{epd}"
            );
            assert!(s.answers.len() <= 5, "{epd}");
            assert!(s.answers.iter().all(|a| s.of_100(a) >= 3), "{epd}");
            assert!(
                s.games == 0 || s.games >= 30,
                "{epd}: {} games say nothing",
                s.games
            );
        }
    }

    #[test]
    fn s10br_12_about_as_many_games_go_on_from_a_position_as_were_played_into_it() {
        // a count over only some of the games that reach a position would break this (B-352)
        let mut compared = 0;
        for (epd, s) in &shipped().spots {
            let fen = Fen(format!("{epd} 0 1"));
            for a in s.answers.iter().filter(|a| a.games >= 100) {
                let after = fen.after_uci(&fen.uci_of_san(&a.san).unwrap()).unwrap();
                let next = spot(&after).filter(|n| n.who == s.who && !n.answers.is_empty());
                if let Some(next) = next {
                    compared += 1;
                    assert!(
                        next.games * 10 >= a.games * 8,
                        "{} games play {} at {epd}, and only {} go on",
                        a.games,
                        a.san,
                        next.games
                    );
                }
            }
        }
        assert!(compared > 100, "{compared}");
    }

    #[test]
    fn s10br_12_what_players_answer_to_the_scotch() {
        let fen = "e4 e5 Nf3 Nc6 d4"
            .split(' ')
            .fold(Fen(crate::model::START_FEN.into()), |f, san| {
                f.after_uci(&f.uci_of_san(san).unwrap()).unwrap()
            });
        let s = spot(&fen).unwrap();
        let got: Vec<(&str, u32)> = s
            .answers
            .iter()
            .map(|a| (a.san.as_str(), s.of_100(a)))
            .collect();
        assert_eq!(
            got,
            [("exd4", 45), ("d6", 16), ("Nf6", 11), ("f6", 7), ("d5", 6)]
        );
        assert_eq!((s.who, s.games), (Who::Under1000, 4189));
        let replies: Vec<Option<&str>> = s
            .answers
            .iter()
            .map(|a| {
                let after = fen.after_uci(&fen.uci_of_san(&a.san)?)?;
                spot(&after)?.best.as_deref()
            })
            .collect();
        assert_eq!(
            replies,
            [
                Some("Nxd4"),
                Some("d5"),
                Some("d5"),
                Some("Bc4"),
                Some("Nxe5")
            ]
        );
    }
}
