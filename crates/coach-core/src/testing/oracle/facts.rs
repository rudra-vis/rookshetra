//! Step 10an: move facts checked apart from `movefacts.rs`. "Hung a piece" and "ignored a
//! threat" are looked at again on the second board with the recursive exchange search
//! (`exchange.rs`), and "only move" against plain Stockfish asked directly. Nothing here calls
//! `material`, `control` or `explain`; the facts themselves come from the app.

use super::board::Board;
use super::engine_checks::ScoreCase;
use super::exchange::{cheapest_first, of_capture};
use super::lichess::{Analysed, app_grades};
use super::report::Check;
use crate::levels::SplitMix64;
use crate::model::{Fen, GameResult, SourceName, StoredGame, TimeControl, UserId};
use crate::movefacts::{MistakeReason, MoveFacts, facts_graded};
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Position, Square};
use std::collections::HashSet;

/// How many only-move positions are put to plain Stockfish.
pub const ONLY_MOVE_SAMPLE: usize = 200;
/// The seed that picks them.
pub const ONLY_MOVE_SEED: u64 = 0x10A2;
/// The depth and lines plain Stockfish is asked for (a game review's).
pub const ONLY_MOVE_DEPTH: u8 = 16;
pub const ONLY_MOVE_LINES: u8 = 2;
/// The gap, in points of win chance, that makes a move the only good one.
const GAP: f64 = 20.0;

fn value(role: u8) -> i32 {
    match role {
        b'p' => 1,
        b'n' | b'b' => 3,
        b'r' => 5,
        b'q' => 9,
        _ => 0,
    }
}

/// The app's facts of a corpus game.
pub fn app_facts(analysed: &Analysed) -> Vec<MoveFacts> {
    let game = StoredGame {
        user: UserId("oracle".to_owned()),
        source: SourceName::Lichess,
        source_id: "corpus".to_owned(),
        pgn: String::new(),
        played_at: time::OffsetDateTime::UNIX_EPOCH,
        white: "White".to_owned(),
        black: "Black".to_owned(),
        my_color: None,
        result: GameResult::Unfinished,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: crate::details::GameDetails::default(),
        plies: analysed.plies.clone(),
    };
    facts_graded(&analysed.rows, &game, &app_grades(analysed)).unwrap_or_default()
}

