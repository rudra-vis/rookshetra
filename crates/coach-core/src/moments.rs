//! Moment search (Step 10ar): "where I lost huge due to wrong castle" finds his moves, not his
//! games. Pure: the rows are the weakness profile's (`profile::ProfileGame`, his own analysed
//! games with the stored facts of his own moves), so every word means exactly what its profile
//! group counts, and the stores read nothing new.
//!
//! The words come from one table (`vocabulary`); a word prints back as the text that parses to
//! the same filter (`MomentFilter::word`). Filters of one kind are OR, different kinds are AND
//! (the 10h rule). Words that carry no meaning ("where", "my", "due", "to", "wrong" ...) are
//! skipped and shown as skipped; words no rule knows are shown back as unknown. Nothing is
//! dropped silently.

use crate::details::Speed;
use crate::grades::Grade;
use crate::model::{Color, GameId, GameResult, Page};
use crate::movefacts::{MistakeReason, MoveKinds, Phase, Piece};
use crate::profile::{
    Castle, ClockBucket, LOST_AT, NEVER_CASTLED_MOVES, ProfileGame, ProfileMove, WON_AT,
};
use crate::themes;
use time::OffsetDateTime;

/// Words that mean nothing to the search; they are read and shown as skipped.
pub const FILLER: [&str; 13] = [
    "where", "i", "my", "me", "due", "to", "wrong", "the", "a", "an", "in", "with", "when",
];

/// Which of the games a word is about, and with it how words combine (same kind OR, else AND).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MomentKind {
    /// castle, capture, check, promotion
    Move,
    Piece,
    Grade,
    /// small, medium, big, huge, swing above N
    Size,
    /// winning, better, even, worse, losing: before the move
    Stood,
    Reason,
    /// missed fork, missed mate in 2 ...
    Theme,
    Phase,
    Clock,
    TurningPoint,
    /// never castled, was winning, was lost, castled kingside, castled queenside
    Story,
    Result,
    Speed,
    Colour,
    Family,
}

impl MomentKind {
    pub fn key(self) -> &'static str {
        match self {
            MomentKind::Move => "move",
            MomentKind::Piece => "piece",
            MomentKind::Grade => "grade",
            MomentKind::Size => "size",
            MomentKind::Stood => "stood",
            MomentKind::Reason => "reason",
            MomentKind::Theme => "theme",
            MomentKind::Phase => "phase",
            MomentKind::Clock => "clock",
            MomentKind::TurningPoint => "turning",
            MomentKind::Story => "story",
            MomentKind::Result => "result",
            MomentKind::Speed => "speed",
            MomentKind::Colour => "colour",
            MomentKind::Family => "family",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            MomentKind::Move => "Kind of move",
            MomentKind::Piece => "Piece moved",
            MomentKind::Grade => "Grade",
            MomentKind::Size => "Size",
            MomentKind::Stood => "Where you stood",
            MomentKind::Reason => "Why it went wrong",
            MomentKind::Theme => "What you missed",
            MomentKind::Phase => "Phase",
            MomentKind::Clock => "Time left",
            MomentKind::TurningPoint => "Turning point",
            MomentKind::Story => "The game",
            MomentKind::Result => "Result",
            MomentKind::Speed => "Speed",
            MomentKind::Colour => "Colour",
            MomentKind::Family => "Opening",
        }
    }

    /// The kinds the filter panel counts (the others are typed). The turning point is one yes or no
    /// about a move, like a capture or a check, so it stands with those (Step 10bj).
    pub const PANEL: [MomentKind; 12] = [
        MomentKind::Reason,
        MomentKind::Theme,
        MomentKind::Grade,
        MomentKind::Size,
        MomentKind::Stood,
        MomentKind::Phase,
        MomentKind::Clock,
        MomentKind::Piece,
        MomentKind::Move,
        MomentKind::Story,
        MomentKind::Result,
        MomentKind::Speed,
    ];
}

/// A game-level story word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Story {
    /// 15 or more of his moves and none of them castles (the profile's rule).
    NeverCastled,
    /// His win chance was 90% or more at one of his turns.
    WasWinning,
    /// ... 10% or less at one of his turns.
    WasLost,
    CastledKingside,
    CastledQueenside,
}

impl Story {
    pub const ALL: [Story; 5] = [
        Story::NeverCastled,
        Story::WasWinning,
        Story::WasLost,
        Story::CastledKingside,
        Story::CastledQueenside,
    ];

    /// True when the game has the story.
    pub fn holds(self, game: &ProfileGame) -> bool {
        match self {
            Story::NeverCastled => {
                u32::try_from(game.moves.len()).unwrap_or(u32::MAX) >= NEVER_CASTLED_MOVES
                    && game.castled().is_none()
            }
            Story::WasWinning => !game.moves.is_empty() && game.best_chance() >= WON_AT,
            Story::WasLost => !game.moves.is_empty() && game.worst_chance() <= LOST_AT,
            Story::CastledKingside => game.castled() == Some(Castle::Kingside),
            Story::CastledQueenside => game.castled() == Some(Castle::Queenside),
        }
    }
}

/// How many win-chance points a move gave up, in words (Step 10bj). Under 5 there is no word: the
/// grades call such a move good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    Small,
    Medium,
    Big,
    Huge,
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Small, Size::Medium, Size::Big, Size::Huge];

    pub fn of(cost: f64) -> Option<Size> {
        match cost {
            c if c >= 40.0 => Some(Size::Huge),
            c if c >= 20.0 => Some(Size::Big),
            c if c >= 10.0 => Some(Size::Medium),
            c if c >= 5.0 => Some(Size::Small),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Big => "big",
            Size::Huge => "huge",
        }
    }

    /// The points it stands for, for the panel: "5 to 10 points".
    pub fn note(self) -> &'static str {
        match self {
            Size::Small => "5 to 10 points",
            Size::Medium => "10 to 20",
            Size::Big => "20 to 40",
            Size::Huge => "40 or more",
        }
    }
}

