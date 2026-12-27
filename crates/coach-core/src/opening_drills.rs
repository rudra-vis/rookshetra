//! Opening drills (Step 10q): where he slips in his own openings, and the better move there.
//! A slip mark is a move that is his first Inaccuracy-or-worse (the 10x grade) in 2 or more of his
//! games after the same moves; each mark gives one drill line: his usual moves up to the slip, the
//! better move at the slip, then up to four more plies of the line. The better move is the book's
//! (a book move that is not his slip: the one the stored engine move names, else the first) or,
//! when the book has no other, the stored engine move. Pure: it reads stored games and the book, and searches nothing.

use std::collections::BTreeMap;

use crate::book;
use crate::grades::Grade;
use crate::model::{Color, Fen, GameId, PlyEval, ReviewItem};
use crate::openings;
use crate::review;
use crate::tree::{MAX_PLIES, TreeGame};
use time::Date;

/// A slip must show in this many of his games to count as his habit.
pub const MIN_GAMES: usize = 2;
/// Plies after the better move: their reply, his move, their reply, his move.
pub const FOLLOW_PLIES: usize = 4;

/// One move of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub uci: String,
    pub san: String,
}

/// Where the better move came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The opening book names it.
    Book,
    /// The book has no other move here: the stored engine move.
    Engine,
}

/// One drill line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drill {
    /// The review key: his side and the whole line up to his slip, in UCI.
    pub id: String,
    pub family: String,
    pub color: Color,
    /// His usual moves from the start to the position of the question, both sides.
    pub path: Vec<Step>,
    /// The position of the question.
    pub fen: Fen,
    /// What he usually plays there.
    pub slip: Step,
    /// In how many of his games with this path he slipped there, and how many reached it.
    pub slip_games: u32,
    pub of_games: u32,
    /// The better move he must find.
    pub answer: Step,
    pub source: Source,
    /// Up to `FOLLOW_PLIES` plies after the answer: their reply first, then his move, and so on.
    pub follow: Vec<Step>,
}

/// The review key of a line: "white" or "black" and the moves up to the slip.
pub fn drill_id(color: Color, ucis: &[String]) -> String {
    let side = if color == Color::White {
        "white"
    } else {
        "black"
    };
    format!("{side}:{}", ucis.join(" "))
}

/// A grade that counts as a slip.
fn is_slip(grade: Grade) -> bool {
    matches!(
        grade,
        Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
    )
}

/// One game's first slip: the index of his first Inaccuracy-or-worse move within the first
/// `MAX_PLIES`, when the game has a saved eval for every position.
fn first_slip(game: &TreeGame, color: Color) -> Option<usize> {
    let (_, stored, evals) = game;
    if evals.len() != stored.plies.len() + 1 {
        return None;
    }
    stored
        .plies
        .iter()
        .take(MAX_PLIES)
        .enumerate()
        .find(|(i, ply)| {
            ply.fen_before.white_to_move() == (color == Color::White)
                && evals.get(*i).and_then(|e| e.grade).is_some_and(is_slip)
        })
        .map(|(i, _)| i)
}

fn step(fen: &Fen, uci: &str) -> Option<Step> {
    Some(Step {
        uci: uci.to_owned(),
        san: fen.san_of(uci)?,
    })
}

/// The stored engine move at ply `at` across `games`: the most played, then from the deepest
/// search, then by move; never `not`, and always legal. With the line of the game that stored it.
fn stored_best<'a>(
    games: &[&'a TreeGame],
    at: usize,
    fen: &Fen,
    not: &str,
) -> Option<(String, &'a PlyEval)> {
    let mut seen: BTreeMap<&str, (usize, &PlyEval)> = BTreeMap::new();
    for g in games {
        let Some(row) = g.2.get(at) else { continue };
        let Some(best) = row.best_uci.as_deref() else {
            continue;
        };
        if best == not || fen.after_uci(best).is_none() {
            continue;
        }
        let entry = seen.entry(best).or_insert((0, row));
        entry.0 += 1;
        if row.depth > entry.1.depth {
            entry.1 = row;
        }
    }
    seen.into_iter()
        .max_by_key(|(m, (n, row))| (*n, row.depth, std::cmp::Reverse(*m)))
        .map(|(m, (_, row))| (m.to_owned(), row))
}