fn chess(fen: &Fen) -> Option<Chess> {
    fen.0
        .parse::<shakmaty::fen::Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

fn board_of(pos: &Chess) -> Option<Board> {
    Board::from_fen(&shakmaty::fen::Fen::from_position(pos, EnPassantMode::Legal).to_string())
}

fn legal(pos: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<shakmaty::uci::UciMove>()
        .ok()?
        .to_move(pos)
        .ok()
}

/// The square the taken piece stands on.
fn taken_square(mv: &Move) -> Square {
    match (mv.is_en_passant(), mv.from()) {
        (true, Some(from)) => Square::from_coords(mv.to().file(), from.rank()),
        _ => mv.to(),
    }
}

/// What a legal capture nets, by the recursive search.
fn nets(board: &Board, mv: &Move) -> Option<i32> {
    mv.capture()?;
    let passing = mv.is_en_passant().then(|| usize::from(taken_square(mv)));
    of_capture(
        board,
        usize::from(mv.from()?),
        usize::from(mv.to()),
        mv.promotion().map(|r| r.char() as u8),
        passing,
        cheapest_first,
    )
}

/// The captures of the side to move that win 2 or more on `square` (in check, only of a checking
/// piece).
fn winning_on(pos: &Chess, square: Square) -> bool {
    let Some(board) = board_of(pos) else {
        return false;
    };
    let checkers = pos.checkers();
    pos.legal_moves().iter().any(|mv| {
        mv.is_capture()
            && taken_square(mv) == square
            && (checkers.is_empty() || checkers.contains(square))
            && nets(&board, mv).is_some_and(|n| n >= 2)
    })
}

/// The position with the same board and the other side to move; `None` when that is illegal.
fn passed(pos: &Chess) -> Option<Chess> {
    let text = shakmaty::fen::Fen::from_position(pos, EnPassantMode::Legal).to_string();
    let mut fields: Vec<&str> = text.split(' ').collect();
    let side = fields.get_mut(1)?;
    *side = if *side == "w" { "b" } else { "w" };
    *fields.get_mut(3)? = "-";
    chess(&Fen(fields.join(" ")))
}

/// Squares of `white`'s pieces (not the king) the other side wins something on.
fn takeable(board: &Board, white: bool) -> bool {
    (0..64).any(|s| {
        board
            .at(s)
            .is_some_and(|m| m.white == white && m.role != b'k')
            && cheapest_first(board, s, !white) > 0
    })
}

/// "Hung a piece": after the move the other side can win (2 or more) a piece of the mover's
/// worth 3 or more, which either moved there without taking anything or could not be won there
/// before the move.
pub fn verify_hung(fen: &Fen, played: &str) -> Result<(), String> {
    let before = chess(fen).ok_or("not a legal position")?;
    let mv = legal(&before, played).ok_or("the move is not legal")?;
    let after = before
        .clone()
        .play(mv)
        .map_err(|_| "cannot play the move")?;
    let board = board_of(&after).ok_or("no board")?;
    let white = before.turn() == Color::White;
    let found = Square::ALL.into_iter().any(|square| {
        let big = board
            .at(usize::from(square))
            .filter(|m| m.white == white)
            .is_some_and(|m| value(m.role) >= 3);
        // a capturing piece taken back is the trade, not a piece left behind
        let trade = mv.capture().is_some() && square == mv.to();
        // before the move, with the other side to move; in check that position is illegal, and
        // the trade is counted on the board
        let already = square != mv.to()
            && match passed(&before) {
                Some(p) => winning_on(&p, square),
                None => board_of(&before)
                    .is_some_and(|b| cheapest_first(&b, usize::from(square), !white) >= 2),
            };
        big && !trade && !already && winning_on(&after, square)
    });
    if found {
        Ok(())
    } else {
        Err("no piece worth 3 or more is newly left to be won".to_owned())
    }
}

/// "Ignored a threat": a piece of the mover's could be won before the move and one still can
/// after it, and the reply the engine gave wins 2 or more.
pub fn verify_ignored(fen: &Fen, played: &str, reply: Option<&str>) -> Result<(), String> {
    let before = chess(fen).ok_or("not a legal position")?;
    let white = before.turn() == Color::White;
    let mv = legal(&before, played).ok_or("the move is not legal")?;
    let after = before
        .clone()
        .play(mv)
        .map_err(|_| "cannot play the move")?;
    let now = board_of(&before).ok_or("no board")?;
    let then = board_of(&after).ok_or("no board")?;
    if !takeable(&now, white) {
        return Err("nothing could be taken before the move".to_owned());
    }
    if !takeable(&then, white) {
        return Err("the move stopped every threat".to_owned());
    }
    let reply = reply
        .and_then(|u| legal(&after, u))
        .ok_or("no stored reply")?;
    match nets(&then, &reply) {
        Some(n) if n >= 2 => Ok(()),
        other => Err(format!("the stored reply wins {other:?}, not 2 or more")),
    }
}

/// "Greedy capture": the move takes something, and with both sides taking back on that square it
/// ends with less material than it began.
pub fn verify_greedy(fen: &Fen, played: &str) -> Result<(), String> {
    let before = chess(fen).ok_or("not a legal position")?;
    let mv = legal(&before, played).ok_or("the move is not legal")?;
    let board = board_of(&before).ok_or("no board")?;
    match nets(&board, &mv) {
        Some(n) if n < 0 => Ok(()),
        Some(n) => Err(format!("the capture nets {n}, which loses nothing")),
        None => Err("the move takes nothing".to_owned()),
    }
}

/// Every "greedy capture", "hung a piece" and "ignored a threat" of the corpus games, checked
/// again.
pub fn facts_check(games: &[Analysed]) -> Check {
    let mut check = Check::new(
        "move-facts",
        "Move facts: every \"greedy capture\", \"hung a piece\" and \"ignored a threat\", checked again with a second board and the separate trade search",
        "100%",
        Some(1.0),
    );
    let (mut greedy, mut hung, mut ignored) = (0, 0, 0);
    for (g, analysed) in games.iter().enumerate() {
        for f in app_facts(analysed) {
            let i = f.ply as usize;
            let Some(ply) = analysed.plies.get(i) else {
                continue;
            };
            let reply = analysed.rows.get(i + 1).and_then(|r| r.best_uci.as_deref());
            let found = match f.reason {
                Some(MistakeReason::GreedyCapture) => {
                    greedy += 1;
                    verify_greedy(&ply.fen_before, &ply.uci)
                }
                Some(MistakeReason::HungPiece) => {
                    hung += 1;
                    verify_hung(&ply.fen_before, &ply.uci)
                }
                Some(MistakeReason::IgnoredThreat) => {
                    ignored += 1;
                    verify_ignored(&ply.fen_before, &ply.uci, reply)
                }
                _ => continue,
            };
            check.count(found.is_ok(), || {
                format!(
                    "game {} of the corpus, ply {i}, {} in {}: {}",
                    g + 1,
                    ply.uci,
                    ply.fen_before.0,
                    found.err().unwrap_or_default()
                )
            });
        }
    }
    check.notes.push(format!(
        "greedy capture: {greedy}; hung a piece: {hung}; ignored a threat: {ignored}"
    ));
    check
}

/// `ONLY_MOVE_SAMPLE` of the positions the app calls "only move" in these games, picked by seed,
/// each position once.
pub fn only_move_positions(games: &[Analysed]) -> Vec<Fen> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for analysed in games {
        for f in app_facts(analysed).into_iter().filter(|f| f.only_move) {
            if let Some(ply) = analysed.plies.get(f.ply as usize)
                && seen.insert(ply.fen_before.position_key())
            {
                all.push(ply.fen_before.clone());
            }
        }
    }
    let mut random = SplitMix64::new(ONLY_MOVE_SEED);
    let mut picked = Vec::new();
    while picked.len() < ONLY_MOVE_SAMPLE && !all.is_empty() {
        picked.push(all.swap_remove(random.below(all.len())));
    }
    picked
}

