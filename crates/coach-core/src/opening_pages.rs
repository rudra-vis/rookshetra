//! What the Openings screen shows about one opening (Step 10ax): the line that plays on the board,
//! how he scores, his best and worst game, the variations he played and the ones he never did, each
//! with the engine's word from the book's scores. Built from his own games and the book; no
//! engine is asked and nothing is stored.

use crate::book_eval::{self, BookLine, Word};
use crate::learn::{self, After};
use crate::model::{Color, Fen, GameId, GameResult, StoredGame};
use crate::move_says;
use crate::opening_ideas::{self, Idea};
use crate::openings::{OpeningRow, detect, families, game_epds};
use crate::openings_played;
use crate::winchance::Thresholds;
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;

/// One move of a line: what it is, the position after it, and what it does in a few words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMove {
    pub san: String,
    pub uci: String,
    /// The position after the move.
    pub fen: String,
    /// "opens the way for the bishop and takes space in the centre."
    pub says: String,
}

/// The moves of a book line, each with the position after it and what it does.
pub fn line_moves(moves: &str) -> Vec<LineMove> {
    let mut before = Fen(crate::model::START_FEN.into());
    let mut out = Vec::new();
    for step in book_eval::replay(moves).unwrap_or_default() {
        let says = move_says::does(&before, &step.uci).unwrap_or_default();
        out.push(LineMove {
            san: step.san,
            uci: step.uci,
            fen: step.fen.0.clone(),
            says,
        });
        before = step.fen;
    }
    out
}

/// How a game ended for him.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Drawn,
    Lost,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Won => "won",
            Outcome::Drawn => "drawn",
            Outcome::Lost => "lost",
        }
    }
}

/// One of his games, named as his best or his worst in an opening.
#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub game: GameId,
    pub opponent: String,
    pub played_at: OffsetDateTime,
    /// `None` for a game with no result.
    pub outcome: Option<Outcome>,
    /// His accuracy in the game, 0 to 100.
    pub accuracy: f64,
}

/// One variation of an opening: the book line it is, how he did in it, and the engine's word.
#[derive(Debug, Clone, PartialEq)]
pub struct VariationPage {
    /// The name after the colon.
    pub name: String,
    pub line: Vec<LineMove>,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// The engine's word for his side; `None` when the book's scores have no entry for the line.
    pub word: Option<Word>,
    /// The score of the end of the line for his side, in centipawns.
    pub cp: Option<i32>,
    /// The line is good for him because the other side slipped on the way (Step 10bk).
    pub their_slip: bool,
    /// His best and worst game in it, only when he played it more than once.
    pub best: Option<Mention>,
    pub worst: Option<Mention>,
}

/// The page of one opening with one colour.
#[derive(Debug, Clone, PartialEq)]
pub struct FamilyPage {
    pub family: String,
    pub color: Color,
    /// The family's own line: what plays on the board when it opens.
    pub line: Vec<LineMove>,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Win-chance points his first 10 moves gave up on average; `None` before any analysis.
    pub avg_loss: Option<f64>,
    pub word: Option<Word>,
    pub cp: Option<i32>,
    pub their_slip: bool,
    pub best: Option<Mention>,
    pub worst: Option<Mention>,
    /// The named variations he played, most played first.
    pub variations: Vec<VariationPage>,
    /// Every other named variation of the book, the shortest lines first (Step 10br: all of them).
    pub never: Vec<VariationPage>,
    /// The side that makes the last move of the opening's line; `None` for a name the book lacks.
    pub chooser: Option<Color>,
    /// "1 in N games" of players under 1000 (Step 10br); `None` for one too rare to say.
    pub one_in: Option<u32>,
    /// The user's own rating is under 1000 too, so the count is about their level.
    pub at_level: bool,
    /// The user's answer to the opening and what the other side usually plays next (Step 10br).
    pub after: After,
    /// What the opening is about, when Wikibooks has a page on it (Step 10br).
    pub idea: Option<Idea>,
}

/// One opening of the book, for the list of all of them (Step 10br).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookOpening {
    pub family: &'static str,
    /// Its own line: "1. e4 e5 2. Nf3 Nc6 3. d4".
    pub moves: &'static str,
    /// The side that makes the last move of the line: it decides whether the opening is played.
    pub chooser: Color,
    /// "1 in N games" of players under 1000; `None` for one too rare to say.
    pub one_in: Option<u32>,
}

type Own<'a> = (
    &'a (GameId, StoredGame, Vec<crate::model::PlyEval>),
    HashSet<String>,
);

