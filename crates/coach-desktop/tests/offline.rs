//! Step 9: the analysis and puzzle paths never build an HTTP client. Three layers:
//! coach-core has no HTTP library at all; the Rust code of those paths never names one of the
//! sites' clients; and only the import code and the update button create one.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

fn read(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The text of the function that starts at the line containing `signature`, up to the next
/// function or the end of the file (functions start at the left margin or one indent in).
fn body_of(source: &str, signature: &str) -> String {
    let start = source
        .find(signature)
        .unwrap_or_else(|| panic!("{signature} not found"));
    let rest = &source[start + signature.len()..];
    let end = [
        "\npub async fn ",
        "\npub fn ",
        "\nasync fn ",
        "\nfn ",
        "\n    pub async fn ",
        "\n    pub fn ",
        "\n    async fn ",
        "\n    fn ",
    ]
    .iter()
    .filter_map(|m| rest.find(m))
    .min()
    .unwrap_or(rest.len());
    rest[..end].to_owned()
}

const HTTP_WORDS: [&str; 6] = [
    "reqwest",
    "hyper",
    "ureq",
    "PoliteClient",
    "LichessSource",
    "ChessComSource",
];

#[test]
fn s9_10_coach_core_has_no_http_library() {
    let manifest = read("../coach-core/Cargo.toml");
    for word in [
        "reqwest",
        "hyper",
        "ureq",
        "isahc",
        "surf",
        "attohttpc",
        "curl",
    ] {
        assert!(!manifest.contains(word), "coach-core depends on {word}");
    }
}

#[test]
fn s9_10_the_analysis_and_puzzle_paths_name_no_http_client() {
    let commands = read("src/commands.rs");
    for signature in [
        "pub async fn analyse_job",
        "pub async fn list_puzzles",
        "pub async fn get_puzzle",
        "pub async fn puzzle_hint",
        "pub async fn puzzle_solution",
        "pub async fn answer_puzzle",
        "pub async fn review_game",
        "pub async fn openings_report",
        "pub async fn weakness_profile",
        "pub async fn progress_page",
        "pub async fn today_page",
        "pub async fn mark_reviewed",
        "pub async fn set_star",
        "pub async fn search_moments",
        "pub async fn moment_facets",
        "pub async fn dashboard",
    ] {
        let body = body_of(&commands, signature);
        assert!(
            body.lines().count() > 3,
            "{signature}: the scan found no body"
        );
        for word in HTTP_WORDS {
            assert!(!body.contains(word), "{signature} mentions {word}");
        }
        assert!(
            !body.contains("http://") && !body.contains("https://"),
            "{signature} names a URL"
        );
    }
    let state = read("src/state.rs");
    for signature in [
        "pub async fn open(",
        "pub async fn answer_puzzle",
        "async fn analysis_inner",
        "pub async fn analysis_job",
        "pub async fn app_info",
        "async fn engine_start_error",
    ] {
        let body = body_of(&state, signature);
        for word in ["reqwest", "PoliteClient", "LichessSource", "ChessComSource"] {
            assert!(!body.contains(word), "{signature} mentions {word}");
        }
    }
}

#[test]
fn s9_10_only_the_import_and_the_update_button_build_a_client() {
    let state = read("src/state.rs");
    // the two site clients are created in exactly one place: the import
    assert_eq!(state.matches("LichessSource::new").count(), 1);
    assert_eq!(state.matches("ChessComSource::new").count(), 1);
    let import = body_of(&state, "async fn import_inner");
    assert!(import.contains("LichessSource::new") && import.contains("ChessComSource::new"));

    // the updater is touched only by the two update commands in main.rs, never at start-up
    let main = read("src/main.rs");
    assert_eq!(main.matches(".updater()").count(), 2);
    for signature in ["async fn check_update", "async fn install_update"] {
        assert!(
            body_of(&main, signature).contains(".updater()"),
            "{signature}"
        );
    }
    assert!(!body_of(&main, "fn run_app").contains(".updater()"));
    assert!(!body_of(&main, "fn smoke_test").contains("updater"));
}
