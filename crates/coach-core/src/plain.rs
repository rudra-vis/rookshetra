//! Plain sentences (Step 10av): every sentence the app writes about a move comes from a fixed
//! template in this file, filled with numbers the app computed and moves the engine stored. There
//! is no model text anywhere in it. The rules, in short (docs/explain.md has them with every
//! template):
//!
//! - A card is: the verdict, how the reader stood and stands, their chance to win with the score,
//!   why the move was weak and what was better. A sentence has at most [`MAX_WORDS`] words, no
//!   brackets and no score or percentage; those live on the line of the chance.
//! - Every number counts for the reader's side, whoever moved, as on the chart (Step 10br).
//! - The point of view is the person's: their moves say "you" and "your", the other side says
//!   "your opponent" or "they", and "your opponent's" or "their" (Step 10bo: the sentences of the
//!   approved preview). Only when no side is known (a study game) are the colours named.
//! - A move is named only when it is the played move, the engine's better move, or a move of a
//!   stored engine line.

use crate::bait::Cost;
use crate::because::{Because, Counted};
use crate::explain::Fact;
use crate::explain::words::{color_name, piece_at, role_name};
use crate::model::Eval;
use crate::route::Reach;
use crate::why::{FixKind, Reason};
use shakmaty::{Color, Role, Square};

/// The longest a sentence may be, in words.
pub const MAX_WORDS: usize = 20;

/// Who is speaking about whom: the side that moved and the side the person played (when known).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    pub mover: Color,
    pub me: Option<Color>,
}

impl Voice {
    pub fn new(mover: Color, me: Option<Color>) -> Voice {
        Voice { mover, me }
    }

    /// The same from the app's own colours, for callers that do not use the board library.
    pub fn of(mover: crate::model::Color, me: Option<crate::model::Color>) -> Voice {
        let board = |c| match c {
            crate::model::Color::White => Color::White,
            crate::model::Color::Black => Color::Black,
        };
        Voice::new(board(mover), me.map(board))
    }

    /// The side the numbers of a card count for: the person's, or White's when it is not known, as
    /// on the chart (Step 10br).
    pub fn reader(&self) -> Color {
        self.me.unwrap_or(Color::White)
    }

    /// "you", "your opponent", or "White" when the person's side is not known.
    pub fn name(&self, side: Color) -> String {
        match self.me {
            Some(c) if c == side => "you".to_owned(),
            Some(_) => "your opponent".to_owned(),
            None => color_name(side).to_owned(),
        }
    }

    /// "your", "your opponent's", or "White's".
    pub fn poss(&self, side: Color) -> String {
        match self.me {
            Some(c) if c == side => "your".to_owned(),
            Some(_) => "your opponent's".to_owned(),
            None => format!("{}'s", color_name(side)),
        }
    }

    /// A present-tense verb for a side: "you take", "your opponent takes", "White takes".
    pub fn does(&self, side: Color, verb: &str) -> String {
        if self.me == Some(side) {
            format!("you {verb}")
        } else {
            format!("{} {verb}s", self.name(side))
        }
    }

    /// "you have", "your opponent has", "White has".
    pub fn has(&self, side: Color) -> String {
        if self.me == Some(side) {
            "you have".to_owned()
        } else {
            format!("{} has", self.name(side))
        }
    }

    /// "you play", "your opponent plays", "Black plays".
    pub fn plays(&self, side: Color) -> String {
        self.does(side, "play")
    }

    /// "you were", "your opponent was", "White was".
    pub fn was(&self, side: Color) -> String {
        if self.me == Some(side) {
            "you were".to_owned()
        } else {
            format!("{} was", self.name(side))
        }
    }

    /// "you", "they", or "White": the short form (Step 10bo).
    pub fn they(&self, side: Color) -> String {
        match self.me {
            Some(c) if c == side => "you".to_owned(),
            Some(_) => "they".to_owned(),
            None => color_name(side).to_owned(),
        }
    }

    /// "you", "them", or "White".
    pub fn them(&self, side: Color) -> String {
        match self.me {
            Some(c) if c != side => "them".to_owned(),
            _ => self.they(side),
        }
    }

    /// "your", "their", or "White's".
    pub fn their(&self, side: Color) -> String {
        match self.me {
            Some(c) if c == side => "your".to_owned(),
            Some(_) => "their".to_owned(),
            None => format!("{}'s", color_name(side)),
        }
    }

    /// "you stay", "they stay", "White stays": a verb after the short form.
    fn they_do(&self, side: Color, many: &str, one: &str) -> String {
        let verb = if self.me.is_none() { one } else { many };
        format!("{} {verb}", self.they(side))
    }

    fn other(&self) -> Color {
        !self.mover
    }
}

/// The first letter in capitals.
pub fn cap(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// How many words a sentence has.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

// ---------------------------------------------------------------------------------------------
// the situation and the numbers
// ---------------------------------------------------------------------------------------------

/// A score from the mover's view in words: "winning", "slightly better", "level", "lost",
/// "mate in 3", "mated in 2".
pub fn level(e: Eval) -> String {
    match e {
        Eval::Mate(n) if n > 0 => format!("mate in {n}"),
        Eval::Mate(0) => "mated".to_owned(),
        Eval::Mate(n) => format!("mated in {}", -i32::from(n)),
        Eval::Cp(cp) => match cp {
            300.. => "winning",
            100..=299 => "better",
            30..=99 => "slightly better",
            -29..=29 => "level",
            -99..=-30 => "slightly worse",
            -299..=-100 => "worse",
            _ => "lost",
        }
        .to_owned(),
    }
}

/// How the reader stands, from their own view of a score: a word of [`level`], "losing" for lost,
/// and a mate as winning or losing.
fn stands_as(e: Eval) -> String {
    match (e, level(e).as_str()) {
        (Eval::Mate(n), _) if n > 0 => "winning".to_owned(),
        (Eval::Mate(_), _) | (_, "lost") => "losing".to_owned(),
        (_, word) => word.to_owned(),
    }
}

/// The card's first line (Step 10br): "You were losing, and you still are." or "You were winning.
/// Now it is level." Both scores are the reader's view, whoever moved.
pub fn situation(before: Eval, after: Eval, v: &Voice) -> String {
    let (was, now) = (stands_as(before), stands_as(after));
    let you = v.me.is_some();
    let stood = match was.as_str() {
        "level" => "The game was level".to_owned(),
        word if you => format!("You were {word}"),
        word => format!("White was {word}"),
    };
    if was == now {
        let still = match was.as_str() {
            "level" => "it still is",
            _ if you => "you still are",
            _ => "still is",
        };
        return format!("{stood}, and {still}.");
    }
    let then = match now.as_str() {
        "level" => "it is level".to_owned(),
        word if you => format!("you are {word}"),
        word => format!("White is {word}"),
    };
    format!("{stood}. Now {then}.")
}

/// The first line of the move that ends the game: "Checkmate: you won."
pub fn checkmate(winner: Color, v: &Voice) -> String {
    match v.me {
        Some(me) => format!(
            "Checkmate: you {}.",
            if me == winner { "won" } else { "lost" }
        ),
        None => format!("Checkmate: {} won.", color_name(winner)),
    }
}

/// "Your chance to win: 10% → 23%", or "stays 100%" when the two read the same.
pub fn chance(before: u8, after: u8, v: &Voice) -> String {
    let whose = if v.me.is_some() { "Your" } else { "White's" };
    if before == after {
        format!("{whose} chance to win: stays {after}%")
    } else {
        format!("{whose} chance to win: {before}% → {after}%")
    }
}

/// A score as the bar has it, White's view ("+1.2", "−0.6"); a mate says whose it is.
fn bar_score(white: Eval, v: &Voice) -> String {
    match white {
        Eval::Cp(cp) => {
            // rounded to tenths first, so -0.03 reads 0.0 and not -0.0
            let tenths = (f64::from(cp) / 10.0).round();
            if tenths == 0.0 {
                "0.0".to_owned()
            } else {
                format!("{:+.1}", tenths / 10.0).replace('-', "\u{2212}")
            }
        }
        Eval::Mate(0) => "checkmate".to_owned(),
        Eval::Mate(n) => {
            let side = if n > 0 { Color::White } else { Color::Black };
            let moves = n.unsigned_abs();
            match v.me {
                Some(me) if me == side => format!("mate in {moves}"),
                Some(_) => format!("they mate in {moves}"),
                None => format!("{} mates in {moves}", color_name(side)),
            }
        }
    }
}

/// "score −5.9 → −3.3": the bar before and after the move; `after` is `None` when the
/// move gave checkmate.
pub fn score(before: Eval, after: Option<Eval>, v: &Voice) -> String {
    let was = bar_score(before, v);
    let now = after.map_or_else(|| "checkmate".to_owned(), |e| bar_score(e, v));
    if was == now {
        format!("score {now}")
    } else {
        format!("score {was} → {now}")
    }
}

/// A win chance as every line and box prints it: whole points, 0 to 100 (Step 10bo).
pub fn percent(chance: f64) -> u8 {
    // the float-to-integer cast stops at 0 and 255 by itself; a chance is never above 100
    chance.round().min(100.0) as u8
}

// ---------------------------------------------------------------------------------------------
// the main sentence of a weak move: its 10an reason
// ---------------------------------------------------------------------------------------------

/// A forced mate was there and the move let it go; how long it was stands with the better move.
pub fn main_mate_gone(san: &str) -> String {
    format!("{san} lets a forced checkmate go.")
}

/// A forced mate was there and the move still wins, but slower (Step 10bl).
pub fn main_mate_slower() -> String {
    "Still a forced mate, only slower.".to_owned()
}

/// The same for a weak move, which is asked why: how many moves the mate takes now, in the number the
/// bar shows (Step 10bo).
pub fn main_mate_takes(san: &str, before: u32, after: u32) -> String {
    if after == before {
        // the bar shows the same number again: this move was one for nothing (Step 10br)
        return format!("{san} still wins, but the mate now takes one move more.");
    }
    format!("{san} still wins, but the mate now takes {after} moves, not {before}.")
}

/// The side that is being mated played another move than the longest defence, and it is no worse
/// for it (Step 10bo).
pub fn main_lost_either_way() -> String {
    "Lost either way.".to_owned()
}

/// The side that was being mated made the mate as long as it could.
pub fn main_longest_defence(san: &str, v: &Voice, n: u32) -> String {
    format!(
        "{san} holds out longest: {} still need{} all {n} moves.",
        v.name(v.other()),
        if v.me == Some(v.other()) { "" } else { "s" }
    )
}

/// A capture that loses material when both sides take back. `gave`: the capturing piece, when the
/// exchange takes it; `back`: the stored answer, when it takes back on the same square.
pub fn main_greedy(
    san: &str,
    v: &Voice,
    taken: Role,
    square: Square,
    gave: Option<Role>,
    back: Option<&str>,
) -> String {
    let takes = format!("{san} takes {}", piece_at(taken, square));
    match (back, gave) {
        (Some(r), Some(g)) => format!(
            "{takes}, but {} back with {r}: that costs {} {}.",
            v.does(v.other(), "take"),
            v.poss(v.mover),
            role_name(g)
        ),
        (Some(r), None) => format!(
            "{takes}, but {} back with {r} and the exchange loses material.",
            v.does(v.other(), "take")
        ),
        (None, Some(g)) => format!(
            "{takes}, but the exchange costs {} {}.",
            v.poss(v.mover),
            role_name(g)
        ),
        (None, None) => format!("{takes}, but the exchange on {square} loses material."),
    }
}

/// The move leaves a piece to be taken. `moved`: it is the piece that moved. `reply`: the stored
/// answer, when it takes that piece.
pub fn main_hung(
    san: &str,
    v: &Voice,
    piece: Role,
    square: Square,
    moved: bool,
    reply: Option<&str>,
) -> String {
    let base = if moved {
        format!("{san} gives {} {} away", v.poss(v.mover), role_name(piece))
    } else {
        format!(
            "{san} leaves {} {} on {square} hanging",
            v.poss(v.mover),
            role_name(piece)
        )
    };
    match reply {
        Some(r) => format!("{base}: {} it with {r}.", v.does(v.other(), "take")),
        None => format!("{base}."),
    }
}

/// A piece was under attack and the move did not help it. `taken`: the piece the stored answer
/// takes and the answer.
pub fn main_ignored(san: &str, v: &Voice, taken: Option<(Role, Square, &str)>) -> String {
    match taken {
        Some((piece, square, reply)) => format!(
            "{san} ignores the threat to {} {} on {square}: {} it with {reply}.",
            v.poss(v.mover),
            role_name(piece),
            v.does(v.other(), "take")
        ),
        None => format!("{san} ignores a threat to {} pieces.", v.poss(v.mover)),
    }
}

pub fn main_only_move(san: &str) -> String {
    format!("{san} misses the only good move here.")
}

/// What a card may say a side has, from the same words as the situation line (Step 10bl).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// "winning", or a forced mate for the mover.
    Winning,
    /// "better".
    Better,
    /// "slightly better".
    SlightlyBetter,
    /// "level".
    Level,
    /// "slightly worse".
    SlightlyWorse,
    /// "worse", "lost" or mated.
    Behind,
}

