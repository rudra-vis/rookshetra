//! Book practice (Step 10ae): the lines of the opening book by name, the engine's book replies and
//! where the player left the book. Pure; the book is `openings.tsv` (names and moves, no
//! popularity numbers). See `docs/play.md`.

use crate::levels::SplitMix64;
use crate::model::{Color, Fen, START_FEN, StoredGame};
use crate::openings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

/// One named line of the book, its moves in UCI from the normal start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookLine {
    pub eco: String,
    pub name: String,
    pub moves: Vec<String>,
}

impl BookLine {
    /// The line's id: its moves in UCI joined by spaces. Names repeat (308 names are shared by
    /// 996 lines), the moves never do.
    pub fn id(&self) -> String {
        self.moves.join(" ")
    }
}

/// Replies counted at positions: position key to move (UCI) to the times it was played.
pub type Seen = HashMap<String, BTreeMap<String, u32>>;

/// Positions beyond this many half-moves are not counted (every book line is shorter).
const SEEN_PLIES: usize = openings::MAX_BOOK_PLIES;

/// Every line of the book that can be played out, in the file's order.
pub fn lines() -> &'static [BookLine] {
    static LINES: OnceLock<Vec<BookLine>> = OnceLock::new();
    LINES.get_or_init(|| {
        openings::dataset_lines()
            .filter_map(|(eco, name, sans)| {
                let mut at = Fen(START_FEN.to_owned());
                let mut moves = Vec::new();
                for san in sans.split_whitespace().filter(|t| !t.ends_with('.')) {
                    let uci = at.uci_of_san(san)?;
                    at = at.after_uci(&uci)?;
                    moves.push(uci);
                }
                Some(BookLine {
                    eco: eco.to_owned(),
                    name: name.to_owned(),
                    moves,
                })
            })
            .collect()
    })
}

/// How many lines pass through each position (by position key).
fn passing() -> &'static HashMap<String, u32> {
    static PASSING: OnceLock<HashMap<String, u32>> = OnceLock::new();
    PASSING.get_or_init(|| {
        let mut counts = HashMap::new();
        for line in lines() {
            let mut at = Fen(START_FEN.to_owned());
            for m in &line.moves {
                let Some(next) = at.after_uci(m) else { break };
                at = next;
                *counts.entry(at.position_key()).or_insert(0) += 1;
            }
        }
        counts
    })
}

/// The first line with exactly this name.
pub fn line_named(name: &str) -> Option<&'static BookLine> {
    lines().iter().find(|l| l.name == name)
}

/// The line with this id (its UCI moves joined by spaces).
pub fn line_by_id(id: &str) -> Option<&'static BookLine> {
    let moves: Vec<&str> = id.split_whitespace().collect();
    lines()
        .iter()
        .find(|l| l.moves.iter().map(String::as_str).eq(moves.iter().copied()))
}

/// The line a saved game practised: by its moves when they were kept (Step 10ak), else the first
/// line with its name (games saved before the moves were kept).
pub fn line_saved(moves: Option<&str>, name: Option<&str>) -> Option<&'static BookLine> {
    match moves {
        Some(id) => line_by_id(id),
        None => line_named(name?),
    }
}

/// Lines whose name holds every word of `text` (any letter case), at most `limit`: names that
/// begin with the text first, then the shortest. An empty text finds nothing.
pub fn search(text: &str, limit: usize) -> Vec<&'static BookLine> {
    let plain = |s: &str| s.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<String> = text.split_whitespace().map(plain).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<&BookLine> = lines()
        .iter()
        .filter(|l| {
            let name = plain(&l.name);
            words.iter().all(|w| name.contains(w.as_str()))
        })
        .collect();
    // names that begin with what was typed first, then the shortest lines
    let typed = words.join(" ");
    found.sort_by_cached_key(|l| {
        (
            !plain(&l.name).starts_with(&typed),
            l.moves.len(),
            l.name.clone(),
        )
    });
    found.truncate(limit);
    found
}

