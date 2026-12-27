//! Search words become game filters (Step 10h, `docs/search.md`). Plain words such as
//! "lost black sicilian last month" are read into a `SearchQuery`: a list of `Filter` values
//! plus the words that were not understood, in order. Nothing is ever dropped silently.
//!
//! Each kind of word is one parser (`parse_*`), one `Filter` variant and one arm in
//! `Filter::matches`. A store turns each filter into its own query part. Words of the same kind
//! are OR (`blitz rapid` is either), different kinds are AND (`lost blitz` is both).

use crate::assist::AssistLevel;
use crate::cards::GameCardData;
use crate::details::{Origin, Speed, Termination};
use crate::model::{Color, GameResult};
use time::{Date, Duration, Month, UtcOffset};

/// What the parser needs from outside: today's date and the user's time zone, so a test with a
/// fixed date always gives the same answer (the Step 6 pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchContext {
    pub today: Date,
    pub offset: UtcOffset,
}

/// How a game ended, from the point of view the word uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultWord {
    /// "won": the user's side won (own games only).
    Won,
    Lost,
    /// "drawn" or "draw".
    Drawn,
    /// "white won" and "black won" in a study game, where no side is the user's.
    WhiteWon,
    BlackWon,
}

/// A kind of move a game can contain, for "has miss" (Step 10ab). The bit is how the store keeps
/// it: `GameStats::has` is a mask of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HasKind {
    Blunder,
    Miss,
    Brilliant,
    /// A Miss by the missed-mate rule (`Rule::MissMate`).
    MissedMate,
    /// A Mistake, Miss or Blunder where the better move's line held a fork, a pin, a piece to
    /// take for free, or a back-rank mate (Step 10o; the themes are in `themes.rs`).
    MissedFork,
    MissedPin,
    MissedFreePiece,
    MissedBackRankMate,
}

impl HasKind {
    pub const ALL: [HasKind; 8] = [
        HasKind::Blunder,
        HasKind::Miss,
        HasKind::MissedMate,
        HasKind::Brilliant,
        HasKind::MissedFork,
        HasKind::MissedPin,
        HasKind::MissedFreePiece,
        HasKind::MissedBackRankMate,
    ];

    /// The bit in `GameStats::white_has` and `black_has`.
    pub fn bit(self) -> u8 {
        match self {
            HasKind::Blunder => 1,
            HasKind::Miss => 2,
            HasKind::Brilliant => 4,
            HasKind::MissedMate => 8,
            HasKind::MissedFork => 16,
            HasKind::MissedPin => 32,
            HasKind::MissedFreePiece => 64,
            HasKind::MissedBackRankMate => 128,
        }
    }

    /// The word after "has".
    pub fn word(self) -> &'static str {
        match self {
            HasKind::Blunder => "blunder",
            HasKind::Miss => "miss",
            HasKind::Brilliant => "brilliant",
            HasKind::MissedMate => "missed mate",
            HasKind::MissedFork => "missed fork",
            HasKind::MissedPin => "missed pin",
            HasKind::MissedFreePiece => "missed free piece",
            HasKind::MissedBackRankMate => "missed back-rank mate",
        }
    }
}

/// One understood word (or phrase) of a search.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    Result(ResultWord),
    /// The side the user played.
    Colour(Color),
    /// A lowercase prefix of the opening family name ("sicilian", "queen's gambit").
    Family(String),
    /// A whole opening family name, lowercase, and no other ("opening queen's gambit" is not
    /// "queen's gambit declined"; Step 10p: the link of an opening tree needs it).
    FamilyIs(String),
    Speed(Speed),
    /// A lowercase part of the opponent's name; in a study game, of either player's name.
    Opponent(String),
    /// Fewer moves than this (full moves, so 25 moves is 50 plies).
    MovesUnder(u32),
    MovesOver(u32),
    /// The user's accuracy is below this (study games: either side's).
    AccuracyBelow(f64),
    AccuracyAbove(f64),
    Ending(Termination),
    /// "accuracy between 20 and 60": both ends included (the filter panel's slider).
    AccuracyBetween(f64, f64),
    /// "between 20 and 60 moves": full moves, both ends included.
    MovesBetween(u32, u32),
    /// Your rating (the side you played) in this range, ends included; either end may be open.
    /// A game with no side or no rating never matches.
    MyRating {
        min: Option<u16>,
        max: Option<u16>,
    },
    /// The rival's rating in this range.
    Rival {
        min: Option<u16>,
        max: Option<u16>,
    },
    /// Analysed (true) or not yet (false).
    Analysed(bool),
    /// With a star (true) or without one (Step 10br).
    Starred(bool),
    /// Your side has a move of this kind (study games: either side).
    Has(HasKind),
    /// The assist level of a game against the engine ("coach assist", "no assist"; Step 10af).
    Assist(AssistLevel),
    /// The game's first moves are these, in SAN with no move numbers and no check marks
    /// ("starts with e4 e5 Nf3", Step 10p). At most `START_PLIES` moves.
    StartsWith(Vec<String>),
    /// Played from `from` (unix seconds, included) to `to` (excluded); `label` is the phrase
    /// as typed ("last month"), for a chip.
    Played {
        from: i64,
        to: i64,
        label: String,
    },
}

/// Filters of one kind are OR; different kinds are AND.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FilterKind {
    Result,
    Colour,
    Family,
    Speed,
    Opponent,
    Length,
    Accuracy,
    Ending,
    Date,
    Rating,
    Rival,
    Analysed,
    Starred,
    Has,
    Assist,
    Start,
}

impl FilterKind {
    /// The key the panel and the address use for the group.
    pub fn key(self) -> &'static str {
        match self {
            FilterKind::Result => "result",
            FilterKind::Colour => "colour",
            FilterKind::Family => "opening",
            FilterKind::Speed => "speed",
            FilterKind::Opponent => "opponent",
            FilterKind::Length => "moves",
            FilterKind::Accuracy => "accuracy",
            FilterKind::Ending => "ending",
            FilterKind::Date => "date",
            FilterKind::Rating => "rating",
            FilterKind::Rival => "rival",
            FilterKind::Analysed => "analysed",
            FilterKind::Starred => "starred",
            FilterKind::Has => "has",
            FilterKind::Assist => "assist",
            FilterKind::Start => "starts",
        }
    }

    /// The group's heading in the panel.
    pub fn title(self) -> &'static str {
        match self {
            FilterKind::Result => "Result",
            FilterKind::Colour => "You played",
            FilterKind::Family => "Opening",
            FilterKind::Speed => "Speed",
            FilterKind::Opponent => "Opponent",
            FilterKind::Length => "Moves",
            FilterKind::Accuracy => "Accuracy",
            FilterKind::Ending => "How it ended",
            FilterKind::Date => "Date",
            FilterKind::Rating => "Your rating",
            FilterKind::Rival => "Rival rating",
            FilterKind::Analysed => "Analysed",
            FilterKind::Starred => "Starred",
            FilterKind::Has => "Has a",
            FilterKind::Assist => "Assist",
            FilterKind::Start => "Starts with",
        }
    }
}

impl Filter {
    pub fn kind(&self) -> FilterKind {
        match self {
            Filter::Result(_) => FilterKind::Result,
            Filter::Colour(_) => FilterKind::Colour,
            Filter::Family(_) | Filter::FamilyIs(_) => FilterKind::Family,
            Filter::Speed(_) => FilterKind::Speed,
            Filter::Opponent(_) => FilterKind::Opponent,
            Filter::MovesUnder(_) | Filter::MovesOver(_) | Filter::MovesBetween(..) => {
                FilterKind::Length
            }
            Filter::AccuracyBelow(_) | Filter::AccuracyAbove(_) | Filter::AccuracyBetween(..) => {
                FilterKind::Accuracy
            }
            Filter::MyRating { .. } => FilterKind::Rating,
            Filter::Rival { .. } => FilterKind::Rival,
            Filter::Analysed(_) => FilterKind::Analysed,
            Filter::Starred(_) => FilterKind::Starred,
            Filter::Has(_) => FilterKind::Has,
            Filter::Assist(_) => FilterKind::Assist,
            Filter::StartsWith(_) => FilterKind::Start,
            Filter::Ending(_) => FilterKind::Ending,
            Filter::Played { .. } => FilterKind::Date,
        }
    }

    /// The ends of a range filter as numbers (ends included), for the panel's sliders; `None` for
    /// a filter that is not a range.
    pub fn bounds(&self) -> Option<(Option<f64>, Option<f64>)> {
        Some(match self {
            Filter::AccuracyAbove(a) => (Some(*a), None),
            Filter::AccuracyBelow(b) => (None, Some(*b)),
            Filter::AccuracyBetween(a, b) => (Some(*a), Some(*b)),
            Filter::MovesOver(n) => (Some(f64::from(*n) + 1.0), None),
            Filter::MovesUnder(n) => (None, Some(f64::from(*n) - 1.0)),
            Filter::MovesBetween(a, b) => (Some(f64::from(*a)), Some(f64::from(*b))),
            Filter::MyRating { min, max } | Filter::Rival { min, max } => {
                (min.map(f64::from), max.map(f64::from))
            }
            _ => return None,
        })
    }

    /// A short phrase for the filter, as a chip or the CLI shows it.
    pub fn describe(&self) -> String {
        match self {
            Filter::Result(ResultWord::Won) => "won".to_owned(),
            Filter::Result(ResultWord::Lost) => "lost".to_owned(),
            Filter::Result(ResultWord::Drawn) => "drawn".to_owned(),
            Filter::Result(ResultWord::WhiteWon) => "white won".to_owned(),
            Filter::Result(ResultWord::BlackWon) => "black won".to_owned(),
            Filter::Colour(Color::White) => "as White".to_owned(),
            Filter::Colour(Color::Black) => "as Black".to_owned(),
            Filter::Family(f) => format!("opening: {f}"),
            Filter::FamilyIs(f) => format!("opening: {f} only"),
            Filter::Speed(s) => s.as_str().to_owned(),
            Filter::Opponent(n) => format!("vs {n}"),
            Filter::MovesUnder(n) => format!("under {n} moves"),
            Filter::MovesOver(n) => format!("over {n} moves"),
            Filter::AccuracyBelow(a) => format!("accuracy below {a}"),
            Filter::AccuracyAbove(a) => format!("accuracy above {a}"),
            Filter::Ending(t) => t.label().to_lowercase(),
            Filter::AccuracyBetween(a, b) => format!("accuracy {a} to {b}"),
            Filter::MovesBetween(a, b) => format!("{a} to {b} moves"),
            Filter::MyRating { min, max } => range_text("your rating", *min, *max),
            Filter::Rival { min, max } => range_text("rival rating", *min, *max),
            Filter::Analysed(true) => "analysed".to_owned(),
            Filter::Analysed(false) => "not analysed".to_owned(),
            Filter::Starred(true) => "starred".to_owned(),
            Filter::Starred(false) => "not starred".to_owned(),
            Filter::Has(h) => format!("has {}", h.word()),
            Filter::Assist(level) => assist_word(*level),
            Filter::StartsWith(moves) => format!("starts with {}", numbered(moves)),
            Filter::Played { label, .. } => label.clone(),
        }
    }

    /// The words that a person could type to get this filter: they parse back to the same filter
    /// (a test checks it for every value the panel offers and every applied filter). `None` only
    /// for a range with both ends open.
    pub fn word(&self) -> Option<String> {
        Some(match self {
            Filter::Result(ResultWord::Won) => "won".to_owned(),
            Filter::Result(ResultWord::Lost) => "lost".to_owned(),
            Filter::Result(ResultWord::Drawn) => "drawn".to_owned(),
            Filter::Result(ResultWord::WhiteWon) => "white won".to_owned(),
            Filter::Result(ResultWord::BlackWon) => "black won".to_owned(),
            Filter::Colour(Color::White) => "white".to_owned(),
            Filter::Colour(Color::Black) => "black".to_owned(),
            Filter::Family(f) => f.clone(),
            Filter::FamilyIs(f) => format!("opening {f}"),
            Filter::Speed(s) => s.as_str().to_owned(),
            Filter::Opponent(n) => format!("vs {n}"),
            Filter::MovesUnder(n) => format!("under {n} moves"),
            Filter::MovesOver(n) => format!("over {n} moves"),
            Filter::MovesBetween(a, b) => format!("between {a} and {b} moves"),
            Filter::AccuracyBelow(a) => format!("accuracy below {a}"),
            Filter::AccuracyAbove(a) => format!("accuracy above {a}"),
            Filter::AccuracyBetween(a, b) => format!("accuracy between {a} and {b}"),
            Filter::Ending(Termination::Time) => "on time".to_owned(),
            Filter::Ending(Termination::Resignation) => "resigned".to_owned(),
            Filter::Ending(Termination::Checkmate) => "checkmate".to_owned(),
            Filter::Ending(Termination::Stalemate) => "stalemate".to_owned(),
            Filter::Ending(Termination::Abandoned) => "abandoned".to_owned(),
            Filter::Ending(_) => return None,
            Filter::MyRating { min, max } => return rating_word("rating", *min, *max),
            Filter::Rival { min, max } => return rating_word("rival", *min, *max),
            Filter::Analysed(true) => "analysed".to_owned(),
            Filter::Analysed(false) => "not analysed".to_owned(),
            Filter::Starred(true) => "starred".to_owned(),
            Filter::Starred(false) => "not starred".to_owned(),
            Filter::Has(h) => format!("has {}", h.word()),
            Filter::Assist(level) => assist_word(*level),
            Filter::StartsWith(moves) => format!("starts with {}", moves.join(" ")),
            Filter::Played { label, .. } => label.clone(),
        })
    }

