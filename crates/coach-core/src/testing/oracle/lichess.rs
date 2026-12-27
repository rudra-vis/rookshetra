//! Lichess's own computer analysis as a reference. The formulas are its source, read at these
//! commits: lila ba1e02f6d875648ff4f6cbc9e38c9327e4484d0c (`AccuracyPercent.scala`,
//! `Advice.scala`), scalachess 176d2f70958dd1caa3d9f5bc3bade71b7ebfd311 (`eval.scala`,
//! `WinPercent`) and scalalib 68c51f9e0c78848cdb0209a7de1dab8c6f66a885 (`Maths.scala`). Where the
//! app has the same piece (the win-chance curve, the accuracy curve) the app's function is
//! called, with Lichess's settings switched on around it.

use super::fixtures::{Judgment, LichessGame};
use super::report::Check;
use crate::analysis::{self, AnalysisError};
use crate::error::EngineError;
use crate::fakes::FakeStore;
use crate::grades::{Grade, GradedMove, Rule, accuracies, grade_game_with, move_accuracy};

use crate::model::{
    Color, Eval, GameResult, Limits, Ply, PlyEval, SourceName, StoredGame, Strength, TimeControl,
    UserId,
};
use crate::ports::{Engine, Store};
use crate::winchance::{GradeThresholds, Thresholds, grade_chance, win_chance_cp};

/// The score Lichess gives the start position.
const START_CP: i32 = 15;
/// Lichess's cap on a score before its win chance: 10 pawns.
const CEILING: i32 = 1000;
/// Half of a rounding step plus the entry's 0.1: Lichess exports accuracy as a whole number.
pub const ACCURACY_TOLERANCE: f64 = 0.6;
/// Lichess's judgment bands (0.3, 0.2 and 0.1 of its -1 to 1 chances) in our 0 to 100 points,
/// largest first. Unlike the app's puzzle labels it has no mute for decided games, so the app's
/// label function is not used here.
const BANDS: [(f64, Judgment); 3] = [
    (15.0, Judgment::Blunder),
    (10.0, Judgment::Mistake),
    (5.0, Judgment::Inaccuracy),
];

/// A score from White's side as Lichess's accuracy reads it: capped, and a mate as the cap. A
/// checkmate on the board after ply `ply` (0 based) counts for the side that moved.
fn capped(eval: Eval, ply: usize) -> i32 {
    match eval {
        Eval::Cp(cp) => cp.clamp(-CEILING, CEILING),
        Eval::Mate(n) if n > 0 => CEILING,
        Eval::Mate(0) if ply.is_multiple_of(2) => CEILING,
        Eval::Mate(_) => -CEILING,
    }
}

/// One move's accuracy with Lichess's +1 bonus switched on around the app's curve.
fn accuracy_with_bonus(before: f64, after: f64) -> f64 {
    if after >= before {
        return 100.0;
    }
    (move_accuracy(before - after) + 1.0).clamp(0.0, 100.0)
}

