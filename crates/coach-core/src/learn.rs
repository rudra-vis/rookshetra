//! "Learn it" (Step 10br): a lesson on one opening with one colour. The user watches it, plays it
//! against the usual answers, and plays it from memory; it comes back on later days like a drill.
//! The opening's own moves come from the book, the other side's answers from what players really
//! play and the user's replies from the engine (both in `openings_played`). Nothing is searched here.

use crate::details::opening_family;
use crate::explain::words::role_name;
use crate::material::{find_move, position};
use crate::model::{Color, Fen, START_FEN};
use crate::move_says;
use crate::openings_played::{Spot, Who};

/// What a lesson's review key starts with, so the opening drills (`white:e2e4 …`) and the lessons
/// share one table without meeting.
const KEY: &str = "learn:";

/// Which opening, or which variation of it, a lesson is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub color: Color,
    pub family: String,
    /// `None` for the opening's own line.
    pub variation: Option<String>,
}

impl Subject {
    /// The name in the book: "Scotch Game" or "Scotch Game: Göring Gambit".
    pub fn name(&self) -> String {
        match &self.variation {
            Some(v) => format!("{}: {v}", self.family),
            None => self.family.clone(),
        }
    }

    /// What names the lesson in an address: "white:Scotch Game: Göring Gambit".
    pub fn id(&self) -> String {
        let side = match self.color {
            Color::White => "white",
            Color::Black => "black",
        };
        format!("{side}:{}", self.name())
    }

    /// Reads [`Subject::id`]; `None` for anything else.
    pub fn read(id: &str) -> Option<Subject> {
        let (side, name) = id.split_once(':')?;
        let color = match side {
            "white" => Color::White,
            "black" => Color::Black,
            _ => return None,
        };
        let family = opening_family(name);
        if family.is_empty() {
            return None;
        }
        Some(Subject {
            color,
            family: family.to_owned(),
            variation: name
                .split_once(':')
                .map(|(_, v)| v.trim().to_owned())
                .filter(|v| !v.is_empty()),
        })
    }

    /// The key its reviews are kept under.
    pub fn key(&self) -> String {
        format!("{KEY}{}", self.id())
    }

    /// Reads a review key; `None` for a drill's.
    pub fn of_key(key: &str) -> Option<Subject> {
        Subject::read(key.strip_prefix(KEY)?)
    }
}

/// One move of a lesson.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LessonMove {
    pub san: String,
    pub uci: String,
    /// The position after the move.
    pub fen: String,
    /// What it does: "takes the pawn on d4."
    pub says: String,
    /// For a move of the user, what to look for: "Take the pawn back."
    pub ask: Option<String>,
    /// For a move of the user, the hint that names the piece: "Your knight on f3 moves."
    pub hint: Option<String>,
    /// For an answer of the other side: how many of 100 players make it, and whose games say so.
    pub usual: Option<(u32, Who)>,
}

/// A lesson: the way in, then one round for each usual answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    /// The opening's own moves, and the user's best move when it is their turn at the end of them.
    pub line: Vec<LessonMove>,
    /// Each starts with an answer of the other side where `line` ends, and ends with the user's
    /// move. Empty when too few games are known there: the lesson is the line alone.
    pub rounds: Vec<Vec<LessonMove>>,
}

/// What comes after an opening's own line (Step 10br).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct After {
    /// The user's best move there, when the other side made the last move of the line.
    pub reply: Option<LessonMove>,
    /// What the other side then answers; `None` when too few games are known.
    pub answers: Option<Answers>,
}

/// What players answer in one position, the most usual first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answers {
    pub who: Who,
    pub games: u32,
    pub rows: Vec<AnswerRow>,
}

/// One of the answers, and the user's best move after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerRow {
    pub san: String,
    /// How many of 100 players make it.
    pub of_100: u32,
    pub reply: Option<String>,
}

/// Where a lesson stands while it is built.
#[derive(Clone)]
struct Walk {
    fen: Fen,
    /// The position before the last move, and that move.
    before: Option<(Fen, String)>,
    color: Color,
}

impl Walk {
    fn users_turn(&self) -> bool {
        self.fen.white_to_move() == (self.color == Color::White)
    }

    /// Plays a move given in SAN and tells it; `None` when it is not legal here.
    fn play(&mut self, san: &str, usual: Option<(u32, Who)>) -> Option<LessonMove> {
        let uci = self.fen.uci_of_san(san)?;
        let after = self.fen.after_uci(&uci)?;
        let mine = self.users_turn();
        let before = self.before.as_ref().map(|(f, m)| (f, m.as_str()));
        let ask = mine
            .then(|| move_says::ask(&self.fen, &uci, before))
            .flatten();
        let hint = mine.then(|| piece_of(&self.fen, &uci)).flatten();
        let out = LessonMove {
            san: san.to_owned(),
            says: move_says::does(&self.fen, &uci).unwrap_or_default(),
            fen: after.0.clone(),
            uci: uci.clone(),
            ask,
            hint,
            usual,
        };
        self.before = Some((std::mem::replace(&mut self.fen, after), uci));
        Some(out)
    }
}