    /// The value as the panel's checkbox says it ("Lost", "As Black" is "Black", "On time").
    pub fn label(&self) -> String {
        fn title(text: &str) -> String {
            let mut out = String::new();
            let mut start = true;
            for ch in text.chars() {
                if start {
                    out.extend(ch.to_uppercase());
                } else {
                    out.push(ch);
                }
                start = ch == ' ' || ch == '-';
            }
            out
        }
        fn sentence(text: &str) -> String {
            let mut chars = text.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        }
        match self {
            Filter::Result(ResultWord::WhiteWon) => "White won".to_owned(),
            Filter::Result(ResultWord::BlackWon) => "Black won".to_owned(),
            Filter::Family(f) | Filter::FamilyIs(f) => title(f),
            Filter::StartsWith(moves) => format!("Starts with {}", numbered(moves)),
            Filter::Ending(Termination::Resignation) => "Resigned".to_owned(),
            // under the heading "Has a" the value is the kind alone: "Missed mate"
            Filter::Has(h) => sentence(h.word()),
            // everything else reads as one sentence: "Not analysed", "Last 7 days"
            other => sentence(&other.word().unwrap_or_else(|| other.describe())),
        }
    }

    /// True when this one filter accepts the game. The in-memory store uses it, and the SQL of
    /// the real stores must agree with it (the shared contract test checks that).
    pub fn matches(&self, game: &GameCardData) -> bool {
        match self {
            Filter::Result(word) => result_matches(*word, game),
            Filter::Colour(c) => game.my_color == Some(*c),
            Filter::Family(prefix) => game
                .details
                .opening_family
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase().starts_with(prefix.as_str())),
            Filter::FamilyIs(name) => game
                .details
                .opening_family
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase() == *name),
            Filter::Speed(s) => game.details.speed == *s,
            Filter::Opponent(name) => {
                let white = game.white.to_ascii_lowercase();
                let black = game.black.to_ascii_lowercase();
                match game.my_color {
                    Some(Color::White) => black.contains(name.as_str()),
                    Some(Color::Black) => white.contains(name.as_str()),
                    None => white.contains(name.as_str()) || black.contains(name.as_str()),
                }
            }
            Filter::MovesUnder(n) => game.ply_count.div_ceil(2) < *n,
            Filter::MovesOver(n) => game.ply_count.div_ceil(2) > *n,
            Filter::AccuracyBelow(limit) => accuracies(game).any(|a| a < *limit),
            Filter::AccuracyAbove(limit) => accuracies(game).any(|a| a > *limit),
            Filter::Ending(t) => game.details.termination == *t,
            Filter::AccuracyBetween(lo, hi) => accuracies(game).any(|a| a >= *lo && a <= *hi),
            Filter::MovesBetween(lo, hi) => {
                let moves = game.ply_count.div_ceil(2);
                moves >= *lo && moves <= *hi
            }
            Filter::MyRating { min, max } => in_range(my_elo(game), *min, *max),
            Filter::Rival { min, max } => in_range(rival_elo(game), *min, *max),
            Filter::Analysed(want) => game.analysed() == *want,
            Filter::Starred(want) => game.starred == *want,
            Filter::Has(kind) => has_matches(*kind, game),
            Filter::Assist(level) => game.assist == Some(*level),
            Filter::StartsWith(moves) => starts_with(&game.start, moves),
            Filter::Played { from, to, .. } => {
                let at = game.played_at.unix_timestamp();
                at >= *from && at < *to
            }
        }
    }
}

/// A SAN move as the "starts with" word compares it: no check or mate mark.
pub fn san_key(san: &str) -> &str {
    san.trim_end_matches(['+', '#'])
}

/// True when the game's first moves (SAN as stored) are `moves`.
fn starts_with(start: &[String], moves: &[String]) -> bool {
    !moves.is_empty()
        && start.len() >= moves.len()
        && moves.iter().zip(start).all(|(a, b)| a == san_key(b))
}

/// The moves as players write them: "1.e4 e5 2.Nf3" (the game starts from move 1).
pub fn numbered(moves: &[String]) -> String {
    let mut out = String::new();
    for (i, m) in moves.iter().enumerate() {
        if !out.is_empty() {
            out.push(' ');
        }
        if i % 2 == 0 {
            out.push_str(&format!("{}.", i / 2 + 1));
        }
        out.push_str(m);
    }
    out
}

/// One move of a "starts with" word, typed as people do (`e4`, `Nf3`, `nf3`, `O-O`, `0-0`,
/// `exd5+`), as the stored SAN without a check mark. `None` when the word is not a move.
pub fn san_word(word: &str) -> Option<String> {
    let t = word.trim_end_matches(['+', '#', '!', '?']);
    let castle = match t {
        "O-O" | "o-o" | "0-0" => Some("O-O"),
        "O-O-O" | "o-o-o" | "0-0-0" => Some("O-O-O"),
        _ => None,
    };
    if let Some(c) = castle {
        return Some(c.to_owned());
    }
    let mut chars: Vec<char> = t.chars().collect();
    let first = *chars.first()?;
    // a lowercase piece letter is the piece, except `b` (a pawn file) unless a file follows it
    let piece = match first {
        'K' | 'Q' | 'R' | 'B' | 'N' => true,
        'k' | 'q' | 'r' | 'n' => true,
        'b' => chars.get(1).is_some_and(|c| ('a'..='h').contains(c)),
        _ => false,
    };
    if piece {
        chars[0] = first.to_ascii_uppercase();
    }
    let body: &[char] = if piece { &chars[1..] } else { &chars[..] };
    // a pawn may promote: "e8=Q"
    let body = match body {
        [rest @ .., '=', p] if !piece && "QRBN".contains(*p) => rest,
        _ => body,
    };
    let n = body.len();
    if n < 2 {
        return None;
    }
    let (file, rank) = (body[n - 2], body[n - 1]);
    if !('a'..='h').contains(&file) || !('1'..='8').contains(&rank) {
        return None;
    }
    let prefix = &body[..n - 2];
    let ok = if piece {
        // an optional file, an optional rank, an optional capture
        let mut rest = prefix;
        if let [f, tail @ ..] = rest
            && ('a'..='h').contains(f)
        {
            rest = tail;
        }
        if let [r, tail @ ..] = rest
            && ('1'..='8').contains(r)
        {
            rest = tail;
        }
        matches!(rest, [] | ['x'])
    } else {
        // a pawn: a push, or a capture from a file
        match prefix {
            [] => true,
            [f, 'x'] => ('a'..='h').contains(f),
            _ => false,
        }
    };
    ok.then(|| chars.iter().collect())
}

/// "full assist", "no assist": the words for a level.
fn assist_word(level: AssistLevel) -> String {
    let name = match level {
        AssistLevel::NoHelp => "no",
        other => other.as_str(),
    };
    format!("{name} assist")
}

/// "rating above 200", "rating below 300", "rating between 100 and 300" for the ends of a range
/// (the words count the ends included, so an open lower end of 201 is "above 200").
fn rating_word(name: &str, min: Option<u16>, max: Option<u16>) -> Option<String> {
    match (min, max) {
        (Some(a), Some(b)) => Some(format!("{name} between {a} and {b}")),
        (Some(a), None) => Some(format!("{name} above {}", a.checked_sub(1)?)),
        (None, Some(b)) => Some(format!("{name} below {}", b.checked_add(1)?)),
        (None, None) => None,
    }
}

/// "your rating 200 to 300", "your rating above 199" ... as a chip shows it.
fn range_text(name: &str, min: Option<u16>, max: Option<u16>) -> String {
    match (min, max) {
        (Some(a), Some(b)) => format!("{name} {a} to {b}"),
        (Some(a), None) => format!("{name} {a} or more"),
        (None, Some(b)) => format!("{name} {b} or less"),
        (None, None) => name.to_owned(),
    }
}

/// The rating of the side the user played; `None` for a study game or a missing rating.
pub fn my_elo(game: &GameCardData) -> Option<u16> {
    match game.my_color? {
        Color::White => game.details.white_elo,
        Color::Black => game.details.black_elo,
    }
}

/// The rating of the other side.
pub fn rival_elo(game: &GameCardData) -> Option<u16> {
    match game.my_color? {
        Color::White => game.details.black_elo,
        Color::Black => game.details.white_elo,
    }
}

/// A rating inside `min` to `max` (ends included, either may be open); no rating never matches.
fn in_range(value: Option<u16>, min: Option<u16>, max: Option<u16>) -> bool {
    value.is_some_and(|v| min.is_none_or(|m| v >= m) && max.is_none_or(|m| v <= m))
}

/// True when the user's side (study games: either side) has a move of `kind`.
fn has_matches(kind: HasKind, game: &GameCardData) -> bool {
    let Some(stats) = game.stats else {
        return false;
    };
    let mask = kind.bit();
    match game.my_color {
        Some(c) => stats.has(c) & mask != 0,
        None => (stats.has(Color::White) | stats.has(Color::Black)) & mask != 0,
    }
}

/// The accuracies the accuracy words look at: the user's side, or both sides of a study game.
fn accuracies(game: &GameCardData) -> impl Iterator<Item = f64> {
    let stats = game.stats;
    let sides: &[Color] = match game.my_color {
        Some(Color::White) => &[Color::White],
        Some(Color::Black) => &[Color::Black],
        None => &[Color::White, Color::Black],
    };
    sides
        .iter()
        .filter_map(move |c| stats.and_then(|s| s.accuracy(*c)))
}

fn result_matches(word: ResultWord, game: &GameCardData) -> bool {
    let winner = match game.result {
        GameResult::WhiteWins => Some(Color::White),
        GameResult::BlackWins => Some(Color::Black),
        GameResult::Draw | GameResult::Unfinished => None,
    };
    match word {
        ResultWord::Drawn => game.result == GameResult::Draw,
        ResultWord::WhiteWon => winner == Some(Color::White),
        ResultWord::BlackWon => winner == Some(Color::Black),
        ResultWord::Won => game.my_color.is_some() && winner == game.my_color,
        ResultWord::Lost => game.my_color.is_some() && winner.is_some() && winner != game.my_color,
    }
}

/// One page of the games a search found, with how many games it found in all.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResults {
    pub total: u32,
    pub cards: Vec<GameCardData>,
}

/// How the found games are ordered (Step 10ab). Ties are always newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    /// Your accuracy, lowest first; games with none come last.
    AccuracyLow,
    AccuracyHigh,
    /// Your Inaccuracies, Mistakes, Misses and Blunders together, most first.
    MostMistakes,
    /// The difference between the two ratings, biggest first.
    BiggestRatingGap,
    /// The number of moves, most first (Step 10bj).
    Longest,
    Shortest,
}

impl Sort {
    pub const ALL: [Sort; 8] = [
        Sort::Newest,
        Sort::Oldest,
        Sort::AccuracyLow,
        Sort::AccuracyHigh,
        Sort::MostMistakes,
        Sort::BiggestRatingGap,
        Sort::Longest,
        Sort::Shortest,
    ];

