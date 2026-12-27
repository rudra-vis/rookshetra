//! What an endgame drill tells the player (Step 10bs): what each side has more of, what to do in up
//! to three steps, whether the result still stands, and which move let it go.
//! Pure. Every step is a fact of the board (counts, free pawns, squares of a king), never a guess of
//! the next move: finding that is the drill. Our own rules, written in `docs/endgames.md`.

use crate::endgames::{my_chance, succeeds, verdict};
use crate::explain::{Said, pass};
use crate::levels::Outcome;
use crate::material::{exchange, find_move, material, piece_value, position};
use crate::model::{Color, Eval, Fen, PlyEval, StoredGame, TbResult};
use crate::plain::percent;
use crate::show::Picture;
use serde::{Deserialize, Serialize};
use shakmaty::{Board, Chess, Position, Role, Square};

/// This much more in pieces wins by attack: no pawn is needed for it.
const FAR_AHEAD: i32 = 5;
/// A forced mate this near is worth looking for.
const NEAR_MATE: i8 = 5;
/// How many steps a card shows.
pub const MAX_STEPS: usize = 3;
/// A move let the result go when the chance fell by at least this many points as well: a score that
/// drifts over the line by a point is no mistake.
pub const SLIP_POINTS: f64 = 10.0;

fn side(c: Color) -> shakmaty::Color {
    match c {
        Color::White => shakmaty::Color::White,
        Color::Black => shakmaty::Color::Black,
    }
}

/// The drill's task as a heading.
pub fn headline(target: Outcome) -> &'static str {
    match target {
        Outcome::Win => "You are winning. Finish it.",
        Outcome::Draw => "It is level. Hold the draw.",
        Outcome::Loss => "You are losing. Try to save it.",
    }
}

const ROLES: [(Role, &str, &str); 5] = [
    (Role::Queen, "queen", "queens"),
    (Role::Rook, "rook", "rooks"),
    (Role::Bishop, "bishop", "bishops"),
    (Role::Knight, "knight", "knights"),
    (Role::Pawn, "pawn", "pawns"),
];

fn count(board: &Board, color: shakmaty::Color, role: Role) -> usize {
    (board.by_color(color) & board.by_role(role)).count()
}

/// Knights, bishops, rooks and queens of one side.
fn pieces(board: &Board, color: shakmaty::Color) -> usize {
    ROLES
        .iter()
        .filter(|(role, _, _)| *role != Role::Pawn)
        .map(|(role, _, _)| count(board, color, *role))
        .sum()
}

/// "a rook, a knight and 2 pawns"
fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// "You have a rook and 2 pawns more. They have a bishop more." `None` for a text that is no position.
pub fn balance_words(fen: &Fen, me: Color) -> Option<String> {
    let pos = position(fen)?;
    let more = |a: shakmaty::Color, b: shakmaty::Color| -> Vec<String> {
        ROLES
            .iter()
            .filter_map(|(role, one, many)| {
                let extra = count(pos.board(), a, *role)
                    .checked_sub(count(pos.board(), b, *role))
                    .filter(|n| *n > 0)?;
                Some(if extra == 1 {
                    format!("a {one}")
                } else {
                    format!("{extra} {many}")
                })
            })
            .collect()
    };
    let (mine, theirs) = (side(me), side(me.other()));
    let (ours, others) = (more(mine, theirs), more(theirs, mine));
    Some(match (ours.is_empty(), others.is_empty()) {
        (true, true) => "Both sides have the same pieces.".to_owned(),
        (false, true) => format!("You have {} more.", listed(&ours)),
        (true, false) => format!("They have {} more.", listed(&others)),
        (false, false) => format!(
            "You have {} more. They have {} more.",
            listed(&ours),
            listed(&others)
        ),
    })
}

/// Ranks a pawn still has to go, 1 on the rank before the last.
fn steps_left(color: shakmaty::Color, square: Square) -> u32 {
    let rank = u32::from(square.rank());
    match color {
        shakmaty::Color::White => 7 - rank,
        shakmaty::Color::Black => rank,
    }
}

/// The square on which a pawn becomes a queen.
fn last_square(color: shakmaty::Color, square: Square) -> Square {
    Square::from_coords(square.file(), color.relative_rank(shakmaty::Rank::Eighth))
}

fn files_apart(a: Square, b: Square) -> u32 {
    u32::from(a.file()).abs_diff(u32::from(b.file()))
}

/// The pawns no pawn of the other side can stop or take (free pawns), the furthest first. Of two on
/// one file only the front one counts.
fn free_pawns(board: &Board, color: shakmaty::Color) -> Vec<Square> {
    let own = board.by_color(color) & board.pawns();
    let theirs = board.by_color(color.other()) & board.pawns();
    let mut free: Vec<Square> = own
        .into_iter()
        .filter(|s| {
            let ahead = |t: &Square| steps_left(color, *t) < steps_left(color, *s);
            !theirs
                .into_iter()
                .any(|t| ahead(&t) && files_apart(t, *s) <= 1)
                && !own
                    .into_iter()
                    .any(|t| ahead(&t) && files_apart(t, *s) == 0)
        })
        .collect();
    free.sort_by_key(|s| steps_left(color, *s));
    free
}

fn distance(a: Square, b: Square) -> u32 {
    a.distance(b)
}

/// Everything the steps are read from.
struct Look<'a> {
    fen: &'a Fen,
    /// What the engine says of this position, when it is my move.
    engine: Option<&'a DrillMark>,
    pos: Chess,
    mine: shakmaty::Color,
    they: shakmaty::Color,
}

