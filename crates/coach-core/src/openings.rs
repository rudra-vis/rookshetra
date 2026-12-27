//! Opening names and the per-opening report.
//!
//! The lichess-org/chess-openings dataset (CC0) is embedded at build time. Each line is replayed
//! once into the position it reaches, keyed by EPD (a FEN without move counters), so a game that
//! reaches the same position by another move order still matches. The deepest match wins.

use crate::labels::{judge_rows, mover};
use crate::model::{Color, GameId, GameResult, Ply, PlyEval, StoredGame};
use crate::winchance::Thresholds;
use shakmaty::{Chess, EnPassantMode, Position, san::San};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The dataset: `eco<TAB>name<TAB>moves`, one header line, moves in SAN with move numbers.
const DATASET: &str = include_str!("../data/openings.tsv");

/// Positions beyond this many plies are not looked up; every book line is shorter.
pub const MAX_BOOK_PLIES: usize = 40;
/// The report averages the user's moves in the first 10 moves (20 plies) of each game.
pub const REPORT_PLIES: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub eco: &'static str,
    pub name: &'static str,
}

/// Replays one line of SAN moves (`1. e4 e5 2. Nf3`) and returns the EPD it ends in.
fn epd_of_line(moves: &str) -> Option<String> {
    let mut pos = Chess::default();
    for token in moves.split_whitespace() {
        if token.ends_with('.') {
            continue;
        }
        let mv = token.parse::<San>().ok()?.to_move(&pos).ok()?;
        pos.play_unchecked(mv);
    }
    Some(shakmaty::fen::Epd::from_position(&pos, EnPassantMode::Legal).to_string())
}

/// Parses dataset text into an EPD index; the second value counts the lines that could not be
/// read. When two names reach the same position the first line in the file keeps it.
fn load(tsv: &'static str) -> (HashMap<String, Opening>, usize) {
    let mut index = HashMap::new();
    let mut bad = 0;
    for line in tsv.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let mut cols = line.split('\t');
        let (Some(eco), Some(name), Some(moves)) = (cols.next(), cols.next(), cols.next()) else {
            bad += 1;
            continue;
        };
        match epd_of_line(moves) {
            Some(epd) => {
                index.entry(epd).or_insert(Opening { eco, name });
            }
            None => bad += 1,
        }
    }
    (index, bad)
}

// a OnceLock builds the index the first time it is asked for and shares it afterwards
fn book() -> &'static HashMap<String, Opening> {
    static BOOK: OnceLock<HashMap<String, Opening>> = OnceLock::new();
    BOOK.get_or_init(|| load(DATASET).0)
}

/// The opening families the book knows, lowercase (the name up to the first colon, with a
/// plain apostrophe), sorted, each once. The search words are read against this list.
pub fn family_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names: Vec<String> = DATASET
            .lines()
            .skip(1)
            .filter_map(|l| l.split('\t').nth(1))
            .map(|n| {
                crate::details::opening_family(n)
                    .to_lowercase()
                    .replace('\u{2019}', "'")
            })
            .filter(|n| !n.is_empty())
            .collect();
        names.sort();
        names.dedup();
        names
    })
}

/// The dataset's lines as `(eco, name, moves in SAN with move numbers)`, in the file's order.
pub fn dataset_lines() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    DATASET.lines().skip(1).filter_map(|line| {
        let mut cols = line.split('\t');
        Some((cols.next()?, cols.next()?, cols.next()?))
    })
}

/// How many distinct positions the book knows.
pub fn book_size() -> usize {
    book().len()
}

/// The opening a game reached: the deepest of the first `MAX_BOOK_PLIES` positions that the
/// book knows, with the number of plies played to get there. `None` when no position matches.
pub fn detect(plies: &[Ply]) -> Option<(Opening, usize)> {
    let book = book();
    let mut found = None;
    let last = plies.len().min(MAX_BOOK_PLIES);
    for i in 1..=last {
        if let Some(opening) = epd_after(plies, i).and_then(|e| book.get(&e)) {
            found = Some((*opening, i));
        }
    }
    found
}

