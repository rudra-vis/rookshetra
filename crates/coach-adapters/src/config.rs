//! Reads the TOML config file into the core `Config`.

use coach_core::config::Config;
use coach_core::error::ConfigError;

pub fn config_from_toml(text: &str) -> Result<Config, ConfigError> {
    let cfg: Config = toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
    cfg.validate()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn s0_3_empty_text_gives_defaults() {
        assert_eq!(config_from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn s0_3_values_are_read() {
        let cfg = config_from_toml(
            "data_dir = \"/tmp/x\"\nstockfish_path = \"/bin/sf\"\ncontact_email = \"a@b.co\"\nskip_correspondence = false",
        )
        .unwrap();
        assert_eq!(cfg.data_dir, PathBuf::from("/tmp/x"));
        assert_eq!(cfg.stockfish_path, PathBuf::from("/bin/sf"));
        assert_eq!(cfg.contact_email.as_deref(), Some("a@b.co"));
        assert!(!cfg.skip_correspondence);
    }

    #[test]
    fn s0_3_bad_toml_and_unknown_keys_are_rejected() {
        assert!(matches!(
            config_from_toml("data_dir = ["),
            Err(ConfigError::Parse(_))
        ));
        assert!(matches!(
            config_from_toml("nope = 1"),
            Err(ConfigError::Parse(_))
        ));
    }

    #[test]
    fn s0_3_validation_runs_after_parsing() {
        assert_eq!(
            config_from_toml("data_dir = \"\""),
            Err(ConfigError::EmptyDataDir)
        );
        assert_eq!(
            config_from_toml("contact_email = \"nope\""),
            Err(ConfigError::BadEmail("nope".into()))
        );
    }
}