fn outcome(game: &StoredGame, color: Color) -> Option<Outcome> {
    match (game.result, color) {
        (GameResult::Draw, _) => Some(Outcome::Drawn),
        (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => {
            Some(Outcome::Won)
        }
        (GameResult::WhiteWins, Color::Black) | (GameResult::BlackWins, Color::White) => {
            Some(Outcome::Lost)
        }
        (GameResult::Unfinished, _) => None,
    }
}

/// His best and worst game of these, by accuracy; both `None` unless two of them have one. Ties go
/// to the later game.
fn best_and_worst(
    games: &[&Own<'_>],
    accuracy: &HashMap<GameId, f64>,
    color: Color,
) -> (Option<Mention>, Option<Mention>) {
    let mut rated: Vec<(f64, &StoredGame, GameId)> = games
        .iter()
        .filter_map(|((id, game, _), _)| accuracy.get(id).map(|a| (*a, game, *id)))
        .collect();
    if rated.len() < 2 {
        return (None, None);
    }
    rated.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.played_at.cmp(&b.1.played_at))
    });
    let mention = |(acc, game, id): &(f64, &StoredGame, GameId)| Mention {
        game: *id,
        opponent: match color {
            Color::White => game.black.clone(),
            Color::Black => game.white.clone(),
        },
        played_at: game.played_at,
        outcome: outcome(game, color),
        accuracy: *acc,
    };
    (rated.last().map(mention), rated.first().map(mention))
}

/// The book line, among those with `lines`, that most of the games went through; the first one
/// when they tie or none was gone through.
fn most_gone_through<'a>(
    lines: &[&'a BookLine],
    sets: &[&HashSet<String>],
) -> Option<&'a BookLine> {
    let through = |line: &BookLine| {
        let end =
            book_eval::replay(line.moves).and_then(|steps| steps.last().and_then(|s| s.fen.epd()));
        end.map_or(0, |e| sets.iter().filter(|s| s.contains(&e)).count())
    };
    let mut best: Option<(&BookLine, usize)> = None;
    for line in lines {
        let n = through(line);
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((line, n));
        }
    }
    best.map(|(l, _)| l)
}

/// How many moves a book line has.
fn ply_count(line: &BookLine) -> usize {
    line.moves
        .split_whitespace()
        .filter(|t| !t.ends_with('.'))
        .count()
}

/// What the engine says about a book line for one side.
#[derive(Debug, Clone, Copy)]
struct Worth {
    word: Option<Word>,
    cp: Option<i32>,
    their_slip: bool,
}

fn worth_of(line: Option<&BookLine>, color: Color) -> Worth {
    let white = line.and_then(|l| book_eval::cp_white(l.moves));
    let word = white.map(|cp| book_eval::word(cp, color));
    Worth {
        word,
        cp: white.map(|cp| match color {
            Color::White => cp,
            Color::Black => -cp,
        }),
        their_slip: word == Some(Word::Good)
            && line.is_some_and(|l| book_eval::rose_for(l.moves, color)),
    }
}

/// The side that makes the last move of a book line.
fn chooser_of(line: &BookLine) -> Color {
    if ply_count(line) % 2 == 1 {
        Color::White
    } else {
        Color::Black
    }
}

/// The lines that stand for a family: those named exactly like it, the shortest first, else its
/// shortest line.
fn own_of<'a>(family: &str, book: &'a [BookLine]) -> Vec<&'a BookLine> {
    let in_family = || book.iter().filter(|l| l.family() == family);
    let mut own: Vec<&BookLine> = in_family().filter(|l| l.variation().is_none()).collect();
    own.sort_by_key(|l| ply_count(l));
    if own.is_empty() {
        in_family()
            .min_by_key(|l| ply_count(l))
            .into_iter()
            .collect()
    } else {
        own
    }
}

/// Every opening of the book, the most common first; openings that are equally common keep the
/// book's order.
pub fn every_opening() -> Vec<BookOpening> {
    let mut out: Vec<(BookOpening, usize)> = Vec::new();
    let mut at: HashMap<&'static str, usize> = HashMap::new();
    // a line named like the opening stands before any variation, and a shorter one before a longer
    let rank = |l: &BookLine| (l.variation().is_some(), ply_count(l));
    let mut best: Vec<(bool, usize)> = Vec::new();
    for line in book_eval::lines() {
        let family = line.family();
        let this = BookOpening {
            family,
            moves: line.moves,
            chooser: chooser_of(&line),
            one_in: openings_played::one_in(family),
        };
        match at.get(family) {
            None => {
                at.insert(family, out.len());
                best.push(rank(&line));
                out.push((this, 0));
            }
            Some(&i) if rank(&line) < best[i] => {
                best[i] = rank(&line);
                out[i].0 = this;
            }
            Some(_) => {}
        }
    }
    out.sort_by_key(|(o, _)| std::cmp::Reverse(openings_played::games(o.family)));
    out.into_iter().map(|(o, _)| o).collect()
}

/// Every line that stands for a whole opening on its page.
pub fn own_lines() -> impl Iterator<Item = BookLine> {
    let book: Vec<BookLine> = book_eval::lines().collect();
    let mut families: Vec<&str> = Vec::new();
    for line in &book {
        if !families.contains(&line.family()) {
            families.push(line.family());
        }
    }
    let own: Vec<BookLine> = families
        .into_iter()
        .flat_map(|f| own_of(f, &book))
        .copied()
        .collect();
    own.into_iter()
}