impl Look<'_> {
    fn board(&self) -> &Board {
        self.pos.board()
    }

    fn said(&self, text: String, arrows: Vec<(Square, Square)>) -> Said {
        Said {
            text,
            show: (!arrows.is_empty()).then(|| Picture {
                fen: self.fen.clone(),
                uci: None,
                arrows,
            }),
            better: false,
        }
    }

    /// My pieces minus theirs, pawns left out.
    fn piece_lead(&self) -> i32 {
        let pawns = |c| i32::try_from(count(self.board(), c, Role::Pawn)).unwrap_or(0);
        self.lead() - pawns(self.mine) + pawns(self.they)
    }

    /// My material minus theirs.
    fn lead(&self) -> i32 {
        material(&self.pos, self.mine) - material(&self.pos, self.they)
    }

    fn king(&self, color: shakmaty::Color) -> Option<Square> {
        self.board().king_of(color)
    }

    /// The position with them to move; `None` when they stand in check with me to move, which no
    /// legal position does.
    fn their_turn(&self) -> Option<Chess> {
        if self.pos.turn() == self.they {
            Some(self.pos.clone())
        } else {
            pass(&self.pos)
        }
    }

    fn stop_their_pawn(&self, within: u32) -> Option<Said> {
        let pawn = *free_pawns(self.board(), self.they).first()?;
        let left = steps_left(self.they, pawn);
        if left > within {
            return None;
        }
        let far = if left == 1 {
            "one step".to_owned()
        } else {
            format!("{left} steps")
        };
        Some(self.said(
            format!(
                "Watch their pawn on {pawn}: it is {far} from becoming a queen. Stop it or take it."
            ),
            vec![(pawn, last_square(self.they, pawn))],
        ))
    }

    fn push_my_pawn(&self) -> Option<Said> {
        let pawn = *free_pawns(self.board(), self.mine).first()?;
        // with far more pieces the game is over before a pawn at home gets anywhere
        if self.piece_lead() >= FAR_AHEAD && steps_left(self.mine, pawn) > 3 {
            return None;
        }
        let text = match steps_left(self.mine, pawn) {
            1 => format!("Your pawn on {pawn} is one step from becoming a queen. Get it there."),
            n => format!(
                "Your pawn on {pawn} is free: none of their pawns can stop it. Bring it home, {n} steps."
            ),
        };
        Some(self.said(text, vec![(pawn, last_square(self.mine, pawn))]))
    }

    /// Three pawns against two on one side of the board make a free pawn.
    fn make_a_free_pawn(&self) -> Option<Said> {
        let on = |color, left: bool| -> Vec<Square> {
            (self.board().by_color(color) & self.board().pawns())
                .into_iter()
                .filter(|s| (u32::from(s.file()) < 4) == left)
                .collect()
        };
        if self.piece_lead() >= FAR_AHEAD {
            return None;
        }
        let free = free_pawns(self.board(), self.mine);
        [true, false].into_iter().find_map(|left| {
            let (ours, theirs) = (on(self.mine, left), on(self.they, left));
            if theirs.is_empty()
                || ours.len() <= theirs.len()
                || ours.iter().any(|s| free.contains(s))
            {
                return None;
            }
            // the pawn to push first has none of theirs on its own file
            let front = ours
                .iter()
                .filter(|s| !theirs.iter().any(|t| files_apart(*t, **s) == 0))
                .min_by_key(|s| steps_left(self.mine, **s))?;
            let files = if left { "a to d" } else { "e to h" };
            Some(self.said(
                format!(
                    "On the files {files} you have {} pawns against {}. Push them, with the one on {front} first, and one gets free.",
                    ours.len(),
                    theirs.len()
                ),
                vec![(*front, last_square(self.mine, *front))],
            ))
        })
    }

    /// The most valuable piece both sides have, mine and the nearest of theirs.
    fn shared(&self) -> Option<(Role, Square, Square)> {
        ROLES
            .iter()
            .filter(|(role, _, _)| *role != Role::Pawn)
            .find_map(|(role, _, _)| {
                let of = |c| self.board().by_color(c) & self.board().by_role(*role);
                of(self.mine)
                    .into_iter()
                    .flat_map(|a| of(self.they).into_iter().map(move |b| (*role, a, b)))
                    // bishops on different colours never meet
                    .filter(|(role, a, b)| *role != Role::Bishop || a.is_light() == b.is_light())
                    .min_by_key(|(_, a, b)| (!self.attacks(*a, *b), distance(*a, *b)))
            })
    }

    fn attacks(&self, from: Square, to: Square) -> bool {
        self.board().attacks_from(from).contains(to)
    }

    /// The swap as an arrow, only when the piece can take the other one now: any other arrow would
    /// show a move that is not there.
    fn swap_arrow(&self, mine: Square, theirs: Square) -> Vec<(Square, Square)> {
        if self.attacks(mine, theirs) {
            vec![(mine, theirs)]
        } else {
            Vec::new()
        }
    }

    /// Enough to win with once the shared pieces are gone: a pawn, or a queen or rook of my own.
    fn wins_without_the_shared(&self) -> bool {
        let extra =
            |role| count(self.board(), self.mine, role) > count(self.board(), self.they, role);
        count(self.board(), self.mine, Role::Pawn) > 0 || extra(Role::Queen) || extra(Role::Rook)
    }

    fn swap_pieces(&self) -> Option<Said> {
        let (role, mine, theirs) = self.shared()?;
        // a pawn more does not explain a win: that one is won by an attack, which needs its pieces
        if self.lead() < 2 || self.piece_lead() < 0 || !self.wins_without_the_shared() {
            return None;
        }
        if role == Role::Queen && self.piece_lead() >= 2 {
            return Some(self.said(
                "Offer to swap queens. Without theirs your king is safe, and what you have more of wins.".to_owned(),
                self.swap_arrow(mine, theirs),
            ));
        }
        if let Some(keep) = self.only_bishops_left() {
            return Some(keep);
        }
        let top = |a, b| {
            ROLES
                .iter()
                .filter(|(r, _, _)| *r != Role::Pawn || self.piece_lead() == 0)
                .find(|(r, _, _)| count(self.board(), a, *r) > count(self.board(), b, *r))
        };
        let (best, extra, _) = top(self.mine, self.they)?;
        // against a queen or a rook more, smaller pieces do not get stronger by swaps
        if top(self.they, self.mine).is_some_and(|(r, _, _)| piece_value(*r) >= piece_value(*best))
        {
            return None;
        }
        Some(self.said(
            format!("Swap pieces, not pawns. With every pair that goes, your extra {extra} counts for more."),
            self.swap_arrow(mine, theirs),
        ))
    }

    /// Ahead by pawns only, with bishops on opposite colours: the swap to avoid.
    fn only_bishops_left(&self) -> Option<Said> {
        let lone = |c| {
            let b = self.board().by_color(c) & self.board().bishops();
            (b.count() == 1 && count(self.board(), c, Role::Knight) == 0)
                .then(|| b.first())
                .flatten()
        };
        let (a, b): (Square, Square) = (lone(self.mine)?, lone(self.they)?);
        let rooks = self.board().rooks();
        (self.piece_lead() == 0 && a.is_light() != b.is_light() && rooks.any()).then(|| {
            self.said(
                "Keep a pair of rooks on. Your bishops stand on opposite colours, and with those alone it is often a draw.".to_owned(),
                Vec::new(),
            )
        })
    }

    /// Nothing but their king and pawns is left: the way to mate, by what I have.
    fn mate(&self) -> Option<Said> {
        if pieces(self.board(), self.they) > 0 {
            return None;
        }
        let (queens, rooks) = (
            count(self.board(), self.mine, Role::Queen),
            count(self.board(), self.mine, Role::Rook),
        );
        let (king, own) = (self.king(self.they)?, self.king(self.mine)?);
        let (file, rank) = (u32::from(king.file()), u32::from(king.rank()));
        let on_edge = file == 0 || file == 7 || rank == 0 || rank == 7;
        if queens + rooks >= 2 {
            return Some(if on_edge {
                self.said(
                    "Their king is on the edge. Let one queen or rook hold it there, and give check with the other.".to_owned(),
                    Vec::new(),
                )
            } else {
                self.said(
                    "Drive their king to the edge: one queen or rook holds a line, the other takes the next line.".to_owned(),
                    vec![(king, nearest_edge(king))],
                )
            });
        }
        let name = match (queens, rooks) {
            (1, 0) => "queen",
            (0, 1) => "rook",
            _ => return None,
        };
        let near = distance(king, own) <= 2;
        // their own pawns can shut the king in, and then no help is needed
        let help = if count(self.board(), self.they, Role::Pawn) == 0 {
            format!("a {name} cannot mate alone")
        } else {
            "the mate is easier with its help".to_owned()
        };
        Some(match (on_edge, near) {
            (true, true) => self.said(
                format!("Their king is on the edge and yours is near. Look for mate with the {name}."),
                Vec::new(),
            ),
            (true, false) => self.said(
                format!("Hold their king on the edge with the {name} and walk your king over: {help}."),
                vec![(own, king)],
            ),
            (false, _) => self.said(
                format!("Take squares from their king with the {name} until it stands on the edge. Bring your king too: {help}."),
                vec![(king, nearest_edge(king))],
            ),
        })
    }

    /// They can hardly move: the draw that costs a won game.
    fn stalemate(&self) -> Option<Said> {
        if pieces(self.board(), self.they) > 1 || self.lead() < 3 {
            return None;
        }
        let turn = self.their_turn()?;
        // in check only the king moves, and that is no stalemate
        if !turn.checkers().is_empty() {
            return None;
        }
        let king = self.king(self.they)?;
        let moves = turn.legal_moves();
        let squares: Vec<Square> = moves
            .iter()
            .filter(|m| m.from() == Some(king))
            .map(|m| m.to())
            .collect();
        if moves.is_empty() && self.pos.turn() == self.mine {
            return Some(self.said(
                "Careful, they have no move at all now. Give check or let their king out, or it is stalemate: a draw.".to_owned(),
                vec![],
            ));
        }
        // a pawn or a piece that can move is no stalemate yet
        if moves.len() != squares.len() || squares.len() > 5 {
            return None;
        }
        let left = if squares.len() == 1 {
            "1 square".to_owned()
        } else {
            format!("{} squares", squares.len())
        };
        Some(self.said(
            format!("Leave them a move. Only their king can move, to {left}. If it has none and is not in check, that is stalemate: a draw."),
            squares.into_iter().map(|s| (king, s)).collect(),
        ))
    }

    fn attack(&self) -> Option<Said> {
        let text = if self.piece_lead() >= FAR_AHEAD {
            "Before every move, look at each check and each capture. You have enough for a quick win."
        } else if self.lead() < 2 && self.now().is_none() {
            "You do not have much more than they do: the win is in your attack. Look at each check and each capture."
        } else {
            return None;
        };
        Some(self.said(text.to_owned(), Vec::new()))
    }

    /// Moves to a mate the engine sees from here, when it is my move and the mate is near.
    fn mate_in(&self) -> Option<i8> {
        let mark = self.engine.filter(|_| self.pos.turn() == self.mine)?;
        match (mark.eval, self.mine) {
            (Eval::Mate(n), shakmaty::Color::White) if n > 0 => Some(n),
            (Eval::Mate(n), shakmaty::Color::Black) if n < 0 => n.checked_neg(),
            _ => None,
        }
        .filter(|n| *n <= NEAR_MATE)
    }

    /// What the engine sees in this very position: that there is a mate or something to take, never
    /// which move it is.
    fn now(&self) -> Option<Said> {
        let mark = self.engine?;
        if self.pos.turn() != self.mine {
            return None;
        }
        if let Some(n) = self.mate_in() {
            return Some(self.said(
                if n == 1 {
                    "You can give mate with this move. Find it.".to_owned()
                } else {
                    format!("There is a mate in {n} moves from here. Look for it.")
                },
                Vec::new(),
            ));
        }
        let best = find_move(&self.pos, mark.best.as_deref()?)?;
        (best.is_capture() && exchange(&self.pos, &best) >= 2).then(|| {
            self.said(
                "You can win something right now by taking it. Find it.".to_owned(),
                Vec::new(),
            )
        })
    }

    /// In check there is nothing else to think of (Step 10bs).
    fn answer_check(&self) -> Option<Said> {
        if self.pos.turn() != self.mine {
            return None;
        }
        let check = crate::stuck::check(self.fen)?;
        let lines = check.from.iter().map(|s| (*s, check.king)).collect();
        Some(self.said(check.text, lines))
    }

    /// Far behind: general advice for a close game does not help any more.
    fn set_problems(&self) -> Option<Said> {
        (self.lead() <= -5).then(|| {
            self.said(
                "You are far behind, so set them problems. Look for checks and for pieces they leave unprotected.".to_owned(),
                Vec::new(),
            )
        })
    }

    /// The king is a strong piece once little is left to attack it.
    fn walk_king(&self) -> Option<Said> {
        if self.board().queens().any() || pieces(self.board(), self.they) > 2 {
            return None;
        }
        let king = self.king(self.mine)?;
        let to = [Square::E4, Square::D4, Square::E5, Square::D5]
            .into_iter()
            .min_by_key(|s| distance(king, *s))?;
        (distance(king, to) >= 2).then(|| {
            self.said(
                "Bring your king to the middle. With no queens left it is a strong piece."
                    .to_owned(),
                vec![(king, to)],
            )
        })
    }

    fn winning(&self) -> Vec<Option<Said>> {
        // a mate that is near is the whole plan; only the draw beside it matters too
        if self.mate_in().is_some() {
            return vec![self.now(), self.stalemate()];
        }
        vec![
            self.now(),
            self.stop_their_pawn(2),
            self.mate(),
            self.stalemate(),
            self.attack(),
            self.swap_pieces(),
            self.push_my_pawn(),
            self.make_a_free_pawn(),
            self.stop_their_pawn(4),
            self.walk_king(),
        ]
    }

    fn level(&self) -> Vec<Option<Said>> {
        let behind = self.lead() < 0;
        vec![
            self.now(),
            self.stop_their_pawn(4),
            self.push_my_pawn(),
            behind.then(|| self.swap_pawns()).flatten(),
            self.swap_pieces(),
            self.make_a_free_pawn(),
            self.walk_king(),
            Some(self.careful()),
        ]
    }

    fn losing(&self) -> Vec<Option<Said>> {
        vec![
            self.now(),
            self.stop_their_pawn(3),
            self.push_my_pawn(),
            self.set_problems(),
            self.swap_pawns(),
            self.perpetual(),
            self.walk_king(),
            Some(self.careful()),
        ]
    }

    fn swap_pawns(&self) -> Option<Said> {
        let has = |c| count(self.board(), c, Role::Pawn) > 0;
        (self.lead() > -5 && has(self.mine) && has(self.they)).then(|| {
            self.said(
                "Swap pawns, not pieces. The fewer pawns they have, the harder it is for them to win.".to_owned(),
                Vec::new(),
            )
        })
    }

    fn perpetual(&self) -> Option<Said> {
        (count(self.board(), self.mine, Role::Queen) > 0).then(|| {
            self.said(
                "Look for checks with your queen. The same position three times is a draw."
                    .to_owned(),
                Vec::new(),
            )
        })
    }

    fn careful(&self) -> Said {
        self.said(
            "Before every move, look at what they threaten. Keep each piece protected.".to_owned(),
            Vec::new(),
        )
    }
}

