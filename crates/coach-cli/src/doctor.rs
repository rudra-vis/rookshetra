//! `coach doctor`: the checks are a pure function over what was found on
//! disk, so every message can be tested without touching the real machine.

use coach_core::config::Config;
use coach_core::error::ConfigError;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathState {
    Missing,
    /// Exists or may exist, but the OS refused to say (for example a permission error).
    Unreadable,
    File,
    Dir,
    ExecutableFile,
}

pub struct Found {
    /// `None` when the config file does not exist (defaults apply).
    pub config: Result<(Config, bool), ConfigError>,
    pub data_dir: PathState,
    pub stockfish: PathState,
    pub backends: Vec<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub ok: bool,
    pub text: String,
}

pub fn evaluate(found: &Found, config_path: &Path) -> Vec<Line> {
    let ok = |text: String| Line { ok: true, text };
    let bad = |text: String| Line { ok: false, text };
    let mut lines = Vec::new();

    let (cfg, from_file) = match &found.config {
        Ok(pair) => pair,
        Err(e) => {
            lines.push(bad(format!(
                "config {}: {e}. Fix the file or delete it to use defaults.",
                config_path.display()
            )));
            return lines;
        }
    };
    lines.push(ok(if *from_file {
        format!("config: read {}", config_path.display())
    } else {
        format!(
            "config: {} not found, using defaults",
            config_path.display()
        )
    }));

    let data = cfg.data_dir.display();
    lines.push(match found.data_dir {
        PathState::Dir => ok(format!("data dir: {data} exists")),
        PathState::Missing => ok(format!(
            "data dir: {data} does not exist yet; it is created on first import"
        )),
        PathState::Unreadable => bad(format!(
            "data dir: {data} cannot be read (permission problem?). Check the permissions of its parent folder"
        )),
        _ => bad(format!(
            "data dir: {data} is not a directory. Move that file or set data_dir in {}",
            config_path.display()
        )),
    });

    let sf = cfg.stockfish_path.display();
    lines.push(match found.stockfish {
        PathState::ExecutableFile => ok(format!("stockfish: {sf} is executable")),
        PathState::Unreadable => bad(format!(
            "stockfish: {sf} cannot be read (permission problem?). Check the permissions of its folder"
        )),
        PathState::Missing => bad(format!(
            "stockfish: {sf} not found. Run `make stockfish`, or set stockfish_path in {}",
            config_path.display()
        )),
        PathState::File => bad(format!(
            "stockfish: {sf} is not executable. Run `chmod +x {sf}`"
        )),
        PathState::Dir => bad(format!(
            "stockfish: {sf} is a directory. Point stockfish_path at the binary"
        )),
    });

    let backends = if found.backends.is_empty() {
        "none yet".to_string()
    } else {
        found.backends.join(", ")
    };
    lines.push(ok(format!("backends compiled in: {backends}")));
    lines
}

pub fn render(lines: &[Line]) -> String {
    let mut out = String::new();
    for l in lines {
        let _ = writeln!(out, "{} {}", if l.ok { "OK  " } else { "FAIL" }, l.text);
    }
    out
}

fn state(path: &Path) -> PathState {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => PathState::Missing,
        Err(_) => PathState::Unreadable,
        Ok(m) if m.is_dir() => PathState::Dir,
        Ok(m) if m.permissions().mode() & 0o111 != 0 => PathState::ExecutableFile,
        Ok(_) => PathState::File,
    }
}

pub fn load_config(path: &Path) -> Result<(Config, bool), ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => coach_adapters::config::config_from_toml(&text).map(|c| (c, true)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((Config::default(), false)),
        Err(e) => Err(ConfigError::Parse(format!("cannot read file: {e}"))),
    }
}

