//! Move grades and accuracy (Step 10a). Pure: engine rows and plies in, one grade per ply out.
//!
//! The ten grades follow chess.com's names; the rules are ours and are written down in
//! `docs/grades.md`. Everything is measured in the mover's win chance.

use crate::labels::{judge_rows, mover};
use crate::material::{LastMove, LineContext, MaterialFacts, gives_mate, material_facts};
use crate::model::{Color, Eval, MoveLabel, Ply, PlyEval};
use crate::openings;
use crate::winchance::{GradeThresholds, grade_chance};
use serde::{Deserialize, Serialize};

/// The ten grades, best first. The derived order is the order of this list, so a smaller grade
/// is a better one.
// derive(PartialOrd, Ord) on an enum compares variants in the order they are written
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

impl Grade {
    /// The grade's lower-case name, the same text serde writes.
    pub fn name(self) -> &'static str {
        match self {
            Grade::Brilliant => "brilliant",
            Grade::Great => "great",
            Grade::Best => "best",
            Grade::Excellent => "excellent",
            Grade::Good => "good",
            Grade::Book => "book",
            Grade::Inaccuracy => "inaccuracy",
            Grade::Mistake => "mistake",
            Grade::Miss => "miss",
            Grade::Blunder => "blunder",
        }
    }

    /// Every grade, best first.
    pub const ALL: [Grade; 10] = [
        Grade::Brilliant,
        Grade::Great,
        Grade::Best,
        Grade::Excellent,
        Grade::Good,
        Grade::Book,
        Grade::Inaccuracy,
        Grade::Mistake,
        Grade::Miss,
        Grade::Blunder,
    ];
}

/// What the opponent's last move did, in the mover's terms (win chance as the grades see it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Previous {
    /// Win-chance points that move gave up (0 or more).
    pub drop: f64,
    /// The mover's win chance before that move: where he stood before the gift.
    pub before_gift: f64,
}

/// Forced-mate facts of one move, in moves counted from before the move. `None` means no forced
/// mate in that direction (a lost mate is `best_wins_in: Some(n)` with `played_wins_in: None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MateFacts {
    /// The mover can force mate on the best line, in this many moves.
    pub best_wins_in: Option<u32>,
    /// After the played move the mover still forces mate, in this many moves from before it.
    pub played_wins_in: Option<u32>,
    /// The mover is being mated on the best defence, after this many of his moves.
    pub best_mated_in: Option<u32>,
    /// The same after the played move.
    pub played_mated_in: Option<u32>,
}

impl MateFacts {
    /// From two scores, both the mover's view of the position before the move: the best line's
    /// and the played move's line. `Mate(n)` with n > 0 is a mate the mover gives in n moves; a
    /// zero or negative `Mate` is a mate against him.
    pub fn from_evals(best: Eval, played: Eval) -> Self {
        let wins = |e: Eval| match e {
            Eval::Mate(n) if n > 0 => u32::try_from(n).ok(),
            _ => None,
        };
        let mated = |e: Eval| match e {
            Eval::Mate(n) if n <= 0 => Some(u32::try_from(-i32::from(n)).unwrap_or(1).max(1)),
            _ => None,
        };
        Self {
            best_wins_in: wins(best),
            played_wins_in: wins(played),
            best_mated_in: mated(best),
            played_mated_in: mated(played),
        }
    }
}

/// The score of the position after a move, seen from the side that moves next (the opponent),
/// turned into the mover's view of the position before it: a mate the opponent suffers in k
/// more moves is a mate in k + 1 for the mover (in 1 when the move itself mates, which a stored
/// score cannot tell from "in 1 more"), a mate the opponent gives in k is one against the mover
/// in k, and a score in centipawns just changes sign.
pub fn from_before(opponent_view: Eval, move_mates: bool) -> Eval {
    match opponent_view {
        _ if move_mates => Eval::Mate(1),
        Eval::Cp(cp) => Eval::Cp(cp.saturating_neg()),
        Eval::Mate(k) if k > 0 => Eval::Mate(k.saturating_neg()),
        Eval::Mate(k) => Eval::Mate(1i8.saturating_add(k.saturating_neg())),
    }
}

/// Everything `grade_move` needs about one ply. Win chances are the mover's, 0 to 100, with a
/// forced mate as 100 or 0 (`winchance::grade_chance`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradeInput {
    /// The ply is inside the opening-book match.
    pub book: bool,
    /// Win chance before the move, on the engine's best line.
    pub before: f64,
    /// Win chance after the move that was played.
    pub after: f64,
    /// The move played is the engine's best move.
    pub played_best: bool,
    /// Win chance if the engine's second choice had been played; `None` without MultiPV 2.
    pub second_best: Option<f64>,
    pub mate: MateFacts,
    pub material: MaterialFacts,
    /// The ply before this one; `None` for the first ply.
    pub previous: Option<Previous>,
}

/// The rule that gave a move its grade, so a later screen can say why (Step 10x).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Book,
    /// A mate in 1 not played, or a short mate made much longer or lost.
    MissMate,
    /// The opponent's gift handed back.
    MissGift,
    /// A material win not taken.
    MissMaterial,
    Blunder,
    Mistake,
    /// A decided position with material given away.
    MistakeMaterial,
    Inaccuracy,
    /// A decided position with material given away or a win not taken.
    InaccuracyMaterial,
    /// A longer forced mate let go or made much longer.
    InaccuracyMate,
    Brilliant,
    Great,
    /// The engine's move.
    BestMove,
    /// A mate as fast as the best one.
    BestMate,
    /// The side being mated held out as long as possible.
    BestDefence,
    Excellent,
    /// A mate slightly slower, or a defence slightly shorter.
    ExcellentMate,
    Good,
    /// A mate slower than that, or a defence shorter than that.
    GoodMate,
}

impl Rule {
    /// The grade this rule gives. Every rule gives exactly one.
    pub fn grade(self) -> Grade {
        match self {
            Rule::Book => Grade::Book,
            Rule::MissMate | Rule::MissGift | Rule::MissMaterial => Grade::Miss,
            Rule::Blunder => Grade::Blunder,
            Rule::Mistake | Rule::MistakeMaterial => Grade::Mistake,
            Rule::Inaccuracy | Rule::InaccuracyMaterial | Rule::InaccuracyMate => Grade::Inaccuracy,
            Rule::Brilliant => Grade::Brilliant,
            Rule::Great => Grade::Great,
            Rule::BestMove | Rule::BestMate | Rule::BestDefence => Grade::Best,
            Rule::Excellent | Rule::ExcellentMate => Grade::Excellent,
            Rule::Good | Rule::GoodMate => Grade::Good,
        }
    }
}