/// The book moves of `fen`: the legal moves that reach a position the book names, and the chosen
/// line's next move while the game (`history`) still follows it. The line's move comes first, then
/// the moves most book lines pass through, so a short list names the main ones.
pub fn book_moves(fen: &Fen, history: &[String], line: &[String]) -> Vec<String> {
    let on_line = line_next(history, line);
    let mut moves: Vec<String> = fen
        .legal_ucis()
        .into_iter()
        .filter(|m| on_line == Some(m) || openings::leads_to_book(fen, m))
        .collect();
    moves.sort_by_cached_key(|m| {
        (
            on_line != Some(m),
            std::cmp::Reverse(through(fen, m)),
            m.clone(),
        )
    });
    moves
}

/// How many book lines pass through the position `m` leads to.
fn through(fen: &Fen, m: &str) -> u32 {
    fen.after_uci(m)
        .and_then(|f| passing().get(&f.position_key()).copied())
        .unwrap_or(0)
}

/// The line's next move while every move so far is the line's.
fn line_next<'a>(history: &[String], line: &'a [String]) -> Option<&'a String> {
    line.strip_prefix(history).and_then(<[String]>::first)
}

/// The line's next move while every move of `history` is the line's (Step 10ak: the book dot).
pub fn line_move<'a>(history: &[String], line: &'a [String]) -> Option<&'a String> {
    line_next(history, line)
}

/// The line's moves in SAN, played from the normal start.
pub fn line_sans(line: &BookLine) -> Vec<String> {
    let mut at = Fen(START_FEN.to_owned());
    let mut sans = Vec::new();
    for m in &line.moves {
        let (Some(san), Some(next)) = (at.san_of(m), at.after_uci(m)) else {
            break;
        };
        sans.push(san);
        at = next;
    }
    sans
}

/// The engine's book reply at `fen`, after `history`, while practising `line`:
/// 1. while the game follows the line, the line's next move;
/// 2. else a book move, weighted by how often it was played against the player from here (`seen`);
/// 3. when he never met any of them, weighted by how many book lines pass through the position
///    after it (a stand-in for main lines).
///
/// `None` when no book move is left: the level takes over.
pub fn reply(
    fen: &Fen,
    history: &[String],
    line: &[String],
    seen: &Seen,
    seed: u64,
) -> Option<String> {
    if let Some(next) = line_next(history, line)
        && fen.after_uci(next).is_some()
    {
        return Some(next.clone());
    }
    let moves = book_moves(fen, history, line);
    if moves.is_empty() {
        return None;
    }
    let met = seen.get(&fen.position_key());
    let mut weights: Vec<u64> = moves
        .iter()
        .map(|m| u64::from(met.and_then(|c| c.get(m)).copied().unwrap_or(0)))
        .collect();
    if weights.iter().all(|w| *w == 0) {
        weights = moves
            .iter()
            .map(|m| u64::from(through(fen, m)).max(1))
            .collect();
    }
    pick(&moves, &weights, seed)
}

/// One of `moves`, each with its weight.
fn pick(moves: &[String], weights: &[u64], seed: u64) -> Option<String> {
    let total: u64 = weights.iter().sum();
    if total == 0 {
        return None;
    }
    let mut rng = SplitMix64::new(seed);
    let mut at = u64::try_from(rng.below(usize::try_from(total).unwrap_or(usize::MAX))).ok()?;
    for (m, w) in moves.iter().zip(weights) {
        if at < *w {
            return Some(m.clone());
        }
        at -= w;
    }
    moves.last().cloned()
}

/// The moves played against the player in his games, counted by position (only the opponent's).
pub fn seen_replies<'a>(games: impl IntoIterator<Item = &'a StoredGame>) -> Seen {
    let mut seen = Seen::new();
    for game in games {
        let Some(me) = game.my_color else { continue };
        for ply in game.plies.iter().take(SEEN_PLIES) {
            let mover = if ply.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            if mover != me {
                *seen
                    .entry(ply.fen_before.position_key())
                    .or_default()
                    .entry(ply.uci.clone())
                    .or_insert(0) += 1;
            }
        }
    }
    seen
}

/// Where the player first stepped outside the book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// The move number, as players count it.
    pub number: u32,
    /// The half-move's index in the game.
    pub ply: usize,
    /// What the book had there, in SAN.
    pub book: Vec<String>,
}

