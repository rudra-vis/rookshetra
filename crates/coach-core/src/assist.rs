//! Assist levels (Step 10af): which helpers a game against the engine gets, and the two pure
//! helpers that come from the engine's lines (Show threats and the hint). The lock itself is the
//! desktop's one guard, which asks the live game (`LiveGame::allows`). See `docs/play.md`.

use crate::material::{exchange, exchange_on, find_move, position};
use crate::model::{EngineLine, Eval, Fen};
use crate::winchance::grade_chance;
use serde::{Deserialize, Serialize};
use shakmaty::Position;

/// Win-chance points the other side must gain by having the move for a quiet move to be a threat
/// (Step 10al).
pub const THREAT_SWING: f64 = 10.0;

/// One thing that can help him during a game. The board aids of Step 10ag are not helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Helper {
    EvalBar,
    /// The grade and words for his last move.
    Card,
    Threats,
    Hint,
    /// The move map and the Explore window.
    Map,
    Undo,
    /// The Square control layer (Step 10ah).
    Control,
    /// The book dots, the line's name and the left-the-book line (Step 10ae).
    Book,
}

impl Helper {
    /// Every helper, in the order the screens list them.
    pub const ALL: [Helper; 8] = [
        Helper::EvalBar,
        Helper::Card,
        Helper::Threats,
        Helper::Hint,
        Helper::Map,
        Helper::Undo,
        Helper::Control,
        Helper::Book,
    ];

    /// The text stored in the database and sent to the screen.
    pub fn as_str(self) -> &'static str {
        match self {
            Helper::EvalBar => "eval_bar",
            Helper::Card => "card",
            Helper::Threats => "threats",
            Helper::Hint => "hint",
            Helper::Map => "map",
            Helper::Undo => "undo",
            Helper::Control => "control",
            Helper::Book => "book",
        }
    }

    pub fn from_text(text: &str) -> Option<Helper> {
        Helper::ALL.into_iter().find(|h| h.as_str() == text)
    }

    /// The name used in a refusal.
    pub fn name(self) -> &'static str {
        match self {
            Helper::EvalBar => "The eval bar",
            Helper::Card => "The move card",
            Helper::Threats => "Show threats",
            Helper::Hint => "Hint",
            Helper::Map => "The move map and Explore",
            Helper::Undo => "Undo",
            Helper::Control => "Square control",
            Helper::Book => "Book help",
        }
    }
}

/// How much help a game gives. It is chosen when the game starts and fixed at his first move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssistLevel {
    /// Games of Step 10k were saved as "Assisted": all the help.
    #[serde(alias = "Assisted")]
    Full,
    Coach,
    Light,
    /// "None" on the screen.
    #[serde(alias = "NoAssist")]
    NoHelp,
    /// The helpers he ticked.
    Custom,
}

impl AssistLevel {
    pub const ALL: [AssistLevel; 5] = [
        AssistLevel::Full,
        AssistLevel::Coach,
        AssistLevel::Light,
        AssistLevel::NoHelp,
        AssistLevel::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AssistLevel::Full => "full",
            AssistLevel::Coach => "coach",
            AssistLevel::Light => "light",
            AssistLevel::NoHelp => "none",
            AssistLevel::Custom => "custom",
        }
    }

    pub fn from_text(text: &str) -> Option<AssistLevel> {
        AssistLevel::ALL.into_iter().find(|l| l.as_str() == text)
    }

    /// The helpers of this level, in the order of `Helper::ALL`. Only Custom reads `custom`
    /// (repeats and order do not matter there).
    pub fn helpers(self, custom: &[Helper]) -> Vec<Helper> {
        let has = |h: &Helper| match self {
            AssistLevel::Full => true,
            AssistLevel::Coach => matches!(
                h,
                Helper::Card | Helper::Threats | Helper::Undo | Helper::Control | Helper::Book
            ),
            AssistLevel::Light => *h == Helper::Card,
            AssistLevel::NoHelp => false,
            AssistLevel::Custom => custom.contains(h),
        };
        Helper::ALL.into_iter().filter(has).collect()
    }
}

