//! Human play v2 (Step 10as): Easy, Mid and Best play like the opponents in a player's last 100
//! analysed games, with each mistake's chance counted only over the turns it was possible, and a
//! game that carries its own tendency for each piece, a feel for danger and a memory of its own
//! mistakes. The rules are in `docs/levels.md`; Step 10aj (`human`) stays beside it.
//!
//! The tables are plain counts. Five numbers per level (steadiness, the depth and step of the
//! reversed PRNG, the four danger factors and a scale) come from replaying the level's own
//! positions with fixed seeds. A profile holds counts and shares only.

use crate::grades::Grade;
use crate::human::{self, Kind};
use crate::material::{find_move, position};
use crate::model::{Eval, Fen, MapLine};
use shakmaty::{Position, Role, Square};

pub mod check;
pub mod habits;
pub mod matches;
pub mod pick1;
mod profile;
mod replay;
mod roll;
pub mod selfplay;
pub mod sets;
pub mod speeds;
mod table;
mod text;
pub mod twin;

pub use profile::{
    Faced, Level, Profile2, build, count_games, count_speeds, default_profile, faced, made,
    made_of, one_level, remake, tiers_of,
};
pub use replay::{LONG_GAME, Metrics, Share, Step, calibrate, measure, played_steps, replay, step};
pub use roll::{
    Chance, Mark, Memory, Pick, Player, Rolled, Why, before_of, pick, pick_drawn, play, prng,
    steadiness,
};
pub use table::{AllGames, Calib, Tally, Weight, shrunk};

/// The levels come from this many of the newest analysed games.
pub const LAST_GAMES: usize = 100;
/// Each level's games: ranks 1 to 60, 21 to 80 and 41 to 100 by the opponent's accuracy.
pub const LEVEL_GAMES: usize = 60;
const LEVEL_STEP: usize = 20;
/// A chance leans on its parent as if the parent had been seen on this many more turns.
pub const SHRINK: f64 = 20.0;
/// All mistake options of a turn together are rolled at most this often.
pub const CAP: f64 = 0.95;
/// After every move of the bot each piece's tendency is kept by this much ...
pub const TENDENCY_KEEP: f64 = 0.6;
/// ... and the piece just moved gains this.
pub const TENDENCY_BOOST: f64 = 0.3;
/// Steadiness does not look at the last this many moves.
pub const STEADY_LAG: usize = 4;
/// The game's run of mistakes starts as if it had this many moves at the level's share.
pub const STEADY_PRIOR: f64 = 6.0;
/// The reversed PRNG never takes the mistake chance below this part of itself.
pub const PRNG_FLOOR: f64 = 0.05;
/// A move gives a piece away when it loses this many centipawns or more and the reply takes it.
pub const GIVEN_CP: i32 = 300;
/// No loss counts as more than this.
const LOSS_CAP: i32 = 1_500;
/// A mate score in centipawns: this less 100 for every move to the mate.
const MATE_CP: i32 = 100_000;
/// The steadiness values a level picks from.
pub const KAPPAS: [u32; 6] = [0, 1, 2, 3, 4, 6];
/// The depths of the reversed PRNG a level picks from.
pub const DEPTHS: [u32; 3] = [2, 3, 4];
/// Its steps, in hundredths; 0 is no PRNG.
pub const STEPS: [u32; 4] = [6, 12, 18, 24];

/// A chess piece, or nothing: the reply of a mistake may take no piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Piece {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    Nothing,
}

impl Piece {
    /// The pieces that can be moved.
    pub const MOVERS: [Piece; 6] = [
        Piece::Pawn,
        Piece::Knight,
        Piece::Bishop,
        Piece::Rook,
        Piece::Queen,
        Piece::King,
    ];
    pub const ALL: [Piece; 7] = [
        Piece::Pawn,
        Piece::Knight,
        Piece::Bishop,
        Piece::Rook,
        Piece::Queen,
        Piece::King,
        Piece::Nothing,
    ];

    pub fn index(self) -> usize {
        match self {
            Piece::Pawn => 0,
            Piece::Knight => 1,
            Piece::Bishop => 2,
            Piece::Rook => 3,
            Piece::Queen => 4,
            Piece::King => 5,
            Piece::Nothing => 6,
        }
    }