/// The standing of a score in the mover's view.
pub fn standing(e: Eval) -> Standing {
    match level(e).as_str() {
        "winning" => Standing::Winning,
        "better" => Standing::Better,
        "slightly better" => Standing::SlightlyBetter,
        "level" => Standing::Level,
        "slightly worse" => Standing::SlightlyWorse,
        word if word.starts_with("mate in") => Standing::Winning,
        _ => Standing::Behind,
    }
}

// ---------------------------------------------------------------------------------------------
// why a move is weak, or another one a little better (Step 10bl; since Step 10bo the reason is
// the sentence itself, in the words of the approved preview)
// ---------------------------------------------------------------------------------------------

/// A move graded weak that gave up under 2 points, with no reason to name.
pub fn no_change() -> String {
    "It changed almost nothing.".to_owned()
}

/// Said of the engine's own move, or one as good, when the chart moves all the same (Step 10br).
pub fn saw_further() -> String {
    "The move itself changed nothing: the computer saw further once it was played.".to_owned()
}

/// "forks the queen on f3 and the rook on c2": what an answer does.
fn answer_does(fact: &Fact, v: &Voice) -> String {
    match fact {
        // what the taking piece costs is not what makes the move weak
        Fact::Takes { piece, square, .. } => format!("takes {}", piece_at(*piece, *square)),
        _ => fact_phrase(v, fact),
    }
}

/// "3 knights and bishops at home", "a knight or bishop at home".
fn at_home(n: u32) -> String {
    match n {
        1 => "a knight or bishop at home".to_owned(),
        n => format!("{n} knights and bishops at home"),
    }
}

fn counted_words(counted: &Counted, san: &str, v: &Voice) -> String {
    let (mine, theirs) = (v.mover, v.other());
    let (my, them) = (v.their(mine), v.their(theirs));
    match counted {
        Counted::PawnChases {
            best, piece, step, ..
        } => format!(
            "After {san} a pawn can chase {my} {} by stepping to {step}. After {best} it can't.",
            role_name(*piece)
        ),
        Counted::LessSpace { best } => {
            format!("{best} takes more space for {my} pawns than {san}.")
        }
        Counted::LessCentre { best, than, now } => format!(
            "After {best} {my} pieces and pawns cover the middle four squares {than} times, after {san} {now} times."
        ),
        Counted::LessRoom { best, than, now } => format!(
            "{best} gives {my} pieces more room: {than} squares, against {now} after {san}."
        ),
        Counted::LeavesLoose {
            best,
            piece,
            square,
        } => format!(
            "{best} attacks {}, {san} does not.",
            piece_at(*piece, *square)
        ),
        Counted::TheirSpace { best } => {
            format!("After {best}, {them} pawns hold less space than after {san}.")
        }
        Counted::NotCastled { best, can_still } if *can_still => {
            format!("A few moves after {best} {my} king is castled, after {san} it is not.")
        }
        Counted::NotCastled { best, .. } => format!(
            "A few moves after {san} {} no longer castle, unlike after {best}.",
            v.they_do(mine, "can", "can")
        ),
        Counted::MoreAtHome { best, than, now } => {
            let after = match than {
                0 => "none".to_owned(),
                n => format!("only {n}"),
            };
            format!(
                "A few moves after {san} {} {}, after {best} {after}.",
                v.they_do(mine, "still have", "still has"),
                at_home(*now)
            )
        }
        Counted::LessRoomLater { best, than, now } => format!(
            "A few moves after {best} {my} pieces have {than} squares to go to, after {san} {now}."
        ),
        Counted::TheirSpaceLater { best } => {
            format!("A few moves after {best}, {them} pawns hold less space than after {san}.")
        }
    }
}

/// The played move and the engine's better one, as a reason names them. `lead`: how the sentence
/// starts, the move or "It" after a sentence that has just named it.
#[derive(Debug, Clone, Copy)]
pub struct Moves<'a> {
    pub lead: &'a str,
    pub san: &'a str,
    pub best: Option<&'a str>,
}

/// Why a weak move is weak, or, with `little`, why the engine likes another move a little better:
/// it stands alone, and says so when nothing on the board stands out.
pub fn why(why: &Because, m: &Moves<'_>, v: &Voice, little: bool) -> String {
    let (lead, san, mine) = (m.lead, m.san, v.mover);
    match why {
        Because::Answer { reply, fact } => {
            let head = format!("{lead} lets {} play {reply}, which", v.them(v.other()));
            let text = format!("{head} {}.", answer_does(fact, v));
            match fact {
                // one that would be too long drops its last part: the second piece of a fork
                Fact::Fork { first, .. } if word_count(&text) > MAX_WORDS => {
                    format!("{head} attacks {}.", piece_at(first.0, first.1))
                }
                _ => text,
            }
        }
        Because::Bait { piece, cost, .. } => format!(
            "{lead} takes the {}, but {}.",
            role_name(*piece),
            cost_words(cost, v)
        ),
        Because::Loses { points, moves } => format!(
            "{lead} loses {} {}.",
            material_words(*points),
            moves_words(*moves)
        ),
        Because::Misses {
            best,
            points,
            moves,
        } => {
            let wins = format!("wins {} {}", material_words(*points), moves_words(*moves));
            if little {
                format!("{best} {wins}.")
            } else {
                format!("{lead} misses {best}, which {wins}.")
            }
        }
        Because::Sooner {
            best,
            points,
            moves,
        } => format!(
            "{best} wins {} {}, {} only later.",
            material_words(*points),
            moves_words(*moves),
            m.san
        ),
        Because::Gone { reply, answer } => format!(
            "{lead} takes away {} answer to {reply}: {} {answer}.",
            v.their(mine),
            v.they_do(mine, "no longer have", "no longer has")
        ),
        Because::Checked { times } => format!(
            "{lead} leaves {} king open: {times} checks come in the next 3 moves.",
            v.their(mine)
        ),
        Because::CentreToo { best, both } => format!(
            "{lead} {}. {best} does that too, and takes space in the centre.",
            both.join(" and ")
        ),
        Because::Counted(counted) => counted_words(counted, san, v),
        Because::Chases { best, checks, to } => {
            let king = v.their(v.other());
            let checks = format!("{best} gives {checks} checks in a row");
            match (little, to) {
                (true, Some(to)) => format!("{checks} and drives {king} king out to {to}."),
                (true, None) => format!("{checks}."),
                (false, Some(to)) => {
                    format!("{lead} lets {king} king off. {checks} and drives it out to {to}.")
                }
                (false, None) => format!("{lead} lets {king} king off. {checks}."),
            }
        }
        Because::Nothing => match m.best {
            // "A little better: Nd2." stands before it
            Some(best) if !little => {
                format!("No single reason stands out: the engine likes {best} better than {san}.")
            }
            _ => "No single reason stands out.".to_owned(),
        },
    }
}

/// One fact about a move as the end of a sentence that starts with the move ("takes the knight on
/// f4"). Used for a move that is not weak and for the move map's hover.
pub fn fact_phrase(v: &Voice, fact: &Fact) -> String {
    match fact {
        Fact::Mates => "gives checkmate".to_owned(),
        Fact::Takes {
            piece,
            square,
            for_role,
            ..
        } => match for_role {
            Some(r) => format!(
                "takes {} for a {}",
                piece_at(*piece, *square),
                role_name(*r)
            ),
            None => format!("takes {}", piece_at(*piece, *square)),
        },
        Fact::Fork { first, second, .. } => format!(
            "forks {} and {}",
            piece_at(first.0, first.1),
            piece_at(second.0, second.1)
        ),
        Fact::Check => "gives check".to_owned(),
        Fact::Threatens { piece, square } => format!("threatens {}", piece_at(*piece, *square)),
        Fact::LeavesPiece {
            piece,
            square,
            owner,
            ..
        } => format!(
            "leaves {} {} on {square} hanging",
            v.poss(*owner),
            role_name(*piece)
        ),
        Fact::Castles { kingside } => {
            format!(
                "castles {}",
                if *kingside { "kingside" } else { "queenside" }
            )
        }
        Fact::Promotes { to } => format!("promotes to a {}", role_name(*to)),
    }
}

