//! References for the chess correctness check (Step 10al): a second way to get each number the app
//! shows, written apart from the code it checks, plus the checks that compare the two. Nothing
//! here calls `material` or `control` to compute an expected value. The replayed suites
//! (`tests/oracle_*.rs`) and the live run (`coach oracle`) use the same functions.

pub mod board;
pub mod control;
pub mod counting;
pub mod divider;
pub mod engine_checks;
pub mod exchange;
pub mod facts;
pub mod fixtures;
pub mod human;
pub mod lichess;
pub mod plain;
pub mod report;
pub mod tables;
pub mod themes;
pub mod why;