    /// The word in the profile file.
    pub fn name(self) -> &'static str {
        match self {
            Piece::Pawn => "pawn",
            Piece::Knight => "knight",
            Piece::Bishop => "bishop",
            Piece::Rook => "rook",
            Piece::Queen => "queen",
            Piece::King => "king",
            Piece::Nothing => "nothing",
        }
    }

    pub fn from_name(name: &str) -> Option<Piece> {
        Piece::ALL.into_iter().find(|p| p.name() == name)
    }

    fn of(role: Role) -> Piece {
        match role {
            Role::Pawn => Piece::Pawn,
            Role::Knight => Piece::Knight,
            Role::Bishop => Piece::Bishop,
            Role::Rook => Piece::Rook,
            Role::Queen => Piece::Queen,
            Role::King => Piece::King,
        }
    }
}

/// A kind of mistake: the seven of Step 10aj, with Slip split by where it ranks, and the two of a
/// piece put where a pawn takes it, which take the place of the 10aj kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OptKind {
    MissedMate,
    HungPiece,
    IgnoredThreat,
    MissedOnlyMove,
    MissedWin,
    GreedyCapture,
    /// A knight, bishop, rook or queen takes something and lands where a pawn takes it.
    PawnTakesCapture,
    /// The same with a quiet move.
    PawnTakesQuiet,
    /// A slip from the better half of all moves.
    SlipBetter,
    /// A slip from the worse half.
    SlipWorse,
}

impl OptKind {
    pub const ALL: [OptKind; 10] = [
        OptKind::MissedMate,
        OptKind::HungPiece,
        OptKind::IgnoredThreat,
        OptKind::MissedOnlyMove,
        OptKind::MissedWin,
        OptKind::GreedyCapture,
        OptKind::PawnTakesCapture,
        OptKind::PawnTakesQuiet,
        OptKind::SlipBetter,
        OptKind::SlipWorse,
    ];

    fn from_kind(kind: Kind, better_half: bool) -> OptKind {
        match kind {
            Kind::MissedMate => OptKind::MissedMate,
            Kind::HungPiece => OptKind::HungPiece,
            Kind::IgnoredThreat => OptKind::IgnoredThreat,
            Kind::MissedOnlyMove => OptKind::MissedOnlyMove,
            Kind::MissedWin => OptKind::MissedWin,
            Kind::GreedyCapture => OptKind::GreedyCapture,
            Kind::Slip if better_half => OptKind::SlipBetter,
            Kind::Slip => OptKind::SlipWorse,
        }
    }

    /// The kinds whose piece is the one the reply takes; every other kind's is the one moved.
    pub fn names_the_piece_taken(self) -> bool {
        matches!(
            self,
            OptKind::HungPiece | OptKind::GreedyCapture | OptKind::IgnoredThreat
        )
    }

    /// The kinds that put a piece at risk, which the feel for danger counts.
    pub fn at_risk(self) -> bool {
        self.names_the_piece_taken() || self.pawn_take().is_some()
    }

    /// Which way a pawn-takes-it kind put the piece there; `None` for the other kinds.
    pub fn pawn_take(self) -> Option<PawnTake> {
        match self {
            OptKind::PawnTakesCapture => Some(PawnTake::Capture),
            OptKind::PawnTakesQuiet => Some(PawnTake::Quiet),
            _ => None,
        }
    }

    pub fn slip(self) -> bool {
        matches!(self, OptKind::SlipBetter | OptKind::SlipWorse)
    }

