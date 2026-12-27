//! Endgame drills (Step 10l): the endgames of his own games come back, the spoiled ones first.
//! Pure: where an endgame starts, what the position was worth, how the list is ordered and what an
//! attempt does to its next date. Our own rule, written in `docs/endgames.md`.

use crate::levels::Outcome;
use crate::model::{Color, Eval, Fen, GameId, GameResult, ReviewItem, StoredGame, TbResult};
use crate::review::{QUALITY_FAILED, schedule};
use crate::winchance::grade_chance;
use time::{Date, OffsetDateTime};

/// The endgame starts when knights, bishops, rooks and queens of both sides add up to this or less.
pub const MAX_PIECES: usize = 6;
/// His win chance at the start from which he should have won ...
pub const WIN_AT: f64 = 70.0;
/// ... and up to which the position was lost. Between the two it was level.
pub const LOSE_AT: f64 = 30.0;
/// An attempt is decided by the evaluation after this many half-moves.
pub const ATTEMPT_PLIES: usize = 100;
/// How deep full-strength Stockfish searches in a drill.
pub const DRILL_DEPTH: u8 = 16;
/// The quality a converted drill is scheduled with (a failed one gets `QUALITY_FAILED`).
pub const QUALITY_CONVERTED: u8 = 4;

/// Knights, bishops, rooks and queens of both sides.
pub fn pieces(fen: &Fen) -> usize {
    fen.0
        .split(' ')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| matches!(c.to_ascii_lowercase(), 'n' | 'b' | 'r' | 'q'))
        .count()
}

/// The first position of a game with `MAX_PIECES` or fewer, as (ply, position): the position
/// before ply `ply`. `None` when the game never gets there, or is already over when it does.
pub fn start_of(game: &StoredGame) -> Option<(u32, Fen)> {
    let end = game
        .plies
        .last()
        .and_then(|p| p.fen_before.after_uci(&p.uci));
    let (ply, fen) = game
        .plies
        .iter()
        .map(|p| p.fen_before.clone())
        .chain(end)
        .enumerate()
        .find(|(_, fen)| pieces(fen) <= MAX_PIECES)?;
    if fen.finished().is_some() || fen.legal_ucis().is_empty() {
        return None;
    }
    Some((u32::try_from(ply).ok()?, fen))
}

/// A result seen from `me`; `None` for an unfinished game.
pub fn outcome_for(result: GameResult, me: Color) -> Option<Outcome> {
    Some(match (result, me) {
        (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => {
            Outcome::Win
        }
        (GameResult::WhiteWins, Color::Black) | (GameResult::BlackWins, Color::White) => {
            Outcome::Loss
        }
        (GameResult::Draw, _) => Outcome::Draw,
        (GameResult::Unfinished, _) => return None,
    })
}

/// His win chance, 0 to 100, for an evaluation from White's view.
pub fn my_chance(white: Eval, me: Color) -> f64 {
    let chance = grade_chance(white);
    match me {
        Color::White => chance,
        Color::Black => 100.0 - chance,
    }
}

/// What a position with that win chance should end in.
pub fn verdict(chance: f64) -> Outcome {
    if chance >= WIN_AT {
        Outcome::Win
    } else if chance <= LOSE_AT {
        Outcome::Loss
    } else {
        Outcome::Draw
    }
}

fn rank(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Loss => 0,
        Outcome::Draw => 1,
        Outcome::Win => 2,
    }
}

/// A result at least as good as the verdict.
pub fn succeeds(verdict: Outcome, result: Outcome) -> bool {
    rank(result) >= rank(verdict)
}

/// Where a verdict comes from (Step 10al).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum VerdictSource {
    /// The engine's score and the 70 / 30 bands: it can call a drawn endgame won.
    #[default]
    Estimate,
    /// The exact result from the endgame tables.
    Tablebase,
}

impl VerdictSource {
    /// The words shown beside a verdict.
    pub fn words(self) -> &'static str {
        match self {
            VerdictSource::Estimate => "engine estimate",
            VerdictSource::Tablebase => "tablebase",
        }
    }
}