/// The EPD of the position after `i` plies (1 is after the first move): the one before ply `i`,
/// or the final position after the last ply.
fn epd_after(plies: &[Ply], i: usize) -> Option<String> {
    match plies.get(i) {
        Some(next) => next.fen_before.epd(),
        None => plies
            .last()
            .and_then(|p| p.fen_before.after_uci(&p.uci))
            .and_then(|f| f.epd()),
    }
}

/// The EPDs of the positions a game passed through in its first `MAX_BOOK_PLIES` plies: what a book
/// line must be among for the game to have gone through it.
pub fn game_epds(plies: &[Ply]) -> std::collections::HashSet<String> {
    (1..=plies.len().min(MAX_BOOK_PLIES))
        .filter_map(|i| epd_after(plies, i))
        .collect()
}

/// The EPD of the standard start position, which the book treats as "in book" (no line ends there).
fn start_epd() -> Option<String> {
    crate::model::Fen(crate::model::START_FEN.into()).epd()
}

/// True when `fen` is the start position or a position the book knows. A move map from such a
/// position can mark theory moves as Book.
pub fn in_book_position(fen: &crate::model::Fen) -> bool {
    fen.epd()
        .is_some_and(|e| book().contains_key(&e) || Some(&e) == start_epd().as_ref())
}

/// True when playing `uci` from `fen` reaches a position the book knows (a theory move).
pub fn leads_to_book(fen: &crate::model::Fen, uci: &str) -> bool {
    fen.after_uci(uci)
        .and_then(|f| f.epd())
        .is_some_and(|e| book().contains_key(&e))
}

/// How many plies of `plies` follow the book: the game's moves at indexes below this are Book.
pub fn book_plies(plies: &[Ply]) -> usize {
    detect(plies).map_or(0, |(_, n)| n)
}

/// One row of `coach openings`.
#[derive(Debug, Clone, PartialEq)]
pub struct OpeningRow {
    pub eco: String,
    pub name: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Win-chance points the user's moves gave up on average in the first 10 moves of these
    /// games (a move that gained ground counts as 0); `None` without analysed games.
    pub avg_loss: Option<f64>,
}

impl OpeningRow {
    /// Points per finished game, 0 to 1 (a win is 1, a draw 0.5); `None` before any finished game.
    pub fn score(&self) -> Option<f64> {
        let finished = self.wins + self.draws + self.losses;
        (finished > 0)
            .then(|| (f64::from(self.wins) + f64::from(self.draws) / 2.0) / f64::from(finished))
    }
}

#[derive(Default)]
struct Tally {
    row: Option<OpeningRow>,
    loss_sum: f64,
    loss_moves: u32,
}

type Tallies = HashMap<(&'static str, &'static str), Tally>;