/// What stands over the better move's line (Step 10br): "Best play puts your pawns on d5 and e4:", or
/// "Best play goes on like this:" when the line reaches nothing worth saying. A sentence too long
/// drops its last part.
pub fn best_play(reaches: &[Reach], v: &Voice) -> String {
    let mine = v.mover;
    let my = v.their(mine);
    let said = |reach: &Reach| match reach {
        Reach::Mates => "gives checkmate".to_owned(),
        Reach::Wins(points) => format!("wins {} {}", v.them(mine), material_words(*points)),
        Reach::Castled => format!("gets {my} king castled"),
        Reach::QueensTraded => "trades the queens".to_owned(),
        Reach::Pawns(squares) => {
            let mut names: Vec<String> = squares.iter().map(ToString::to_string).collect();
            names.sort();
            match names.as_slice() {
                [one] => format!("puts a pawn on {one}"),
                many => format!("puts {my} pawns on {}", many.join(" and ")),
            }
        }
        Reach::BringsOut(roles) => match roles.as_slice() {
            [one] => format!("brings {my} {} out", role_name(*one)),
            [a, b] if a == b => format!("brings both {my} {}s out", role_name(*a)),
            [a, b] => format!("brings {my} {} and {} out", role_name(*a), role_name(*b)),
            [_, _, _] => format!("brings three of {my} pieces out"),
            many => format!("brings {} of {my} pieces out", many.len()),
        },
    };
    let mut parts: Vec<String> = reaches.iter().map(said).collect();
    while !parts.is_empty() {
        let text = format!("Best play {}:", parts.join(" and "));
        if word_count(&text) <= MAX_WORDS || parts.len() == 1 {
            return text;
        }
        parts.pop();
    }
    "Best play goes on like this:".to_owned()
}

/// One fact about a move that is not weak: "Nf3 takes the knight on f4."
pub fn main_fact(san: &str, v: &Voice, fact: &Fact) -> String {
    format!("{san} {}.", fact_phrase(v, fact))
}

// ---------------------------------------------------------------------------------------------
// the fix: the better move and one reason
// ---------------------------------------------------------------------------------------------

/// What a better move wins, as the end of "it ...". `None` when the fact is not a win (a trade is
/// not winning a piece: only a capture that nets 2 or more is).
pub fn wins_part(fact: &Fact, v: &Voice) -> Option<String> {
    let victim = v.their(!v.mover);
    match fact {
        Fact::Mates => Some("gives checkmate".to_owned()),
        Fact::Takes {
            piece,
            square,
            for_role,
            net,
        } if *net >= 2 => Some(match for_role {
            Some(r) => format!(
                "wins {victim} {} on {square} for a {}",
                role_name(*piece),
                role_name(*r)
            ),
            None => format!("wins {victim} {} on {square}", role_name(*piece)),
        }),
        Fact::Fork { first, second, .. } => Some(format!(
            "forks {victim} {} on {} and {} on {}",
            role_name(first.0),
            first.1,
            role_name(second.0),
            second.1
        )),
        _ => None,
    }
}

/// "a pawn", "a piece", "a rook's worth", "a queen's worth", else the points.
/// "a pawn and a rook", "two pawns".
fn pieces_words(roles: &[Role]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for role in [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
    ] {
        let name = role_name(role);
        match roles.iter().filter(|r| **r == role).count() {
            0 => {}
            1 => parts.push(format!("a {name}")),
            2 => parts.push(format!("two {name}s")),
            3 => parts.push(format!("three {name}s")),
            n => parts.push(format!("{n} {name}s")),
        }
    }
    match parts.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// What a capture that was not free costs its side: "then you lose a pawn and a rook" (Step 10bq).
fn cost_words(cost: &Cost, v: &Voice) -> String {
    let (me, them) = (v.mover, v.other());
    match cost {
        Cost::Mate(n) => format!("then {} mate in {n}", v.they_do(them, "have", "has")),
        Cost::Pieces { lost, won } => {
            let loses = format!(
                "then {} {}",
                v.they_do(me, "lose", "loses"),
                pieces_words(lost)
            );
            if won.is_empty() {
                loses
            } else {
                format!("{loses} for {}", pieces_words(won))
            }
        }
    }
}

/// "Can you take the knight?" (Step 10bq); a pawn is one of many, so its square is said. `v`
/// speaks for the side that could take.
pub fn can_take(piece: Role, square: Square, v: &Voice) -> String {
    let what = match piece {
        Role::Pawn => piece_at(piece, square),
        _ => format!("the {}", role_name(piece)),
    };
    format!("Can {} take {what}?", v.they(v.mover))
}

/// "No: fxe5 wins it, but then you lose a pawn and a rook." `whole`: nothing takes back. `None`
/// for a reason that does not say why the capture is wrong.
pub fn cannot_take(san: &str, why: &Because, whole: bool, v: &Voice) -> Option<String> {
    let but = match why {
        Because::Bait { cost, .. } => cost_words(cost, v),
        Because::Answer { reply, fact } => format!("then {reply} {}", answer_does(fact, v)),
        Because::Checked { times } => format!(
            "it leaves {} king open to {times} checks in 3 moves",
            v.their(v.mover)
        ),
        _ => return None,
    };
    let takes = if whole { "wins" } else { "takes" };
    Some(format!("No: {san} {takes} it, but {but}."))
}

/// "attacks your king and your rook on h8" (Step 10bq). `v` speaks for the side that attacks.
pub fn attacks_both(v: &Voice, first: (Role, Square), second: (Role, Square)) -> String {
    let whose = v.their(v.other());
    let one = |(role, square): (Role, Square)| match role {
        Role::King => format!("{whose} king"),
        _ => format!("{whose} {} on {square}", role_name(role)),
    };
    format!("attacks {} and {}.", one(first), one(second))
}

fn material_words(points: i32) -> String {
    match points {
        1 => "a pawn".to_owned(),
        3 => "a piece".to_owned(),
        5 => "a rook's worth".to_owned(),
        9 => "a queen's worth".to_owned(),
        n => format!("{n} points of material"),
    }
}

fn moves_words(n: u32) -> String {
    if n == 1 {
        "at once".to_owned()
    } else {
        format!("within {n} moves")
    }
}

/// What the better move keeps, from the score after it (the mover's view): the end of "it ...",
/// in the words of the situation line, so the two never disagree (Step 10bl).
pub fn keeps_part(after_best: Eval, v: &Voice) -> String {
    match standing(after_best) {
        Standing::Winning => format!("keeps {} winning", v.name(v.mover)),
        Standing::Better | Standing::SlightlyBetter => format!("keeps {} lead", v.poss(v.mover)),
        Standing::Level => "keeps the game level".to_owned(),
        Standing::SlightlyWorse | Standing::Behind => "loses less".to_owned(),
    }
}

/// One reason (10ai) as the end of "it ...". Numbers stay out: the scores are on the numbers line.
pub fn reason_part(reason: &Reason, v: &Voice) -> String {
    match reason {
        Reason::Mates { in_moves } => format!("forces mate in {in_moves}"),
        Reason::WinsMaterial { what, in_moves } => {
            format!("wins {} {}", material_words(*what), moves_words(*in_moves))
        }
        Reason::StopsThreat { piece, square, how } => {
            let name = role_name(*piece);
            let owner = v.poss(v.mover);
            match how {
                FixKind::MoveAway => {
                    format!("moves {owner} {name} on {square} out of attack")
                }
                FixKind::Block => {
                    format!("blocks the attack on {owner} {name} on {square}")
                }
                FixKind::Defend => format!("saves {owner} {name} on {square}"),
            }
        }
        Reason::MakesThreat { piece, square } => format!(
            "threatens {} {} on {square}",
            v.poss(!v.mover),
            role_name(*piece)
        ),
        Reason::KeepsLead { now, .. } => keeps_part(*now, v),
    }
}

/// "It brings the knight out and gives check.": what the better move does. The second thing goes when
/// the sentence would be too long; `None` for nothing to say.
pub fn it_does(does: &[String]) -> Option<String> {
    let first = does.first()?;
    let all = format!("It {}.", does.join(" and "));
    Some(if word_count(&all) <= MAX_WORDS {
        all
    } else {
        format!("It {first}.")
    })
}

/// The same after a move that took an answer away: that answer is still there.
pub fn still_answered(reply: &str, answer: &str) -> String {
    format!("{reply} can still be met with {answer}.")
}

/// The reason a move is a little better, said after its name (Step 10br): "e4 takes more space for
/// their pawns than c3." as "It takes more space for their pawns than c3."
pub fn its(why: &str, best_san: &str) -> String {
    match why.strip_prefix(best_san).and_then(|r| r.strip_prefix(' ')) {
        Some(rest) => format!("It {rest}"),
        None => why.to_owned(),
    }
}

/// What stands after "Better:" (Step 10br): "Nf3. It brings the knight out. Best play goes on like
/// this:" `says`: what the move does; `lead`: how the moves under it are led in, when there are any.
pub fn better(best_san: &str, says: Option<&str>, lead: Option<&str>) -> String {
    let mut out = format!("{best_san}.");
    for part in [says, lead].into_iter().flatten() {
        out.push(' ');
        out.push_str(part);
    }
    out
}

/// The same for a move that forces mate in `n`: "Ne5, checkmate in 8 moves whatever they play. It
/// starts like this:" `whole`: every move of it stands under the sentence; `None`: none of them do.
pub fn better_mate(best_san: &str, n: u32, whole: Option<bool>, v: &Voice) -> String {
    if n <= 1 {
        return format!("{best_san}. It gives checkmate.");
    }
    let play = format!("whatever {}", v.they_do(v.other(), "play", "plays"));
    let head = format!("{best_san}, checkmate in {n} moves {play}");
    match whole {
        Some(true) => format!("{head}:"),
        Some(false) => format!("{head}. It starts like this:"),
        None => format!("{head}."),
    }
}

// ---------------------------------------------------------------------------------------------
// the move map's hover
// ---------------------------------------------------------------------------------------------

/// The answer the engine expects to a candidate move: "Black answers Qxe5, taking the knight."
pub fn hover_answer(who: &str, reply: &str, takes: Option<Role>) -> String {
    match takes {
        Some(r) => format!("{who} answers {reply}, taking the {}.", role_name(r)),
        None => format!("{who} answers {reply}, giving checkmate."),
    }
}

// ---------------------------------------------------------------------------------------------
// the weakness profile (Step 10r): every line has its counts beside its rate
// ---------------------------------------------------------------------------------------------

use crate::movefacts::MistakeReason;

/// "silly moves in easy positions": a reason as the end of a sentence.
pub fn reason_phrase(reason: MistakeReason) -> &'static str {
    match reason {
        MistakeReason::MissedMate => "missed mates",
        MistakeReason::GreedyCapture => "greedy captures",
        MistakeReason::HungPiece => "hung pieces",
        MistakeReason::IgnoredThreat => "ignored threats",
        MistakeReason::MissedOnlyMove => "missed only moves",
        MistakeReason::MissedWin => "missed wins",
        MistakeReason::TimeTrouble => "moves made in time trouble",
        MistakeReason::Silly => "silly moves in easy positions",
        MistakeReason::Other => "other mistakes",
    }
}

/// The reason as a short title for a bar or a card: "Ignored a threat".
pub fn reason_title(reason: MistakeReason) -> &'static str {
    match reason {
        MistakeReason::MissedMate => "Missed a mate",
        MistakeReason::GreedyCapture => "Greedy capture",
        MistakeReason::HungPiece => "Hung a piece",
        MistakeReason::IgnoredThreat => "Ignored a threat",
        MistakeReason::MissedOnlyMove => "Missed the only move",
        MistakeReason::MissedWin => "Missed a win",
        MistakeReason::TimeTrouble => "Moved in time trouble",
        MistakeReason::Silly => "Silly move",
        MistakeReason::Other => "Other mistake",
    }
}

