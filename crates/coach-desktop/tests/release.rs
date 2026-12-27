//! Step 9: the release configuration says what the step promises: the sidecar, the licence files, the
//! updater with its signing, the build matrix and an install check that fails when a smoke test fails.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

fn root(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn text(relative: &str) -> String {
    std::fs::read_to_string(root(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

fn json(relative: &str) -> serde_json::Value {
    serde_json::from_str(&text(relative)).unwrap()
}

#[test]
fn s9_1_the_release_build_bundles_stockfish_as_a_sidecar_with_its_licence() {
    let release = json("crates/coach-desktop/tauri.release.conf.json");
    let bundle = &release["bundle"];
    assert_eq!(bundle["active"], true);
    assert_eq!(bundle["externalBin"][0], "binaries/stockfish");
    assert_eq!(bundle["createUpdaterArtifacts"], true);
    let targets: Vec<&str> = bundle["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    assert_eq!(targets, ["appimage", "deb", "msi"]);
    // every resource the installer carries exists in the repository
    for (from, to) in bundle["resources"].as_object().unwrap() {
        assert!(
            root("crates/coach-desktop").join(from).exists(),
            "{from} is missing"
        );
        assert!(to.as_str().unwrap().starts_with("licences/"));
    }
    let licence = text("crates/coach-desktop/resources/COPYING-stockfish.txt");
    assert!(licence.contains("GNU GENERAL PUBLIC LICENSE") && licence.contains("Version 3"));
    // the day-to-day build has no sidecar and no signing, so cargo build and the tests need neither
    let base = json("crates/coach-desktop/tauri.conf.json");
    assert_eq!(base["bundle"]["active"], false);
    assert!(base["bundle"].get("externalBin").is_none());
}

#[test]
fn s9_1_the_sidecar_script_pins_a_checksum_for_each_target() {
    let script = text("scripts/get-stockfish.sh");
    for asset in [
        "stockfish-linux-x86-64-universal.tar.gz",
        "stockfish-windows-x86-64-universal.zip",
        "stockfish-macos-universal.tar.gz",
    ] {
        let line = script
            .lines()
            .find(|l| l.contains(asset) && l.contains(") echo \""))
            .unwrap_or_else(|| panic!("no checksum for {asset}"));
        let digest = line.split('"').nth(1).unwrap();
        assert_eq!(digest.len(), 64, "{asset}");
        assert!(digest.chars().all(|c| c.is_ascii_hexdigit()), "{asset}");
    }
    assert!(script.contains("Checksum mismatch") && script.contains("exit 1"));
    assert!(script.contains("--sidecar") && script.contains("stockfish-$sidecar_triple$ext"));
}

#[test]
fn s9_4_the_updater_reads_latest_json_from_the_release_and_the_key_comes_from_secrets() {
    let base = json("crates/coach-desktop/tauri.conf.json");
    let updater = &base["plugins"]["updater"];
    let endpoint = updater["endpoints"][0].as_str().unwrap();
    assert_eq!(
        endpoint,
        "https://github.com/rudra-vis/rookshetra/releases/latest/download/latest.json"
    );
    assert!(updater["pubkey"].as_str().is_some_and(|k| !k.is_empty()));
    let workflow = text(".github/workflows/release.yml");
    assert!(workflow.contains("secrets.TAURI_SIGNING_PRIVATE_KEY }}"));
    assert!(workflow.contains("secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD"));
    assert!(workflow.contains("vars.TAURI_UPDATER_PUBKEY"));
    assert!(
        workflow.contains("UPDATER_PUBLIC_KEY_SET_BY_THE_RELEASE_BUILD"),
        "the placeholder is checked for"
    );
    // the private key is never written into the repository
    assert!(!text("crates/coach-desktop/tauri.release.conf.json").contains("PRIVATE"));
}

#[test]
fn s9_3_s9_9_the_workflow_builds_each_os_and_fails_when_an_installed_app_fails_its_smoke_test() {
    let workflow = text(".github/workflows/release.yml");
    assert!(workflow.contains("tags: [\"v*\"]"));
    for needle in [
        // by number: `ubuntu-latest` moves on, and older systems would no longer start the app
        "os: ubuntu-24.04",
        "os: windows-latest",
        "bundles: appimage,deb",
        "bundles: msi",
        "releaseDraft: true",
        "get-stockfish.sh --sidecar",
    ] {
        assert!(workflow.contains(needle), "{needle}");
    }
    assert!(!workflow.contains("releaseDraft: false"));
    // each install check runs the installed app and fails on anything but ok:true
    assert_eq!(workflow.matches("--smoke-test").count(), 3);
    assert_eq!(workflow.matches("\"ok\":true").count(), 3);
    assert!(workflow.contains("-notmatch '\"ok\":true'"));
    assert!(workflow.contains("$run.ExitCode -ne 0"));
    // the smoke tests are not allowed to be skipped or to pass on failure
    assert!(!workflow.contains("continue-on-error"));
    assert!(!workflow.contains("|| true"));
}

#[test]
fn s9_8_the_versions_agree_and_the_licence_files_exist() {
    let conf = json("crates/coach-desktop/tauri.conf.json");
    assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
    assert!(text("LICENSE").contains("GNU GENERAL PUBLIC LICENSE"));
    let third = text("THIRD_PARTY.md");
    assert!(third.contains("Stockfish") && third.contains("cm-chessboard"));
    assert!(text("Cargo.toml").contains("license = \"GPL-3.0-or-later\""));
}

/// B-050 (escaped from Step 8): the board's piece sprite is downloaded with an XMLHttpRequest, which
/// the Content-Security-Policy governs through `connect-src`. With `ipc:` and no `'self'` the real
/// window drew empty squares, while every browser test (which has no CSP) passed.
#[test]
fn b050_the_policy_lets_the_window_load_its_own_files() {
    let conf = json("crates/coach-desktop/tauri.conf.json");
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    let directive = |name: &str| {
        csp.split(';')
            .map(str::trim)
            .find(|d| d.starts_with(&format!("{name} ")))
            .unwrap_or_else(|| panic!("no {name} in {csp}"))
            .to_owned()
    };
    assert!(directive("connect-src").contains("'self'"), "{csp}");
    assert!(
        directive("connect-src").contains("ipc:"),
        "the commands still work: {csp}"
    );
    assert!(directive("img-src").contains("'self'"), "{csp}");
    // the policy must not become a way around itself
    for bad in ["'unsafe-eval'", "http://*", "https://*", " * "] {
        assert!(!csp.contains(bad), "{bad} in {csp}");
    }
    let dev = conf["app"]["security"]["devCsp"].as_str().unwrap();
    assert!(
        dev.contains("connect-src") && dev.contains("'self'"),
        "{dev}"
    );
}