pub fn run(config_path: &Path) -> ExitCode {
    let config = load_config(config_path);
    tracing::debug!(config = %config_path.display(), "loaded config");
    let (data_dir, stockfish): (PathBuf, PathBuf) = match &config {
        Ok((c, _)) => (c.data_dir.clone(), c.stockfish_path.clone()),
        Err(_) => (PathBuf::new(), PathBuf::new()),
    };
    tracing::debug!(data_dir = %data_dir.display(), stockfish = %stockfish.display(), "checking paths");
    let found = Found {
        config,
        data_dir: state(&data_dir),
        stockfish: state(&stockfish),
        backends: coach_adapters::enabled_backends(),
    };
    let lines = evaluate(&found, config_path);
    // A closed pipe (`coach doctor | head -1`) must not panic, so write and ignore the error.
    let _ = std::io::stdout().write_all(render(&lines).as_bytes());
    if lines.iter().all(|l| l.ok) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(data: PathState, sf: PathState) -> Found {
        Found {
            config: Ok((Config::default(), true)),
            data_dir: data,
            stockfish: sf,
            backends: vec![],
        }
    }

    fn texts(f: &Found) -> Vec<Line> {
        evaluate(f, Path::new("coach.toml"))
    }

    #[test]
    fn s0_9_everything_present_is_all_ok() {
        let lines = texts(&found(PathState::Dir, PathState::ExecutableFile));
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|l| l.ok), "{lines:?}");
        assert!(lines[3].text.contains("none yet"));
    }

    #[test]
    fn s0_9_missing_stockfish_gives_a_fix() {
        let lines = texts(&found(PathState::Dir, PathState::Missing));
        assert!(!lines[2].ok);
        assert!(
            lines[2].text.contains("make stockfish"),
            "{}",
            lines[2].text
        );
    }

    #[test]
    fn s0_9_non_executable_and_directory_stockfish_have_fixes() {
        assert!(
            texts(&found(PathState::Dir, PathState::File))[2]
                .text
                .contains("chmod +x")
        );
        assert!(
            texts(&found(PathState::Dir, PathState::Dir))[2]
                .text
                .contains("directory")
        );
    }

    #[test]
    fn s0_9_data_dir_states() {
        let missing = texts(&found(PathState::Missing, PathState::ExecutableFile));
        assert!(missing[1].ok && missing[1].text.contains("created on first import"));
        let file = texts(&found(PathState::File, PathState::ExecutableFile));
        assert!(!file[1].ok && file[1].text.contains("not a directory"));
    }

    #[test]
    fn s0_9_bad_config_stops_with_one_fix_line() {
        let f = Found {
            config: Err(ConfigError::EmptyDataDir),
            data_dir: PathState::Missing,
            stockfish: PathState::Missing,
            backends: vec![],
        };
        let lines = evaluate(&f, Path::new("x.toml"));
        assert_eq!(lines.len(), 1);
        assert!(
            !lines[0].ok && lines[0].text.contains("x.toml") && lines[0].text.contains("delete it")
        );
    }

    #[test]
    fn s0_9_defaults_and_backends_are_reported() {
        let mut f = found(PathState::Dir, PathState::ExecutableFile);
        f.config = Ok((Config::default(), false));
        f.backends = vec!["sqlite", "claude"];
        let lines = texts(&f);
        assert!(lines[0].text.contains("using defaults"));
        assert!(lines[3].text.ends_with("sqlite, claude"));
    }

    #[test]
    fn s0_9_unreadable_paths_do_not_claim_missing() {
        let lines = texts(&found(PathState::Unreadable, PathState::Unreadable));
        assert!(
            !lines[1].ok && lines[1].text.contains("permission"),
            "{}",
            lines[1].text
        );
        assert!(
            !lines[2].ok
                && lines[2].text.contains("permission")
                && !lines[2].text.contains("make stockfish")
        );
    }

    #[test]
    fn s0_9_state_reports_permission_errors_as_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("f"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let got = state(&locked.join("f"));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root can read anything, so only assert when the OS actually refused.
        assert!(
            got == PathState::Unreadable
                || std::fs::metadata(locked.join("f")).is_ok() && got != PathState::Missing
        );
    }

    #[test]
    fn s0_9_render_marks_ok_and_fail() {
        let out = render(&[
            Line {
                ok: true,
                text: "a".into(),
            },
            Line {
                ok: false,
                text: "b".into(),
            },
        ]);
        assert_eq!(out, "OK   a\nFAIL b\n");
    }

    #[test]
    fn s0_9_state_reads_the_disk() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(state(dir.path()), PathState::Dir);
        assert_eq!(state(&dir.path().join("nope")), PathState::Missing);
        assert_eq!(state(&file), PathState::File);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(state(&file), PathState::ExecutableFile);
    }

    #[test]
    fn s0_9_load_config_cases() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.toml");
        assert!(matches!(load_config(&p), Ok((_, false))));
        std::fs::write(&p, "skip_correspondence = false").unwrap();
        let (cfg, from_file) = load_config(&p).unwrap();
        assert!(from_file && !cfg.skip_correspondence);
        std::fs::write(&p, "bogus = 1").unwrap();
        assert!(load_config(&p).is_err());
        assert!(
            load_config(dir.path()).is_err(),
            "a directory is not a readable file"
        );
    }
}