/// One bar of the Progress page: "Silly move: 5.8% lately (116 of 2,000), 10.6% before (212 of
/// 2,000). Better." The rate is the group's weak moves out of the moves it is a rate of. `verdict` is `better`, `worse` or `same`; `None` rates say so.
pub fn progress_bar(label: &str, recent: (u32, u32), before: (u32, u32), verdict: &str) -> String {
    let rate =
        |(hits, base): (u32, u32)| (base > 0).then(|| f64::from(hits) * 100.0 / f64::from(base));
    match (rate(recent), rate(before)) {
        (Some(r), Some(b)) => format!(
            "{label}: {}% lately ({} of {}), {}% before ({} of {}). {}.",
            one(r),
            thousands(recent.0),
            thousands(recent.1),
            one(b),
            thousands(before.0),
            thousands(before.1),
            match verdict {
                "better" => "Better",
                "worse" => "Worse",
                _ => "About the same",
            }
        ),
        _ => format!("{label}: no moves of this kind in one of the two piles of games."),
    }
}

/// The big words of "Am I getting better?" (Step 10ax): better or worse only beyond luck.
pub fn progress_better_title(trend: &str) -> &'static str {
    match trend {
        "better" => "Fewer weak moves now",
        "worse" => "More weak moves now",
        "same" => "No real change yet",
        _ => "Not enough moves yet",
    }
}

/// The sentence under it: weak moves in 100, lately and before, and whether that is luck.
pub fn progress_better_line(
    recent: Option<f64>,
    before: Option<f64>,
    trend: &str,
    pile: u32,
) -> String {
    let (Some(r), Some(b)) = (recent, before) else {
        return "Too few moves in one of the two piles of games to say.".to_owned();
    };
    let end = match trend {
        "better" | "worse" => "That is more than luck.",
        _ => "That can still be luck.",
    };
    format!(
        "{} in 100 moves were weak in your last {pile} games, {} in the {pile} before. {end}",
        r.round(),
        b.round()
    )
}

/// The line under the top weakness when its own puzzles are too few for a Train button.
pub fn progress_few_puzzles() -> &'static str {
    "Few puzzles of this kind yet: look at the moments instead."
}

/// "To train now: Ignored a threat (32 puzzles)".
pub fn progress_train_now(label: &str, puzzles: u32) -> String {
    format!("To train now: {label} ({})", counted(puzzles, "puzzle"))
}

/// One goal per weakness, said as a heading (Step 10ax): what to achieve when training it. Only the
/// nine reasons have one; any other key gives `None`.
pub fn goal_line(key: &str) -> Option<&'static str> {
    Some(match key.strip_prefix("reason:")? {
        "missed_mate" => "Find the mate when it is there",
        "greedy_capture" => "Count before you capture",
        "hung_piece" => "Check that your piece is safe",
        "ignored_threat" => "Spot the threat before you move",
        "missed_only_move" => "Find the one move that holds",
        "missed_win" => "Take the win when you have it",
        "time_trouble" => "Move well when time is short",
        "silly" => "Look once more before you move",
        "other" => "Fix the mistakes that cost the most",
        _ => return None,
    })
}

/// "From your second weakness: Ignored a threat" (Step 10t); the first is "your biggest".
pub fn today_new_line(rank: usize, label: &str) -> String {
    let which = match rank {
        0 | 1 => "biggest",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        6 => "sixth",
        7 => "seventh",
        8 => "eighth",
        9 => "ninth",
        n => return format!("From your weakness number {n}: {label}"),
    };
    format!("From your {which} weakness: {label}")
}

/// "8 reviews, 5 new puzzles, 1 game": what a session walked through (Step 10t).
pub fn today_done_line(reviews: u32, new: u32, games: u32) -> String {
    format!(
        "{}, {}, {}",
        counted(reviews, "review"),
        counted(new, "new puzzle"),
        counted(games, "game")
    )
}

/// Said when there are fewer than two piles of `pile` analysed games.
pub fn progress_no_compare(games: u32, pile: u32) -> String {
    format!(
        "The bars compare your last {pile} games with the {pile} before: {games} analysed so far, {} more needed.",
        (2 * pile).saturating_sub(games)
    )
}

/// "1 game" or "62 games".
fn counted(n: u32, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// A number with one decimal: `88.8`.
fn one(x: f64) -> String {
    format!("{x:.1}")
}

/// "Your biggest weakness lately: silly moves in easy positions. They cost you 89 points of win
/// chance per 100 moves."
pub fn profile_top(reason: MistakeReason, rate: f64, lately: bool) -> String {
    let when = if lately {
        "lately"
    } else {
        "over all your games"
    };
    format!(
        "Your biggest weakness {when}: {}. They cost you {} points of win chance per 100 moves.",
        reason_phrase(reason),
        rate.round()
    )
}

/// When no reason has enough moves to be named.
pub fn profile_top_none() -> String {
    "Too few games to name a weakness yet.".to_owned()
}

/// "Silly moves in easy positions: 161 moves in 62 games, 88.8 points lost per 100 moves."
pub fn profile_reason(reason: MistakeReason, moves: u32, games: u32, rate: Option<f64>) -> String {
    let label = cap(reason_phrase(reason));
    match rate {
        Some(r) => format!(
            "{label}: {} in {}, {} points lost per 100 moves.",
            counted(moves, "move"),
            counted(games, "game"),
            one(r)
        ),
        None => format!(
            "{label}: too few to say ({} in {}).",
            counted(moves, "move"),
            counted(games, "game")
        ),
    }
}

/// "Fork: 121 weak moves missed it in 70 games."
pub fn profile_theme(label: &str, moves: u32, games: u32, too_few: bool) -> String {
    if too_few {
        format!(
            "{label}: too few to say ({} in {}).",
            counted(moves, "weak move"),
            counted(games, "game")
        )
    } else {
        format!(
            "{label}: missed in {} in {}.",
            counted(moves, "weak move"),
            counted(games, "game")
        )
    }
}

pub fn phase_phrase(phase: crate::movefacts::Phase) -> &'static str {
    match phase {
        crate::movefacts::Phase::Opening => "Opening",
        crate::movefacts::Phase::Middlegame => "Middlegame",
        crate::movefacts::Phase::Endgame => "Endgame",
    }
}

/// "Clock 10 to 25 percent left".
pub fn clock_phrase(words: &str) -> String {
    format!("Clock {words} percent left")
}

/// "Queen moves".
pub fn piece_phrase(name: &str) -> String {
    format!("{} moves", cap(name))
}

/// "Middlegame: 38.9 weak moves per 100 (1,817 moves)."
pub fn profile_move_group(label: &str, moves: u32, weak: u32, rate: Option<f64>) -> String {
    match rate {
        Some(r) => format!(
            "{label}: {} weak moves per 100 ({} of {} moves).",
            one(r),
            thousands(weak),
            thousands(moves)
        ),
        None => format!("{label}: too few to say ({}).", counted(moves, "move")),
    }
}

/// "Castling moves: 35 of 79 were weak."
pub fn profile_castling_moves(moves: u32, weak: u32) -> String {
    if moves < crate::profile::MIN_MOVES {
        format!(
            "Castling moves: too few to say ({}).",
            counted(moves, "move")
        )
    } else {
        format!("Castling moves: {weak} of {moves} were weak.")
    }
}

/// "Castled kingside in 51 games: you scored 44.1%." `kingside` is `None` for never castled.
pub fn profile_castle_games(
    kingside: Option<bool>,
    games: u32,
    of: Option<u32>,
    score: Option<f64>,
    too_few: bool,
) -> String {
    match (kingside, of) {
        (None, Some(of)) => format!(
            "Never castled in {games} of {of} games of {} or more moves.",
            crate::profile::NEVER_CASTLED_MOVES
        ),
        (side, _) => {
            let side = if side == Some(true) {
                "kingside"
            } else {
                "queenside"
            };
            match score {
                Some(sc) if !too_few => {
                    format!(
                        "Castled {side} in {}: you scored {}%.",
                        counted(games, "game"),
                        one(sc)
                    )
                }
                _ => format!(
                    "Castled {side} in {}: too few to say.",
                    counted(games, "game")
                ),
            }
        }
    }
}

/// "Reached a won position in 169 games: you won 87, drew 12 and lost 70."
pub fn profile_conversion(
    saved: bool,
    games: u32,
    results: (u32, u32, u32),
    too_few: bool,
) -> String {
    let (won, drawn, lost) = results;
    if too_few {
        let what = if saved { "a lost" } else { "a won" };
        return format!(
            "Reached {what} position in {}: too few to say.",
            counted(games, "game")
        );
    }
    if saved {
        format!(
            "Reached a lost position in {games} games: you saved {} (won {won}, drew {drawn}).",
            won + drawn
        )
    } else {
        format!(
            "Reached a won position in {games} games: you won {won}, drew {drawn} and lost {lost}."
        )
    }
}

/// What a turning point was: "a hung piece".
pub fn lost_phrase(reason: Option<MistakeReason>) -> &'static str {
    match reason {
        Some(MistakeReason::MissedMate) => "a missed mate",
        Some(MistakeReason::GreedyCapture) => "a greedy capture",
        Some(MistakeReason::HungPiece) => "a hung piece",
        Some(MistakeReason::IgnoredThreat) => "an ignored threat",
        Some(MistakeReason::MissedOnlyMove) => "a missed only move",
        Some(MistakeReason::MissedWin) => "a missed win",
        Some(MistakeReason::TimeTrouble) => "time trouble",
        Some(MistakeReason::Silly) => "a silly move",
        Some(MistakeReason::Other) => "another mistake",
        None => "a move that was not weak",
    }
}

/// "A hung piece turned 27 of your 141 lost games."
pub fn profile_lost(reason: Option<MistakeReason>, moves: u32, total: u32) -> String {
    format!(
        "{} was the turning point in {moves} of {total}.",
        cap(lost_phrase(reason))
    )
}

