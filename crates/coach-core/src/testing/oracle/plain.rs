//! The sentence rules of the cards (Step 10av), checked on cards of real and corpus games by code
//! that does not build sentences: at most two sentences and a better move, none over 20 words, no
//! brackets, score or percentage in a sentence, a reason in every fix, the person's point of view,
//! and no move named that the stored engine lines do not hold. Since Step 10br also that the numbers
//! are the chart's for the reader's side, and that the board plays only saved moves.

use crate::explain::{MoveExplanation, explain_game, san_line};
use crate::grades::{Grade, GradedMove, mover_chance};
use crate::material::{find_move, position};
use crate::model::{Color, Eval, Ply, PlyEval};
use crate::movefacts::MoveFacts;
use crate::testing::oracle::fixtures::LichessGame;
use crate::testing::oracle::lichess::{Analysed, app_facts, app_grades};
use crate::testing::oracle::report::Check;
use shakmaty::{Board, Position, Role, Square};
use std::collections::{BTreeMap, HashSet};

/// The longest a sentence may be (the rule of `plain::MAX_WORDS`, written again here on purpose).
const WORDS: usize = 20;

/// One rule of the cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// More than a main line, its reason and a fix (10bl), or a part that does not end with a full
    /// stop. A fix is the move, what it does and the words before the moves under it (10br).
    Sentences,
    /// A sentence over 20 words.
    Words,
    /// A bracket, a percentage or a score inside a sentence.
    Numbers,
    /// A weak card without a better move that is not "it changed almost nothing" under 2 points, or
    /// one whose better move comes with no reason in either line.
    BareFix,
    /// A sentence that names nothing: "loses a little ground", "it keeps your lead" (Step 10bo).
    Vague,
    /// A loss of 2 points or more on a move that is not weak and no better move is named, or one
    /// is named that lost less (Step 10bo).
    Little,
    /// A colour name where the side is known, or "you" where it is not.
    Voice,
    /// A move named that is not the played move, the better move or a move of a stored line.
    Moves,
    /// A piece named on a square where no position of the move has it (10bl).
    Pieces,
    /// A chance that is not the chart's for the reader's side, or a first line that goes the other
    /// way than the chance (10br).
    Reader,
    /// A move the board would play that is not in the stored line it is said to be from (10br).
    Film,
}

impl Rule {
    pub const ALL: [Rule; 11] = [
        Rule::Sentences,
        Rule::Words,
        Rule::Numbers,
        Rule::BareFix,
        Rule::Vague,
        Rule::Little,
        Rule::Voice,
        Rule::Moves,
        Rule::Pieces,
        Rule::Reader,
        Rule::Film,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Rule::Sentences => "at most a line, its reason and a fix",
            Rule::Words => "no sentence over 20 words",
            Rule::Numbers => "no bracket, score or percentage in a sentence",
            Rule::BareFix => "every better move has a reason",
            Rule::Vague => "no sentence that names nothing",
            Rule::Little => "a small loss names the better move and why",
            Rule::Voice => "the person's point of view",
            Rule::Moves => "only moves the stored lines hold",
            Rule::Pieces => "only pieces that are on the board",
            Rule::Reader => "the chart's numbers, for the reader's side",
            Rule::Film => "the board plays only saved moves",
        }
    }
}

/// A move in standard algebraic notation: castling, or a piece or pawn move to a square, with the
/// capture, promotion and check marks.
fn is_san(token: &str) -> bool {
    let t = token.trim_end_matches(['+', '#']);
    if t == "O-O" || t == "O-O-O" {
        return true;
    }
    let t = t.split('=').next().unwrap_or(t);
    let bytes = t.as_bytes();
    if bytes.len() < 2 {
        return false;
    }
    let (file, rank) = (bytes[bytes.len() - 2], bytes[bytes.len() - 1]);
    if !(b'a'..=b'h').contains(&file) || !(b'1'..=b'8').contains(&rank) {
        return false;
    }
    let head = &t[..t.len() - 2];
    head.chars().enumerate().all(|(i, c)| match c {
        'K' | 'Q' | 'R' | 'B' | 'N' => i == 0,
        'a'..='h' | '1'..='8' | 'x' => true,
        _ => false,
    })
}

/// What a card said in place of a reason until Step 10bo, and what its fix said in place of what
/// the better move does. "misses the only good move here" is true as it stands and stays.
const VAGUE: [&str; 14] = [
    "is a slip in an easy position",
    " the advantage.",
    "position worse",
    "gives up part of",
    "loses a little ground",
    "does not use the chance",
    "back into the game",
    "lets a won game slip",
    "short of time",
    "passes up a chance",
    "it keeps the game level",
    "it loses less",
    "it keeps your ",
    "it keeps you ",
];

