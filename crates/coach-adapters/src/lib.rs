//! Adapters for the `coach-core` ports. Each backend lives behind a Cargo
//! feature so a shell only compiles what it uses. Each step adds one file per
//! backend (`sqlite`, `lichess`, `chesscom`, `stockfish`) and turns its feature on.

pub mod clock;
pub mod config;
pub mod telemetry;

#[cfg(feature = "chesscom")]
pub mod chesscom;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "lichess")]
pub mod lichess;
#[cfg(feature = "sqlite")]
mod rows;
#[cfg(feature = "sqlite")]
mod search_sql;
#[cfg(feature = "sqlite")]
pub mod sqlite;
#[cfg(feature = "stockfish")]
pub mod stockfish;
#[cfg(feature = "syzygy")]
pub mod syzygy;

/// Names of the backends compiled into this build.
pub fn enabled_backends() -> Vec<&'static str> {
    // cfg! is true or false at compile time, from the Cargo features
    [
        (cfg!(feature = "sqlite"), "sqlite"),
        (cfg!(feature = "stockfish"), "stockfish"),
        (cfg!(feature = "lichess"), "lichess"),
        (cfg!(feature = "chesscom"), "chesscom"),
        (cfg!(feature = "syzygy"), "syzygy"),
        (cfg!(feature = "claude"), "claude"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s0_2_backend_list_matches_features() {
        let got = enabled_backends();
        assert_eq!(got.contains(&"sqlite"), cfg!(feature = "sqlite"));
        assert_eq!(got.contains(&"claude"), cfg!(feature = "claude"));
        assert_eq!(got.contains(&"syzygy"), cfg!(feature = "syzygy"));
        assert_eq!(
            got.len(),
            [
                cfg!(feature = "sqlite"),
                cfg!(feature = "stockfish"),
                cfg!(feature = "lichess"),
                cfg!(feature = "chesscom"),
                cfg!(feature = "syzygy"),
                cfg!(feature = "claude"),
            ]
            .iter()
            .filter(|b| **b)
            .count()
        );
    }
}