/// One graded ply, either side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradedMove {
    pub ply: u32,
    pub color: Color,
    pub grade: Grade,
    /// The rule that decided the grade.
    pub rule: Rule,
    /// The puzzle label underneath (Inaccuracy, Mistake or Blunder by the 10 / 20 / 30 rule).
    pub label: Option<MoveLabel>,
    /// Win-chance points the move gave up (grade scale); negative when it gained, 0 for the
    /// engine's own move.
    pub drop: f64,
    /// 0 to 100, from `move_accuracy` (100 for a Book move).
    pub accuracy: f64,
}

/// Each side's accuracy over a game; `None` for a side with no graded move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accuracy {
    pub white: Option<f64>,
    pub black: Option<f64>,
}

/// `grade_move_with_rule` without the rule.
pub fn grade_move(input: &GradeInput, t: &GradeThresholds) -> Grade {
    grade_move_with_rule(input, t).0
}

/// The first matching rule wins (docs/grades.md): Book, Miss, Blunder, Mistake, Inaccuracy,
/// Brilliant, Great, Best, Excellent, then Good for everything left. The engine's own move has
/// loss 0 and never gets a grade below Best.
pub fn grade_move_with_rule(input: &GradeInput, t: &GradeThresholds) -> (Grade, Rule) {
    if input.book {
        return (Grade::Book, Rule::Book);
    }
    if input.played_best {
        return top_move(input, t);
    }
    let loss = input.before - input.after;
    let decided = input.before >= t.decided || input.before <= 100.0 - t.decided;
    let m = &input.material;
    let mate = &input.mate;
    // how much slower a kept mate is, and how much shorter a kept defence is; None = given up
    let slower = mate
        .best_wins_in
        .and_then(|n| mate.played_wins_in.map(|p| p.saturating_sub(n)));
    let mate_lost = mate.best_wins_in.is_some() && mate.played_wins_in.is_none();
    let short = mate.best_wins_in.is_some_and(|n| n <= t.short_mate);

    // Miss: a real chance not taken without losing your own ground
    if let Some(n) = mate.best_wins_in {
        let too_slow = slower.is_some_and(|d| d >= t.miss_mate_slower);
        let gave_up_short = n == 1 && mate.played_wins_in != Some(1);
        if input.after >= t.miss_mate_after && short && (gave_up_short || mate_lost || too_slow) {
            return (Grade::Miss, Rule::MissMate);
        }
    }
    if let Some(p) = input.previous {
        let give_back = t.gift_min.max(p.drop * t.gift_share);
        if p.drop >= t.gift_min && loss >= give_back && input.after >= p.before_gift - t.gift_slack
        {
            return (Grade::Miss, Rule::MissGift);
        }
    }
    if !decided
        && m.behind() >= t.miss_material
        && m.own_lost_since_gift <= 0
        && loss >= t.miss_loss
    {
        return (Grade::Miss, Rule::MissMaterial);
    }

    if loss >= t.blunder {
        return (Grade::Blunder, Rule::Blunder);
    }
    if loss >= t.mistake {
        return (Grade::Mistake, Rule::Mistake);
    }
    // a mate kept, or a defence held as long as the best one, is judged by the mate, not by the
    // material given up on the way (a rook sacrificed for a mate in 5 instead of 4 is no Mistake)
    let mate_kept = mate.best_wins_in.is_some() && mate.played_wins_in.is_some();
    let defence_kept = mate
        .best_mated_in
        .is_some_and(|best| mate.played_mated_in.is_none_or(|played| played >= best));
    let by_material = decided && !mate_kept && !defence_kept;
    if by_material && m.behind() >= t.decided_mistake_material && m.own_lost > 0 {
        return (Grade::Mistake, Rule::MistakeMaterial);
    }
    if loss >= t.inaccuracy {
        return (Grade::Inaccuracy, Rule::Inaccuracy);
    }
    if by_material && m.behind() >= t.decided_inaccuracy_material {
        return (Grade::Inaccuracy, Rule::InaccuracyMaterial);
    }
    if mate.best_wins_in.is_some_and(|n| n > t.short_mate)
        && (mate_lost || slower.is_some_and(|d| d >= t.long_mate_slower))
    {
        return (Grade::Inaccuracy, Rule::InaccuracyMate);
    }

    // a mate kept: the grade follows how much longer it got
    if let (Some(n), Some(d)) = (mate.best_wins_in, slower) {
        return mate_distance(d, n, t);
    }
    // the side being mated: holding out as long as the best defence is Best
    if let Some(best) = mate.best_mated_in {
        return match mate.played_mated_in {
            Some(played) if played >= best => (Grade::Best, Rule::BestDefence),
            Some(played) => mate_distance(best - played, best, t),
            None => (Grade::Best, Rule::BestDefence),
        };
    }
    if loss < t.excellent {
        (Grade::Excellent, Rule::Excellent)
    } else {
        (Grade::Good, Rule::Good)
    }
}

/// A mate (or a defence) `d` moves off the best one, in a mate of `n` moves.
fn mate_distance(d: u32, n: u32, t: &GradeThresholds) -> (Grade, Rule) {
    let allowed = if n <= t.short_mate {
        t.mate_excellent_short
    } else {
        t.mate_excellent_long
    };
    if d == 0 {
        (Grade::Best, Rule::BestMate)
    } else if d <= allowed {
        (Grade::Excellent, Rule::ExcellentMate)
    } else {
        (Grade::Good, Rule::GoodMate)
    }
}

/// The engine's own move: Best, unless it is Great or Brilliant.
fn top_move(input: &GradeInput, t: &GradeThresholds) -> (Grade, Rule) {
    if let Some(second) = input.second_best {
        let gap = input.before - second;
        // what the move leaves to be taken, less what it took itself: a trade is not a sacrifice
        if input.material.en_prise - input.material.captured >= t.brilliant_material
            && input.after >= t.brilliant_after_min
            && gap >= t.brilliant_gap
        {
            return (Grade::Brilliant, Rule::Brilliant);
        }
        if gap >= t.great_gap
            && !input.material.recapture
            && input.material.capture_gain < t.great_capture
        {
            return (Grade::Great, Rule::Great);
        }
    }
    (Grade::Best, Rule::BestMove)
}