/// What a finished run of a line did to its schedule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// The SM-2 quality the run was scheduled with: 5 clean, 3 with misses, 1 failed.
    pub quality: u8,
    /// The schedule after the run: unchanged for a practice run.
    pub item: ReviewItem,
    /// The line was not due: the run is practice and the schedule did not move.
    pub practice: bool,
}

/// A line never reviewed is due on `today`; the bridge keeps the game and ply at 0.
pub fn new_line_item(today: Date) -> ReviewItem {
    ReviewItem::new(GameId(0), 0, today)
}

/// Is the line due on `today`? A line with no review yet is.
pub fn is_due(current: Option<&ReviewItem>, today: Date) -> bool {
    current.is_none_or(|r| r.due <= today)
}

/// Applies one finished run: `misses` wrong moves before it ended (3 or more = failed). Clean is
/// quality 5, with misses 3, failed 1, as for puzzles. A run before the line is due is practice
/// only: the quality is still told, the schedule stays.
pub fn finish(current: Option<&ReviewItem>, misses: u32, today: Date) -> Run {
    let quality = if misses == 0 {
        review::QUALITY_FIRST_TRY
    } else if misses < review::MAX_MISSES {
        review::QUALITY_WITH_RETRIES
    } else {
        review::QUALITY_FAILED
    };
    let before = current.copied().unwrap_or_else(|| new_line_item(today));
    if !is_due(current, today) {
        return Run {
            quality,
            item: before,
            practice: true,
        };
    }
    Run {
        quality,
        item: review::schedule(&before, quality, today),
        practice: false,
    }
}

/// Every drill of his own games with its follow-up line, the most common slip first (ties by
/// games reached, then id).
pub fn drills(games: &[TreeGame]) -> Vec<Drill> {
    drills_with(games, true)
}

/// The drills for a list: the same, but the follow-up lines are left empty, which is the slow
/// part (each ply asks the book). One question gets one drill: when two of his slips share a
/// position, the one seen in more games stays (ties by move).
pub fn drills_with(games: &[TreeGame], with_follow: bool) -> Vec<Drill> {
    // (colour, family, the moves up to and including the slip) -> the games that slipped there
    type Key = (bool, String, Vec<String>);
    let mut marks: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    let mut mine: Vec<(usize, Color, String)> = Vec::new();
    for (n, game) in games.iter().enumerate() {
        let stored = &game.1;
        if stored.details.origin != crate::details::Origin::Own {
            continue;
        }
        let (Some(color), Some(family)) = (stored.my_color, openings::game_family(stored)) else {
            continue;
        };
        mine.push((n, color, family.clone()));
        if let Some(i) = first_slip(game, color) {
            let line: Vec<String> = stored
                .plies
                .iter()
                .take(i + 1)
                .map(|p| p.uci.clone())
                .collect();
            marks
                .entry((color == Color::White, family, line))
                .or_default()
                .push(n);
        }
    }
    let mut found = Vec::new();
    for ((white, family, line), slipped) in marks {
        if slipped.len() < MIN_GAMES {
            continue;
        }
        let color = if white { Color::White } else { Color::Black };
        let at = line.len() - 1;
        let Some(first) = slipped.first().and_then(|n| games.get(*n)) else {
            continue;
        };
        let Some(ply) = first.1.plies.get(at) else {
            continue;
        };
        let fen = ply.fen_before.clone();
        let history = line.get(..at).unwrap_or_default();
        let slip_uci = ply.uci.clone();
        let of_games = mine
            .iter()
            .filter(|(n, c, f)| {
                *c == color
                    && *f == family
                    && games.get(*n).is_some_and(|g| {
                        g.1.plies.len() > at
                            && g.1.plies.iter().take(at).map(|p| &p.uci).eq(history.iter())
                    })
            })
            .count();
        let group: Vec<&TreeGame> = slipped.iter().filter_map(|n| games.get(*n)).collect();
        // the better move: a book move that is not his slip, the one the stored engine move names
        // when it is one of them, else the book's first; with no other book move, the stored one
        let book_other: Vec<String> = book::book_moves(&fen, history, &[])
            .into_iter()
            .filter(|m| *m != slip_uci)
            .collect();
        let stored = stored_best(&group, at, &fen, &slip_uci);
        let (answer_uci, source, stored_line) = match (book_other.first(), stored) {
            (Some(first), stored) => {
                let pick = stored
                    .as_ref()
                    .filter(|(m, _)| book_other.contains(m))
                    .map_or(first.clone(), |(m, _)| m.clone());
                let row = stored.filter(|(m, _)| *m == pick).map(|(_, row)| row);
                (pick, Source::Book, row)
            }
            (None, Some((m, row))) => (m, Source::Engine, Some(row)),
            (None, None) => continue,
        };
        let (Some(slip), Some(answer)) = (step(&fen, &slip_uci), step(&fen, &answer_uci)) else {
            continue;
        };
        let mut path = Vec::new();
        let mut walk = Fen(crate::model::START_FEN.to_owned());
        for uci in history {
            let Some(next) = step(&walk, uci) else { break };
            walk = walk.after_uci(uci).unwrap_or(walk);
            path.push(next);
        }
        let follow = if with_follow {
            follow_line(&fen, history, &answer_uci, stored_line)
        } else {
            Vec::new()
        };
        found.push(Drill {
            id: drill_id(color, &line),
            family,
            color,
            path,
            fen,
            slip,
            slip_games: u32::try_from(slipped.len()).unwrap_or(u32::MAX),
            of_games: u32::try_from(of_games).unwrap_or(u32::MAX),
            answer,
            source,
            follow,
        });
    }
    found.sort_by(|a, b| {
        b.slip_games
            .cmp(&a.slip_games)
            .then(b.of_games.cmp(&a.of_games))
            .then(a.id.cmp(&b.id))
    });
    // one drill per question: the same colour and the same moves before the slip
    let mut asked: Vec<(Color, Vec<String>)> = Vec::new();
    let mut keep = Vec::new();
    for d in found {
        let moves: Vec<String> = d.path.iter().map(|p| p.uci.clone()).collect();
        if asked.iter().any(|(c, m)| *c == d.color && *m == moves) {
            continue;
        }
        asked.push((d.color, moves));
        keep.push(d);
    }
    keep
}