    /// The word in the profile file.
    pub fn name(self) -> &'static str {
        match self {
            OptKind::MissedMate => Kind::MissedMate.name(),
            OptKind::HungPiece => Kind::HungPiece.name(),
            OptKind::IgnoredThreat => Kind::IgnoredThreat.name(),
            OptKind::MissedOnlyMove => Kind::MissedOnlyMove.name(),
            OptKind::MissedWin => Kind::MissedWin.name(),
            OptKind::GreedyCapture => Kind::GreedyCapture.name(),
            OptKind::PawnTakesCapture => "pawn_takes_capture",
            OptKind::PawnTakesQuiet => "pawn_takes_quiet",
            OptKind::SlipBetter => "slip_better",
            OptKind::SlipWorse => "slip_worse",
        }
    }

    pub fn from_name(name: &str) -> Option<OptKind> {
        OptKind::ALL.into_iter().find(|k| k.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            OptKind::MissedMate => Kind::MissedMate.label(),
            OptKind::HungPiece => Kind::HungPiece.label(),
            OptKind::IgnoredThreat => Kind::IgnoredThreat.label(),
            OptKind::MissedOnlyMove => Kind::MissedOnlyMove.label(),
            OptKind::MissedWin => Kind::MissedWin.label(),
            OptKind::GreedyCapture => Kind::GreedyCapture.label(),
            OptKind::PawnTakesCapture => "Pawn takes it, after a capture",
            OptKind::PawnTakesQuiet => "Pawn takes it, quiet move",
            OptKind::SlipBetter => "Slip, better half",
            OptKind::SlipWorse => "Slip, worse half",
        }
    }
}

/// The stage of a move number: moves 1 to 10, 11 to 20, 21 and later.
pub fn stage_of(number: u32) -> u8 {
    match number {
        0..=10 => 0,
        11..=20 => 1,
        _ => 2,
    }
}

pub fn stage_name(stage: u8) -> &'static str {
    match stage {
        0 => "moves 1-10",
        1 => "moves 11-20",
        _ => "moves 21+",
    }
}

/// A mistake that can be made on a turn: a kind, a piece and the stage of the game. The piece is
/// the one put at risk for Hung a piece, Greedy capture and Ignored a threat, else the one moved
/// (for the two pawn-takes-it kinds too).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Opt {
    pub kind: OptKind,
    pub piece: Piece,
    pub stage: u8,
}

impl Opt {
    /// "Hung a piece, knight, moves 11-20".
    pub fn label(self) -> String {
        format!(
            "{}, {}, {}",
            self.kind.label(),
            self.piece.name(),
            stage_name(self.stage)
        )
    }
}

/// A knight, bishop, rook or queen put on a square an enemy pawn attacks: after a capture, or with
/// a quiet move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PawnTake {
    Capture,
    Quiet,
}

/// One legal move of a turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub uci: String,
    /// The piece moved.
    pub piece: Piece,
    pub grade: Grade,
    /// The mistake it is; `None` for a good-or-better move.
    pub option: Option<Opt>,
    /// The piece it gives away: 300 centipawns or more lost, and the reply takes it.
    pub given: Option<Piece>,
    /// Step 10aj calls it Hung a piece, whatever its option here.
    pub hung: bool,
    /// Its engine line leaves it 3 points of material or more down after two halfmoves and after
    /// four (`habits::drops`); the same for 5 or more.
    pub drops_3: bool,
    pub drops_5: bool,
}

/// A searched position as the engine of this module sees it: every legal move, best first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// The move number, as players count it.
    pub number: u32,
    /// The score of the best move in centipawns for the side to move (a mate near 100,000).
    pub best: i32,
    pub moves: Vec<Move>,
}

impl Turn {
    /// The options possible here, in the order their first move ranks, each with its moves.
    pub fn options(&self) -> Vec<(Opt, Vec<usize>)> {
        let mut found: Vec<(Opt, Vec<usize>)> = Vec::new();
        for (at, m) in self.moves.iter().enumerate() {
            let Some(option) = m.option else { continue };
            match found.iter_mut().find(|(o, _)| *o == option) {
                Some((_, moves)) => moves.push(at),
                None => found.push((option, vec![at])),
            }
        }
        found
    }

    /// The good-or-better moves; every move when there is none.
    pub fn pool(&self) -> Vec<usize> {
        let good: Vec<usize> = (0..self.moves.len())
            .filter(|at| self.moves.get(*at).is_some_and(|m| m.option.is_none()))
            .collect();
        if good.is_empty() {
            (0..self.moves.len()).collect()
        } else {
            good
        }
    }