/// Where the person stood before the move (Step 10bj), with the borders of the words on the card
/// (`plain::level`): 3 pawns is winning or losing, 1 pawn is better or worse, the rest is even.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stood {
    Winning,
    Better,
    Even,
    Worse,
    Losing,
}

impl Stood {
    pub const ALL: [Stood; 5] = [
        Stood::Winning,
        Stood::Better,
        Stood::Even,
        Stood::Worse,
        Stood::Losing,
    ];

    pub fn of(chance_before: f64) -> Stood {
        // a chance is kept as it was computed; the other side's is 100 less it, so allow for the last digit
        let from = |cp: f64| chance_before >= crate::winchance::win_chance_cp(cp) - 1e-9;
        let down_to = |cp: f64| chance_before <= crate::winchance::win_chance_cp(cp) + 1e-9;
        if from(300.0) {
            Stood::Winning
        } else if from(100.0) {
            Stood::Better
        } else if down_to(-300.0) {
            Stood::Losing
        } else if down_to(-100.0) {
            Stood::Worse
        } else {
            Stood::Even
        }
    }

    /// What the word stands for, for the panel, in the engine's pawns.
    pub fn note(self) -> &'static str {
        match self {
            Stood::Winning => "3+ pawns up",
            Stood::Better => "1 to 3 up",
            Stood::Even => "within 1 pawn",
            Stood::Worse => "1 to 3 down",
            Stood::Losing => "3+ pawns down",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Stood::Winning => "winning",
            Stood::Better => "better",
            Stood::Even => "even",
            Stood::Worse => "worse",
            Stood::Losing => "losing",
        }
    }
}

/// How a game ended for him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Won,
    Lost,
    Drawn,
}

/// One understood word.
#[derive(Debug, Clone, PartialEq)]
pub enum MomentFilter {
    /// The move captures, gives check, castles or promotes (one bit of `MoveKinds`).
    Move(MoveKinds),
    Piece(Piece),
    Grade(Grade),
    /// The points it gave up, in four sizes.
    Size(Size),
    /// The move gave up more than this many win-chance points.
    SwingAbove(u32),
    /// Where he stood before the move.
    Stood(Stood),
    /// The reason of a weak move; `None` is a turning point that was not a weak move.
    Reason(Option<MistakeReason>),
    /// A weak move after which the better line held this theme bit (`themes`).
    Theme(u8),
    Phase(Phase),
    Clock(ClockBucket),
    TurningPoint,
    Story(Story),
    Result(Outcome),
    Speed(Speed),
    Colour(Color),
    /// A lowercase prefix of the opening family.
    Family(String),
}

impl MomentFilter {
    pub fn kind(&self) -> MomentKind {
        match self {
            MomentFilter::Move(_) => MomentKind::Move,
            MomentFilter::Piece(_) => MomentKind::Piece,
            MomentFilter::Grade(_) => MomentKind::Grade,
            MomentFilter::Size(_) | MomentFilter::SwingAbove(_) => MomentKind::Size,
            MomentFilter::Stood(_) => MomentKind::Stood,
            MomentFilter::Reason(_) => MomentKind::Reason,
            MomentFilter::Theme(_) => MomentKind::Theme,
            MomentFilter::Phase(_) => MomentKind::Phase,
            MomentFilter::Clock(_) => MomentKind::Clock,
            MomentFilter::TurningPoint => MomentKind::TurningPoint,
            MomentFilter::Story(_) => MomentKind::Story,
            MomentFilter::Result(_) => MomentKind::Result,
            MomentFilter::Speed(_) => MomentKind::Speed,
            MomentFilter::Colour(_) => MomentKind::Colour,
            MomentFilter::Family(_) => MomentKind::Family,
        }
    }

