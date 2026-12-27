//! The user's settings (site names and a contact address), kept in `settings.json` next to the
//! database. The backend checks them; the UI checks too, but only for a nicer message.

use coach_api::{ApiError, Settings};
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

/// The shallowest and deepest search the engine is asked for: below 4 the labels are noise, above
/// 30 one game takes hours.
pub const MIN_DEPTH: u8 = 4;
pub const MAX_DEPTH: u8 = 30;
/// The move map searches every legal move at once, so its depth stops sooner: at 20 one position
/// already takes minutes.
pub const MIN_MAP_DEPTH: u8 = 4;
pub const MAX_MAP_DEPTH: u8 = 20;

/// The file name inside the data directory.
pub const FILE: &str = "settings.json";

/// Saves take turns: two at once would fight over the same temporary file.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// A site name: empty (not set), or 2 to 30 letters, digits, `-` or `_`.
fn name_ok(name: &str) -> bool {
    name.is_empty()
        || ((2..=30).contains(&name.chars().count())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

/// What Progress may count (Step 10bi); empty is the speed with most games.
const PROGRESS_SPEEDS: [&str; 8] = [
    "",
    "all",
    "bullet",
    "blitz",
    "rapid",
    "classical",
    "daily",
    "unlimited",
];

/// The settings with spaces trimmed, or the first thing wrong with them.
pub fn validate(s: &Settings) -> Result<Settings, ApiError> {
    let clean = Settings {
        lichess_username: s.lichess_username.trim().to_owned(),
        chesscom_username: s.chesscom_username.trim().to_owned(),
        contact_email: s.contact_email.trim().to_owned(),
        engine_depth: s.engine_depth,
        move_map_depth: s.move_map_depth,
        show_legal_moves: s.show_legal_moves,
        last_assist: s.last_assist.clone(),
        last_custom: s.last_custom.clone(),
        last_clock: s.last_clock.clone(),
        human_engine: s.human_engine.clone(),
        theme: s.theme.clone(),
        analyse_newest: s.analyse_newest,
        analyse_extra: s.analyse_extra,
        progress_window: s.progress_window,
        progress_speed: s.progress_speed.clone(),
    };
    if !coach_api::PROGRESS_WINDOWS.contains(&clean.progress_window) {
        return Err(ApiError::new(
            "invalid_progress_window",
            "The Progress window is the newest 10, 25, 50, 100 or 200 games.",
        ));
    }
    if !PROGRESS_SPEEDS.contains(&clean.progress_speed.as_str()) {
        return Err(ApiError::new(
            "invalid_progress_speed",
            "Progress counts all games or the games of one speed.",
        ));
    }
    if !coach_api::ANALYSE_CHOICES.contains(&clean.analyse_newest) {
        return Err(ApiError::new(
            "invalid_analyse_newest",
            "Analyse on its own is the newest 10, 50, 100 or 200 games, or all.",
        ));
    }
    if coach_core::levels::HumanEngine::from_text(&clean.human_engine).is_none() {
        return Err(ApiError::new(
            "invalid_engine",
            "Human levels are \"new\", \"one-pick\", \"one-pick-control\", \"one-pick-habits\", \"one-pick-habits-plain\" or \"10aj\".",
        ));
    }
    if !["system", "dark", "light"].contains(&clean.theme.as_str()) {
        return Err(ApiError::new(
            "invalid_theme",
            "The theme is \"system\", \"dark\" or \"light\".",
        ));
    }
    if !(MIN_DEPTH..=MAX_DEPTH).contains(&clean.engine_depth) {
        return Err(ApiError::new(
            "invalid_depth",
            format!("The engine depth is a number from {MIN_DEPTH} to {MAX_DEPTH}."),
        ));
    }
    if !(MIN_MAP_DEPTH..=MAX_MAP_DEPTH).contains(&clean.move_map_depth) {
        return Err(ApiError::new(
            "invalid_depth",
            format!("The move map depth is a number from {MIN_MAP_DEPTH} to {MAX_MAP_DEPTH}."),
        ));
    }
    if !name_ok(&clean.lichess_username) {
        return Err(ApiError::new(
            "invalid_username",
            "A Lichess name has 2 to 30 letters, digits, - or _.",
        ));
    }
    if !name_ok(&clean.chesscom_username) {
        return Err(ApiError::new(
            "invalid_username",
            "A Chess.com name has 2 to 30 letters, digits, - or _.",
        ));
    }
    if !clean.contact_email.is_empty() {
        // the core config already knows what a plausible address looks like
        let probe = coach_core::config::Config {
            contact_email: Some(clean.contact_email.clone()),
            ..coach_core::config::Config::default()
        };
        if probe.validate().is_err() {
            return Err(ApiError::new(
                "invalid_email",
                "That does not look like an email address (name@host.tld).",
            ));
        }
    }
    Ok(clean)
}

/// The saved settings; empty ones when the file does not exist yet.
pub fn load(dir: &Path) -> Result<Settings, ApiError> {
    let path = dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map(offered_engine)
            .map_err(|e| {
                ApiError::new(
                    "settings_unreadable",
                    format!(
                        "{} is not valid ({e}); delete it to start again.",
                        path.display()
                    ),
                )
            }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(ApiError::new(
            "settings_unreadable",
            format!("Cannot read {}: {e}", path.display()),
        )),
    }
}

/// The Play menu offers the two kinds of One pick + habits, Natural and Unpredictable, and nothing
/// else on the screens can correct the file: any other engine it names, an older one or one nobody
/// knows, is read as Unpredictable. One pick + control is among them: it was Unpredictable before.
fn offered_engine(mut s: Settings) -> Settings {
    use coach_core::levels::HumanEngine;
    let kept = HumanEngine::from_text(&s.human_engine).filter(|e| HumanEngine::OFFERED.contains(e));
    kept.unwrap_or(HumanEngine::OnePickHabitsPlain)
        .as_str()
        .clone_into(&mut s.human_engine);
    s
}

/// Checks and saves the settings; returns what was saved. The new text is written to a temporary
/// file and flushed to disk before it replaces the old file in one step, so neither a crash nor a
/// power cut leaves half of it, and saves take turns.
pub fn save(dir: &Path, s: &Settings) -> Result<Settings, ApiError> {
    let clean = validate(s)?;
    let failed = |what: &str, e: std::io::Error| {
        ApiError::new("settings_unsaved", format!("Cannot {what}: {e}"))
    };
    let text = serde_json::to_string_pretty(&clean)
        .map_err(|e| ApiError::new("settings_unsaved", e.to_string()))?;
    // a poisoned lock still hands the guard back; a panic elsewhere must not block saving
    let _turn = SAVE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::fs::create_dir_all(dir).map_err(|e| failed("create the data folder", e))?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    let mut file = std::fs::File::create(&tmp).map_err(|e| failed("write the settings", e))?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| failed("write the settings", e))?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| failed("save the settings", e))?;
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(l: &str, c: &str, e: &str) -> Settings {
        Settings {
            lichess_username: l.into(),
            chesscom_username: c.into(),
            contact_email: e.into(),
            ..Settings::default()
        }
    }

    #[test]
    fn s10ax_2_the_theme_is_system_dark_or_light_and_old_files_get_system() {
        assert_eq!(Settings::default().theme, "system");
        for good in ["system", "dark", "light"] {
            let s = Settings {
                theme: good.into(),
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().theme, good);
        }
        for bad in ["", "Dark", "blue"] {
            let s = Settings {
                theme: bad.into(),
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap_err().code, "invalid_theme", "{bad:?}");
        }
        // a settings file from before the theme existed
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()).unwrap().theme, "system");
        let saved = save(
            dir.path(),
            &Settings {
                theme: "light".into(),
                ..Settings::default()
            },
        )
        .unwrap();
        assert_eq!(saved.theme, "light");
        assert_eq!(load(dir.path()).unwrap().theme, "light");
    }

    #[test]
    fn s8_10_the_engine_depth_must_be_in_range() {
        for bad in [0u8, 3, 31, 255] {
            let s = Settings {
                engine_depth: bad,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap_err().code, "invalid_depth", "{bad}");
        }
        for good in [MIN_DEPTH, 16, MAX_DEPTH] {
            let s = Settings {
                engine_depth: good,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().engine_depth, good);
        }
    }

    #[test]
    fn s10d_13_the_move_map_depth_must_be_in_range_and_old_files_get_12() {
        for bad in [0u8, 3, 21, 255] {
            let s = Settings {
                move_map_depth: bad,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap_err().code, "invalid_depth", "{bad}");
        }
        for good in [MIN_MAP_DEPTH, 12, MAX_MAP_DEPTH] {
            let s = Settings {
                move_map_depth: good,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().move_map_depth, good);
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":"","engine_depth":16}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()).unwrap().move_map_depth, 12);
    }

    /// What is read from a settings file that names `engine`.
    fn read_back(engine: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            format!(r#"{{"lichess_username":"ann","chesscom_username":"","contact_email":"","human_engine":"{engine}"}}"#),
        )
        .unwrap();
        load(dir.path()).unwrap().human_engine
    }

    #[test]
    fn s10as_63_a_stored_new_opens_as_unpredictable() {
        assert_eq!(read_back("new"), "one-pick-habits-plain");
    }

    #[test]
    fn s10as_63_a_stored_one_pick_opens_as_unpredictable() {
        assert_eq!(read_back("one-pick"), "one-pick-habits-plain");
    }

    #[test]
    fn s10as_63_a_stored_10aj_opens_as_unpredictable() {
        assert_eq!(read_back("10aj"), "one-pick-habits-plain");
    }

    #[test]
    fn s10as_63_a_stored_engine_nobody_knows_opens_as_unpredictable() {
        assert_eq!(read_back("old"), "one-pick-habits-plain");
    }

    #[test]
    fn s10bp_7_natural_is_the_default_and_a_saved_choice_stays() {
        assert_eq!(Settings::default().human_engine, "one-pick-habits");
        assert_eq!(
            coach_core::levels::HumanEngine::OFFERED[0].as_str(),
            Settings::default().human_engine
        );
        assert_eq!(read_back("one-pick-habits-plain"), "one-pick-habits-plain");
        // who chose Unpredictable when it was One pick + control keeps Unpredictable, the bot of today
        assert_eq!(read_back("one-pick-control"), "one-pick-habits-plain");
        // a file from before there was a choice
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()).unwrap().human_engine, "one-pick-habits");
    }

    #[test]
    fn s10ay_13_a_stored_one_pick_habits_stays_and_the_others_open_as_unpredictable() {
        assert_eq!(read_back("one-pick-habits"), "one-pick-habits");
        for other in ["new", "one-pick", "one-pick-control", "10aj", "old", ""] {
            assert_eq!(read_back(other), "one-pick-habits-plain", "{other}");
        }
    }

    #[test]
    fn s10as_16_only_the_six_engines_are_accepted_when_saving() {
        let with = |engine: &str| Settings {
            human_engine: engine.into(),
            ..Settings::default()
        };
        for engine in coach_core::levels::HumanEngine::ALL {
            assert_eq!(
                validate(&with(engine.as_str())).unwrap().human_engine,
                engine.as_str()
            );
        }
        assert_eq!(validate(&with("old")).unwrap_err().code, "invalid_engine");
    }

    #[test]
    fn s10ag_4_legal_move_dots_are_on_by_default_old_files_get_them_and_off_is_saved() {
        assert!(Settings::default().show_legal_moves);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        assert!(load(dir.path()).unwrap().show_legal_moves);
        let off = Settings {
            show_legal_moves: false,
            ..load(dir.path()).unwrap()
        };
        assert!(!save(dir.path(), &off).unwrap().show_legal_moves);
        assert!(!load(dir.path()).unwrap().show_legal_moves);
    }

    #[test]
    fn s8_10_an_old_settings_file_gets_the_default_depth() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()).unwrap().engine_depth, 16);
    }

    /// Step 10ba: "Analyse on its own" is 10, 50, 100, 200 or all (0); an old file gets 100.
    #[test]
    fn s10ba_1_analyse_on_its_own_is_one_of_five_choices_and_defaults_to_100() {
        for good in [10, 50, 100, 200, 0] {
            let s = Settings {
                analyse_newest: good,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().analyse_newest, good);
        }
        for bad in [1, 99, 150, 1000] {
            let s = Settings {
                analyse_newest: bad,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap_err().code, "invalid_analyse_newest");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        let old = load(dir.path()).unwrap();
        assert_eq!((old.analyse_newest, old.analyse_extra), (100, 0));
    }

    /// Step 10bb: the Progress window is 10, 25, 50, 100 or 200 games; an old file gets 25.
    #[test]
    fn s10bi_9_the_progress_speed_is_all_a_speed_or_not_chosen_yet() {
        for good in ["", "all", "rapid", "unlimited"] {
            let s = Settings {
                progress_speed: good.into(),
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().progress_speed, good);
        }
        let bad = Settings {
            progress_speed: "hyper".into(),
            ..Settings::default()
        };
        assert_eq!(validate(&bad).unwrap_err().code, "invalid_progress_speed");
    }

    #[test]
    fn s10bb_2_progress_window_is_one_of_five_choices_and_defaults_to_25() {
        for good in [10, 25, 50, 100, 200] {
            let s = Settings {
                progress_window: good,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap().progress_window, good);
        }
        for bad in [0, 1, 20, 24, 150, 201] {
            let s = Settings {
                progress_window: bad,
                ..Settings::default()
            };
            assert_eq!(validate(&s).unwrap_err().code, "invalid_progress_window");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE),
            r#"{"lichess_username":"ann","chesscom_username":"","contact_email":""}"#,
        )
        .unwrap();
        assert_eq!(load(dir.path()).unwrap().progress_window, 25);
    }

    #[test]
    fn s7_4_names_are_trimmed_and_checked() {
        let ok = validate(&settings("  DrNykterstein ", "magnus-1", " a@b.co ")).unwrap();
        assert_eq!(ok, settings("DrNykterstein", "magnus-1", "a@b.co"));
        assert_eq!(validate(&Settings::default()).unwrap(), Settings::default());
        for bad in ["a", "has space", "semi;colon", "ünï", &"x".repeat(31)] {
            let err = validate(&settings(bad, "", "")).unwrap_err();
            assert_eq!(err.code, "invalid_username", "{bad}");
            assert!(err.message.starts_with("A Lichess name"), "{err}");
            let err = validate(&settings("", bad, "")).unwrap_err();
            assert!(err.message.starts_with("A Chess.com name"), "{err}");
        }
        assert!(
            validate(&settings("ab", &"x".repeat(30), "")).is_ok(),
            "2 and 30 letters are fine"
        );
    }

    #[test]
    fn s7_4_the_email_must_look_like_one() {
        for bad in ["plain", "a@b", "@b.co"] {
            let err = validate(&settings("", "", bad)).unwrap_err();
            assert_eq!(err.code, "invalid_email", "{bad}");
        }
    }

    #[test]
    fn s7_4_settings_round_trip_through_the_file_and_start_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), Settings::default());
        let saved = save(dir.path(), &settings(" ann ", "", "ann@example.com")).unwrap();
        assert_eq!(saved.lichess_username, "ann");
        assert_eq!(load(dir.path()).unwrap(), saved);
        assert!(
            !dir.path().join("settings.json.tmp").exists(),
            "the temp file is gone"
        );
        // saving creates the folder too
        let nested = dir.path().join("a").join("b");
        save(&nested, &settings("bo", "", "")).unwrap();
        assert_eq!(load(&nested).unwrap().lichess_username, "bo");
    }

    #[test]
    fn s7_4_a_bad_save_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let first = save(dir.path(), &settings("ann", "", "")).unwrap();
        assert!(save(dir.path(), &settings("a", "", "")).is_err());
        assert_eq!(load(dir.path()).unwrap(), first);
    }

    #[test]
    fn s7_4_a_damaged_file_is_an_error_that_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "{ not json").unwrap();
        let err = load(dir.path()).unwrap_err();
        assert_eq!(err.code, "settings_unreadable");
        assert!(err.message.contains("delete it"), "{err}");
        // a folder where the file should be cannot be read either
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join(FILE)).unwrap();
        assert_eq!(load(other.path()).unwrap_err().code, "settings_unreadable");
    }

    #[test]
    fn s7_4_saves_at_the_same_time_leave_one_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || save(&path, &settings(&format!("name{i}"), "", "")))
            })
            .collect();
        for handle in handles {
            assert!(handle.join().unwrap().is_ok(), "every save succeeds");
        }
        let kept = load(&path).unwrap();
        assert!(kept.lichess_username.starts_with("name"), "{kept:?}");
        assert!(!path.join("settings.json.tmp").exists());
    }

    #[test]
    fn s7_4_a_save_into_a_place_that_is_a_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, "x").unwrap();
        let err = save(&blocker.join("inside"), &Settings::default()).unwrap_err();
        assert_eq!(err.code, "settings_unsaved");
    }
}