    /// The key the screens and the address use.
    pub fn key(self) -> &'static str {
        match self {
            Sort::Newest => "newest",
            Sort::Oldest => "oldest",
            Sort::AccuracyLow => "accuracy-low",
            Sort::AccuracyHigh => "accuracy-high",
            Sort::MostMistakes => "mistakes",
            Sort::BiggestRatingGap => "rating-gap",
            Sort::Longest => "longest",
            Sort::Shortest => "shortest",
        }
    }

    /// The sort a key names; anything else (or none) is the default, newest first.
    pub fn from_key(key: &str) -> Sort {
        Sort::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or_default()
    }

    /// The order of two games under this sort, ties newest first. The in-memory store sorts with
    /// it and the SQL of the real stores must give the same order (the contract test checks).
    pub fn compare(self, a: &GameCardData, b: &GameCardData) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        // a value that is missing sorts after every value, whichever way the sort runs
        fn missing_last<T: PartialOrd>(a: Option<T>, b: Option<T>, desc: bool) -> Ordering {
            match (a, b) {
                (Some(x), Some(y)) => {
                    let o = x.partial_cmp(&y).unwrap_or(Ordering::Equal);
                    if desc { o.reverse() } else { o }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        }
        let mine = |g: &GameCardData| -> Option<f64> {
            let stats = g.stats?;
            match g.my_color {
                Some(c) => stats.accuracy(c),
                None => None,
            }
        };
        let mistakes = |g: &GameCardData| -> Option<u32> {
            let stats = g.stats?;
            g.my_color
                .map(|c| crate::cards::mistake_count(&stats.counts(c)))
        };
        let gap = |g: &GameCardData| -> Option<u16> {
            let (a, b) = (my_elo(g)?, rival_elo(g)?);
            Some(a.abs_diff(b))
        };
        let primary = match self {
            Sort::Newest => Ordering::Equal,
            Sort::Oldest => a.id.0.cmp(&b.id.0),
            Sort::AccuracyLow => missing_last(mine(a), mine(b), false),
            Sort::AccuracyHigh => missing_last(mine(a), mine(b), true),
            Sort::MostMistakes => missing_last(mistakes(a), mistakes(b), true),
            Sort::BiggestRatingGap => missing_last(gap(a), gap(b), true),
            Sort::Longest => b.ply_count.cmp(&a.ply_count),
            Sort::Shortest => a.ply_count.cmp(&b.ply_count),
        };
        primary.then(b.id.0.cmp(&a.id.0))
    }
}

/// A parsed search: which games (`view`), the understood filters and the words left over.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchQuery {
    /// My games (the default) or study games.
    pub view: Origin,
    pub filters: Vec<Filter>,
    /// Words (as typed, in order) that no parser understood.
    pub unknown: Vec<String>,
    /// How the found games are ordered; the words never set it (the screen's sort control does).
    pub sort: Sort,
    /// How many words of the text were understood (filters and view words). Together with
    /// `unknown` this is every word of the text: none is lost.
    pub understood_words: usize,
}

impl SearchQuery {
    /// True when the game is in the view and, for every kind present, at least one filter of
    /// that kind accepts it. An empty search accepts every game of the view.
    pub fn matches(&self, game: &GameCardData) -> bool {
        if game.details.origin != self.view {
            return false;
        }
        self.groups()
            .iter()
            .all(|(_, group)| group.iter().any(|f| f.matches(game)))
    }

    /// The filters grouped by kind, kinds in the order they first appear.
    pub fn groups(&self) -> Vec<(FilterKind, Vec<&Filter>)> {
        let mut groups: Vec<(FilterKind, Vec<&Filter>)> = Vec::new();
        for f in &self.filters {
            match groups.iter_mut().find(|(k, _)| *k == f.kind()) {
                Some((_, list)) => list.push(f),
                None => groups.push((f.kind(), vec![f])),
            }
        }
        groups
    }
}

/// One word of the search text: as typed, and lowercase for matching (a curly apostrophe is a
/// plain one).
#[derive(Clone)]
struct Word {
    typed: String,
    key: String,
}

/// What a parser needs: the words from the current position on, the context and the view.
struct Input<'a> {
    words: &'a [Word],
    ctx: &'a SearchContext,
    view: Origin,
}

impl Input<'_> {
    fn key(&self, i: usize) -> Option<&str> {
        self.words.get(i).map(|w| w.key.as_str())
    }

    /// The word as typed (a move's letter case matters).
    fn typed(&self, i: usize) -> Option<&str> {
        self.words.get(i).map(|w| w.typed.as_str())
    }
}

/// A parser reads the words at the start of its input and says how many it used and what it
/// found; `None` means "not mine". One parser per kind of word.
type Parser = fn(&Input) -> Option<(usize, Filter)>;

/// The order matters: a phrase is tried before the single words inside it.
const PARSERS: [Parser; 16] = [
    parse_starts_with,
    parse_family_is,
    parse_assist,
    parse_date,
    parse_rating,
    parse_analysed,
    parse_starred,
    parse_has,
    parse_length,
    parse_accuracy,
    parse_opponent,
    parse_ending,
    parse_result,
    parse_colour,
    parse_speed,
    parse_family,
];

/// Reads a search text. Never fails: a word that is not understood goes to `unknown`, and every
/// word of the text ends up in a filter, in the view, or in `unknown`.
pub fn parse(text: &str, ctx: &SearchContext) -> SearchQuery {
    let words: Vec<Word> = text
        .split_whitespace()
        .map(|w| Word {
            typed: w.to_owned(),
            key: w.replace('\u{2019}', "'").to_lowercase(),
        })
        .collect();
    // the view words come first, because they change what "white won" means
    let (view, rest) = split_view(&words);
    let view_words = words.len() - rest.len();
    let mut query = SearchQuery {
        view,
        filters: Vec::new(),
        unknown: Vec::new(),
        sort: Sort::Newest,
        understood_words: view_words,
    };
    // `next` is the first word not read yet: a parser that took several words moves it past them
    let mut next = 0;
    for i in 0..rest.len() {
        if i < next {
            continue;
        }
        let input = Input {
            words: &rest[i..],
            ctx,
            view,
        };
        match PARSERS.iter().find_map(|p| p(&input)) {
            Some((used, filter)) => {
                // a parser that read no word still moves on, so the loop always ends
                let used = used.max(1);
                query.filters.push(filter);
                query.understood_words += used;
                next = i + used;
            }
            // an unknown word is one word: the loop itself moves on to the next
            None => query.unknown.push(rest[i].typed.clone()),
        }
    }
    query
}

/// Takes the view words out ("study", "study games", "my games", "engine games", "vs engine") and returns the view with the
/// words left. When both appear the last one wins.
fn split_view(words: &[Word]) -> (Origin, Vec<Word>) {
    let mut view = Origin::Own;
    let mut rest = Vec::new();
    // `skip` is the first word not read yet ("study games" is two words, read at once)
    let mut skip = 0;
    for i in 0..words.len() {
        if i < skip {
            continue;
        }
        let key = words[i].key.as_str();
        let next = words.get(i + 1).map(|w| w.key.as_str());
        match (key, next) {
            ("study", Some("games")) | ("my", Some("games")) | ("engine", Some("games")) => {
                view = match key {
                    "study" => Origin::Study,
                    "engine" => Origin::Engine,
                    _ => Origin::Own,
                };
                skip = i + 2;
            }
            // "vs engine" is the view, not an opponent called engine (Step 10k)
            ("vs", Some("engine")) => {
                view = Origin::Engine;
                skip = i + 2;
            }
            ("study", _) => {
                view = Origin::Study;
            }
            ("engine", _) => {
                view = Origin::Engine;
            }
            _ => {
                rest.push(words[i].clone());
            }
        }
    }
    (view, rest)
}

fn parse_result(input: &Input) -> Option<(usize, Filter)> {
    let first = input.key(0)?;
    let second = input.key(1);
    // matching on a tuple of (word, next word) reads two words at once
    match (first, second) {
        ("white", Some("won")) if input.view == Origin::Study => {
            Some((2, Filter::Result(ResultWord::WhiteWon)))
        }
        ("black", Some("won")) if input.view == Origin::Study => {
            Some((2, Filter::Result(ResultWord::BlackWon)))
        }
        ("won", _) => Some((1, Filter::Result(ResultWord::Won))),
        ("lost", _) => Some((1, Filter::Result(ResultWord::Lost))),
        ("drawn" | "draw", _) => Some((1, Filter::Result(ResultWord::Drawn))),
        _ => None,
    }
}

fn parse_colour(input: &Input) -> Option<(usize, Filter)> {
    match input.key(0)? {
        "white" => Some((1, Filter::Colour(Color::White))),
        "black" => Some((1, Filter::Colour(Color::Black))),
        _ => None,
    }
}

fn parse_speed(input: &Input) -> Option<(usize, Filter)> {
    let speed = match input.key(0)? {
        "bullet" => Speed::Bullet,
        "blitz" => Speed::Blitz,
        "rapid" => Speed::Rapid,
        "classical" => Speed::Classical,
        "daily" => Speed::Daily,
        "unlimited" => Speed::Unlimited,
        _ => return None,
    };
    Some((1, Filter::Speed(speed)))
}

fn parse_ending(input: &Input) -> Option<(usize, Filter)> {
    let (used, t) = match (input.key(0)?, input.key(1)) {
        ("on", Some("time")) => (2, Termination::Time),
        ("resigned", _) => (1, Termination::Resignation),
        ("checkmate", _) => (1, Termination::Checkmate),
        ("stalemate", _) => (1, Termination::Stalemate),
        ("abandoned", _) => (1, Termination::Abandoned),
        _ => return None,
    };
    Some((used, Filter::Ending(t)))
}

/// "vs <name>": one word. A name that is itself a search word ("vs lost") is not a name.
fn parse_opponent(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? != "vs" {
        return None;
    }
    let name = input.key(1)?;
    let probe = Input {
        words: &input.words[1..],
        ctx: input.ctx,
        view: input.view,
    };
    if name == "vs" || PARSERS.iter().any(|p| p(&probe).is_some()) {
        return None;
    }
    Some((2, Filter::Opponent(name.to_owned())))
}

/// "under 25 moves", "over 40 moves" and "between 20 and 40 moves".
fn parse_length(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? == "between" {
        let lo: u32 = input.key(1)?.parse().ok()?;
        let hi: u32 = input.key(3)?.parse().ok()?;
        if input.key(2)? != "and" || !matches!(input.key(4)?, "moves" | "move") || lo > hi {
            return None;
        }
        return Some((5, Filter::MovesBetween(lo, hi)));
    }
    let n: u32 = input.key(1)?.parse().ok()?;
    if !matches!(input.key(2)?, "moves" | "move") {
        return None;
    }
    match input.key(0)? {
        "under" => Some((3, Filter::MovesUnder(n))),
        "over" => Some((3, Filter::MovesOver(n))),
        _ => None,
    }
}

/// "accuracy below 70", "accuracy above 90" and "accuracy between 20 and 60" (a trailing % is
/// fine; 0 to 100).
fn parse_accuracy(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? != "accuracy" {
        return None;
    }
    if input.key(1)? == "between" {
        let number = |i: usize| -> Option<f64> {
            let v: f64 = input.key(i)?.trim_end_matches('%').parse().ok()?;
            (0.0..=100.0).contains(&v).then_some(v)
        };
        let (lo, hi) = (number(2)?, number(4)?);
        if input.key(3)? != "and" || lo > hi {
            return None;
        }
        return Some((5, Filter::AccuracyBetween(lo, hi)));
    }
    let value: f64 = input.key(2)?.trim_end_matches('%').parse().ok()?;
    if !(0.0..=100.0).contains(&value) {
        return None;
    }
    match input.key(1)? {
        "below" => Some((3, Filter::AccuracyBelow(value))),
        "above" => Some((3, Filter::AccuracyAbove(value))),
        _ => None,
    }
}

/// "rating above 200", "rating below 300", "rating between 100 and 300", and the same with
/// "rival". Above and below leave the number itself out (above 200 starts at 201).
fn parse_rating(input: &Input) -> Option<(usize, Filter)> {
    let rival = match input.key(0)? {
        "rating" => false,
        "rival" => true,
        _ => return None,
    };
    let number = |i: usize| input.key(i)?.parse::<u16>().ok();
    let (used, min, max) = match input.key(1)? {
        "above" => (3, Some(number(2)?.checked_add(1)?), None),
        "below" => (3, None, Some(number(2)?.checked_sub(1)?)),
        "between" => {
            let (lo, hi) = (number(2)?, number(4)?);
            if input.key(3)? != "and" || lo > hi {
                return None;
            }
            (5, Some(lo), Some(hi))
        }
        _ => return None,
    };
    Some((
        used,
        if rival {
            Filter::Rival { min, max }
        } else {
            Filter::MyRating { min, max }
        },
    ))
}