/// The family's own line for these games: of the lines that stand for it, the one most of them went
/// through.
fn family_root<'a>(
    family: &str,
    book: &'a [BookLine],
    sets: &[&HashSet<String>],
) -> Option<&'a BookLine> {
    most_gone_through(&own_of(family, book), sets)
}

/// The family's own line for each family he played with `color`: what the small board of the list
/// shows.
pub fn roots(
    games: &[(GameId, StoredGame, Vec<crate::model::PlyEval>)],
    color: Color,
) -> HashMap<String, Vec<LineMove>> {
    let book: Vec<BookLine> = book_eval::lines().collect();
    let mut sets: HashMap<String, Vec<HashSet<String>>> = HashMap::new();
    for (_, game, _) in games {
        if game.details.origin != crate::details::Origin::Own || game.my_color != Some(color) {
            continue;
        }
        if let Some((opening, _)) = detect(&game.plies) {
            sets.entry(crate::details::opening_family(opening.name).to_owned())
                .or_default()
                .push(game_epds(&game.plies));
        }
    }
    sets.into_iter()
        .filter_map(|(family, played)| {
            let refs: Vec<&HashSet<String>> = played.iter().collect();
            let root = family_root(&family, &book, &refs)?;
            Some((family, line_moves(root.moves)))
        })
        .collect()
}

/// The opening he scores worst in, to work on first: of the families with more than four games, the
/// one with the most games times points below a half. `None` when none scores below a half.
pub fn work_on<'a, I>(rows: I) -> Option<&'a str>
where
    I: IntoIterator<Item = (&'a str, u32, Option<f64>)>,
{
    rows.into_iter()
        .filter(|(_, games, _)| *games > 4)
        .filter_map(|(family, games, score)| {
            let below = (0.5 - score?) * f64::from(games);
            (below > 0.0).then_some((family, below))
        })
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(family, _)| family)
}

/// The book has this opening, and this variation of it when one is named.
pub fn in_book(family: &str, variation: Option<&str>) -> bool {
    book_eval::lines()
        .any(|l| l.family() == family && (variation.is_none() || l.variation() == variation))
}

/// The user's rating in the latest of their own games that has one.
fn latest_rating(games: &[(GameId, StoredGame, Vec<crate::model::PlyEval>)]) -> Option<u16> {
    games
        .iter()
        .filter(|(_, g, _)| g.details.origin == crate::details::Origin::Own)
        .filter_map(|(_, g, _)| Some((g.played_at, g.my_rating?)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, rating)| rating)
}

/// His games of `family` with `color`, each with the positions it went through.
fn games_of<'a>(
    games: &'a [(GameId, StoredGame, Vec<crate::model::PlyEval>)],
    family: &str,
    color: Color,
) -> Vec<Own<'a>> {
    games
        .iter()
        .filter(|(_, g, _)| {
            g.details.origin == crate::details::Origin::Own && g.my_color == Some(color)
        })
        .filter(|(_, g, _)| {
            detect(&g.plies).is_some_and(|(o, _)| crate::details::opening_family(o.name) == family)
        })
        .map(|entry| (entry, game_epds(&entry.1.plies)))
        .collect()
}

/// The games of these whose opening is `name` ("Scotch Game: Lolli Variation").
fn named<'g, 'a>(own: &'g [Own<'a>], name: &str) -> Vec<&'g Own<'a>> {
    own.iter()
        .filter(|(entry, _)| detect(&entry.1.plies).is_some_and(|(o, _)| o.name == name))
        .collect()
}

/// The line that stands for a variation: the one most of `mine`, the user's games of it, went
/// through; the shortest when there are none.
fn variation_line<'b>(name: &str, book: &'b [BookLine], mine: &[&Own<'_>]) -> Option<&'b BookLine> {
    let lines = book.iter().filter(|l| l.name == name);
    if mine.is_empty() {
        return lines.min_by_key(|l| ply_count(l));
    }
    let sets: Vec<&HashSet<String>> = mine.iter().map(|(_, s)| s).collect();
    most_gone_through(&lines.collect::<Vec<_>>(), &sets)
}

/// The moves a lesson teaches (Step 10br): the same line that the opening's page puts on the board.
/// `None` for a name the book lacks.
pub fn line_to_learn(
    games: &[(GameId, StoredGame, Vec<crate::model::PlyEval>)],
    subject: &learn::Subject,
) -> Option<&'static str> {
    let book: Vec<BookLine> = book_eval::lines().collect();
    let own = games_of(games, &subject.family, subject.color);
    let line = match subject.variation {
        None => {
            let sets: Vec<&HashSet<String>> = own.iter().map(|(_, s)| s).collect();
            family_root(&subject.family, &book, &sets)
        }
        Some(_) => {
            let name = subject.name();
            variation_line(&name, &book, &named(&own, &name))
        }
    };
    line.map(|l| l.moves)
}