/// The plies after the answer: the stored line when the answer is the stored move, else the
/// book's main move each time, until the data runs out or `FOLLOW_PLIES` is reached.
fn follow_line(fen: &Fen, history: &[String], answer: &str, stored: Option<&PlyEval>) -> Vec<Step> {
    let Some(mut at) = fen.after_uci(answer) else {
        return Vec::new();
    };
    let mut played: Vec<String> = history.to_vec();
    played.push(answer.to_owned());
    let mut out = Vec::new();
    for k in 0..FOLLOW_PLIES {
        let next = match stored {
            Some(row) => row.pv.get(k + 1).cloned(),
            None => book::book_moves(&at, &played, &[]).into_iter().next(),
        };
        let Some(uci) = next else { break };
        let Some(one) = step(&at, &uci) else { break };
        let Some(after) = at.after_uci(&uci) else {
            break;
        };
        played.push(uci);
        at = after;
        out.push(one);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::{GameDetails, Origin};
    use crate::model::{
        Eval, GameId, GameResult, Ply, SourceName, StoredGame, TimeControl, UserId,
    };
    use time::OffsetDateTime;

    fn plies(moves: &[&str]) -> Vec<Ply> {
        let mut fen = Fen(crate::model::START_FEN.to_owned());
        let mut out = Vec::new();
        for uci in moves {
            out.push(Ply {
                san: fen.san_of(uci).expect("a legal move"),
                uci: (*uci).into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = fen.after_uci(uci).expect("a legal move");
        }
        out
    }

    /// A game of `moves` where `grades` names the grade of the move at a ply and `best` the stored
    /// engine move (with its line) at a ply; every other row is bare.
    fn game(
        id: i64,
        moves: &[&str],
        color: Color,
        origin: Origin,
        grades: &[(usize, Grade)],
        best: &[(usize, &[&str])],
    ) -> TreeGame {
        let list = plies(moves);
        let mut evals: Vec<PlyEval> = (0..=list.len())
            .map(|i| PlyEval::bare(u32::try_from(i).expect("small"), Eval::Cp(0)))
            .collect();
        for (i, g) in grades {
            evals[*i].grade = Some(*g);
        }
        for (i, line) in best {
            evals[*i].best_uci = line.first().map(|m| (*m).to_owned());
            evals[*i].pv = line.iter().map(|m| (*m).to_owned()).collect();
            evals[*i].depth = 14;
        }
        (
            GameId(id),
            StoredGame {
                user: UserId("ann".into()),
                source: SourceName::Lichess,
                source_id: format!("g{id}"),
                pgn: "*".into(),
                played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("a time"),
                white: "ann".into(),
                black: "bob".into(),
                my_color: Some(color),
                result: GameResult::Draw,
                time_control: TimeControl::Unknown,
                my_rating: None,
                opening_eco: None,
                details: GameDetails {
                    origin,
                    ..GameDetails::default()
                },
                plies: list,
            },
            evals,
        )
    }

    // The Scandinavian: 1.e4 d5 2.exd5 Qxd5 3.Nc3 and then Black's usual 3...Qa5 (ply 5).
    const SCAN: [&str; 5] = ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3"];

    fn scan(id: i64, tail: &[&str], grades: &[(usize, Grade)]) -> TreeGame {
        let mut moves = SCAN.to_vec();
        moves.extend_from_slice(tail);
        game(id, &moves, Color::Black, Origin::Own, grades, &[])
    }

    #[test]
    fn s10q_1_a_slip_is_his_first_weak_move_and_a_mark_needs_two_games() {
        let games = vec![
            scan(1, &["d5a5", "d2d4"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5", "d2d4"], &[(5, Grade::Blunder)]),
            // a third game plays the same move and it is fine; a fourth plays another move: both only count as reached
            scan(3, &["d5a5", "d2d4"], &[]),
            // a fourth slips later, at ply 7: its first slip is not the one at ply 5
            scan(4, &["d5d8", "d2d4", "g8f6"], &[(7, Grade::Inaccuracy)]),
        ];
        let found = drills(&games);
        assert_eq!(found.len(), 1, "one mark: {found:#?}");
        let d = &found[0];
        assert_eq!(d.family, "Scandinavian Defense");
        assert_eq!(d.slip.uci, "d5a5");
        // all four games reach the position; two of them slipped there
        assert_eq!((d.slip_games, d.of_games), (2, 4));
        assert_eq!(d.path.len(), 5);
        assert_eq!(
            d.id, "black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5",
            "the key is the line through his slip"
        );
        // one weak game is not a habit
        assert!(drills(&games[..1]).is_empty());
        // the move itself must be grade inaccuracy, mistake, miss or blunder
        let fine = vec![
            scan(1, &["d5a5"], &[(5, Grade::Good)]),
            scan(2, &["d5a5"], &[(5, Grade::Book)]),
        ];
        assert!(drills(&fine).is_empty());
    }

    #[test]
    fn s10q_5_study_engine_and_other_colour_games_never_enter() {
        let mut games = vec![scan(1, &["d5a5"], &[(5, Grade::Mistake)])];
        let mut study = scan(2, &["d5a5"], &[(5, Grade::Mistake)]);
        study.1.details.origin = Origin::Study;
        let mut engine = scan(3, &["d5a5"], &[(5, Grade::Mistake)]);
        engine.1.details.origin = Origin::Engine;
        let mut white = scan(4, &["d5a5"], &[(5, Grade::Mistake)]);
        white.1.my_color = Some(Color::White);
        let mut no_evals = scan(5, &["d5a5"], &[(5, Grade::Mistake)]);
        no_evals.2.clear();
        games.extend([study, engine, white, no_evals]);
        assert!(drills(&games).is_empty(), "{:#?}", drills(&games));
    }
    #[test]
    fn s10q_2_the_better_move_is_the_first_book_move_that_is_not_his_slip() {
        let games = vec![
            scan(1, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5"], &[(5, Grade::Mistake)]),
        ];
        let d = &drills(&games)[0];
        assert_eq!(d.source, Source::Book);
        assert_ne!(d.answer.uci, "d5a5");
        let history: Vec<String> = SCAN.iter().map(|m| (*m).to_owned()).collect();
        let want = book::book_moves(&d.fen, &history[..4], &[]);
        assert!(want.contains(&d.answer.uci), "{want:?}");
        assert!(openings::leads_to_book(&d.fen, &d.answer.uci));
    }

    /// 1.a3 a5 2.b3 b5 3.c3?: nothing in the book from here.
    const QUIET: [&str; 4] = ["a2a3", "a7a5", "b2b3", "b7b5"];

    fn quiet(id: i64, best: &[&str]) -> TreeGame {
        let mut moves = QUIET.to_vec();
        moves.extend_from_slice(&["c2c3", "c7c6"]);
        game(
            id,
            &moves,
            Color::White,
            Origin::Own,
            &[(4, Grade::Mistake)],
            &[(4, best)],
        )
    }

    #[test]
    fn s10q_3_without_another_book_move_the_stored_move_is_the_most_played_and_not_his_slip() {
        let line_a: &[&str] = &["c1b2", "c8b7", "g1f3", "g8f6", "e2e3"];
        let line_b: &[&str] = &["g1f3", "g8f6"];
        let history: Vec<String> = QUIET.iter().map(|m| (*m).to_owned()).collect();
        let fen = plies(&QUIET)
            .last()
            .map(|p| p.fen_before.after_uci(&p.uci).expect("legal"))
            .expect("a ply");
        assert!(
            book::book_moves(&fen, &history, &[]).is_empty(),
            "the position must be out of the book"
        );
        let games = vec![quiet(1, line_a), quiet(2, line_a), quiet(3, line_b)];
        let found = drills(&games);
        assert_eq!(found.len(), 1);
        let d = &found[0];
        assert_eq!((d.source, d.answer.uci.as_str()), (Source::Engine, "c1b2"));
        assert_eq!(d.slip.uci, "c2c3");
        // the follow-up is the rest of the stored line, as SAN
        let sans: Vec<&str> = d.follow.iter().map(|s| s.san.as_str()).collect();
        assert_eq!(sans, ["Bb7", "Nf3", "Nf6", "e3"]);
        // a stored move equal to his slip is never offered
        let same = vec![quiet(1, &["c2c3"]), quiet(2, &["c2c3"])];
        assert!(drills(&same).is_empty());
    }

    #[test]
    fn s10q_4_the_follow_up_is_legal_at_most_four_plies_and_shorter_when_the_data_runs_out() {
        let short: &[&str] = &["c1b2", "c8b7"];
        let games = vec![quiet(1, short), quiet(2, short)];
        assert_eq!(drills(&games)[0].follow.len(), 1);
        // an illegal reply in the stored line ends the follow-up there
        let broken: &[&str] = &["c1b2", "c8b7", "e1e8", "g8f6"];
        let games = vec![quiet(1, broken), quiet(2, broken)];
        assert_eq!(drills(&games)[0].follow.len(), 1);
        // a long stored line is cut at four plies
        let long: &[&str] = &["c1b2", "c8b7", "g1f3", "g8f6", "e2e3", "e7e6", "f1d3"];
        let games = vec![quiet(1, long), quiet(2, long)];
        assert_eq!(drills(&games)[0].follow.len(), FOLLOW_PLIES);
        // from the book: every move is legal and the line is as long as the book allows
        let book_games = vec![
            scan(1, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5"], &[(5, Grade::Mistake)]),
        ];
        let d = &drills(&book_games)[0];
        let mut at = d.fen.after_uci(&d.answer.uci).expect("legal");
        assert!(d.follow.len() <= FOLLOW_PLIES);
        for st in &d.follow {
            at = at
                .after_uci(&st.uci)
                .expect("every follow-up move is legal");
        }
    }
    #[test]
    fn s10q_7_quality_is_five_clean_three_with_misses_one_failed_and_practice_moves_nothing() {
        let today = Date::from_calendar_date(2026, time::Month::December, 10).expect("a date");
        let clean = finish(None, 0, today);
        assert_eq!((clean.quality, clean.practice), (5, false));
        assert_eq!(clean.item.due, today.next_day().expect("tomorrow"));
        assert_eq!(clean.item.reps, 1);
        let some = finish(None, 2, today);
        assert_eq!(some.quality, 3);
        let failed = finish(None, 3, today);
        assert_eq!((failed.quality, failed.item.reps), (1, 0));
        // a second clean run, a day later, grows the gap to 6 days
        let next = finish(Some(&clean.item), 0, clean.item.due);
        assert_eq!((next.item.reps, next.item.interval_days), (2, 6));
        // before it is due: practice only, the schedule stays exactly as it was
        let early = finish(Some(&clean.item), 0, today);
        assert!(early.practice);
        assert_eq!(early.item, clean.item);
        let early_fail = finish(Some(&clean.item), 3, today);
        assert!(early_fail.practice);
        assert_eq!((early_fail.quality, early_fail.item), (1, clean.item));
        assert!(is_due(None, today));
        assert!(!is_due(Some(&clean.item), today));
        assert!(is_due(Some(&clean.item), clean.item.due));
    }
    #[test]
    fn s10q_1_two_slips_at_one_position_make_one_drill_the_more_common_one() {
        let games = vec![
            scan(1, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(3, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(4, &["d5d8"], &[(5, Grade::Inaccuracy)]),
            scan(5, &["d5d8"], &[(5, Grade::Inaccuracy)]),
        ];
        let found = drills(&games);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            (found[0].slip.uci.as_str(), found[0].slip_games),
            ("d5a5", 3)
        );
        // the list form leaves the follow-up empty and finds the same drills
        let light = drills_with(&games, false);
        assert_eq!(light.len(), 1);
        assert!(light[0].follow.is_empty());
        assert_eq!(light[0].id, found[0].id);
        assert_eq!(light[0].answer, found[0].answer);
    }
    #[test]
    fn s10q_2_among_the_book_moves_the_one_the_engine_stored_wins() {
        let history: Vec<String> = SCAN.iter().map(|m| (*m).to_owned()).collect();
        let fen = plies(&SCAN)
            .last()
            .map(|p| p.fen_before.after_uci(&p.uci).expect("legal"))
            .expect("a ply");
        let others: Vec<String> = book::book_moves(&fen, &history, &[])
            .into_iter()
            .filter(|m| m != "d5a5")
            .collect();
        assert!(
            others.len() >= 2,
            "the position needs two book moves besides the slip: {others:?}"
        );
        let second = others[1].clone();
        let g = |id| {
            let mut moves = SCAN.to_vec();
            moves.push("d5a5");
            game(
                id,
                &moves,
                Color::Black,
                Origin::Own,
                &[(5, Grade::Mistake)],
                &[(5, &[second.as_str()])],
            )
        };
        let d = &drills(&[g(1), g(2)])[0];
        assert_eq!(
            (d.answer.uci.as_str(), d.source),
            (second.as_str(), Source::Book)
        );
        // a stored move that is not a book move does not replace the book's first
        let off = |id| {
            let mut moves = SCAN.to_vec();
            moves.push("d5a5");
            game(
                id,
                &moves,
                Color::Black,
                Origin::Own,
                &[(5, Grade::Mistake)],
                &[(5, &["d5e4"])],
            )
        };
        let d = &drills(&[off(1), off(2)])[0];
        assert_eq!(d.answer.uci, others[0]);
    }

    /// Mutants (Batch 6 checkpoint): the stored move is the most played, then the deepest search,
    /// and an equal depth keeps the first game's line.
    #[test]
    fn s10q_mut_stored_best_counts_the_games_then_the_depth_and_keeps_the_first_on_a_tie() {
        let fen = plies(&QUIET)
            .last()
            .map(|p| p.fen_before.after_uci(&p.uci).expect("legal"))
            .expect("a ply");
        // g1f3 in two games, c1b2 in one: the count decides, not the move's name
        let games = [
            quiet(1, &["g1f3", "g8f6"]),
            quiet(2, &["g1f3", "g8f6"]),
            quiet(3, &["c1b2"]),
        ];
        let refs: Vec<&TreeGame> = games.iter().collect();
        let (m, _) = stored_best(&refs, 4, &fen, "c2c3").expect("a stored move");
        assert_eq!(m, "g1f3");
        // one move from two searches: the deeper one is the line that comes back
        let mut shallow = quiet(1, &["g1f3", "g8f6"]);
        let mut deep = quiet(2, &["g1f3", "g8f6", "e2e3"]);
        shallow.2[4].depth = 10;
        deep.2[4].depth = 20;
        for order in [[&shallow, &deep], [&deep, &shallow]] {
            let (m, row) = stored_best(&order, 4, &fen, "c2c3").expect("a stored move");
            assert_eq!((m.as_str(), row.depth, row.pv.len()), ("g1f3", 20, 3));
        }
        // the same depth twice keeps the line of the first game
        let first = quiet(1, &["g1f3", "g8f6"]);
        let second = quiet(2, &["g1f3", "h7h6", "e2e3"]);
        let (_, row) = stored_best(&[&first, &second], 4, &fen, "c2c3").expect("a stored move");
        assert_eq!(row.pv.get(1).map(String::as_str), Some("g8f6"));
    }

    /// Mutants (Batch 6 checkpoint): "games that reached the question" counts only his games of the
    /// same colour and family that made the same moves and went on to move at the question.
    #[test]
    fn s10q_mut_games_reached_leave_out_other_colours_families_lines_and_short_games() {
        let mut games = vec![
            scan(1, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5"], &[(5, Grade::Mistake)]),
            // reached it and played on, fine: counts
            scan(3, &["d5d8"], &[]),
        ];
        // the same moves as White: another colour
        let mut moves = SCAN.to_vec();
        moves.push("d5a5");
        games.push(game(4, &moves, Color::White, Origin::Own, &[], &[]));
        // the same moves and colour, filed under another family
        let mut other_family = game(5, &moves, Color::Black, Origin::Own, &[], &[]);
        other_family.1.details.opening_family = Some("Another family".into());
        games.push(other_family);
        // the same family and colour, other moves before the question
        let mut other_line = SCAN.to_vec();
        other_line[4] = "g1f3";
        other_line.push("d5a5");
        games.push(game(6, &other_line, Color::Black, Origin::Own, &[], &[]));
        // a game that ends exactly before the question never moved there
        games.push(scan(7, &[], &[]));
        let d = drills(&games);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].slip_games, d[0].of_games), (2, 3));
    }

    /// Mutant (Batch 6 checkpoint): the follow-up comes from the stored line only when the answer
    /// is the stored move, and from the book when it is another move.
    #[test]
    fn s10q_mut_the_follow_up_is_the_stored_line_only_for_the_stored_answer() {
        let history: Vec<String> = SCAN.iter().map(|m| (*m).to_owned()).collect();
        let fen = plies(&SCAN)
            .last()
            .map(|p| p.fen_before.after_uci(&p.uci).expect("legal"))
            .expect("a ply");
        let others: Vec<String> = book::book_moves(&fen, &history, &[])
            .into_iter()
            .filter(|m| m != "d5a5")
            .collect();
        let with_best = |line: &[&str], id: i64| {
            let mut moves = SCAN.to_vec();
            moves.push("d5a5");
            game(
                id,
                &moves,
                Color::Black,
                Origin::Own,
                &[(5, Grade::Mistake)],
                &[(5, line)],
            )
        };
        // the stored move is the answer: its line, two more moves, is what follows
        let stored = others[0].as_str();
        let line = [stored, "g1f3", "g8f6"];
        let same = &drills(&[with_best(&line, 1), with_best(&line, 2)])[0];
        assert_eq!(same.answer.uci, stored);
        let sans: Vec<&str> = same.follow.iter().map(|s| s.san.as_str()).collect();
        assert_eq!(sans, ["Nf3", "Nf6"]);
        // the stored move is not a book move: the answer is the book's, and its line is not followed
        let off_line = ["d5e4", "g1f3", "g8f6"];
        let off = &drills(&[with_best(&off_line, 1), with_best(&off_line, 2)])[0];
        assert_eq!(off.answer.uci, others[0]);
        let sans: Vec<&str> = off.follow.iter().map(|s| s.san.as_str()).collect();
        assert_ne!(sans, ["Nf3", "Nf6"]);
    }

    /// Mutant (Batch 6 checkpoint): two slips of one colour at two different positions are two
    /// drills; only the same colour and the same moves share one.
    #[test]
    fn s10q_mut_two_questions_of_one_colour_stay_two_drills() {
        let qg = |id: i64| {
            game(
                id,
                &["d2d4", "d7d5", "c2c4", "e7e6", "b1c3", "g8f6"],
                Color::Black,
                Origin::Own,
                &[(5, Grade::Mistake)],
                &[],
            )
        };
        let games = vec![
            scan(1, &["d5a5"], &[(5, Grade::Mistake)]),
            scan(2, &["d5a5"], &[(5, Grade::Mistake)]),
            qg(3),
            qg(4),
        ];
        let found = drills(&games);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(found.iter().all(|d| d.color == Color::Black));
    }
}