/// The first move of `me` that is not a book move while the book still had one. `None` while he
/// has not left it, or when the book simply ended.
pub fn left_book(moves: &[String], line: &[String], me: Color) -> Option<Left> {
    let mut at = Fen(START_FEN.to_owned());
    for (i, m) in moves.iter().enumerate() {
        let history = moves.get(..i)?;
        let known = book_moves(&at, history, line);
        if known.is_empty() {
            return None;
        }
        let mover = if at.white_to_move() {
            Color::White
        } else {
            Color::Black
        };
        if mover == me && !known.contains(m) {
            let number =
                at.0.split_whitespace()
                    .nth(5)
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
            return Some(Left {
                number,
                ply: i,
                book: known.iter().filter_map(|u| at.san_of(u)).collect(),
            });
        }
        at = at.after_uci(m)?;
    }
    None
}

/// How many half-moves had been played when the practice book ended (Step 10ba): the line played
/// out, or he left it with a move the book did not have, or the book ran out of moves. `None`
/// while the game is still in the book. The card of the practice game gives way to the normal
/// cards from his next move after this.
pub fn book_ended_at(moves: &[String], line: &[String], me: Color) -> Option<usize> {
    // the line played out: that is the first end, whatever follows
    if !line.is_empty() && moves.len() >= line.len() && moves.iter().zip(line).all(|(a, b)| a == b)
    {
        return Some(line.len());
    }
    let mut at = Fen(START_FEN.to_owned());
    for (i, m) in moves.iter().enumerate() {
        let known = book_moves(&at, moves.get(..i)?, line);
        if known.is_empty() {
            return Some(i);
        }
        let mover = if at.white_to_move() {
            Color::White
        } else {
            Color::Black
        };
        if mover == me && !known.contains(m) {
            return Some(i + 1);
        }
        at = at.after_uci(m)?;
    }
    book_moves(&at, moves, line)
        .is_empty()
        .then_some(moves.len())
}

/// "move 3" and "book moves were Nf3, Nc3", at most six of them named.
pub fn left_words(left: &Left) -> String {
    let named: Vec<&str> = left.book.iter().take(6).map(String::as_str).collect();
    let more = left.book.len().saturating_sub(named.len());
    let rest = if more == 0 {
        String::new()
    } else {
        format!(" and {more} more")
    };
    format!(
        "Left the book at move {}; book moves were {}{rest}.",
        left.number,
        named.join(", ")
    )
}