/// The moves a sentence names: a move-looking word that does not follow "on", "on d5 and",
/// "stepping to" or "out to" (a square).
fn moves_named(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let w = w.trim_matches(|c: char| matches!(c, ',' | ':' | ';' | '.'));
            let square = i > 0 && words[i - 1] == "on"
                || i > 2 && words[i - 1] == "and" && words[i - 3] == "on"
                || i > 1 && words[i - 1] == "to" && matches!(words[i - 2], "stepping" | "out");
            (!square && is_san(w)).then(|| w.to_owned())
        })
        .collect()
}

/// A word in a sentence, without its punctuation.
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .any(|w| w == word)
}

/// What one card is checked against.
#[derive(Debug, Default)]
pub struct Context {
    /// The played move as it is written.
    pub played: String,
    /// The win-chance points the move gave up.
    pub drop: f64,
    /// The move is the engine's own choice.
    pub best: bool,
    /// A forced mate is in the score before the move or in the played move's own score.
    pub mate: bool,
    /// The boards a sentence may speak of: before the move, after it, after their answer, and the
    /// same two after the better move.
    pub boards: Vec<Board>,
    /// The boards of the better line's first six half-moves, which the words before them speak of.
    pub ahead: Vec<Board>,
    /// The chart's two points around the move, for the reader's side, in whole points.
    pub chart: (u8, u8),
    /// The two stored lines: from the position, and after the played move.
    pub lines: (Vec<String>, Vec<String>),
}

/// The words a sentence names a piece with, and the piece.
const ROLES: [(&str, Role); 6] = [
    ("pawn", Role::Pawn),
    ("knight", Role::Knight),
    ("bishop", Role::Bishop),
    ("rook", Role::Rook),
    ("queen", Role::Queen),
    ("king", Role::King),
];

/// The "knight on d5" pieces a sentence names.
fn pieces_named(text: &str) -> Vec<(Role, Square)> {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .collect();
    words
        .windows(3)
        .filter_map(|w| {
            let role = ROLES.iter().find(|(name, _)| *name == w[0])?.1;
            let square = (w[1] == "on").then(|| w[2].parse::<Square>().ok())??;
            Some((role, square))
        })
        .collect()
}

/// The sentences of one part of a card.
fn sentences_of(part: &str) -> Vec<&str> {
    part.split_inclusive(". ").map(str::trim).collect()
}

/// The two standings a first line names, from "losing" (0) to "winning" (6); `None` for the line of
/// the move that ends the game.
fn stands(situation: &str) -> Option<(usize, usize)> {
    const WORDS: [&str; 7] = [
        "losing",
        "worse",
        "slightly worse",
        "level",
        "slightly better",
        "better",
        "winning",
    ];
    // the longest name that ends the part: "slightly better" ends with "better" too
    let rank = |part: &str| {
        let part = part.trim_end_matches('.');
        (0..WORDS.len())
            .filter(|i| part.ends_with(WORDS[*i]))
            .max_by_key(|i| WORDS[*i].len())
    };
    if let Some((was, still)) = situation.split_once(", and ") {
        return rank(was)
            .filter(|_| still.contains(" still "))
            .or_else(|| rank(was).filter(|_| still.starts_with("still ")))
            .map(|r| (r, r));
    }
    let (was, now) = situation.split_once(". Now ")?;
    Some((rank(was)?, rank(now)?))
}

