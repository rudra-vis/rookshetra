//! The opening tree (Step 10p): the moves of his own games in one opening family, merged by move
//! order, with how often he and his opponents chose each move and how the games went. Pure: it
//! reads stored games and nothing else. A transposition stays two branches (the same position
//! reached by another move order is a different node), and a node with one game ends its branch.

use crate::model::{Color, Fen, GameId, GameResult, PlyEval, StoredGame};
use crate::openings;

/// The tree goes down to move 10: this many half-moves.
pub const MAX_PLIES: usize = 20;

/// One move of the tree and the games that played it after the same moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub uci: String,
    pub san: String,
    /// The half-move's index in the game: 0 is White's first move.
    pub ply: u32,
    /// Who played it.
    pub mover: Color,
    /// The games that reached this node, oldest id first.
    pub games: Vec<GameId>,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// The position after this move.
    pub fen_after: Fen,
    /// The position after this move is one the opening book names.
    pub book: bool,
    /// The next moves, most played first (ties by move).
    pub children: Vec<Node>,
}

impl Node {
    /// Points per finished game, 0 to 1; `None` before any finished game.
    pub fn score(&self) -> Option<f64> {
        let finished = self.wins + self.draws + self.losses;
        (finished > 0)
            .then(|| (f64::from(self.wins) + f64::from(self.draws) / 2.0) / f64::from(finished))
    }
}

/// The tree of one family with one colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub family: String,
    pub color: Color,
    /// Every game of the family with this colour, oldest id first.
    pub games: Vec<GameId>,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// White's first moves.
    pub children: Vec<Node>,
}

/// One game with its saved evals, as the report reads them.
pub type TreeGame = (GameId, StoredGame, Vec<PlyEval>);

/// True when `game` is one of his own games in `family` played with `color`: the games a tree is
/// made of. Study and engine games never are (Step 10w).
pub fn belongs(game: &StoredGame, family: &str, color: Color) -> bool {
    game.details.origin == crate::details::Origin::Own
        && game.my_color == Some(color)
        && openings::game_family(game).is_some_and(|f| f.eq_ignore_ascii_case(family))
}

