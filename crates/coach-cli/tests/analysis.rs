//! Step 5: `coach analyze`, `coach report` and `coach compare-lichess`, with a scripted fake UCI
//! engine (crates/coach-adapters/tests/fake_uci.sh, `map:` mode) and a real SQLite file.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use coach_adapters::sqlite::SqliteStore;
use coach_core::model::*;
use coach_core::ports::Store;
use predicates::prelude::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

const MOVES: [&str; 4] = ["e2e4", "e7e5", "g1f3", "b8c6"];

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn game(pgn: &str, source: SourceName) -> StoredGame {
    let f = fens();
    StoredGame {
        user: UserId(LOCAL_USER.into()),
        source,
        source_id: "g1".into(),
        pgn: pgn.into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: "ann".into(),
        black: "bob".into(),
        my_color: Some(Color::Black),
        result: GameResult::Unfinished,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: coach_core::details::GameDetails::default(),
        plies: MOVES
            .iter()
            .zip(["e4", "e5", "Nf3", "Nc6"])
            .enumerate()
            .map(|(i, (uci, san))| Ply {
                san: san.into(),
                uci: (*uci).into(),
                fen_before: f[i].clone(),
                clock_ms: None,
            })
            .collect(),
    }
}

/// What the fake engine says at each position, from the side to move. Black's Nc6 (ply 3)
/// is a blunder; `last` is the score of the final position (White to move).
fn map_file(dir: &Path, last: i32) -> PathBuf {
    let f = fens();
    let rows = [
        (30, "e2e4 e7e5"),
        (-30, "e7e5 g1f3"),
        (30, "g1f3 b8c6"),
        (-30, "f8c5 f1b5"),
        (last, "f1b5 a7a6"),
    ];
    let text: String = rows
        .iter()
        .enumerate()
        .map(|(i, (cp, pv))| {
            let best = pv.split(' ').next().unwrap();
            format!(
                "{}\tinfo depth 10 score cp {cp} pv {pv};bestmove {best}\n",
                f[i].0
            )
        })
        .collect();
    let path = dir.join("answers.tsv");
    std::fs::write(&path, text).unwrap();
    path
}

struct Setup {
    // kept so the temporary directory lives as long as the test
    _dir: tempfile::TempDir,
    config: PathBuf,
    db: PathBuf,
}

fn setup(pgn: &str, source: SourceName, last: i32) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let map = map_file(dir.path(), last);
    let fake = manifest().join("../coach-adapters/tests/fake_uci.sh");
    let sf = dir.path().join("stockfish");
    std::fs::write(
        &sf,
        format!(
            "#!/bin/sh\nexec sh {fake:?} 'map:{}' ok - -\n",
            map.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&sf, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = dir.path().join("coach.toml");
    std::fs::write(&config, format!("stockfish_path = {sf:?}\n")).unwrap();
    let db = dir.path().join("coach.db");
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let store = SqliteStore::open(&db).await.unwrap();
        store.save_game(&game(pgn, source)).await.unwrap();
    });
    Setup {
        _dir: dir,
        config,
        db,
    }
}

fn coach(s: &Setup, args: &[&str]) -> Command {
    let mut c = Command::cargo_bin("coach").unwrap();
    c.args(args)
        .arg("--config")
        .arg(&s.config)
        .arg("--db")
        .arg(&s.db);
    c
}

fn evals(s: &Setup) -> Vec<PlyEval> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let store = SqliteStore::open(&s.db).await.unwrap();
        store.ply_evals(GameId(1)).await.unwrap()
    })
}

const PLAIN: &str = "1. e4 e5 2. Nf3 Nc6 *";
const WITH_EVALS: &str = "1. e4 { [%eval 0.3] } 1... e5 { [%eval 0.3] } 2. Nf3 { [%eval 0.3] } 2... Nc6 { [%eval 4.5] } *";