/// Lichess's published win-chance curve, written out again; a mate for the side to move is 100,
/// one against it 0.
fn chance(kind: &str, value: f64) -> Option<f64> {
    match kind {
        "cp" => Some(100.0 / (1.0 + (-0.003_682_08 * value).exp())),
        "mate" if value > 0.0 => Some(100.0),
        "mate" => Some(0.0),
        _ => None,
    }
}

/// The side to move's chance on line `slot` of plain Stockfish's output: its last exact score.
fn plain_chance(case: &ScoreCase, slot: u8) -> Option<f64> {
    case.output.iter().rev().find_map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        let after = |key: &str, skip: usize| {
            words
                .iter()
                .position(|w| *w == key)
                .and_then(|i| words.get(i + skip))
                .copied()
        };
        let exact = !words.contains(&"lowerbound") && !words.contains(&"upperbound");
        let number = after("multipv", 1)?.parse::<u8>().ok()?;
        if number != slot || !exact || words.first() != Some(&"info") {
            return None;
        }
        chance(after("score", 1)?, after("score", 2)?.parse().ok()?)
    })
}

/// How far plain Stockfish's second line is behind its first.
pub fn plain_gap(case: &ScoreCase) -> Option<f64> {
    Some(plain_chance(case, 1)? - plain_chance(case, 2)?)
}