fn standard_deviation(values: &[f64]) -> f64 {
    let n = values.len().max(1) as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

/// Lichess's game accuracy of White and Black from the scores after each move (White's view),
/// the first move White's: volatility-weighted mean and harmonic mean, halved.
pub fn game_accuracy(scores: &[Eval]) -> Option<(f64, f64)> {
    let wins: Vec<f64> = std::iter::once(START_CP)
        .chain(scores.iter().enumerate().map(|(i, e)| capped(*e, i)))
        .map(|cp| win_chance_cp(f64::from(cp)))
        .collect();
    let window = (scores.len() / 10).clamp(2, 8);
    let first = wins.get(..window.min(wins.len()))?;
    let lead = window.min(wins.len()).saturating_sub(2);
    let mut windows: Vec<&[f64]> = vec![first; lead];
    if wins.len() <= window {
        windows.push(&wins);
    } else {
        windows.extend(wins.windows(window));
    }
    let weights = windows
        .iter()
        .map(|w| standard_deviation(w).clamp(0.5, 12.0));
    let mut sides: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
    for (i, (pair, weight)) in wins.windows(2).zip(weights).enumerate() {
        let [before, after] = pair else { continue };
        let (side, mine_before, mine_after) = if i % 2 == 0 {
            (0, *before, *after)
        } else {
            (1, 100.0 - *before, 100.0 - *after)
        };
        if let Some(list) = sides.get_mut(side) {
            list.push((accuracy_with_bonus(mine_before, mine_after), weight));
        }
    }
    let of = |list: &[(f64, f64)]| {
        let weight: f64 = list.iter().map(|(_, w)| w).sum();
        if list.is_empty() || weight == 0.0 {
            return None;
        }
        let weighted = list.iter().map(|(a, w)| a * w).sum::<f64>() / weight;
        let harmonic = list.len() as f64 / list.iter().map(|(a, _)| 1.0 / a.max(1.0)).sum::<f64>();
        Some((weighted + harmonic) / 2.0)
    };
    Some((of(&sides[0])?, of(&sides[1])?))
}

/// Every score of a game, when Lichess analysed every move.
fn all_scores(game: &LichessGame) -> Option<Vec<Eval>> {
    if game.analysis.len() != game.sans.len() {
        return None;
    }
    game.analysis.iter().map(|p| p.eval).collect()
}

/// Our rebuilding of Lichess's accuracy, from its own scores.
pub fn accuracy_check(games: &[LichessGame]) -> Check {
    let mut check = Check::new(
        "lichess-accuracy",
        "Accuracy: rebuilt from Lichess's scores with its settings, against its own number",
        "every player within 0.6 (it exports whole numbers)",
        Some(1.0),
    );
    let (mut rounded, mut largest) = (0, 0.0_f64);
    for game in games {
        let Some((white, black)) = all_scores(game).and_then(|s| game_accuracy(&s)) else {
            check.skip("Lichess did not score every move");
            continue;
        };
        for (side, ours, theirs) in [
            ("White", white, game.accuracy.0),
            ("Black", black, game.accuracy.1),
        ] {
            let gap = (ours - f64::from(theirs)).abs();
            largest = largest.max(gap);
            rounded += usize::from((ours.round() - f64::from(theirs)).abs() < 0.5);
            check.count(gap <= ACCURACY_TOLERANCE, || {
                format!(
                    "game {} {side}: rebuilt {ours:.2}, Lichess {theirs}",
                    game.id
                )
            });
        }
    }
    check.notes.push(format!(
        "equal after rounding: {rounded} of {}; largest difference {largest:.2}",
        check.total
    ));
    check
}

/// A score from the mover's side.
fn side(eval: Eval, white_moved: bool) -> Eval {
    if white_moved { eval } else { eval.flip() }
}

/// Lichess's judgment of a move from the scores before and after it (White's view), by its own
/// rules: the win-chance bands for two ordinary scores, its mate rules otherwise.
fn judge(before: Eval, after: Eval, ply: usize) -> Option<Judgment> {
    let white = ply.is_multiple_of(2);
    if let (Eval::Cp(a), Eval::Cp(b)) = (before, after) {
        // Lichess judges from the uncapped scores
        let chance = |cp: i32| {
            let white_view = win_chance_cp(f64::from(cp));
            if white {
                white_view
            } else {
                100.0 - white_view
            }
        };
        let lost = chance(a) - chance(b);
        return BANDS
            .iter()
            .find(|(band, _)| lost >= *band)
            .map(|(_, judgment)| *judgment);
    }
    // a checkmate on the board: the mover gave it
    let after = if after == Eval::Mate(0) {
        return None;
    } else {
        side(after, white)
    };
    let before = side(before, white);
    let cp = |e: Eval| match e {
        Eval::Cp(cp) => cp,
        Eval::Mate(_) => 0,
    };
    let by = |value: i32| {
        if value > 999 {
            Judgment::Inaccuracy
        } else if value > 700 {
            Judgment::Mistake
        } else {
            Judgment::Blunder
        }
    };
    match (before, after) {
        // a mate against the mover appears: judged by how bad it already was
        (Eval::Cp(_), Eval::Mate(n)) if n < 0 => Some(by(-cp(before))),
        // the mover's mate is lost: judged by what is left
        (Eval::Mate(p), Eval::Cp(_)) if p > 0 => Some(by(cp(after))),
        (Eval::Mate(p), Eval::Mate(n)) if p > 0 && n < 0 => Some(Judgment::Blunder),
        _ => None,
    }
}

/// Every move Lichess judged, judged again from its scores.
pub fn judgment_check(games: &[LichessGame]) -> Check {
    let mut check = Check::new(
        "lichess-judgments",
        "Win chance: Lichess's Inaccuracy, Mistake and Blunder rebuilt from its scores with the app's win-chance curve",
        "every judged move equal",
        Some(1.0),
    );
    for game in games {
        let mut before = Some(Eval::Cp(START_CP));
        for (ply, move_) in game.analysis.iter().enumerate() {
            let previous = before;
            before = move_.eval;
            let (Some(a), Some(b)) = (previous, move_.eval) else {
                check.skip("no score before or after the move");
                continue;
            };
            if !move_.variation {
                check.skip("Lichess offered no better line, so it judges nothing");
                continue;
            }
            let ours = judge(a, b, ply);
            check.count(ours == move_.judgment, || {
                format!(
                    "game {} ply {ply}: {a:?} to {b:?}: rebuilt {ours:?}, Lichess {:?}",
                    game.id, move_.judgment
                )
            });
        }
    }
    check
}

/// The stored form of a public game, for the app's own analysis.
fn stored(game: &LichessGame, plies: Vec<Ply>) -> StoredGame {
    StoredGame {
        user: UserId("oracle".to_owned()),
        source: SourceName::Lichess,
        source_id: game.id.clone(),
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
        plies,
    }
}

/// A game analysed by the app's own pipeline (`analysis::analyse_game`) at `depth`.
pub struct Analysed {
    pub plies: Vec<Ply>,
    pub rows: Vec<PlyEval>,
}

pub async fn analyse<E: Engine>(
    engine: &E,
    game: &LichessGame,
    depth: u8,
) -> Result<Analysed, AnalysisError> {
    let plies = game
        .plies()
        .ok_or_else(|| AnalysisError::BadGame(format!("game {} does not replay", game.id)))?;
    let store = FakeStore::default();
    let record = stored(game, plies.clone());
    let saved = store.save_game(&record).await?;
    analysis::analyse_game(
        engine,
        &store,
        &record.user,
        saved.id,
        &analysis::Options {
            depth,
            thresholds: Thresholds::default(),
        },
        &|_| {},
    )
    .await?;
    Ok(Analysed {
        rows: store.ply_evals(saved.id).await?,
        plies,
    })
}

/// The rows the app would hold if Lichess's scores were its engine's: scores only, no lines.
pub fn lichess_rows(game: &LichessGame) -> Option<Analysed> {
    let plies = game.plies()?;
    let scores = all_scores(game)?;
    if scores.len() != plies.len() {
        return None;
    }
    let rows = std::iter::once(Eval::Cp(START_CP))
        .chain(scores.iter().enumerate().map(|(i, e)| match e {
            // the app stores a checkmate on the board from White's view
            Eval::Mate(0) if i.is_multiple_of(2) => Eval::Mate(1),
            other => *other,
        }))
        .enumerate()
        .map(|(i, e)| PlyEval::bare(u32::try_from(i).unwrap_or(u32::MAX), e))
        .collect();
    Some(Analysed { plies, rows })
}

/// The app's grades of a game: the call its analysis and its review screen make.
pub fn app_grades(analysed: &Analysed) -> Vec<GradedMove> {
    let seconds: Vec<Option<Eval>> = analysed.rows.iter().map(|r| r.second).collect();
    grade_game_with(
        &analysed.rows,
        &analysed.plies,
        Color::White,
        &seconds,
        &GradeThresholds::default(),
    )
}

/// The app's move facts of a game (Step 10an), from the same grades: the stored reasons the
/// cards say (Step 10av).
pub fn app_facts(
    game: &LichessGame,
    analysed: &Analysed,
    graded: &[GradedMove],
) -> Option<Vec<crate::movefacts::MoveFacts>> {
    let record = stored(game, analysed.plies.clone());
    crate::movefacts::facts_graded(&analysed.rows, &record, graded)
}

/// How far the app's real accuracy (its own settings) is from Lichess's number. Reported.
pub fn accuracy_gap(
    id: &'static str,
    title: &str,
    games: &[(&LichessGame, Vec<GradedMove>)],
) -> Check {
    let mut check = Check::new(id, title, "", None);
    let mut gaps = Vec::new();
    for (game, graded) in games {
        let ours = accuracies(graded);
        for (side, ours, theirs) in [
            ("White", ours.white, game.accuracy.0),
            ("Black", ours.black, game.accuracy.1),
        ] {
            let Some(ours) = ours else {
                check.skip("no graded move");
                continue;
            };
            let gap = ours - f64::from(theirs);
            gaps.push(gap);
            check.count(gap.abs() <= 5.0, || {
                format!("game {} {side}: app {ours:.1}, Lichess {theirs}", game.id)
            });
        }
    }
    let mut size: Vec<f64> = gaps.iter().map(|g| g.abs()).collect();
    size.sort_by(f64::total_cmp);
    if let (Some(median), Some(largest)) = (size.get(size.len() / 2), size.last()) {
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        check.notes.push(format!(
            "typical (median) difference {median:.1} points, largest {largest:.1}; on average the app is {:.1} points {} Lichess",
            mean.abs(),
            if mean < 0.0 { "below" } else { "above" }
        ));
    }
    check
        .notes
        .push("\"passed\" here only counts players within 5 points".to_owned());
    check
}

/// How serious a grade is on Lichess's scale: 0 nothing, 1 inaccuracy, 2 mistake, 3 blunder. A
/// Miss stands with Mistake.
fn severity(grade: Grade) -> u8 {
    match grade {
        Grade::Inaccuracy => 1,
        Grade::Mistake | Grade::Miss => 2,
        Grade::Blunder => 3,
        _ => 0,
    }
}

fn theirs_severity(judgment: Option<Judgment>) -> u8 {
    match judgment {
        None => 0,
        Some(Judgment::Inaccuracy) => 1,
        Some(Judgment::Mistake) => 2,
        Some(Judgment::Blunder) => 3,
    }
}

const ENGINES_DIFFER: &str = "the two engines score the move differently";

/// The rule behind a grade in words a non-player can follow.
fn rule_words(rule: Rule) -> &'static str {
    match rule {
        Rule::Book => "the app calls it a known opening move and does not judge it",
        Rule::MissMate => "the app's Miss rule: a quick checkmate was let go",
        Rule::MissGift => "the app's Miss rule: the opponent's mistake was handed back",
        Rule::MissMaterial => "the app's Miss rule: a chance to win pieces was not taken",
        Rule::Blunder => "the move gave up 20 or more win points",
        Rule::Mistake => "the move gave up 10 to 20 win points",
        Rule::MistakeMaterial => "the game was already decided and pieces were given away",
        Rule::Inaccuracy => "the move gave up 5 to 10 win points",
        Rule::InaccuracyMaterial => {
            "the game was already decided and pieces were lost or not taken"
        }
        _ => "the app counts it as a sound move",
    }
}

