//! Logging setup shared by the binaries.

use tracing_subscriber::EnvFilter;

/// Builds the log filter from the value of `RUST_LOG`, falling back to `info`
/// when it is unset or not a valid filter.
pub fn build_filter(rust_log: Option<&str>) -> EnvFilter {
    rust_log
        .filter(|v| !v.trim().is_empty()) // an empty RUST_LOG would otherwise mean "errors only"
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new("info"))
}

/// Logs go to stderr so stdout stays clean for command output.
/// Call once at startup. Only log paths and counts, never keys, tokens or emails.
pub fn init_tracing() {
    // the subscriber decides where spans and events go and which are kept
    let filter = build_filter(std::env::var("RUST_LOG").ok().as_deref());
    // A second call (in tests) fails harmlessly because a subscriber is already set.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s0_11_rust_log_is_respected() {
        assert_eq!(build_filter(Some("debug")).to_string(), "debug");
        assert_eq!(
            build_filter(Some("coach_cli=trace")).to_string(),
            "coach_cli=trace"
        );
    }

    #[test]
    fn s0_11_unset_or_invalid_falls_back_to_info() {
        assert_eq!(build_filter(None).to_string(), "info");
        assert_eq!(build_filter(Some("=[bad")).to_string(), "info");
        assert_eq!(build_filter(Some("")).to_string(), "info");
        assert_eq!(build_filter(Some("  ")).to_string(), "info");
    }

    #[test]
    fn s0_11_init_twice_does_not_panic() {
        init_tracing();
        init_tracing();
    }
}