/// "Your knight on f3 moves."
fn piece_of(fen: &Fen, uci: &str) -> Option<String> {
    let mv = find_move(&position(fen)?, uci)?;
    Some(format!(
        "Your {} on {} moves.",
        role_name(mv.role()),
        mv.from()?
    ))
}

/// Plays a line of the book for one colour; `None` when it cannot be played.
fn play_line(moves: &str, color: Color) -> Option<(Walk, Vec<LessonMove>)> {
    let mut walk = Walk {
        fen: Fen(START_FEN.to_owned()),
        before: None,
        color,
    };
    let mut line = Vec::new();
    for san in moves.split_whitespace().filter(|t| !t.ends_with('.')) {
        line.push(walk.play(san, None)?);
    }
    Some((walk, line))
}

/// Plays the best move that `spot` knows here.
fn best<'a>(walk: &mut Walk, spot: &impl Fn(&Fen) -> Option<&'a Spot>) -> Option<LessonMove> {
    let san = spot(&walk.fen)?.best.as_deref()?;
    walk.play(san, None)
}

/// What comes after a line of the book for one colour: the user's best move when it is their turn,
/// then what the other side answers with the best reply to each.
pub fn after<'a>(moves: &str, color: Color, spot: impl Fn(&Fen) -> Option<&'a Spot>) -> After {
    let Some((mut walk, _)) = play_line(moves, color) else {
        return After::default();
    };
    let reply = walk.users_turn().then(|| best(&mut walk, &spot)).flatten();
    // without a known best move the user is still to move, and there is nobody to answer
    let here = (!walk.users_turn()).then(|| spot(&walk.fen)).flatten();
    let answers = here.filter(|s| !s.answers.is_empty()).map(|s| Answers {
        who: s.who,
        games: s.games,
        rows: s
            .answers
            .iter()
            .map(|a| {
                let mut then = walk.clone();
                AnswerRow {
                    san: a.san.clone(),
                    of_100: s.of_100(a),
                    reply: then
                        .play(&a.san, None)
                        .and_then(|_| best(&mut then, &spot))
                        .map(|m| m.san),
                }
            })
            .collect(),
    });
    After { reply, answers }
}