/// What a tablebase result settles for `me` in this position. The tables count the 50-move rule
/// from zero, so once moves are on that count only a draw is certain: `None` for a win or a loss.
pub fn table_verdict(fen: &Fen, me: Color, result: TbResult) -> Option<Outcome> {
    let to_move = if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let counted = fen.0.split_whitespace().nth(4).is_some_and(|n| n != "0");
    let theirs = match result {
        TbResult::Draw | TbResult::CursedWin | TbResult::BlessedLoss => return Some(Outcome::Draw),
        _ if counted => return None,
        TbResult::Win => to_move == me,
        TbResult::Loss => to_move != me,
    };
    Some(if theirs { Outcome::Win } else { Outcome::Loss })
}

/// The verdict on a position for `me`: the tables' when they settle it, else the engine's score
/// (from White's view) through the 70 / 30 bands.
pub fn judge_position(
    fen: &Fen,
    me: Color,
    white: Eval,
    table: Option<TbResult>,
) -> (Outcome, VerdictSource) {
    match table.and_then(|result| table_verdict(fen, me, result)) {
        Some(outcome) => (outcome, VerdictSource::Tablebase),
        None => (verdict(my_chance(white, me)), VerdictSource::Estimate),
    }
}

/// "In your game you played Kd2 here and lost." (Step 10aw): his move from the drill's position
/// on, and how that game ended for him.
pub fn played_then(game: &StoredGame, ply: u32, me: Color) -> Option<String> {
    let ended = match outcome_for(game.result, me)? {
        Outcome::Win => "won",
        Outcome::Draw => "drew",
        Outcome::Loss => "lost",
    };
    let his = |p: &crate::model::Ply| p.fen_before.white_to_move() == (me == Color::White);
    let at = ply as usize;
    let said = match (game.plies.get(at), game.plies.get(at + 1)) {
        (Some(first), _) if his(first) => {
            format!("In your game you played {} here and {ended}.", first.san)
        }
        (Some(first), Some(mine)) => format!(
            "In your game you answered {} with {} and {ended}.",
            first.san, mine.san
        ),
        _ => format!("In your game you {ended} from here."),
    };
    Some(said)
}

/// An endgame from one of his own games, before its evaluation is known.
#[derive(Debug, Clone, PartialEq)]
pub struct Endgame {
    pub game: GameId,
    pub ply: u32,
    /// The position the endgame starts from.
    pub fen: Fen,
    pub me: Color,
    pub opponent: String,
    /// The move number at the start.
    pub move_number: u32,
    /// How the game ended for him.
    pub result: Outcome,
    pub played_at: OffsetDateTime,
}

/// The endgame of a game, when it has one and the game says whose side he played and how it ended.
pub fn endgame_of(id: GameId, game: &StoredGame) -> Option<Endgame> {
    let me = game.my_color?;
    let result = outcome_for(game.result, me)?;
    let (ply, fen) = start_of(game)?;
    let move_number = fen
        .0
        .split(' ')
        .nth(5)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let opponent = match me {
        Color::White => game.black.clone(),
        Color::Black => game.white.clone(),
    };
    Some(Endgame {
        game: id,
        ply,
        fen,
        me,
        opponent,
        move_number,
        result,
        played_at: game.played_at,
    })
}

/// An endgame with its verdict: one drill of the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Drill {
    pub endgame: Endgame,
    pub verdict: Outcome,
    pub source: VerdictSource,
}

impl Drill {
    /// How far his result fell short of the position: 2 for a win thrown away to a loss, 1 for a
    /// win drawn or a draw lost, 0 when he got what it was worth.
    pub fn gap(&self) -> u8 {
        rank(self.verdict).saturating_sub(rank(self.endgame.result))
    }

    pub fn spoiled(&self) -> bool {
        self.gap() > 0
    }

    /// "vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)"
    pub fn words(&self) -> String {
        let did = match self.endgame.result {
            Outcome::Win => "won",
            Outcome::Draw => "drew",
            Outcome::Loss => "lost",
        };
        let was = match self.verdict {
            Outcome::Win => "winning",
            Outcome::Draw => "level",
            Outcome::Loss => "losing",
        };
        format!(
            "vs {}, move {}: you {did}, the position was {was} ({})",
            self.endgame.opponent,
            self.endgame.move_number,
            self.source.words()
        )
    }
}