/// Accuracy of one move, 0 to 100, from the win-chance points it gave up. The constants are
/// Lichess's (`AccuracyPercent.scala`); a move that lost nothing is exactly 100, as there.
pub fn move_accuracy(drop: f64) -> f64 {
    if drop <= 0.0 {
        return 100.0;
    }
    (103.1668 * (-0.04354 * drop).exp() - 3.1669).clamp(0.0, 100.0)
}

/// A player's accuracy over a game: (arithmetic mean + harmonic mean) / 2 of the move accuracies.
/// `None` for no moves. A move at 0 makes the harmonic mean 0.
pub fn game_accuracy(accuracies: &[f64]) -> Option<f64> {
    if accuracies.is_empty() {
        return None;
    }
    let n = accuracies.len() as f64;
    let mean = accuracies.iter().sum::<f64>() / n;
    let harmonic = if accuracies.iter().any(|a| *a <= 0.0) {
        0.0
    } else {
        n / accuracies.iter().map(|a| 1.0 / a).sum::<f64>()
    };
    Some((mean + harmonic) / 2.0)
}

/// The mover's view of a White-view score.
fn side_view(color: Color, white: Eval) -> Eval {
    match color {
        Color::White => white,
        Color::Black => white.flip(),
    }
}

/// The mover's chance as the grades see it (a mate is 100 or 0), for a White-view score.
pub fn mover_chance(color: Color, white: Eval) -> f64 {
    grade_chance(side_view(color, white))
}

/// The mover's view of a White-view score (the same position, seen from `color`).
pub fn mover_view(color: Color, white: Eval) -> Eval {
    side_view(color, white)
}

/// What one ply's grade needs from the rows around it, before the rules run.
struct Step {
    before: f64,
    /// Win-chance points given up; 0 for the engine's own move.
    loss: f64,
}

/// Grades every ply of both players. `rows` must hold one eval per position (plies + 1);
/// otherwise nothing is graded. `seconds[p]`, when present, is the White-view eval of the
/// engine's second choice in the position before ply p (empty until Step 10b stores it).
///
/// When the played move is the stored runner-up, its score comes from the same search as the
/// best move's (`seconds`), not from the next position's search: two searches of neighbouring
/// positions disagree by a point or two, one search does not.
pub fn grade_game_with(
    rows: &[PlyEval],
    plies: &[Ply],
    first: Color,
    seconds: &[Option<Eval>],
    t: &GradeThresholds,
) -> Vec<GradedMove> {
    if plies.is_empty() || rows.len() != plies.len() + 1 {
        return Vec::new();
    }
    // the puzzle labels underneath, from the one function behind `coach report`
    let mut judged: Vec<_> = [Color::White, Color::Black]
        .into_iter()
        .flat_map(|c| judge_rows(rows, plies, first, Some(c), &t.labels))
        .collect();
    judged.sort_by_key(|j| j.ply);
    let book_plies = openings::detect(plies).map_or(0, |(_, n)| n);
    let mut steps: Vec<Step> = Vec::with_capacity(plies.len());
    let mut graded = Vec::with_capacity(plies.len());
    for (i, (row, ply)) in rows.iter().zip(plies).enumerate() {
        let Some(next) = rows.get(i + 1) else {
            break;
        };
        let ply_no = u32::try_from(i).unwrap_or(u32::MAX);
        let color = mover(first, ply_no);
        let second_eval = seconds.get(i).copied().flatten();
        let played_best = row.best_uci.as_deref() == Some(ply.uci.as_str());
        let played_second = !played_best
            && second_eval.is_some()
            && row.second_best_uci.as_deref() == Some(ply.uci.as_str());
        let before = mover_chance(color, row.eval);
        // the played move's score, and how it reads as a mate counted from before the move
        let (after, played_eval) = match second_eval {
            _ if played_best => (before, side_view(color, row.eval)),
            Some(second) if played_second => {
                (mover_chance(color, second), side_view(color, second))
            }
            _ => {
                let mates =
                    matches!(next.eval, Eval::Mate(_)) && gives_mate(&ply.fen_before, &ply.uci);
                let opponent = side_view(mover(first, ply_no + 1), next.eval);
                (mover_chance(color, next.eval), from_before(opponent, mates))
            }
        };
        let loss = if played_best { 0.0 } else { before - after };
        let previous = steps.last().map(|p: &Step| Previous {
            drop: p.loss.max(0.0),
            before_gift: 100.0 - p.before,
        });
        let last = i
            .checked_sub(1)
            .and_then(|p| plies.get(p))
            .map(|p| LastMove {
                fen_before: &p.fen_before,
                uci: &p.uci,
            });
        let input = GradeInput {
            book: i < book_plies,
            before,
            after,
            played_best,
            second_best: second_eval.map(|e| mover_chance(color, e)),
            mate: MateFacts::from_evals(side_view(color, row.eval), played_eval),
            material: material_facts(&LineContext {
                fen_before: &ply.fen_before,
                played: &ply.uci,
                best_line: &row.pv,
                played_rest: &next.pv,
                last,
                plies: t.line_plies,
            }),
            previous,
        };
        let (grade, rule) = grade_move_with_rule(&input, t);
        graded.push(GradedMove {
            ply: ply_no,
            color,
            grade,
            rule,
            label: judged
                .iter()
                .find(|j| j.ply == ply_no)
                .and_then(|j| j.label),
            drop: loss,
            accuracy: if grade == Grade::Book {
                100.0
            } else {
                move_accuracy(loss)
            },
        });
        steps.push(Step { before, loss });
    }
    graded
}

/// `grade_game_with` with no second-best evals: no Great or Brilliant can appear.
pub fn grade_game(
    rows: &[PlyEval],
    plies: &[Ply],
    first: Color,
    t: &GradeThresholds,
) -> Vec<GradedMove> {
    grade_game_with(rows, plies, first, &[], t)
}

/// Both players' game accuracy.
pub fn accuracies(graded: &[GradedMove]) -> Accuracy {
    let of = |color: Color| {
        let scores: Vec<f64> = graded
            .iter()
            .filter(|g| g.color == color)
            .map(|g| g.accuracy)
            .collect();
        game_accuracy(&scores)
    };
    Accuracy {
        white: of(Color::White),
        black: of(Color::Black),
    }
}