/// Where the app says "only move", plain Stockfish also finds the second line 20 or more behind.
pub fn only_move_check(games: &[Analysed], cases: &[ScoreCase]) -> Check {
    let mut check = Check::new(
        "only-move",
        "Only move: where the app says there was one good move, plain Stockfish (two lines, depth 16) also puts the second 20 or more points of win chance behind",
        "95% of the positions",
        Some(0.95),
    );
    let mut ours: HashSet<String> = HashSet::new();
    for analysed in games {
        for f in app_facts(analysed).into_iter().filter(|f| f.only_move) {
            if let Some(ply) = analysed.plies.get(f.ply as usize) {
                ours.insert(ply.fen_before.0.clone());
            }
        }
    }
    for case in cases {
        if !ours.contains(&case.fen.0) {
            check.skip("the app does not call it an only move in this run");
            continue;
        }
        let gap = plain_gap(case);
        check.count(gap.is_some_and(|g| g >= GAP), || {
            format!(
                "{}: plain Stockfish's gap is {}",
                case.fen.0,
                gap.map_or_else(|| "unknown".to_owned(), |g| format!("{g:.1}"))
            )
        });
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fen(text: &str) -> Fen {
        Fen(text.to_owned())
    }

    #[test]
    fn s10an_29_a_claim_the_board_denies_is_refused() {
        // the knight walks into the e6 pawn: hung
        let p = fen("4k3/8/4p3/8/8/2N5/8/4K3 w - - 0 1");
        assert_eq!(verify_hung(&p, "c3d5"), Ok(()));
        assert!(verify_hung(&p, "c3e4").is_err(), "a safe square");
        // already hanging before the move: not newly left
        let p = fen("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1");
        assert!(verify_hung(&p, "e1e2").is_err());
        assert_eq!(verify_ignored(&p, "e1e2", Some("g7d4")), Ok(()));
        assert!(verify_ignored(&p, "e1e2", Some("e8e7")).is_err(), "no win");
        assert!(verify_ignored(&p, "e1e2", None).is_err());
        assert!(
            verify_ignored(&p, "d4f3", Some("g7b2")).is_err(),
            "the threat is stopped"
        );
        // B-154: in check, a piece that could already be won is not newly left
        let checked = fen("4k3/6b1/8/8/3N4/8/8/r3K3 w - - 0 1");
        assert!(verify_hung(&checked, "e1e2").is_err());
        assert_eq!(verify_ignored(&checked, "e1e2", Some("g7d4")), Ok(()));
        let quiet = fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
        assert!(verify_ignored(&quiet, "e2e4", Some("e8e7")).is_err());
    }

    #[test]
    fn s10an_30_plain_gaps_come_from_the_last_exact_score_of_each_line() {
        let case = |lines: &[&str]| ScoreCase {
            fen: fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"),
            multipv: 2,
            output: lines.iter().map(|l| (*l).to_owned()).collect(),
        };
        let level = plain_gap(&case(&[
            "info depth 15 multipv 1 score cp 900 pv e2e4",
            "info depth 16 multipv 1 score cp 0 pv e2e4",
            "info depth 16 multipv 2 score cp 0 pv e2e3",
            "info depth 16 multipv 1 score cp 500 lowerbound pv e2e4",
            "bestmove e2e4",
        ]))
        .expect("a gap");
        assert!(level.abs() < 1e-9, "{level}");
        let mate = case(&[
            "info depth 16 multipv 1 score cp 0 pv e2e4",
            "info depth 16 multipv 2 score mate -3 pv e2e3",
        ]);
        assert_eq!(plain_gap(&mate), Some(50.0));
        assert_eq!(
            plain_gap(&case(&["info depth 16 multipv 1 score cp 0 pv e2e4"])),
            None
        );
    }
    fn board(text: &str) -> Board {
        Board::from_fen(text).expect("a board")
    }

    fn position(text: &str) -> Chess {
        chess(&fen(text)).expect("a legal position")
    }

    #[test]
    fn s10an_mutants_pieces_are_worth_a_pawn_a_minor_five_or_nine() {
        let worth = [b'p', b'n', b'b', b'r', b'q', b'k'].map(value);
        assert_eq!(worth, [1, 3, 3, 5, 9, 0]);
    }

    #[test]
    fn s10an_mutants_an_en_passant_capture_takes_the_pawn_beside_not_the_square_behind() {
        let p = position("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
        let ep = legal(&p, "e5d6").expect("legal");
        assert!(ep.is_en_passant());
        assert_eq!(taken_square(&ep), Square::D5);
        let p = position("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1");
        assert_eq!(taken_square(&legal(&p, "e4d5").expect("legal")), Square::D5);
    }

    #[test]
    fn s10an_mutants_passing_the_move_gives_the_same_board_to_the_other_side() {
        let p = position("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
        let flipped = passed(&p).expect("legal when passed");
        assert_eq!(flipped.turn(), Color::Black);
        assert_eq!(flipped.board(), p.board());
        // in check, the side that would be passed to could take the king: not a position
        let checked = position("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1");
        assert_eq!(passed(&checked), None);
    }

    #[test]
    fn s10an_mutants_a_piece_is_takeable_only_when_the_other_side_wins_something_on_it() {
        // nothing of White's is attacked
        let quiet = board("4k3/8/8/8/8/8/8/R3K3 w - - 0 1");
        assert!(!takeable(&quiet, true));
        // the king alone is never counted
        assert!(!takeable(&board("4k3/8/8/8/8/8/8/4K3 w - - 0 1"), true));
        // Black's queen can be won by the rook
        let loose = board("4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1");
        assert!(takeable(&loose, false));
        // White's rook is covered by the king, and Black's pieces do not count for White
        assert!(!takeable(&loose, true));
        // a black rook that its own king covers, and nothing of White's is attacked
        let covered = board("3rk3/8/8/8/8/8/8/4K2R w - - 0 1");
        assert!(!takeable(&covered, true));
    }

    #[test]
    fn s10an_mutants_a_piece_that_was_not_the_one_moved_is_hung_when_the_move_uncovers_it() {
        // the knight d4 steps off the d-file: the rook d8 now takes the queen d1
        let p = fen("3rk3/8/8/8/3N4/8/8/3QK3 w - - 0 1");
        assert_eq!(verify_hung(&p, "d4b5"), Ok(()));
    }

    #[test]
    fn s10an_mutants_a_reply_must_win_two_or_more_to_make_a_threat_ignored() {
        // the knight d4 hangs to the bishop g7; the king step ignores it. The stored reply takes
        // the h2 pawn with the rook instead, which wins only 1
        let p = fen("4k2r/6b1/8/8/3N4/8/2P2P1P/4K3 w - - 0 1");
        assert!(verify_ignored(&p, "e1e2", Some("h8h2")).is_err());
        assert_eq!(verify_ignored(&p, "e1e2", Some("g7d4")), Ok(()));
    }

    #[test]
    fn s10an_mutants_a_capture_that_nets_nothing_is_not_greedy() {
        // Nxd5 exd5: a knight for a knight
        let even = fen("4k3/8/4p3/3n4/8/2N5/8/4K3 w - - 0 1");
        assert!(verify_greedy(&even, "c3d5").is_err());
        // the rook takes a covered pawn and is lost for it
        let greedy = fen("4k3/8/2p5/3p4/8/8/3R4/4K3 w - - 0 1");
        assert_eq!(verify_greedy(&greedy, "d2d5"), Ok(()));
    }

    #[test]
    fn s10an_mutants_a_mate_score_is_100_for_the_side_that_mates_and_0_against_it() {
        assert_eq!(chance("mate", 3.0), Some(100.0));
        assert_eq!(chance("mate", 1.0), Some(100.0));
        assert_eq!(chance("mate", -3.0), Some(0.0));
        assert_eq!(chance("mate", 0.0), Some(0.0));
        assert!((chance("cp", 0.0).unwrap() - 50.0).abs() < 1e-9);
        assert_eq!(chance("lowerbound", 0.0), None);
    }
}