fn nearest_edge(s: Square) -> Square {
    let (file, rank) = (s.file(), s.rank());
    let (f, r) = (u32::from(file), u32::from(rank));
    let ways = [
        (f, Square::from_coords(shakmaty::File::A, rank)),
        (7 - f, Square::from_coords(shakmaty::File::H, rank)),
        (r, Square::from_coords(file, shakmaty::Rank::First)),
        (7 - r, Square::from_coords(file, shakmaty::Rank::Eighth)),
    ];
    ways.into_iter()
        .min_by_key(|(far, _)| *far)
        .map_or(s, |(_, to)| to)
}

/// What to do in this position, at most `MAX_STEPS`, the most urgent first. `now` is what the
/// position is worth to `me`, `engine` what the engine says of this very position (`None`: not
/// known). Empty when the game is over here.
pub fn plan(fen: &Fen, me: Color, now: Outcome, engine: Option<&DrillMark>) -> Vec<Said> {
    let Some(pos) = position(fen) else {
        return Vec::new();
    };
    if fen.finished().is_some() {
        return Vec::new();
    }
    let look = Look {
        fen,
        engine,
        pos,
        mine: side(me),
        they: side(me.other()),
    };
    let steps = match (look.answer_check(), now) {
        (Some(check), _) => vec![Some(check), look.now()],
        (None, Outcome::Win) => look.winning(),
        (None, Outcome::Draw) => look.level(),
        (None, Outcome::Loss) => look.losing(),
    };
    let mut out: Vec<Said> = Vec::new();
    for said in steps.into_iter().flatten() {
        // their pawn can be the first worry and the last: once is enough
        if out.len() < MAX_STEPS && !out.iter().any(|s| s.text == said.text) {
            out.push(said);
        }
    }
    out
}

