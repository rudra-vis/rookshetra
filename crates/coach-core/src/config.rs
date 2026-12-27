//! Settings shared by every shell. Core defines and validates them; the
//! adapters crate parses the TOML file.

use crate::error::ConfigError;
use crate::winchance::Thresholds;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
// serde derives the TOML parsing; unknown keys are an error, so typos are caught
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub data_dir: PathBuf,
    pub stockfish_path: PathBuf,
    pub contact_email: Option<String>,
    pub skip_correspondence: bool,
    /// Plies the engine searches when analysing a game (Step 5).
    pub analysis_depth: u8,
    /// Win-chance points a move gives up to be an inaccuracy, a mistake and a blunder.
    pub label_inaccuracy: u8,
    pub label_mistake: u8,
    pub label_blunder: u8,
    /// Win-chance points the best move must beat the second best by for a position to be a puzzle.
    pub puzzle_gap: u8,
    /// Win-chance points a move may give up against the best one and still count as solved.
    pub puzzle_margin: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("data"),
            stockfish_path: PathBuf::from("vendor/stockfish"),
            contact_email: None,
            skip_correspondence: true,
            analysis_depth: 16,
            label_inaccuracy: 10,
            label_mistake: 20,
            label_blunder: 30,
            puzzle_gap: 15,
            puzzle_margin: 3,
        }
    }
}

impl Config {
    /// Checks values that serde cannot. Parsing the file itself is the shell's job.
    pub fn validate(self) -> Result<Self, ConfigError> {
        if self.data_dir.as_os_str().is_empty() {
            return Err(ConfigError::EmptyDataDir);
        }
        if self.stockfish_path.as_os_str().is_empty() {
            return Err(ConfigError::EmptyStockfishPath);
        }
        if let Some(email) = self.contact_email.as_ref().filter(|e| !looks_like_email(e)) {
            return Err(ConfigError::BadEmail(email.clone()));
        }
        if self.analysis_depth == 0 {
            return Err(ConfigError::BadAnalysisDepth);
        }
        let (i, m, b) = (
            self.label_inaccuracy,
            self.label_mistake,
            self.label_blunder,
        );
        if i == 0 || !(i <= m && m <= b && b <= 100) {
            return Err(ConfigError::BadLabelThresholds(i, m, b));
        }
        if self.puzzle_margin == 0 || self.puzzle_gap > 100 || self.puzzle_margin >= self.puzzle_gap
        {
            return Err(ConfigError::BadPuzzleSettings(
                self.puzzle_gap,
                self.puzzle_margin,
            ));
        }
        Ok(self)
    }

    /// The label thresholds as the win-chance code wants them.
    pub fn thresholds(&self) -> Thresholds {
        Thresholds {
            inaccuracy: f64::from(self.label_inaccuracy),
            mistake: f64::from(self.label_mistake),
            blunder: f64::from(self.label_blunder),
        }
    }
}

/// `name@host.tld`: exactly one `@`, no whitespace, a non-empty name, and a host
/// whose dot-separated parts are all non-empty.
fn looks_like_email(email: &str) -> bool {
    let Some((name, host)) = email.split_once('@') else {
        return false;
    };
    !name.is_empty()
        && !email.contains(char::is_whitespace)
        && !host.contains('@')
        && host.contains('.')
        && host.split('.').all(|part| !part.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_email(e: &str) -> Config {
        Config {
            contact_email: Some(e.into()),
            ..Config::default()
        }
    }

    #[test]
    fn s0_3_defaults_are_valid() {
        assert_eq!(Config::default().validate(), Ok(Config::default()));
    }

    #[test]
    fn s0_3_empty_data_dir_is_rejected() {
        let cfg = Config {
            data_dir: PathBuf::new(),
            ..Config::default()
        };
        assert_eq!(cfg.validate(), Err(ConfigError::EmptyDataDir));
    }

    #[test]
    fn s0_3_empty_stockfish_path_is_rejected() {
        let cfg = Config {
            stockfish_path: PathBuf::new(),
            ..Config::default()
        };
        assert_eq!(cfg.validate(), Err(ConfigError::EmptyStockfishPath));
    }

    #[test]
    fn s5_2_analysis_settings_are_validated() {
        let ok = Config::default();
        assert_eq!(
            (
                ok.analysis_depth,
                ok.label_inaccuracy,
                ok.label_mistake,
                ok.label_blunder
            ),
            (16, 10, 20, 30)
        );
        assert_eq!(ok.thresholds(), Thresholds::default());
        let zero = Config {
            analysis_depth: 0,
            ..Config::default()
        };
        assert_eq!(zero.validate(), Err(ConfigError::BadAnalysisDepth));
        for (i, m, b) in [(0, 20, 30), (25, 20, 30), (10, 40, 30), (10, 20, 101)] {
            let cfg = Config {
                label_inaccuracy: i,
                label_mistake: m,
                label_blunder: b,
                ..Config::default()
            };
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::BadLabelThresholds(i, m, b)),
                "{i} {m} {b}"
            );
        }
        let edge = Config {
            label_inaccuracy: 1,
            label_mistake: 1,
            label_blunder: 100,
            ..Config::default()
        };
        assert!(edge.validate().is_ok());
    }

    #[test]
    fn s6_2_puzzle_settings_default_and_are_validated() {
        let ok = Config::default();
        assert_eq!((ok.puzzle_gap, ok.puzzle_margin), (15, 3));
        for (gap, margin) in [(15, 0), (15, 15), (15, 20), (101, 3), (3, 3)] {
            let cfg = Config {
                puzzle_gap: gap,
                puzzle_margin: margin,
                ..Config::default()
            };
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::BadPuzzleSettings(gap, margin)),
                "{gap} {margin}"
            );
        }
        let edge = Config {
            puzzle_gap: 100,
            puzzle_margin: 99,
            ..Config::default()
        };
        assert!(edge.validate().is_ok());
        let tight = Config {
            puzzle_gap: 2,
            puzzle_margin: 1,
            ..Config::default()
        };
        assert!(tight.validate().is_ok());
    }

    #[test]
    fn s5_2_thresholds_come_from_the_config_values() {
        let cfg = Config {
            label_inaccuracy: 5,
            label_mistake: 8,
            label_blunder: 12,
            ..Config::default()
        };
        let t = cfg.thresholds();
        assert_eq!((t.inaccuracy, t.mistake, t.blunder), (5.0, 8.0, 12.0));
    }

    #[test]
    fn s0_3_good_email_is_accepted() {
        assert!(with_email("a@b.co").validate().is_ok());
    }

    #[test]
    fn s0_3_bad_emails_are_rejected() {
        for bad in [
            "plain", "@b.co", "a@b", "", "a@.", "a b@c.d", "a@@x.y", "a@b..co", "a@b.co.",
        ] {
            assert_eq!(
                with_email(bad).validate(),
                Err(ConfigError::BadEmail(bad.into())),
                "{bad}"
            );
        }
    }
}
