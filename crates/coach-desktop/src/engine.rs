//! Where the app finds Stockfish. The installers carry it as a Tauri sidecar: the bundler puts it
//! next to the app's own program under the plain name (`stockfish`, `stockfish.exe`), so the app
//! looks there first. Everything here is a plain function of its inputs, so it is tested for each
//! OS without being on that OS.

use std::path::{Path, PathBuf};

/// The operating systems the installers cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The OS this program was built for.
    pub const fn current() -> Self {
        // cfg! picks the branch when the program is compiled, so each OS gets its own answer
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// The engine's file name on this OS.
    pub const fn engine_file(self) -> &'static str {
        match self {
            Self::Windows => "stockfish.exe",
            Self::Linux | Self::MacOs => "stockfish",
        }
    }
}

/// The sidecar the installer put next to the app: `<folder of the program>/stockfish[.exe]`.
pub fn sidecar_path(exe_dir: &Path, os: Os) -> PathBuf {
    exe_dir.join(os.engine_file())
}

/// The copy `make stockfish` makes inside the repository (development).
pub fn vendored_path(os: Os) -> PathBuf {
    PathBuf::from("vendor").join(os.engine_file())
}

/// The engine program, first match wins: `COACH_STOCKFISH`; the sidecar next to the app; the
/// copy in `vendor/` (only when `development` is true: an installed app must not run a file
/// that happens to sit in whatever folder it was started from); else the bare name, which the
/// operating system looks up on the PATH. `exists` says whether a file is there, so a test needs no real files.
pub fn resolve(
    env_value: Option<String>,
    exe_dir: Option<&Path>,
    os: Os,
    development: bool,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    if let Some(path) = env_value.filter(|p| !p.trim().is_empty()) {
        return PathBuf::from(path);
    }
    let candidates = exe_dir
        .map(|dir| sidecar_path(dir, os))
        .into_iter()
        .chain(development.then(|| vendored_path(os)));
    for candidate in candidates {
        if exists(&candidate) {
            return candidate;
        }
    }
    PathBuf::from(os.engine_file())
}

/// `resolve` for this machine: this OS, the folder of the running program, the real file system.
pub fn resolve_here(env_value: Option<String>) -> PathBuf {
    let exe = std::env::current_exe().ok();
    resolve(
        env_value,
        exe.as_deref().and_then(Path::parent),
        Os::current(),
        cfg!(debug_assertions),
        Path::exists,
    )
}

/// The sentence the app shows when the engine is missing or does not start.
pub fn friendly_problem(program: &Path, found: bool, detail: Option<&str>) -> String {
    if !found {
        return format!(
            "The chess engine (Stockfish) was not found at {}. Reinstall Rookshetra, or start the app with COACH_STOCKFISH set to the engine's path.",
            program.display()
        );
    }
    match detail {
        Some(d) => format!(
            "The chess engine at {} did not start: {d}. Reinstall Rookshetra, or set COACH_STOCKFISH to a working Stockfish.",
            program.display()
        ),
        None => format!("The chess engine at {} did not start.", program.display()),
    }
}