/// What the search for a drill's reply said of one position: the score, and the move it plays there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrillMark {
    /// Half-moves played before this position.
    pub ply: u32,
    /// From White's view.
    pub eval: Eval,
    /// The engine's move here.
    pub best: Option<String>,
    /// The tables' result for `me`, when the files are there.
    #[serde(default)]
    pub table: Option<Outcome>,
}

/// The tables' result as seen from `me`. Unlike the verdict that decides a drill
/// (`endgames::table_verdict`) it answers with moves on the 50-move count too: it says how the
/// position stands, not how the drill ends.
pub fn table_standing(fen: &Fen, me: Color, result: TbResult) -> Outcome {
    let my_turn = fen.white_to_move() == (me == Color::White);
    match result {
        TbResult::Draw | TbResult::CursedWin | TbResult::BlessedLoss => Outcome::Draw,
        TbResult::Win if my_turn => Outcome::Win,
        TbResult::Loss if !my_turn => Outcome::Win,
        TbResult::Win | TbResult::Loss => Outcome::Loss,
    }
}

/// How a position stands for `me`, and the chance from the engine's score.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    pub outcome: Outcome,
    pub chance: f64,
    /// From the tables: the result is certain, and the engine's percentage says nothing.
    pub exact: bool,
}

impl DrillMark {
    pub fn standing(&self, me: Color) -> Standing {
        let chance = my_chance(self.eval, me);
        Standing {
            outcome: self.table.unwrap_or_else(|| verdict(chance)),
            chance,
            exact: self.table.is_some(),
        }
    }
}

/// The standing of a finished game.
pub fn ended_standing(result: Outcome) -> Standing {
    Standing {
        outcome: result,
        chance: match result {
            Outcome::Win => 100.0,
            Outcome::Draw => 50.0,
            Outcome::Loss => 0.0,
        },
        exact: true,
    }
}