/// The five families the player meets most with each colour, most played first.
pub fn own_openings(games: &[StoredGame]) -> Vec<(Color, String, u32)> {
    let mut counts: BTreeMap<(bool, String), u32> = BTreeMap::new();
    for game in games {
        let (Some(me), Some((opening, _))) = (game.my_color, openings::detect(&game.plies)) else {
            continue;
        };
        let family = crate::details::opening_family(opening.name).to_owned();
        *counts.entry((me == Color::Black, family)).or_insert(0) += 1;
    }
    let mut out = Vec::new();
    for black in [false, true] {
        let mut side: Vec<(String, u32)> = counts
            .iter()
            .filter(|((b, _), _)| *b == black)
            .map(|((_, name), n)| (name.clone(), *n))
            .collect();
        side.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let color = if black { Color::Black } else { Color::White };
        out.extend(side.into_iter().take(5).map(|(name, n)| (color, name, n)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(moves: &[&str]) -> (Fen, Vec<String>) {
        let mut fen = Fen(START_FEN.to_owned());
        for m in moves {
            fen = fen.after_uci(m).expect("a legal move");
        }
        (fen, moves.iter().map(|m| (*m).to_owned()).collect())
    }

    fn scandinavian() -> Vec<String> {
        line_named("Scandinavian Defense")
            .expect("the book has it")
            .moves
            .clone()
    }

    #[test]
    fn s10ae_1_the_book_lines_play_out_and_are_found_by_name() {
        assert!(lines().len() > 3_800, "{}", lines().len());
        assert_eq!(scandinavian(), vec!["e2e4", "d7d5"]);
        let found = search("scandinavian defense", 5);
        assert_eq!(
            found.first().map(|l| l.name.as_str()),
            Some("Scandinavian Defense")
        );
        assert_eq!(found.len(), 5);
        assert!(
            found
                .iter()
                .all(|l| l.name.starts_with("Scandinavian Defense"))
        );
        assert!(search("", 5).is_empty() && search("no such opening", 5).is_empty());
        assert!(
            search("queen's gambit", 3)
                .iter()
                .all(|l| l.name.contains("Queen"))
        );
    }

    #[test]
    fn s10ak_2_every_line_is_found_by_its_id() {
        let mut ids = std::collections::HashSet::new();
        for line in lines() {
            assert!(
                ids.insert(line.id()),
                "two lines share the id {}",
                line.id()
            );
            assert_eq!(line_by_id(&line.id()), Some(line));
        }
        assert_eq!(line_by_id("e2e4 e7e6 a2a3 a7a6 h2h3"), None);
        assert_eq!(line_by_id(""), None);
    }

    #[test]
    fn s10ak_3_the_caro_kann_lines_at_b10_and_b12_start_different_games() {
        let caro: Vec<&BookLine> = lines()
            .iter()
            .filter(|l| l.name == "Caro-Kann Defense")
            .collect();
        assert_eq!(caro.len(), 7);
        let b10 = caro.iter().find(|l| l.eco == "B10" && l.moves.len() == 3);
        let b12 = caro.iter().find(|l| l.eco == "B12" && l.moves.len() == 3);
        let (Some(b10), Some(b12)) = (b10, b12) else {
            panic!("the book has both lines");
        };
        assert_eq!(b10.moves, vec!["e2e4", "c7c6", "b1c3"]);
        assert_eq!(b12.moves, vec!["e2e4", "c7c6", "d2d4"]);
        // the engine as White follows each line: after 1.e4 c6 they part
        let (fen, history) = after(&["e2e4", "c7c6"]);
        let seen = Seen::new();
        assert_eq!(
            reply(&fen, &history, &b10.moves, &seen, 1).as_deref(),
            Some("b1c3")
        );
        assert_eq!(
            reply(&fen, &history, &b12.moves, &seen, 1).as_deref(),
            Some("d2d4")
        );
        // the name alone finds only the first, so the id is what tells them apart
        assert_eq!(
            line_named("Caro-Kann Defense").map(BookLine::id).as_deref(),
            Some("e2e4 c7c6")
        );
        assert_eq!(
            line_saved(Some(&b12.id()), Some("Caro-Kann Defense")),
            Some(*b12)
        );
        assert_eq!(
            line_saved(None, Some("Caro-Kann Defense"))
                .map(BookLine::id)
                .as_deref(),
            Some("e2e4 c7c6")
        );
        assert_eq!(line_saved(None, None), None);
    }

    #[test]
    fn s10ae_2_the_engine_follows_the_line_while_he_does() {
        let line = scandinavian();
        let (start, none) = after(&[]);
        assert_eq!(
            reply(&start, &none, &line, &Seen::new(), 1).as_deref(),
            Some("e2e4")
        );
        // as White against it too: after 1. e4 the line's d5
        let (fen, history) = after(&["e2e4"]);
        assert_eq!(
            reply(&fen, &history, &line, &Seen::new(), 9).as_deref(),
            Some("d7d5")
        );
    }

    #[test]
    fn s10ae_3_off_the_line_it_plays_the_replies_he_meets_by_how_often() {
        // after 1. d4, off the Scandinavian line; he met Nf6 three times and d5 once
        let (fen, history) = after(&["d2d4"]);
        let mut seen = Seen::new();
        let counts = seen.entry(fen.position_key()).or_default();
        counts.insert("g8f6".to_owned(), 3);
        counts.insert("d7d5".to_owned(), 1);
        let mut picked = BTreeMap::new();
        for seed in 0..400u64 {
            let m = reply(&fen, &history, &scandinavian(), &seen, seed).expect("a book move");
            *picked.entry(m).or_insert(0u32) += 1;
        }
        assert_eq!(
            picked.keys().collect::<Vec<_>>(),
            vec!["d7d5", "g8f6"],
            "only what he met"
        );
        let (d5, nf6) = (picked["d7d5"], picked["g8f6"]);
        assert!(nf6 > 2 * d5 && d5 > 40, "about three to one: {nf6} to {d5}");
        // a move he met that is not in the book is never played
        let mut odd = Seen::new();
        odd.entry(fen.position_key())
            .or_default()
            .insert("h7h5".to_owned(), 50);
        let m = reply(&fen, &history, &scandinavian(), &odd, 3).expect("falls back to the lines");
        assert!(openings::leads_to_book(&fen, &m), "{m}");
    }

    #[test]
    fn s10ae_4_met_nothing_it_prefers_the_main_lines() {
        let (fen, history) = after(&["d2d4"]);
        let mut picked = BTreeMap::new();
        for seed in 0..600u64 {
            let m = reply(&fen, &history, &[], &Seen::new(), seed).expect("a book move");
            *picked.entry(m).or_insert(0u32) += 1;
        }
        let top = picked
            .iter()
            .max_by_key(|(_, n)| **n)
            .map(|(m, _)| m.as_str());
        assert!(matches!(top, Some("g8f6" | "d7d5")), "{picked:?}");
        assert!(through(&fen, "g8f6") > through(&fen, "b8a6"));
        // and they are listed first
        let listed = book_moves(&fen, &history, &[]);
        assert!(
            matches!(listed.first().map(String::as_str), Some("g8f6" | "d7d5")),
            "{listed:?}"
        );
    }

    #[test]
    fn s10ae_5_where_he_left_the_book_and_a_book_that_ends_by_itself() {
        let line = scandinavian();
        let moves = |m: &[&str]| after(m).1;
        // 1. e4 d5 2. exd5 are book; 2... h5 as Black leaves it at move 2
        let left = left_book(
            &moves(&["e2e4", "d7d5", "e4d5", "h7h5"]),
            &line,
            Color::Black,
        )
        .expect("left");
        assert_eq!((left.number, left.ply), (2, 3));
        assert!(left.book.contains(&"Qxd5".to_owned()) && left.book.contains(&"Nf6".to_owned()));
        assert!(left_words(&left).starts_with("Left the book at move 2; book moves were "));
        // White's moves are the engine's: they never count as his leaving
        assert_eq!(left_book(&moves(&["h2h4"]), &line, Color::Black), None);
        // but his answer to it can: 1. h4 d5 is no book position
        assert_eq!(
            left_book(&moves(&["h2h4", "d7d5"]), &line, Color::Black).map(|l| l.number),
            Some(1)
        );
        assert_eq!(
            left_book(&moves(&["e2e4", "d7d5"]), &line, Color::Black),
            None
        );
        let long = Left {
            number: 4,
            ply: 6,
            book: (0..8).map(|n| format!("a{n}")).collect(),
        };
        assert!(left_words(&long).ends_with("a5 and 2 more."));
    }

    /// Step 10ba: where the book ended, so the practice card gives way to the normal cards.
    #[test]
    fn s10ba_2_the_book_ends_when_he_leaves_it_or_the_line_is_played_out() {
        let line = scandinavian();
        let moves = |m: &[&str]| after(m).1;
        // 1. e4 is still on the line (it is e4 d5): nothing has ended
        assert_eq!(book_ended_at(&moves(&["e2e4"]), &line, Color::Black), None);
        // the whole line played: it ended after 2 half-moves, and what he plays later does not move it
        assert_eq!(
            book_ended_at(&moves(&["e2e4", "d7d5"]), &line, Color::Black),
            Some(2)
        );
        assert_eq!(
            book_ended_at(
                &moves(&["e2e4", "d7d5", "e4d5", "h7h5"]),
                &line,
                Color::Black
            ),
            Some(2)
        );
        // he left the line while it had more moves to go: it ended with his move
        let long = vec![
            "e2e4".to_owned(),
            "d7d5".to_owned(),
            "e4d5".to_owned(),
            "d8d5".to_owned(),
        ];
        assert_eq!(
            book_ended_at(
                &moves(&["e2e4", "d7d5", "e4d5", "g8f6"]),
                &long,
                Color::Black
            ),
            None,
            "Nf6 is a book move too: not left"
        );
        assert_eq!(
            book_ended_at(
                &moves(&["e2e4", "d7d5", "e4d5", "h7h5"]),
                &long,
                Color::Black
            ),
            Some(4)
        );
    }

    // every reply is legal and in the book, whatever came before
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]
        #[test]
        fn s10ae_6_every_reply_is_legal_and_in_the_book(
            picks in proptest::collection::vec(0usize..30, 0..14),
            seed in 0u64..1000,
        ) {
            let line = scandinavian();
            let mut fen = Fen(START_FEN.to_owned());
            let mut history: Vec<String> = Vec::new();
            for pick in picks {
                let Some(m) = reply(&fen, &history, &line, &Seen::new(), seed + pick as u64) else {
                    break;
                };
                let known = openings::leads_to_book(&fen, &m) || line_next(&history, &line) == Some(&m);
                proptest::prop_assert!(known, "{} after {:?}", m, history);
                // then a move of any kind, to wander off the line
                let next = fen.after_uci(&m);
                proptest::prop_assert!(next.is_some());
                fen = next.expect("checked");
                history.push(m);
                let legal = fen.legal_ucis();
                let book = book_moves(&fen, &history, &line);
                let other = if pick % 3 == 0 { legal.get(pick % legal.len().max(1)) } else { book.first() };
                let Some(other) = other.cloned() else { break };
                fen = fen.after_uci(&other).expect("legal");
                history.push(other);
            }
        }
    }

    /// A game from the normal start, with the colour he played.
    fn played(moves: &[&str], color: Option<Color>) -> StoredGame {
        let mut live =
            crate::play::LiveGame::from_start(Color::White, 1, crate::assist::AssistLevel::NoHelp);
        live.resign().expect("a live game");
        let mut game = live
            .to_stored(
                &crate::model::UserId("ann".into()),
                &moves.join(""),
                time::OffsetDateTime::UNIX_EPOCH,
                "2026.11.01",
            )
            .expect("finished");
        game.my_color = color;
        let mut at = Fen(START_FEN.to_owned());
        game.plies = moves
            .iter()
            .map(|uci| {
                let before = at.clone();
                at = at.after_uci(uci).expect("legal");
                crate::model::Ply {
                    san: before.san_of(uci).expect("legal"),
                    uci: (*uci).to_owned(),
                    fen_before: before,
                    clock_ms: None,
                }
            })
            .collect();
        game
    }

    #[test]
    fn s10_b4_2_only_book_moves_are_book_moves() {
        let endgame = Fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 40".into());
        assert!(!endgame.legal_ucis().is_empty());
        assert_eq!(book_moves(&endgame, &[], &[]), Vec::<String>::new());
        let (fen, history) = after(&["e2e4"]);
        let moves = book_moves(&fen, &history, &[]);
        assert!(moves.iter().all(|m| openings::leads_to_book(&fen, m)));
        // while practising, the line's move is listed first although others are more played
        let listed = book_moves(&fen, &history, &scandinavian());
        assert_eq!(listed.first().map(String::as_str), Some("d7d5"));
        assert!(through(&fen, "e7e5") > through(&fen, "d7d5"));
    }

    #[test]
    fn s10_b4_3_the_replies_met_are_the_opponents_counted_one_by_one() {
        let games = [
            played(&["e2e4", "d7d5"], Some(Color::White)),
            played(&["e2e4", "d7d5"], Some(Color::White)),
            played(&["e2e4", "e7e5"], Some(Color::White)),
            played(&["d2d4", "d7d5"], None),
        ];
        let seen = seen_replies(&games);
        let (after_e4, _) = after(&["e2e4"]);
        let replies = seen.get(&after_e4.position_key()).expect("met");
        assert_eq!(replies.get("d7d5"), Some(&2));
        assert_eq!(replies.get("e7e5"), Some(&1));
        assert_eq!(seen.len(), 1, "his own moves are never counted");
    }

    #[test]
    fn s10_b4_4_his_openings_are_counted_by_colour_and_family() {
        let black = Some(Color::Black);
        let white = Some(Color::White);
        let games = [
            played(&["e2e4", "d7d5"], black),
            played(&["e2e4", "d7d5"], black),
            played(&["e2e4", "c7c5"], black),
            played(&["e2e4", "c7c5"], white),
        ];
        assert_eq!(
            own_openings(&games),
            vec![
                (Color::White, "Sicilian Defense".to_owned(), 1),
                (Color::Black, "Scandinavian Defense".to_owned(), 2),
                (Color::Black, "Sicilian Defense".to_owned(), 1),
            ]
        );
    }
}
