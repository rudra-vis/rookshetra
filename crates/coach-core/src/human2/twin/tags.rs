//! The rows part 4 adds to the twin comparison, read from the pickers' own tags of the move played:
//! captures, checks, taking back, mate in one, and his control numbers (a square they control, a
//! new piece brought in, a piece kept in the fight).

use super::{Judged, Stat, TwinRow, row};
use crate::human2::pick1::{self, Before, Picker, TAGS};
use crate::human2::{Share, Turn};
use crate::model::{Color, Fen, Finish, Ply};

/// What one side's judged moves in a window of a game did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TagRead {
    pub white: bool,
    /// The judged moves read.
    pub moves: u32,
    pub captures: u32,
    pub checks: u32,
    /// Moves onto a square the other side controls.
    pub unsafe_there: u32,
    /// Moves that bring a new piece into the fight.
    pub new_piece: u32,
    /// Moves of a piece already in the fight.
    pub in_fight: u32,
    /// Turns on which a capture could take back, and how often one was played.
    pub take_back: Share,
    /// Turns with a mating move, and how often one was played.
    pub mate: Share,
}

/// Whether the move mates.
fn mates(fen: &Fen, uci: &str) -> bool {
    fen.after_uci(uci)
        .and_then(|after| after.finished())
        .is_some_and(|f| matches!(f, Finish::Win(_)))
}

fn column(name: &str) -> Option<usize> {
    TAGS.iter().position(|t| *t == name)
}

fn count(read: &mut TagRead, fen: &Fen, turn: &Turn, at: usize, before: &Before) -> Option<()> {
    let rows = pick1::tags(Picker::Control, fen, turn, before)?;
    let played = rows.get(at)?;
    let on = |row: &[f64], name: &str| {
        column(name)
            .and_then(|c| row.get(c))
            .is_some_and(|v| *v > 0.0)
    };
    read.moves += 1;
    read.captures += u32::from(on(played, "capture"));
    read.checks += u32::from(on(played, "check"));
    read.unsafe_there += u32::from(on(played, "control_unsafe"));
    read.new_piece += u32::from(on(played, "control_new_piece"));
    read.in_fight += u32::from(on(played, "control_focus"));
    if rows.iter().any(|r| on(r, "takes_back")) {
        read.take_back.cases += 1;
        read.take_back.hits += u32::from(on(played, "takes_back"));
    }
    if turn.moves.iter().any(|m| mates(fen, &m.uci)) {
        read.mate.cases += 1;
        read.mate.hits += u32::from(turn.moves.get(at).is_some_and(|m| mates(fen, &m.uci)));
    }
    Some(())
}

/// Reads `color`'s judged moves in the first `window` plies of a judged game.
pub fn tag_read(plies: &[Ply], judged: &[Judged], color: Color, window: usize) -> TagRead {
    let mut read = TagRead {
        white: color == Color::White,
        ..TagRead::default()
    };
    for (i, (ply, j)) in plies.iter().zip(judged).take(window).enumerate() {
        let Some((turn, at)) = j.turn.as_ref().filter(|_| j.color == color) else {
            continue;
        };
        let back = |n: usize| i.checked_sub(n);
        let before = Before {
            prev: back(1)
                .and_then(|at| plies.get(at))
                .map(|p| (p.fen_before.clone(), p.uci.clone())),
            own: back(2).and_then(|at| plies.get(at)).map(|p| p.uci.clone()),
            own_weak: back(2)
                .and_then(|at| judged.get(at))
                .and_then(|j| j.turn.as_ref())
                .is_some_and(|(t, at)| t.moves.get(*at).is_some_and(|m| m.option.is_some())),
        };
        // a turn whose tags cannot be read is not counted; `moves` says how many were
        let _ = count(&mut read, &ply.fen_before, turn, *at, &before);
    }
    read
}

/// The rows, real games against twin games, one read a game.
pub fn tag_rows(real: &[TagRead], twin: &[TagRead]) -> Vec<TwinRow> {
    let of = |name: &str, cell: &dyn Fn(&TagRead) -> (f64, f64)| {
        let r: Vec<(f64, f64)> = real.iter().map(cell).collect();
        let t: Vec<(f64, f64)> = twin.iter().map(cell).collect();
        row(name, Stat::Share, &r, &t)
    };
    let per_100 = |name: &str, held: fn(&TagRead) -> u32| {
        of(name, &move |g| {
            (100.0 * f64::from(held(g)), f64::from(g.moves))
        })
    };
    let share = |name: &str, held: fn(&TagRead) -> Share| {
        of(name, &move |g| {
            (100.0 * f64::from(held(g).hits), f64::from(held(g).cases))
        })
    };
    vec![
        per_100("captures per 100", |g| g.captures),
        per_100("checks per 100", |g| g.checks),
        share("takes back, % of the turns it could", |g| g.take_back),
        share("mate in one played, % of the turns with one", |g| g.mate),
        per_100("lands on a square they control per 100", |g| g.unsafe_there),
        per_100("brings a new piece in per 100", |g| g.new_piece),
        per_100("keeps using a piece in the fight per 100", |g| g.in_fight),
    ]
}
