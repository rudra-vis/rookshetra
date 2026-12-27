//! One error type per port, plus config errors.

use thiserror::Error;

// every library error is a typed enum made with thiserror; callers match on it
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("config is not valid TOML: {0}")]
    Parse(String),
    #[error("contact_email must look like name@host, got {0:?}")]
    BadEmail(String),
    #[error("data_dir must not be empty")]
    EmptyDataDir,
    #[error("stockfish_path must not be empty")]
    EmptyStockfishPath,
    #[error("analysis_depth must be at least 1")]
    BadAnalysisDepth,
    #[error(
        "label thresholds must satisfy 1 <= inaccuracy <= mistake <= blunder <= 100, got {0}, {1}, {2}"
    )]
    BadLabelThresholds(u8, u8, u8),
    #[error(
        "puzzle_gap and puzzle_margin must be 1 to 100 and the margin below the gap, got {0} and {1}"
    )]
    BadPuzzleSettings(u8, u8),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("store backend failed: {0}")]
    Backend(String),
    #[error("not found: {0}")]
    NotFound(String),
}

/// Why a tablebase could not answer. A position the tables do not cover is not an error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TablebaseError {
    #[error("not a legal position: {0:?}")]
    BadFen(String),
    #[error("tablebase failed: {0}")]
    Failed(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EngineError {
    #[error("not a valid FEN: {0:?}")]
    BadFen(String),
    #[error("engine failed: {0}")]
    Failed(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SourceError {
    #[error("user {0:?} not found on the site")]
    UserNotFound(String),
    #[error("site asked us to slow down; retry after {retry_after_secs} s")]
    RateLimited { retry_after_secs: u64 },
    #[error("source failed: {0}")]
    Failed(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LlmError {
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("model call failed: {0}")]
    Failed(String),
}