/// The rules a card breaks, with the sentence that breaks them. `allowed` are the moves it may
/// name (in SAN); `weak` whether the move was Inaccuracy or worse; `side_known` whether the person's
/// side was given.
pub fn problems(
    card: &MoveExplanation,
    weak: bool,
    side_known: bool,
    allowed: &HashSet<String>,
    context: &Context,
) -> Vec<(Rule, String)> {
    let mut out = Vec::new();
    let of = |part: Option<&str>| part.map(sentences_of).unwrap_or_default().len();
    let little = card.little.as_ref();
    let (main, fix) = (card.main.as_deref(), card.fix.as_deref());
    let why = little.map(|l| l.why.as_str());
    let sentences: Vec<&str> = [main, fix, why]
        .into_iter()
        .flatten()
        .flat_map(sentences_of)
        .collect();
    // only the words before the moves of the better line end with a colon, and they come last
    let lead = fix
        .and_then(|f| sentences_of(f).pop())
        .filter(|s| s.ends_with(':'));
    let inside = |s: &str| s.trim_end_matches(':').contains(':');
    if of(main) > 2
        || of(fix) > 3
        || fix.is_some_and(|f| sentences_of(f).into_iter().any(inside))
        || of(why) > 2
        || sentences.iter().any(|s| {
            let full = s.ends_with('.') && s.matches('.').count() == 1;
            let over_the_moves = Some(*s) == lead && !s.contains('.');
            !(full || over_the_moves)
        })
    {
        out.push((Rule::Sentences, sentences.join(" ")));
    }
    for s in &sentences {
        if VAGUE.iter().any(|v| s.to_lowercase().contains(v)) {
            out.push((Rule::Vague, (*s).to_owned()));
        }
    }
    for s in &sentences {
        if s.split_whitespace().count() > WORDS {
            out.push((Rule::Words, (*s).to_owned()));
        }
        let decimal = s
            .as_bytes()
            .windows(3)
            .any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit());
        if s.contains(['(', ')', '%']) || decimal || s.contains("win chance") {
            out.push((Rule::Numbers, (*s).to_owned()));
        }
    }
    // under 2 points a weak card names no better move, and says so when it has no reason either; from
    // 2 points up it never does, and it names the better move with what it does, a mate, or where its
    // line goes. A capture, a check, a castle or a promotion that the played move is not as well has
    // something to say, unless the main line has just named that move
    let none = main.is_some_and(|m| m.contains("changed almost nothing")) && fix.is_none();
    let small = context.drop < 2.0 && fix.is_none();
    let best = fix.and_then(|f| f.split([',', '.']).next());
    let reasoned = fix.zip(best).is_some_and(|(said, best)| {
        said.contains(". It ")
            || said.contains(" can still be met with ")
            || said.contains(", checkmate in ")
            || !['x', '+', '#', '=', 'O']
                .iter()
                .any(|mark| best.contains(*mark) && !context.played.contains(*mark))
            || main.is_some_and(|m| {
                m.split(' ')
                    .any(|w| w.trim_end_matches([',', '.', ':']) == best)
            })
    });
    if weak && !small && (none || !reasoned) {
        let both = [main, fix].into_iter().flatten().collect::<Vec<_>>();
        out.push((Rule::BareFix, both.join(" ")));
    }
    // a move that is not weak: the better move from 2 points up, and never under it
    let loses = !weak && !context.best && !context.mate && context.drop >= 2.0;
    // the card counts the loss from two rounded numbers: at exactly 2 points either is right
    let edge = (context.drop - 2.0).abs() < 1e-9;
    if (loses != little.is_some() && !edge)
        || little.is_some_and(|l| l.why.is_empty() || fix.is_some())
    {
        out.push((Rule::Little, why.unwrap_or_default().to_owned()));
    }
    for s in &sentences {
        let boards = if Some(*s) == lead {
            &context.ahead
        } else {
            &context.boards
        };
        for (role, square) in pieces_named(s) {
            let there = boards.iter().any(|b| b.role_at(square) == Some(role));
            if !there {
                out.push((Rule::Pieces, (*s).to_owned()));
            }
        }
    }
    let first = [card.situation.as_str(), card.note.as_deref().unwrap_or("")];
    for s in sentences.iter().copied().chain(first) {
        let colours = has_word(s, "White") || has_word(s, "Black");
        // "they" is the other side of a "you"
        let person = [
            "you", "your", "You", "Your", "they", "them", "their", "They", "Their",
        ]
        .iter()
        .any(|w| has_word(s, w));
        if (side_known && colours) || (!side_known && person) {
            out.push((Rule::Voice, s.to_owned()));
        }
    }
    let whose = if side_known { "Your" } else { "White's" };
    if !card.chance.starts_with(&format!("{whose} chance to win: ")) {
        out.push((Rule::Voice, card.chance.clone()));
    }
    // the numbers are the chart's, and the words of the first line go the way they go
    let (was, is) = context.chart;
    let printed = if was == is {
        format!("stays {is}%")
    } else {
        format!("{was}% → {is}%")
    };
    let agrees = match stands(&card.situation) {
        Some((from, to)) if is >= was + 2 => to >= from,
        Some((from, to)) if was >= is + 2 => to <= from,
        Some((from, to)) => to == from,
        // the move that ended the game
        None => card.situation.starts_with("Checkmate: ") && (is == 0 || is == 100),
    };
    if !card.chance.ends_with(&printed) || !agrees {
        let said = format!("{} {}", card.situation, card.chance);
        out.push((Rule::Reader, format!("{said}, the chart has {printed}")));
    }
    if let Some(film) = &card.film {
        let line = if film.better {
            &context.lines.0
        } else {
            &context.lines.1
        };
        let plays: Vec<&String> = film.steps.iter().map(|s| &s.uci).collect();
        if plays.len() < 2 || !line.iter().take(plays.len()).eq(plays.iter().copied()) {
            out.push((Rule::Film, main.unwrap_or_default().to_owned()));
        }
    }
    for s in sentences.iter().copied().chain(first) {
        for m in moves_named(s) {
            if !allowed.contains(&m) {
                out.push((Rule::Moves, format!("{m} in: {s}")));
            }
        }
    }
    out
}