/// The page of `family` for `color`. A family never played still has a page: its line, its
/// variations as never played.
pub fn page(
    games: &[(GameId, StoredGame, Vec<crate::model::PlyEval>)],
    accuracy: &HashMap<GameId, f64>,
    family: &str,
    color: Color,
    thresholds: &Thresholds,
) -> FamilyPage {
    let book: Vec<BookLine> = book_eval::lines().collect();
    let own = games_of(games, family, color);
    let sets: Vec<&HashSet<String>> = own.iter().map(|(_, s)| s).collect();

    let all = families(games, thresholds);
    let row = match color {
        Color::White => &all.white,
        Color::Black => &all.black,
    }
    .iter()
    .find(|f| f.family == family);
    let (counts, avg_loss, rows): (_, _, &[OpeningRow]) = match row {
        Some(r) => (
            (r.games, r.wins, r.draws, r.losses),
            r.avg_loss,
            &r.variations,
        ),
        None => ((0, 0, 0, 0), None, &[]),
    };

    let root = family_root(family, &book, &sets);
    let everyone: Vec<&Own<'_>> = own.iter().collect();
    let (best, worst) = best_and_worst(&everyone, accuracy, color);

    // the variations he reached, by the name of the deepest book line of each game
    let mut variations = Vec::new();
    let mut played: HashSet<&str> = HashSet::new();
    for r in rows {
        let Some((_, variation)) = r.name.split_once(':') else {
            continue;
        };
        let variation = variation.trim();
        played.insert(variation);
        let mine = named(&own, &r.name);
        let Some(line) = variation_line(&r.name, &book, &mine) else {
            continue;
        };
        let (best, worst) = best_and_worst(&mine, accuracy, color);
        let worth = worth_of(Some(line), color);
        variations.push(VariationPage {
            name: variation.to_owned(),
            line: line_moves(line.moves),
            games: r.games,
            wins: r.wins,
            draws: r.draws,
            losses: r.losses,
            word: worth.word,
            cp: worth.cp,
            their_slip: worth.their_slip,
            best,
            worst,
        });
    }

    // the book's variations he never reached: each name once, the shortest line of it
    let mut candidates: Vec<&BookLine> = book
        .iter()
        .filter(|l| l.family() == family)
        .filter(|l| l.variation().is_some_and(|v| !played.contains(v)))
        .collect();
    candidates.sort_by_key(|l| ply_count(l));
    let mut names: HashSet<&str> = HashSet::new();
    candidates.retain(|l| l.variation().is_some_and(|v| names.insert(v)));
    let never = candidates
        .iter()
        .filter_map(|l| {
            let worth = worth_of(Some(l), color);
            Some(VariationPage {
                name: l.variation()?.to_owned(),
                line: line_moves(l.moves),
                games: 0,
                wins: 0,
                draws: 0,
                losses: 0,
                word: worth.word,
                cp: worth.cp,
                their_slip: worth.their_slip,
                best: None,
                worst: None,
            })
        })
        .collect();

    let worth = worth_of(root, color);
    FamilyPage {
        family: family.to_owned(),
        color,
        line: root.map(|l| line_moves(l.moves)).unwrap_or_default(),
        games: counts.0,
        wins: counts.1,
        draws: counts.2,
        losses: counts.3,
        avg_loss,
        word: worth.word,
        cp: worth.cp,
        their_slip: worth.their_slip,
        best,
        worst,
        variations,
        never,
        chooser: root.map(chooser_of),
        one_in: openings_played::one_in(family),
        at_level: latest_rating(games).is_some_and(|r| r < openings_played::UNDER),
        after: root
            .map(|l| learn::after(l.moves, color, openings_played::spot))
            .unwrap_or_default(),
        idea: opening_ideas::idea(family),
    }
}

/// One hit of the search over the whole book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub family: String,
    /// The variation that matched; `None` when the family's name did.
    pub variation: Option<String>,
}