/// The grades against Lichess's judgments: how often they agree, and every move where they are
/// two or more steps apart with the reason, taken from the numbers of that move.
pub fn grade_gaps(
    id: &'static str,
    title: &str,
    games: &[(&LichessGame, &Analysed, Vec<GradedMove>)],
) -> Check {
    let mut check = Check::new(id, title, "", None);
    let (mut equal, mut one) = (0, 0);
    let mut reasons: Vec<(&str, usize)> = Vec::new();
    for (game, analysed, graded) in games {
        for g in graded {
            let ply = g.ply as usize;
            let Some(theirs) = game.analysis.get(ply) else {
                continue;
            };
            let (mine, other) = (severity(g.grade), theirs_severity(theirs.judgment));
            let distance = mine.abs_diff(other);
            equal += usize::from(distance == 0);
            one += usize::from(distance == 1);
            let before = ply
                .checked_sub(1)
                .and_then(|i| game.analysis.get(i))
                .map_or(Some(Eval::Cp(START_CP)), |p| p.eval);
            let white = ply.is_multiple_of(2);
            let chance = |e: Eval, at: usize| {
                let white_view = win_chance_cp(f64::from(capped(e, at)));
                if white {
                    white_view
                } else {
                    100.0 - white_view
                }
            };
            let their_loss = before
                .zip(theirs.eval)
                .map(|(a, b)| chance(a, ply.saturating_sub(1)) - chance(b, ply));
            let engines_differ = their_loss.is_some_and(|l| (l - g.drop.max(0.0)).abs() >= 5.0);
            let reason = if g.rule == Rule::Book {
                "a known opening move"
            } else if engines_differ {
                ENGINES_DIFFER
            } else if matches!(g.rule, Rule::MissMate | Rule::MissGift | Rule::MissMaterial) {
                "the app's Miss rules"
            } else if matches!(g.rule, Rule::MistakeMaterial | Rule::InaccuracyMaterial) {
                "the app's pieces rule in a decided game"
            } else if !theirs.variation {
                "Lichess judges nothing where it offers no better line"
            } else {
                "the same loss, different rules (bands or checkmate rules)"
            };
            if distance >= 2 {
                match reasons.iter_mut().find(|(r, _)| *r == reason) {
                    Some((_, n)) => *n += 1,
                    None => reasons.push((reason, 1)),
                }
            }
            check.count(distance < 2, || {
                let played = analysed.plies.get(ply).map_or("?", |p| p.san.as_str());
                format!(
                    "game {} move {}{} {played}: app {} ({}; lost {:.0} points), Lichess {} (lost {} points): {reason}",
                    game.id,
                    ply / 2 + 1,
                    if white { "." } else { "..." },
                    g.grade.name(),
                    rule_words(g.rule),
                    g.drop.max(0.0),
                    theirs
                        .judgment
                        .map_or("nothing".to_owned(), |j| format!("{j:?}")),
                    their_loss.map_or("?".to_owned(), |l| format!("{:.0}", l.max(0.0))),
                )
            });
        }
    }
    check.notes.push(format!(
        "same step: {equal}; one step apart: {one}; two or more: {} (of {} moves)",
        check.misses.len(),
        check.total
    ));
    for (reason, n) in reasons {
        check
            .notes
            .push(format!("two or more steps apart because {reason}: {n}"));
    }
    check
}