/// The moves the card of one ply may name: the played move, and the moves of the stored line from
/// the position and of the stored line after the played move.
pub fn allowed_moves(ply: &Ply, row: &PlyEval, next: &PlyEval) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    out.insert(ply.san.clone());
    out.extend(san_line(&ply.fen_before, &row.pv, 12));
    if let Some(after) = ply.fen_before.after_uci(&ply.uci) {
        out.extend(san_line(&after, &next.pv, 12));
    }
    out
}

/// What a scan found.
#[derive(Debug, Clone, Default)]
pub struct Tally {
    /// Cards looked at, and the weak ones among them.
    pub cards: usize,
    pub weak: usize,
    /// Cards that break each rule, and cards that break any.
    pub broken: BTreeMap<Rule, usize>,
    pub failing: usize,
    /// Cards with a weak move and a main point, and how many of them have a fix.
    pub with_fix: usize,
    /// One line per break: the game, the move, the rule and the sentence.
    pub misses: Vec<String>,
    /// The most any card had of words in one sentence.
    pub longest: usize,
}

/// The boards after each move of a line.
fn along(before: &shakmaty::Chess, line: &[&String]) -> Vec<Board> {
    let mut boards = Vec::new();
    let mut pos = before.clone();
    for uci in line {
        let Some(after) = find_move(&pos, uci).and_then(|m| pos.clone().play(m).ok()) else {
            break;
        };
        boards.push(after.board().clone());
        pos = after;
    }
    boards
}

/// The boards around a move: before it, after it and their answer, and after the better move and
/// its answer; and those of the better line's first six half-moves.
fn boards_of(ply: &Ply, row: &PlyEval, next: &PlyEval) -> (Vec<Board>, Vec<Board>) {
    let Some(before) = position(&ply.fen_before) else {
        return (Vec::new(), Vec::new());
    };
    let played: Vec<&String> = std::iter::once(&ply.uci).chain(next.pv.first()).collect();
    let ahead = along(&before, &row.pv.iter().take(6).collect::<Vec<_>>());
    let mut boards = vec![before.board().clone()];
    boards.extend(along(&before, &played));
    boards.extend(ahead.iter().take(2).cloned());
    (boards, ahead)
}

/// The chart's point at a score, for the reader's side: White's chance, turned round for Black.
fn chart_point(reader: Color, eval: Eval) -> u8 {
    let white = mover_chance(Color::White, eval);
    let chance = match reader {
        Color::White => white,
        Color::Black => 100.0 - white,
    };
    chance.round() as u8
}

/// The score a played move is judged by: the engine's second choice keeps the score of its own
/// line, as in the grades and on the card; any other move has the score of the next position.
fn played_eval(row: &PlyEval, next: &PlyEval, played: &str) -> Eval {
    row.second
        .filter(|_| row.second_best_uci.as_deref() == Some(played))
        .unwrap_or(next.eval)
}

/// Looks at the card of every ply of one game, as `me` (the person's side) would see it.
pub fn scan_game(
    id: &str,
    rows: &[PlyEval],
    plies: &[Ply],
    graded: &[GradedMove],
    facts: &[MoveFacts],
    me: Option<Color>,
    tally: &mut Tally,
) {
    let cards = explain_game(rows, plies, graded, facts, me);
    for (i, card) in cards.iter().enumerate() {
        let (Some(card), Some(ply), Some(row), Some(next), Some(g)) = (
            card.as_ref(),
            plies.get(i),
            rows.get(i),
            rows.get(i + 1),
            graded.get(i),
        ) else {
            continue;
        };
        let weak = matches!(
            g.grade,
            Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
        );
        tally.cards += 1;
        if weak {
            tally.weak += 1;
            if card.fix.is_some() {
                tally.with_fix += 1;
            }
        }
        let why = card.little.as_ref().map(|l| l.why.as_str());
        for s in [card.main.as_deref(), card.fix.as_deref(), why]
            .into_iter()
            .flatten()
            .flat_map(sentences_of)
        {
            tally.longest = tally.longest.max(s.split_whitespace().count());
        }
        let reader = me.unwrap_or(Color::White);
        let (boards, ahead) = boards_of(ply, row, next);
        let context = Context {
            played: ply.san.clone(),
            drop: g.drop,
            best: row.pv.first() == Some(&ply.uci),
            mate: [row.eval, played_eval(row, next, &ply.uci)]
                .iter()
                .any(|e| matches!(e, Eval::Mate(_))),
            boards,
            ahead,
            chart: (
                chart_point(reader, row.eval),
                chart_point(reader, next.eval),
            ),
            lines: (row.pv.clone(), next.pv.clone()),
        };
        let found = problems(
            card,
            weak,
            me.is_some(),
            &allowed_moves(ply, row, next),
            &context,
        );
        if !found.is_empty() {
            tally.failing += 1;
        }
        let mut seen: HashSet<Rule> = HashSet::new();
        for (rule, detail) in found {
            if seen.insert(rule) {
                *tally.broken.entry(rule).or_insert(0) += 1;
            }
            tally
                .misses
                .push(format!("{id} ply {i} {}: {detail}", rule.name()));
        }
    }
}

