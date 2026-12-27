//! Where the better move leads (Step 10bl): what stands on the board after the first moves of the
//! engine's saved line that was not there before, and each of its moves with what it does. Rules on
//! the board only; no move is named that the line does not hold.

use crate::because::line_net;
use crate::material::{find_move, position};
use crate::model::Fen;
use crate::move_says;
use shakmaty::fen::Fen as BoardFen;
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, EnPassantMode, Position, Rank, Role, Square};

/// How much of the line is looked at, in half-moves.
const PLIES: usize = 6;
/// How many things are said at most.
const SAID: usize = 2;

/// One thing the line reaches for the side that starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// One of its moves gives checkmate.
    Mates,
    /// It is this many points of material ahead of where it started.
    Wins(i32),
    /// Its king is castled.
    Castled,
    /// Both queens are gone.
    QueensTraded,
    /// Pawns of its own on squares of the middle that had none.
    Pawns(Vec<Square>),
    /// Knights and bishops it brought off the back rank that still stand there at the end. Said
    /// after anything else, when there is room for it (Step 10bo, as in the preview).
    BringsOut(Vec<Role>),
}

/// One move of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub san: String,
    pub uci: String,
    /// The position after it.
    pub fen: Fen,
    /// What it does, read off the board ("takes space in the centre."), when it can be said.
    pub does: Option<String>,
}

fn central(pos: &Chess, side: Color) -> Vec<Square> {
    let pawns = pos.board().pawns() & pos.board().by_color(side);
    let deep = if side == Color::White { '6' } else { '3' };
    pawns
        .into_iter()
        .filter(|s| {
            let (file, rank) = (s.file().char(), s.rank().char());
            matches!(file, 'c'..='f') && matches!(rank, '4' | '5')
                || matches!(file, 'd' | 'e') && rank == deep
        })
        .collect()
}

/// What the line reaches, at most two things; empty when nothing on the board is worth saying, and
/// `None` when there is no line of at least two half-moves to look at.
pub fn reaches(fen: &Fen, line: &[String]) -> Option<Vec<Reach>> {
    let start = position(fen)?;
    let me = start.turn();
    let home = if me == Color::White {
        Rank::First
    } else {
        Rank::Eighth
    };
    let mut pos = start.clone();
    let mut mates = false;
    let mut castled = false;
    let mut out: Vec<(Square, Role)> = Vec::new();
    let mut played = 0;
    for (i, uci) in line.iter().take(PLIES).enumerate() {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        let mine = i % 2 == 0;
        if mine {
            castled |= mv.is_castle();
            let from = mv.from();
            let again = out.iter().position(|(at, _)| Some(*at) == from);
            if again.is_some()
                || matches!(mv.role(), Role::Knight | Role::Bishop)
                    && from.is_some_and(|f| f.rank() == home)
            {
                match again {
                    Some(k) => out[k].0 = mv.to(),
                    None => out.push((mv.to(), mv.role())),
                }
            }
        } else {
            // taken: it is not out any more
            out.retain(|(at, _)| *at != mv.to());
        }
        let Ok(next) = pos.clone().play(mv) else {
            break;
        };
        pos = next;
        mates |= mine && pos.is_checkmate();
        played = i + 1;
    }
    if played < 2 && !mates {
        return None;
    }
    let mut found = Vec::new();
    if mates {
        found.push(Reach::Mates);
    }
    let moves: Vec<&str> = line.iter().map(String::as_str).collect();
    // still there when the rest of the line is played: material that goes back was not won
    let won = line_net(&start, &moves, PLIES)
        .0
        .min(line_net(&start, &moves, moves.len()).0);
    if won >= 1 && !mates {
        found.push(Reach::Wins(won));
    }
    if castled {
        found.push(Reach::Castled);
    }
    let queens = |p: &Chess| p.board().queens().count();
    if queens(&start) == 2 && queens(&pos) == 0 {
        found.push(Reach::QueensTraded);
    }
    let (before, now) = (central(&start, me), central(&pos, me));
    let new: Vec<Square> = now
        .iter()
        .filter(|s| !before.contains(s))
        .copied()
        .collect();
    if now.len() > before.len() && !new.is_empty() {
        found.push(Reach::Pawns(new.into_iter().take(SAID).collect()));
    }
    found.truncate(SAID);
    out.retain(|(at, _)| at.rank() != home);
    if found.len() < SAID && !out.is_empty() && !mates {
        found.push(Reach::BringsOut(
            out.into_iter().map(|(_, role)| role).collect(),
        ));
    }
    Some(found)
}