/// 1817 as "1,817".
pub fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::why::FixKind;

    const WHITE: Option<Color> = Some(Color::White);

    // Step 10bb part 2 (a missed mutant): a capture that wins material says "wins", a plain one says "takes"
    #[test]
    fn s10br_2_what_best_play_reaches_leads_the_moves_in() {
        let said = |reaches: &[Reach], v: &Voice| best_play(reaches, v);
        assert_eq!(
            said(&[Reach::Pawns(vec![sq("d5"), sq("e4")])], &mine()),
            "Best play puts your pawns on d5 and e4:"
        );
        assert_eq!(
            said(&[Reach::Pawns(vec![sq("e4")])], &mine()),
            "Best play puts a pawn on e4:"
        );
        assert_eq!(
            said(&[Reach::Wins(3), Reach::Castled], &study()),
            "Best play wins White a piece and gets White's king castled:"
        );
        assert_eq!(
            said(
                &[Reach::BringsOut(vec![Role::Knight, Role::Knight])],
                &mine()
            ),
            "Best play brings both your knights out:"
        );
        // the squares in the order of the board's files (Step 10bo)
        assert_eq!(
            said(
                &[
                    Reach::Pawns(vec![sq("d4"), sq("c4")]),
                    Reach::BringsOut(vec![Role::Knight])
                ],
                &theirs()
            ),
            "Best play puts their pawns on c4 and d4 and brings their knight out:"
        );
        assert_eq!(
            said(&[Reach::Wins(1)], &theirs()),
            "Best play wins them a pawn:"
        );
        assert_eq!(
            said(
                &[Reach::BringsOut(vec![Role::Knight, Role::Bishop])],
                &mine()
            ),
            "Best play brings your knight and bishop out:"
        );
        assert_eq!(
            said(&[Reach::BringsOut(vec![Role::Knight; 3])], &mine()),
            "Best play brings three of your pieces out:"
        );
        assert_eq!(
            said(&[Reach::BringsOut(vec![Role::Knight; 4])], &theirs()),
            "Best play brings 4 of their pieces out:"
        );
        assert_eq!(said(&[Reach::Mates], &mine()), "Best play gives checkmate:");
        assert_eq!(
            said(&[Reach::QueensTraded], &theirs()),
            "Best play trades the queens:"
        );
        // a line that reaches nothing worth saying
        assert_eq!(said(&[], &mine()), "Best play goes on like this:");
        // over twenty words the last thing goes, never the only one
        let long = Reach::Pawns("a4 b4 c4 d4 e4 f4 g4".split(' ').map(sq).collect());
        let text = said(&[long.clone(), Reach::QueensTraded], &mine());
        assert!(text.ends_with(" and g4:"), "{text}");
        assert!(said(&[long], &mine()).starts_with("Best play puts your pawns on a4"));
    }

    #[test]
    fn the_better_sentence_gives_both_rates_the_pile_and_whether_it_is_luck() {
        assert_eq!(
            progress_better_line(Some(36.4), Some(37.6), "same", 100),
            "36 in 100 moves were weak in your last 100 games, 38 in the 100 before. That can still be luck."
        );
        assert_eq!(
            progress_better_line(Some(20.0), Some(30.0), "better", 25),
            "20 in 100 moves were weak in your last 25 games, 30 in the 25 before. That is more than luck."
        );
        assert!(
            progress_better_line(Some(35.0), Some(30.0), "worse", 50)
                .ends_with("That is more than luck.")
        );
        assert_eq!(
            progress_better_line(None, Some(30.0), "unknown", 25),
            "Too few moves in one of the two piles of games to say."
        );
        assert_eq!(
            progress_better_line(Some(30.0), None, "unknown", 25),
            "Too few moves in one of the two piles of games to say."
        );
    }

    fn mine() -> Voice {
        Voice::new(Color::White, WHITE)
    }
    fn theirs() -> Voice {
        Voice::new(Color::Black, WHITE)
    }
    fn study() -> Voice {
        Voice::new(Color::White, None)
    }
    fn sq(name: &str) -> Square {
        name.parse().unwrap()
    }
    fn short(text: &str) {
        assert!(word_count(text) <= MAX_WORDS, "{text}");
        assert!(!text.contains('(') && !text.contains('%'), "{text}");
    }

    #[test]
    fn voice_names_the_side_from_the_persons_view() {
        let v = mine();
        assert_eq!(v.name(Color::White), "you");
        assert_eq!(v.name(Color::Black), "your opponent");
        assert_eq!(v.poss(Color::White), "your");
        assert_eq!(v.poss(Color::Black), "your opponent's");
        assert_eq!(v.does(Color::White, "take"), "you take");
        assert_eq!(v.does(Color::Black, "take"), "your opponent takes");
        assert_eq!(v.has(Color::White), "you have");
        assert_eq!(v.has(Color::Black), "your opponent has");
        assert_eq!(v.was(Color::White), "you were");
        assert_eq!(v.was(Color::Black), "your opponent was");
        assert_eq!(v.plays(Color::Black), "your opponent plays");
        let s = study();
        assert_eq!(s.name(Color::Black), "Black");
        assert_eq!(s.poss(Color::White), "White's");
        assert_eq!(s.does(Color::Black, "win"), "Black wins");
        assert_eq!(s.has(Color::White), "White has");
        assert_eq!(s.was(Color::Black), "Black was");
    }

    #[test]
    fn cap_and_word_count() {
        assert_eq!(cap("winning"), "Winning");
        assert_eq!(cap(""), "");
        assert_eq!(word_count("a b  c"), 3);
        assert_eq!(word_count(""), 0);
    }

    #[test]
    fn level_words_change_exactly_at_each_boundary() {
        let words = |cp| level(Eval::Cp(cp));
        assert_eq!(words(300), "winning");
        assert_eq!(words(299), "better");
        assert_eq!(words(100), "better");
        assert_eq!(words(99), "slightly better");
        assert_eq!(words(30), "slightly better");
        assert_eq!(words(29), "level");
        assert_eq!(words(-29), "level");
        assert_eq!(words(-30), "slightly worse");
        assert_eq!(words(-99), "slightly worse");
        assert_eq!(words(-100), "worse");
        assert_eq!(words(-299), "worse");
        assert_eq!(words(-300), "lost");
        assert_eq!(level(Eval::Mate(3)), "mate in 3");
        assert_eq!(level(Eval::Mate(0)), "mated");
        assert_eq!(level(Eval::Mate(-2)), "mated in 2");
    }

    #[test]
    fn s10br_2_the_first_line_says_how_the_reader_stood_and_stands() {
        let said = |a: i32, b: i32, v: &Voice| situation(Eval::Cp(a), Eval::Cp(b), v);
        assert_eq!(
            said(760, -510, &mine()),
            "You were winning. Now you are losing."
        );
        assert_eq!(
            said(-590, -330, &theirs()),
            "You were losing, and you still are."
        );
        assert_eq!(said(-5, 5, &mine()), "The game was level, and it still is.");
        assert_eq!(said(450, 0, &mine()), "You were winning. Now it is level.");
        assert_eq!(
            said(0, -60, &mine()),
            "The game was level. Now you are slightly worse."
        );
        assert_eq!(
            said(-150, 150, &theirs()),
            "You were worse. Now you are better."
        );
        // nobody's game: White, as on the chart
        assert_eq!(said(500, 400, &study()), "White was winning, and still is.");
        assert_eq!(
            said(120, -400, &study()),
            "White was better. Now White is losing."
        );
        assert_eq!(
            said(20, 0, &study()),
            "The game was level, and it still is."
        );
    }

    #[test]
    fn s10br_2_a_forced_mate_is_winning_or_losing_in_the_first_line() {
        let said = |a, b, v: &Voice| situation(a, b, v);
        assert_eq!(
            said(Eval::Mate(3), Eval::Cp(0), &mine()),
            "You were winning. Now it is level."
        );
        assert_eq!(
            said(Eval::Mate(8), Eval::Cp(2410), &mine()),
            "You were winning, and you still are."
        );
        assert_eq!(
            said(Eval::Cp(-700), Eval::Mate(-2), &theirs()),
            "You were losing, and you still are."
        );
        assert_eq!(
            said(Eval::Mate(-1), Eval::Mate(0), &study()),
            "White was losing, and still is."
        );
        assert_eq!(checkmate(Color::White, &mine()), "Checkmate: you won.");
        assert_eq!(checkmate(Color::Black, &mine()), "Checkmate: you lost.");
        assert_eq!(checkmate(Color::Black, &study()), "Checkmate: Black won.");
    }

    #[test]
    fn s10br_2_the_chance_is_the_readers_and_the_score_is_the_bars() {
        assert_eq!(chance(10, 23, &theirs()), "Your chance to win: 10% → 23%");
        assert_eq!(chance(100, 100, &mine()), "Your chance to win: stays 100%");
        assert_eq!(chance(94, 13, &study()), "White's chance to win: 94% → 13%");
        let said = |a, b| score(a, Some(b), &mine());
        assert_eq!(
            said(Eval::Cp(-590), Eval::Cp(-330)),
            "score \u{2212}5.9 → \u{2212}3.3"
        );
        // three hundredths are no plus and no minus
        assert_eq!(said(Eval::Cp(-3), Eval::Cp(5)), "score 0.0 → +0.1");
        assert_eq!(said(Eval::Cp(3), Eval::Cp(-4)), "score 0.0");
        assert_eq!(said(Eval::Cp(120), Eval::Cp(121)), "score +1.2");
        assert_eq!(
            said(Eval::Mate(8), Eval::Cp(2410)),
            "score mate in 8 → +24.1"
        );
        // White mates, and the reader is White, Black, or neither
        let mates = |v: &Voice| score(Eval::Mate(3), Some(Eval::Mate(-2)), v);
        assert_eq!(mates(&mine()), "score mate in 3 → they mate in 2");
        assert_eq!(
            mates(&Voice::new(Color::White, Some(Color::Black))),
            "score they mate in 3 → mate in 2"
        );
        assert_eq!(mates(&study()), "score White mates in 3 → Black mates in 2");
        assert_eq!(
            score(Eval::Mate(1), None, &mine()),
            "score mate in 1 → checkmate"
        );
        assert_eq!(
            score(Eval::Mate(0), None, &mine()),
            "score checkmate",
            "a row of a finished game"
        );
        assert_eq!(mine().reader(), Color::White);
        assert_eq!(study().reader(), Color::White);
    }

    #[test]
    fn s10br_7_a_better_move_that_mates_says_in_how_many_moves() {
        let said = |n, whole, v: &Voice| better_mate("Ne5", n, whole, v);
        assert_eq!(
            said(8, Some(false), &mine()),
            "Ne5, checkmate in 8 moves whatever they play. It starts like this:"
        );
        assert_eq!(
            said(3, Some(true), &mine()),
            "Ne5, checkmate in 3 moves whatever they play:"
        );
        assert_eq!(
            said(2, None, &theirs()),
            "Ne5, checkmate in 2 moves whatever you play."
        );
        assert_eq!(
            said(2, None, &study()),
            "Ne5, checkmate in 2 moves whatever Black plays."
        );
        // the move itself mates
        for whole in [None, Some(true), Some(false)] {
            assert_eq!(said(1, whole, &mine()), "Ne5. It gives checkmate.");
        }
    }

    #[test]
    fn mate_sentences() {
        assert_eq!(main_mate_gone("Qe2"), "Qe2 lets a forced checkmate go.");
        assert_eq!(main_mate_slower(), "Still a forced mate, only slower.");
        assert_eq!(
            main_mate_takes("Qf4+", 2, 5),
            "Qf4+ still wins, but the mate now takes 5 moves, not 2."
        );
        // "1 moves, not 1" stood on 30 cards until Step 10br
        assert_eq!(
            main_mate_takes("Qf4+", 1, 1),
            "Qf4+ still wins, but the mate now takes one move more."
        );
        assert_eq!(
            main_longest_defence("Kg1", &mine(), 4),
            "Kg1 holds out longest: your opponent still needs all 4 moves."
        );
        assert_eq!(
            main_longest_defence("Kg8", &theirs(), 4),
            "Kg8 holds out longest: you still need all 4 moves."
        );
        assert_eq!(
            main_longest_defence("Kg1", &study(), 4),
            "Kg1 holds out longest: Black still needs all 4 moves."
        );
    }

    #[test]
    fn a_greedy_capture_names_the_piece_the_exchange_costs() {
        assert_eq!(
            main_greedy(
                "Qxe3+",
                &mine(),
                Role::Pawn,
                sq("e3"),
                Some(Role::Queen),
                Some("Bxe3")
            ),
            "Qxe3+ takes the pawn on e3, but your opponent takes back with Bxe3: that costs your queen."
        );
        assert_eq!(
            main_greedy(
                "Bxf7+",
                &theirs(),
                Role::Pawn,
                sq("f7"),
                Some(Role::Bishop),
                None
            ),
            "Bxf7+ takes the pawn on f7, but the exchange costs your opponent's bishop."
        );
        assert_eq!(
            main_greedy("Qxb7", &study(), Role::Pawn, sq("b7"), None, Some("Rxb7")),
            "Qxb7 takes the pawn on b7, but Black takes back with Rxb7 and the exchange loses material."
        );
        assert_eq!(
            main_greedy("Qxb7", &study(), Role::Pawn, sq("b7"), None, None),
            "Qxb7 takes the pawn on b7, but the exchange on b7 loses material."
        );
    }

    #[test]
    fn a_hung_piece_names_it_and_what_takes_it() {
        assert_eq!(
            main_hung("gxf4", &mine(), Role::Bishop, sq("a5"), false, Some("Bxa5")),
            "gxf4 leaves your bishop on a5 hanging: your opponent takes it with Bxa5."
        );
        assert_eq!(
            main_hung("Qxe3+", &mine(), Role::Queen, sq("e3"), true, Some("Bxe3")),
            "Qxe3+ gives your queen away: your opponent takes it with Bxe3."
        );
        assert_eq!(
            main_hung(
                "Nf4",
                &theirs(),
                Role::Bishop,
                sq("e5"),
                false,
                Some("Nxe5")
            ),
            "Nf4 leaves your opponent's bishop on e5 hanging: you take it with Nxe5."
        );
        assert_eq!(
            main_hung("Nf4", &study(), Role::Bishop, sq("e5"), false, None),
            "Nf4 leaves White's bishop on e5 hanging."
        );
    }

    #[test]
    fn an_ignored_threat_names_the_piece_the_answer_takes() {
        assert_eq!(
            main_ignored("a3", &mine(), Some((Role::Rook, sq("a1"), "Bxa1"))),
            "a3 ignores the threat to your rook on a1: your opponent takes it with Bxa1."
        );
        assert_eq!(
            main_ignored("a6", &theirs(), None),
            "a6 ignores a threat to your opponent's pieces."
        );
    }

    #[test]
    fn the_short_reasons() {
        assert_eq!(main_only_move("h3"), "h3 misses the only good move here.");
        assert_eq!(main_lost_either_way(), "Lost either way.");
        assert_eq!(no_change(), "It changed almost nothing.");
        assert_eq!(
            saw_further(),
            "The move itself changed nothing: the computer saw further once it was played."
        );
    }

    fn said(found: &Because, v: &Voice, little: bool) -> String {
        let moves = Moves {
            lead: "g4",
            san: "g4",
            best: Some("Nd2"),
        };
        why(found, &moves, v, little)
    }

    fn answers(fact: Fact) -> Because {
        Because::Answer {
            reply: "Qh4+".into(),
            fact,
        }
    }

    // Step 10bo: the reason is the sentence, word for word as in the preview they approved
    #[test]
    fn s10bo_2_what_their_answer_does_is_the_sentence() {
        let forks = answers(Fact::Fork {
            piece: Role::Queen,
            first: (Role::Queen, sq("f3")),
            second: (Role::Rook, sq("a1")),
        });
        assert_eq!(
            said(&forks, &mine(), false),
            "g4 lets them play Qh4+, which forks the queen on f3 and the rook on a1."
        );
        let takes = answers(Fact::Takes {
            piece: Role::Pawn,
            square: sq("d5"),
            for_role: Some(Role::Queen),
            net: 1,
        });
        assert_eq!(
            said(&takes, &theirs(), false),
            "g4 lets you play Qh4+, which takes the pawn on d5."
        );
        assert_eq!(
            said(&answers(Fact::Mates), &study(), false),
            "g4 lets Black play Qh4+, which gives checkmate."
        );
        let threatens = answers(Fact::Threatens {
            piece: Role::Bishop,
            square: sq("g5"),
        });
        assert_eq!(
            said(&threatens, &mine(), true),
            "g4 lets them play Qh4+, which threatens the bishop on g5."
        );
    }

    #[test]
    fn s10bo_2_material_an_answer_and_the_king_are_the_sentence() {
        let loses = Because::Loses {
            points: 1,
            moves: 2,
        };
        assert_eq!(
            said(&loses, &mine(), false),
            "g4 loses a pawn within 2 moves."
        );
        let misses = Because::Misses {
            best: "Nd2".into(),
            points: 3,
            moves: 1,
        };
        assert_eq!(
            said(&misses, &mine(), false),
            "g4 misses Nd2, which wins a piece at once."
        );
        // of a small loss only the better move is told, not a miss
        assert_eq!(said(&misses, &mine(), true), "Nd2 wins a piece at once.");
        let sooner = Because::Sooner {
            best: "Nd2".into(),
            points: 1,
            moves: 1,
        };
        for little in [false, true] {
            assert_eq!(
                said(&sooner, &mine(), little),
                "Nd2 wins a pawn at once, g4 only later."
            );
        }
        let gone = Because::Gone {
            reply: "Qh4+".into(),
            answer: "g3".into(),
        };
        assert_eq!(
            said(&gone, &mine(), false),
            "g4 takes away your answer to Qh4+: you no longer have g3."
        );
        assert_eq!(
            said(&gone, &theirs(), false),
            "g4 takes away their answer to Qh4+: they no longer have g3."
        );
        assert_eq!(
            said(&gone, &study(), false),
            "g4 takes away White's answer to Qh4+: White no longer has g3."
        );
        assert_eq!(
            said(&Because::Checked { times: 2 }, &theirs(), false),
            "g4 leaves their king open: 2 checks come in the next 3 moves."
        );
        let centre = Because::CentreToo {
            best: "d5".into(),
            both: vec!["opens the way for the bishop".into()],
        };
        assert_eq!(
            said(&centre, &mine(), false),
            "g4 opens the way for the bishop. d5 does that too, and takes space in the centre."
        );
    }

    #[test]
    fn s10bo_2_a_count_is_the_sentence_with_its_numbers() {
        let best = || "Nd2".to_owned();
        let counted = |c: Counted, v: &Voice| said(&Because::Counted(c), v, false);
        assert_eq!(
            counted(
                Counted::PawnChases {
                    best: best(),
                    piece: Role::Knight,
                    square: sq("f3"),
                    step: sq("e4"),
                },
                &mine()
            ),
            "After g4 a pawn can chase your knight by stepping to e4. After Nd2 it can't."
        );
        assert_eq!(
            counted(Counted::LessSpace { best: best() }, &theirs()),
            "Nd2 takes more space for their pawns than g4."
        );
        assert_eq!(
            counted(
                Counted::LessCentre {
                    best: best(),
                    than: 6,
                    now: 4
                },
                &mine()
            ),
            "After Nd2 your pieces and pawns cover the middle four squares 6 times, after g4 4 times."
        );
        assert_eq!(
            counted(
                Counted::LessRoom {
                    best: best(),
                    than: 25,
                    now: 13
                },
                &theirs()
            ),
            "Nd2 gives their pieces more room: 25 squares, against 13 after g4."
        );
        assert_eq!(
            counted(
                Counted::LeavesLoose {
                    best: best(),
                    piece: Role::Bishop,
                    square: sq("c5"),
                },
                &mine()
            ),
            "Nd2 attacks the bishop on c5, g4 does not."
        );
        assert_eq!(
            counted(Counted::TheirSpace { best: best() }, &mine()),
            "After Nd2, their pawns hold less space than after g4."
        );
        assert_eq!(
            counted(Counted::TheirSpaceLater { best: best() }, &theirs()),
            "A few moves after Nd2, your pawns hold less space than after g4."
        );
        assert_eq!(
            counted(
                Counted::LessRoomLater {
                    best: best(),
                    than: 30,
                    now: 22
                },
                &study()
            ),
            "A few moves after Nd2 White's pieces have 30 squares to go to, after g4 22."
        );
    }

    #[test]
    fn s10bo_2_a_king_not_castled_and_pieces_at_home_are_told_with_care() {
        let counted = |c: Counted, v: &Voice| said(&Because::Counted(c), v, false);
        let castled = |can_still| Counted::NotCastled {
            best: "Nd2".into(),
            can_still,
        };
        assert_eq!(
            counted(castled(true), &mine()),
            "A few moves after Nd2 your king is castled, after g4 it is not."
        );
        assert_eq!(
            counted(castled(false), &study()),
            "A few moves after g4 White can no longer castle, unlike after Nd2."
        );
        let home = |than, now| Counted::MoreAtHome {
            best: "Nd2".into(),
            than,
            now,
        };
        // the preview said "you have 1 pieces out": counted as what is still at home, and in words
        assert_eq!(
            counted(home(2, 3), &mine()),
            "A few moves after g4 you still have 3 knights and bishops at home, after Nd2 only 2."
        );
        assert_eq!(
            counted(home(0, 1), &theirs()),
            "A few moves after g4 they still have a knight or bishop at home, after Nd2 none."
        );
        assert!(counted(home(0, 2), &study()).contains("White still has 2 knights and bishops"));
    }

    #[test]
    fn s10bo_2_no_reason_is_said_with_the_two_moves() {
        assert_eq!(
            said(&Because::Nothing, &mine(), false),
            "No single reason stands out: the engine likes Nd2 better than g4."
        );
        assert_eq!(
            said(&Because::Nothing, &mine(), true),
            "No single reason stands out.",
            "\"A little better: Nd2.\" stands before it"
        );
        let alone = Moves {
            lead: "g4",
            san: "g4",
            best: None,
        };
        assert_eq!(
            why(&Because::Nothing, &alone, &mine(), false),
            "No single reason stands out."
        );
        let it = Moves {
            lead: "It",
            san: "g4",
            best: Some("Nd2"),
        };
        let loses = Because::Loses {
            points: 9,
            moves: 1,
        };
        assert_eq!(
            why(&loses, &it, &mine(), false),
            "It loses a queen's worth at once."
        );
    }

    #[test]
    fn s10br_2_the_better_move_is_named_with_what_it_does_and_its_moves() {
        let best = "Best play goes on like this:";
        assert_eq!(better("Qh4+", None, Some(best)), format!("Qh4+. {best}"));
        assert_eq!(
            better("Nf3", Some("It wins a pawn within 3 moves."), Some(best)),
            format!("Nf3. It wins a pawn within 3 moves. {best}")
        );
        assert_eq!(
            better("Nf3", Some("It stops that."), None),
            "Nf3. It stops that."
        );
        assert_eq!(better("Nf3", None, None), "Nf3.");
        assert_eq!(
            its("e4 takes more space for their pawns than c3.", "e4"),
            "It takes more space for their pawns than c3."
        );
        for other in [
            "Bg5 lets them play h6, which threatens the bishop on g5.",
            "e4+ takes more space.",
        ] {
            assert_eq!(its(other, "e4"), other);
        }
    }

    #[test]
    fn s10bo_3_the_better_move_says_what_it_does_as_far_as_twenty_words_go() {
        let does = |parts: &[&str]| {
            let parts: Vec<String> = parts.iter().map(|p| (*p).to_owned()).collect();
            it_does(&parts)
        };
        assert_eq!(does(&[]), None);
        assert_eq!(does(&["stops that"]).unwrap(), "It stops that.");
        assert_eq!(
            does(&["brings the knight out", "gives check"]).unwrap(),
            "It brings the knight out and gives check."
        );
        // twenty words fit, the second thing goes at twenty-one
        let first = "opens the way for the bishop and the queen and the rook";
        let twenty = "takes space in the centre now";
        assert_eq!(
            does(&[first, twenty]).unwrap(),
            format!("It {first} and {twenty}.")
        );
        assert_eq!(
            does(&[first, "takes some space in the centre now"]).unwrap(),
            format!("It {first}.")
        );
        // one thing stays whatever its length: dropping it would leave no reason
        let long = "x ".repeat(30);
        assert!(does(&[&long]).is_some());
        assert_eq!(
            still_answered("Qh4+", "g3"),
            "Qh4+ can still be met with g3."
        );
    }

    #[test]
    fn every_fact_has_a_sentence() {
        let v = mine();
        let said = |f: &Fact| main_fact("Nf3", &v, f);
        assert_eq!(said(&Fact::Mates), "Nf3 gives checkmate.");
        assert_eq!(said(&Fact::Check), "Nf3 gives check.");
        assert_eq!(
            said(&Fact::Takes {
                piece: Role::Knight,
                square: sq("f4"),
                for_role: Some(Role::Pawn),
                net: 0
            }),
            "Nf3 takes the knight on f4 for a pawn."
        );
        assert_eq!(
            said(&Fact::Takes {
                piece: Role::Knight,
                square: sq("f4"),
                for_role: None,
                net: 3
            }),
            "Nf3 takes the knight on f4."
        );
        assert_eq!(
            said(&Fact::Fork {
                piece: Role::Knight,
                first: (Role::Rook, sq("f1")),
                second: (Role::Knight, sq("d4"))
            }),
            "Nf3 forks the rook on f1 and the knight on d4."
        );
        assert_eq!(
            said(&Fact::Threatens {
                piece: Role::Rook,
                square: sq("e1")
            }),
            "Nf3 threatens the rook on e1."
        );
        assert_eq!(
            said(&Fact::LeavesPiece {
                piece: Role::Bishop,
                square: sq("a5"),
                owner: Color::White,
                attacker: (Role::Bishop, sq("d2")),
                blocking: Some(Role::Pawn)
            }),
            "Nf3 leaves your bishop on a5 hanging."
        );
        assert_eq!(
            said(&Fact::Castles { kingside: true }),
            "Nf3 castles kingside."
        );
        assert_eq!(
            said(&Fact::Castles { kingside: false }),
            "Nf3 castles queenside."
        );
        assert_eq!(
            said(&Fact::Promotes { to: Role::Queen }),
            "Nf3 promotes to a queen."
        );
    }

    #[test]
    fn what_a_better_move_wins() {
        let v = mine();
        let takes = |net, for_role| Fact::Takes {
            piece: Role::Bishop,
            square: sq("d2"),
            for_role,
            net,
        };
        assert_eq!(
            wins_part(&takes(3, None), &v).unwrap(),
            "wins their bishop on d2"
        );
        assert_eq!(
            wins_part(&takes(2, Some(Role::Pawn)), &v).unwrap(),
            "wins their bishop on d2 for a pawn"
        );
        // a trade is not winning a piece
        assert_eq!(wins_part(&takes(1, None), &v), None);
        assert_eq!(wins_part(&Fact::Check, &v), None);
        assert_eq!(wins_part(&Fact::Mates, &v).unwrap(), "gives checkmate");
        assert_eq!(
            wins_part(
                &Fact::Fork {
                    piece: Role::Queen,
                    first: (Role::Rook, sq("f1")),
                    second: (Role::Knight, sq("d4"))
                },
                &v
            )
            .unwrap(),
            "forks their rook on f1 and knight on d4"
        );
        assert_eq!(
            wins_part(&takes(3, None), &study()).unwrap(),
            "wins Black's bishop on d2"
        );
    }

    #[test]
    fn what_the_better_move_keeps_is_said_in_words() {
        let v = mine();
        assert_eq!(keeps_part(Eval::Cp(300), &v), "keeps you winning");
        assert_eq!(keeps_part(Eval::Mate(3), &v), "keeps you winning");
        assert_eq!(keeps_part(Eval::Cp(299), &v), "keeps your lead");
        assert_eq!(keeps_part(Eval::Cp(30), &v), "keeps your lead");
        assert_eq!(keeps_part(Eval::Cp(29), &v), "keeps the game level");
        assert_eq!(keeps_part(Eval::Cp(-29), &v), "keeps the game level");
        assert_eq!(keeps_part(Eval::Cp(-30), &v), "loses less");
        assert_eq!(keeps_part(Eval::Mate(-2), &v), "loses less");
        assert_eq!(
            keeps_part(Eval::Cp(500), &theirs()),
            "keeps your opponent winning"
        );
        assert_eq!(
            keeps_part(Eval::Cp(120), &theirs()),
            "keeps your opponent's lead"
        );
        assert_eq!(keeps_part(Eval::Cp(120), &study()), "keeps White's lead");
    }

    #[test]
    fn every_reason_has_words_without_numbers() {
        let v = mine();
        let said = |r: Reason| reason_part(&r, &v);
        assert_eq!(said(Reason::Mates { in_moves: 3 }), "forces mate in 3");
        assert_eq!(
            said(Reason::WinsMaterial {
                what: 1,
                in_moves: 1
            }),
            "wins a pawn at once"
        );
        assert_eq!(
            said(Reason::WinsMaterial {
                what: 3,
                in_moves: 2
            }),
            "wins a piece within 2 moves"
        );
        assert_eq!(
            said(Reason::WinsMaterial {
                what: 5,
                in_moves: 3
            }),
            "wins a rook's worth within 3 moves"
        );
        assert_eq!(
            said(Reason::WinsMaterial {
                what: 9,
                in_moves: 3
            }),
            "wins a queen's worth within 3 moves"
        );
        assert_eq!(
            said(Reason::WinsMaterial {
                what: 4,
                in_moves: 3
            }),
            "wins 4 points of material within 3 moves"
        );
        let stops = |how| Reason::StopsThreat {
            piece: Role::Queen,
            square: sq("e2"),
            how,
        };
        assert_eq!(
            said(stops(FixKind::MoveAway)),
            "moves your queen on e2 out of attack"
        );
        assert_eq!(
            said(stops(FixKind::Block)),
            "blocks the attack on your queen on e2"
        );
        assert_eq!(said(stops(FixKind::Defend)), "saves your queen on e2");
        assert_eq!(
            said(Reason::MakesThreat {
                piece: Role::Rook,
                square: sq("e1")
            }),
            "threatens your opponent's rook on e1"
        );
        assert_eq!(
            said(Reason::KeepsLead {
                now: Eval::Cp(760),
                instead: Eval::Cp(-510),
                chance: 94.0
            }),
            "keeps you winning"
        );
    }

    #[test]
    fn the_hover_says_the_answer() {
        assert_eq!(
            hover_answer("Black", "Qxe5", Some(Role::Knight)),
            "Black answers Qxe5, taking the knight."
        );
        assert_eq!(
            hover_answer("Black", "Rxh7", None),
            "Black answers Rxh7, giving checkmate."
        );
    }

    #[test]
    fn every_template_stays_short_and_free_of_numbers() {
        // the longest sentence of a part of two is what the limit is for
        let because = |found: &Because, v: &Voice| {
            [false, true]
                .map(|little| said(found, v, little))
                .into_iter()
                .flat_map(|text| {
                    let parts: Vec<String> = text.split(". ").map(str::to_owned).collect();
                    parts
                })
                .max_by_key(|part| word_count(part))
                .unwrap_or_default()
        };
        for v in [mine(), theirs(), study()] {
            for text in [
                main_mate_gone("Qxh7+"),
                main_mate_slower(),
                main_mate_takes("Qf4+", 2, 5),
                no_change(),
                saw_further(),
                situation(Eval::Cp(50), Eval::Cp(-50), &v),
                checkmate(Color::Black, &v),
                main_longest_defence("Kg1", &v, 12),
                main_greedy(
                    "Bxf7+",
                    &v,
                    Role::Pawn,
                    sq("f7"),
                    Some(Role::Bishop),
                    Some("Rxf7"),
                ),
                main_hung("Nf3", &v, Role::Queen, sq("h4"), false, Some("Nxh4")),
                main_ignored("a3", &v, Some((Role::Rook, sq("a1"), "Bxa1"))),
                main_only_move("a3"),
                because(
                    &Because::Answer {
                        reply: "Qxd4+".into(),
                        fact: Fact::Fork {
                            piece: Role::Queen,
                            first: (Role::Bishop, sq("d4")),
                            second: (Role::Knight, sq("e5")),
                        },
                    },
                    &v,
                ),
                because(
                    &Because::Loses {
                        points: 2,
                        moves: 7,
                    },
                    &v,
                ),
                because(
                    &Because::Misses {
                        best: "Nxe5+".into(),
                        points: 5,
                        moves: 7,
                    },
                    &v,
                ),
                because(
                    &Because::Sooner {
                        best: "Nxe5+".into(),
                        points: 5,
                        moves: 3,
                    },
                    &v,
                ),
                because(
                    &Because::Gone {
                        reply: "Bxd5".into(),
                        answer: "exd5".into(),
                    },
                    &v,
                ),
                because(&Because::Checked { times: 3 }, &v),
                because(&Because::Nothing, &v),
                because(
                    &Because::CentreToo {
                        best: "exd5".into(),
                        both: vec!["opens the way for the bishop and the queen".into()],
                    },
                    &v,
                ),
                it_does(&["forks the queen on d8 and the rook on a8".into()]).unwrap(),
                still_answered("Qxd4+", "Nbd2"),
                better_mate("Nxe5+", 12, None, &v),
                because(
                    &Because::Chases {
                        best: "Nxe5+".into(),
                        checks: 3,
                        to: Some(sq("b3")),
                    },
                    &v,
                ),
                because(
                    &Because::Counted(Counted::PawnChases {
                        best: "Nxe5+".into(),
                        step: sq("g4"),
                        piece: Role::Bishop,
                        square: sq("f5"),
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::LessSpace {
                        best: "O-O-O+".into(),
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::LessCentre {
                        best: "Nxe5+".into(),
                        than: 22,
                        now: 13,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::LessRoom {
                        best: "Nxe5+".into(),
                        than: 22,
                        now: 13,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::LeavesLoose {
                        best: "Nxe5+".into(),
                        piece: Role::Knight,
                        square: sq("c6"),
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::TheirSpace {
                        best: "Nxe5+".into(),
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::NotCastled {
                        best: "O-O".into(),
                        can_still: true,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::NotCastled {
                        best: "O-O".into(),
                        can_still: false,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::MoreAtHome {
                        best: "Nxe5+".into(),
                        than: 22,
                        now: 13,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::LessRoomLater {
                        best: "Nxe5+".into(),
                        than: 22,
                        now: 13,
                    }),
                    &v,
                ),
                because(
                    &Because::Counted(Counted::TheirSpaceLater {
                        best: "Nxe5+".into(),
                    }),
                    &v,
                ),
            ] {
                short(&text);
            }
        }
    }
    /// S10r-13: every profile sentence is at most 20 words and shows its counts.
    /// Step 10t: the Today sentences name the weakness and count what was done.
    #[test]
    fn s10ax_every_weakness_has_a_short_goal_line_and_other_keys_have_none() {
        use crate::movefacts::MistakeReason;
        let mut seen = std::collections::HashSet::new();
        for r in MistakeReason::ALL {
            let line = goal_line(&format!("reason:{}", r.name())).expect("a goal line");
            assert!(line.len() <= 40, "{line}: short enough for a heading");
            assert!(!line.ends_with('.'), "{line}: a heading has no full stop");
            assert!(seen.insert(line), "{line}: each weakness has its own line");
        }
        assert_eq!(
            goal_line("reason:ignored_threat"),
            Some("Spot the threat before you move")
        );
        assert_eq!(goal_line("phase:opening"), None);
        assert_eq!(goal_line("weak:all"), None);
    }

    #[test]
    fn s10t_the_today_sentences_are_short_and_say_which_weakness_and_how_many() {
        assert_eq!(
            today_new_line(2, "Ignored a threat"),
            "From your second weakness: Ignored a threat"
        );
        assert_eq!(
            today_new_line(1, "Hung a piece"),
            "From your biggest weakness: Hung a piece"
        );
        assert_eq!(
            today_new_line(12, "Missed a win"),
            "From your weakness number 12: Missed a win"
        );
        assert_eq!(today_done_line(8, 5, 1), "8 reviews, 5 new puzzles, 1 game");
        assert_eq!(today_done_line(1, 1, 0), "1 review, 1 new puzzle, 0 games");
        for text in [
            today_new_line(9, "Moved in time trouble"),
            today_done_line(120, 5, 1),
        ] {
            assert!(text.split_whitespace().count() <= 20, "{text}");
        }
    }

    /// S10s-11: the Progress sentences are short, end with a full stop and show their counts.
    #[test]
    fn s10s_11_the_progress_sentences_are_short_and_show_their_counts() {
        let all = [
            progress_bar(
                reason_title(MistakeReason::Silly),
                (116, 2000),
                (212, 2000),
                "better",
            ),
            progress_bar(
                &clock_phrase("50 or more"),
                (1792, 4888),
                (1200, 3300),
                "same",
            ),
            progress_bar("Missed back-rank mate", (12, 2000), (3, 2000), "worse"),
            progress_bar("Queen moves", (0, 0), (5, 40), "same"),
            progress_few_puzzles().to_owned(),
            progress_train_now(reason_title(MistakeReason::IgnoredThreat), 32),
            progress_no_compare(12, 20),
        ];
        for text in &all {
            assert!(word_count(text) <= MAX_WORDS, "{text}");
            assert!(
                text.chars().any(|c| c.is_ascii_digit())
                    || text.starts_with("Few")
                    || text.contains("no moves"),
                "{text}"
            );
        }
        assert_eq!(
            progress_bar("Silly move", (116, 2000), (212, 2000), "better"),
            "Silly move: 5.8% lately (116 of 2,000), 10.6% before (212 of 2,000). Better."
        );
        assert_eq!(
            progress_train_now("Ignored a threat", 32),
            "To train now: Ignored a threat (32 puzzles)"
        );
        assert_eq!(
            progress_train_now("Hung a piece", 1),
            "To train now: Hung a piece (1 puzzle)"
        );
    }

    #[test]
    fn s10r_13_the_profile_sentences_are_short_and_show_their_counts() {
        use crate::movefacts::Phase;
        let all: Vec<String> = vec![
            profile_top(MistakeReason::Silly, 88.8, true),
            profile_top(MistakeReason::HungPiece, 92.5, false),
            profile_reason(MistakeReason::Silly, 161, 62, Some(88.8)),
            profile_reason(MistakeReason::MissedOnlyMove, 25, 14, None),
            profile_theme("Fork", 121, 70, false),
            profile_theme("Pin", 11, 6, true),
            profile_move_group(phase_phrase(Phase::Middlegame), 1817, 707, Some(38.9)),
            profile_move_group(&clock_phrase("3 to 10"), 22, 4, None),
            profile_move_group(&piece_phrase("queen"), 400, 167, Some(41.8)),
            profile_castling_moves(79, 35),
            profile_castling_moves(12, 3),
            profile_castle_games(Some(true), 51, None, Some(44.1), false),
            profile_castle_games(Some(false), 28, None, Some(57.1), false),
            profile_castle_games(None, 75, Some(146), None, false),
            profile_conversion(false, 169, (87, 12, 70), false),
            profile_conversion(true, 95, (16, 3, 0), false),
            profile_conversion(true, 3, (1, 0, 0), true),
            profile_lost(Some(MistakeReason::HungPiece), 27, 141),
            profile_lost(None, 7, 141),
        ];
        for text in &all {
            assert!(word_count(text) <= MAX_WORDS, "{text}");
            assert!(
                text.chars().any(|c| c.is_ascii_digit()),
                "no count in: {text}"
            );
            assert!(text.ends_with('.'), "{text}");
        }
        assert_eq!(
            profile_top(MistakeReason::Silly, 88.8, true),
            "Your biggest weakness lately: silly moves in easy positions. They cost you 89 points of win chance per 100 moves."
        );
        assert_eq!(
            profile_reason(MistakeReason::Silly, 161, 62, Some(88.8)),
            "Silly moves in easy positions: 161 moves in 62 games, 88.8 points lost per 100 moves."
        );
        assert_eq!(
            profile_move_group("Middlegame", 1817, 707, Some(38.9)),
            "Middlegame: 38.9 weak moves per 100 (707 of 1,817 moves)."
        );
        assert_eq!(
            profile_castle_games(None, 75, Some(146), None, false),
            "Never castled in 75 of 146 games of 15 or more moves."
        );
        assert_eq!(
            profile_conversion(false, 169, (87, 12, 70), false),
            "Reached a won position in 169 games: you won 87, drew 12 and lost 70."
        );
        // one move or one game is not "1 games"
        assert_eq!(
            profile_reason(MistakeReason::TimeTrouble, 1, 1, None),
            "Moves made in time trouble: too few to say (1 move in 1 game)."
        );
        assert_eq!(counted(0, "game"), "0 games");
        // the one line with no count says there is too little data
        assert_eq!(profile_top_none(), "Too few games to name a weakness yet.");
        assert_eq!(thousands(5), "5");
        assert_eq!(thousands(1817), "1,817");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    /// Mutants: every title and phrase the Progress and profile pages show, word for word.
    #[test]
    fn the_titles_and_phrases_are_the_words_the_pages_show() {
        use crate::movefacts::Phase;
        let titles = [
            (MistakeReason::MissedMate, "Missed a mate", "a missed mate"),
            (
                MistakeReason::GreedyCapture,
                "Greedy capture",
                "a greedy capture",
            ),
            (MistakeReason::HungPiece, "Hung a piece", "a hung piece"),
            (
                MistakeReason::IgnoredThreat,
                "Ignored a threat",
                "an ignored threat",
            ),
            (
                MistakeReason::MissedOnlyMove,
                "Missed the only move",
                "a missed only move",
            ),
            (MistakeReason::MissedWin, "Missed a win", "a missed win"),
            (
                MistakeReason::TimeTrouble,
                "Moved in time trouble",
                "time trouble",
            ),
            (MistakeReason::Silly, "Silly move", "a silly move"),
            (MistakeReason::Other, "Other mistake", "another mistake"),
        ];
        for (reason, title, lost) in titles {
            assert_eq!(reason_title(reason), title);
            assert_eq!(lost_phrase(Some(reason)), lost);
        }
        assert_eq!(lost_phrase(None), "a move that was not weak");
        assert_eq!(phase_phrase(Phase::Opening), "Opening");
        assert_eq!(phase_phrase(Phase::Middlegame), "Middlegame");
        assert_eq!(phase_phrase(Phase::Endgame), "Endgame");
        assert_eq!(clock_phrase("10 to 25"), "Clock 10 to 25 percent left");
        assert_eq!(piece_phrase("queen"), "Queen moves");
    }

    /// Mutants: a bar with no moves in a pile says so (0 of 0 is no rate, not "NaN%").
    #[test]
    fn a_bar_with_an_empty_pile_has_no_rate() {
        assert_eq!(
            progress_bar("Silly move", (0, 0), (3, 100), "same"),
            "Silly move: no moves of this kind in one of the two piles of games."
        );
        assert_eq!(
            progress_bar("Silly move", (3, 100), (0, 0), "same"),
            "Silly move: no moves of this kind in one of the two piles of games."
        );
        assert_eq!(
            progress_bar("Silly move", (0, 100), (3, 100), "better"),
            "Silly move: 0.0% lately (0 of 100), 3.0% before (3 of 100). Better."
        );
    }

    /// Mutants: the castling lines: the minimum number of moves is the first count that is enough,
    /// the side is named by its flag, and a score shows only when there are enough games.
    #[test]
    fn the_castling_lines_name_the_side_and_hold_back_a_thin_score() {
        let min = crate::profile::MIN_MOVES;
        assert_eq!(
            profile_castling_moves(min - 1, 5),
            "Castling moves: too few to say (29 moves)."
        );
        assert_eq!(
            profile_castling_moves(min, 5),
            "Castling moves: 5 of 30 were weak."
        );
        assert_eq!(
            profile_castling_moves(min + 1, 5),
            "Castling moves: 5 of 31 were weak."
        );
        assert_eq!(
            profile_castle_games(Some(true), 51, None, Some(44.1), false),
            "Castled kingside in 51 games: you scored 44.1%."
        );
        assert_eq!(
            profile_castle_games(Some(false), 51, None, Some(44.1), false),
            "Castled queenside in 51 games: you scored 44.1%."
        );
        // too few games: the score is held back, whatever it is
        assert_eq!(
            profile_castle_games(Some(true), 3, None, Some(44.1), true),
            "Castled kingside in 3 games: too few to say."
        );
        // no score at all
        assert_eq!(
            profile_castle_games(Some(true), 3, None, None, false),
            "Castled kingside in 3 games: too few to say."
        );
        assert_eq!(
            profile_castle_games(None, 75, Some(146), None, false),
            "Never castled in 75 of 146 games of 15 or more moves."
        );
    }
}
