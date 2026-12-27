//! UCI text to engine facts. Pure functions on lines of text: no process, no I/O.
//!
//! The adapter (`coach-adapters::stockfish`) reads lines from a child process and feeds them
//! here. Scores stay from the side to move's view, exactly as the engine prints them; White's
//! view is applied where evals are stored.

use crate::error::EngineError;
use crate::model::{Analysis, EngineLine, Eval};
use std::collections::BTreeMap;

/// Whether a score is exact or only a bound from an unfinished aspiration window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    Exact,
    Lower,
    Upper,
}

/// One parsed `info` line that carries a score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub depth: u8,
    /// 1 for the best line, 2 for the second best, and so on.
    pub multipv: u8,
    pub eval: Eval,
    pub bound: Bound,
    /// Moves in UCI notation; empty when the engine sent none.
    pub pv: Vec<String>,
}

/// `bestmove <move>` or `bestmove (none)` (checkmate or stalemate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestMove(pub Option<String>);

/// Parses one `info` line. `None` for lines without a score or depth (`info string ...`,
/// `info currmove ...`) and for anything malformed: a bad line is skipped, never a panic.
pub fn parse_info(line: &str) -> Option<Info> {
    let mut tokens = line.split_whitespace();
    if tokens.next()? != "info" {
        return None;
    }
    let mut depth = None;
    let mut multipv = 1u8;
    let mut eval = None;
    let mut bound = Bound::Exact;
    let mut pv = Vec::new();
    while let Some(token) = tokens.next() {
        match token {
            // `info string` is free text; nothing after it is a keyword
            "string" => return None,
            "depth" => depth = tokens.next()?.parse::<u8>().ok(),
            "multipv" => multipv = tokens.next()?.parse().ok()?,
            "score" => {
                let kind = tokens.next()?;
                let value: i32 = tokens.next()?.parse().ok()?;
                eval = Some(match kind {
                    "cp" => Eval::Cp(value),
                    // a mate further away than i8 can hold is still a mate: clamp, never drop the line
                    "mate" => Eval::Mate(value.clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8),
                    _ => return None,
                });
            }
            "lowerbound" => bound = Bound::Lower,
            "upperbound" => bound = Bound::Upper,
            // everything after `pv` is a move, so no keyword can appear again
            "pv" => {
                pv = tokens.map(str::to_owned).collect();
                break;
            }
            _ => {}
        }
    }
    if multipv == 0 {
        return None;
    }
    Some(Info {
        depth: depth?,
        multipv,
        eval: eval?,
        bound,
        pv,
    })
}

/// Parses `bestmove e2e4 [ponder e7e5]` and `bestmove (none)`.
pub fn parse_bestmove(line: &str) -> Option<BestMove> {
    let mut tokens = line.split_whitespace();
    if tokens.next()? != "bestmove" {
        return None;
    }
    match tokens.next()? {
        "(none)" | "0000" => Some(BestMove(None)),
        mv => Some(BestMove(Some(mv.to_owned()))),
    }
}

/// Folds the `info` lines of one search into an `Analysis`.
///
/// Per MultiPV slot it keeps the deepest exact line; a bound line is used only when the slot
/// has no exact line (a search cut off by time can end on a bound). A search of every legal move
/// under a node cap (`every_move`) also keeps each depth by move: stopped in the middle of a
/// depth, the engine has new scores for some moves only, and scores of two depths do not compare.
#[derive(Debug)]
pub struct Collector {
    wanted: u8,
    slots: Vec<Option<Info>>,
    /// Under a node cap only: each depth's exact lines, by their first move.
    depths: Option<BTreeMap<u8, BTreeMap<String, Info>>>,
}

impl Collector {
    /// A search of every legal move under a node cap: `moves` is the number of lines asked for.
    /// The answer is the highest depth that has a line for every one of them.
    pub fn every_move(moves: u8) -> Self {
        Self {
            depths: Some(BTreeMap::new()),
            ..Self::new(moves)
        }
    }

    /// `multipv` is how many lines the caller asked for (at least 1).
    pub fn new(multipv: u8) -> Self {
        let wanted = multipv.max(1);
        Self {
            wanted,
            slots: vec![None; usize::from(wanted)],
            depths: None,
        }
    }