/// Each move of the line with the position after it and what it does. `me` is the person's side:
/// the other side's pieces are then "your opponent's", not a colour.
pub fn steps(fen: &Fen, line: &[String], me: Option<crate::model::Color>) -> Vec<Step> {
    let Some(mut pos) = position(fen) else {
        return Vec::new();
    };
    let mut at = fen.clone();
    let mut out = Vec::new();
    for uci in line {
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        let san = SanPlus::from_move(pos.clone(), mv).to_string();
        let does = move_says::does(&at, uci).map(|text| in_your_words(&text, me));
        let Ok(next) = pos.clone().play(mv) else {
            break;
        };
        pos = next;
        at = Fen(BoardFen::from_position(&pos, EnPassantMode::Legal).to_string());
        out.push(Step {
            san,
            uci: uci.clone(),
            fen: at.clone(),
            does,
        });
    }
    out
}

/// "Black’s pieces" as "your pieces" or "your opponent’s pieces" when the person's side is known.
fn in_your_words(text: &str, me: Option<crate::model::Color>) -> String {
    let Some(me) = me else {
        return text.to_owned();
    };
    let (mine, theirs) = match me {
        crate::model::Color::White => ("White\u{2019}s", "Black\u{2019}s"),
        crate::model::Color::Black => ("Black\u{2019}s", "White\u{2019}s"),
    };
    text.replace(mine, "your")
        .replace(theirs, "your opponent\u{2019}s")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(fen: &str, line: &str) -> Option<Vec<Reach>> {
        let line: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        reaches(&Fen(fen.to_owned()), &line)
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn s10bl_11_pawns_in_the_middle() {
        assert_eq!(
            of(START, "e2e4 e7e6 d2d4 d7d6"),
            Some(vec![Reach::Pawns(vec![Square::D4, Square::E4])])
        );
    }

    #[test]
    fn s10bl_11_a_mate_and_material_and_castling() {
        assert_eq!(
            of("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1", "a1a8"),
            Some(vec![Reach::Mates])
        );
        assert_eq!(
            of("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1", "d1d5 e8e7 e1e2"),
            Some(vec![Reach::Wins(3)])
        );
        assert_eq!(
            of("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1 e8e7"),
            Some(vec![Reach::Castled])
        );
    }

    #[test]
    fn s10bl_11_only_the_movers_own_moves_bring_pieces_out_and_win() {
        // White's king steps aside; Black's pawn takes a pawn: nothing of the line's to say
        assert_eq!(
            of("4k3/8/8/8/8/3p4/4P3/3K4 w - - 0 1", "d1c1 d3e2"),
            Some(Vec::new())
        );
        assert_eq!(
            of(START, "g1f3 g8f6 b1c3 b8c6"),
            Some(vec![Reach::BringsOut(vec![Role::Knight, Role::Knight])])
        );
        assert_eq!(of(START, "e2e4"), None);
    }

    // Step 10bo: "your knight is out" is a claim about where the line ends
    #[test]
    fn s10bo_10_a_piece_is_out_only_when_it_still_stands_there_at_the_end() {
        // beside the pawns, as in the preview
        assert_eq!(
            of(START, "d2d4 d7d5 g1f3 g8f6"),
            Some(vec![
                Reach::Pawns(vec![Square::D4]),
                Reach::BringsOut(vec![Role::Knight])
            ])
        );
        // it goes on to another square: still one knight
        assert_eq!(
            of(START, "g1f3 a7a6 f3e5 a6a5"),
            Some(vec![Reach::BringsOut(vec![Role::Knight])])
        );
        // it goes back home, or it is taken
        assert_eq!(of(START, "g1f3 a7a6 f3g1 a6a5"), Some(Vec::new()));
        assert_eq!(
            of(START, "g1f3 b8c6 f3e5 c6e5"),
            Some(Vec::new()),
            "a knight that was taken is not out"
        );
        // a mate needs nothing after it
        let mate = of(
            "6k1/5ppp/8/8/8/8/8/R3KB2 w - - 0 1",
            "f1c4 h7h6 a1a8 g8h7 e1d1 h7g6",
        );
        assert!(
            matches!(mate.as_deref(), Some([Reach::BringsOut(_)])),
            "{mate:?}"
        );
    }

    #[test]
    fn s10bl_11_material_that_is_taken_back_is_not_won() {
        // Qxd5 and the king takes the queen back later: nothing stays won
        assert_eq!(
            of(
                "4k3/2r5/8/3n4/8/8/8/3QK3 w - - 0 1",
                "d1d5 c7d7 e1e2 d7d5 e2e3 e8e7"
            ),
            Some(Vec::new())
        );
    }

    #[test]
    fn s10bl_11_each_move_says_what_it_does_in_the_persons_words() {
        let line: Vec<String> = vec!["h2h3".into(), "a7a6".into()];
        let steps = steps(
            &Fen(START.to_owned()),
            &line,
            Some(crate::model::Color::White),
        );
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].san, "h3");
        assert!(
            steps[0]
                .does
                .as_deref()
                .unwrap()
                .contains("your opponent\u{2019}s pieces")
        );
        assert!(steps[1].does.as_deref().unwrap().contains("your pieces"));
        assert!(steps[1].fen.0.starts_with("rnbqkbnr/1ppppppp/p7/"));
    }
}