#[test]
fn s5_9_analyze_all_saves_evals_and_prints_a_summary() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "analysed 1 game: 5 positions searched, 0 already done",
        ))
        .stdout(predicate::str::contains(
            "0 inaccuracies, 0 mistakes, 1 blunder",
        ));
    let rows = evals(&s);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[3].label, Some(MoveLabel::Blunder));
    assert_eq!(rows[3].best_uci.as_deref(), Some("f8c5"));
    assert_eq!(rows[0].eval, Eval::Cp(30));
    assert_eq!(
        rows[1].eval,
        Eval::Cp(30),
        "Black to move at -30 is +30 for White"
    );
    assert!(
        rows.iter().all(|r| r.depth == 16),
        "the default depth from the config"
    );
}

#[test]
fn s5_9_a_second_run_does_no_engine_work() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze", "--all"]).assert().success();
    coach(&s, &["analyze", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains("every game is already analysed"));
}

#[test]
fn s5_9_game_and_depth_flags() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze", "--game", "1", "--depth", "9"])
        .assert()
        .success()
        .stdout(predicate::str::contains("analysed 1 game"));
    assert!(evals(&s).iter().all(|r| r.depth == 9));
}

#[test]
fn s5_9_bad_arguments_and_unknown_games_are_clear_errors() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("choose one: --all or --game"));
    coach(&s, &["analyze", "--all", "--game", "1"])
        .assert()
        .failure();
    coach(&s, &["analyze", "--all", "--depth", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--depth must be at least 1"));
    coach(&s, &["analyze", "--game", "99"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("game 99 failed"));
}

#[test]
fn s5_9_a_missing_engine_is_a_failed_game_not_a_crash() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    std::fs::write(&s.config, "stockfish_path = \"/nonexistent/sf\"\n").unwrap();
    coach(&s, &["analyze", "--all"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("game 1 failed"))
        .stdout(predicate::str::contains("analysed 0").not())
        .stdout(predicate::str::contains("make stockfish"));
}

#[test]
fn s5_9_an_empty_database_says_how_to_import() {
    let dir = tempfile::tempdir().unwrap();
    let s = Setup {
        config: dir.path().join("coach.toml"),
        db: dir.path().join("coach.db"),
        _dir: dir,
    };
    coach(&s, &["analyze", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains("coach import"));
    coach(&s, &["report"])
        .assert()
        .success()
        .stdout(predicate::str::contains("coach analyze --all"));
}

#[test]
fn s5_10_report_lists_the_worst_move_with_the_better_one() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze", "--all"]).assert().success();
    coach(&s, &["report"])
        .assert()
        .success()
        .stdout(predicate::str::contains("2..."))
        .stdout(predicate::str::contains("Nc6"))
        .stdout(predicate::str::contains("Bc5"))
        .stdout(predicate::str::contains("blunder"))
        .stdout(predicate::str::contains("ann"))
        .stdout(predicate::str::contains("worst 1 of 1 analysed games"));
}

#[test]
fn s10a_17_report_with_a_game_id_prints_accuracy_and_grade_counts() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    // not analysed yet: say what to run
    coach(&s, &["report", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("game 1 is not fully analysed yet"))
        .stdout(predicate::str::contains("coach analyze --game 1"));
    coach(&s, &["analyze", "--all"]).assert().success();
    let out = coach(&s, &["report", "1"]).assert().success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(
        text.contains("game 1: ann vs bob (you), 2023-11-14"),
        "{text}"
    );
    // one row for accuracy and one for each of the ten grades, in order
    let names = [
        "accuracy",
        "brilliant",
        "great",
        "best",
        "excellent",
        "good",
        "book",
        "inaccuracy",
        "mistake",
        "miss",
        "blunder",
    ];
    let rows: Vec<&str> = text
        .lines()
        .skip(3) // the title, a blank line and the White / Black header
        .take(names.len())
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert_eq!(rows, names, "{text}");
    // the four scripted moves are an opening from the book: two Book moves each, 100 accuracy
    let book = text.lines().find(|l| l.starts_with("book")).unwrap();
    assert_eq!(
        book.split_whitespace().collect::<Vec<_>>(),
        ["book", "2", "2"]
    );
    let accuracy = text.lines().find(|l| l.starts_with("accuracy")).unwrap();
    assert_eq!(
        accuracy.split_whitespace().collect::<Vec<_>>(),
        ["accuracy", "100.0", "100.0"]
    );
    assert!(text.contains("not chess.com's number"));
    assert!(
        text.contains("analysed before the runner-up was stored"),
        "{text}"
    );
    // the old report is untouched next to it
    coach(&s, &["report"])
        .assert()
        .success()
        .stdout(predicate::str::contains("worst 1 of 1 analysed games"));
}

#[test]
fn s10a_17_report_for_an_unknown_game_is_a_clear_error() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["report", "99"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no game with id 99"));
}

#[test]
fn s5_10_report_before_analysing_says_so() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["report"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no analysed games yet"));
}

#[test]
fn s5_11_without_lichess_analysis_it_says_why() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["analyze", "--all"]).assert().success();
    coach(&s, &["compare-lichess"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "none of your 1 Lichess games carries Lichess's own analysis",
        ));
    // a Chess.com game never counts
    let c = setup(WITH_EVALS, SourceName::ChessCom, 450);
    coach(&c, &["compare-lichess"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no Lichess games imported"));
}

#[test]
fn s5_11_agreement_is_reported_and_passes_at_90_percent() {
    let s = setup(WITH_EVALS, SourceName::Lichess, 450);
    coach(&s, &["compare-lichess"])
        .assert()
        .success()
        .stdout(predicate::str::contains("none is analysed here yet"));
    coach(&s, &["analyze", "--all"]).assert().success();
    coach(&s, &["compare-lichess"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Lichess blunders on your moves: 1",
        ))
        .stdout(predicate::str::contains("100.0% (need 90%): OK"));
}

#[test]
fn s5_11_a_disagreement_is_listed_and_fails() {
    // our engine sees nothing wrong with Nc6 (the last position stays at -30 for Black = +30)
    let s = setup(WITH_EVALS, SourceName::Lichess, 30);
    coach(&s, &["analyze", "--all"]).assert().success();
    coach(&s, &["compare-lichess"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("mismatch: game 1 move 2... Nc6"))
        .stdout(predicate::str::contains("0.0% (need 90%): BELOW"));
}

#[test]
fn s10an_23_facts_prints_one_line_per_move() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["facts", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("game 1 is not fully analysed yet"))
        .stdout(predicate::str::contains("coach analyze --game 1"));
    coach(&s, &["analyze", "--all"]).assert().success();
    let out = coach(&s, &["facts", "1"]).assert().success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    // the header names no player
    assert!(!text.contains("ann") && !text.contains("bob"), "{text}");
    assert!(text.starts_with("game 1: you are Black"), "{text}");
    let moves: Vec<&str> = text.lines().skip(3).take(4).collect();
    assert!(moves[0].starts_with("1.   "), "{text}");
    for (line, words) in moves.iter().zip([
        ["e4", "book", "pawn", "opening"],
        ["e5", "book", "pawn", "opening"],
        ["Nf3", "book", "knight", "opening"],
        ["Nc6", "book", "knight", "opening"],
    ]) {
        for word in words {
            assert!(line.split_whitespace().any(|w| w == word), "{word}: {line}");
        }
    }
    coach(&s, &["facts", "99"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no game with id 99"));
    // exactly one of a game or --summary
    coach(&s, &["facts"]).assert().failure();
    coach(&s, &["facts", "1", "--summary"]).assert().failure();
}

#[test]
fn s10an_24_facts_summary_prints_the_users_reasons() {
    let s = setup(PLAIN, SourceName::Lichess, 450);
    coach(&s, &["facts", "--summary"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no analysed games yet"));
    coach(&s, &["analyze", "--all"]).assert().success();
    let out = coach(&s, &["facts", "--summary"]).assert().success();
    let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(
        text.contains("own games: 1; your moves: 2; weak: 0"),
        "{text}"
    );
    for reason in coach_core::movefacts::MistakeReason::ALL {
        assert!(text.contains(reason.label()), "{text}");
    }
    assert!(
        text.contains("left out: 0 study games, 0 games against the engine"),
        "{text}"
    );
    coach(&s, &["facts", "--time"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "facts of 1 game (4 moves) made in",
        ));
}