fn tally(
    node_wins: &mut u32,
    node_draws: &mut u32,
    node_losses: &mut u32,
    game: &StoredGame,
    color: Color,
) {
    match (game.result, color) {
        (GameResult::Draw, _) => *node_draws += 1,
        (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => {
            *node_wins += 1;
        }
        (GameResult::WhiteWins, Color::Black) | (GameResult::BlackWins, Color::White) => {
            *node_losses += 1;
        }
        (GameResult::Unfinished, _) => {}
    }
}

/// The tree of `family` (as the book names it) for his games with `color`.
pub fn build(games: &[TreeGame], family: &str, color: Color) -> Tree {
    let mut tree = Tree {
        family: family.to_owned(),
        color,
        games: Vec::new(),
        wins: 0,
        draws: 0,
        losses: 0,
        children: Vec::new(),
    };
    for (id, game, _) in games {
        if !belongs(game, family, color) {
            continue;
        }
        tree.games.push(*id);
        tally(
            &mut tree.wins,
            &mut tree.draws,
            &mut tree.losses,
            game,
            color,
        );
        let mut level = &mut tree.children;
        for (i, ply) in game.plies.iter().take(MAX_PLIES).enumerate() {
            let at = match level.iter().position(|n| n.uci == ply.uci) {
                Some(at) => at,
                None => {
                    level.push(Node {
                        uci: ply.uci.clone(),
                        san: ply.san.clone(),
                        ply: u32::try_from(i).unwrap_or(u32::MAX),
                        mover: if ply.fen_before.white_to_move() {
                            Color::White
                        } else {
                            Color::Black
                        },
                        games: Vec::new(),
                        wins: 0,
                        draws: 0,
                        losses: 0,
                        fen_after: ply
                            .fen_before
                            .after_uci(&ply.uci)
                            .unwrap_or_else(|| ply.fen_before.clone()),
                        book: openings::leads_to_book(&ply.fen_before, &ply.uci),
                        children: Vec::new(),
                    });
                    level.len() - 1
                }
            };
            let node = &mut level[at];
            node.games.push(*id);
            tally(
                &mut node.wins,
                &mut node.draws,
                &mut node.losses,
                game,
                color,
            );
            level = &mut node.children;
        }
    }
    prune(&mut tree.children);
    tree
}

/// Orders each level (most played first) and cuts the branch below a node with one game.
fn prune(level: &mut [Node]) {
    level.sort_by(|a, b| {
        b.games
            .len()
            .cmp(&a.games.len())
            .then_with(|| a.uci.cmp(&b.uci))
    });
    for node in level.iter_mut() {
        if node.games.len() <= 1 {
            node.children.clear();
        } else {
            prune(&mut node.children);
        }
    }
}

/// Every node of the tree, parents before children.
pub fn walk(tree: &Tree) -> Vec<&Node> {
    fn go<'a>(level: &'a [Node], out: &mut Vec<&'a Node>) {
        for n in level {
            out.push(n);
            go(&n.children, out);
        }
    }
    let mut out = Vec::new();
    go(&tree.children, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::{GameDetails, Origin};
    use crate::model::{Fen, Ply, START_FEN, SourceName, TimeControl, UserId};
    use time::OffsetDateTime;

    fn plies(moves: &[&str]) -> Vec<Ply> {
        let mut fen = Fen(START_FEN.into());
        let mut out = Vec::new();
        for uci in moves {
            let san = fen.san_of(uci).expect("a legal move");
            out.push(Ply {
                san,
                uci: (*uci).into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = fen.after_uci(uci).expect("a legal move");
        }
        out
    }

    fn game(id: i64, moves: &[&str], color: Color, result: GameResult, origin: Origin) -> TreeGame {
        (
            GameId(id),
            StoredGame {
                user: UserId("ann".into()),
                source: SourceName::Lichess,
                source_id: format!("g{id}"),
                pgn: "*".into(),
                played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("a time"),
                white: "ann".into(),
                black: "bob".into(),
                my_color: Some(color),
                result,
                time_control: TimeControl::Unknown,
                my_rating: None,
                opening_eco: None,
                details: GameDetails {
                    origin,
                    ..GameDetails::default()
                },
                plies: plies(moves),
            },
            Vec::new(),
        )
    }

    const SCAN: [&str; 4] = ["e2e4", "d7d5", "e4d5", "d8d5"];

    fn own(id: i64, moves: &[&str], result: GameResult) -> TreeGame {
        game(id, moves, Color::Black, result, Origin::Own)
    }

    #[test]
    fn s10p_1_a_tree_of_five_games_counts_shares_and_scores() {
        let g = |id, tail: &[&str], r| {
            let mut moves = SCAN.to_vec();
            moves.extend_from_slice(tail);
            own(id, &moves, r)
        };
        let games = vec![
            g(1, &["b1c3", "d5a5"], GameResult::BlackWins),
            g(2, &["b1c3", "d5a5"], GameResult::WhiteWins),
            g(3, &["b1c3", "d5d6"], GameResult::Draw),
            g(4, &["g1f3", "g8f6"], GameResult::BlackWins),
            g(5, &["g1f3", "g8f6"], GameResult::BlackWins),
        ];
        let tree = build(&games, "Scandinavian Defense", Color::Black);
        assert_eq!(tree.games.len(), 5);
        assert_eq!((tree.wins, tree.draws, tree.losses), (3, 1, 1));
        let e4 = &tree.children[0];
        assert_eq!(
            (e4.san.as_str(), e4.games.len(), e4.mover),
            ("e4", 5, Color::White)
        );
        assert_eq!(e4.children.len(), 1);
        let d5 = &e4.children[0];
        assert_eq!(
            (d5.san.as_str(), d5.games.len(), d5.mover),
            ("d5", 5, Color::Black)
        );
        let exd5 = &d5.children[0];
        let qxd5 = &exd5.children[0];
        // after 1.e4 d5 2.exd5 Qxd5 his opponents chose Nc3 three times and Nf3 twice
        let next: Vec<(&str, usize)> = qxd5
            .children
            .iter()
            .map(|n| (n.san.as_str(), n.games.len()))
            .collect();
        assert_eq!(next, vec![("Nc3", 3), ("Nf3", 2)]);
        let nc3 = &qxd5.children[0];
        assert_eq!((nc3.wins, nc3.draws, nc3.losses), (1, 1, 1));
        assert_eq!(nc3.score(), Some(0.5));
        // his own move after Nc3: Qa5 in two games, Qd6 in one
        let mine: Vec<(&str, usize)> = nc3
            .children
            .iter()
            .map(|n| (n.san.as_str(), n.games.len()))
            .collect();
        assert_eq!(mine, vec![("Qa5", 2), ("Qd6", 1)]);
        assert_eq!(qxd5.children[1].score(), Some(1.0));
    }

    #[test]
    fn s10p_1_a_node_with_one_game_ends_its_branch_and_the_cap_is_twenty_plies() {
        let long: Vec<&str> = [
            "e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5", "d2d4", "c7c6", "g1f3", "c8g4", "f1c4",
            "e7e6", "h2h3", "g4h5", "c1d2", "g8f6", "d1e2", "b8d7", "e1c1", "f8e7", "g2g4", "h5g6",
        ]
        .to_vec();
        let games = vec![
            own(1, &long, GameResult::WhiteWins),
            own(2, &long[..12], GameResult::WhiteWins),
        ];
        let tree = build(&games, "Scandinavian Defense", Color::Black);
        let depth = |nodes: &[Node]| {
            let mut d = 0;
            let mut level = nodes;
            while let Some(n) = level.first() {
                d += 1;
                level = &n.children;
            }
            d
        };
        // game 2 ends after 12 plies, so game 1 alone goes on from there: its 13th move has one
        // game, stays as a leaf, and nothing below it is kept
        assert_eq!(depth(&tree.children), 13);
        let solo = vec![own(1, &long, GameResult::WhiteWins)];
        let one = build(&solo, "Scandinavian Defense", Color::Black);
        assert_eq!(depth(&one.children), 1, "a single game is one node");
        // two identical long games: the cap
        let two = vec![
            own(1, &long, GameResult::WhiteWins),
            own(2, &long, GameResult::WhiteWins),
        ];
        let capped = build(&two, "Scandinavian Defense", Color::Black);
        assert_eq!(depth(&capped.children), MAX_PLIES);
    }

    #[test]
    fn s10p_2_a_transposition_stays_two_branches() {
        // 1.d4 d5 2.c4 e6 and 1.c4 e6 2.d4 d5 reach one position; the tree keeps both
        let a = ["d2d4", "d7d5", "c2c4", "e7e6"];
        let b = ["c2c4", "e7e6", "d2d4", "d7d5"];
        let games = vec![
            game(1, &a, Color::Black, GameResult::Draw, Origin::Own),
            game(2, &a, Color::Black, GameResult::Draw, Origin::Own),
            game(3, &b, Color::Black, GameResult::Draw, Origin::Own),
            game(4, &b, Color::Black, GameResult::Draw, Origin::Own),
        ];
        let fam = openings::game_family(&games[0].1).expect("a family");
        assert_eq!(Some(&fam), openings::game_family(&games[2].1).as_ref());
        let tree = build(&games, &fam, Color::Black);
        let firsts: Vec<&str> = tree.children.iter().map(|n| n.san.as_str()).collect();
        assert_eq!(firsts, vec!["c4", "d4"]);
        assert_eq!(tree.children[0].games.len(), 2);
        assert_eq!(tree.children[1].games.len(), 2);
    }

    #[test]
    fn s10p_3_study_engine_and_other_colour_games_never_enter() {
        let games = vec![
            own(1, &SCAN, GameResult::Draw),
            game(2, &SCAN, Color::Black, GameResult::Draw, Origin::Study),
            game(3, &SCAN, Color::Black, GameResult::Draw, Origin::Engine),
            game(4, &SCAN, Color::White, GameResult::Draw, Origin::Own),
        ];
        let tree = build(&games, "Scandinavian Defense", Color::Black);
        assert_eq!(tree.games, vec![GameId(1)]);
        assert!(!belongs(&games[1].1, "Scandinavian Defense", Color::Black));
        assert!(!belongs(&games[2].1, "Scandinavian Defense", Color::Black));
        assert!(!belongs(&games[3].1, "Scandinavian Defense", Color::Black));
        let none = build(&games, "Sicilian Defense", Color::Black);
        assert!(none.games.is_empty() && none.children.is_empty());
    }

    #[test]
    fn s10p_1_the_book_mark_is_on_moves_the_book_knows() {
        let games = vec![
            own(
                1,
                &["e2e4", "d7d5", "e4d5", "d8d5", "a2a3"],
                GameResult::Draw,
            ),
            own(
                2,
                &["e2e4", "d7d5", "e4d5", "d8d5", "a2a3"],
                GameResult::Draw,
            ),
        ];
        let tree = build(&games, "Scandinavian Defense", Color::Black);
        let nodes = walk(&tree);
        let book: Vec<(&str, bool)> = nodes.iter().map(|n| (n.san.as_str(), n.book)).collect();
        assert_eq!(
            book,
            vec![
                ("e4", true),
                ("d5", true),
                ("exd5", false),
                ("Qxd5", true),
                ("a3", false)
            ]
        );
    }

    /// Mutant (Batch 6 checkpoint): no finished game is no score, not a division by zero.
    #[test]
    fn s10p_mut_a_node_without_a_finished_game_has_no_score() {
        let node = Node {
            uci: "e2e4".into(),
            san: "e4".into(),
            ply: 0,
            mover: Color::White,
            games: vec![GameId(1)],
            wins: 0,
            draws: 0,
            losses: 0,
            fen_after: Fen(START_FEN.into()),
            book: true,
            children: Vec::new(),
        };
        assert_eq!(node.score(), None);
        assert_eq!(
            Node {
                wins: 1,
                ..node.clone()
            }
            .score(),
            Some(1.0)
        );
        assert_eq!(
            Node {
                draws: 1,
                losses: 1,
                ..node
            }
            .score(),
            Some(0.25)
        );
    }
}