/// Spoiled first, the biggest gap first; inside a gap, and for the rest, the newest first.
pub fn order(drills: &mut [Drill]) {
    drills.sort_by(|a, b| {
        b.gap()
            .cmp(&a.gap())
            .then(b.endgame.played_at.cmp(&a.endgame.played_at))
            .then(b.endgame.game.0.cmp(&a.endgame.game.0))
    });
}

/// Due today: a tried drill by its date, an untried one only when he spoiled it.
pub fn is_due(spoiled: bool, review: Option<&ReviewItem>, today: Date) -> bool {
    review.map_or(spoiled, |r| r.due <= today)
}

/// The drill's review after an attempt (SM-2): converted counts as 4, failed as 1.
pub fn after_attempt(
    previous: Option<ReviewItem>,
    game: GameId,
    ply: u32,
    converted: bool,
    today: Date,
) -> ReviewItem {
    let item = previous.unwrap_or_else(|| ReviewItem::new(game, ply, today));
    let quality = if converted {
        QUALITY_CONVERTED
    } else {
        QUALITY_FAILED
    };
    schedule(&item, quality, today)
}

/// One attempt at a drill, as stored. Never a game, never part of any number about him.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub game: GameId,
    pub ply: u32,
    pub result: Outcome,
    /// Every move of the attempt, in UCI.
    pub moves: Vec<String>,
    pub played_at: OffsetDateTime,
}

/// The "Your task" card of a drill (Step 10aw), built from the rules above. The goal line itself
/// is the drill's verdict, shown beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskCard {
    /// "You are White, to move."
    pub side: String,
    /// "White: king, rook, 2 pawns"
    pub white: String,
    pub black: String,
    /// "Move 12 of 50"
    pub moves: String,
    /// How the drill can end, and what decides it at the move limit.
    pub ends: String,
    /// What counts as converted.
    pub converted: String,
}

/// The pieces one side has on the board: "king, queen, 2 rooks, pawn".
pub fn material_words(fen: &Fen, color: Color) -> String {
    let board = fen.0.split(' ').next().unwrap_or_default();
    let mine = |c: char| match color {
        Color::White => c.is_ascii_uppercase(),
        Color::Black => c.is_ascii_lowercase(),
    };
    [
        ('k', "king"),
        ('q', "queen"),
        ('r', "rook"),
        ('b', "bishop"),
        ('n', "knight"),
        ('p', "pawn"),
    ]
    .iter()
    .filter_map(|(letter, name)| {
        let n = board
            .chars()
            .filter(|c| mine(*c) && c.to_ascii_lowercase() == *letter)
            .count();
        match n {
            0 => None,
            1 => Some((*name).to_owned()),
            n => Some(format!("{n} {name}s")),
        }
    })
    .collect::<Vec<_>>()
    .join(", ")
}