/// The corpus check (S10av-14): the card rules on every move of the corpus games, as White, as
/// Black and with no side known. Every card must pass every rule.
pub fn plain_check(analysed: &[Analysed], games: &[LichessGame]) -> Check {
    let mut check = Check::new(
        "plain",
        "Plain sentences: every card of the corpus games (as White, as Black and with no side known) has a main line, its reason and a fix of 20 words or fewer each, no bracket, score or percentage inside a sentence, a reason in its fix, the person's point of view, the chart's numbers for that person's side, and no move the stored lines do not hold",
        "100%",
        Some(1.0),
    );
    let mut tally = Tally::default();
    let mut no_facts: Vec<String> = Vec::new();
    for (game, a) in games.iter().zip(analysed) {
        let graded = app_grades(a);
        let Some(facts) = app_facts(game, a, &graded) else {
            // a game whose facts cannot be built would show the generic sentence on every weak
            // card: that is a miss, not a pass
            no_facts.push(format!("{}: the move facts could not be built", game.id));
            continue;
        };
        for me in [Some(Color::White), Some(Color::Black), None] {
            scan_game(&game.id, &a.rows, &a.plies, &graded, &facts, me, &mut tally);
        }
    }
    // a card counts once, and passes when it broke no rule
    check.total = tally.cards + no_facts.len();
    check.passed = tally.cards - tally.failing;
    check.misses = tally.misses.clone();
    check.misses.extend(no_facts);
    check.notes.push(format!(
        "cards looked at: {} ({} weak, {} of them with a fix); the longest sentence has {} words",
        tally.cards, tally.weak, tally.with_fix, tally.longest
    ));
    for rule in Rule::ALL {
        check.notes.push(format!(
            "{}: {} cards break it",
            rule.name(),
            tally.broken.get(&rule).copied().unwrap_or(0)
        ));
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(main: &str, fix: &str) -> MoveExplanation {
        MoveExplanation {
            verdict: "Blunder: a serious error".into(),
            situation: "You were winning. Now you are losing.".into(),
            chance: "Your chance to win: 94% → 13%".into(),
            main: Some(main.into()),
            why: true,
            fix: Some(fix.into()),
            ..MoveExplanation::default()
        }
    }

    /// A board with a bishop on a5 and one on d2, as the sample card names them.
    fn board() -> Board {
        position(&crate::model::Fen(
            "4k3/8/8/b7/8/8/3b4/4K3 w - - 0 1".into(),
        ))
        .map(|p| p.board().clone())
        .expect("a position")
    }

    fn allowed(moves: &[&str]) -> HashSet<String> {
        moves.iter().map(|m| (*m).to_owned()).collect()
    }

    /// A move that lost twenty points, on the board of the sample card.
    fn at_twenty() -> Context {
        Context {
            played: "gf4".into(),
            drop: 20.0,
            boards: vec![board()],
            ahead: vec![board()],
            chart: (94, 13),
            ..Context::default()
        }
    }

    fn rules(c: &MoveExplanation, side_known: bool, ok: &[&str]) -> Vec<Rule> {
        let mut c = c.clone();
        if !side_known {
            c.situation = "White was winning. Now White is losing.".into();
            c.chance = "White's chance to win: 94% → 13%".into();
        }
        let context = at_twenty();
        let mut r: Vec<Rule> = problems(&c, true, side_known, &allowed(ok), &context)
            .into_iter()
            .map(|(rule, _)| rule)
            .collect();
        r.dedup();
        r
    }

    #[test]
    fn a_good_card_breaks_nothing() {
        let c = card(
            "gxf4 leaves your bishop on a5 hanging: your opponent takes it with Bxa5.",
            "Bxd2. It wins your opponent's bishop on d2. Best play goes on like this:",
        );
        assert_eq!(rules(&c, true, &["gxf4", "Bxa5", "Bxd2"]), []);
    }

    // Step 10br: the numbers are the chart's for the reader, and the words go the way they go
    #[test]
    fn s10br_2_a_number_that_is_not_the_charts_and_words_that_go_the_other_way_go_red() {
        let fine = card("gxf4 slips.", "Bxd2. It wins their bishop on d2.");
        let broken = |situation: &str, chance: &str, chart: (u8, u8)| {
            let c = MoveExplanation {
                situation: situation.into(),
                chance: chance.into(),
                ..fine.clone()
            };
            let context = Context {
                chart,
                ..at_twenty()
            };
            let found = problems(&c, true, true, &allowed(&["gxf4", "Bxd2"]), &context);
            found.into_iter().map(|(rule, _)| rule).collect::<Vec<_>>()
        };
        let (down, up) = (
            "You were winning. Now you are losing.",
            "You were losing. Now you are slightly better.",
        );
        let falls = "Your chance to win: 94% → 13%";
        assert_eq!(broken(down, falls, (94, 13)), []);
        // the other side's numbers, and one that is a point off
        assert_eq!(broken(down, falls, (6, 87)), [Rule::Reader]);
        assert_eq!(broken(down, falls, (94, 14)), [Rule::Reader]);
        // the words go up while the chance goes down
        assert_eq!(broken(up, falls, (94, 13)), [Rule::Reader]);
        assert_eq!(broken(up, "Your chance to win: 13% → 55%", (13, 55)), []);
        // under two points nothing changed
        let still = "You were worse, and you still are.";
        let one = "Your chance to win: 40% → 39%";
        assert_eq!(broken(still, one, (40, 39)), []);
        assert_eq!(
            broken("You were worse. Now you are losing.", one, (40, 39)),
            [Rule::Reader]
        );
        assert_eq!(broken(still, "Your chance to win: stays 40%", (40, 40)), []);
        // only a finished game is a checkmate
        let mate = "Checkmate: you won.";
        let hundred = "Your chance to win: 99% → 100%";
        assert_eq!(broken(mate, hundred, (99, 100)), []);
        assert_eq!(broken(mate, falls, (94, 13)), [Rule::Reader]);
        assert_eq!(broken("Winning → lost.", falls, (94, 13)), [Rule::Reader]);
        // the chance of the other side, told as nobody's
        assert_eq!(
            broken(down, "White's chance to win: 94% → 13%", (94, 13)),
            [Rule::Voice]
        );
        assert_eq!(
            stands("White was slightly worse, and still is."),
            Some((2, 2))
        );
        assert_eq!(stands("The game was level. Now it is level."), Some((3, 3)));
        assert_eq!(stands("Mate in 3 → winning."), None);
    }

    // Step 10br: the board plays the moves behind a sentence, and only saved ones
    #[test]
    fn s10br_8_a_film_plays_the_first_moves_of_the_line_it_is_from() {
        let step = |uci: &str| crate::route::Step {
            san: uci.into(),
            uci: uci.into(),
            fen: crate::model::Fen(String::new()),
            does: None,
        };
        let context = Context {
            lines: (
                vec!["e2e4".into(), "e7e5".into(), "g1f3".into()],
                vec!["d7d5".into(), "e4d5".into()],
            ),
            ..at_twenty()
        };
        let broken = |better: bool, moves: &[&str]| {
            let c = MoveExplanation {
                film: Some(crate::show::Film {
                    better,
                    steps: moves.iter().map(|m| step(m)).collect(),
                }),
                ..card("gxf4 slips.", "Bxd2. It wins their bishop on d2.")
            };
            let found = problems(&c, true, true, &allowed(&["gxf4", "Bxd2"]), &context);
            found.into_iter().map(|(rule, _)| rule).collect::<Vec<_>>()
        };
        assert_eq!(broken(true, &["e2e4", "e7e5"]), []);
        assert_eq!(broken(false, &["d7d5", "e4d5"]), []);
        // the other line, a move too many, and a film of one move
        assert_eq!(broken(false, &["e2e4", "e7e5"]), [Rule::Film]);
        assert_eq!(broken(false, &["d7d5", "e4d5", "d8d5"]), [Rule::Film]);
        assert_eq!(broken(true, &["e2e4"]), [Rule::Film]);
    }

    #[test]
    fn san_words_are_told_from_squares_and_ordinary_words() {
        for m in [
            "e4", "Nf3", "Bxd2", "exd5", "Qxe3+", "Rd1#", "O-O", "O-O-O", "e8=Q+", "Nbd7",
        ] {
            assert!(is_san(m), "{m}");
        }
        for w in [
            "better", "was", "a", "on", "e", "mate", "in", "3", "d", "the",
        ] {
            assert!(!is_san(w), "{w}");
        }
        assert_eq!(
            moves_named("Qxe3+ gives your queen away: your opponent takes it with Bxe3."),
            ["Qxe3+", "Bxe3"]
        );
        // a square after "on" is not a move
        assert_eq!(
            moves_named("it wins the bishop on d2 and keeps you winning."),
            Vec::<String>::new()
        );
        // nor is the square a pawn steps to (Step 10bo)
        assert_eq!(
            moves_named("After g4 a pawn can chase your knight by stepping to e4."),
            ["g4"]
        );
        // the squares of two pawns, and the one a king is driven to (Step 10br)
        assert_eq!(
            moves_named("Best play puts your pawns on d5 and e4:"),
            Vec::<String>::new()
        );
        assert_eq!(
            moves_named("Qh4+ gives 3 checks in a row and drives it out to b3."),
            ["Qh4+"]
        );
        assert_eq!(moves_named("Nd2 and e4 come later."), ["Nd2", "e4"]);
    }

    #[test]
    fn s10bo_a_sentence_that_names_nothing_and_a_silent_small_loss_go_red() {
        let ok = ["gxf4", "Bxd2"];
        let fine = "Bxd2. It wins their bishop on d2.";
        assert_eq!(rules(&card("gxf4 slips.", fine), true, &ok), []);
        for vague in [
            "gxf4 is a slip in an easy position. It loses a pawn.",
            "gxf4 gives up part of your lead.",
            "gxf4 hands your opponent the advantage.",
            "You were short of time here.",
        ] {
            assert!(
                rules(&card(vague, fine), true, &ok).contains(&Rule::Vague),
                "{vague}"
            );
        }
        assert!(
            rules(
                &card("gxf4 misses the only good move here.", fine),
                true,
                &ok
            )
            .is_empty()
        );
        for vague in ["keeps you winning", "keeps your lead", "loses less"] {
            let fix = format!("Bxd2. It {vague}.");
            assert!(
                rules(&card("gxf4 slips.", &fix), true, &ok).contains(&Rule::Vague),
                "{fix}"
            );
        }
        // the moves alone are enough only when the main line has named the better move, or the move
        // is a quiet one
        let quiet = "Kg2. Best play goes on like this:";
        assert_eq!(
            rules(&card("gxf4 slips.", quiet), true, &["gxf4", "Kg2"]),
            []
        );
        let moves = "Bxd2. Best play goes on like this:";
        assert!(rules(&card("gxf4 slips.", moves), true, &ok).contains(&Rule::BareFix));
        let named = "No single reason stands out: the engine likes Bxd2 better than gxf4.";
        assert_eq!(rules(&card(named, moves), true, &ok), []);
        // what it does, an answer it keeps and a mate are reasons too
        for reason in [
            "Bxd2. It wins their bishop on d2. Best play trades the queens:",
            "Bxd2. gxf4 can still be met with Bxd2. Best play goes on like this:",
            "Bxd2, checkmate in 8 moves whatever they play. It starts like this:",
            "Bxd2, checkmate in 2 moves whatever they play:",
        ] {
            assert_eq!(
                rules(&card("gxf4 slips.", reason), true, &ok),
                [],
                "{reason}"
            );
        }

        // a move that is not weak and lost three points
        let quiet = |little: Option<&str>| MoveExplanation {
            situation: "You were winning. Now you are losing.".into(),
            chance: "Your chance to win: 94% → 13%".into(),
            little: little.map(|why| crate::explain::Little {
                uci: "c1d2".into(),
                san: "Bxd2".into(),
                why: why.into(),
            }),
            ..MoveExplanation::default()
        };
        let at = |drop, best, mate| Context {
            played: "gxf4".into(),
            drop,
            best,
            mate,
            ..at_twenty()
        };
        let broken = |c: &MoveExplanation, context: &Context| -> Vec<Rule> {
            let found = problems(c, false, true, &allowed(&ok), context);
            found.into_iter().map(|(rule, _)| rule).collect()
        };
        let said = quiet(Some("It wins their bishop on d2."));
        assert_eq!(broken(&said, &at(3.0, false, false)), []);
        assert_eq!(broken(&quiet(None), &at(3.0, false, false)), [Rule::Little]);
        assert_eq!(broken(&said, &at(1.9, false, false)), [Rule::Little]);
        assert_eq!(broken(&said, &at(2.0 - 1e-12, false, false)), []);
        assert_eq!(broken(&quiet(None), &at(2.0, false, false)), []);
        assert_eq!(broken(&quiet(None), &at(3.0, true, false)), []);
        assert_eq!(broken(&quiet(None), &at(3.0, false, true)), []);
        // its reason is held to the same rules
        let bad = quiet(Some("It wins their knight on h8."));
        assert_eq!(broken(&bad, &at(3.0, false, false)), [Rule::Pieces]);
    }

    #[test]
    fn s10bo_5_a_played_second_choice_keeps_the_score_of_its_own_line() {
        let next = PlyEval::bare(81, Eval::Mate(-7));
        let mut row = PlyEval::bare(80, Eval::Cp(-755));
        row.second_best_uci = Some("b5a4".into());
        // a row from before the runner-up's score was saved
        assert_eq!(played_eval(&row, &next, "b5a4"), Eval::Mate(-7));
        row.second = Some(Eval::Cp(-963));
        assert_eq!(played_eval(&row, &next, "b5a4"), Eval::Cp(-963));
        assert_eq!(played_eval(&row, &next, "b5b6"), Eval::Mate(-7));
    }

    #[test]
    fn each_rule_goes_red_on_its_own_break() {
        let ok = ["gxf4", "Bxd2"];
        let fine = "Bxd2. It wins their bishop on d2.";
        // a line and its reason are fine; a third sentence, or two about the better move, is not
        assert_eq!(rules(&card("gxf4 slips. It loses.", fine), true, &ok), []);
        assert!(
            rules(&card("gxf4 slips. It loses. Again.", fine), true, &ok)
                .contains(&Rule::Sentences)
        );
        assert!(
            rules(
                &card(
                    "gxf4 slips.",
                    "Bxd2. It wins. Really. Best play goes on like this:"
                ),
                true,
                &ok
            )
            .contains(&Rule::Sentences)
        );
        // the words before the moves come last, and nothing else ends with a colon
        for bad in [
            "Bxd2. Best play goes on like this: It wins.",
            "Bxd2: it wins.",
        ] {
            assert!(
                rules(&card("gxf4 slips.", bad), true, &ok).contains(&Rule::Sentences),
                "{bad}"
            );
        }
        assert!(
            rules(&card("gxf4 slips:", fine), true, &ok).contains(&Rule::Sentences),
            "only a fix leads moves in"
        );
        // a pawn the line puts somewhere is on a board of that line
        let lead = "Bxd2. It wins their bishop on d2. Best play puts a pawn on e4:";
        assert!(rules(&card("gxf4 slips.", lead), true, &ok).contains(&Rule::Pieces));
        // a piece that is not there
        assert!(
            rules(
                &card("gxf4 leaves your knight on h8 hanging.", fine),
                true,
                &ok
            )
            .contains(&Rule::Pieces)
        );
        // no full stop
        assert!(rules(&card("gxf4 slips", fine), true, &ok).contains(&Rule::Sentences));
        // over 20 words
        let long = format!("gxf4 {}.", "slips ".repeat(25).trim_end());
        assert!(rules(&card(&long, fine), true, &ok).contains(&Rule::Words));
        // a bracket, a percentage, a score
        for bad in [
            "gxf4 slips (a lot).",
            "gxf4 loses 20% of the game.",
            "gxf4 drops to -5.1 at once.",
            "gxf4 slips: win chance falls.",
        ] {
            assert!(
                rules(&card(bad, fine), true, &ok).contains(&Rule::Numbers),
                "{bad}"
            );
        }
        // a bare fix
        let mut bare = card("gxf4 slips.", fine);
        bare.fix = Some("Bxd2.".into());
        assert!(rules(&bare, true, &ok).contains(&Rule::BareFix));
        bare.fix = None;
        assert!(rules(&bare, true, &ok).contains(&Rule::BareFix));
        // "it changed almost nothing" is only for under 2 points
        bare.main = Some("It changed almost nothing.".into());
        assert!(rules(&bare, true, &ok).contains(&Rule::BareFix));
        let small = Context {
            drop: 1.0,
            ..at_twenty()
        };
        assert!(problems(&bare, true, true, &allowed(&ok), &small).is_empty());
        // the point of view
        assert!(rules(&card("gxf4 lets White back in.", fine), true, &ok).contains(&Rule::Voice));
        assert!(rules(&card("gxf4 keeps their lead.", fine), false, &ok).contains(&Rule::Voice));
        assert!(rules(&card("gxf4 lets you back in.", fine), false, &ok).contains(&Rule::Voice));
        // a move the lines do not hold
        assert!(rules(&card("gxf4 slips: Qh5 wins.", fine), true, &ok).contains(&Rule::Moves));
    }
}