    /// What a word that needs it stands for, shown small beside it in the panel (Step 10bj).
    pub fn note(&self) -> Option<&'static str> {
        match self {
            MomentFilter::Size(s) => Some(s.note()),
            MomentFilter::Stood(s) => Some(s.note()),
            _ => None,
        }
    }

    /// The words that parse back to this filter.
    pub fn word(&self) -> String {
        match self {
            MomentFilter::Move(k) => MoveKinds::NAMED_WORDS
                .iter()
                .find(|(bit, _)| bit == k)
                .map_or("move", |(_, w)| w)
                .to_owned(),
            MomentFilter::Piece(p) => p.name().to_owned(),
            MomentFilter::Grade(g) => g.name().to_owned(),
            MomentFilter::Size(s) => s.word().to_owned(),
            MomentFilter::Stood(s) => s.word().to_owned(),
            MomentFilter::SwingAbove(n) => format!("swing above {n}"),
            MomentFilter::Reason(Some(r)) => reason_word(*r).to_owned(),
            MomentFilter::Reason(None) => "not weak".to_owned(),
            MomentFilter::Theme(bit) => theme_word(*bit).to_owned(),
            MomentFilter::Phase(p) => p.name().to_owned(),
            MomentFilter::Clock(b) => format!("clock {}", b.words()),
            MomentFilter::TurningPoint => "turning point".to_owned(),
            MomentFilter::Story(s) => story_word(*s).to_owned(),
            MomentFilter::Result(Outcome::Won) => "won".to_owned(),
            MomentFilter::Result(Outcome::Lost) => "lost".to_owned(),
            MomentFilter::Result(Outcome::Drawn) => "drawn".to_owned(),
            MomentFilter::Speed(s) => s.as_str().to_owned(),
            MomentFilter::Colour(Color::White) => "as white".to_owned(),
            MomentFilter::Colour(Color::Black) => "as black".to_owned(),
            MomentFilter::Family(f) => format!("opening {f}"),
        }
    }

    /// True when the move, in its game, is what the word says.
    pub fn matches(&self, game: &ProfileGame, m: &ProfileMove) -> bool {
        match self {
            MomentFilter::Move(k) => m.facts.kinds.has(*k),
            MomentFilter::Piece(p) => m.facts.piece == *p,
            MomentFilter::Grade(g) => m.grade == Some(*g),
            MomentFilter::Size(s) => Size::of(m.cost()) == Some(*s),
            MomentFilter::Stood(s) => Stood::of(m.chance_before) == *s,
            MomentFilter::SwingAbove(n) => m.cost() > f64::from(*n),
            MomentFilter::Reason(r) => {
                m.facts.reason == *r && (r.is_some() || m.facts.turning_point)
            }
            MomentFilter::Theme(bit) => m.weak() && m.facts.themes & bit != 0,
            MomentFilter::Phase(p) => m.facts.phase == *p,
            MomentFilter::Clock(b) => m.facts.clock_share.map(ClockBucket::of) == Some(*b),
            MomentFilter::TurningPoint => m.facts.turning_point,
            MomentFilter::Story(s) => s.holds(game),
            MomentFilter::Result(o) => match o {
                Outcome::Won => game.won(),
                Outcome::Lost => game.lost(),
                Outcome::Drawn => game.drawn(),
            },
            MomentFilter::Speed(s) => game.speed == *s,
            MomentFilter::Colour(c) => game.color == *c,
            MomentFilter::Family(prefix) => game
                .family
                .as_deref()
                .is_some_and(|f| f.to_lowercase().starts_with(prefix.as_str())),
        }
    }
}

fn reason_word(r: MistakeReason) -> &'static str {
    match r {
        MistakeReason::MissedMate => "missed mate",
        MistakeReason::GreedyCapture => "greedy capture",
        MistakeReason::HungPiece => "hung piece",
        MistakeReason::IgnoredThreat => "ignored threat",
        MistakeReason::MissedOnlyMove => "only move",
        MistakeReason::MissedWin => "missed win",
        MistakeReason::TimeTrouble => "time trouble",
        MistakeReason::Silly => "silly",
        MistakeReason::Other => "other mistake",
    }
}

fn theme_word(bit: u8) -> &'static str {
    match bit {
        themes::FORK => "missed fork",
        themes::PIN => "missed pin",
        themes::HANGING_PIECE => "missed free piece",
        themes::BACK_RANK_MATE => "missed back-rank mate",
        themes::MATE_IN_1 => "missed mate in 1",
        themes::MATE_IN_2 => "missed mate in 2",
        themes::MATE_IN_3 => "missed mate in 3",
        _ => "missed mate in 4",
    }
}

fn story_word(s: Story) -> &'static str {
    match s {
        Story::NeverCastled => "never castled",
        Story::WasWinning => "was winning",
        Story::WasLost => "was lost",
        Story::CastledKingside => "castled kingside",
        Story::CastledQueenside => "castled queenside",
    }
}

/// Every word with a fixed text, in the order the panel shows them. (`swing above N` and
/// `opening <family>` take a value, so they are not here.)
pub fn vocabulary() -> Vec<MomentFilter> {
    let mut out = Vec::new();
    out.extend(MistakeReason::ALL.map(|r| MomentFilter::Reason(Some(r))));
    out.push(MomentFilter::Reason(None));
    out.extend(
        [
            themes::FORK,
            themes::PIN,
            themes::HANGING_PIECE,
            themes::BACK_RANK_MATE,
            themes::MATE_IN_1,
            themes::MATE_IN_2,
            themes::MATE_IN_3,
            themes::MATE_IN_4_OR_MORE,
        ]
        .map(MomentFilter::Theme),
    );
    out.extend(Grade::ALL.map(MomentFilter::Grade));
    out.extend(Size::ALL.map(MomentFilter::Size));
    out.extend(Stood::ALL.map(MomentFilter::Stood));
    out.extend(Phase::ALL.map(MomentFilter::Phase));
    out.extend(ClockBucket::ALL.map(MomentFilter::Clock));
    out.extend(Piece::ALL.map(MomentFilter::Piece));
    out.extend(MoveKinds::NAMED_WORDS.map(|(k, _)| MomentFilter::Move(k)));
    out.push(MomentFilter::TurningPoint);
    out.extend(Story::ALL.map(MomentFilter::Story));
    out.extend([Outcome::Won, Outcome::Lost, Outcome::Drawn].map(MomentFilter::Result));
    out.extend(
        [
            Speed::Bullet,
            Speed::Blitz,
            Speed::Rapid,
            Speed::Classical,
            Speed::Daily,
        ]
        .map(MomentFilter::Speed),
    );
    out.extend([Color::White, Color::Black].map(MomentFilter::Colour));
    out
}

/// Other spellings that read as the same word.
fn aliases() -> Vec<(&'static str, MomentFilter)> {
    vec![
        ("draw", MomentFilter::Result(Outcome::Drawn)),
        (
            "missed mate in 4 or more",
            MomentFilter::Theme(themes::MATE_IN_4_OR_MORE),
        ),
        (
            "missed back rank mate",
            MomentFilter::Theme(themes::BACK_RANK_MATE),
        ),
        (
            "silly move",
            MomentFilter::Reason(Some(MistakeReason::Silly)),
        ),
        ("hung", MomentFilter::Reason(Some(MistakeReason::HungPiece))),
        (
            "only moves",
            MomentFilter::Reason(Some(MistakeReason::MissedOnlyMove)),
        ),
        (
            "missed only move",
            MomentFilter::Reason(Some(MistakeReason::MissedOnlyMove)),
        ),
    ]
}