/// "Still winning", "Now level".
pub fn standing_words(target: Outcome, now: Outcome) -> &'static str {
    match (target, now) {
        (Outcome::Win, Outcome::Win) => "Still winning",
        (_, Outcome::Win) => "Now you are winning",
        (Outcome::Draw, Outcome::Draw) => "Still level",
        (_, Outcome::Draw) => "Now it is level",
        (Outcome::Loss, Outcome::Loss) => "Still losing",
        (_, Outcome::Loss) => "Now you are losing",
    }
}

/// One own move that let the result go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slip {
    /// Half-moves played before the move.
    pub ply: u32,
    pub before: Standing,
    pub after: Standing,
}

/// The own moves after which the target was no longer reached, from half-move `from` up to `to`.
/// `my_turn` says whose move a half-move is, `at` how the position before it stands (`None`: not
/// known, and nothing is said of the moves beside it).
pub fn slips(
    target: Outcome,
    from: u32,
    to: u32,
    my_turn: impl Fn(u32) -> bool,
    at: impl Fn(u32) -> Option<Standing>,
) -> Vec<Slip> {
    (from..to)
        .filter(|ply| my_turn(*ply))
        .filter_map(|ply| {
            let (before, after) = (at(ply)?, at(ply + 1)?);
            // a table result needs no margin: the engine's score may not see the change at all
            let fell = before.chance - after.chance >= SLIP_POINTS || (before.exact && after.exact);
            (succeeds(target, before.outcome) && !succeeds(target, after.outcome) && fell)
                .then_some(Slip { ply, before, after })
        })
        .collect()
}

/// "34. Rd1" or "34... Rd1", from the position before the move.
pub fn move_name(before: &Fen, uci: &str) -> Option<String> {
    let pos = position(before)?;
    let mv = find_move(&pos, uci)?;
    let san = shakmaty::san::SanPlus::from_move(pos.clone(), mv);
    let number = pos.fullmoves();
    let dots = if pos.turn().is_white() { "." } else { "..." };
    Some(format!("{number}{dots} {san}"))
}

/// "let the win go" or "let the draw go".
fn let_go(target: Outcome) -> &'static str {
    match target {
        Outcome::Draw => "let the draw go",
        _ => "let the win go",
    }
}

/// "34. Rd1 let the win go: your chance fell from 97% to 45%."
pub fn slip_words(name: &str, target: Outcome, slip: &Slip) -> String {
    if slip.before.exact || slip.after.exact {
        return format!("{name} {}.", let_go(target));
    }
    format!(
        "{name} {}: your chance fell from {}% to {}%.",
        let_go(target),
        percent(slip.before.chance),
        percent(slip.after.chance)
    )
}

/// How a game ended, as far as a drill cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Stalemate,
    Repetition,
    FiftyMoves,
    TooLittle,
    Resigned,
    Time,
    Other,
}

impl Ending {
    /// The rules ended it, with the last move.
    pub fn by_rule(self) -> bool {
        matches!(
            self,
            Ending::Stalemate | Ending::Repetition | Ending::FiftyMoves | Ending::TooLittle
        )
    }
}

/// The words for a result that was let go by the way the game ended. `name` is the last move, when
/// it was his.
pub fn ending_words(ending: Ending, name: Option<&str>, target: Outcome) -> Option<String> {
    let standing = match target {
        Outcome::Win => "winning",
        Outcome::Draw => "level",
        Outcome::Loss => return None,
    };
    let win = target == Outcome::Win;
    Some(match (ending, name) {
        (Ending::Stalemate, Some(name)) if win => {
            format!("{name} left them no move and gave no check. That is stalemate: a draw.")
        }
        (Ending::Repetition, _) if win => {
            "The same position came back three times: a draw.".to_owned()
        }
        (Ending::FiftyMoves, _) if win => {
            "50 moves went by without a capture or a pawn move: a draw.".to_owned()
        }
        (Ending::TooLittle, _) if win => "Too little was left to mate with: a draw.".to_owned(),
        (Ending::Resigned, _) => format!("You gave up while it was still {standing}."),
        (Ending::Time, _) => format!("Your time ran out while it was still {standing}."),
        _ => return None,
    })
}

/// What let the result go: in the game a drill comes from, or in the drill itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WentWrong {
    pub text: String,
    /// "Better was Rd7+." Said once the drill is over: before that it would give the answer away.
    pub better: Option<String>,
    /// The position before the move, for the board.
    pub fen: String,
    /// The move that let it go.
    pub uci: Option<String>,
    /// Half-moves played before it.
    pub ply: u32,
}

impl WentWrong {
    /// The words with the position they speak of; with the better move once the drill is over.
    pub fn said(&self, over: bool) -> Said {
        let text = match &self.better {
            Some(better) if over => format!("{} {better}", self.text),
            _ => self.text.clone(),
        };
        let show = self.uci.as_deref().and_then(|uci| {
            let before = Fen(self.fen.clone());
            let mv = find_move(&position(&before)?, uci)?;
            Some(Picture {
                fen: before.after_uci(uci)?,
                uci: Some(uci.to_owned()),
                arrows: vec![(mv.from()?, mv.to())],
            })
        });
        Said {
            text,
            show,
            better: false,
        }
    }
}

/// The last move that let the result go, or else the ending that did. `None` when nothing did.
/// `fens` holds every position from half-move 0 on, `moves` what was played from each.
#[allow(clippy::too_many_arguments)] // two callers, and each argument is a different thing
pub fn went_wrong(
    target: Outcome,
    from: u32,
    fens: &[Fen],
    moves: &[String],
    me: Color,
    at: impl Fn(u32) -> Option<Standing>,
    best: impl Fn(u32) -> Option<String>,
    ending: Ending,
) -> Option<WentWrong> {
    let index = |ply: u32| usize::try_from(ply).ok();
    let mine = |ply: u32| {
        index(ply)
            .and_then(|i| fens.get(i))
            .is_some_and(|f| f.white_to_move() == (me == Color::White))
    };
    let to = u32::try_from(moves.len()).ok()?;
    let told = |ply: u32, text: &dyn Fn(&str) -> Option<String>| {
        let fen = fens.get(index(ply)?)?;
        let uci = moves.get(index(ply)?)?;
        let better = best(ply)
            .filter(|b| b != uci)
            .and_then(|b| crate::explain::san_line(fen, &[b], 1).into_iter().next())
            .map(|san| format!("Better was {san}."));
        Some(WentWrong {
            text: text(&move_name(fen, uci)?)?,
            better,
            fen: fen.0.clone(),
            uci: Some(uci.clone()),
            ply,
        })
    };
    let last = slips(target, from, to, mine, &at).last().copied();
    let last_move = to.checked_sub(1).filter(|p| *p >= from);
    if let Some(slip) = last {
        // his last move, when the rules ended the game on it or on their answer, is told by that
        let ended_it = ending.by_rule() && last_move.is_some_and(|last| slip.ply + 1 >= last);
        return told(slip.ply, &|name| {
            ended_it
                .then(|| ending_words(ending, Some(name), target))
                .flatten()
                .or_else(|| Some(slip_words(name, target, &slip)))
        });
    }
    // nothing let it go on the board: he gave up or ran out of time while it still stood
    let still = at(to).or_else(|| at(to.checked_sub(1)?))?;
    if !succeeds(target, still.outcome) || !matches!(ending, Ending::Resigned | Ending::Time) {
        return None;
    }
    Some(WentWrong {
        text: ending_words(ending, None, target)?,
        better: None,
        fen: fens.get(index(to)?)?.0.clone(),
        uci: None,
        ply: to,
    })
}

