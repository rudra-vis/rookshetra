//! A second chess board: 64 squares and attack geometry walked square by square, with no attack
//! tables and no shakmaty. The exchange and Square control references stand on it.

/// One piece: its colour and its lower-case letter (`p n b r q k`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Man {
    pub white: bool,
    pub role: u8,
}

/// Squares run a1 = 0, b1 = 1, ... h8 = 63.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Board(pub [Option<Man>; 64]);

const KNIGHT: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];
const STRAIGHT: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// `"a1"` for 0, `"h8"` for 63.
pub fn name(square: usize) -> String {
    let file = char::from(b'a' + (square % 8) as u8);
    format!("{file}{}", square / 8 + 1)
}

fn step(square: usize, files: i8, ranks: i8) -> Option<usize> {
    let file = i8::try_from(square % 8).ok()? + files;
    let rank = i8::try_from(square / 8).ok()? + ranks;
    if !(0..8).contains(&file) || !(0..8).contains(&rank) {
        return None;
    }
    usize::try_from(rank * 8 + file).ok()
}

impl Board {
    /// The board of a FEN's first field; `None` when it is not eight ranks of eight squares.
    pub fn from_fen(fen: &str) -> Option<Board> {
        let ranks: Vec<&str> = fen.split_whitespace().next()?.split('/').collect();
        if ranks.len() != 8 {
            return None;
        }
        let mut squares = [None; 64];
        for (from_top, text) in ranks.iter().enumerate() {
            let mut file = 0;
            for c in text.chars() {
                if let Some(empty) = c.to_digit(10) {
                    file += empty as usize;
                    continue;
                }
                let role = c.to_ascii_lowercase();
                if !"pnbrqk".contains(role) || file > 7 {
                    return None;
                }
                *squares.get_mut((7 - from_top) * 8 + file)? = Some(Man {
                    white: c.is_ascii_uppercase(),
                    role: role as u8,
                });
                file += 1;
            }
            if file != 8 {
                return None;
            }
        }
        Some(Board(squares))
    }

    pub fn at(&self, square: usize) -> Option<Man> {
        self.0.get(square).copied().flatten()
    }

    pub fn set(&mut self, square: usize, man: Option<Man>) {
        if let Some(slot) = self.0.get_mut(square) {
            *slot = man;
        }
    }

    pub fn king(&self, white: bool) -> Option<usize> {
        (0..64).find(|s| self.at(*s) == Some(Man { white, role: b'k' }))
    }

    /// True when the piece on `from` attacks `to`: the way it moves when it takes, with every
    /// square between a queen, rook or bishop and its target empty. Pins and checks do not count.
    pub fn attacks(&self, from: usize, to: usize) -> bool {
        let Some(man) = self.at(from) else {
            return false;
        };
        let lands = |steps: &[(i8, i8)]| steps.iter().any(|(f, r)| step(from, *f, *r) == Some(to));
        let slides = |rays: &[(i8, i8)]| {
            rays.iter().any(|(f, r)| {
                let mut at = from;
                while let Some(next) = step(at, *f, *r) {
                    if next == to {
                        return true;
                    }
                    if self.at(next).is_some() {
                        return false;
                    }
                    at = next;
                }
                false
            })
        };
        match man.role {
            b'p' => {
                let ahead = if man.white { 1 } else { -1 };
                lands(&[(-1, ahead), (1, ahead)])
            }
            b'n' => lands(&KNIGHT),
            b'k' => lands(&STRAIGHT) || lands(&DIAGONAL),
            b'b' => slides(&DIAGONAL),
            b'r' => slides(&STRAIGHT),
            b'q' => slides(&STRAIGHT) || slides(&DIAGONAL),
            _ => false,
        }
    }

    /// The squares of `white`'s pieces that attack `square`, a1 first.
    pub fn attackers(&self, square: usize, white: bool) -> Vec<usize> {
        (0..64)
            .filter(|from| *from != square)
            .filter(|from| self.at(*from).is_some_and(|m| m.white == white))
            .filter(|from| self.attacks(*from, square))
            .collect()
    }

    /// True when `white`'s king is attacked.
    pub fn in_check(&self, white: bool) -> bool {
        self.king(white)
            .is_some_and(|k| !self.attackers(k, !white).is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(text: &str) -> usize {
        (0..64).find(|s| name(*s) == text).unwrap()
    }

    #[test]
    fn s10al_7_the_second_board_reads_a_fen_and_walks_rays() {
        let b = Board::from_fen("4k3/8/8/8/1b6/8/3P4/R3K2r w Q - 0 1").unwrap();
        assert_eq!(
            b.at(sq("b4")),
            Some(Man {
                white: false,
                role: b'b'
            })
        );
        // the pawn on d2 blocks the bishop's line to e1
        assert!(b.attacks(sq("b4"), sq("d2")));
        assert!(!b.attacks(sq("b4"), sq("e1")));
        // the king stands between the rook on a1 and the one on h1
        assert!(!b.attacks(sq("a1"), sq("h1")));
        assert_eq!(b.attackers(sq("e1"), false), vec![sq("h1")]);
        assert!(b.in_check(true) && !b.in_check(false));
        assert!(b.attacks(sq("d2"), sq("c3")) && !b.attacks(sq("d2"), sq("d3")));
        assert_eq!(Board::from_fen("8/8/8"), None);
        assert_eq!(Board::from_fen("9/8/8/8/8/8/8/8 w - - 0 1"), None);
    }
}