/// How many moves of `color` got each grade, in `Grade::ALL` order.
pub fn grade_counts(graded: &[GradedMove], color: Color) -> [u32; 10] {
    let mut counts = [0; 10];
    for g in graded.iter().filter(|g| g.color == color) {
        // the derived discriminant is the position in `Grade::ALL` (a test pins that)
        if let Some(slot) = counts.get_mut(g.grade as usize) {
            *slot += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Fen, START_FEN};

    fn t() -> GradeThresholds {
        GradeThresholds::default()
    }

    /// A quiet move: 60 before, 60 after, not the engine's choice, nothing special.
    fn quiet() -> GradeInput {
        GradeInput {
            book: false,
            before: 60.0,
            after: 60.0,
            played_best: false,
            second_best: None,
            mate: MateFacts::default(),
            material: MaterialFacts::default(),
            previous: None,
        }
    }

    fn with_loss(loss: f64) -> GradeInput {
        GradeInput {
            after: 60.0 - loss,
            ..quiet()
        }
    }

    /// The grade and the rule behind it.
    fn rule_of(input: &GradeInput) -> (Grade, Rule) {
        grade_move_with_rule(input, &t())
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn material(behind: i32, own_lost: i32, since_gift: i32) -> MaterialFacts {
        MaterialFacts {
            balance_best: behind,
            balance_played: 0,
            own_lost,
            own_lost_since_gift: since_gift,
            ..MaterialFacts::default()
        }
    }

    // ---- the names and the defaults

    #[test]
    fn s10a_1_ten_grades_best_first_with_stable_names() {
        let names = [
            "brilliant",
            "great",
            "best",
            "excellent",
            "good",
            "book",
            "inaccuracy",
            "mistake",
            "miss",
            "blunder",
        ];
        assert_eq!(Grade::ALL.len(), 10);
        for (g, name) in Grade::ALL.iter().zip(names) {
            assert_eq!(serde_json::to_string(g).unwrap(), format!("\"{name}\""));
            assert_eq!(
                serde_json::from_str::<Grade>(&format!("\"{name}\"")).unwrap(),
                *g
            );
        }
        assert!(Grade::ALL.windows(2).all(|w| w[0] < w[1]), "best first");
        for (i, g) in Grade::ALL.iter().enumerate() {
            assert_eq!(*g as usize, i);
            assert_eq!(g.name(), names[i]);
        }
    }

    #[test]
    fn s10x_1_defaults_are_the_approved_numbers() {
        let d = t();
        // the puzzle labels keep their own numbers
        assert_eq!(
            (d.labels.inaccuracy, d.labels.mistake, d.labels.blunder),
            (10.0, 20.0, 30.0)
        );
        assert_eq!(
            (d.inaccuracy, d.mistake, d.blunder, d.excellent),
            (5.0, 10.0, 20.0, 2.0)
        );
        assert_eq!(
            (
                d.decided,
                d.decided_inaccuracy_material,
                d.decided_mistake_material
            ),
            (90.0, 3, 5)
        );
        assert_eq!(
            (
                d.short_mate,
                d.miss_mate_slower,
                d.miss_mate_after,
                d.long_mate_slower
            ),
            (3, 3, 50.0, 6)
        );
        assert_eq!((d.mate_excellent_short, d.mate_excellent_long), (1, 2));
        assert_eq!((d.gift_min, d.gift_share, d.gift_slack), (10.0, 0.5, 5.0));
        assert_eq!((d.miss_material, d.miss_loss), (3, 10.0));
        assert_eq!(
            (d.brilliant_material, d.brilliant_after_min, d.brilliant_gap),
            (2, 50.0, 5.0)
        );
        assert_eq!((d.great_gap, d.great_capture, d.line_plies), (10.0, 2, 8));
    }

    // ---- the loss bands, with every edge

    #[test]
    fn s10x_11_loss_bands_edge_by_edge() {
        for (loss, grade, rule) in [
            (-3.0, Grade::Excellent, Rule::Excellent),
            (0.0, Grade::Excellent, Rule::Excellent),
            (1.99, Grade::Excellent, Rule::Excellent),
            (2.0, Grade::Good, Rule::Good),
            (4.99, Grade::Good, Rule::Good),
            (5.0, Grade::Inaccuracy, Rule::Inaccuracy),
            (9.99, Grade::Inaccuracy, Rule::Inaccuracy),
            (10.0, Grade::Mistake, Rule::Mistake),
            (19.99, Grade::Mistake, Rule::Mistake),
            (20.0, Grade::Blunder, Rule::Blunder),
            (60.0, Grade::Blunder, Rule::Blunder),
        ] {
            assert_eq!(rule_of(&with_loss(loss)), (grade, rule), "loss {loss}");
        }
    }

    #[test]
    fn s10x_2_the_engines_own_move_is_best_whatever_the_second_search_says() {
        // a noisy second search says the move lost 40 points: the engine's move has loss 0
        let top = GradeInput {
            played_best: true,
            after: 20.0,
            ..quiet()
        };
        assert_eq!(rule_of(&top), (Grade::Best, Rule::BestMove));
    }

    #[test]
    fn s10x_4_a_book_ply_is_book_whatever_else_is_true() {
        let input = GradeInput {
            book: true,
            previous: Some(Previous {
                drop: 40.0,
                before_gift: 60.0,
            }),
            ..with_loss(50.0)
        };
        assert_eq!(rule_of(&input), (Grade::Book, Rule::Book));
        assert_eq!(
            rule_of(&GradeInput {
                book: true,
                ..quiet()
            })
            .0,
            Grade::Book
        );
    }

    // ---- Miss by mate

    fn mate(best: Option<u32>, played: Option<u32>) -> MateFacts {
        MateFacts {
            best_wins_in: best,
            played_wins_in: played,
            ..MateFacts::default()
        }
    }

    fn mate_move(best: u32, played: Option<u32>, after: f64) -> GradeInput {
        GradeInput {
            before: 100.0,
            after,
            mate: mate(Some(best), played),
            ..quiet()
        }
    }

    #[test]
    fn s10x_4_a_mate_in_one_not_played_is_a_miss() {
        // any other move: no mate any more, still winning
        assert_eq!(
            rule_of(&mate_move(1, None, 90.0)),
            (Grade::Miss, Rule::MissMate)
        );
        // a mate in 2 from before: the mate was lost by one move, still "not played"
        assert_eq!(
            rule_of(&mate_move(1, Some(2), 100.0)),
            (Grade::Miss, Rule::MissMate)
        );
        // the mate itself is Best
        assert_eq!(
            rule_of(&mate_move(1, Some(1), 100.0)),
            (Grade::Best, Rule::BestMate)
        );
    }

    #[test]
    fn s10x_4_a_mate_in_two_or_three_made_three_longer_or_lost_is_a_miss() {
        for best in [2, 3] {
            assert_eq!(
                rule_of(&mate_move(best, Some(best + 3), 100.0)),
                (Grade::Miss, Rule::MissMate),
                "mate in {best} made 3 longer"
            );
            assert_eq!(
                rule_of(&mate_move(best, None, 85.0)),
                (Grade::Miss, Rule::MissMate),
                "mate in {best} lost"
            );
            // two longer is not enough
            assert_eq!(
                rule_of(&mate_move(best, Some(best + 2), 100.0)),
                (Grade::Good, Rule::GoodMate)
            );
        }
        // lost, and the mover no longer has 50: a blunder, not a miss
        assert_eq!(
            rule_of(&mate_move(2, None, 49.0)),
            (Grade::Blunder, Rule::Blunder)
        );
        // a mate in 4 is not "short": lost with a big edge it is an Inaccuracy
        assert_eq!(
            rule_of(&mate_move(4, None, 98.0)),
            (Grade::Inaccuracy, Rule::InaccuracyMate)
        );
    }

    #[test]
    fn s10x_10_a_kept_mate_is_graded_by_how_much_longer_it_got() {
        // short mates: one longer is Excellent, two is Good
        assert_eq!(
            rule_of(&mate_move(3, Some(4), 100.0)),
            (Grade::Excellent, Rule::ExcellentMate)
        );
        assert_eq!(
            rule_of(&mate_move(3, Some(3), 100.0)),
            (Grade::Best, Rule::BestMate)
        );
        // longer mates: two longer is still Excellent, three Good, six an Inaccuracy
        assert_eq!(
            rule_of(&mate_move(5, Some(7), 100.0)),
            (Grade::Excellent, Rule::ExcellentMate)
        );
        assert_eq!(
            rule_of(&mate_move(5, Some(8), 100.0)),
            (Grade::Good, Rule::GoodMate)
        );
        assert_eq!(
            rule_of(&mate_move(5, Some(10), 100.0)),
            (Grade::Good, Rule::GoodMate)
        );
        assert_eq!(
            rule_of(&mate_move(5, Some(11), 100.0)),
            (Grade::Inaccuracy, Rule::InaccuracyMate)
        );
    }

    #[test]
    fn s10x_10_the_side_being_mated_is_best_with_the_longest_defence() {
        let defend = |best, played| GradeInput {
            before: 0.0,
            after: 0.0,
            mate: MateFacts {
                best_mated_in: Some(best),
                played_mated_in: played,
                ..MateFacts::default()
            },
            ..quiet()
        };
        assert_eq!(
            rule_of(&defend(5, Some(5))),
            (Grade::Best, Rule::BestDefence)
        );
        assert_eq!(
            rule_of(&defend(5, Some(6))),
            (Grade::Best, Rule::BestDefence)
        );
        assert_eq!(rule_of(&defend(5, None)), (Grade::Best, Rule::BestDefence));
        // a defence one shorter (two for a long mate) is Excellent, then Good
        assert_eq!(
            rule_of(&defend(5, Some(3))),
            (Grade::Excellent, Rule::ExcellentMate)
        );
        assert_eq!(rule_of(&defend(5, Some(2))), (Grade::Good, Rule::GoodMate));
        assert_eq!(
            rule_of(&defend(3, Some(2))),
            (Grade::Excellent, Rule::ExcellentMate)
        );
        assert_eq!(rule_of(&defend(3, Some(1))), (Grade::Good, Rule::GoodMate));
    }

    // ---- Miss by gift and by material

    fn after_gift(drop: f64, before_gift: f64) -> Option<Previous> {
        Some(Previous { drop, before_gift })
    }

    #[test]
    fn s10x_5_a_gift_handed_back_is_a_miss() {
        // he stood at 60, the opponent's slip took him to 90 (a gift of 30), he plays to 58
        let miss = GradeInput {
            before: 90.0,
            after: 58.0,
            previous: after_gift(30.0, 60.0),
            ..quiet()
        };
        assert_eq!(rule_of(&miss), (Grade::Miss, Rule::MissGift));
        // ends more than 5 below where he stood before the gift: a Blunder, not a Miss
        let lower = GradeInput {
            after: 54.9,
            ..miss
        };
        assert_eq!(rule_of(&lower), (Grade::Blunder, Rule::Blunder));
        // gives back less than half of the gift: an ordinary Mistake
        let small = GradeInput {
            before: 90.0,
            after: 78.0,
            previous: after_gift(30.0, 60.0),
            ..quiet()
        };
        assert_eq!(rule_of(&small), (Grade::Mistake, Rule::Mistake));
        // the gift itself was under 10: no Miss
        let tiny = GradeInput {
            before: 70.0,
            after: 50.0,
            previous: after_gift(9.9, 60.0),
            ..quiet()
        };
        assert_eq!(rule_of(&tiny), (Grade::Blunder, Rule::Blunder));
    }

    #[test]
    fn s10x_6_a_material_win_not_taken_is_a_miss_when_nothing_of_his_own_was_lost() {
        let miss = GradeInput {
            material: material(3, 0, 0),
            ..with_loss(10.0)
        };
        assert_eq!(rule_of(&miss), (Grade::Miss, Rule::MissMaterial));
        // loss 9.99 is not enough
        let small = GradeInput {
            material: material(3, 0, 0),
            ..with_loss(9.99)
        };
        assert_eq!(rule_of(&small), (Grade::Inaccuracy, Rule::Inaccuracy));
        // the best line wins only 2 more
        let less = GradeInput {
            material: material(2, 0, 0),
            ..with_loss(10.0)
        };
        assert_eq!(rule_of(&less), (Grade::Mistake, Rule::Mistake));
        // he lost a piece of his own since the opponent's last move: a Mistake
        let lost = GradeInput {
            material: material(3, 1, 1),
            ..with_loss(10.0)
        };
        assert_eq!(rule_of(&lost), (Grade::Mistake, Rule::Mistake));
        // a decided position is graded by material below, not by this rule
        let decided = GradeInput {
            before: 95.0,
            after: 85.0,
            material: material(3, 0, 0),
            ..quiet()
        };
        assert_eq!(rule_of(&decided).0, Grade::Mistake);
    }

    #[test]
    fn s10x_7_a_miss_comes_before_a_blunder_and_after_book() {
        // a mate in 1 missed while still winning is a Miss even though it lost 10 points
        assert_eq!(rule_of(&mate_move(1, None, 90.0)).0, Grade::Miss);
    }

    // ---- decided positions

    fn decided(before: f64, behind: i32, own_lost: i32) -> GradeInput {
        GradeInput {
            before,
            after: before,
            material: material(behind, own_lost, own_lost),
            ..quiet()
        }
    }

    #[test]
    fn s10x_7_in_a_decided_position_material_decides() {
        for before in [90.0, 99.0, 10.0, 1.0] {
            assert_eq!(
                rule_of(&decided(before, 5, 1)),
                (Grade::Mistake, Rule::MistakeMaterial),
                "before {before}"
            );
            // 5 behind but nothing of his own given away: the win not taken
            assert_eq!(
                rule_of(&decided(before, 5, 0)),
                (Grade::Inaccuracy, Rule::InaccuracyMaterial)
            );
            assert_eq!(
                rule_of(&decided(before, 3, 1)),
                (Grade::Inaccuracy, Rule::InaccuracyMaterial)
            );
            assert_eq!(rule_of(&decided(before, 2, 1)).0, Grade::Excellent);
        }
        // 89.9 is not decided, so material alone changes nothing
        assert_eq!(rule_of(&decided(89.9, 5, 1)).0, Grade::Excellent);
        assert_eq!(rule_of(&decided(10.1, 5, 1)).0, Grade::Excellent);
    }

    #[test]
    fn s10x_7_a_kept_mate_or_a_held_defence_is_not_judged_by_material() {
        // a rook sacrificed on the way to a mate one move slower: Excellent, not a Mistake
        let sacrifice = GradeInput {
            material: material(5, 5, 5),
            ..mate_move(4, Some(5), 100.0)
        };
        assert_eq!(rule_of(&sacrifice), (Grade::Excellent, Rule::ExcellentMate));
        // the side being mated gives up a piece but holds out as long as the best defence
        let defence = GradeInput {
            before: 0.0,
            after: 0.0,
            mate: MateFacts {
                best_mated_in: Some(5),
                played_mated_in: Some(5),
                ..MateFacts::default()
            },
            material: material(5, 5, 5),
            ..quiet()
        };
        assert_eq!(rule_of(&defence), (Grade::Best, Rule::BestDefence));
        // the mate lost, material given away, still winning: material decides again
        let lost = GradeInput {
            material: material(5, 5, 5),
            ..mate_move(5, None, 92.0)
        };
        assert_eq!(rule_of(&lost), (Grade::Mistake, Rule::MistakeMaterial));
    }

    // ---- Brilliant and Great

    fn top(gap: f64, en_prise: i32, after: f64) -> GradeInput {
        GradeInput {
            played_best: true,
            before: 60.0,
            after,
            second_best: Some(60.0 - gap),
            material: MaterialFacts {
                en_prise,
                ..MaterialFacts::default()
            },
            ..quiet()
        }
    }

    #[test]
    fn s10x_8_brilliant_at_each_edge() {
        assert_eq!(
            rule_of(&top(5.0, 2, 50.0)),
            (Grade::Brilliant, Rule::Brilliant)
        );
        assert_eq!(rule_of(&top(4.99, 2, 50.0)).0, Grade::Best, "runner-up gap");
        assert_eq!(
            rule_of(&top(5.0, 1, 50.0)).0,
            Grade::Best,
            "material at risk"
        );
        assert_eq!(rule_of(&top(5.0, 2, 49.99)).0, Grade::Best, "chance after");
        // a big gap and a hanging piece: Brilliant before Great
        assert_eq!(rule_of(&top(40.0, 9, 80.0)).0, Grade::Brilliant);
        // no runner-up recorded: nobody can tell
        let none = GradeInput {
            second_best: None,
            ..top(40.0, 9, 80.0)
        };
        assert_eq!(rule_of(&none).0, Grade::Best);
    }

    #[test]
    fn s10x_8_a_trade_is_not_a_sacrifice() {
        // the move takes a knight and a pawn can take its piece back: 3 left to take, 3 taken
        let mut trade = top(40.0, 3, 80.0);
        trade.material.captured = 3;
        assert_eq!(rule_of(&trade).0, Grade::Great);
        // the same exposure after a move that took only a pawn is a real sacrifice
        trade.material.captured = 1;
        assert_eq!(rule_of(&trade), (Grade::Brilliant, Rule::Brilliant));
    }

    #[test]
    fn s10x_9_great_is_the_only_good_move_but_not_a_recapture_or_a_free_piece() {
        assert_eq!(rule_of(&top(10.0, 0, 60.0)), (Grade::Great, Rule::Great));
        assert_eq!(rule_of(&top(9.99, 0, 60.0)).0, Grade::Best);
        // a recapture is Best
        let mut recapture = top(30.0, 0, 60.0);
        recapture.material.recapture = true;
        assert_eq!(rule_of(&recapture), (Grade::Best, Rule::BestMove));
        // taking a hanging piece (the capture wins 2 or more by static exchange) is Best
        let mut free = top(30.0, 0, 60.0);
        free.material.capture_gain = 2;
        assert_eq!(rule_of(&free).0, Grade::Best);
        free.material.capture_gain = 1;
        assert_eq!(rule_of(&free).0, Grade::Great);
    }

    // ---- mate facts from scores

    #[test]
    fn s10x_3_a_mate_after_the_move_reads_as_a_mate_counted_from_before() {
        // the opponent is mated in 2 more moves: the mover mates in 3 from before
        assert_eq!(from_before(Eval::Mate(-2), false), Eval::Mate(3));
        // the move itself gives mate: in 1, whatever the stored score says
        assert_eq!(from_before(Eval::Mate(0), true), Eval::Mate(1));
        assert_eq!(from_before(Eval::Mate(1), true), Eval::Mate(1));
        // the opponent mates in 4: the mover is mated in 4
        assert_eq!(from_before(Eval::Mate(4), false), Eval::Mate(-4));
        assert_eq!(from_before(Eval::Cp(120), false), Eval::Cp(-120));
        let facts = MateFacts::from_evals(Eval::Mate(3), Eval::Cp(900));
        assert_eq!(facts.best_wins_in, Some(3));
        assert_eq!(facts.played_wins_in, None);
        let facts = MateFacts::from_evals(Eval::Mate(-6), Eval::Mate(-4));
        assert_eq!(
            (facts.best_mated_in, facts.played_mated_in),
            (Some(6), Some(4))
        );
    }

    // ---- accuracy

    #[test]
    fn s10a_13_move_accuracy_matches_values_computed_in_python() {
        // expected values: 103.1668 * math.exp(-0.04354 * d) - 3.1669, clamped to 0..100
        for (drop, want) in [
            (1.0, 95.60440189029825),
            (2.0, 91.3961772409771),
            (5.0, 79.81704006344074),
            (10.0, 63.582619307109724),
            (20.0, 40.020427005686074),
            (30.0, 24.775551619983403),
            (50.0, 8.530271914344398),
        ] {
            assert!(near(move_accuracy(drop), want));
        }
    }

    #[test]
    fn s10a_13_accuracy_is_100_at_no_loss_and_never_leaves_0_to_100() {
        assert_eq!(move_accuracy(0.0), 100.0);
        assert_eq!(move_accuracy(-12.0), 100.0);
        assert_eq!(move_accuracy(100.0), 0.0, "clamped at the bottom");
        assert_eq!(move_accuracy(1000.0), 0.0);
        assert!(move_accuracy(0.0001) < 100.0);
    }

    #[test]
    fn s10a_14_game_accuracy_averages_the_arithmetic_and_harmonic_means() {
        assert_eq!(game_accuracy(&[]), None);
        assert!(near(game_accuracy(&[100.0, 100.0]).unwrap(), 100.0));
        // mean 75, harmonic mean 66.67: 70.83
        assert!(near(
            game_accuracy(&[50.0, 100.0]).unwrap(),
            70.833_333_333_333_34
        ));
        assert!(near(
            game_accuracy(&[90.0, 80.0, 100.0]).unwrap(),
            89.628_099_173_553_71
        ));
        // a zero makes the harmonic mean zero: (50 + 0) / 2
        assert!(near(game_accuracy(&[0.0, 100.0]).unwrap(), 25.0));
        assert!(near(game_accuracy(&[0.0]).unwrap(), 0.0));
    }

    // ---- whole games, with real positions

    fn ply(fen_before: &str, uci: &str) -> Ply {
        Ply {
            san: uci.into(),
            uci: uci.into(),
            fen_before: Fen(fen_before.into()),
            clock_ms: None,
        }
    }

    /// A game from the start position.
    fn game(moves: &[&str]) -> Vec<Ply> {
        let mut fen = Fen(START_FEN.into());
        let mut out = Vec::new();
        for m in moves {
            out.push(ply(&fen.0, m));
            fen = fen.after_uci(m).unwrap();
        }
        out
    }

    fn row(ply: u32, eval: Eval, best: Option<&str>) -> PlyEval {
        PlyEval {
            best_uci: best.map(str::to_owned),
            ..PlyEval::bare(ply, eval)
        }
    }

    #[test]
    fn s10a_15_both_sides_get_a_grade_on_every_ply() {
        // 1. a4 h5 2. a5 h4 3. a6 h3: only the first move is in the book (Ware Opening)
        let plies = game(&["a2a4", "h7h5", "a4a5", "h5h4", "a5a6", "h4h3"]);
        assert_eq!(openings::detect(&plies).map(|(_, n)| n), Some(1));
        let rows = vec![
            row(0, Eval::Cp(0), Some("e2e4")),
            row(1, Eval::Cp(0), Some("e7e5")),
            row(2, Eval::Cp(0), Some("e2e4")),
            row(3, Eval::Cp(-400), Some("e7e5")), // White's second move gave up four pawns' worth
            row(4, Eval::Cp(-400), Some("e2e4")),
            row(5, Eval::Cp(-400), Some("e7e5")),
            row(6, Eval::Cp(-400), None),
        ];
        let graded = grade_game(&rows, &plies, Color::White, &t());
        assert_eq!(graded.len(), 6);
        assert_eq!(
            graded.iter().map(|g| g.ply).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5]
        );
        assert_eq!(graded[0].color, Color::White);
        assert_eq!(graded[1].color, Color::Black);
        assert_eq!(graded[0].grade, Grade::Book);
        assert_eq!(graded[0].rule, Rule::Book);
        // 0.5 -> 0.0 for White: a Blunder; with 1.a4 in the book the next moves are Good or worse
        assert_eq!(graded[2].grade, Grade::Blunder, "White gave up the game");
        assert_eq!(graded[2].rule, Rule::Blunder);
        // Black's next move changed nothing: Excellent (not the engine's move), full marks
        assert_eq!(graded[3].grade, Grade::Excellent);
        assert!(near(graded[3].accuracy, 100.0));
        assert!(graded[2].accuracy < 30.0);
        // nobody gets Great or Brilliant without second-best evals
        assert!(
            graded
                .iter()
                .all(|g| g.grade != Grade::Great && g.grade != Grade::Brilliant)
        );
        assert!(graded.iter().all(|g| (0.0..=100.0).contains(&g.accuracy)));
    }

    #[test]
    fn s10a_15_unfinished_analysis_grades_nothing() {
        let plies = game(&["a2a4", "h7h5"]);
        let rows = vec![row(0, Eval::Cp(0), None), row(1, Eval::Cp(0), None)]; // one eval short
        assert!(grade_game(&rows, &plies, Color::White, &t()).is_empty());
        assert!(grade_game(&[], &[], Color::White, &t()).is_empty());
    }

    /// White to move and mates in 1 with Qxf7# (the Scholar's mate position).
    const SCHOLAR: &str = "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 0 4";

    fn scholar(played: &str, after: Eval) -> Vec<GradedMove> {
        let plies = vec![ply(SCHOLAR, played)];
        let mut first = row(0, Eval::Mate(1), Some("h5f7"));
        first.pv = vec!["h5f7".into()];
        let rows = vec![first, row(1, after, None)];
        grade_game(&rows, &plies, Color::White, &t())
    }

    #[test]
    fn s10x_4_a_missed_mate_in_one_in_a_real_position_is_a_miss() {
        // Qh4 instead: White still stands far better (+800 in White's view)
        let graded = scholar("h5h4", Eval::Cp(800));
        assert_eq!(graded[0].grade, Grade::Miss);
        assert_eq!(graded[0].rule, Rule::MissMate);
        // the label underneath is untouched by the new rules
        assert_eq!(graded[0].label, None);
    }

    #[test]
    fn s10x_4_the_mate_itself_is_best_and_black_mating_works_too() {
        // Qxf7#: the stored score of the final position is Mate(1) in White's view (Black mated)
        let graded = scholar("h5f7", Eval::Mate(1));
        assert_eq!(graded[0].grade, Grade::Best);
        assert_eq!(graded[0].rule, Rule::BestMove);
        // the same mate, but the engine's first choice was another mate in 1 and the played
        // move is a different mating move: Best by the mate rule
        let plies = vec![ply(SCHOLAR, "h5f7")];
        let mut first = row(0, Eval::Mate(1), Some("c4f7"));
        first.pv = vec!["c4f7".into()];
        let rows = vec![first, row(1, Eval::Mate(1), None)];
        let graded = grade_game(&rows, &plies, Color::White, &t());
        assert_eq!(graded[0].grade, Grade::Best);
        assert_eq!(graded[0].rule, Rule::BestMate);
    }

    #[test]
    fn s10x_12_a_runner_up_move_is_scored_from_the_same_search_as_the_best_move() {
        // the best move is +100 cp, the runner-up -50; the next position's own search says +200
        // (noise between two searches). The grade follows the same search: a 13.7 point loss
        let plies = game(&["e2e4"]);
        let mut first = row(0, Eval::Cp(100), Some("d2d4"));
        first.second_best_uci = Some("e2e4".into());
        let rows = vec![first, row(1, Eval::Cp(200), None)];
        let seconds = vec![Some(Eval::Cp(-50)), None];
        let graded = grade_game_with(&rows, &plies, Color::White, &seconds, &t());
        // 1. e4 is in the book, so use a position outside it: the same test on a plain move
        assert_eq!(graded[0].grade, Grade::Book);
        let plies = vec![ply("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1", "e2e3")];
        let mut first = row(0, Eval::Cp(100), Some("e2e4"));
        first.second_best_uci = Some("e2e3".into());
        let rows = vec![first, row(1, Eval::Cp(200), None)];
        let graded = grade_game_with(&rows, &plies, Color::White, &seconds, &t());
        assert_eq!(graded[0].grade, Grade::Mistake);
        assert!(near(
            graded[0].drop,
            crate::winchance::win_chance_cp(100.0) - crate::winchance::win_chance_cp(-50.0)
        ));
        // without a stored runner-up score the next position's search decides: a gain
        let graded = grade_game(&rows, &plies, Color::White, &t());
        assert_eq!(graded[0].grade, Grade::Excellent);
    }

    // ---- results

    #[test]
    fn s10a_17_counts_and_accuracies_per_colour() {
        let g = |ply, color, grade, accuracy| GradedMove {
            ply,
            color,
            grade,
            rule: Rule::Good,
            label: None,
            drop: 0.0,
            accuracy,
        };
        let graded = [
            g(0, Color::White, Grade::Best, 100.0),
            g(1, Color::Black, Grade::Good, 50.0),
            g(2, Color::White, Grade::Best, 100.0),
            g(3, Color::Black, Grade::Blunder, 0.0),
            g(4, Color::White, Grade::Blunder, 0.0),
        ];
        let w = grade_counts(&graded, Color::White);
        assert_eq!(w, [0, 0, 2, 0, 0, 0, 0, 0, 0, 1]);
        let b = grade_counts(&graded, Color::Black);
        assert_eq!(b, [0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
        let a = accuracies(&graded);
        assert!(near(a.white.unwrap(), (200.0 / 3.0 + 0.0) / 2.0));
        assert!(near(a.black.unwrap(), 12.5));
        assert_eq!(
            accuracies(&[]),
            Accuracy {
                white: None,
                black: None
            }
        );
        assert_eq!(accuracies(&graded[..1]).black, None);
    }

    #[test]
    fn s10x_mutants_mate_facts_read_each_direction_from_the_right_scores() {
        let f = MateFacts::from_evals(Eval::Mate(3), Eval::Mate(5));
        assert_eq!((f.best_wins_in, f.played_wins_in), (Some(3), Some(5)));
        assert_eq!((f.best_mated_in, f.played_mated_in), (None, None));
        let f = MateFacts::from_evals(Eval::Mate(0), Eval::Mate(-4));
        assert_eq!((f.best_wins_in, f.played_wins_in), (None, None));
        assert_eq!((f.best_mated_in, f.played_mated_in), (Some(1), Some(4)));
        let f = MateFacts::from_evals(Eval::Cp(300), Eval::Cp(-300));
        assert_eq!(f, MateFacts::default());
    }

    #[test]
    fn s10x_mutants_from_before_turns_the_opponents_score_into_the_movers() {
        // the move itself mates
        assert_eq!(from_before(Eval::Mate(0), true), Eval::Mate(1));
        // the opponent is already mated and the move did not mate (a stored Mate(0)): mate in 1 for the mover
        assert_eq!(from_before(Eval::Mate(0), false), Eval::Mate(1));
        // a mate the opponent suffers in k is a mate in k + 1 for the mover, a mate it gives is one against the mover
        assert_eq!(from_before(Eval::Mate(-2), false), Eval::Mate(3));
        assert_eq!(from_before(Eval::Mate(4), false), Eval::Mate(-4));
        assert_eq!(from_before(Eval::Cp(120), false), Eval::Cp(-120));
    }

    #[test]
    fn s10x_mutants_a_gift_is_only_given_back_if_he_ends_near_where_he_stood_before_it() {
        use crate::model::{Fen, Ply, PlyEval};
        // a position that is not the start one, so no ply is a book move
        let start = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPP1PPPP/RNBQKBNR w KQkq - 0 1".into());
        let after_a3 = start.after_uci("b1c3").unwrap();
        let plies = vec![
            Ply {
                san: "a3".into(),
                uci: "a2a3".into(),
                fen_before: start,
                clock_ms: None,
            },
            Ply {
                san: "e5".into(),
                uci: "e7e5".into(),
                fen_before: after_a3,
                clock_ms: None,
            },
        ];
        // white stood at 60%, gave 35 points away (25%); black, at 75%, throws 45 of them back (30%)
        let mut rows: Vec<PlyEval> = [110, -298, 230]
            .iter()
            .enumerate()
            .map(|(i, cp)| PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp)))
            .collect();
        rows[0].best_uci = Some("e2e4".into());
        rows[1].best_uci = Some("c7c5".into());
        let graded = grade_game_with(&rows, &plies, Color::White, &[None, None, None], &t());
        assert_eq!(graded[0].grade, Grade::Blunder, "white's 35-point drop");
        // black ends at 30%, far below the 40% white stood at before the gift: not a Miss that gave the gift back
        assert_eq!(
            (graded[1].grade, graded[1].rule),
            (Grade::Blunder, Rule::Blunder)
        );
        // ending at 45% (inside the slack of that 40%) is the Miss
        rows[2] = PlyEval::bare(2, Eval::Cp(-70));
        let near = grade_game_with(&rows, &plies, Color::White, &[None, None, None], &t());
        assert_eq!((near[1].grade, near[1].rule), (Grade::Miss, Rule::MissGift));
    }
}