/// Adds one game to the tallies of its deepest named opening. Games with no match, or where the
/// user's colour is unknown, are left out.
fn tally_game(
    tallies: &mut Tallies,
    game: &StoredGame,
    evals: &[PlyEval],
    thresholds: &Thresholds,
) {
    let (Some(color), Some((opening, _))) = (game.my_color, detect(&game.plies)) else {
        return;
    };
    let tally = tallies.entry((opening.eco, opening.name)).or_default();
    let row = tally.row.get_or_insert_with(|| OpeningRow {
        eco: opening.eco.to_owned(),
        name: opening.name.to_owned(),
        games: 0,
        wins: 0,
        draws: 0,
        losses: 0,
        avg_loss: None,
    });
    row.games += 1;
    match (game.result, color) {
        (GameResult::Draw, _) => row.draws += 1,
        (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => {
            row.wins += 1;
        }
        (GameResult::WhiteWins, Color::Black) | (GameResult::BlackWins, Color::White) => {
            row.losses += 1;
        }
        (GameResult::Unfinished, _) => {}
    }
    if let Some(first_ply) = game
        .plies
        .first()
        .filter(|_| evals.len() == game.plies.len() + 1)
    {
        let first = mover_of_first(first_ply);
        for j in judge_rows(evals, &game.plies, first, game.my_color, thresholds) {
            if j.ply < REPORT_PLIES && mover(first, j.ply) == color {
                tally.loss_sum += j.drop.max(0.0);
                tally.loss_moves += 1;
            }
        }
    }
}

/// The user's openings, most played first (ties by name). A game counts under the deepest
/// opening its moves reach; games with no match, or where the user's colour is unknown, are left
/// out. `games` pairs each game with its saved evals (empty when never analysed).
pub fn report(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &Thresholds,
) -> Vec<OpeningRow> {
    let mut tallies = Tallies::new();
    for (_, game, evals) in games {
        tally_game(&mut tallies, game, evals, thresholds);
    }
    let mut rows: Vec<OpeningRow> = tallies
        .into_values()
        .filter_map(|t| {
            let mut row = t.row?;
            row.avg_loss = (t.loss_moves > 0).then(|| t.loss_sum / f64::from(t.loss_moves));
            Some(row)
        })
        .collect();
    // the code breaks the last tie: one name can have two codes, and the map's order is random
    rows.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.eco.cmp(&b.eco))
    });
    rows
}

/// One opening family of the user with one colour (Step 10p): its games and, inside it, the
/// named openings (variations) he reached.
#[derive(Debug, Clone, PartialEq)]
pub struct FamilyRow {
    pub family: String,
    pub games: u32,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// Win-chance points given up per move in the first 10 moves, as in `OpeningRow`.
    pub avg_loss: Option<f64>,
    /// The named openings inside the family, most played first.
    pub variations: Vec<OpeningRow>,
}

impl FamilyRow {
    /// Points per finished game, 0 to 1; `None` before any finished game.
    pub fn score(&self) -> Option<f64> {
        let finished = self.wins + self.draws + self.losses;
        (finished > 0)
            .then(|| (f64::from(self.wins) + f64::from(self.draws) / 2.0) / f64::from(finished))
    }
}

/// The family list of each colour (Step 10p), most played first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Families {
    pub white: Vec<FamilyRow>,
    pub black: Vec<FamilyRow>,
}

/// The family a game belongs to: the one stored with it (Step 10e), else the family of the
/// deepest named opening its moves reach. The list and the tree both use it, so their counts
/// agree, and the Games search reads the same stored family.
pub fn game_family(game: &StoredGame) -> Option<String> {
    game.details
        .opening_family
        .clone()
        .filter(|f| !f.is_empty())
        .or_else(|| {
            detect(&game.plies).map(|(o, _)| crate::details::opening_family(o.name).to_owned())
        })
}

/// The user's families, one list per colour. Only his own games count (study and engine games
/// never do, Step 10w).
pub fn families(games: &[(GameId, StoredGame, Vec<PlyEval>)], thresholds: &Thresholds) -> Families {
    let mut out = Families::default();
    for color in [Color::White, Color::Black] {
        let mut tallies = Tallies::new();
        for (_, game, evals) in games {
            if game.details.origin == crate::details::Origin::Own && game.my_color == Some(color) {
                tally_game(&mut tallies, game, evals, thresholds);
            }
        }
        // family name -> (row, loss sum, loss moves)
        let mut by_family: HashMap<String, (FamilyRow, f64, u32)> = HashMap::new();
        for t in tallies.into_values() {
            let Some(mut row) = t.row else { continue };
            let family = crate::details::opening_family(&row.name).to_owned();
            row.avg_loss = (t.loss_moves > 0).then(|| t.loss_sum / f64::from(t.loss_moves));
            let entry = by_family.entry(family.clone()).or_insert_with(|| {
                (
                    FamilyRow {
                        family,
                        games: 0,
                        wins: 0,
                        draws: 0,
                        losses: 0,
                        avg_loss: None,
                        variations: Vec::new(),
                    },
                    0.0,
                    0,
                )
            });
            entry.0.games += row.games;
            entry.0.wins += row.wins;
            entry.0.draws += row.draws;
            entry.0.losses += row.losses;
            entry.1 += t.loss_sum;
            entry.2 += t.loss_moves;
            entry.0.variations.push(row);
        }
        let mut rows: Vec<FamilyRow> = by_family
            .into_values()
            .map(|(mut row, sum, moves)| {
                row.avg_loss = (moves > 0).then(|| sum / f64::from(moves));
                row.variations.sort_by(|a, b| {
                    b.games
                        .cmp(&a.games)
                        .then_with(|| a.name.cmp(&b.name))
                        .then_with(|| a.eco.cmp(&b.eco))
                });
                row
            })
            .collect();
        rows.sort_by(|a, b| b.games.cmp(&a.games).then_with(|| a.family.cmp(&b.family)));
        match color {
            Color::White => out.white = rows,
            Color::Black => out.black = rows,
        }
    }
    out
}