/// For each listed move where the two engines disagree, asks the app's engine again, deeper, and
/// writes what it then says the move gave up. A plain third opinion, not a judge.
pub async fn second_opinion<E: Engine>(
    engine: &E,
    check: &mut Check,
    games: &[LichessGame],
    depth: u8,
) -> Result<(), EngineError> {
    for miss in check
        .misses
        .iter_mut()
        .filter(|m| m.ends_with(ENGINES_DIFFER))
    {
        let Some((id, ply)) = place(miss) else {
            continue;
        };
        let Some(plies) = games
            .iter()
            .find(|g| g.id == id)
            .and_then(LichessGame::plies)
        else {
            continue;
        };
        let Some(played) = plies.get(ply) else {
            continue;
        };
        let Some(after) = played.fen_before.after_uci(&played.uci) else {
            continue;
        };
        let mut chances = [0.0; 2];
        for (slot, fen) in chances.iter_mut().zip([&played.fen_before, &after]) {
            let lines = engine
                .analyse(
                    fen,
                    Limits {
                        depth,
                        multipv: 1,
                        strength: Strength::Full,
                        nodes: None,
                    },
                )
                .await?
                .lines;
            let Some(line) = lines.first() else {
                return Err(EngineError::Failed("engine returned no line".to_owned()));
            };
            *slot = grade_chance(line.eval);
        }
        // the second score is the opponent's
        let lost = chances[0] - (100.0 - chances[1]);
        miss.push_str(&format!(
            "; asked again at depth {depth}, the app's engine says the move gave up {:.0} points",
            lost.max(0.0)
        ));
    }
    Ok(())
}