/// What went wrong in the game a drill comes from: `None` when he got what the position was worth.
/// `evals` are the saved scores of its analysis.
pub fn went_wrong_in(
    game: &StoredGame,
    evals: &[PlyEval],
    from: u32,
    me: Color,
    target: Outcome,
) -> Option<WentWrong> {
    use crate::details::Termination as T;
    let result = crate::endgames::outcome_for(game.result, me)?;
    if succeeds(target, result) {
        return None;
    }
    let moves: Vec<String> = game.plies.iter().map(|p| p.uci.clone()).collect();
    let mut fens: Vec<Fen> = game.plies.iter().map(|p| p.fen_before.clone()).collect();
    let last = game.plies.last()?;
    fens.push(last.fen_before.after_uci(&last.uci)?);
    let end = u32::try_from(moves.len()).ok()?;
    let ending = match game.details.termination {
        T::Stalemate => Ending::Stalemate,
        T::Repetition => Ending::Repetition,
        T::FiftyMove => Ending::FiftyMoves,
        T::InsufficientMaterial => Ending::TooLittle,
        // his loss: it was he who gave up or ran out of time
        T::Resignation | T::Abandoned if result == Outcome::Loss => Ending::Resigned,
        T::Time if result == Outcome::Loss => Ending::Time,
        _ => Ending::Other,
    };
    went_wrong(
        target,
        from,
        &fens,
        &moves,
        me,
        |ply| {
            if ending.by_rule() && ply == end {
                return Some(ended_standing(result));
            }
            let row = evals.iter().find(|e| e.ply == ply)?;
            let chance = my_chance(row.eval, me);
            Some(Standing {
                outcome: verdict(chance),
                chance,
                exact: false,
            })
        },
        |ply| evals.iter().find(|e| e.ply == ply)?.best_uci.clone(),
        ending,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fen(text: &str) -> Fen {
        Fen(text.to_owned())
    }

    fn texts(position: &str, me: Color, now: Outcome) -> Vec<String> {
        plan(&fen(position), me, now, None)
            .into_iter()
            .map(|s| s.text)
            .collect()
    }

    fn arrows(said: &Said) -> Vec<String> {
        said.show.as_ref().map_or_else(Vec::new, |p| {
            p.arrows.iter().map(|(a, b)| format!("{a}{b}")).collect()
        })
    }

    #[test]
    fn s10bs_12_what_each_side_has_more_of() {
        let words = |f: &str, me| balance_words(&fen(f), me).unwrap();
        // game 22's kind: a rook against a knight
        let mixed = "5r2/p1p2pk1/b1rp4/8/8/B1N5/P4PPP/3KR3 w - - 0 28";
        assert_eq!(
            words(mixed, Color::Black),
            "You have a rook more. They have a knight more."
        );
        assert_eq!(
            words(mixed, Color::White),
            "You have a knight more. They have a rook more."
        );
        let much = "6k1/5ppp/8/8/8/8/3QRPPP/R3BBK1 w - - 0 41";
        assert_eq!(
            words(much, Color::White),
            "You have a queen, 2 rooks and 2 bishops more."
        );
        assert_eq!(
            words("4k3/p7/8/8/8/8/P7/4K3 w - - 0 1", Color::White),
            "Both sides have the same pieces."
        );
        assert_eq!(balance_words(&fen("no position"), Color::White), None);
    }

    #[test]
    fn s10bs_11_a_bare_king_is_driven_to_the_edge_and_left_a_move() {
        let two = "8/8/8/4k3/8/8/8/R2QK3 w - - 0 1";
        let steps = plan(&fen(two), Color::White, Outcome::Win, None);
        assert!(steps[0].text.starts_with("Drive their king to the edge"));
        assert_eq!(arrows(&steps[0]), vec!["e5h5"]);
        // the queen takes most squares of a king in the corner: a word before it is too late
        let corner = "7k/8/5Q2/8/8/8/8/4K3 b - - 0 1";
        assert!(fen(corner).finished().is_none());
        let steps = plan(&fen(corner), Color::White, Outcome::Win, None);
        assert_eq!(
            steps[0].text,
            "Hold their king on the edge with the queen and walk your king over: a queen cannot mate alone."
        );
    }

    #[test]
    fn s10bs_11_stalemate_is_said_with_the_squares_left() {
        // Black to answer: the king on h8 has h7 only
        let one = "7k/8/8/6Q1/8/8/8/4K3 w - - 0 1";
        let steps = plan(&fen(one), Color::White, Outcome::Win, None);
        let warning = steps
            .iter()
            .find(|s| s.text.contains("stalemate"))
            .expect("a warning");
        assert_eq!(
            warning.text,
            "Leave them a move. Only their king can move, to 1 square. If it has none and is not in check, that is stalemate: a draw."
        );
        assert_eq!(arrows(warning), vec!["h8h7"]);
        // none left, and it is my move
        let none = "7k/8/6Q1/8/8/8/8/4K3 w - - 0 1";
        assert!(
            texts(none, Color::White, Outcome::Win)
                .iter()
                .any(|t| t.starts_with("Careful, they have no move at all now."))
        );
        // a pawn that can move is no stalemate
        let pawn = "7k/p7/8/6Q1/8/8/8/4K3 w - - 0 1";
        assert!(
            !texts(pawn, Color::White, Outcome::Win)
                .iter()
                .any(|t| t.contains("stalemate"))
        );
    }

    #[test]
    fn s10bs_11_a_free_pawn_and_theirs() {
        let steps = plan(
            &fen("4k3/8/8/4P3/8/8/p7/4K3 w - - 0 1"),
            Color::White,
            Outcome::Draw,
            None,
        );
        assert_eq!(
            steps[0].text,
            "Watch their pawn on a2: it is one step from becoming a queen. Stop it or take it."
        );
        assert_eq!(arrows(&steps[0]), vec!["a2a1"]);
        assert_eq!(
            steps[1].text,
            "Your pawn on e5 is free: none of their pawns can stop it. Bring it home, 3 steps."
        );
        assert_eq!(arrows(&steps[1]), vec!["e5e8"]);
        // a pawn beside its road takes it: not free
        assert!(
            !texts(
                "4k3/3p4/8/4P3/8/8/8/4K3 w - - 0 1",
                Color::White,
                Outcome::Draw
            )
            .iter()
            .any(|t| t.contains("is free"))
        );
        // three against two make one, and the pawn to push has none of theirs before it
        let more = "4k3/5pp1/8/8/8/8/5PPP/4K3 w - - 0 1";
        assert!(
            texts(more, Color::White, Outcome::Win).contains(
                &"On the files e to h you have 3 pawns against 2. Push them, with the one on h2 first, and one gets free.".to_owned()
            )
        );
    }

    #[test]
    fn s10bs_11_swaps_help_the_side_with_more_pieces_only() {
        let up = "3rk3/8/8/8/8/8/P7/R2RK3 w - - 0 1";
        let steps = plan(&fen(up), Color::White, Outcome::Win, None);
        let swap = steps
            .iter()
            .find(|s| s.text.starts_with("Swap pieces, not pawns."))
            .expect("a swap");
        assert!(swap.text.contains("your extra rook"));
        // the rook on d1 looks at the one on d8, so the arrow is a move that is there
        assert_eq!(arrows(swap), vec!["d1d8"]);
        let apart = plan(
            &fen("4r1k1/1p3pp1/7p/4p3/8/P1B5/1P3PPP/3R2K1 w - - 0 41"),
            Color::White,
            Outcome::Win,
            None,
        );
        assert!(apart[0].text.starts_with("Swap pieces") && apart[0].show.is_none());
        // three pieces for a queen do not get stronger by swaps
        let for_queen = "r2qk3/8/8/8/8/8/P7/R1BNKBN1 w - - 0 1";
        assert!(
            !texts(for_queen, Color::White, Outcome::Win)
                .iter()
                .any(|t| t.contains("wap"))
        );
        // bishops on two colours never meet
        let colours = "2b1k3/8/8/8/8/8/P7/2B1K1N1 w - - 0 1";
        assert!(
            !texts(colours, Color::White, Outcome::Win)
                .iter()
                .any(|t| t.contains("wap"))
        );
        // ahead by pawns with such bishops, the rooks stay on
        let keep = "r1b1k3/8/8/8/8/8/PPP5/R1B1K3 w - - 0 1";
        assert!(
            texts(keep, Color::White, Outcome::Win)
                .iter()
                .any(|t| t.starts_with("Keep a pair of rooks on."))
        );
    }

    #[test]
    fn s10bs_11_a_mate_or_a_piece_to_take_is_said_without_the_move() {
        let back_rank = fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 41");
        let mark = |eval, best: &str| DrillMark {
            ply: 0,
            eval,
            best: Some(best.to_owned()),
            table: None,
        };
        let first = |f: &Fen, me, m: &DrillMark| plan(f, me, Outcome::Win, Some(m))[0].text.clone();
        assert_eq!(
            first(&back_rank, Color::White, &mark(Eval::Mate(1), "a1a8")),
            "You can give mate with this move. Find it."
        );
        assert_eq!(
            first(&back_rank, Color::White, &mark(Eval::Mate(3), "a1a8")),
            "There is a mate in 3 moves from here. Look for it."
        );
        // a mate against him is no news to look for
        assert_ne!(
            first(&back_rank, Color::White, &mark(Eval::Mate(-3), "a1a8")),
            "There is a mate in 3 moves from here. Look for it."
        );
        // a real position (game 65): the rook on d6 hangs
        let hangs = fen("r1br4/4k1pp/p2R4/1p6/8/5N2/PP3PPP/2K4R b - - 0 21");
        assert_eq!(
            first(&hangs, Color::Black, &mark(Eval::Cp(-758), "d8d6")),
            "You can win something right now by taking it. Find it."
        );
        // at most three steps, each once, and none when the game is over
        assert!(plan(&hangs, Color::Black, Outcome::Win, None).len() <= MAX_STEPS);
        let mated = fen("R5k1/5ppp/8/8/8/8/5PPP/6K1 b - - 1 41");
        assert!(plan(&mated, Color::White, Outcome::Win, None).is_empty());
    }

    #[test]
    fn s10bs_11_far_behind_there_are_other_things_to_do() {
        // in check the way out comes first (S10bs-17); one square lower the queen gives none
        let checked = "6k1/8/8/8/8/8/P7/K6q w - - 0 1";
        assert_eq!(
            texts(checked, Color::White, Outcome::Loss),
            ["You are in check from the queen on h1. Only your king can move."]
        );
        let lost = "6k1/8/8/8/8/8/P6q/K7 w - - 0 1";
        let steps = texts(lost, Color::White, Outcome::Loss);
        assert!(steps.iter().any(|t| t.starts_with("You are far behind")));
        assert!(!steps.iter().any(|t| t.starts_with("Swap pawns")));
    }

    fn standing(chance: f64) -> Option<Standing> {
        Some(Standing {
            outcome: verdict(chance),
            chance,
            exact: false,
        })
    }

    #[test]
    fn s10bs_14_the_slip_is_the_last_own_move_that_let_the_result_go() {
        // chances before half-moves 0..=6, his moves are the even ones
        let chances = [95.0, 60.0, 90.0, 55.0, 55.0, 20.0, 20.0];
        let at = |ply: u32| standing(chances[ply as usize]);
        let found = slips(Outcome::Win, 0, 6, |p| p % 2 == 0, at);
        assert_eq!(found.iter().map(|s| s.ply).collect::<Vec<_>>(), vec![0, 2]);
        // from 55 to 20 no win was there to let go; for a drill to hold a draw it is the slip
        let found = slips(Outcome::Draw, 0, 6, |p| p % 2 == 0, at);
        assert_eq!(found.iter().map(|s| s.ply).collect::<Vec<_>>(), vec![4]);
        // a drift over the line is no slip, and an unknown position says nothing
        let drift = [72.0, 68.0];
        let near = |ply: u32| standing(drift[ply as usize]);
        assert!(slips(Outcome::Win, 0, 1, |_| true, near).is_empty());
        assert!(slips(Outcome::Win, 0, 1, |_| true, |_| None).is_empty());
        // any result will do in a lost position
        assert!(slips(Outcome::Loss, 0, 6, |_| true, at).is_empty());
    }

    #[test]
    fn s10bs_13_what_went_wrong_names_the_move_and_the_better_one_only_at_the_end() {
        let start = fen("7k/8/8/6Q1/8/8/8/4K3 w - - 0 60");
        let after = start.after_uci("g5g6").unwrap();
        let wrong = went_wrong(
            Outcome::Win,
            0,
            &[start.clone(), after.clone()],
            &["g5g6".to_owned()],
            Color::White,
            |ply| {
                if ply == 0 {
                    standing(100.0)
                } else {
                    Some(ended_standing(Outcome::Draw))
                }
            },
            |_| Some("e1e2".to_owned()),
            Ending::Stalemate,
        )
        .expect("it went wrong");
        assert_eq!(
            wrong.said(false).text,
            "60. Qg6 left them no move and gave no check. That is stalemate: a draw."
        );
        assert_eq!(
            wrong.said(true).text,
            "60. Qg6 left them no move and gave no check. That is stalemate: a draw. Better was Ke2."
        );
        // the board shows the position it left
        let shown = wrong.said(false);
        assert_eq!(shown.show.as_ref().map(|p| p.fen.clone()), Some(after));
        assert_eq!(arrows(&shown), vec!["g5g6"]);
    }

    #[test]
    fn s10bs_13_giving_up_is_said_only_while_the_result_still_stood() {
        let start = fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 41");
        let story = |chance: f64, ending| {
            went_wrong(
                Outcome::Win,
                0,
                std::slice::from_ref(&start),
                &[],
                Color::White,
                |_| standing(chance),
                |_| None,
                ending,
            )
            .map(|w| w.text)
        };
        assert_eq!(
            story(97.0, Ending::Resigned).as_deref(),
            Some("You gave up while it was still winning.")
        );
        assert_eq!(
            story(97.0, Ending::Time).as_deref(),
            Some("Your time ran out while it was still winning.")
        );
        assert_eq!(story(40.0, Ending::Resigned), None);
        assert_eq!(story(97.0, Ending::Other), None);
        // a last move that lost, then giving up: the move is the news, not the giving up
        let after = start.after_uci("a1a3").unwrap();
        let wrong = went_wrong(
            Outcome::Win,
            0,
            &[start.clone(), after],
            &["a1a3".to_owned()],
            Color::White,
            |ply| standing(if ply == 0 { 97.0 } else { 5.0 }),
            |_| Some("a1a8".to_owned()),
            Ending::Resigned,
        )
        .expect("the move");
        assert_eq!(
            wrong.said(true).text,
            "41. Ra3 let the win go: your chance fell from 97% to 5%. Better was Ra8#."
        );
    }

    #[test]
    fn s10bs_14_the_tables_decide_how_it_stands_when_they_know() {
        let white = fen("4k3/4b3/8/8/8/8/8/R3K3 w - - 3 41");
        assert_eq!(
            table_standing(&white, Color::White, TbResult::Draw),
            Outcome::Draw
        );
        assert_eq!(
            table_standing(&white, Color::White, TbResult::Win),
            Outcome::Win
        );
        assert_eq!(
            table_standing(&white, Color::Black, TbResult::Win),
            Outcome::Loss
        );
        assert_eq!(
            table_standing(&white, Color::Black, TbResult::Loss),
            Outcome::Win
        );
        let mark = DrillMark {
            ply: 0,
            eval: Eval::Cp(600),
            best: None,
            table: Some(Outcome::Draw),
        };
        assert_eq!(mark.standing(Color::White).outcome, Outcome::Draw);
        assert_eq!(
            standing_words(Outcome::Win, Outcome::Draw),
            "Now it is level"
        );
        assert_eq!(standing_words(Outcome::Win, Outcome::Win), "Still winning");
        assert_eq!(standing_words(Outcome::Draw, Outcome::Draw), "Still level");
    }

    #[test]
    fn s10bs_17_in_check_the_plan_is_the_way_out_and_nothing_else() {
        let f = Fen("2n5/6kp/2N2p2/2B3p1/2K1P3/5P2/PP4PP/2r3NR w - - 2 30".to_owned());
        let steps = plan(&f, Color::White, Outcome::Win, None);
        assert_eq!(steps.len(), 1);
        assert_eq!(
            steps[0].text,
            "You are in check from the rook on c1. Only your king can move."
        );
        let picture = steps[0].show.as_ref().expect("an arrow");
        assert_eq!(picture.arrows, vec![(Square::C1, Square::C4)]);
        // the other side has given it: what to do is about the time after their answer
        let theirs = plan(&f, Color::Black, Outcome::Loss, None);
        assert!(theirs.iter().all(|s| !s.text.contains("in check")));
        // a check that can be answered with a capture that wins something keeps that hint
        let f = Fen("4k3/8/8/8/4r3/5B2/8/4K3 w - - 0 1".to_owned());
        let mark = DrillMark {
            ply: 0,
            eval: Eval::Cp(300),
            best: Some("f3e4".to_owned()),
            table: None,
        };
        let steps = plan(&f, Color::White, Outcome::Win, Some(&mark));
        assert_eq!(steps.len(), 2);
        assert!(steps[1].text.starts_with("You can win something right now"));
    }
}