/// "starts with e4 e5 Nf3", also written "starts with 1.e4 e5 2.Nf3": the game's first moves (at
/// most `START_PLIES`). Move numbers are skipped; the words stop at the first one that is not a
/// move.
fn parse_starts_with(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? != "starts" || input.key(1)? != "with" {
        return None;
    }
    let mut moves = Vec::new();
    // the words read so far; the loop index moves on by itself, so a wrong sum below changes the
    // count (a test sees it) and can never make the loop endless (B-208)
    let mut used = 2;
    for at in 2.. {
        if moves.len() >= crate::cards::START_PLIES {
            break;
        }
        let Some(word) = input.typed(at) else { break };
        // "1." and "2..." alone are move numbers
        if !word.is_empty() && word.chars().all(|c| c.is_ascii_digit() || c == '.') {
            used = at + 1;
            continue;
        }
        // "1.e4" is a number glued to a move
        let digits = word.trim_start_matches(|c: char| c.is_ascii_digit());
        // only digits followed by a dot are a number: "0-0" is castling
        let bare = if digits.len() < word.len() && digits.starts_with('.') {
            digits.trim_start_matches('.')
        } else {
            word
        };
        let Some(m) = san_word(bare) else { break };
        moves.push(m);
        used = at + 1;
    }
    (!moves.is_empty()).then_some((used, Filter::StartsWith(moves)))
}

/// "analysed" (or "analyzed") and "not analysed".
fn parse_analysed(input: &Input) -> Option<(usize, Filter)> {
    match (input.key(0)?, input.key(1)) {
        ("analysed" | "analyzed", _) => Some((1, Filter::Analysed(true))),
        ("not", Some("analysed" | "analyzed")) => Some((2, Filter::Analysed(false))),
        _ => None,
    }
}

/// "starred" and "not starred".
fn parse_starred(input: &Input) -> Option<(usize, Filter)> {
    match (input.key(0)?, input.key(1)) {
        ("starred", _) => Some((1, Filter::Starred(true))),
        ("not", Some("starred")) => Some((2, Filter::Starred(false))),
        _ => None,
    }
}

/// "full assist", "coach assist", "light assist", "no assist", "custom assist".
fn parse_assist(input: &Input) -> Option<(usize, Filter)> {
    if input.key(1)? != "assist" {
        return None;
    }
    let level = match input.key(0)? {
        "full" => AssistLevel::Full,
        "coach" => AssistLevel::Coach,
        "light" => AssistLevel::Light,
        "no" => AssistLevel::NoHelp,
        "custom" => AssistLevel::Custom,
        _ => return None,
    };
    Some((2, Filter::Assist(level)))
}

/// "has blunder", "has miss", "has missed mate", "has brilliant", "has missed fork", "has missed
/// pin", "has missed free piece", "has missed back-rank mate".
fn parse_has(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? != "has" {
        return None;
    }
    match (input.key(1)?, input.key(2)) {
        ("blunder", _) => Some((2, Filter::Has(HasKind::Blunder))),
        ("miss", _) => Some((2, Filter::Has(HasKind::Miss))),
        ("brilliant", _) => Some((2, Filter::Has(HasKind::Brilliant))),
        ("missed", Some("mate")) => Some((3, Filter::Has(HasKind::MissedMate))),
        ("missed", Some("fork")) => Some((3, Filter::Has(HasKind::MissedFork))),
        ("missed", Some("pin")) => Some((3, Filter::Has(HasKind::MissedPin))),
        ("missed", Some("free")) if input.key(3) == Some("piece") => {
            Some((4, Filter::Has(HasKind::MissedFreePiece)))
        }
        ("missed", Some("back-rank")) if input.key(3) == Some("mate") => {
            Some((4, Filter::Has(HasKind::MissedBackRankMate)))
        }
        _ => None,
    }
}

/// "opening queen's gambit": a whole family name of the book (up to eight words), as the link of
/// an opening tree writes it. A name that is only the start of a family ("opening queen's") is not
/// read, so the word "opening" alone stays an unknown word.
fn parse_family_is(input: &Input) -> Option<(usize, Filter)> {
    if input.key(0)? != "opening" {
        return None;
    }
    let names = crate::openings::family_names();
    (1..=8).rev().find_map(|n| {
        let phrase = (1..=n)
            .map(|i| input.key(i))
            .collect::<Option<Vec<_>>>()?
            .join(" ");
        names
            .binary_search(&phrase)
            .is_ok()
            .then_some((n + 1, Filter::FamilyIs(phrase)))
    })
}

/// The longest run of words (up to three) that starts an opening family name of the book.
fn parse_family(input: &Input) -> Option<(usize, Filter)> {
    let names = crate::openings::family_names();
    (1..=3).rev().find_map(|n| {
        let phrase = (0..n)
            .map(|i| input.key(i))
            .collect::<Option<Vec<_>>>()?
            .join(" ");
        names
            .iter()
            .any(|f| f.starts_with(&phrase) && boundary(f, phrase.len()))
            .then_some((n, Filter::Family(phrase)))
    })
}

/// True when `name` ends at `len` or the next character is not part of a word, so "sicilian"
/// matches "sicilian defense" but "sic" does not.
fn boundary(name: &str, len: usize) -> bool {
    name.as_bytes()
        .get(len)
        .is_none_or(|b| !b.is_ascii_alphanumeric())
}

fn parse_date(input: &Input) -> Option<(usize, Filter)> {
    let today = input.ctx.today;
    let (used, from, to) = match (input.key(0)?, input.key(1)) {
        ("today", _) => (1, today, today.next_day()?),
        ("this", Some("week")) => {
            let monday =
                today - Duration::days(i64::from(today.weekday().number_days_from_monday()));
            (2, monday, monday + Duration::days(7))
        }
        ("this", Some("year")) => (
            2,
            first_of(today.year(), Month::January)?,
            first_of(today.year() + 1, Month::January)?,
        ),
        ("last", Some(n @ ("7" | "30"))) if input.key(2) == Some("days") => {
            let days: i64 = n.parse().ok()?;
            (3, today - Duration::days(days - 1), today.next_day()?)
        }
        ("between", Some(a)) if input.key(2) == Some("and") => {
            let (from, until) = (parse_iso_date(a)?, parse_iso_date(input.key(3)?)?);
            if from > until {
                return None;
            }
            (4, from, until.next_day()?)
        }
        ("last", Some("month")) => {
            let this = first_of(today.year(), today.month())?;
            let last = this.previous_day()?;
            (2, first_of(last.year(), last.month())?, this)
        }
        ("since", Some(text)) => {
            let from = parse_iso_date(text)?;
            (2, from, today.next_day()?)
        }
        ("in", Some(name)) => {
            let month = month_named(name)?;
            // the most recent such month that has started
            let year = if month as u8 <= today.month() as u8 {
                today.year()
            } else {
                today.year() - 1
            };
            let from = first_of(year, month)?;
            let to = if month == Month::December {
                first_of(year + 1, Month::January)?
            } else {
                first_of(year, month.next())?
            };
            (2, from, to)
        }
        _ => return None,
    };
    let at = |d: Date| {
        d.midnight()
            .assume_offset(input.ctx.offset)
            .unix_timestamp()
    };
    let label = input
        .words
        .iter()
        .take(used)
        .map(|w| w.key.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Some((
        used,
        Filter::Played {
            from: at(from),
            to: at(to),
            label,
        },
    ))
}

fn first_of(year: i32, month: Month) -> Option<Date> {
    Date::from_calendar_date(year, month, 1).ok()
}

/// `YYYY-MM-DD`, and nothing else.
fn parse_iso_date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
}

fn month_named(name: &str) -> Option<Month> {
    [
        ("january", Month::January),
        ("february", Month::February),
        ("march", Month::March),
        ("april", Month::April),
        ("may", Month::May),
        ("june", Month::June),
        ("july", Month::July),
        ("august", Month::August),
        ("september", Month::September),
        ("october", Month::October),
        ("november", Month::November),
        ("december", Month::December),
    ]
    .into_iter()
    .find(|(n, _)| *n == name)
    .map(|(_, m)| m)
}

// ---- Step 10ab: the filter panel's counts ----

/// One value of a facet group: a filter the panel can tick, how many games it would show, and
/// whether the search already has it.
#[derive(Debug, Clone, PartialEq)]
pub struct FacetValue {
    pub filter: Filter,
    /// Games in the view that pass every filter of the OTHER kinds and this one.
    pub count: u32,
    pub selected: bool,
}

/// The range of a number the panel can slide (accuracy, ratings, moves): the lowest and highest
/// value among the games that pass the other kinds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FacetRange {
    pub min: f64,
    pub max: f64,
}

/// One group of the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct FacetGroup {
    pub kind: FilterKind,
    pub values: Vec<FacetValue>,
    pub range: Option<FacetRange>,
}

/// Everything the filter panel shows for one search.
#[derive(Debug, Clone, PartialEq)]
pub struct Facets {
    /// Games that pass every filter (the same number `search_games` reports).
    pub total: u32,
    /// Games in the view, before any filter.
    pub all: u32,
    pub groups: Vec<FacetGroup>,
}

impl SearchQuery {
    /// True when the game is in the view and passes every kind except `skip`: the base of the
    /// counts of the group `skip` (standard facet counting: a group never filters itself).
    fn matches_except(&self, game: &GameCardData, skip: FilterKind) -> bool {
        game.details.origin == self.view
            && self
                .groups()
                .iter()
                .filter(|(kind, _)| *kind != skip)
                .all(|(_, group)| group.iter().any(|f| f.matches(game)))
    }
}

/// The date values the panel offers, from today and the time zone.
fn date_presets(ctx: &SearchContext) -> Vec<Filter> {
    let at = |d: Date| d.midnight().assume_offset(ctx.offset).unix_timestamp();
    let tomorrow = ctx.today.next_day().unwrap_or(ctx.today);
    let year_start =
        Date::from_calendar_date(ctx.today.year(), Month::January, 1).unwrap_or(ctx.today);
    vec![
        Filter::Played {
            from: at(ctx.today - Duration::days(6)),
            to: at(tomorrow),
            label: "last 7 days".to_owned(),
        },
        Filter::Played {
            from: at(ctx.today - Duration::days(29)),
            to: at(tomorrow),
            label: "last 30 days".to_owned(),
        },
        Filter::Played {
            from: at(year_start),
            // the same range the word "this year" reads: the whole calendar year
            to: at(first_of(ctx.today.year() + 1, Month::January).unwrap_or(tomorrow)),
            label: "this year".to_owned(),
        },
    ]
}