/// The game and the 0-based ply a listed grade gap is about, read back from its line.
fn place(miss: &str) -> Option<(&str, usize)> {
    let mut words = miss.strip_prefix("game ")?.split(' ');
    let id = words.next()?;
    words.next().filter(|w| *w == "move")?;
    let number = words.next()?;
    let (digits, dots) = number.split_at(number.find('.')?);
    let full: usize = digits.parse().ok()?;
    Some((id, (full.checked_sub(1)?) * 2 + usize::from(dots == "...")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10al_6_game_accuracy_matches_lichesss_own_test_cases() {
        // lila's AccuracyPercentTest, with its tolerances
        let close = |a: f64, b: f64, by: f64| (a - b).abs() <= by;
        let of = |cps: &[i32]| game_accuracy(&cps.iter().map(|c| Eval::Cp(*c)).collect::<Vec<_>>());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[15]), None);
        let (w, b) = of(&[15, 15]).unwrap();
        assert!(close(w, 100.0, 1.0) && close(b, 100.0, 1.0));
        let (w, b) = of(&[-900, -900]).unwrap();
        assert!(close(w, 10.0, 5.0) && close(b, 100.0, 1.0), "{w} {b}");
        let (w, b) = of(&[15, 900]).unwrap();
        assert!(close(w, 100.0, 1.0) && close(b, 10.0, 5.0), "{w} {b}");
        let mut twenty = vec![15; 20];
        twenty.push(-900);
        let (w, b) = of(&twenty).unwrap();
        assert!(close(w, 50.0, 5.0) && close(b, 100.0, 1.0), "{w} {b}");
        let average: Vec<i32> = [-50, 15].repeat(50);
        let (w, b) = of(&average).unwrap();
        assert!(close(w, 76.0, 8.0) && close(b, 76.0, 8.0), "{w} {b}");
        let terrible: Vec<i32> = [-435, 15].repeat(50);
        let (w, b) = of(&terrible).unwrap();
        assert!(close(w, 20.0, 8.0) && close(b, 20.0, 8.0), "{w} {b}");
    }

    #[test]
    fn s10al_14_a_listed_move_is_found_again_by_its_game_and_number() {
        assert_eq!(place("game abc move 1. e4: app best"), Some(("abc", 0)));
        assert_eq!(
            place("game abc move 41... Qf4+: app best"),
            Some(("abc", 81))
        );
        assert_eq!(place("puzzle abc"), None);
    }

    #[test]
    fn s10al_5_lichess_judges_a_game_that_is_already_decided() {
        // moves of the corpus: the app's puzzle labels stay silent above 97 and below 3 percent,
        // Lichess does not
        let cp = Eval::Cp;
        assert_eq!(judge(cp(9165), cp(303), 114), Some(Judgment::Blunder));
        assert_eq!(judge(cp(1092), cp(643), 24), Some(Judgment::Inaccuracy));
        assert_eq!(judge(cp(-1022), cp(0), 81), Some(Judgment::Blunder));
    }

    #[test]
    fn s10al_5_judgments_follow_lichesss_bands_and_mate_rules() {
        let cp = Eval::Cp;
        // White, ply 0: 47 to -10 centipawns is 5.2 points, an inaccuracy
        assert_eq!(judge(cp(47), cp(-10), 0), Some(Judgment::Inaccuracy));
        assert_eq!(judge(cp(0), cp(0), 0), None);
        assert_eq!(judge(cp(0), cp(150), 1), Some(Judgment::Mistake));
        assert_eq!(judge(cp(0), cp(-400), 0), Some(Judgment::Blunder));
        // a mate against the mover appears: how bad it already was decides
        assert_eq!(judge(cp(811), Eval::Mate(1), 29), Some(Judgment::Mistake));
        assert_eq!(
            judge(cp(1200), Eval::Mate(3), 1),
            Some(Judgment::Inaccuracy)
        );
        assert_eq!(judge(cp(0), Eval::Mate(-3), 0), Some(Judgment::Blunder));
        // the mover's own mate is lost
        assert_eq!(
            judge(Eval::Mate(2), cp(1500), 0),
            Some(Judgment::Inaccuracy)
        );
        assert_eq!(judge(Eval::Mate(2), cp(800), 0), Some(Judgment::Mistake));
        assert_eq!(judge(Eval::Mate(2), cp(0), 0), Some(Judgment::Blunder));
        assert_eq!(
            judge(Eval::Mate(2), Eval::Mate(-2), 0),
            Some(Judgment::Blunder)
        );
        assert_eq!(judge(Eval::Mate(2), Eval::Mate(5), 0), None);
        assert_eq!(judge(Eval::Mate(1), Eval::Mate(0), 0), None);
    }
}