/// The card for a drill in the position `fen`, after `played` half-moves of the attempt.
pub fn task_card(fen: &Fen, me: Color, target: Outcome, played: usize, timed: bool) -> TaskCard {
    let name = |c: Color| match c {
        Color::White => "White",
        Color::Black => "Black",
    };
    let to_move = if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let side = if to_move == me {
        format!("You are {}, to move.", name(me))
    } else {
        format!("You are {}. {} is to move.", name(me), name(to_move))
    };
    let limit = ATTEMPT_PLIES / 2;
    let flag = if timed { ", a clock running out" } else { "" };
    let converted = match target {
        Outcome::Win => "Converted means you win. A draw or a loss does not count.",
        Outcome::Draw => "Converted means you draw or win.",
        Outcome::Loss => "Converted means any result: the position was lost already.",
    };
    TaskCard {
        side,
        white: format!("White: {}", material_words(fen, Color::White)),
        black: format!("Black: {}", material_words(fen, Color::Black)),
        moves: format!("Move {} of {limit}", (played / 2 + 1).min(limit)),
        ends: format!(
            "It ends with checkmate, a draw by the rules (stalemate, too little material to \
             mate, the same position three times, or {limit} moves each without a capture or \
             pawn move){flag}, or after {limit} moves each. At that limit the endgame tablebase \
             decides where it can, and the engine's estimate otherwise."
        ),
        converted: converted.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::AssistLevel;
    use crate::model::{Ply, UserId};
    use crate::play::LiveGame;
    use time::{Duration, Month};

    fn fen(board: &str) -> Fen {
        Fen(format!("{board} w - - 0 41"))
    }

    fn day(n: i64) -> Date {
        Date::from_calendar_date(2026, Month::November, 1).unwrap() + Duration::days(n)
    }

    /// A saved game that starts at `fen` and plays these moves.
    fn detailed_endgame(fen: &Fen, moves: &[&str]) -> StoredGame {
        let mut live = LiveGame::from_start(Color::White, 1, AssistLevel::NoHelp);
        live.resign().unwrap();
        let mut game = live
            .to_stored(
                &UserId("ann".into()),
                "end",
                OffsetDateTime::UNIX_EPOCH,
                "2026.11.01",
            )
            .unwrap();
        let mut at = fen.clone();
        game.plies = moves
            .iter()
            .map(|uci| {
                let before = at.clone();
                at = at.after_uci(uci).unwrap();
                Ply {
                    san: before.san_of(uci).unwrap(),
                    uci: (*uci).to_owned(),
                    fen_before: before,
                    clock_ms: None,
                }
            })
            .collect();
        game
    }

    #[test]
    fn s10l_1_the_endgame_starts_at_six_pieces_not_seven_and_promotions_count() {
        // two rooks, two knights, two bishops: 6
        assert_eq!(pieces(&fen("r1b1k1n1/8/8/8/8/8/8/R1B1K1N1")), 6);
        // the same and a queen made by promotion: 7
        assert_eq!(pieces(&fen("r1b1k1n1/Q7/8/8/8/8/8/R1B1K1N1")), 7);
        // pawns and kings never count
        assert_eq!(pieces(&fen("4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3")), 0);
        let seven = fen("r1b1k1n1/p7/8/8/8/8/P7/R1B1K1NQ");
        let game = detailed_endgame(&seven, &["h1h8"]);
        assert_eq!(start_of(&game), None, "seven pieces all the way");
        // a capture takes it to six: the endgame starts at the position after it
        let takes = fen("r1b1k1nr/p7/8/8/8/8/P7/R3K1NQ");
        let game = detailed_endgame(&takes, &["h1h8", "a7a6"]);
        let (ply, at) = start_of(&game).expect("an endgame");
        assert_eq!(ply, 1);
        assert_eq!(pieces(&at), 6);
    }

    #[test]
    fn s10l_2_a_finished_position_is_no_drill_and_the_last_position_can_be_one() {
        // the capture at the last ply starts the endgame
        let takes = fen("r1b1k1nr/p7/8/8/8/8/P7/R3K1NQ");
        assert_eq!(
            start_of(&detailed_endgame(&takes, &["h1h8"])).map(|s| s.0),
            Some(1)
        );
        // bare kings are a finished draw: nothing to play
        let last = Fen("8/8/8/4k3/8/8/3q4/3K4 w - - 0 60".into());
        assert_eq!(
            start_of(&detailed_endgame(&last, &["d1d2"])).map(|s| s.0),
            Some(0)
        );
        let bare = Fen("8/8/8/4k3/8/8/8/3K4 w - - 0 60".into());
        assert_eq!(start_of(&detailed_endgame(&bare, &["d1d2"])), None);
    }

    #[test]
    fn s10l_3_the_bands_are_seventy_and_thirty() {
        assert_eq!(verdict(70.0), Outcome::Win);
        assert_eq!(verdict(69.999), Outcome::Draw);
        assert_eq!(verdict(30.001), Outcome::Draw);
        assert_eq!(verdict(30.0), Outcome::Loss);
        assert_eq!(my_chance(Eval::Mate(3), Color::White), 100.0);
        assert_eq!(my_chance(Eval::Mate(3), Color::Black), 0.0);
        assert!((my_chance(Eval::Cp(0), Color::Black) - 50.0).abs() < 1e-9);
        for (v, r, ok) in [
            (Outcome::Win, Outcome::Win, true),
            (Outcome::Win, Outcome::Draw, false),
            (Outcome::Draw, Outcome::Win, true),
            (Outcome::Draw, Outcome::Draw, true),
            (Outcome::Draw, Outcome::Loss, false),
            (Outcome::Loss, Outcome::Loss, true),
        ] {
            assert_eq!(succeeds(v, r), ok, "{v:?} {r:?}");
        }
    }

    #[test]
    fn s10al_17_a_rook_against_a_bishop_is_not_a_win_when_the_tables_know() {
        let ending = Fen("4k3/4b3/8/8/8/8/8/R3K3 w - - 0 41".into());
        // the engine likes the rook: its estimate says he should have won
        assert_eq!(
            judge_position(&ending, Color::White, Eval::Cp(600), None),
            (Outcome::Win, VerdictSource::Estimate)
        );
        assert_eq!(
            judge_position(&ending, Color::White, Eval::Cp(600), Some(TbResult::Draw)),
            (Outcome::Draw, VerdictSource::Tablebase)
        );
    }

    #[test]
    fn s10al_20_a_table_result_is_seen_from_his_side() {
        let white = Fen("4k3/8/8/8/8/8/8/3QK3 w - - 0 41".into());
        let black = Fen("4k3/8/8/8/8/8/8/3QK3 b - - 0 41".into());
        use Outcome::{Draw, Loss, Win};
        assert_eq!(
            table_verdict(&white, Color::White, TbResult::Win),
            Some(Win)
        );
        assert_eq!(
            table_verdict(&white, Color::Black, TbResult::Win),
            Some(Loss)
        );
        assert_eq!(
            table_verdict(&black, Color::White, TbResult::Loss),
            Some(Win)
        );
        assert_eq!(
            table_verdict(&black, Color::Black, TbResult::Loss),
            Some(Loss)
        );
        for drawn in [TbResult::Draw, TbResult::CursedWin, TbResult::BlessedLoss] {
            assert_eq!(table_verdict(&white, Color::Black, drawn), Some(Draw));
        }
    }

    #[test]
    fn s10al_20_with_moves_already_counted_only_a_draw_is_certain() {
        // seven half-moves since the last capture or pawn move: the tables count from zero, so a
        // win might run into the 50-move rule, while a draw stays a draw
        let counted = Fen("4k3/8/8/8/8/8/8/3QK3 w - - 7 41".into());
        assert_eq!(table_verdict(&counted, Color::White, TbResult::Win), None);
        assert_eq!(table_verdict(&counted, Color::White, TbResult::Loss), None);
        for drawn in [TbResult::Draw, TbResult::CursedWin, TbResult::BlessedLoss] {
            assert_eq!(
                table_verdict(&counted, Color::White, drawn),
                Some(Outcome::Draw)
            );
        }
        assert_eq!(
            judge_position(&counted, Color::White, Eval::Cp(900), Some(TbResult::Win)),
            (Outcome::Win, VerdictSource::Estimate)
        );
    }

    fn drill(id: i64, secs: i64, verdict: Outcome, result: Outcome) -> Drill {
        Drill {
            endgame: Endgame {
                game: GameId(id),
                ply: 80,
                fen: fen("4k3/8/8/8/8/8/8/R3K3"),
                me: Color::White,
                opponent: "loosepawn_rk".into(),
                move_number: 41,
                result,
                played_at: OffsetDateTime::UNIX_EPOCH + Duration::seconds(secs),
            },
            verdict,
            source: VerdictSource::Estimate,
        }
    }

    #[test]
    fn s10l_4_spoiled_come_first_by_the_biggest_gap_then_the_rest_newest_first() {
        use Outcome::{Draw, Loss, Win};
        let mut list = vec![
            drill(1, 900, Win, Win),
            drill(2, 100, Win, Draw),
            drill(3, 200, Draw, Loss),
            drill(4, 50, Win, Loss),
            drill(5, 950, Loss, Draw),
        ];
        order(&mut list);
        let ids: Vec<i64> = list.iter().map(|d| d.endgame.game.0).collect();
        assert_eq!(ids, vec![4, 3, 2, 5, 1]);
        assert_eq!(
            list[0].words(),
            "vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)"
        );
        let exact = Drill {
            source: VerdictSource::Tablebase,
            ..list[0].clone()
        };
        assert_eq!(
            exact.words(),
            "vs loosepawn_rk, move 41: you lost, the position was winning (tablebase)"
        );
        assert!(!drill(5, 0, Loss, Draw).spoiled());
    }

    #[test]
    fn s10l_5_a_spoiled_drill_is_due_at_once_and_sm2_moves_it() {
        assert!(is_due(true, None, day(0)));
        assert!(!is_due(false, None, day(0)));
        let failed = after_attempt(None, GameId(1), 80, false, day(0));
        assert_eq!((failed.due, failed.reps), (day(1), 0));
        assert!(!is_due(true, Some(&failed), day(0)));
        assert!(is_due(true, Some(&failed), day(1)));
        let once = after_attempt(Some(failed), GameId(1), 80, true, day(1));
        assert_eq!((once.due, once.reps), (day(2), 1));
        let twice = after_attempt(Some(once), GameId(1), 80, true, day(2));
        assert_eq!((twice.due, twice.reps), (day(8), 2));
        assert!(
            (twice.ease - once.ease).abs() < 1e-9,
            "quality 4 leaves the ease"
        );
    }

    #[test]
    fn s10_b4_8_an_endgame_keeps_who_when_and_how_it_went() {
        let start = Fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 41".into());
        let mut game = detailed_endgame(&start, &["g1f1"]);
        game.my_color = Some(Color::White);
        game.black = "loosepawn_rk".into();
        game.result = GameResult::BlackWins;
        let found = endgame_of(GameId(7), &game).expect("an endgame");
        assert_eq!(
            (
                found.game,
                found.ply,
                found.me,
                found.move_number,
                found.result
            ),
            (GameId(7), 0, Color::White, 41, Outcome::Loss)
        );
        assert_eq!(found.opponent, "loosepawn_rk");
        assert!(
            Drill {
                endgame: found,
                verdict: Outcome::Win,
                source: VerdictSource::Estimate
            }
            .spoiled()
        );
    }

    #[test]
    fn s10aw_13_material_is_counted_from_the_board() {
        let fen = Fen("4k3/pp6/8/8/8/8/5PPP/R3K2R w - - 0 1".into());
        assert_eq!(material_words(&fen, Color::White), "king, 2 rooks, 3 pawns");
        assert_eq!(material_words(&fen, Color::Black), "king, 2 pawns");
    }

    #[test]
    fn s10aw_13_the_task_card_is_read_from_the_drill_rules() {
        let fen = Fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1".into());
        let card = task_card(&fen, Color::White, Outcome::Win, 0, false);
        assert_eq!(card.side, "You are White, to move.");
        assert_eq!(card.moves, format!("Move 1 of {}", ATTEMPT_PLIES / 2));
        assert!(card.ends.contains("tablebase") && card.ends.contains("engine's estimate"));
        assert!(!card.ends.contains("clock"));
        assert!(card.converted.starts_with("Converted means you win."));
        // the opponent to move, a clock, and the move count going up to the limit and no further
        let card = task_card(&fen, Color::Black, Outcome::Draw, 23, true);
        assert_eq!(card.side, "You are Black. White is to move.");
        assert_eq!(card.moves, "Move 12 of 50");
        assert!(card.ends.contains("clock"));
        assert_eq!(card.converted, "Converted means you draw or win.");
        let card = task_card(&fen, Color::White, Outcome::Loss, ATTEMPT_PLIES, false);
        assert_eq!(card.moves, "Move 50 of 50");
        assert!(card.converted.contains("any result"));
    }

    #[test]
    fn s10aw_13_the_card_says_what_he_played_there() {
        let mut game = detailed_endgame(&Fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1".into()), &[]);
        let ply = |san: &str, fen: &str| crate::model::Ply {
            san: san.into(),
            uci: "e1e2".into(),
            fen_before: Fen(fen.into()),
            clock_ms: None,
        };
        game.plies = vec![
            ply("Kd2", "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"),
            ply("Ke7", "4k3/8/8/8/8/8/3KP3/8 b - - 1 1"),
        ];
        game.result = GameResult::BlackWins;
        assert_eq!(
            played_then(&game, 0, Color::White).as_deref(),
            Some("In your game you played Kd2 here and lost.")
        );
        assert_eq!(
            played_then(&game, 0, Color::Black).as_deref(),
            Some("In your game you answered Kd2 with Ke7 and won.")
        );
        assert_eq!(
            played_then(&game, 2, Color::White).as_deref(),
            Some("In your game you lost from here.")
        );
        game.result = GameResult::Unfinished;
        assert_eq!(played_then(&game, 0, Color::White), None);
    }
}