/// The counts behind the filter panel: for every group, each value with the number of games it
/// would show given the filters of the other kinds. `cards` are all the games of the view (the
/// caller loads them with an empty search). Pure: the stores share it, and a contract test
/// checks it against `search_games` for every value.
pub fn facets(cards: &[GameCardData], query: &SearchQuery, ctx: &SearchContext) -> Facets {
    let in_view: Vec<&GameCardData> = cards
        .iter()
        .filter(|c| c.details.origin == query.view)
        .collect();
    let total =
        u32::try_from(in_view.iter().filter(|c| query.matches(c)).count()).unwrap_or(u32::MAX);
    let study = query.view == Origin::Study;
    let selected = |f: &Filter| query.filters.contains(f);
    let mut groups = Vec::new();
    // a group of fixed values
    let fixed = |kind: FilterKind, candidates: Vec<Filter>| -> FacetGroup {
        let base: Vec<&&GameCardData> = in_view
            .iter()
            .filter(|c| query.matches_except(c, kind))
            .collect();
        let values = candidates
            .into_iter()
            .map(|filter| FacetValue {
                count: u32::try_from(base.iter().filter(|c| filter.matches(c)).count())
                    .unwrap_or(u32::MAX),
                selected: selected(&filter),
                filter,
            })
            .collect();
        FacetGroup {
            kind,
            values,
            range: None,
        }
    };
    groups.push(fixed(
        FilterKind::Result,
        if study {
            vec![
                Filter::Result(ResultWord::WhiteWon),
                Filter::Result(ResultWord::BlackWon),
                Filter::Result(ResultWord::Drawn),
            ]
        } else {
            vec![
                Filter::Result(ResultWord::Won),
                Filter::Result(ResultWord::Lost),
                Filter::Result(ResultWord::Drawn),
            ]
        },
    ));
    if !study {
        groups.push(fixed(
            FilterKind::Colour,
            vec![Filter::Colour(Color::White), Filter::Colour(Color::Black)],
        ));
    }
    groups.push(fixed(
        FilterKind::Speed,
        [
            Speed::Bullet,
            Speed::Blitz,
            Speed::Rapid,
            Speed::Classical,
            Speed::Daily,
            Speed::Unlimited,
        ]
        .into_iter()
        .map(Filter::Speed)
        .collect(),
    ));
    // opening families: every family of the games that pass the other kinds, most games first
    {
        let base: Vec<&&GameCardData> = in_view
            .iter()
            .filter(|c| query.matches_except(c, FilterKind::Family))
            .collect();
        let mut names: Vec<String> = base
            .iter()
            .filter_map(|c| c.details.opening_family.as_deref())
            .map(str::to_ascii_lowercase)
            .collect();
        names.sort();
        names.dedup();
        // a value already in the search stays on the list even when no game passes the rest
        for f in &query.filters {
            if let Filter::Family(name) = f
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
        let mut values: Vec<FacetValue> = names
            .into_iter()
            .map(|name| {
                let filter = Filter::Family(name);
                FacetValue {
                    count: u32::try_from(base.iter().filter(|c| filter.matches(c)).count())
                        .unwrap_or(u32::MAX),
                    selected: selected(&filter),
                    filter,
                }
            })
            .collect();
        values.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.filter.describe().cmp(&b.filter.describe()))
        });
        groups.push(FacetGroup {
            kind: FilterKind::Family,
            values,
            range: None,
        });
    }
    groups.push(fixed(
        FilterKind::Ending,
        [
            Termination::Checkmate,
            Termination::Resignation,
            Termination::Time,
            Termination::Stalemate,
            Termination::Abandoned,
        ]
        .into_iter()
        .map(Filter::Ending)
        .collect(),
    ));
    groups.push(fixed(FilterKind::Date, date_presets(ctx)));
    // ranges: the lowest and highest value among the games that pass the other kinds
    let range = |kind: FilterKind, value: &dyn Fn(&GameCardData) -> Vec<f64>| -> FacetGroup {
        let nums: Vec<f64> = in_view
            .iter()
            .filter(|c| query.matches_except(c, kind))
            .flat_map(|c| value(c))
            .collect();
        let lo = nums.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        FacetGroup {
            kind,
            values: Vec::new(),
            range: (!nums.is_empty()).then_some(FacetRange { min: lo, max: hi }),
        }
    };
    groups.push(range(FilterKind::Accuracy, &|c| accuracies(c).collect()));
    if !study {
        groups.push(range(FilterKind::Rating, &|c| {
            my_elo(c).map(f64::from).into_iter().collect()
        }));
        groups.push(range(FilterKind::Rival, &|c| {
            rival_elo(c).map(f64::from).into_iter().collect()
        }));
    }
    groups.push(range(FilterKind::Length, &|c| {
        vec![f64::from(c.ply_count.div_ceil(2))]
    }));
    groups.push(fixed(
        FilterKind::Analysed,
        vec![Filter::Analysed(true), Filter::Analysed(false)],
    ));
    groups.push(fixed(
        FilterKind::Starred,
        vec![Filter::Starred(true), Filter::Starred(false)],
    ));
    groups.push(fixed(
        FilterKind::Has,
        HasKind::ALL.into_iter().map(Filter::Has).collect(),
    ));
    // only games against the engine have a level
    if query.view == Origin::Engine {
        groups.push(fixed(
            FilterKind::Assist,
            AssistLevel::ALL.into_iter().map(Filter::Assist).collect(),
        ));
    }
    Facets {
        total,
        all: u32::try_from(in_view.len()).unwrap_or(u32::MAX),
        groups,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10_b4_15_vs_engine_takes_exactly_its_two_words() {
        let query = parse("won blitz as white vs engine italian rapid", &ctx());
        assert_eq!(query.view, Origin::Engine);
        let alone = parse("won blitz as white italian rapid", &ctx());
        assert_eq!(query.filters, alone.filters);
        assert_eq!(query.unknown, alone.unknown);
    }
    // the `time` macros feature is not enabled in this workspace, so the tests use small helpers
    macro_rules! date {
        ($y:literal - $m:literal - $d:literal) => {
            Date::from_calendar_date($y, Month::try_from($m as u8).unwrap(), $d).unwrap()
        };
    }
    macro_rules! offset {
        (UTC) => {
            UtcOffset::UTC
        };
        (+ $h:literal : $m:literal) => {
            UtcOffset::from_hms($h, $m, 0).unwrap()
        };
    }

    fn ctx() -> SearchContext {
        // Wednesday 2026-11-18, in UTC
        SearchContext {
            today: date!(2026 - 11 - 18),
            offset: offset!(UTC),
        }
    }

    /// B-208: "starts with" reads each word it uses: the move numbers and the moves.
    #[test]
    fn b208_starts_with_counts_every_word_it_reads() {
        let c = ctx();
        let q = parse("starts with 1. e4 e5 2. Nf3 lost", &c);
        assert_eq!(q.unknown, Vec::<String>::new());
        // "starts with" 2, "1." 1, e4, e5, "2." 1, Nf3, plus "lost"
        assert_eq!(q.understood_words, 8);
        match &q.filters[0] {
            Filter::StartsWith(moves) => assert_eq!(moves, &["e4", "e5", "Nf3"]),
            other => panic!("{other:?}"),
        }
        // a move number as the last word is read too (only it depends on the sum after a number)
        let q = parse("starts with e4 e5 2.", &c);
        assert_eq!((q.understood_words, q.unknown.len()), (5, 0));
        // a number glued to the move, and a word that stops the list
        let q = parse("starts with 1.e4 c5 flibber", &c);
        assert_eq!(q.understood_words, 4);
        assert_eq!(q.unknown, ["flibber"]);
    }

    fn day(d: Date) -> i64 {
        d.midnight().assume_utc().unix_timestamp()
    }

    /// The filters with the typed label of every date cleared, so a test can compare the range.
    fn bare(filters: Vec<Filter>) -> Vec<Filter> {
        filters
            .into_iter()
            .map(|f| match f {
                Filter::Played { from, to, .. } => Filter::Played {
                    from,
                    to,
                    label: String::new(),
                },
                other => other,
            })
            .collect()
    }

    #[test]
    fn a_date_keeps_the_words_typed_for_its_chip() {
        let q = parse("Last Month", &ctx());
        assert_eq!(q.filters[0].describe(), "last month");
        assert_eq!(
            parse("since 2026-10-01", &ctx()).filters[0].describe(),
            "since 2026-10-01"
        );
    }

    /// A game of `plies` half-moves whose side `my` scored these accuracies (white, black).
    fn card(plies: u32, my: Option<Color>, accuracy: (Option<f64>, Option<f64>)) -> GameCardData {
        GameCardData {
            starred: false,
            assist: None,
            from: None,
            id: crate::model::GameId(1),
            source: crate::model::SourceName::Lichess,
            source_id: "x".into(),
            played_at: time::OffsetDateTime::from_unix_timestamp(1_000).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: my,
            result: crate::model::GameResult::WhiteWins,
            time_control: crate::model::TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: crate::details::GameDetails::default(),
            ply_count: plies,
            last_ply: None,
            start: Vec::new(),
            analysis_version: 2,
            stats: Some(crate::cards::GameStats {
                white_accuracy: accuracy.0,
                black_accuracy: accuracy.1,
                white_counts: [0; 10],
                black_counts: [0; 10],
                white_has: 0,
                black_has: 0,
                rules_version: crate::cards::RULES_VERSION,
            }),
            pgn_date: None,
        }
    }

    #[test]
    fn s10i_mutants_length_words_are_exclusive_at_the_limit() {
        // 80 plies = 40 full moves; 81 plies = 41 (a half move counts as a move)
        let forty = card(80, Some(Color::White), (None, None));
        assert!(!Filter::MovesOver(40).matches(&forty));
        assert!(!Filter::MovesUnder(40).matches(&forty));
        assert!(Filter::MovesOver(39).matches(&forty));
        assert!(Filter::MovesUnder(41).matches(&forty));
        let forty_one = card(81, Some(Color::White), (None, None));
        assert!(Filter::MovesOver(40).matches(&forty_one));
        assert!(!Filter::MovesUnder(41).matches(&forty_one));
    }

    #[test]
    fn s10i_mutants_accuracy_words_are_exclusive_at_the_limit() {
        let g = card(40, Some(Color::White), (Some(70.0), Some(10.0)));
        assert!(!Filter::AccuracyBelow(70.0).matches(&g));
        assert!(!Filter::AccuracyAbove(70.0).matches(&g));
        assert!(Filter::AccuracyBelow(70.5).matches(&g));
        assert!(Filter::AccuracyAbove(69.5).matches(&g));
        // only my side counts: Black's 10 does not make "below 50" true for a White player
        assert!(!Filter::AccuracyBelow(50.0).matches(&g));
        // a study game reads both sides
        let study = card(40, None, (Some(70.0), Some(10.0)));
        assert!(Filter::AccuracyBelow(50.0).matches(&study));
    }

    #[test]
    fn s10i_mutants_a_date_range_includes_its_start_and_excludes_its_end() {
        let g = card(40, None, (None, None)); // played at 1000
        let at = |from, to| Filter::Played {
            from,
            to,
            label: String::new(),
        };
        assert!(at(1_000, 1_001).matches(&g));
        assert!(!at(1_000, 1_000).matches(&g));
        assert!(!at(1_001, 2_000).matches(&g));
    }

    #[test]
    fn s10i_mutants_view_words_are_read_whole_and_leave_nothing_behind() {
        for (text, view) in [
            ("study games", Origin::Study),
            ("my games", Origin::Own),
            ("study", Origin::Study),
            ("engine games", Origin::Engine),
            ("vs engine", Origin::Engine),
            ("engine", Origin::Engine),
        ] {
            let q = parse(text, &ctx());
            assert_eq!(q.view, view, "{text}");
            assert!(q.unknown.is_empty(), "{text} left {:?}", q.unknown);
            assert!(q.filters.is_empty(), "{text}");
            assert_eq!(q.understood_words, text.split(' ').count(), "{text}");
        }
        // the last view word wins, and words after it are still read
        let q = parse("study games lost my games", &ctx());
        assert_eq!(q.view, Origin::Own);
        assert_eq!(q.filters, vec![Filter::Result(ResultWord::Lost)]);
        assert!(q.unknown.is_empty());
    }

    #[test]
    fn s10i_mutants_white_won_is_two_words_in_my_games() {
        let q = parse("white won", &ctx());
        assert_eq!(
            q.filters,
            vec![
                Filter::Colour(Color::White),
                Filter::Result(ResultWord::Won)
            ]
        );
        assert_eq!(q.understood_words, 2);
    }

    #[test]
    fn s10i_mutants_black_won_is_two_words_in_my_games_and_one_in_study() {
        let q = parse("black won", &ctx());
        assert_eq!(
            q.filters,
            vec![
                Filter::Colour(Color::Black),
                Filter::Result(ResultWord::Won)
            ]
        );
        let study = parse("study black won", &ctx());
        assert_eq!(study.filters, vec![Filter::Result(ResultWord::BlackWon)]);
        assert_eq!(study.understood_words, 3);
    }

    #[test]
    fn s10i_mutants_a_phrase_after_other_words_is_skipped_whole() {
        // a phrase of 2 words at word 1, and one of 3 words at word 1: the next word read must be
        // the one after the phrase, not a word inside it
        for text in [
            "lost this week",
            "lost under 25 moves",
            "blitz lost since 2026-10-01",
            "won black this week",
        ] {
            let q = parse(text, &ctx());
            assert!(q.unknown.is_empty(), "{text} left {:?}", q.unknown);
            assert_eq!(q.understood_words, text.split(' ').count(), "{text}");
        }
        assert_eq!(parse("lost this week", &ctx()).filters.len(), 2);
        assert_eq!(parse("lost under 25 moves", &ctx()).filters.len(), 2);
    }

    #[test]
    fn s10i_mutants_a_family_must_end_at_a_word() {
        let q = parse("sic", &ctx());
        assert!(q.filters.is_empty(), "{:?}", q.filters);
        assert_eq!(q.unknown, vec!["sic".to_owned()]);
        assert_eq!(parse("sicilian", &ctx()).filters.len(), 1);
    }

    fn one(text: &str) -> Vec<Filter> {
        let q = parse(text, &ctx());
        assert!(q.unknown.is_empty(), "{text:?} left {:?}", q.unknown);
        q.filters
    }

    #[test]
    fn result_words() {
        assert_eq!(one("won"), vec![Filter::Result(ResultWord::Won)]);
        assert_eq!(one("lost"), vec![Filter::Result(ResultWord::Lost)]);
        assert_eq!(one("drawn"), vec![Filter::Result(ResultWord::Drawn)]);
        assert_eq!(one("draw"), vec![Filter::Result(ResultWord::Drawn)]);
    }

    #[test]
    fn white_won_is_a_result_only_in_study_games() {
        let q = parse("study white won", &ctx());
        assert_eq!(q.view, Origin::Study);
        assert_eq!(q.filters, vec![Filter::Result(ResultWord::WhiteWon)]);
        let q = parse("study black won", &ctx());
        assert_eq!(q.filters, vec![Filter::Result(ResultWord::BlackWon)]);
        // in my games "white won" is two words: I played White, and I won
        let q = parse("white won", &ctx());
        assert_eq!(
            q.filters,
            vec![
                Filter::Colour(Color::White),
                Filter::Result(ResultWord::Won)
            ]
        );
    }

    #[test]
    fn colour_words() {
        assert_eq!(one("white"), vec![Filter::Colour(Color::White)]);
        assert_eq!(one("BLACK"), vec![Filter::Colour(Color::Black)]);
    }

    #[test]
    fn speed_words() {
        for (word, speed) in [
            ("bullet", Speed::Bullet),
            ("blitz", Speed::Blitz),
            ("rapid", Speed::Rapid),
            ("classical", Speed::Classical),
            ("daily", Speed::Daily),
        ] {
            assert_eq!(one(word), vec![Filter::Speed(speed)]);
        }
    }

    #[test]
    fn opening_family_by_name_or_first_word_in_any_case() {
        assert_eq!(one("sicilian"), vec![Filter::Family("sicilian".into())]);
        assert_eq!(one("Caro-Kann"), vec![Filter::Family("caro-kann".into())]);
        assert_eq!(
            one("Queen's Gambit"),
            vec![Filter::Family("queen's gambit".into())]
        );
        // a curly apostrophe is the same letter
        assert_eq!(
            one("queen\u{2019}s gambit"),
            vec![Filter::Family("queen's gambit".into())]
        );
    }

    #[test]
    fn opponent_needs_a_name() {
        assert_eq!(one("vs Magnus"), vec![Filter::Opponent("magnus".into())]);
        let q = parse("vs", &ctx());
        assert!(q.filters.is_empty());
        assert_eq!(q.unknown, vec!["vs"]);
        // another search word is not a name
        let q = parse("vs lost", &ctx());
        assert_eq!(q.unknown, vec!["vs"]);
        assert_eq!(q.filters, vec![Filter::Result(ResultWord::Lost)]);
    }

    #[test]
    fn length_words() {
        assert_eq!(one("under 25 moves"), vec![Filter::MovesUnder(25)]);
        assert_eq!(one("over 40 moves"), vec![Filter::MovesOver(40)]);
        let q = parse("under many moves", &ctx());
        assert_eq!(q.unknown, vec!["under", "many", "moves"]);
    }

    #[test]
    fn accuracy_words() {
        assert_eq!(one("accuracy below 70"), vec![Filter::AccuracyBelow(70.0)]);
        assert_eq!(one("accuracy above 90%"), vec![Filter::AccuracyAbove(90.0)]);
        assert_eq!(
            one("accuracy below 72.5"),
            vec![Filter::AccuracyBelow(72.5)]
        );
        // 150 is not a percentage
        assert_eq!(parse("accuracy below 150", &ctx()).filters, vec![]);
    }

    #[test]
    fn ending_words() {
        assert_eq!(
            one("resigned"),
            vec![Filter::Ending(Termination::Resignation)]
        );
        assert_eq!(one("on time"), vec![Filter::Ending(Termination::Time)]);
        assert_eq!(
            one("checkmate"),
            vec![Filter::Ending(Termination::Checkmate)]
        );
        assert_eq!(
            one("stalemate"),
            vec![Filter::Ending(Termination::Stalemate)]
        );
        assert_eq!(
            one("abandoned"),
            vec![Filter::Ending(Termination::Abandoned)]
        );
    }

    #[test]
    fn date_words_follow_today() {
        let played = |from: Date, to: Date| {
            vec![Filter::Played {
                from: day(from),
                to: day(to),
                label: String::new(),
            }]
        };
        assert_eq!(
            bare(one("today")),
            played(date!(2026 - 11 - 18), date!(2026 - 11 - 19))
        );
        // the week starts on Monday: 2026-11-16
        assert_eq!(
            bare(one("this week")),
            played(date!(2026 - 11 - 16), date!(2026 - 11 - 23))
        );
        assert_eq!(
            bare(one("last month")),
            played(date!(2026 - 10 - 1), date!(2026 - 11 - 1))
        );
        assert_eq!(
            bare(one("this year")),
            played(date!(2026 - 1 - 1), date!(2027 - 1 - 1))
        );
        assert_eq!(
            bare(one("since 2026-10-01")),
            played(date!(2026 - 10 - 1), date!(2026 - 11 - 19))
        );
        // the most recent October that has started
        assert_eq!(
            bare(one("in October")),
            played(date!(2026 - 10 - 1), date!(2026 - 11 - 1))
        );
        // December has not come yet this year: it is last year's
        assert_eq!(
            bare(one("in december")),
            played(date!(2025 - 12 - 1), date!(2026 - 1 - 1))
        );
    }

    #[test]
    fn last_month_in_january_is_december() {
        let c = SearchContext {
            today: date!(2026 - 1 - 10),
            offset: offset!(UTC),
        };
        assert_eq!(
            bare(parse("last month", &c).filters),
            vec![Filter::Played {
                from: day(date!(2025 - 12 - 1)),
                to: day(date!(2026 - 1 - 1)),
                label: String::new()
            }]
        );
    }

    #[test]
    fn dates_use_the_users_time_zone() {
        let c = SearchContext {
            today: date!(2026 - 11 - 18),
            offset: offset!(+5:30),
        };
        let f = bare(parse("today", &c).filters);
        // midnight in +05:30 is 18:30 UTC the day before
        assert_eq!(
            f,
            vec![Filter::Played {
                from: day(date!(2026 - 11 - 18)) - 5 * 3600 - 1800,
                to: day(date!(2026 - 11 - 19)) - 5 * 3600 - 1800,
                label: String::new()
            }]
        );
    }

    #[test]
    fn a_bad_date_is_not_understood() {
        let q = parse("since yesterday", &ctx());
        assert_eq!(q.unknown, vec!["since", "yesterday"]);
        let q = parse("since 2026-13-45", &ctx());
        assert_eq!(q.unknown, vec!["since", "2026-13-45"]);
    }

    #[test]
    fn view_words() {
        assert_eq!(parse("", &ctx()).view, Origin::Own);
        assert_eq!(parse("study games", &ctx()).view, Origin::Study);
        assert_eq!(parse("study", &ctx()).view, Origin::Study);
        assert_eq!(parse("my games", &ctx()).view, Origin::Own);
        assert!(parse("study games", &ctx()).filters.is_empty());
    }

    #[test]
    fn mixed_words_unknown_words_keep_their_order_and_case() {
        let q = parse("Blah lost black Foo rapid sicilian", &ctx());
        assert_eq!(q.unknown, vec!["Blah", "Foo"]);
        assert_eq!(
            q.filters,
            vec![
                Filter::Result(ResultWord::Lost),
                Filter::Colour(Color::Black),
                Filter::Speed(Speed::Rapid),
                Filter::Family("sicilian".into()),
            ]
        );
    }

    #[test]
    fn counts_understood_words() {
        let q = parse("study lost on time blah", &ctx());
        assert_eq!(q.understood_words, 4);
        assert_eq!(q.unknown, vec!["blah"]);
    }

    use proptest::prelude::*;

    proptest! {
        // proptest builds many random inputs and shrinks a failing one to a small case
        #[test]
        fn parsing_never_panics_and_never_loses_a_word(
            words in proptest::collection::vec(
                prop_oneof![
                    Just("lost".to_owned()), Just("vs".to_owned()), Just("under".to_owned()),
                    Just("25".to_owned()), Just("moves".to_owned()), Just("accuracy".to_owned()),
                    Just("below".to_owned()), Just("on".to_owned()), Just("time".to_owned()),
                    Just("study".to_owned()), Just("this".to_owned()), Just("week".to_owned()),
                    Just("queen's".to_owned()), Just("gambit".to_owned()), Just("since".to_owned()),
                    Just("2026-10-01".to_owned()), Just("in".to_owned()), Just("my".to_owned()),
                    "\\PC{0,8}",
                ],
                0..12,
            )
        ) {
            let tokens: Vec<String> = words
                .iter()
                .flat_map(|w| w.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
                .collect();
            let q = parse(&words.join(" "), &ctx());
            prop_assert_eq!(q.understood_words + q.unknown.len(), tokens.len());
            // the words left over are some of the typed words, in the order typed
            let mut at = 0;
            for u in &q.unknown {
                let found = tokens[at..].iter().position(|t| t == u);
                prop_assert!(found.is_some(), "{u:?} is not in the text, in order");
                at += found.unwrap_or(0) + 1;
            }
        }
    }

    #[test]
    fn an_empty_search_is_everything() {
        let q = parse("   ", &ctx());
        assert!(q.filters.is_empty() && q.unknown.is_empty());
        assert_eq!(q.view, Origin::Own);
    }

    // ---- Step 10ab ----

    fn ctx_fixed() -> SearchContext {
        SearchContext {
            today: Date::from_calendar_date(2026, Month::November, 23).unwrap(),
            offset: UtcOffset::UTC,
        }
    }

    fn filters_of(text: &str) -> Vec<Filter> {
        let q = parse(text, &ctx_fixed());
        assert!(q.unknown.is_empty(), "{text:?} left {:?}", q.unknown);
        q.filters
    }

    #[test]
    fn s10ab_1_the_new_words_are_read() {
        assert_eq!(
            filters_of("rating above 200"),
            vec![Filter::MyRating {
                min: Some(201),
                max: None
            }]
        );
        assert_eq!(
            filters_of("rating below 300"),
            vec![Filter::MyRating {
                min: None,
                max: Some(299)
            }]
        );
        assert_eq!(
            filters_of("rival between 100 and 300"),
            vec![Filter::Rival {
                min: Some(100),
                max: Some(300)
            }]
        );
        assert_eq!(filters_of("analysed"), vec![Filter::Analysed(true)]);
        assert_eq!(filters_of("analyzed"), vec![Filter::Analysed(true)]);
        assert_eq!(filters_of("not analysed"), vec![Filter::Analysed(false)]);
        // Step 10br: a star is one more word, with any other
        assert_eq!(filters_of("starred"), vec![Filter::Starred(true)]);
        assert_eq!(filters_of("not starred"), vec![Filter::Starred(false)]);
        assert_eq!(
            filters_of("Starred lost"),
            vec![Filter::Starred(true), Filter::Result(ResultWord::Lost)]
        );
        assert_eq!(
            filters_of("has blunder"),
            vec![Filter::Has(HasKind::Blunder)]
        );
        assert_eq!(
            filters_of("has missed mate"),
            vec![Filter::Has(HasKind::MissedMate)]
        );
        assert_eq!(
            filters_of("accuracy between 20 and 60"),
            vec![Filter::AccuracyBetween(20.0, 60.0)]
        );
        assert_eq!(
            filters_of("between 20 and 40 moves"),
            vec![Filter::MovesBetween(20, 40)]
        );
        // the whole text is understood: "has miss" is not "has" and "miss"
        let q = parse("lost has miss rating above 200", &ctx_fixed());
        assert_eq!(q.filters.len(), 3);
        assert_eq!(q.understood_words, 6);
    }

    #[test]
    fn s10o_8_the_four_missed_theme_words_parse_and_read_back() {
        for (text, kind) in [
            ("has missed fork", HasKind::MissedFork),
            ("has missed pin", HasKind::MissedPin),
            ("has missed free piece", HasKind::MissedFreePiece),
            ("has missed back-rank mate", HasKind::MissedBackRankMate),
        ] {
            let q = parse(text, &ctx_fixed());
            assert_eq!(q.filters, vec![Filter::Has(kind)], "{text}");
            assert!(q.unknown.is_empty(), "{text}");
            assert_eq!(Filter::Has(kind).describe(), text);
        }
        // "has missed" with nothing after it, or a word that is no theme, is not understood
        assert!(parse("has missed", &ctx_fixed()).filters.is_empty());
        assert!(parse("has missed skewer", &ctx_fixed()).filters.is_empty());
        // the label in the Has a box, and one game with the bit
        assert_eq!(
            Filter::Has(HasKind::MissedFreePiece).label(),
            "Missed free piece"
        );
    }

    #[test]
    fn s10ab_2_bad_numbers_and_half_phrases_are_not_understood() {
        for text in [
            "rating above",
            "rating above x",
            "rating above 65535",
            "rating between 300 and 100",
            "rating between 100",
            "rival sideways 5",
            "has",
            "has nonsense",
            "not",
            "accuracy between 60 and 20",
            "accuracy between 20 and 160",
            "between 40 and 20 moves",
            "between 2026-13-45 and 2026-14-01",
            "between 2026-11-20 and 2026-11-01",
        ] {
            let q = parse(text, &ctx_fixed());
            assert!(
                !q.unknown.is_empty(),
                "{text:?} should leave something not understood"
            );
            // nothing is lost either way
            assert_eq!(
                q.understood_words + q.unknown.len(),
                text.split_whitespace().count(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn s10ab_3_date_phrases() {
        let day = |y, m: Month, d| {
            Date::from_calendar_date(y, m, d)
                .unwrap()
                .midnight()
                .assume_offset(UtcOffset::UTC)
                .unix_timestamp()
        };
        assert_eq!(
            filters_of("last 7 days"),
            vec![Filter::Played {
                from: day(2026, Month::November, 17),
                to: day(2026, Month::November, 24),
                label: "last 7 days".into()
            }]
        );
        assert_eq!(
            filters_of("between 2026-11-01 and 2026-11-10"),
            vec![Filter::Played {
                from: day(2026, Month::November, 1),
                to: day(2026, Month::November, 11),
                label: "between 2026-11-01 and 2026-11-10".into()
            }]
        );
        // "last 8 days" is not a phrase
        assert!(!parse("last 8 days", &ctx_fixed()).unknown.is_empty());
    }

    #[test]
    fn s10ab_4_every_value_the_panel_offers_parses_back_to_itself() {
        let ctx = ctx_fixed();
        for view in ["", "study"] {
            let query = parse(view, &ctx);
            let f = facets(&[], &query, &ctx);
            let mut offered = 0;
            for group in &f.groups {
                for value in &group.values {
                    let word = value.filter.word().expect("a value has words");
                    let text = format!("{view} {word}");
                    let parsed = parse(text.trim(), &ctx);
                    assert!(parsed.unknown.is_empty(), "{text:?} not understood");
                    assert_eq!(parsed.filters, vec![value.filter.clone()], "{text:?}");
                    offered += 1;
                }
            }
            assert!(
                offered >= 20,
                "the panel offers {offered} values in view {view:?}"
            );
        }
    }

    /// S10bj-5: two games of the same length stand newest first, whichever way the sort runs.
    #[test]
    fn s10bj_5_games_of_one_length_stand_newest_first() {
        let long = |id: i64, plies: u32| GameCardData {
            id: crate::model::GameId(id),
            ..card(plies, None, (None, None))
        };
        let order = |sort: Sort| {
            let mut games = [long(1, 40), long(2, 90), long(3, 40), long(4, 2)];
            games.sort_by(|a, b| sort.compare(a, b));
            games.map(|g| g.id.0)
        };
        assert_eq!(order(Sort::Longest), [2, 3, 1, 4]);
        assert_eq!(order(Sort::Shortest), [4, 3, 1, 2]);
    }

    #[test]
    fn s10ab_5_sort_keys_round_trip_and_an_unknown_key_is_newest() {
        for sort in Sort::ALL {
            assert_eq!(Sort::from_key(sort.key()), sort);
        }
        assert_eq!(Sort::from_key("sideways"), Sort::Newest);
        assert_eq!(Sort::from_key("longest"), Sort::Longest);
        assert_eq!(Sort::from_key("shortest"), Sort::Shortest);
        assert_eq!(Sort::from_key(""), Sort::Newest);
    }

    #[test]
    fn s10ab_6_describe_says_each_new_filter_in_words() {
        assert_eq!(
            Filter::MyRating {
                min: Some(201),
                max: None
            }
            .describe(),
            "your rating 201 or more"
        );
        assert_eq!(
            Filter::Rival {
                min: Some(100),
                max: Some(300)
            }
            .describe(),
            "rival rating 100 to 300"
        );
        assert_eq!(
            Filter::Has(HasKind::MissedMate).describe(),
            "has missed mate"
        );
        assert_eq!(Filter::Analysed(false).describe(), "not analysed");
    }

    #[test]
    fn s10ab_mutants_group_keys_and_titles_are_each_their_own() {
        let kinds = [
            (FilterKind::Result, "result", "Result"),
            (FilterKind::Colour, "colour", "You played"),
            (FilterKind::Family, "opening", "Opening"),
            (FilterKind::Speed, "speed", "Speed"),
            (FilterKind::Opponent, "opponent", "Opponent"),
            (FilterKind::Length, "moves", "Moves"),
            (FilterKind::Accuracy, "accuracy", "Accuracy"),
            (FilterKind::Ending, "ending", "How it ended"),
            (FilterKind::Date, "date", "Date"),
            (FilterKind::Rating, "rating", "Your rating"),
            (FilterKind::Rival, "rival", "Rival rating"),
            (FilterKind::Analysed, "analysed", "Analysed"),
            (FilterKind::Starred, "starred", "Starred"),
            (FilterKind::Has, "has", "Has a"),
            (FilterKind::Assist, "assist", "Assist"),
        ];
        for (kind, key, title) in kinds {
            assert_eq!((kind.key(), kind.title()), (key, title));
        }
    }

    #[test]
    fn s10ab_mutants_bounds_are_the_ends_of_each_range_with_the_ends_included() {
        let b = |f: Filter| f.bounds();
        assert_eq!(b(Filter::AccuracyAbove(20.0)), Some((Some(20.0), None)));
        assert_eq!(b(Filter::AccuracyBelow(60.0)), Some((None, Some(60.0))));
        assert_eq!(
            b(Filter::AccuracyBetween(20.0, 60.0)),
            Some((Some(20.0), Some(60.0)))
        );
        // "over 40 moves" starts at 41 and "under 25 moves" ends at 24
        assert_eq!(b(Filter::MovesOver(40)), Some((Some(41.0), None)));
        assert_eq!(b(Filter::MovesUnder(25)), Some((None, Some(24.0))));
        assert_eq!(
            b(Filter::MovesBetween(20, 40)),
            Some((Some(20.0), Some(40.0)))
        );
        assert_eq!(
            b(Filter::MyRating {
                min: Some(100),
                max: Some(300)
            }),
            Some((Some(100.0), Some(300.0)))
        );
        assert_eq!(
            b(Filter::Rival {
                min: None,
                max: Some(300)
            }),
            Some((None, Some(300.0)))
        );
        assert_eq!(b(Filter::Analysed(true)), None);
        assert_eq!(b(Filter::Speed(Speed::Blitz)), None);
    }

    #[test]
    fn s10ab_mutants_labels_read_as_the_panel_shows_them() {
        assert_eq!(Filter::Result(ResultWord::Lost).label(), "Lost");
        assert_eq!(Filter::Result(ResultWord::WhiteWon).label(), "White won");
        assert_eq!(Filter::Colour(Color::Black).label(), "Black");
        // an opening: every word starts with a capital, after a space or a hyphen
        assert_eq!(
            Filter::Family("queen's gambit declined".into()).label(),
            "Queen's Gambit Declined"
        );
        assert_eq!(
            Filter::Family("caro-kann defense".into()).label(),
            "Caro-Kann Defense"
        );
        assert_eq!(Filter::Ending(Termination::Resignation).label(), "Resigned");
        assert_eq!(Filter::Ending(Termination::Time).label(), "On time");
        assert_eq!(Filter::Analysed(false).label(), "Not analysed");
        assert_eq!(Filter::Has(HasKind::MissedMate).label(), "Missed mate");
        assert_eq!(Filter::Speed(Speed::Rapid).label(), "Rapid");
        // a range has no word of its own when both ends are open
        assert_eq!(
            Filter::MyRating {
                min: None,
                max: None
            }
            .word(),
            None
        );
    }

    #[test]
    fn s10ab_mutants_rating_words_count_the_ends_included() {
        assert_eq!(
            Filter::MyRating {
                min: Some(201),
                max: None
            }
            .word()
            .as_deref(),
            Some("rating above 200")
        );
        assert_eq!(
            Filter::MyRating {
                min: None,
                max: Some(299)
            }
            .word()
            .as_deref(),
            Some("rating below 300")
        );
        assert_eq!(
            Filter::Rival {
                min: Some(100),
                max: Some(300)
            }
            .word()
            .as_deref(),
            Some("rival between 100 and 300")
        );
        assert_eq!(
            Filter::Rival {
                min: Some(0),
                max: None
            }
            .word(),
            None
        );
        assert_eq!(
            Filter::Rival {
                min: None,
                max: Some(u16::MAX)
            }
            .word(),
            None
        );
    }

    fn card_with_has(white_has: u8, black_has: u8, mine: Option<Color>) -> GameCardData {
        let mut c = card(10, mine, (Some(50.0), Some(50.0)));
        c.stats = Some(crate::cards::GameStats {
            white_accuracy: Some(50.0),
            black_accuracy: Some(50.0),
            white_counts: [0; 10],
            black_counts: [0; 10],
            white_has,
            black_has,
            rules_version: crate::cards::RULES_VERSION,
        });
        c
    }

    #[test]
    fn s10ab_mutants_has_matches_only_the_kind_asked_for_on_the_right_side() {
        let blunder = HasKind::Blunder.bit();
        let miss = HasKind::Miss.bit();
        // my side is White with a blunder: "has blunder" matches, "has miss" does not
        let g = card_with_has(blunder, miss, Some(Color::White));
        assert!(Filter::Has(HasKind::Blunder).matches(&g));
        assert!(
            !Filter::Has(HasKind::Miss).matches(&g),
            "the opponent's miss is not mine"
        );
        assert!(!Filter::Has(HasKind::Brilliant).matches(&g));
        // a study game: either side counts
        let study = card_with_has(blunder, miss, None);
        assert!(Filter::Has(HasKind::Blunder).matches(&study));
        assert!(Filter::Has(HasKind::Miss).matches(&study));
        assert!(!Filter::Has(HasKind::MissedMate).matches(&study));
        // no stats, no match
        let mut bare = card_with_has(blunder, 0, Some(Color::White));
        bare.stats = None;
        assert!(!Filter::Has(HasKind::Blunder).matches(&bare));
    }

    #[test]
    fn s10ab_mutants_a_range_may_be_one_value_but_not_upside_down() {
        let one = |text: &str| {
            let q = parse(text, &ctx_fixed());
            (q.filters.len(), q.unknown.len())
        };
        assert_eq!(one("between 30 and 30 moves"), (1, 0));
        assert_eq!(one("accuracy between 50 and 50"), (1, 0));
        assert_eq!(one("rating between 100 and 100"), (1, 0));
        assert_eq!(one("between 2026-11-10 and 2026-11-10"), (1, 0));
        assert_eq!(one("between 31 and 30 moves").0, 0);
        assert_eq!(one("accuracy between 51 and 50").0, 0);
        assert_eq!(one("rating between 101 and 100").0, 0);
        assert_eq!(one("between 2026-11-11 and 2026-11-10").0, 0);
    }

    #[test]
    fn s10o_8_a_game_matches_a_missed_theme_by_its_own_sides_bit_and_the_box_counts_it() {
        let mine = card_with_has(
            HasKind::MissedFork.bit(),
            HasKind::MissedPin.bit(),
            Some(Color::White),
        );
        assert!(Filter::Has(HasKind::MissedFork).matches(&mine));
        // the opponent's missed pin is not the user's
        assert!(!Filter::Has(HasKind::MissedPin).matches(&mine));
        assert!(!Filter::Has(HasKind::MissedBackRankMate).matches(&mine));
        // a study game counts either side's
        let study = card_with_has(
            HasKind::MissedFreePiece.bit(),
            HasKind::MissedPin.bit(),
            None,
        );
        assert!(Filter::Has(HasKind::MissedFreePiece).matches(&study));
        assert!(Filter::Has(HasKind::MissedPin).matches(&study));
        // the Has a box lists all eight words, in the order of the list
        let ctx = ctx_fixed();
        let words: Vec<String> = facets(&[mine], &parse("", &ctx), &ctx)
            .groups
            .iter()
            .filter(|g| g.kind == FilterKind::Has)
            .flat_map(|g| g.values.iter().map(|v| v.filter.describe()))
            .collect();
        assert_eq!(words.len(), 8, "{words:?}");
        assert!(words.contains(&"has missed fork".to_owned()));
        assert!(words.contains(&"has missed back-rank mate".to_owned()));
    }

    #[test]
    fn s10ab_mutants_study_has_no_colour_or_rating_groups_and_my_games_do() {
        let ctx = ctx_fixed();
        let kinds = |text: &str| -> Vec<FilterKind> {
            facets(&[], &parse(text, &ctx), &ctx)
                .groups
                .iter()
                .map(|g| g.kind)
                .collect()
        };
        let own = kinds("");
        let study = kinds("study");
        for kind in [FilterKind::Colour, FilterKind::Rating, FilterKind::Rival] {
            assert!(own.contains(&kind), "my games have {kind:?}");
            assert!(!study.contains(&kind), "study games have no {kind:?}");
        }
        for kind in [
            FilterKind::Result,
            FilterKind::Speed,
            FilterKind::Accuracy,
            FilterKind::Length,
            FilterKind::Has,
        ] {
            assert!(
                own.contains(&kind) && study.contains(&kind),
                "{kind:?} in both views"
            );
        }
    }

    #[test]
    fn s10ab_mutants_a_study_game_matches_when_both_sides_have_the_same_kind() {
        let blunder = HasKind::Blunder.bit();
        let both = card_with_has(blunder, blunder, None);
        assert!(Filter::Has(HasKind::Blunder).matches(&both));
        let one = card_with_has(0, blunder, None);
        assert!(Filter::Has(HasKind::Blunder).matches(&one));
        assert!(!Filter::Has(HasKind::Blunder).matches(&card_with_has(0, 0, None)));
    }

    #[test]
    fn s10ab_mutants_date_phrases_need_their_own_words() {
        for text in [
            "last 7 weeks",
            "last 30 minutes",
            "last 7",
            "between 2026-11-01 or 2026-11-10",
            "between 2026-11-01",
        ] {
            let q = parse(text, &ctx_fixed());
            assert!(!q.unknown.is_empty(), "{text:?} must not read as a date");
        }
        assert!(parse("last 30 days", &ctx_fixed()).unknown.is_empty());
    }

    #[test]
    fn s10ab_mutants_a_value_already_in_the_search_stays_on_the_list() {
        let ctx = ctx_fixed();
        let query = parse("sicilian", &ctx);
        let f = facets(&[], &query, &ctx);
        let family = f
            .groups
            .iter()
            .find(|g| g.kind == FilterKind::Family)
            .expect("a group");
        assert_eq!(family.values.len(), 1);
        assert!(family.values[0].selected);
        assert_eq!(family.values[0].count, 0);
    }

    #[test]
    fn s10af_10_the_assist_words_filter_engine_games_and_the_panel_counts_them() {
        let ctx = ctx_fixed();
        let words = [
            ("full assist", AssistLevel::Full),
            ("coach assist", AssistLevel::Coach),
            ("light assist", AssistLevel::Light),
            ("no assist", AssistLevel::NoHelp),
            ("custom assist", AssistLevel::Custom),
        ];
        for (text, level) in words {
            let q = parse(text, &ctx);
            assert_eq!(q.filters, vec![Filter::Assist(level)], "{text}");
            assert!(q.unknown.is_empty());
            let f = Filter::Assist(level);
            assert_eq!(
                (f.word().as_deref(), f.describe().as_str()),
                (Some(text), text)
            );
        }
        assert_eq!(Filter::Assist(AssistLevel::NoHelp).label(), "No assist");
        // one word alone is not a level
        assert_eq!(parse("assist", &ctx).unknown, vec!["assist".to_owned()]);
        assert_eq!(parse("some assist", &ctx).unknown.len(), 2);
        let mut coach = card(10, Some(Color::White), (None, None));
        coach.details.origin = Origin::Engine;
        coach.assist = Some(AssistLevel::Coach);
        let mut none = coach.clone();
        none.assist = Some(AssistLevel::NoHelp);
        let mine = card(10, Some(Color::White), (None, None));
        assert!(Filter::Assist(AssistLevel::Coach).matches(&coach));
        assert!(!Filter::Assist(AssistLevel::Coach).matches(&none));
        assert!(!Filter::Assist(AssistLevel::Coach).matches(&mine));
        let cards = [coach, none, mine];
        let query = parse("engine games no assist", &ctx);
        assert_eq!(query.view, Origin::Engine);
        let groups = facets(&cards, &query, &ctx).groups;
        let assist = groups
            .iter()
            .find(|g| g.kind == FilterKind::Assist)
            .expect("the Assist group");
        assert_eq!(
            assist
                .values
                .iter()
                .map(|v| (v.count, v.selected))
                .collect::<Vec<_>>(),
            vec![(0, false), (1, false), (0, false), (1, true), (0, false)]
        );
        // My games have no such group
        let own = facets(&cards, &parse("", &ctx), &ctx);
        assert!(own.groups.iter().all(|g| g.kind != FilterKind::Assist));
    }

    #[test]
    fn s10p_4_starts_with_parses_prints_and_matches() {
        let ctx = SearchContext {
            today: Date::from_calendar_date(2026, Month::December, 9).unwrap(),
            offset: time::UtcOffset::UTC,
        };
        let one = |t: &str| parse(t, &ctx).filters;
        let moves = |m: &[&str]| Filter::StartsWith(m.iter().map(|s| (*s).to_owned()).collect());
        // plain, numbered, glued numbers, check marks, lowercase pieces and castling
        assert_eq!(
            one("starts with e4 e5 Nf3"),
            vec![moves(&["e4", "e5", "Nf3"])]
        );
        assert_eq!(
            one("starts with 1.e4 e5 2.Nf3"),
            vec![moves(&["e4", "e5", "Nf3"])]
        );
        assert_eq!(
            one("starts with 1. e4 e5 2. nf3+"),
            vec![moves(&["e4", "e5", "Nf3"])]
        );
        assert_eq!(
            one("starts with e4 e5 bc4 0-0"),
            vec![moves(&["e4", "e5", "Bc4", "O-O"])]
        );
        assert_eq!(
            one("starts with e4 d5 exd5"),
            vec![moves(&["e4", "d5", "exd5"])]
        );
        // it stops at the first word that is not a move, and the rest is read as usual
        assert_eq!(
            one("starts with e4 e5 won"),
            vec![moves(&["e4", "e5"]), Filter::Result(ResultWord::Won)]
        );
        // not moves: no words, a pawn written as UCI, a made-up word
        let none = parse("starts with", &ctx);
        assert!(none.filters.is_empty());
        assert!(parse("starts with e2e4", &ctx).filters.is_empty());
        assert!(parse("starts with hello", &ctx).filters.is_empty());
        // more than 20 moves: the first 20 are the filter, the rest are left over
        let long = format!("starts with {}", vec!["e4"; 22].join(" "));
        let q = parse(&long, &ctx);
        assert!(matches!(&q.filters[..], [Filter::StartsWith(m)] if m.len() == 20));
        // printing, the chip and the words that parse back
        let f = moves(&["e4", "e5", "Nf3"]);
        assert_eq!(f.label(), "Starts with 1.e4 e5 2.Nf3");
        assert_eq!(f.describe(), "starts with 1.e4 e5 2.Nf3");
        assert_eq!(f.word().as_deref(), Some("starts with e4 e5 Nf3"));
        assert_eq!(one(&f.word().unwrap()), vec![f.clone()]);
        assert_eq!(f.kind(), FilterKind::Start);
        assert_eq!(
            numbered(&[
                "e4".into(),
                "c5".into(),
                "Nf3".into(),
                "d6".into(),
                "d4".into()
            ]),
            "1.e4 c5 2.Nf3 d6 3.d4"
        );
        // matching: the card's SAN may carry a check mark; fewer moves than asked never matches
        let mut c = card(6, None, (None, None));
        c.start = ["e4", "e5", "Nf3", "Nc6", "Bb5+", "a6"]
            .map(String::from)
            .to_vec();
        assert!(moves(&["e4", "e5", "Nf3"]).matches(&c));
        assert!(moves(&["e4", "e5", "Nf3", "Nc6", "Bb5"]).matches(&c));
        assert!(!moves(&["e4", "e5", "Nc3"]).matches(&c));
        assert!(!moves(&["e4", "e5", "Nf3", "Nc6", "Bb5", "a6", "Ba4"]).matches(&c));
        assert!(!Filter::StartsWith(Vec::new()).matches(&c));
    }

    #[test]
    fn s10p_4_opening_names_a_whole_family_and_no_other() {
        let ctx = SearchContext {
            today: Date::from_calendar_date(2026, Month::December, 9).unwrap(),
            offset: time::UtcOffset::UTC,
        };
        let one = |t: &str| parse(t, &ctx);
        let is = Filter::FamilyIs("queen's gambit".into());
        assert_eq!(one("opening queen's gambit").filters, vec![is.clone()]);
        assert_eq!(
            one("opening Queen\u{2019}s Gambit Declined white").filters,
            vec![
                Filter::FamilyIs("queen's gambit declined".into()),
                Filter::Colour(Color::White)
            ]
        );
        // a name that is only the start of a family is not a family; "opening" stays unknown
        let half = one("opening queen's");
        assert_eq!(half.filters, vec![Filter::Family("queen's".into())]);
        assert_eq!(half.unknown, vec!["opening".to_owned()]);
        assert_eq!(one("opening").unknown, vec!["opening".to_owned()]);
        // printing, and the words that parse back
        assert_eq!(is.word().as_deref(), Some("opening queen's gambit"));
        assert_eq!(is.label(), "Queen's Gambit");
        assert_eq!(one(&is.word().unwrap()).filters, vec![is.clone()]);
        assert_eq!(is.kind(), FilterKind::Family);
        // matching: the prefix word still finds the longer name, the exact one does not
        let mut c = card(2, None, (None, None));
        c.details.opening_family = Some("Queen's Gambit Declined".into());
        assert!(Filter::Family("queen's gambit".into()).matches(&c));
        assert!(!is.matches(&c));
        assert!(Filter::FamilyIs("queen's gambit declined".into()).matches(&c));
    }

    /// Mutants (Batch 6 checkpoint): the move words that are read and the ones that are not.
    #[test]
    fn s10p_mut_san_words_castling_promotion_and_squares() {
        for w in ["O-O-O", "o-o-o", "0-0-0", "0-0-0+"] {
            assert_eq!(san_word(w).as_deref(), Some("O-O-O"), "{w}");
        }
        for w in ["O-O", "o-o", "0-0"] {
            assert_eq!(san_word(w).as_deref(), Some("O-O"), "{w}");
        }
        // a pawn may promote to a piece, a piece move cannot, and a king is not a promotion
        assert!(san_word("e8=Q").is_some());
        assert_eq!(san_word("e8=K"), None);
        assert_eq!(san_word("Nf3=Q"), None);
        assert_eq!(san_word("nf3").as_deref(), Some("Nf3"));
        // the square must be a file a to h and a rank 1 to 8
        for w in ["e9", "e0", "i4", "z4", "Ne9", "Ni4"] {
            assert_eq!(san_word(w), None, "{w}");
        }
        assert_eq!(san_word("a1").as_deref(), Some("a1"));
        assert_eq!(san_word("h8").as_deref(), Some("h8"));
    }

    #[test]
    fn s10p_mut_starts_with_needs_both_words_and_a_number_needs_its_digits() {
        let ctx = ctx_fixed();
        let none = |t: &str| {
            assert!(
                !parse(t, &ctx)
                    .filters
                    .iter()
                    .any(|f| matches!(f, Filter::StartsWith(_))),
                "{t}"
            );
        };
        none("starts e4 e5");
        none("with e4 e5");
        none("starts with .e4");
        assert_eq!(
            filters_of("starts with 0-0-0"),
            vec![Filter::StartsWith(vec!["O-O-O".to_owned()])]
        );
    }

    #[test]
    fn s10o_mut_has_missed_free_and_back_rank_need_their_last_word() {
        let ctx = ctx_fixed();
        for t in ["has missed free", "has missed back-rank"] {
            let q = parse(t, &ctx);
            assert!(
                !q.filters.iter().any(|f| matches!(f, Filter::Has(_))),
                "{t}: {:?}",
                q.filters
            );
        }
        assert_eq!(
            filters_of("has missed free piece"),
            vec![Filter::Has(HasKind::MissedFreePiece)]
        );
    }

    #[test]
    fn s10p_mut_a_family_of_two_words_is_read_whole() {
        assert_eq!(
            filters_of("opening scandinavian defense"),
            vec![Filter::FamilyIs("scandinavian defense".to_owned())]
        );
    }
}