/// The position Show threats searches: the same board with the other side to move and no en
/// passant square. `None` when the side to move is in check (the other side would be able to take
/// the king) or when the other side has no move there.
pub fn threat_position(fen: &Fen) -> Option<Fen> {
    let mut fields: Vec<&str> = fen.0.split_whitespace().collect();
    let side = match fields.get(1) {
        Some(&"w") => "b",
        Some(&"b") => "w",
        _ => return None,
    };
    *fields.get_mut(1)? = side;
    *fields.get_mut(3)? = "-";
    let flipped = Fen(fields.join(" "));
    // a position with the side not to move in check is not legal: that is exactly "he is in check"
    (flipped.is_legal_position() && !flipped.legal_ucis().is_empty()).then_some(flipped)
}

/// The from and to squares of the first move of the best line that is legal in `fen`.
pub fn first_move(fen: &Fen, lines: &[EngineLine]) -> Option<(String, String)> {
    let uci = lines.first()?.pv.first()?;
    // an engine answer that is not legal here is no answer
    fen.after_uci(uci)?;
    Some((uci.get(0..2)?.to_owned(), uci.get(2..4)?.to_owned()))
}

/// The from and to squares of an arrow.
pub type Arrow = (String, String);

/// What Show threats makes of the other side's best move (Steps 10al, 10ak).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Threat {
    /// Draw this arrow.
    Shown(Arrow),
    /// "No threat right now."
    NoThreat,
    /// A quiet, non-checking move by a piece the player can take: an escape, drawn only when it
    /// has a follow-up. `follow_up` is the position after it with the other side to move again;
    /// one more search there decides (`Threat::resolve`).
    Escape { arrow: Arrow, follow_up: Fen },
}

impl Threat {
    /// The position the one extra search looks at: only for an escape.
    pub fn follow_up(&self) -> Option<&Fen> {
        match self {
            Threat::Escape { follow_up, .. } => Some(follow_up),
            Threat::Shown(_) | Threat::NoThreat => None,
        }
    }

    /// The arrow to draw. For an escape, `follow_lines` is the search of `follow_up`: the arrow
    /// is drawn when that best move mates or wins material by the exchange rule.
    pub fn resolve(self, follow_lines: &[EngineLine]) -> Option<Arrow> {
        match self {
            Threat::Shown(arrow) => Some(arrow),
            Threat::NoThreat => None,
            Threat::Escape { arrow, follow_up } => {
                judge_follow_up(&follow_up, follow_lines).then_some(arrow)
            }
        }
    }
}

/// The threat Show threats draws, from two searches (Step 10al). `now` is the real position with
/// the player to move and `now_lines` its search; `passed` is `threat_position(now)` and
/// `threat_lines` its search. The other side's best move there is a threat when it mates, when it
/// wins material by the exchange rule, or when having the move is worth `THREAT_SWING` win points
/// to that side. A quiet move that gives no check by a piece the player can take right now is an
/// escape: Step 10ak draws it only when it has a follow-up (`Threat::Escape`).
pub fn judge_threat(
    now: &Fen,
    now_lines: &[EngineLine],
    passed: &Fen,
    threat_lines: &[EngineLine],
) -> Threat {
    judged(now, now_lines, passed, threat_lines).unwrap_or(Threat::NoThreat)
}

fn judged(
    now: &Fen,
    now_lines: &[EngineLine],
    passed: &Fen,
    threat_lines: &[EngineLine],
) -> Option<Threat> {
    let arrow = first_move(passed, threat_lines)?;
    let line = threat_lines.first()?;
    let before = position(passed)?;
    let uci = line.pv.first()?;
    let mv = find_move(&before, uci)?;
    if matches!(line.eval, Eval::Mate(n) if n > 0) {
        return Some(Threat::Shown(arrow));
    }
    if mv.is_capture() && exchange(&before, &mv) > 0 {
        return Some(Threat::Shown(arrow));
    }
    // the player's score is from the player's side, so the other side stands at the rest of 100
    let standing = 100.0 - grade_chance(now_lines.first()?.eval);
    if grade_chance(line.eval) - standing < THREAT_SWING {
        return Some(Threat::NoThreat);
    }
    let from = mv.from()?;
    let player = position(now)?.turn();
    let gives_check = before.clone().play(mv).ok()?.is_check();
    let escape = !mv.is_capture() && !gives_check && exchange_on(before.board(), from, player) > 0;
    if !escape {
        return Some(Threat::Shown(arrow));
    }
    // the escape's follow-up: the other side moves once more from where the piece went
    Some(
        match passed.after_uci(uci).as_ref().and_then(threat_position) {
            Some(follow_up) => Threat::Escape { arrow, follow_up },
            None => Threat::NoThreat,
        },
    )
}

