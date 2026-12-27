//! Endgame verdicts against the Lichess tablebase API's answers.

use super::report::Check;
use crate::endgames::{VerdictSource, judge_position};
use crate::error::TablebaseError;
use crate::levels::Outcome;
use crate::model::{Color, Eval, Fen};
use crate::ports::Tablebase;

/// One position and the API's word for it: `win`, `draw`, `loss`, `cursed-win` or
/// `blessed-loss`, for the side to move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub fen: Fen,
    pub category: String,
}

pub fn write_answers(answers: &[Answer]) -> String {
    let mut out = String::from("fen\tcategory\n");
    for a in answers {
        out.push_str(&format!("{}\t{}\n", a.fen.0, a.category));
    }
    out
}

pub fn parse_answers(text: &str) -> Result<Vec<Answer>, String> {
    text.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let (fen, category) = line
                .split_once('\t')
                .ok_or_else(|| format!("tablebase line: {line}"))?;
            Ok(Answer {
                fen: Fen(fen.to_owned()),
                category: category.to_owned(),
            })
        })
        .collect()
}

/// The reference's verdict for the side to move: only an unconditional win or loss decides.
fn reference(category: &str) -> Option<Outcome> {
    match category {
        "win" => Some(Outcome::Win),
        "loss" => Some(Outcome::Loss),
        "draw" | "cursed-win" | "blessed-loss" => Some(Outcome::Draw),
        _ => None,
    }
}

fn mover(fen: &Fen) -> Color {
    if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    }
}

/// Every verdict the app marks "tablebase" equals the reference. The app gets an engine score
/// that says the opposite (a big advantage for the side to move), so a verdict that fell back to
/// the estimate is seen at once.
pub async fn tablebase_check<T: Tablebase>(
    tables: &T,
    answers: &[Answer],
) -> Result<Check, TablebaseError> {
    let mut check = Check::new(
        "tablebase",
        "Endgame verdicts marked \"tablebase\": equal to the Lichess tablebase",
        "100%",
        Some(1.0),
    );
    for answer in answers {
        let Some(expected) = reference(&answer.category) else {
            check.skip("the reference is not certain about this position");
            continue;
        };
        let found = tables.probe(&answer.fen).await?;
        let me = mover(&answer.fen);
        let favour = Eval::Cp(2000).to_white_view(answer.fen.white_to_move());
        let (verdict, source) = judge_position(&answer.fen, me, favour, found);
        if source != VerdictSource::Tablebase {
            check.count(false, || {
                format!(
                    "{}: the app has no tablebase verdict ({found:?}), Lichess says {}",
                    answer.fen.0, answer.category
                )
            });
            continue;
        }
        check.count(verdict == expected, || {
            format!(
                "{}: app {verdict:?}, Lichess {}",
                answer.fen.0, answer.category
            )
        });
    }
    Ok(check)
}

/// For positions the local files do not cover (6 and 7 pieces): how often the engine's estimate
/// gives the reference's verdict. Reported, every miss listed.
pub fn estimate_check(answers: &[(Answer, Eval)]) -> Check {
    let mut check = Check::new(
        "estimate-6-7",
        "Endgames with 6 or 7 pieces, marked \"engine estimate\": how often it agrees with the tablebase",
        "",
        None,
    );
    for (answer, side_to_move) in answers {
        let Some(expected) = reference(&answer.category) else {
            check.skip("the reference is not certain about this position");
            continue;
        };
        let white = side_to_move.to_white_view(answer.fen.white_to_move());
        let (verdict, _) = judge_position(&answer.fen, mover(&answer.fen), white, None);
        check.count(verdict == expected, || {
            format!(
                "{}: the estimate says {verdict:?} ({side_to_move:?}), the tablebase {}",
                answer.fen.0, answer.category
            )
        });
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::TablebaseError;
    use crate::model::TbResult;

    /// Answers every position from a list, or fails when told to.
    struct Listed(Vec<(&'static str, TbResult)>);

    impl Tablebase for Listed {
        async fn probe(&self, fen: &Fen) -> Result<Option<TbResult>, TablebaseError> {
            if self.0.is_empty() {
                return Err(TablebaseError::Failed("no files".to_owned()));
            }
            Ok(self.0.iter().find(|(f, _)| *f == fen.0).map(|(_, r)| *r))
        }
    }

    const QUEEN: &str = "4k3/8/8/8/8/8/8/3QK3 w - - 0 1";
    const ROOK_BISHOP: &str = "4k3/4b3/8/8/8/8/8/R3K3 b - - 0 1";

    fn answer(fen: &str, category: &str) -> Answer {
        Answer {
            fen: Fen(fen.to_owned()),
            category: category.to_owned(),
        }
    }

    fn block_on<F: Future>(work: F) -> F::Output {
        // the answers are ready at once, so one poll finishes the work
        let mut work = std::pin::pin!(work);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(done) = work.as_mut().poll(&mut context) {
                return done;
            }
        }
    }

    #[test]
    fn s10al_20_the_table_check_passes_only_verdicts_the_reference_shares() {
        let tables = Listed(vec![(QUEEN, TbResult::Win), (ROOK_BISHOP, TbResult::Win)]);
        let answers = [
            answer(QUEEN, "win"),
            // the app would call this won, the reference calls it a draw
            answer(ROOK_BISHOP, "draw"),
            // not covered by the app's tables
            answer("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "win"),
            // the reference is unsure
            answer(QUEEN, "maybe-win"),
        ];
        let check = block_on(tablebase_check(&tables, &answers)).unwrap();
        assert_eq!((check.passed, check.total), (1, 3), "{}", check.summary());
        assert_eq!(check.excluded.len(), 1);
        assert!(check.misses[1].contains("no tablebase verdict"));
        assert!(block_on(tablebase_check(&Listed(Vec::new()), &answers)).is_err());
    }

    #[test]
    fn s10al_20_the_estimate_check_reads_the_engine_score_from_the_side_to_move() {
        // Black to move, the engine says Black is far ahead
        let answers = [
            (answer(ROOK_BISHOP, "win"), Eval::Cp(900)),
            (answer(ROOK_BISHOP, "draw"), Eval::Cp(900)),
            (answer(ROOK_BISHOP, "cursed-win"), Eval::Cp(0)),
            (answer(ROOK_BISHOP, "maybe-loss"), Eval::Cp(0)),
        ];
        let check = estimate_check(&answers);
        assert_eq!((check.passed, check.total), (2, 3), "{}", check.summary());
        assert!(check.needed.is_none() && check.met());
        assert_eq!(
            parse_answers(&write_answers(&[answers[0].0.clone()])),
            Ok(vec![answers[0].0.clone()])
        );
        assert!(parse_answers("h\nno tab\n").is_err());
    }
}