/// The families of the book whose name has `text` in it, and the variations whose name has it
/// (at most 24 of those), case does not matter. Nothing for an empty text.
pub fn find(text: &str) -> Vec<Hit> {
    let q = text.trim().to_lowercase().replace('\u{2019}', "'");
    if q.is_empty() {
        return Vec::new();
    }
    let norm = |s: &str| s.to_lowercase().replace('\u{2019}', "'");
    let mut families: Vec<&str> = Vec::new();
    let mut inside: Vec<(&str, &str)> = Vec::new();
    for line in book_eval::lines() {
        let family = line.family();
        if norm(family).contains(&q) && !families.contains(&family) {
            families.push(family);
        }
        if let Some(v) = line.variation()
            && norm(v).contains(&q)
            && !inside.contains(&(family, v))
        {
            inside.push((family, v));
        }
    }
    let mut hits: Vec<Hit> = families
        .into_iter()
        .map(|f| Hit {
            family: f.to_owned(),
            variation: None,
        })
        .collect();
    hits.extend(inside.into_iter().take(24).map(|(f, v)| Hit {
        family: f.to_owned(),
        variation: Some(v.to_owned()),
    }));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Fen, Ply, SourceName, TimeControl, UserId};

    fn plies(moves: &[&str]) -> Vec<Ply> {
        let mut fen = Fen(crate::model::START_FEN.into());
        let mut out = Vec::new();
        for uci in moves {
            let san = fen.san_of(uci).unwrap_or_default();
            out.push(Ply {
                san,
                uci: (*uci).into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = fen.after_uci(uci).unwrap_or(fen);
        }
        out
    }

    fn game(
        id: i64,
        moves: &[&str],
        color: Color,
        result: GameResult,
        day: i64,
    ) -> (GameId, StoredGame, Vec<crate::model::PlyEval>) {
        (
            GameId(id),
            StoredGame {
                user: UserId("ann".into()),
                source: SourceName::Lichess,
                source_id: format!("g{id}"),
                pgn: "*".into(),
                played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + day * 86_400)
                    .unwrap_or(OffsetDateTime::UNIX_EPOCH),
                white: "ann".into(),
                black: "rival".into(),
                my_color: Some(color),
                result,
                time_control: TimeControl::Unknown,
                my_rating: None,
                opening_eco: None,
                details: crate::details::GameDetails::default(),
                plies: plies(moves),
            },
            Vec::new(),
        )
    }

    /// 1. e4 e5 2. d3: "King's Pawn Game: Leonardis Variation".
    const LEONARDIS: [&str; 3] = ["e2e4", "e7e5", "d2d3"];
    /// 1. e4 e5 2. c3: "King's Pawn Game: MacLeod Attack".
    const MACLEOD: [&str; 3] = ["e2e4", "e7e5", "c2c3"];

    fn accuracy(list: &[(i64, f64)]) -> HashMap<GameId, f64> {
        list.iter().map(|(id, a)| (GameId(*id), *a)).collect()
    }

    fn thresholds() -> Thresholds {
        crate::config::Config::default().thresholds()
    }

    #[test]
    fn s10ax_30_the_best_and_worst_game_of_a_variation_are_named_by_accuracy() {
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &LEONARDIS, Color::White, GameResult::BlackWins, 2),
            game(3, &LEONARDIS, Color::White, GameResult::Draw, 3),
        ];
        let acc = accuracy(&[(1, 82.0), (2, 41.5), (3, 60.0)]);
        let p = page(
            &games,
            &acc,
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!((p.games, p.wins, p.draws, p.losses), (3, 1, 1, 1));
        let v = &p.variations[0];
        assert_eq!(v.name, "Leonardis Variation");
        assert_eq!(v.games, 3);
        let (best, worst) = (
            v.best.clone().unwrap_or_else(|| unreachable!()),
            v.worst.clone().unwrap_or_else(|| unreachable!()),
        );
        assert_eq!(
            (best.game, best.outcome, best.accuracy),
            (GameId(1), Some(Outcome::Won), 82.0)
        );
        assert_eq!(
            (worst.game, worst.outcome, worst.accuracy),
            (GameId(2), Some(Outcome::Lost), 41.5)
        );
        assert_eq!(best.opponent, "rival");
        // the family has the same three games: the same best and worst
        assert_eq!(p.best.map(|m| m.game), Some(GameId(1)));
        assert_eq!(p.worst.map(|m| m.game), Some(GameId(2)));
    }

    #[test]
    fn s10ax_30_a_variation_played_once_names_no_best_and_no_worst() {
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &MACLEOD, Color::White, GameResult::BlackWins, 2),
        ];
        let acc = accuracy(&[(1, 82.0), (2, 41.5)]);
        let p = page(
            &games,
            &acc,
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!(p.variations.len(), 2);
        assert!(
            p.variations
                .iter()
                .all(|v| v.games == 1 && v.best.is_none() && v.worst.is_none())
        );
        // the family has two games, so it does name them
        assert_eq!(p.best.map(|m| m.game), Some(GameId(1)));
        assert_eq!(p.worst.map(|m| m.game), Some(GameId(2)));
    }

    #[test]
    fn s10ax_30_games_without_an_accuracy_are_not_named() {
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &LEONARDIS, Color::White, GameResult::BlackWins, 2),
        ];
        let p = page(
            &games,
            &accuracy(&[(1, 70.0)]),
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert!(p.best.is_none() && p.worst.is_none());
        assert_eq!(p.games, 2);
    }

    // Step 10bb part 2 (missed mutants)
    #[test]
    fn s10ax_30_the_best_and_worst_of_a_variation_come_from_its_own_games() {
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &LEONARDIS, Color::White, GameResult::BlackWins, 2),
            game(3, &MACLEOD, Color::White, GameResult::WhiteWins, 3),
            game(4, &MACLEOD, Color::White, GameResult::BlackWins, 4),
        ];
        let acc = accuracy(&[(1, 80.0), (2, 40.0), (3, 95.0), (4, 5.0)]);
        let p = page(
            &games,
            &acc,
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        let of = |name: &str| p.variations.iter().find(|v| v.name == name).unwrap();
        let (l, m) = (of("Leonardis Variation"), of("MacLeod Attack"));
        assert_eq!(l.best.as_ref().map(|b| b.game), Some(GameId(1)));
        assert_eq!(l.worst.as_ref().map(|b| b.game), Some(GameId(2)));
        assert_eq!(m.best.as_ref().map(|b| b.game), Some(GameId(3)));
        assert_eq!(m.worst.as_ref().map(|b| b.game), Some(GameId(4)));
        // each variation shows its own line of the book, ending in its own move
        assert_eq!(l.line.last().map(|x| x.san.as_str()), Some("d3"));
        assert_eq!(m.line.last().map(|x| x.san.as_str()), Some("c3"));
    }

    #[test]
    fn s10ax_30_a_game_against_the_engine_never_makes_his_best_or_worst() {
        let mut engine = game(3, &LEONARDIS, Color::White, GameResult::WhiteWins, 3);
        engine.1.details.origin = crate::details::Origin::Engine;
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &LEONARDIS, Color::White, GameResult::BlackWins, 2),
            engine,
        ];
        let acc = accuracy(&[(1, 80.0), (2, 40.0), (3, 99.0)]);
        let p = page(
            &games,
            &acc,
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!(p.best.as_ref().map(|b| b.game), Some(GameId(1)));
        assert_eq!(p.worst.as_ref().map(|b| b.game), Some(GameId(2)));
        let v = &p.variations[0];
        assert_eq!(v.best.as_ref().map(|b| b.game), Some(GameId(1)));
    }

    #[test]
    fn s10ax_30_an_outcome_has_its_word() {
        let words = [Outcome::Won, Outcome::Drawn, Outcome::Lost].map(Outcome::as_str);
        assert_eq!(words, ["won", "drawn", "lost"]);
    }

    #[test]
    fn s10ax_30_the_opening_to_work_on_has_more_than_four_games_and_a_score_below_half() {
        // 4 games do not count; exactly half is not below; the most games times points below wins
        let rows = [
            ("four", 4, Some(0.0)),
            ("half", 10, Some(0.5)),
            ("small", 5, Some(0.2)),
            ("big", 20, Some(0.4)),
            ("none", 30, None),
        ];
        assert_eq!(work_on(rows), Some("big"));
        assert_eq!(work_on([("four", 4, Some(0.0))]), None);
        assert_eq!(work_on([("half", 10, Some(0.5))]), None);
        assert_eq!(work_on([("five", 5, Some(0.0))]), Some("five"));
        // 10 games at 0.3 (2 points below) beat 5 games at 0.0 (2.5)? no: 2.5 > 2.0
        assert_eq!(
            work_on([("a", 10, Some(0.3)), ("b", 5, Some(0.0))]),
            Some("b")
        );
        assert_eq!(
            work_on([("a", 20, Some(0.3)), ("b", 5, Some(0.0))]),
            Some("a")
        );
    }

    #[test]
    fn s10ax_30_of_two_lines_the_one_more_games_went_through_is_chosen_and_a_tie_keeps_the_first() {
        let book: Vec<BookLine> = book_eval::lines().collect();
        let (first, second) = (&book[0], &book[1]);
        let end = |l: &BookLine| {
            book_eval::replay(l.moves)
                .and_then(|steps| steps.last().and_then(|s| s.fen.epd()))
                .unwrap()
        };
        assert_ne!(end(first), end(second));
        let only_second: HashSet<String> = [end(second)].into();
        let lines = [first, second];
        assert_eq!(
            most_gone_through(&lines, &[&only_second]).map(|l| l.moves),
            Some(second.moves)
        );
        let both: HashSet<String> = [end(first), end(second)].into();
        assert_eq!(
            most_gone_through(&lines, &[&both]).map(|l| l.moves),
            Some(first.moves)
        );
    }

    #[test]
    fn s10ax_30_a_game_against_the_engine_is_not_one_of_his_even_in_his_colour() {
        let mut engine = game(2, &LEONARDIS, Color::White, GameResult::WhiteWins, 2);
        engine.1.details.origin = crate::details::Origin::Engine;
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            engine,
        ];
        let p = page(
            &games,
            &HashMap::new(),
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!(p.games, 1);
    }

    #[test]
    fn s10ax_30_only_his_own_games_with_his_colour_count() {
        let games = vec![
            game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1),
            game(2, &LEONARDIS, Color::Black, GameResult::WhiteWins, 2),
        ];
        let p = page(
            &games,
            &HashMap::new(),
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!(p.games, 1);
        let q = page(
            &games,
            &HashMap::new(),
            "King's Pawn Game",
            Color::Black,
            &thresholds(),
        );
        assert_eq!((q.games, q.losses), (1, 1));
    }

    #[test]
    fn s10ax_30_the_variations_never_played_come_shortest_first_each_name_once() {
        let games = vec![game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1)];
        let p = page(
            &games,
            &HashMap::new(),
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        // Step 10br: every one of them, not the first fourteen
        let book: HashSet<&str> = book_eval::lines()
            .filter(|l| l.family() == "King's Pawn Game")
            .filter_map(|l| l.variation())
            .collect();
        assert_eq!(p.never.len(), book.len() - 1);
        assert!(p.never.len() > 14);
        assert!(
            p.never
                .iter()
                .all(|v| v.name != "Leonardis Variation" && v.games == 0)
        );
        let lengths: Vec<usize> = p.never.iter().map(|v| v.line.len()).collect();
        assert!(lengths.windows(2).all(|w| w[0] <= w[1]), "{lengths:?}");
        let names: HashSet<&str> = p.never.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names.len(), p.never.len());
        // every one of them has the engine's word from the shipped scores
        assert!(p.never.iter().all(|v| v.word.is_some()));
    }

    #[test]
    fn s10bk_2_a_line_carries_its_score_for_his_side_and_whether_they_slipped() {
        let book: Vec<BookLine> = book_eval::lines().collect();
        for color in [Color::White, Color::Black] {
            let p = page(&[], &HashMap::new(), "Italian Game", color, &thresholds());
            for v in &p.never {
                let sans: Vec<&str> = v.line.iter().map(|m| m.san.as_str()).collect();
                let line = book
                    .iter()
                    .find(|l| {
                        l.variation() == Some(v.name.as_str())
                            && line_moves(l.moves)
                                .iter()
                                .map(|m| m.san.as_str())
                                .eq(sans.iter().copied())
                    })
                    .unwrap();
                let white = book_eval::cp_white(line.moves).unwrap();
                let mine = if color == Color::White { white } else { -white };
                assert_eq!(v.cp, Some(mine), "{}", v.name);
                assert_eq!(
                    v.their_slip,
                    mine >= book_eval::WORD_CP && book_eval::rose_for(line.moves, color),
                    "{}",
                    v.name
                );
            }
        }
    }

    #[test]
    fn s10ax_30_a_family_never_played_has_a_page_of_never_played_lines() {
        let p = page(
            &[],
            &HashMap::new(),
            "Scotch Game",
            Color::White,
            &thresholds(),
        );
        assert_eq!((p.games, p.variations.len()), (0, 0));
        assert!(!p.line.is_empty() && !p.never.is_empty());
        assert!(p.best.is_none() && p.avg_loss.is_none());
        let none = page(
            &[],
            &HashMap::new(),
            "No Such Opening",
            Color::White,
            &thresholds(),
        );
        assert!(none.line.is_empty() && none.never.is_empty());
        assert_eq!((none.chooser, none.one_in, none.idea), (None, None, None));
        assert_eq!(none.after, After::default());
    }

    #[test]
    fn s10br_5_the_list_has_every_opening_once_with_the_side_that_chooses_it() {
        let all = every_opening();
        let names: HashSet<&str> = all.iter().map(|o| o.family).collect();
        let book: HashSet<&str> = book_eval::lines().map(|l| l.family()).collect();
        assert_eq!((all.len(), &names), (149, &book));
        let white = all.iter().filter(|o| o.chooser == Color::White).count();
        assert_eq!((white, all.len() - white), (67, 82));
        let find = |name: &str| *all.iter().find(|o| o.family == name).unwrap();
        let scotch = find("Scotch Game");
        assert_eq!(scotch.moves, "1. e4 e5 2. Nf3 Nc6 3. d4");
        assert_eq!(scotch.chooser, Color::White);
        // of several lines with the opening's own name, the shortest
        let modern = find("Modern Defense");
        assert_eq!((modern.moves, modern.chooser), ("1. e4 g6", Color::Black));
        // the most common first
        let games: Vec<u32> = all
            .iter()
            .map(|o| openings_played::games(o.family))
            .collect();
        assert!(games.windows(2).all(|w| w[0] >= w[1]), "{games:?}");
        // the page and the list show the same line for an opening never played
        for o in &all {
            let own = own_of(o.family, &book_eval::lines().collect::<Vec<_>>())
                .first()
                .map(|l| l.moves);
            assert_eq!(own, Some(o.moves), "{}", o.family);
        }
    }

    #[test]
    fn s10br_6_the_page_says_who_chooses_the_opening_and_what_it_is_about() {
        let of = |family: &str, color| page(&[], &HashMap::new(), family, color, &thresholds());
        let scotch = of("Scotch Game", Color::White);
        assert_eq!(scotch.chooser, Some(Color::White));
        assert_eq!(
            scotch.idea.map(|i| i.text),
            Some("White looks to open up the centre.")
        );
        assert_eq!(
            of("Scandinavian Defense", Color::White).chooser,
            Some(Color::Black)
        );
        assert_eq!(of("Tennison Gambit", Color::White).idea, None);
    }

    #[test]
    fn s10br_12_at_your_level_is_said_only_when_the_latest_rating_is_under_1000() {
        let rated = |id: i64, rating: Option<u16>, day: i64| {
            let mut g = game(id, &LEONARDIS, Color::White, GameResult::WhiteWins, day);
            g.1.my_rating = rating;
            g
        };
        let level = |games: &[(GameId, StoredGame, Vec<crate::model::PlyEval>)]| {
            page(
                games,
                &HashMap::new(),
                "Scotch Game",
                Color::White,
                &thresholds(),
            )
            .at_level
        };
        assert!(level(&[
            rated(1, Some(1200), 1),
            rated(2, Some(999), 2),
            rated(3, None, 3)
        ]));
        assert!(!level(&[rated(1, Some(900), 1), rated(2, Some(1000), 2)]));
        assert!(!level(&[]), "no rating is known");
        // a study game's rating is not the user's
        let mut study = rated(2, Some(1500), 2);
        study.1.details.origin = crate::details::Origin::Study;
        assert!(level(&[rated(1, Some(900), 1), study]));
    }

    #[test]
    fn s10br_14_the_book_knows_its_names() {
        assert!(in_book("Scotch Game", None));
        assert!(in_book("Scotch Game", Some("Lolli Variation")));
        assert!(!in_book("Scotch Game", Some("Leonardis Variation")));
        assert!(!in_book("Scotch", None));
    }

    #[test]
    fn s10br_14_a_lesson_teaches_the_line_that_the_page_shows() {
        let subject = |variation: Option<&str>| learn::Subject {
            color: Color::White,
            family: "King's Pawn Game".into(),
            variation: variation.map(str::to_owned),
        };
        let sans = |line: &[LineMove]| line.iter().map(|m| m.san.clone()).collect::<Vec<_>>();
        for games in [
            Vec::new(),
            vec![game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1)],
        ] {
            let p = page(
                &games,
                &HashMap::new(),
                "King's Pawn Game",
                Color::White,
                &thresholds(),
            );
            let line = line_to_learn(&games, &subject(None)).unwrap();
            assert_eq!(sans(&line_moves(line)), sans(&p.line));
            for v in p.variations.iter().chain(&p.never) {
                let line = line_to_learn(&games, &subject(Some(&v.name))).unwrap();
                assert_eq!(sans(&line_moves(line)), sans(&v.line), "{}", v.name);
            }
        }
        assert_eq!(
            line_to_learn(&[], &subject(Some("No Such Variation"))),
            None
        );
    }

    #[test]
    fn s10ax_30_the_root_is_the_familys_own_line_most_games_went_through() {
        // 1. e4 e5 is "King's Pawn Game" too: games that went through it choose that line
        let games = vec![game(1, &LEONARDIS, Color::White, GameResult::WhiteWins, 1)];
        let p = page(
            &games,
            &HashMap::new(),
            "King's Pawn Game",
            Color::White,
            &thresholds(),
        );
        let sans: Vec<&str> = p.line.iter().map(|m| m.san.as_str()).collect();
        assert_eq!(sans, ["e4"], "ties keep the first line of the book");
        let shown = roots(&games, Color::White);
        assert_eq!(shown.get("King's Pawn Game").map(Vec::len), Some(1));
        assert!(roots(&games, Color::Black).is_empty());
    }

    #[test]
    fn s10ax_30_a_line_carries_the_position_and_the_words_for_every_move() {
        let line = line_moves("1. e4 e5 2. Nf3");
        assert_eq!(line.len(), 3);
        assert_eq!(line[0].uci, "e2e4");
        assert_eq!(
            line[0].says,
            "opens the way for the bishop and the queen and takes space in the centre."
        );
        assert_eq!(
            line[2].fen,
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
        );
        assert!(line_moves("1. e4 e9").is_empty());
    }

    #[test]
    fn s10ax_30_work_on_is_the_opening_with_the_most_points_below_a_half() {
        let rows = [
            ("A", 16_u32, Some(0.34)),
            ("B", 9, Some(0.0)),
            ("C", 4, Some(0.0)),
            ("D", 30, Some(0.7)),
            ("E", 8, None),
        ];
        // B: 9 games, half a point below each = 4.5; A: 16 x 0.16 = 2.56; C has too few games
        assert_eq!(work_on(rows.iter().map(|r| (r.0, r.1, r.2))), Some("B"));
        assert_eq!(work_on([("D", 30_u32, Some(0.7))]), None);
        assert_eq!(work_on([]), None);
    }

    #[test]
    fn s10ax_30_the_search_finds_families_and_variations_by_name() {
        let hits = find("scotch");
        assert!(
            hits.iter()
                .any(|h| h.family == "Scotch Game" && h.variation.is_none())
        );
        let inside = find("leonardis");
        assert_eq!(
            inside,
            vec![Hit {
                family: "King's Pawn Game".into(),
                variation: Some("Leonardis Variation".into())
            }]
        );
        assert!(find("   ").is_empty());
        assert!(find("zzzzzz").is_empty());
    }
}