/// An escape's follow-up (Step 10ak): the best move of `follow_lines` (the search of `follow_up`)
/// mates, or wins material at once by the exchange rule.
pub fn judge_follow_up(follow_up: &Fen, follow_lines: &[EngineLine]) -> bool {
    let Some(line) = follow_lines.first() else {
        return false;
    };
    if first_move(follow_up, follow_lines).is_none() {
        return false;
    }
    if matches!(line.eval, Eval::Mate(n) if n > 0) {
        return true;
    }
    let found = position(follow_up).and_then(|before| {
        let mv = find_move(&before, line.pv.first()?)?;
        Some(mv.is_capture() && exchange(&before, &mv) > 0)
    });
    found == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Eval, START_FEN};
    use Helper::{Book, Card, Control, EvalBar, Hint, Map, Threats, Undo};

    fn fen(text: &str) -> Fen {
        Fen(text.to_owned())
    }

    #[test]
    fn s10af_1_every_level_has_exactly_its_helpers() {
        assert_eq!(AssistLevel::Full.helpers(&[]), Helper::ALL.to_vec());
        assert_eq!(
            AssistLevel::Coach.helpers(&[]),
            vec![Card, Threats, Undo, Control, Book]
        );
        assert_eq!(AssistLevel::Light.helpers(&[]), vec![Card]);
        assert_eq!(AssistLevel::NoHelp.helpers(&Helper::ALL), vec![]);
        // Custom is what he ticked, in the screen's order, once each
        assert_eq!(
            AssistLevel::Custom.helpers(&[Undo, EvalBar, Undo]),
            vec![EvalBar, Undo]
        );
        assert_eq!(AssistLevel::Custom.helpers(&[]), vec![]);
        // a fixed level ignores the ticks
        assert_eq!(AssistLevel::Light.helpers(&[Hint, Map]), vec![Card]);
    }

    #[test]
    fn s10af_2_helpers_and_levels_have_text_forms_and_old_names_still_read() {
        for h in Helper::ALL {
            assert_eq!(Helper::from_text(h.as_str()), Some(h));
            assert!(!h.name().is_empty());
        }
        for l in AssistLevel::ALL {
            assert_eq!(AssistLevel::from_text(l.as_str()), Some(l));
        }
        assert_eq!(Helper::from_text("clock"), None);
        assert_eq!(AssistLevel::from_text("assisted"), None);
        // a game in progress saved by Step 10k reads as Full or None
        let old: AssistLevel = serde_json::from_str("\"Assisted\"").unwrap();
        let none: AssistLevel = serde_json::from_str("\"NoAssist\"").unwrap();
        assert_eq!((old, none), (AssistLevel::Full, AssistLevel::NoHelp));
    }

    #[test]
    fn s10af_3_threats_look_from_the_other_side_with_no_en_passant() {
        let after_e4 = fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1");
        assert_eq!(
            threat_position(&after_e4),
            Some(fen(
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1"
            ))
        );
        assert!(threat_position(&fen(START_FEN)).is_some());
        // in check: no threats
        let check = fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3");
        assert_eq!(threat_position(&check), None);
        assert_eq!(threat_position(&fen("nonsense")), None);
    }

    fn lines(cp: i32, mv: &str) -> Vec<EngineLine> {
        scored(Eval::Cp(cp), mv)
    }

    fn scored(eval: Eval, mv: &str) -> Vec<EngineLine> {
        vec![EngineLine {
            eval,
            pv: vec![mv.to_owned()],
        }]
    }

    /// The threat in `now` when the player's own best line scores `mine` and the other side,
    /// given the move, would play `theirs`.
    fn threat(now: &str, mine: Eval, theirs: Eval, mv: &str) -> Option<(String, String)> {
        verdict(now, mine, theirs, mv).resolve(&[])
    }

    fn verdict(now: &str, mine: Eval, theirs: Eval, mv: &str) -> Threat {
        let now = fen(now);
        let passed = threat_position(&now).unwrap();
        judge_threat(&now, &scored(mine, "a2a3"), &passed, &scored(theirs, mv))
    }

    fn arrow(from: &str, to: &str) -> Option<(String, String)> {
        Some((from.to_owned(), to.to_owned()))
    }

    #[test]
    fn s10al_15_a_quiet_position_has_no_threat() {
        // from the start Black's best move gains nothing worth a warning
        assert_eq!(threat(START_FEN, Eval::Cp(30), Eval::Cp(25), "e7e5"), None);
        assert_eq!(
            judge_threat(&fen(START_FEN), &[], &fen(START_FEN), &lines(0, "e2e4")),
            Threat::NoThreat,
            "without the player's own score nothing is claimed"
        );
    }

    #[test]
    fn s10al_15_a_capture_that_wins_material_is_a_threat_whatever_the_score() {
        // Black's knight on c6 would take the undefended pawn on d4
        let now = "r1bqkbnr/pppppppp/2n5/8/3P4/8/PPP1PPPP/RNB1KBNR w KQkq - 1 3";
        assert_eq!(
            threat(now, Eval::Cp(0), Eval::Cp(0), "c6d4"),
            arrow("c6", "d4")
        );
        // an even trade wins nothing: the pawn on d4 is defended by the queen
        let defended = "r1bqkbnr/pppppppp/2n5/8/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 1 3";
        assert_eq!(threat(defended, Eval::Cp(0), Eval::Cp(0), "c6d4"), None);
    }

    #[test]
    fn s10al_16_a_queen_running_away_is_not_a_threat() {
        // White's knight can take the queen on g5. Handed the move, Black would pull it back:
        // a big swing, but nothing is threatened.
        let now = "rnb1kbnr/pppp1ppp/8/4p1q1/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3";
        assert_eq!(threat(now, Eval::Cp(700), Eval::Cp(-40), "g5e7"), None);
        // the same queen taking something while it leaves is judged as any capture or swing
        assert_eq!(
            threat(now, Eval::Cp(700), Eval::Cp(-40), "g5g2"),
            arrow("g5", "g2")
        );
        // and a quiet move that gives check is no escape
        assert_eq!(
            threat(
                "4k3/8/8/8/8/2n5/1P6/4K3 w - - 0 1",
                Eval::Cp(200),
                Eval::Cp(0),
                "c3a2"
            ),
            None,
            "a retreat of the attacked knight"
        );
        assert_eq!(
            threat(
                "4k3/8/8/8/8/2n5/1P6/4K3 w - - 0 1",
                Eval::Cp(200),
                Eval::Cp(0),
                "c3d1"
            ),
            None
        );
    }

    /// White to move. Black's knight on b4 can be taken by the c3 pawn; handed the move, it flees
    /// to c2, a quiet move with no check, and from there forks the rook on a1 and the queen on e3.
    const FLEE_INTO_FORK: &str = "7k/8/8/8/1n6/2P1Q3/3P4/R6K w - - 0 1";

    #[test]
    fn s10ak_29_a_piece_that_flees_and_then_wins_material_is_a_threat() {
        let escape = verdict(FLEE_INTO_FORK, Eval::Cp(0), Eval::Cp(300), "b4c2");
        let follow_up = escape
            .follow_up()
            .cloned()
            .expect("an escape asks for a follow-up");
        // the knight is on c2 and Black has the move again
        assert_eq!(follow_up.position_key(), "7k/8/8/8/8/2P1Q3/2nP4/R6K b - -");
        // Black's best move there takes the queen: drawn
        assert_eq!(
            escape.clone().resolve(&scored(Eval::Cp(900), "c2e3")),
            arrow("b4", "c2")
        );
        // or the rook
        assert_eq!(
            escape.clone().resolve(&scored(Eval::Cp(500), "c2a1")),
            arrow("b4", "c2")
        );
        // a mate is a follow-up too
        assert_eq!(
            escape.clone().resolve(&scored(Eval::Mate(2), "h8g8")),
            arrow("b4", "c2")
        );
        // no follow-up: a quiet best move, a search that found nothing, or an illegal answer
        assert_eq!(escape.clone().resolve(&scored(Eval::Cp(300), "h8g8")), None);
        assert_eq!(escape.clone().resolve(&[]), None);
        assert_eq!(escape.resolve(&scored(Eval::Mate(2), "e2e4")), None);
        // judged on its own: the follow-up reads the best line only
        assert!(judge_follow_up(&follow_up, &scored(Eval::Cp(900), "c2e3")));
        assert!(!judge_follow_up(
            &follow_up,
            &scored(Eval::Mate(-3), "h8g8")
        ));
    }

    #[test]
    fn s10ak_30_a_queen_that_only_runs_away_is_still_not_drawn() {
        // the 10al position: the queen on g5 retreats to e7 and nothing follows
        let now = "rnb1kbnr/pppp1ppp/8/4p1q1/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3";
        let escape = verdict(now, Eval::Cp(700), Eval::Cp(-40), "g5e7");
        assert!(escape.follow_up().is_some());
        // from e7 Black's best is a quiet developing move: no arrow
        assert_eq!(escape.resolve(&scored(Eval::Cp(-40), "g8f6")), None);
        // a threat that is shown, or no threat, never asks for another search
        assert_eq!(
            verdict(now, Eval::Cp(700), Eval::Cp(-40), "g5g2").follow_up(),
            None
        );
        assert_eq!(
            verdict(START_FEN, Eval::Cp(30), Eval::Cp(25), "e7e5").follow_up(),
            None
        );
    }

    #[test]
    fn s10al_15_a_mate_is_always_shown() {
        // the back rank: Black would mate on e1, whatever White's own score says
        let now = "4r1k1/5ppp/8/8/8/8/5PPP/6K1 w - - 0 1";
        assert_eq!(
            threat(now, Eval::Mate(-1), Eval::Mate(1), "e8e1"),
            arrow("e8", "e1")
        );
    }

    #[test]
    fn s10al_15_a_swing_of_ten_win_points_is_a_threat_and_less_is_not() {
        // a quiet move by a piece nobody attacks: only the swing decides. The player stands level
        // (the other side 50), so the other side needs 60 with the move: 109 centipawns.
        assert_eq!(
            threat(START_FEN, Eval::Cp(0), Eval::Cp(111), "g8f6"),
            arrow("g8", "f6")
        );
        assert_eq!(threat(START_FEN, Eval::Cp(0), Eval::Cp(108), "g8f6"), None);
    }

    #[test]
    fn s10al_15_a_check_by_an_attacked_piece_counts_as_a_threat() {
        // the knight on b4 can be taken by the c3 pawn, and moving it to d3 with check is more than escape
        let now = "4k3/8/8/8/1n6/2P5/8/4K3 w - - 0 1";
        let passed = threat_position(&fen(now)).unwrap();
        assert!(passed.after_uci("b4d3").unwrap().in_check());
        assert_eq!(
            threat(now, Eval::Cp(200), Eval::Cp(0), "b4d3"),
            arrow("b4", "d3")
        );
    }

    #[test]
    fn s10af_4_the_first_move_of_the_best_line_must_be_legal_here() {
        let line = |pv: &[&str]| EngineLine {
            eval: Eval::Cp(10),
            pv: pv.iter().map(|m| (*m).to_owned()).collect(),
        };
        let start = fen(START_FEN);
        assert_eq!(
            first_move(&start, &[line(&["g1f3", "g8f6"]), line(&["e2e4"])]),
            Some(("g1".to_owned(), "f3".to_owned()))
        );
        assert_eq!(first_move(&start, &[line(&["e7e5"])]), None);
        assert_eq!(first_move(&start, &[line(&[])]), None);
        assert_eq!(first_move(&start, &[]), None);
    }

    #[test]
    fn s10_b4_1_every_helper_has_its_name_and_a_stalemating_pass_is_no_threat() {
        let names: Vec<&str> = Helper::ALL.iter().map(|h| h.name()).collect();
        let mut once = names.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), Helper::ALL.len(), "{names:?}");
        assert_eq!(Helper::Map.name(), "The move map and Explore");
        assert_eq!(Helper::Book.name(), "Book help");
        // if Black were to move here Black would be stalemated: there is no threat to show
        let fen = Fen("7k/5Q2/6K1/8/8/8/8/8 w - - 0 1".into());
        assert_eq!(threat_position(&fen), None);
    }
}