fn mover_of_first(ply: &Ply) -> Color {
    if ply.fen_before.white_to_move() {
        Color::White
    } else {
        Color::Black
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Eval, Fen, START_FEN, SourceName, TimeControl, UserId};
    use time::OffsetDateTime;

    /// Plies for a list of UCI moves from the start position.
    fn plies(moves: &[&str]) -> Vec<Ply> {
        let mut fen = Fen(START_FEN.into());
        let mut out = Vec::new();
        for uci in moves {
            let san = fen.san_of(uci).unwrap();
            out.push(Ply {
                san,
                uci: (*uci).into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = fen.after_uci(uci).unwrap();
        }
        out
    }

    fn game(moves: &[&str], color: Option<Color>, result: GameResult) -> StoredGame {
        StoredGame {
            user: UserId("ann".into()),
            source: SourceName::Lichess,
            source_id: moves.join(""),
            pgn: "*".into(),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: color,
            result,
            time_control: TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: crate::details::GameDetails::default(),
            plies: plies(moves),
        }
    }

    const ITALIAN: [&str; 6] = ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5"];

    #[test]
    fn s6_6_every_line_of_the_dataset_is_readable() {
        let (index, bad) = load(DATASET);
        assert_eq!(bad, 0);
        assert!(index.len() > 3000, "{}", index.len());
        assert_eq!(book_size(), index.len());
        assert!(DATASET.starts_with("eco\tname\tpgn\n"));
    }

    #[test]
    fn s6_6_unreadable_lines_are_counted_not_guessed() {
        let (index, bad) = load(
            "eco\tname\tpgn\nA00\tGood\t1. e4\nA00\tNo moves column\nA00\tIllegal\t1. e5\n\nA00\tGood again\t1. e4\n",
        );
        assert_eq!(bad, 2);
        assert_eq!(index.len(), 1);
        assert_eq!(
            index.values().next().unwrap().name,
            "Good",
            "the first line keeps a shared position"
        );
    }

    #[test]
    fn s6_6_a_game_gets_the_deepest_opening_it_reached() {
        let (opening, depth) = detect(&plies(&ITALIAN)).unwrap();
        assert_eq!(
            (opening.eco, opening.name, depth),
            ("C50", "Italian Game: Giuoco Piano", 6)
        );
        // ...3.Bc4 alone is the plain Italian Game, five plies deep
        let (plain, d) = detect(&plies(&ITALIAN[..5])).unwrap();
        assert_eq!((plain.name, d), ("Italian Game", 5));
        // moves past the end of the book line keep the last match and its depth
        let more = [&ITALIAN[..], &["c2c3", "g8f6"]].concat();
        let (kept, d) = detect(&plies(&more)).unwrap();
        assert!(kept.name.starts_with("Italian Game"), "{}", kept.name);
        assert!(d >= 6, "{d}");
    }

    #[test]
    fn s6_6_a_transposition_matches_the_same_opening() {
        let direct = detect(&plies(&["e2e4", "e7e5", "g1f3", "b8c6"])).unwrap();
        let swapped = detect(&plies(&["g1f3", "b8c6", "e2e4", "e7e5"])).unwrap();
        assert_eq!(direct.0, swapped.0);
        assert_eq!(direct.1, swapped.1);
        assert_eq!(direct.0.name, "King's Knight Opening: Normal Variation");
    }

    #[test]
    fn s6_6_no_match_and_empty_games_give_none() {
        assert!(detect(&[]).is_none());
        // a game from a position that is not the start never reaches a book position
        let fen = Fen("4k3/8/8/8/8/8/4R3/4K3 w - - 0 1".into());
        let odd = vec![Ply {
            san: "Ra2".into(),
            uci: "e2a2".into(),
            fen_before: fen,
            clock_ms: None,
        }];
        assert!(detect(&odd).is_none());
        // a match is found even when the game ends right on the book line
        assert_eq!(detect(&plies(&["e2e4"])).unwrap().1, 1);
        // every first move has a name, so any real game matches at least at ply 1
        assert_eq!(detect(&plies(&["a2a3", "a7a6"])).unwrap().1, 1);
    }

    #[test]
    fn s6_6_only_the_first_forty_plies_are_looked_up() {
        // a line that reaches an opening, then shuffles knights for 50 plies
        let mut moves = vec!["e2e4", "e7e5"];
        for _ in 0..13 {
            moves.extend(["g1f3", "g8f6", "f3g1", "f6g8"]);
        }
        let (_, depth) = detect(&plies(&moves)).unwrap();
        assert!(depth <= MAX_BOOK_PLIES);
        assert_eq!(
            depth, 40,
            "the starting-array positions after the shuffles match 1.e4 e5"
        );
    }

    fn evals_for(g: &StoredGame, cp: impl Fn(u32) -> i32) -> Vec<PlyEval> {
        (0..=g.plies.len() as u32)
            .map(|p| PlyEval::bare(p, Eval::Cp(cp(p))))
            .collect()
    }

    #[test]
    fn s6_7_the_report_counts_games_and_scores_per_opening() {
        let win = game(&ITALIAN, Some(Color::White), GameResult::WhiteWins);
        let mut draw = game(&ITALIAN, Some(Color::White), GameResult::Draw);
        draw.source_id = "d".into();
        let loss = game(&ITALIAN, Some(Color::Black), GameResult::WhiteWins);
        let open = game(&ITALIAN, Some(Color::White), GameResult::Unfinished);
        let other = game(
            &["d2d4", "d7d5", "c2c4"],
            Some(Color::White),
            GameResult::BlackWins,
        );
        let nobody = game(&ITALIAN, None, GameResult::WhiteWins);
        let all: Vec<_> = [win, draw, loss, open, other, nobody]
            .into_iter()
            .enumerate()
            .map(|(i, g)| (GameId(i as i64 + 1), g, Vec::new()))
            .collect();
        let rows = report(&all, &Thresholds::default());
        assert_eq!(rows.len(), 2);
        let italian = &rows[0];
        assert_eq!(
            (italian.games, italian.wins, italian.draws, italian.losses),
            (4, 1, 1, 1)
        );
        assert_eq!(italian.score(), Some(0.5), "(1 + 0.5) / 3 finished games");
        assert_eq!(italian.avg_loss, None, "no analysed game");
        let queens = &rows[1];
        assert_eq!(
            (queens.games, queens.losses, queens.score()),
            (1, 1, Some(0.0))
        );
        assert!(queens.name.contains("Queen's Gambit"), "{}", queens.name);
    }

    /// B-113: the dataset has one name under two codes; their rows must not swap between calls.
    #[test]
    fn s10l_11_openings_with_the_same_name_keep_one_order() {
        let mut found: Vec<(String, GameId, StoredGame)> = Vec::new();
        for line in crate::book::lines()
            .iter()
            .filter(|l| l.name == "Center Game")
        {
            let moves: Vec<&str> = line.moves.iter().map(String::as_str).collect();
            let g = game(&moves, Some(Color::White), GameResult::Draw);
            if let Some((o, _)) = detect(&g.plies)
                && o.name == "Center Game"
                && !found.iter().any(|(eco, ..)| eco == o.eco)
            {
                found.push((o.eco.to_owned(), GameId(found.len() as i64), g));
            }
        }
        assert!(
            found.len() >= 2,
            "the dataset has Center Game under two codes"
        );
        let all: Vec<_> = found
            .into_iter()
            .map(|(_, id, g)| (id, g, Vec::new()))
            .collect();
        for _ in 0..30 {
            let codes: Vec<String> = report(&all, &Thresholds::default())
                .into_iter()
                .map(|r| r.eco)
                .collect();
            let mut sorted = codes.clone();
            sorted.sort();
            assert_eq!(codes, sorted);
        }
    }

    #[test]
    fn s6_7_a_row_without_a_finished_game_has_no_score() {
        let row = OpeningRow {
            eco: "C50".into(),
            name: "x".into(),
            games: 2,
            wins: 0,
            draws: 0,
            losses: 0,
            avg_loss: None,
        };
        assert_eq!(row.score(), None);
        assert_eq!(
            OpeningRow {
                draws: 1,
                ..row.clone()
            }
            .score(),
            Some(0.5)
        );
        assert_eq!(OpeningRow { wins: 1, ..row }.score(), Some(1.0));
    }

    #[test]
    fn s6_7_rows_are_sorted_by_games_then_name() {
        let a = game(
            &["d2d4", "d7d5", "c2c4"],
            Some(Color::White),
            GameResult::Draw,
        );
        let mut b = game(&["e2e4"], Some(Color::White), GameResult::Draw);
        b.source_id = "b".into();
        let mut c = game(&["e2e4"], Some(Color::White), GameResult::Draw);
        c.source_id = "c".into();
        let all = vec![
            (GameId(1), a, vec![]),
            (GameId(2), b, vec![]),
            (GameId(3), c, vec![]),
        ];
        let rows = report(&all, &Thresholds::default());
        assert_eq!(rows.iter().map(|r| r.games).collect::<Vec<_>>(), vec![2, 1]);
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names[0], "King's Pawn Game");
    }

    #[test]
    fn s6_7_average_loss_counts_only_the_users_early_moves() {
        let g = game(&ITALIAN, Some(Color::White), GameResult::WhiteWins);
        // White's moves are plies 0, 2 and 4. After ply 0 the eval is -300 for White, so that
        // move gave up 50 - win(-300) points; the other two moves change nothing.
        let evals = evals_for(&g, |p| if p == 0 { 0 } else { -300 });
        let mut other = g.clone();
        other.source_id = "x".into();
        // in the second game every White move gains ground, which counts as 0
        let gain = evals_for(&other, |p| (p as i32) * 50);
        let rows = report(
            &[(GameId(1), g, evals), (GameId(2), other, gain)],
            &Thresholds::default(),
        );
        let want = (50.0 - crate::winchance::win_chance_cp(-300.0)) / 6.0;
        let loss = rows[0].avg_loss.unwrap();
        assert!((loss - want).abs() < 1e-9, "{loss} vs {want}");
    }

    #[test]
    fn s6_7_moves_after_the_first_ten_do_not_count() {
        let mut moves = vec!["e2e4", "e7e5"];
        for _ in 0..12 {
            moves.extend(["g1f3", "g8f6", "f3g1", "f6g8"]);
        }
        let g = game(&moves, Some(Color::White), GameResult::Draw);
        // a collapse for White that starts at ply 30
        let evals = evals_for(&g, |p| if p >= 31 { -900 } else { 0 });
        let rows = report(&[(GameId(1), g, evals)], &Thresholds::default());
        assert_eq!(rows[0].avg_loss, Some(0.0));
    }

    /// A long game (e4 e5, then knight shuffles) where White's move at `ply` loses everything.
    fn collapse_at(ply: u32) -> f64 {
        let mut moves = vec!["e2e4", "e7e5"];
        for _ in 0..12 {
            moves.extend(["g1f3", "g8f6", "f3g1", "f6g8"]);
        }
        let g = game(&moves, Some(Color::White), GameResult::Draw);
        // the eval is level until the move at `ply`, then -900 for White
        let evals = evals_for(&g, |p| if p > ply { -900 } else { 0 });
        report(&[(GameId(1), g, evals)], &Thresholds::default())[0]
            .avg_loss
            .unwrap()
    }

    #[test]
    fn s6_7_the_tenth_move_counts_and_the_eleventh_does_not() {
        // White moves on even plies: ply 18 is White's 10th move, ply 20 its 11th
        let tenth = collapse_at(18);
        let want = (50.0 - crate::winchance::win_chance_cp(-900.0)) / 10.0;
        assert!((tenth - want).abs() < 1e-9, "{tenth} vs {want}");
        assert_eq!(collapse_at(20), 0.0);
    }

    #[test]
    fn s6_7_evals_that_do_not_cover_the_game_are_ignored() {
        let g = game(&ITALIAN, Some(Color::White), GameResult::Draw);
        let short = vec![PlyEval::bare(0, Eval::Cp(0))];
        let rows = report(&[(GameId(1), g, short)], &Thresholds::default());
        assert_eq!(rows[0].avg_loss, None);
    }

    #[test]
    fn s6_7_black_games_are_judged_from_blacks_side() {
        let g = game(&ITALIAN, Some(Color::Black), GameResult::BlackWins);
        // Black's moves are plies 1, 3, 5; White's evals rise by 300 at ply 2 (Black blundered)
        let evals = evals_for(&g, |p| if p >= 2 { 300 } else { 0 });
        let rows = report(&[(GameId(1), g, evals)], &Thresholds::default());
        let loss = rows[0].avg_loss.unwrap();
        assert!(
            loss > 5.0 && loss < 15.0,
            "one of three moves lost about 25 points: {loss}"
        );
    }

    #[test]
    fn s10i_mutants_leads_to_book_and_book_plies_follow_the_book() {
        let start = Fen(START_FEN.into());
        assert!(leads_to_book(&start, "e2e4"));
        assert!(
            !leads_to_book(&start, "e2e5"),
            "an illegal move leads nowhere"
        );
        let italian = plies(&ITALIAN);
        assert_eq!(book_plies(&italian), detect(&italian).unwrap().1);
        assert!(book_plies(&italian) >= 2);
        assert_eq!(book_plies(&[]), 0);
    }

    #[test]
    fn s10p_8_families_split_by_colour_group_variations_and_leave_study_games_out() {
        let t = Thresholds::default();
        let scan = ["e2e4", "d7d5", "e4d5", "d8d5"];
        let scan_main = ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5"];
        let mk = |id: i64, moves: &[&str], color, result, origin| {
            let mut g = game(moves, Some(color), result);
            g.details.origin = origin;
            (GameId(id), g, Vec::new())
        };
        let games = vec![
            mk(
                1,
                &scan,
                Color::Black,
                GameResult::BlackWins,
                crate::details::Origin::Own,
            ),
            mk(
                2,
                &scan_main,
                Color::Black,
                GameResult::WhiteWins,
                crate::details::Origin::Own,
            ),
            mk(
                3,
                &scan_main,
                Color::Black,
                GameResult::Draw,
                crate::details::Origin::Own,
            ),
            mk(
                4,
                &scan,
                Color::Black,
                GameResult::Draw,
                crate::details::Origin::Study,
            ),
            mk(
                5,
                &scan,
                Color::White,
                GameResult::Draw,
                crate::details::Origin::Own,
            ),
        ];
        let f = families(&games, &t);
        assert_eq!(f.black.len(), 1);
        let b = &f.black[0];
        assert_eq!(b.family, "Scandinavian Defense");
        assert_eq!((b.games, b.wins, b.draws, b.losses), (3, 1, 1, 1));
        assert_eq!(b.score(), Some(0.5));
        let games_in: u32 = b.variations.iter().map(|v| v.games).sum();
        assert_eq!(games_in, b.games, "the variations add up to the family");
        assert_eq!(f.white.len(), 1);
        assert_eq!(f.white[0].games, 1);
        assert_eq!(
            super::game_family(&games[0].1).as_deref(),
            Some("Scandinavian Defense")
        );
    }

    /// Mutants (Batch 6 checkpoint): the family rows add their variations' losses, the stored
    /// family is used only when it is not empty, and a family with no finished game has no score.
    #[test]
    fn s10p_mut_family_and_variation_losses_add_up() {
        let t = Thresholds::default();
        let scan = ["e2e4", "d7d5", "e4d5", "d8d5"];
        let scan_main = ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5"];
        // game A: Black's move at ply 1 hands White 300 centipawns; its move at ply 3 changes nothing
        let a = game(&scan, Some(Color::Black), GameResult::WhiteWins);
        let a_evals = evals_for(&a, |p| if p >= 2 { 300 } else { 0 });
        // game B: nothing changes in three of Black's moves
        let mut b = game(&scan_main, Some(Color::Black), GameResult::Draw);
        b.source_id = "b".into();
        let b_evals = evals_for(&b, |_| 0);
        let f = families(&[(GameId(1), a, a_evals), (GameId(2), b, b_evals)], &t);
        let fam = &f.black[0];
        let lost = crate::winchance::win_chance_cp(300.0) - 50.0;
        let near = |got: Option<f64>, want: f64| {
            let got = got.expect("an average");
            assert!((got - want).abs() < 1e-9, "{got} vs {want}");
        };
        // the variation of game A: one losing move in two; of game B: none in three
        let va = fam
            .variations
            .iter()
            .find(|v| v.games == 1 && v.avg_loss != Some(0.0));
        near(va.expect("the losing variation").avg_loss, lost / 2.0);
        let vb = fam.variations.iter().find(|v| v.avg_loss == Some(0.0));
        assert!(vb.is_some(), "{:#?}", fam.variations);
        // the family: the loss of both over all five moves
        near(fam.avg_loss, lost / 5.0);
        assert_eq!((fam.games, fam.wins, fam.draws, fam.losses), (2, 0, 1, 1));
    }

    /// Mutants (Batch 6 checkpoint): no analysed game means no average loss, not zero or NaN.
    #[test]
    fn s10p_mut_a_family_with_no_analysed_game_has_no_average_loss() {
        let g = game(&ITALIAN, Some(Color::White), GameResult::Draw);
        let f = families(&[(GameId(1), g, Vec::new())], &Thresholds::default());
        assert_eq!(f.white[0].avg_loss, None);
        assert_eq!(f.white[0].variations[0].avg_loss, None);
    }

    #[test]
    fn s10p_mut_an_empty_stored_family_falls_back_to_the_book_and_a_stored_one_wins() {
        let mut g = game(&ITALIAN, Some(Color::White), GameResult::Draw);
        g.details.opening_family = Some(String::new());
        assert_eq!(game_family(&g).as_deref(), Some("Italian Game"));
        g.details.opening_family = Some("My Own Family".into());
        assert_eq!(game_family(&g).as_deref(), Some("My Own Family"));
    }

    #[test]
    fn s10p_mut_a_family_with_no_finished_game_has_no_score() {
        let open = game(&ITALIAN, Some(Color::White), GameResult::Unfinished);
        let f = families(&[(GameId(1), open, Vec::new())], &Thresholds::default());
        assert_eq!(f.white[0].games, 1);
        assert_eq!(f.white[0].score(), None);
        let one = FamilyRow {
            wins: 1,
            ..f.white[0].clone()
        };
        assert_eq!(one.score(), Some(1.0));
    }
}
