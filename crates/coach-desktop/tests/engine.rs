//! Step 9: where the app looks for Stockfish, per OS, and the sentences it shows when it cannot start it.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_desktop::engine::{Os, friendly_problem, resolve, sidecar_path, vendored_path};
use std::path::{Path, PathBuf};

#[test]
fn s9_6_file_names_per_os() {
    assert_eq!(Os::Linux.engine_file(), "stockfish");
    assert_eq!(Os::MacOs.engine_file(), "stockfish");
    assert_eq!(Os::Windows.engine_file(), "stockfish.exe");
    assert_eq!(
        sidecar_path(Path::new("/usr/bin"), Os::Linux),
        PathBuf::from("/usr/bin/stockfish")
    );
    assert_eq!(
        sidecar_path(Path::new("C:/Program Files/Rookshetra"), Os::Windows),
        PathBuf::from("C:/Program Files/Rookshetra/stockfish.exe")
    );
    assert_eq!(
        vendored_path(Os::Windows),
        PathBuf::from("vendor").join("stockfish.exe")
    );
}

#[test]
fn s9_6_env_wins_then_sidecar_then_vendor_then_path() {
    for os in [Os::Linux, Os::Windows, Os::MacOs] {
        let dir = Path::new("/app");
        let sidecar = sidecar_path(dir, os);
        let vendored = vendored_path(os);
        let both = {
            let (s, v) = (sidecar.clone(), vendored.clone());
            move |p: &Path| p == s || p == v
        };
        // the environment wins even when the file is not there
        assert_eq!(
            resolve(Some("/opt/sf".into()), Some(dir), os, true, &both),
            PathBuf::from("/opt/sf")
        );
        // an empty value is ignored
        assert_eq!(
            resolve(Some("  ".into()), Some(dir), os, true, &both),
            sidecar
        );
        assert_eq!(resolve(None, Some(dir), os, true, &both), sidecar);
        let only_vendor = {
            let v = vendored.clone();
            move |p: &Path| p == v
        };
        assert_eq!(resolve(None, Some(dir), os, true, only_vendor), vendored);
        // an installed (release) app never takes the repository copy from the working folder
        assert_eq!(
            resolve(None, Some(dir), os, false, |p| p == vendored),
            PathBuf::from(os.engine_file())
        );
        // nothing there: the bare name, left to the PATH
        assert_eq!(
            resolve(None, Some(dir), os, true, |_| false),
            PathBuf::from(os.engine_file())
        );
        // no folder known (current_exe failed): vendor, then the PATH
        assert_eq!(
            resolve(None, None, os, true, |_| false),
            PathBuf::from(os.engine_file())
        );
    }
}

#[test]
fn s9_7_the_sentences_say_what_to_do() {
    let p = Path::new("/app/stockfish");
    let missing = friendly_problem(p, false, None);
    assert!(missing.contains("not found") && missing.contains("/app/stockfish"));
    assert!(missing.contains("Reinstall") && missing.contains("COACH_STOCKFISH"));
    let broken = friendly_problem(p, true, Some("exec format error"));
    assert!(broken.contains("did not start") && broken.contains("exec format error"));
    assert!(friendly_problem(p, true, None).contains("did not start"));
}

#[test]
fn s9_6_this_machine_has_a_known_os() {
    let here = Os::current();
    if cfg!(windows) {
        assert_eq!(here, Os::Windows);
    } else if cfg!(target_os = "macos") {
        assert_eq!(here, Os::MacOs);
    } else {
        assert_eq!(here, Os::Linux);
    }
}