    pub fn push(&mut self, info: Info) {
        if let Some(depths) = &mut self.depths
            && info.bound == Bound::Exact
            && let Some(first) = info.pv.first()
        {
            // a later line of the same depth and move replaces the earlier one
            depths
                .entry(info.depth)
                .or_default()
                .insert(first.clone(), info.clone());
        }
        let Some(slot) = self.slots.get_mut(usize::from(info.multipv) - 1) else {
            return;
        };
        let keep_old = match slot {
            Some(old) => {
                (old.bound == Bound::Exact && info.bound != Bound::Exact) || info.depth < old.depth
            }
            None => false,
        };
        if !keep_old {
            *slot = Some(info);
        }
    }

    /// Builds the analysis once `bestmove` arrived. Lines come best first; a line the engine
    /// sent without a pv gets the best move as its pv (first line only).
    pub fn finish(self, best: &BestMove) -> Result<Analysis, EngineError> {
        let wanted = usize::from(self.wanted);
        let complete = self.depths.and_then(|depths| {
            depths
                .into_values()
                .rev()
                .find(|moves| moves.len() >= wanted)
        });
        let found: Vec<Info> = match complete {
            Some(moves) => {
                let mut found: Vec<Info> = moves.into_values().collect();
                // best first for the side to move; equal scores in the order of the moves
                found.sort_by(|a, b| b.eval.cmp(&a.eval));
                found
            }
            None => self.slots.into_iter().map_while(|slot| slot).collect(),
        };
        let mut lines: Vec<EngineLine> = found
            .into_iter()
            .map(|info| EngineLine {
                eval: info.eval,
                pv: info.pv,
            })
            .collect();
        if lines.is_empty() {
            return Err(EngineError::Failed(
                "engine answered bestmove without any score".into(),
            ));
        }
        if let (Some(first), Some(mv)) = (lines.first_mut(), &best.0)
            && first.pv.is_empty()
        {
            first.pv.push(mv.clone());
        }
        debug_assert!(lines.len() <= wanted);
        Ok(Analysis { lines })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s4_1_parses_a_centipawn_line() {
        let info = parse_info(
            "info depth 10 seldepth 14 multipv 1 score cp 35 nodes 5000 nps 900000 hashfull 1 tbhits 0 time 5 pv e2e4 e7e5 g1f3",
        )
        .unwrap();
        assert_eq!(info.depth, 10);
        assert_eq!(info.multipv, 1);
        assert_eq!(info.eval, Eval::Cp(35));
        assert_eq!(info.bound, Bound::Exact);
        assert_eq!(info.pv, ["e2e4", "e7e5", "g1f3"]);
    }

    #[test]
    fn s4_1_parses_mate_scores_both_ways() {
        let win = parse_info("info depth 5 score mate 3 pv a1a2").unwrap();
        assert_eq!(win.eval, Eval::Mate(3));
        let lose = parse_info("info depth 5 score mate -2 pv a1a2").unwrap();
        assert_eq!(lose.eval, Eval::Mate(-2));
        let done = parse_info("info depth 0 score mate 0").unwrap();
        assert_eq!(
            (done.eval, done.depth, done.pv.is_empty()),
            (Eval::Mate(0), 0, true)
        );
    }

    #[test]
    fn s4_1_a_huge_mate_distance_is_clamped_not_dropped() {
        let far = parse_info("info depth 5 score mate 4000 pv a1a2").unwrap();
        assert_eq!(far.eval, Eval::Mate(127));
        let far = parse_info("info depth 5 score mate -4000 pv a1a2").unwrap();
        assert_eq!(far.eval, Eval::Mate(-128));
    }

    #[test]
    fn s4_1_parses_bounds() {
        let low = parse_info("info depth 9 score cp 100 lowerbound pv a1a2").unwrap();
        assert_eq!(low.bound, Bound::Lower);
        let up = parse_info("info depth 9 score cp -100 upperbound pv a1a2").unwrap();
        assert_eq!(up.bound, Bound::Upper);
    }

    #[test]
    fn s4_1_multipv_defaults_to_one_and_reads_the_slot() {
        assert_eq!(
            parse_info("info depth 3 score cp 1 pv a1a2")
                .unwrap()
                .multipv,
            1
        );
        assert_eq!(
            parse_info("info depth 3 multipv 2 score cp 1 pv a1a2")
                .unwrap()
                .multipv,
            2
        );
    }

    #[test]
    fn s4_1_skips_lines_it_cannot_use() {
        for line in [
            "",
            "uciok",
            "info string NNUE evaluation using x.nnue",
            "info string score cp 5 depth 3",
            "info currmove e2e4 currmovenumber 1",
            "info depth 3 nodes 10",
            "info depth 3 score cp",
            "info depth 3 score cp abc pv a1a2",
            "info depth 3 score wdl 1 pv a1a2",
            "info depth 300 score cp 1 pv a1a2",
            "info depth 3 multipv 0 score cp 1",
            "info depth 3 multipv x score cp 1",
            "bestmove e2e4",
        ] {
            assert_eq!(parse_info(line), None, "{line:?}");
        }
    }

    #[test]
    fn s4_1_parses_bestmove() {
        assert_eq!(
            parse_bestmove("bestmove e2e4"),
            Some(BestMove(Some("e2e4".into())))
        );
        assert_eq!(
            parse_bestmove("bestmove e2e4 ponder e7e5"),
            Some(BestMove(Some("e2e4".into())))
        );
        assert_eq!(parse_bestmove("bestmove (none)"), Some(BestMove(None)));
        assert_eq!(parse_bestmove("bestmove 0000"), Some(BestMove(None)));
        assert_eq!(parse_bestmove("bestmove"), None);
        assert_eq!(parse_bestmove("info depth 1"), None);
    }

    fn info(depth: u8, multipv: u8, eval: Eval, bound: Bound, pv: &[&str]) -> Info {
        Info {
            depth,
            multipv,
            eval,
            bound,
            pv: pv.iter().map(|m| (*m).to_owned()).collect(),
        }
    }

    #[test]
    fn s4_1_collector_keeps_the_deepest_exact_line_per_slot() {
        let mut c = Collector::new(2);
        c.push(info(5, 1, Eval::Cp(10), Bound::Exact, &["a"]));
        c.push(info(6, 1, Eval::Cp(20), Bound::Exact, &["b"]));
        c.push(info(4, 1, Eval::Cp(99), Bound::Exact, &["old"])); // shallower: ignored
        c.push(info(6, 2, Eval::Cp(-5), Bound::Exact, &["c"]));
        c.push(info(7, 3, Eval::Cp(0), Bound::Exact, &["x"])); // beyond the asked-for slots
        let a = c.finish(&BestMove(Some("b".into()))).unwrap();
        assert_eq!(a.lines.len(), 2);
        assert_eq!(a.lines[0].eval, Eval::Cp(20));
        assert_eq!(a.lines[1].pv, ["c"]);
    }

    /// A real Stockfish stream (`go depth 12 nodes 20000`, 31 legal moves) that stopped in the
    /// middle of depth 5: only f8c5 was searched there.
    const CAPPED: &str = include_str!("../tests/fixtures/uci/capped_all_moves.txt");

    fn replay(mut collector: Collector, stream: &str) -> Analysis {
        for line in stream.lines() {
            if let Some(best) = parse_bestmove(line) {
                return collector.finish(&best).unwrap();
            }
            if let Some(info) = parse_info(line) {
                collector.push(info);
            }
        }
        panic!("no bestmove in the stream");
    }

    #[test]
    fn s10aj_1_a_capped_search_reads_the_last_depth_every_move_reached() {
        let a = replay(Collector::every_move(31), CAPPED);
        assert_eq!(a.lines.len(), 31);
        let of = |uci: &str| a.lines.iter().find(|l| l.pv[0] == uci).unwrap().eval;
        // depth 4's score, not the -30 that depth 5 gave the one move it reached
        assert_eq!(of("f8c5"), Eval::Cp(-29));
        assert_eq!(of("g8f6"), Eval::Cp(-32));
        // one line per move, best first for the side to move
        let moves: std::collections::BTreeSet<&str> =
            a.lines.iter().map(|l| l.pv[0].as_str()).collect();
        assert_eq!(moves.len(), 31);
        assert_eq!(a.lines[0].pv[0], "f8c5");
        assert_eq!(a.lines[30].pv[0], "d8g5");
        assert_eq!(a.lines[30].eval, Eval::Cp(-1169));
        assert!(a.lines.windows(2).all(|w| w[0].eval >= w[1].eval));
    }

    #[test]
    fn s10aj_1_a_complete_last_depth_is_used_and_bounds_do_not_complete_one() {
        let mut c = Collector::every_move(2);
        c.push(info(4, 1, Eval::Cp(10), Bound::Exact, &["a"]));
        c.push(info(4, 2, Eval::Cp(5), Bound::Exact, &["b"]));
        c.push(info(5, 1, Eval::Cp(40), Bound::Exact, &["b"]));
        c.push(info(5, 2, Eval::Cp(30), Bound::Exact, &["a"]));
        // depth 6: one move exact, the other only a bound
        c.push(info(6, 1, Eval::Cp(90), Bound::Exact, &["a"]));
        c.push(info(6, 2, Eval::Cp(-90), Bound::Upper, &["b"]));
        let a = c.finish(&BestMove(Some("a".into()))).unwrap();
        let got: Vec<_> = a.lines.iter().map(|l| (l.pv[0].as_str(), l.eval)).collect();
        assert_eq!(got, [("b", Eval::Cp(40)), ("a", Eval::Cp(30))]);
    }

    #[test]
    fn s10aj_1_with_no_complete_depth_the_lines_are_read_as_usual() {
        let mut c = Collector::every_move(3);
        c.push(info(1, 1, Eval::Cp(10), Bound::Exact, &["a"]));
        c.push(info(1, 2, Eval::Cp(5), Bound::Exact, &["b"]));
        let a = c.finish(&BestMove(Some("a".into()))).unwrap();
        assert_eq!(a.lines.len(), 2);
    }

    #[test]
    fn s4_1_collector_prefers_exact_over_a_later_bound() {
        let mut c = Collector::new(1);
        c.push(info(8, 1, Eval::Cp(30), Bound::Exact, &["a"]));
        c.push(info(9, 1, Eval::Cp(300), Bound::Lower, &["b"]));
        let a = c.finish(&BestMove(Some("a".into()))).unwrap();
        assert_eq!(a.lines[0].eval, Eval::Cp(30));
    }

    #[test]
    fn s4_1_collector_uses_a_bound_when_it_is_all_there_is() {
        let mut c = Collector::new(1);
        c.push(info(8, 1, Eval::Cp(300), Bound::Lower, &["b"]));
        c.push(info(8, 1, Eval::Cp(400), Bound::Lower, &["b"]));
        let a = c.finish(&BestMove(Some("b".into()))).unwrap();
        assert_eq!(a.lines[0].eval, Eval::Cp(400));
    }

    #[test]
    fn s4_1_collector_fills_an_empty_pv_with_the_best_move() {
        let mut c = Collector::new(1);
        c.push(info(1, 1, Eval::Cp(0), Bound::Exact, &[]));
        let a = c.finish(&BestMove(Some("f2f3".into()))).unwrap();
        assert_eq!(a.lines[0].pv, ["f2f3"]);
    }

    #[test]
    fn s4_1_collector_without_any_score_is_an_error() {
        let c = Collector::new(1);
        assert!(matches!(
            c.finish(&BestMove(Some("e2e4".into()))),
            Err(EngineError::Failed(_))
        ));
    }

    #[test]
    fn s4_1_a_gap_in_the_slots_ends_the_list() {
        // slot 2 never arrived but slot 3 did: only the contiguous prefix is trustworthy
        let mut c = Collector::new(3);
        c.push(info(5, 1, Eval::Cp(1), Bound::Exact, &["a"]));
        c.push(info(5, 3, Eval::Cp(3), Bound::Exact, &["c"]));
        let a = c.finish(&BestMove(Some("a".into()))).unwrap();
        assert_eq!(a.lines.len(), 1);
    }
}