/// The lesson on a line of the book (`1. e4 e5 2. Nf3`) for one colour. `spot` tells what is known
/// about a position. `None` when the line cannot be played.
pub fn lesson<'a>(
    moves: &str,
    color: Color,
    spot: impl Fn(&Fen) -> Option<&'a Spot>,
) -> Option<Lesson> {
    let (mut walk, mut line) = play_line(moves, color)?;
    if walk.users_turn() {
        line.extend(best(&mut walk, &spot));
    }
    let mut rounds = Vec::new();
    let here = (!walk.users_turn()).then(|| spot(&walk.fen)).flatten();
    for first in here
        .into_iter()
        .flat_map(|s| s.usual().map(move |a| (s, a)))
    {
        let mut walk = walk.clone();
        let mut round = Vec::new();
        let mut next = Some(first);
        // their answer and the reply, then what they usually play after that and the reply again
        for _ in 0..2 {
            let Some((s, answer)) = next else { break };
            let mut after = walk.clone();
            let (Some(theirs), Some(mine)) = (
                after.play(&answer.san, Some((s.of_100(answer), s.who))),
                best(&mut after, &spot),
            ) else {
                break;
            };
            round.extend([theirs, mine]);
            walk = after;
            next = spot(&walk.fen).and_then(|s| Some((s, s.answers.first()?)));
        }
        if !round.is_empty() {
            rounds.push(round);
        }
    }
    (!line.is_empty()).then_some(Lesson { line, rounds })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openings_played::Answer;
    use std::collections::HashMap;

    /// The moves so far, the best move, and the answers with their games.
    type Known<'a> = (&'a str, &'a str, &'a [(&'a str, u32)]);

    /// What is known in a small world, by position.
    fn world(spots: &[Known<'_>]) -> HashMap<String, Spot> {
        spots
            .iter()
            .map(|(moves, best, answers)| {
                let fen = moves
                    .split_whitespace()
                    .fold(Fen(START_FEN.to_owned()), |f, san| {
                        f.after_uci(&f.uci_of_san(san).unwrap()).unwrap()
                    });
                let spot = Spot {
                    best: (!best.is_empty()).then(|| (*best).to_owned()),
                    who: Who::Under1000,
                    games: 100,
                    answers: answers
                        .iter()
                        .map(|(san, games)| Answer {
                            san: (*san).into(),
                            games: *games,
                        })
                        .collect(),
                };
                (fen.epd().unwrap(), spot)
            })
            .collect()
    }

    fn sans(moves: &[LessonMove]) -> String {
        moves
            .iter()
            .map(|m| m.san.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    const SCOTCH: &str = "1. e4 e5 2. Nf3 Nc6 3. d4";

    fn scotch() -> HashMap<String, Spot> {
        world(&[
            (
                "e4 e5 Nf3 Nc6 d4",
                "exd4",
                &[("exd4", 47), ("d6", 17), ("Nf6", 9)],
            ),
            ("e4 e5 Nf3 Nc6 d4 exd4", "Nxd4", &[]),
            (
                "e4 e5 Nf3 Nc6 d4 exd4 Nxd4",
                "",
                &[("Nxd4", 40), ("Nf6", 20)],
            ),
            ("e4 e5 Nf3 Nc6 d4 exd4 Nxd4 Nxd4", "Qxd4", &[]),
            ("e4 e5 Nf3 Nc6 d4 d6", "d5", &[]),
        ])
    }

    #[test]
    fn s10br_14_a_lesson_plays_the_opening_then_the_usual_answers_and_the_best_replies() {
        let w = scotch();
        let l = lesson(SCOTCH, Color::White, |f| w.get(&f.epd()?)).unwrap();
        assert_eq!(sans(&l.line), "e4 e5 Nf3 Nc6 d4");
        let rounds: Vec<String> = l.rounds.iter().map(|r| sans(r)).collect();
        // 3... Nf6 is made by 9 of 100: too few to be worth a round
        assert_eq!(rounds, ["exd4 Nxd4 Nxd4 Qxd4", "d6 d5"]);
        let first = &l.rounds[0];
        assert_eq!(first[0].usual, Some((47, Who::Under1000)));
        assert_eq!(first[2].usual, Some((40, Who::Under1000)));
        assert_eq!(first[1].ask.as_deref(), Some("Take the pawn back."));
        assert_eq!(first[1].hint.as_deref(), Some("Your knight on f3 moves."));
        assert_eq!(first[3].ask.as_deref(), Some("Take the knight back."));
        // the user is asked for their own moves only, and only the others' answers have a share
        for m in l.line.iter().chain(l.rounds.iter().flatten()) {
            let mine = m.fen.contains(" b ");
            assert_eq!(m.ask.is_some(), mine, "{}", m.san);
            assert_eq!(m.hint.is_some(), mine, "{}", m.san);
            assert!(m.usual.is_none() || !mine, "{}", m.san);
            assert!(!m.says.is_empty());
        }
    }

    #[test]
    fn s10br_6_the_answers_come_with_their_share_and_the_best_reply() {
        let w = scotch();
        let a = after(SCOTCH, Color::White, |f| w.get(&f.epd()?));
        assert_eq!(a.reply, None, "3. d4 is the user's own move");
        let answers = a.answers.unwrap();
        assert_eq!((answers.who, answers.games), (Who::Under1000, 100));
        let rows: Vec<(&str, u32, Option<&str>)> = answers
            .rows
            .iter()
            .map(|r| (r.san.as_str(), r.of_100, r.reply.as_deref()))
            .collect();
        // all of them, also the one too rare for a round; no reply is known to 3... Nf6
        assert_eq!(
            rows,
            [
                ("exd4", 47, Some("Nxd4")),
                ("d6", 17, Some("d5")),
                ("Nf6", 9, None)
            ]
        );
        // as Black it is the user's turn after 3. d4: the best move first, then White's answers
        let a = after(SCOTCH, Color::Black, |f| w.get(&f.epd()?));
        let reply = a.reply.unwrap();
        assert_eq!(
            (reply.san.as_str(), reply.says.as_str()),
            (
                "exd4",
                "takes the pawn on d4 and takes space in the centre."
            )
        );
        assert_eq!(a.answers, None, "nobody was counted after 3... exd4");
        // nothing known, and a line that cannot be played
        assert_eq!(
            after("1. a3", Color::Black, |f| w.get(&f.epd()?)),
            After::default()
        );
        assert_eq!(
            after("1. a9", Color::White, |f| w.get(&f.epd()?)),
            After::default()
        );
    }

    #[test]
    fn s10br_14_when_the_other_side_chose_the_opening_the_users_best_move_comes_first() {
        let w = world(&[
            ("e4 d5", "exd5", &[]),
            ("e4 d5 exd5", "", &[("Qxd5", 80)]),
            ("e4 d5 exd5 Qxd5", "Nc3", &[]),
        ]);
        let l = lesson("1. e4 d5", Color::White, |f| w.get(&f.epd()?)).unwrap();
        assert_eq!(sans(&l.line), "e4 d5 exd5");
        assert_eq!(
            l.rounds.iter().map(|r| sans(r)).collect::<Vec<_>>(),
            ["Qxd5 Nc3"]
        );
        // the same opening as Black: 1... d5 is the user's own move
        let l = lesson("1. e4 d5", Color::Black, |f| w.get(&f.epd()?)).unwrap();
        assert_eq!(sans(&l.line), "e4 d5");
        assert_eq!(
            l.rounds,
            Vec::<Vec<LessonMove>>::new(),
            "nobody was counted there"
        );
    }

    #[test]
    fn s10br_14_a_round_never_ends_on_a_move_of_the_other_side() {
        let w = world(&[
            ("e4 e5 Nf3 Nc6 d4", "", &[("exd4", 60), ("d6", 40)]),
            // no reply is known to 3... exd4: the round is left out, not cut in half
            ("e4 e5 Nf3 Nc6 d4 d6", "d5", &[]),
            ("e4 e5 Nf3 Nc6 d4 d6 d5", "", &[("Nb8", 50)]),
        ]);
        let l = lesson(SCOTCH, Color::White, |f| w.get(&f.epd()?)).unwrap();
        assert_eq!(
            l.rounds.iter().map(|r| sans(r)).collect::<Vec<_>>(),
            ["d6 d5"]
        );
        // a line with a move that cannot be played is no lesson
        assert_eq!(lesson("1. e4 e4", Color::White, |f| w.get(&f.epd()?)), None);
        assert_eq!(lesson("", Color::White, |f| w.get(&f.epd()?)), None);
    }

    #[test]
    fn s10br_14_a_lesson_is_named_by_its_side_and_its_opening() {
        let main = Subject {
            color: Color::White,
            family: "Scotch Game".into(),
            variation: None,
        };
        let line = Subject {
            color: Color::Black,
            family: "Scotch Game".into(),
            variation: Some("Scotch Gambit, Dubois Réti Defense".into()),
        };
        assert_eq!(main.key(), "learn:white:Scotch Game");
        assert_eq!(
            line.id(),
            "black:Scotch Game: Scotch Gambit, Dubois Réti Defense"
        );
        for s in [&main, &line] {
            assert_eq!(Subject::read(&s.id()).as_ref(), Some(s));
            assert_eq!(Subject::of_key(&s.key()).as_ref(), Some(s));
        }
        // a drill's key is not a lesson
        assert_eq!(Subject::of_key("white:e2e4 e7e5"), None);
        for bad in ["", "white", "white:", "green:Scotch Game"] {
            assert_eq!(Subject::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn s10br_14_every_opening_and_variation_of_the_book_has_a_lesson_for_both_sides() {
        let spot = crate::openings_played::spot;
        let mine = |m: &LessonMove| m.ask.is_some();
        let (mut mated, mut with_rounds) = (0, 0);
        for line in crate::book_eval::lines() {
            for color in [Color::White, Color::Black] {
                let l = lesson(line.moves, color, spot).unwrap_or_else(|| panic!("{}", line.moves));
                with_rounds += u32::from(!l.rounds.is_empty());
                // it ends on a move of the user, also when the other side chose the line and nobody
                // plays it: what to do against it is what there is to learn
                if !l.line.last().is_some_and(mine) {
                    let end = l.line.last().map(|m| m.fen.clone()).unwrap();
                    assert!(Fen(end).legal_ucis().is_empty(), "{}: no answer", line.name);
                    mated += 1;
                }
                for r in &l.rounds {
                    assert!(r.len() == 2 || r.len() == 4, "{}", line.name);
                    assert!(!mine(&r[0]) && mine(&r[r.len() - 1]), "{}", line.name);
                    assert!(r[0].usual.is_some(), "{}", line.name);
                }
                for m in l.line.iter().chain(l.rounds.iter().flatten()) {
                    assert!(!m.says.is_empty(), "{} in {}", m.san, line.name);
                }
            }
        }
        // two lines of the book end in checkmate, and the side that is mated has nothing to play
        assert_eq!(mated, 2);
        assert!(with_rounds > 1600, "{with_rounds}");
    }

    #[test]
    fn s10br_14_the_openings_that_are_really_played_have_rounds() {
        let mut seen = 0;
        for opening in crate::opening_pages::every_opening() {
            // one game in 500 is 455 games: what comes next was counted for both sides
            if opening.one_in.is_none_or(|n| n > 500) {
                continue;
            }
            seen += 1;
            for color in [Color::White, Color::Black] {
                let l = lesson(opening.moves, color, crate::openings_played::spot).unwrap();
                assert!(!l.rounds.is_empty(), "{} as {color:?}", opening.family);
            }
        }
        assert!(seen > 40, "{seen}");
    }
}