    /// The group of pieces in danger: how many different pieces could be lost to a mistake this
    /// turn (0 for none or one, then 1 for two, 2 for three, 3 for four or more).
    pub fn danger(&self) -> usize {
        let mut seen = [false; 7];
        for option in self.moves.iter().filter_map(|m| m.option) {
            if option.kind.at_risk()
                && let Some(s) = seen.get_mut(option.piece.index())
            {
                *s = true;
            }
        }
        seen.iter().filter(|s| **s).count().clamp(1, 4) - 1
    }
}

/// The score of `eval` (White's view) in centipawns for the side to move.
fn centipawns(eval: Eval, white: bool) -> i32 {
    let score = match eval {
        Eval::Cp(cp) => cp,
        Eval::Mate(n) => {
            let near = MATE_CP.saturating_sub(i32::from(n).saturating_abs().saturating_mul(100));
            if n > 0 { near } else { -near }
        }
    };
    if white { score } else { score.saturating_neg() }
}

/// What the reply `reply` takes after the move `uci` of `piece`: the piece itself when the reply
/// goes to where it went, else whatever stood on the reply's square before the move.
fn taken(pos: &shakmaty::Chess, uci: &str, piece: Piece, reply: Option<&str>) -> Piece {
    let Some(to) = reply.and_then(|r| r.get(2..4)) else {
        return Piece::Nothing;
    };
    if uci.get(2..4) == Some(to) {
        return piece;
    }
    to.parse::<Square>()
        .ok()
        .and_then(|square| pos.board().role_at(square))
        .map_or(Piece::Nothing, Piece::of)
}

/// Whether `m` puts a knight, bishop, rook or queen on a square an enemy pawn attacks on the board
/// after the move (a pawn the move takes stands on that square, so it never counts).
fn pawn_take(pos: &shakmaty::Chess, m: &shakmaty::Move) -> Option<PawnTake> {
    if !matches!(
        m.role(),
        Role::Knight | Role::Bishop | Role::Rook | Role::Queen
    ) {
        return None;
    }
    let (board, mover) = (pos.board(), pos.turn());
    // the squares a pawn of the mover would attack from there hold the enemy pawns that attack it
    let guards =
        shakmaty::attacks::pawn_attacks(mover, m.to()) & board.pawns() & board.by_color(!mover);
    guards.any().then_some(if m.is_capture() {
        PawnTake::Capture
    } else {
        PawnTake::Quiet
    })
}

/// A position from its search: judged as Step 10aj judges it, with each move's piece, option and
/// what it gives away. `None` when no line is a legal move.
pub fn turn(fen: &Fen, lines: &[MapLine]) -> Option<Turn> {
    let judged = human::judge(fen, lines)?;
    let pos = position(fen)?;
    let white = fen.white_to_move();
    let number = human::move_number(fen);
    let best = lines.iter().map(|l| centipawns(l.eval, white)).max()?;
    let half = judged.moves.len().div_ceil(2);
    let moves = judged
        .moves
        .iter()
        .enumerate()
        .filter_map(|(rank, c)| {
            let line = lines.iter().find(|l| l.uci == c.uci)?;
            let found = find_move(&pos, &c.uci)?;
            let piece = Piece::of(found.role());
            let lost = taken(&pos, &c.uci, piece, line.pv.get(1).map(String::as_str));
            let loss = best
                .saturating_sub(centipawns(line.eval, white))
                .min(LOSS_CAP);
            let (drops_3, drops_5) = habits::drops(&pos, &line.pv);
            let option = c.kind.map(|kind| {
                let kind = match pawn_take(&pos, &found) {
                    Some(PawnTake::Capture) => OptKind::PawnTakesCapture,
                    Some(PawnTake::Quiet) => OptKind::PawnTakesQuiet,
                    None => OptKind::from_kind(kind, rank < half),
                };
                Opt {
                    kind,
                    piece: if kind.names_the_piece_taken() {
                        lost
                    } else {
                        piece
                    },
                    stage: stage_of(number),
                }
            });
            Some(Move {
                uci: c.uci.clone(),
                piece,
                grade: c.grade,
                option,
                given: (loss >= GIVEN_CP && lost != Piece::Nothing).then_some(lost),
                hung: c.kind == Some(Kind::HungPiece),
                drops_3,
                drops_5,
            })
        })
        .collect();
    Some(Turn {
        number,
        best,
        moves,
    })
}