/// What a typed search says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MomentQuery {
    pub filters: Vec<MomentFilter>,
    /// Words (as typed) that mean nothing and were left out: shown, never silent.
    pub skipped: Vec<String>,
    /// Words (as typed) no rule knows.
    pub unknown: Vec<String>,
}

impl MomentQuery {
    /// The filters grouped by kind, kinds in the order they first appear.
    pub fn groups(&self) -> Vec<(MomentKind, Vec<&MomentFilter>)> {
        let mut groups: Vec<(MomentKind, Vec<&MomentFilter>)> = Vec::new();
        for f in &self.filters {
            match groups.iter_mut().find(|(k, _)| *k == f.kind()) {
                Some((_, list)) => list.push(f),
                None => groups.push((f.kind(), vec![f])),
            }
        }
        groups
    }

    /// True when the move is what every kind of word in the query says (one of each kind's).
    pub fn matches(&self, game: &ProfileGame, m: &ProfileMove) -> bool {
        self.groups()
            .iter()
            .all(|(_, group)| group.iter().any(|f| f.matches(game, m)))
    }

    /// The text that parses back to the same filters.
    pub fn text(&self) -> String {
        self.filters
            .iter()
            .map(MomentFilter::word)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The same query with the words of `kind` replaced by `value` (for the panel's counts).
    pub fn with_only(&self, value: &MomentFilter) -> MomentQuery {
        let kind = value.kind();
        let mut filters: Vec<MomentFilter> = self
            .filters
            .iter()
            .filter(|f| f.kind() != kind)
            .cloned()
            .collect();
        filters.push(value.clone());
        MomentQuery {
            filters,
            ..MomentQuery::default()
        }
    }
}

/// One word of the text, as typed and lowercased with plain apostrophes.
struct Token {
    typed: String,
    /// Lowercase, with a plural read as its singular when only the singular is a word.
    key: String,
    /// Lowercase as typed (an opening family keeps its own spelling).
    raw: String,
}

/// "blunders" as "blunder", "misses" as "miss", "inaccuracies" as "inaccuracy": the plural a word
/// of the vocabulary has no entry for, when its singular does.
fn singular(key: &str, words: &std::collections::HashSet<&str>) -> String {
    if words.contains(key) {
        return key.to_owned();
    }
    let candidates = [
        key.strip_suffix("ies").map(|stem| format!("{stem}y")),
        key.strip_suffix("es").map(str::to_owned),
        key.strip_suffix('s').map(str::to_owned),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|c| words.contains(c.as_str()))
        .unwrap_or_else(|| key.to_owned())
}

/// The phrase table: each text with its filter, longest first so "missed mate in 2" wins over
/// "missed mate".
fn phrases() -> Vec<(Vec<String>, MomentFilter)> {
    let mut table: Vec<(Vec<String>, MomentFilter)> = vocabulary()
        .into_iter()
        .map(|f| (split(&f.word()), f))
        .collect();
    table.extend(aliases().into_iter().map(|(w, f)| (split(w), f)));
    table.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
    table
}

fn split(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn phrase_at(
    table: &[(Vec<String>, MomentFilter)],
    tokens: &[Token],
    i: usize,
) -> Option<(usize, MomentFilter)> {
    table.iter().find_map(|(words, filter)| {
        let fits = i + words.len() <= tokens.len()
            && words.iter().zip(&tokens[i..]).all(|(w, t)| *w == t.key);
        fits.then(|| (words.len(), filter.clone()))
    })
}

/// "swing above 30": the words and the whole number after them.
fn swing_at(tokens: &[Token], i: usize) -> Option<(usize, MomentFilter)> {
    let number = |t: Option<&Token>| t.and_then(|t| t.key.parse::<u32>().ok());
    (tokens.get(i)?.key == "swing" && tokens.get(i + 1)?.key == "above")
        .then(|| number(tokens.get(i + 2)).map(|n| (3, MomentFilter::SwingAbove(n))))
        .flatten()
}

/// Reads a typed sentence.
pub fn parse(text: &str) -> MomentQuery {
    let table = phrases();
    let words: std::collections::HashSet<&str> = table
        .iter()
        .flat_map(|(w, _)| w.iter().map(String::as_str))
        .collect();
    let tokens: Vec<Token> = text
        .split_whitespace()
        .map(|w| {
            let raw = w.replace('\u{2019}', "'").to_lowercase();
            Token {
                typed: w.to_owned(),
                key: singular(&raw, &words),
                raw,
            }
        })
        .collect();
    // the words of an opening family are read as typed: "kings gambit" is not the piece "king"
    let exact: Vec<Token> = tokens
        .iter()
        .map(|t| Token {
            typed: t.typed.clone(),
            key: t.raw.clone(),
            raw: t.raw.clone(),
        })
        .collect();
    let known = |i: usize| {
        phrase_at(&table, &exact, i).is_some()
            || swing_at(&exact, i).is_some()
            || FILLER.contains(&exact[i].key.as_str())
    };
    let mut query = MomentQuery::default();
    let mut i = 0;
    while i < tokens.len() {
        // "opening" alone is the phase; "opening sicilian" is an opening family: the words
        // after it that nothing else reads
        if tokens[i].key == "opening" && i + 1 < tokens.len() && !known(i + 1) {
            let mut j = i + 1;
            let mut family = Vec::new();
            while j < tokens.len() && !known(j) {
                family.push(tokens[j].raw.clone());
                j += 1;
            }
            query.filters.push(MomentFilter::Family(family.join(" ")));
            i = j;
            continue;
        }
        if let Some((used, filter)) = phrase_at(&table, &tokens, i).or_else(|| swing_at(&tokens, i))
        {
            query.filters.push(filter);
            i += used;
        } else if FILLER.contains(&tokens[i].key.as_str()) {
            query.skipped.push(tokens[i].typed.clone());
            i += 1;
        } else {
            query.unknown.push(tokens[i].typed.clone());
            i += 1;
        }
    }
    query
}

/// One found move.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    pub game: GameId,
    pub played_at: OffsetDateTime,
    pub color: Color,
    pub result: GameResult,
    pub ply: u32,
    pub san: String,
    pub grade: Option<Grade>,
    pub reason: Option<MistakeReason>,
    pub turning_point: bool,
    /// Win-chance points the move gave up.
    pub swing: f64,
}

/// One page of the moments a search found.
#[derive(Debug, Clone, PartialEq)]
pub struct MomentPage {
    pub total: u32,
    /// How many different games the moments come from.
    pub games: u32,
    pub moments: Vec<Moment>,
}

fn found(rows: &[ProfileGame], query: &MomentQuery) -> Vec<Moment> {
    let mut out = Vec::new();
    for game in rows {
        for m in &game.moves {
            if query.matches(game, m) {
                out.push(Moment {
                    game: game.id,
                    played_at: game.played_at,
                    color: game.color,
                    result: game.result,
                    ply: m.ply,
                    san: m.san.clone(),
                    grade: m.grade,
                    reason: m.facts.reason,
                    turning_point: m.facts.turning_point,
                    swing: m.cost(),
                });
            }
        }
    }
    // the biggest swing first, then the newest game, then the earlier move
    out.sort_by(|a, b| {
        b.swing
            .partial_cmp(&a.swing)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.played_at.cmp(&a.played_at))
            .then_with(|| a.game.0.cmp(&b.game.0))
            .then_with(|| a.ply.cmp(&b.ply))
    });
    out
}

/// The moments of one page, with the total.
pub fn search(rows: &[ProfileGame], query: &MomentQuery, page: Page) -> MomentPage {
    let all = found(rows, query);
    let mut games: Vec<i64> = all.iter().map(|m| m.game.0).collect();
    games.sort_unstable();
    games.dedup();
    let offset = usize::try_from(page.offset).unwrap_or(usize::MAX);
    let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
    MomentPage {
        total: u32::try_from(all.len()).unwrap_or(u32::MAX),
        games: u32::try_from(games.len()).unwrap_or(u32::MAX),
        moments: all.into_iter().skip(offset).take(limit).collect(),
    }
}

/// How many moves one word would give.
#[derive(Debug, Clone, PartialEq)]
pub struct FacetValue {
    pub word: String,
    /// What the word stands for, when it does not say so itself.
    pub note: Option<&'static str>,
    pub count: u32,
    /// The query has this word.
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FacetGroup {
    pub kind: MomentKind,
    pub values: Vec<FacetValue>,
}

/// The filter panel's counts: for every word, how many moves the search would find with that
/// word in place of the other words of its kind (so the number is what a click gives).
pub fn facets(rows: &[ProfileGame], query: &MomentQuery) -> Vec<FacetGroup> {
    let vocab = vocabulary();
    MomentKind::PANEL
        .iter()
        .map(|kind| FacetGroup {
            kind: *kind,
            values: vocab
                .iter()
                .filter(|f| {
                    f.kind() == *kind
                        || (*kind == MomentKind::Move && f.kind() == MomentKind::TurningPoint)
                })
                .map(|f| FacetValue {
                    word: f.word(),
                    note: f.note(),
                    count: u32::try_from(found(rows, &query.with_only(f)).len())
                        .unwrap_or(u32::MAX),
                    selected: query.filters.contains(f),
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10ar_1_every_word_prints_back_and_parses_the_same() {
        let mut all = vocabulary();
        all.push(MomentFilter::SwingAbove(30));
        all.push(MomentFilter::Family("queen's gambit".into()));
        for filter in all {
            let text = filter.word();
            let back = parse(&text);
            assert_eq!(back.filters, vec![filter.clone()], "{text}");
            assert!(back.skipped.is_empty() && back.unknown.is_empty(), "{text}");
            assert_eq!(back.text(), text);
            assert_eq!(parse(&back.text()).filters, back.filters);
        }
    }

    #[test]
    fn s10ar_2_his_sentence_reads_lost_huge_castle_with_five_skipped_words() {
        let q = parse("where I lost huge due to wrong castle");
        assert_eq!(
            q.filters,
            [
                MomentFilter::Result(Outcome::Lost),
                MomentFilter::Size(Size::Huge),
                MomentFilter::Move(MoveKinds::CASTLE),
            ]
        );
        assert_eq!(q.skipped, ["where", "I", "due", "to", "wrong"]);
        assert!(q.unknown.is_empty());
        assert_eq!(q.text(), "lost huge castle");
    }

    #[test]
    fn longer_phrases_win_and_unknown_words_are_shown_back() {
        let q = parse("missed mate in 2 clock 3 to 10 swing above 30 flibber");
        assert_eq!(
            q.filters,
            [
                MomentFilter::Theme(themes::MATE_IN_2),
                MomentFilter::Clock(ClockBucket::From3),
                MomentFilter::SwingAbove(30),
            ]
        );
        assert_eq!(q.unknown, ["flibber"]);
        // "missed mate" alone is the reason, "swing above" with no number is two unknown words
        assert_eq!(
            parse("missed mate").filters,
            [MomentFilter::Reason(Some(MistakeReason::MissedMate))]
        );
        assert_eq!(parse("swing above").unknown, ["swing", "above"]);
    }

    #[test]
    fn opening_alone_is_the_phase_and_opening_with_a_name_is_a_family() {
        assert_eq!(
            parse("opening blunder").filters,
            [
                MomentFilter::Phase(Phase::Opening),
                MomentFilter::Grade(Grade::Blunder)
            ]
        );
        assert_eq!(
            parse("opening").filters,
            [MomentFilter::Phase(Phase::Opening)]
        );
        assert_eq!(
            parse("opening Queen\u{2019}s Gambit lost").filters,
            [
                MomentFilter::Family("queen's gambit".into()),
                MomentFilter::Result(Outcome::Lost)
            ]
        );
    }

    #[test]
    fn a_plural_reads_as_its_singular_and_an_unknown_word_stays_unknown() {
        let q = parse("blunders misses inaccuracies knights missed forks hung queens");
        assert_eq!(
            q.filters,
            [
                MomentFilter::Grade(Grade::Blunder),
                MomentFilter::Grade(Grade::Miss),
                MomentFilter::Grade(Grade::Inaccuracy),
                MomentFilter::Piece(Piece::Knight),
                MomentFilter::Theme(themes::FORK),
                MomentFilter::Reason(Some(MistakeReason::HungPiece)),
                MomentFilter::Piece(Piece::Queen),
            ]
        );
        assert!(q.unknown.is_empty(), "{:?}", q.unknown);
        // "was" is a word of its own, not the plural of "wa"; "chess" is nothing
        assert_eq!(
            parse("was winning").filters,
            [MomentFilter::Story(Story::WasWinning)]
        );
        assert_eq!(parse("chess").unknown, ["chess"]);
        // an opening family keeps the spelling typed
        assert_eq!(
            parse("opening sicilians").filters,
            [MomentFilter::Family("sicilians".into())]
        );
        // the words of a family are read as typed, not as their singular
        assert_eq!(
            parse("opening kings gambit lost").filters,
            [
                MomentFilter::Family("kings gambit".into()),
                MomentFilter::Result(Outcome::Lost)
            ]
        );
    }

    #[test]
    fn blunder_queen_means_the_move_here_not_a_game_that_has_one() {
        let q = parse("blunder queen");
        assert_eq!(
            q.filters,
            [
                MomentFilter::Grade(Grade::Blunder),
                MomentFilter::Piece(Piece::Queen)
            ]
        );
    }

    #[test]
    fn the_same_kind_is_or_and_different_kinds_are_and() {
        let q = parse("queen rook blunder");
        let groups = q.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].1.len(), 2, "queen OR rook");
    }

    #[test]
    fn s10ar_12_the_swing_number_is_read_exactly() {
        // B-208: `+=` read as `*=` in the Games parser's timeout rule; here the number is the
        // value typed, never a product or a sum of anything
        assert_eq!(
            parse("swing above 7").filters,
            [MomentFilter::SwingAbove(7)]
        );
        assert_eq!(
            parse("swing above 70").filters,
            [MomentFilter::SwingAbove(70)]
        );
        assert_eq!(
            parse("swing above 0").filters,
            [MomentFilter::SwingAbove(0)]
        );
    }

    use crate::model::{GameId, GameResult, TimeControl};
    use crate::movefacts::MoveFacts;

    fn plain_facts() -> MoveFacts {
        MoveFacts {
            ply: 0,
            piece: Piece::Pawn,
            kinds: MoveKinds::default(),
            phase: Phase::Middlegame,
            clock_share: None,
            gap: None,
            difficulty: 2,
            only_move: false,
            reason: None,
            turning_point: false,
            themes: 0,
        }
    }

    fn pm(san: &str, kinds: MoveKinds, before: f64, after: f64) -> ProfileMove {
        ProfileMove {
            ply: 0,
            san: san.into(),
            grade: None,
            facts: MoveFacts {
                kinds,
                ..plain_facts()
            },
            chance_before: before,
            chance_after: after,
        }
    }

    fn game_of(color: Color, moves: Vec<ProfileMove>) -> ProfileGame {
        ProfileGame {
            opponent: String::new(),
            id: GameId(1),
            played_at: OffsetDateTime::UNIX_EPOCH,
            color,
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            speed: Speed::Rapid,
            rating: None,
            family: None,
            accuracy: None,
            moves,
        }
    }

    fn quiet_moves(n: usize, chance: f64) -> Vec<ProfileMove> {
        (0..n)
            .map(|_| pm("a3", MoveKinds::default(), chance, chance))
            .collect()
    }

    /// Mutants: every word the page and the sentence use, spelled out, so a changed word is seen.
    #[test]
    fn every_word_and_title_is_the_exact_text() {
        let word = |f: MomentFilter| f.word();
        let reasons = [
            (MistakeReason::MissedMate, "missed mate"),
            (MistakeReason::GreedyCapture, "greedy capture"),
            (MistakeReason::HungPiece, "hung piece"),
            (MistakeReason::IgnoredThreat, "ignored threat"),
            (MistakeReason::MissedOnlyMove, "only move"),
            (MistakeReason::MissedWin, "missed win"),
            (MistakeReason::TimeTrouble, "time trouble"),
            (MistakeReason::Silly, "silly"),
            (MistakeReason::Other, "other mistake"),
        ];
        for (r, w) in reasons {
            assert_eq!(word(MomentFilter::Reason(Some(r))), w);
        }
        assert_eq!(word(MomentFilter::Reason(None)), "not weak");
        let theme_words = [
            (themes::FORK, "missed fork"),
            (themes::PIN, "missed pin"),
            (themes::HANGING_PIECE, "missed free piece"),
            (themes::BACK_RANK_MATE, "missed back-rank mate"),
            (themes::MATE_IN_1, "missed mate in 1"),
            (themes::MATE_IN_2, "missed mate in 2"),
            (themes::MATE_IN_3, "missed mate in 3"),
            (themes::MATE_IN_4_OR_MORE, "missed mate in 4"),
        ];
        for (bit, w) in theme_words {
            assert_eq!(word(MomentFilter::Theme(bit)), w);
        }
        let stories = [
            (Story::NeverCastled, "never castled"),
            (Story::WasWinning, "was winning"),
            (Story::WasLost, "was lost"),
            (Story::CastledKingside, "castled kingside"),
            (Story::CastledQueenside, "castled queenside"),
        ];
        for (st, w) in stories {
            assert_eq!(word(MomentFilter::Story(st)), w);
        }
        let kinds = [
            (MomentKind::Move, "move", "Kind of move"),
            (MomentKind::Piece, "piece", "Piece moved"),
            (MomentKind::Grade, "grade", "Grade"),
            (MomentKind::Size, "size", "Size"),
            (MomentKind::Stood, "stood", "Where you stood"),
            (MomentKind::Reason, "reason", "Why it went wrong"),
            (MomentKind::Theme, "theme", "What you missed"),
            (MomentKind::Phase, "phase", "Phase"),
            (MomentKind::Clock, "clock", "Time left"),
            (MomentKind::TurningPoint, "turning", "Turning point"),
            (MomentKind::Story, "story", "The game"),
            (MomentKind::Result, "result", "Result"),
            (MomentKind::Speed, "speed", "Speed"),
            (MomentKind::Colour, "colour", "Colour"),
            (MomentKind::Family, "family", "Opening"),
        ];
        for (k, key, title) in kinds {
            assert_eq!((k.key(), k.title()), (key, title));
        }
    }

    /// Mutants: each game story at its edge: 15 moves without a castle, 90 and 10 win chance exactly,
    /// and the side of the castle.
    #[test]
    fn a_story_holds_exactly_at_its_edge() {
        // never castled: 15 of his moves and none castles
        let n = usize::try_from(NEVER_CASTLED_MOVES).unwrap();
        assert!(Story::NeverCastled.holds(&game_of(Color::White, quiet_moves(n, 50.0))));
        assert!(!Story::NeverCastled.holds(&game_of(Color::White, quiet_moves(n - 1, 50.0))));
        let mut castled = quiet_moves(n, 50.0);
        castled[3] = pm("O-O", MoveKinds::CASTLE, 50.0, 50.0);
        assert!(!Story::NeverCastled.holds(&game_of(Color::White, castled.clone())));
        // the side of the castle
        assert!(Story::CastledKingside.holds(&game_of(Color::White, castled.clone())));
        assert!(!Story::CastledQueenside.holds(&game_of(Color::White, castled)));
        let long = vec![pm("O-O-O", MoveKinds::CASTLE, 50.0, 50.0)];
        assert!(Story::CastledQueenside.holds(&game_of(Color::White, long.clone())));
        assert!(!Story::CastledKingside.holds(&game_of(Color::White, long)));
        assert!(!Story::CastledKingside.holds(&game_of(Color::White, quiet_moves(3, 50.0))));
        // was winning: 90 at one turn (exactly) counts, 89.9 does not, a middling game does not
        assert!(Story::WasWinning.holds(&game_of(Color::White, quiet_moves(2, WON_AT))));
        assert!(!Story::WasWinning.holds(&game_of(Color::White, quiet_moves(2, WON_AT - 0.1))));
        assert!(!Story::WasWinning.holds(&game_of(Color::White, quiet_moves(2, 50.0))));
        assert!(!Story::WasWinning.holds(&game_of(Color::White, Vec::new())));
        // was lost: 10 exactly counts, 10.1 does not
        assert!(Story::WasLost.holds(&game_of(Color::White, quiet_moves(2, LOST_AT))));
        assert!(!Story::WasLost.holds(&game_of(Color::White, quiet_moves(2, LOST_AT + 0.1))));
        assert!(!Story::WasLost.holds(&game_of(Color::White, quiet_moves(2, 50.0))));
        assert!(!Story::WasLost.holds(&game_of(Color::White, Vec::new())));
    }

    /// Mutants: a swing must be more than the number, the colour word is the side he had, and the
    /// words of one kind replace each other in the panel counts.
    #[test]
    fn the_swing_the_colour_and_the_panel_counts_follow_their_rules() {
        let white = game_of(
            Color::White,
            vec![pm("a3", MoveKinds::default(), 80.0, 50.0)],
        );
        let m = &white.moves[0];
        assert!(
            !MomentFilter::SwingAbove(30).matches(&white, m),
            "exactly 30 is not above 30"
        );
        assert!(MomentFilter::SwingAbove(29).matches(&white, m));
        assert!(MomentFilter::Colour(Color::White).matches(&white, m));
        assert!(!MomentFilter::Colour(Color::Black).matches(&white, m));
        let q = parse("lost huge").with_only(&MomentFilter::Result(Outcome::Won));
        assert_eq!(
            q.filters,
            [
                MomentFilter::Size(Size::Huge),
                MomentFilter::Result(Outcome::Won)
            ]
        );
        let q = parse("lost huge").with_only(&MomentFilter::Phase(Phase::Opening));
        assert_eq!(
            q.filters,
            [
                MomentFilter::Result(Outcome::Lost),
                MomentFilter::Size(Size::Huge),
                MomentFilter::Phase(Phase::Opening)
            ]
        );
        // every panel group holds only the words of its own kind; the turning point is a yes or no
        // about the move, so it stands with the kinds of move
        for group in facets(&[white], &MomentQuery::default()) {
            for v in &group.values {
                let filter = vocabulary()
                    .into_iter()
                    .find(|f| f.word() == v.word)
                    .unwrap();
                let shown_in = match filter.kind() {
                    MomentKind::TurningPoint => MomentKind::Move,
                    kind => kind,
                };
                assert_eq!(shown_in, group.kind, "{}", v.word);
            }
        }
    }

    /// S10bj-3: the four sizes at their borders, and nothing under 5 points.
    #[test]
    fn s10bj_3_the_sizes_are_5_10_20_and_40_points() {
        let at = |cost: f64| Size::of(cost).map(Size::word);
        assert_eq!(at(4.999), None);
        assert_eq!((at(5.0), at(9.999)), (Some("small"), Some("small")));
        assert_eq!((at(10.0), at(19.999)), (Some("medium"), Some("medium")));
        assert_eq!((at(20.0), at(39.999)), (Some("big"), Some("big")));
        assert_eq!((at(40.0), at(100.0)), (Some("huge"), Some("huge")));
        assert_eq!(
            Size::ALL.map(Size::note),
            ["5 to 10 points", "10 to 20", "20 to 40", "40 or more"]
        );
        let game = game_of(
            Color::White,
            vec![pm("a3", MoveKinds::default(), 80.0, 55.0)],
        );
        let big = |word: &str| parse(word).matches(&game, &game.moves[0]);
        assert!(big("big") && !big("medium") && !big("huge") && !big("small"));
        assert!(big("small big"), "two sizes: either");
    }

    /// S10bj-4: where he stood has the borders of the card's own words, whichever way the chance
    /// was computed, and every chance has exactly one word.
    #[test]
    fn s10bj_4_where_you_stood_uses_the_words_of_the_card() {
        use crate::model::Eval;
        use crate::winchance::{grade_chance, win_chance_cp};
        for cp in -900..=900_i32 {
            let card = crate::plain::level(Eval::Cp(cp));
            let expected = match card.as_str() {
                "winning" => "winning",
                "better" => "better",
                "worse" => "worse",
                "lost" => "losing",
                _ => "even",
            };
            assert_eq!(
                Stood::of(win_chance_cp(f64::from(cp))).word(),
                expected,
                "{cp}"
            );
            let other_way = 100.0 - win_chance_cp(-f64::from(cp));
            assert_eq!(
                Stood::of(other_way).word(),
                expected,
                "{cp} from the other side"
            );
        }
        assert_eq!(Stood::of(grade_chance(Eval::Mate(3))), Stood::Winning);
        assert_eq!(Stood::of(grade_chance(Eval::Mate(-3))), Stood::Losing);
        let game = game_of(
            Color::White,
            vec![pm("a3", MoveKinds::default(), 65.0, 50.0)],
        );
        assert!(parse("when better").matches(&game, &game.moves[0]));
        // "was winning" is about the game, "winning" about the moment
        assert_eq!(
            parse("was winning winning").filters,
            [
                MomentFilter::Story(Story::WasWinning),
                MomentFilter::Stood(Stood::Winning)
            ]
        );
        assert_eq!(MomentKind::Stood.title(), "Where you stood");
        assert_eq!(
            Stood::ALL.map(Stood::note),
            [
                "3+ pawns up",
                "1 to 3 up",
                "within 1 pawn",
                "1 to 3 down",
                "3+ pawns down"
            ]
        );
        // only the words that need it carry a note
        assert_eq!(MomentFilter::Size(Size::Huge).note(), Some("40 or more"));
        assert_eq!(
            MomentFilter::Stood(Stood::Even).note(),
            Some("within 1 pawn")
        );
        assert_eq!(MomentFilter::TurningPoint.note(), None);
    }

    /// S10bj-4: the turning point stands under "Kind of move", and ticking it with a capture still
    /// asks for both.
    #[test]
    fn s10bj_4_the_turning_point_stands_with_the_kinds_of_move() {
        let mut game = game_of(
            Color::White,
            vec![
                pm("Bxf7", MoveKinds::CAPTURE, 60.0, 30.0),
                pm("Bxc6", MoveKinds::CAPTURE, 60.0, 60.0),
            ],
        );
        game.moves[0].facts.turning_point = true;
        let groups = facets(&[game.clone()], &parse("capture"));
        assert!(!groups.iter().any(|g| g.kind == MomentKind::TurningPoint));
        let kinds = groups.iter().find(|g| g.kind == MomentKind::Move).unwrap();
        let words: Vec<(&str, u32)> = kinds
            .values
            .iter()
            .map(|v| (v.word.as_str(), v.count))
            .collect();
        assert_eq!(
            words,
            [
                ("capture", 2),
                ("check", 0),
                ("castle", 0),
                ("promotion", 0),
                ("turning point", 1)
            ]
        );
        let both = parse("capture turning point");
        assert!(both.matches(&game, &game.moves[0]) && !both.matches(&game, &game.moves[1]));
    }

    /// Mutants: reading the sentence at its edges: a number needs "swing above", a filler word after
    /// "opening" leaves it the phase, and "opening" as the last word is the phase.
    #[test]
    fn the_sentence_reader_handles_its_edges() {
        assert!(parse("foo above 30").filters.is_empty());
        assert_eq!(parse("foo above 30").unknown.len(), 3);
        let q = parse("opening where");
        assert_eq!(q.filters, [MomentFilter::Phase(Phase::Opening)]);
        assert_eq!(q.skipped, ["where"]);
        assert_eq!(
            parse("lost opening").filters,
            [
                MomentFilter::Result(Outcome::Lost),
                MomentFilter::Phase(Phase::Opening)
            ]
        );
    }
}
