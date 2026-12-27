//! Step 6: `coach puzzles next`, `coach puzzles solve`, `coach due` and `coach openings`, with a
//! scripted fake UCI engine (crates/coach-adapters/tests/fake_uci.sh, `map:` mode) and a real
//! SQLite file.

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

/// e4, e5, Qh5: the user (White) plays Qh5 at ply 2, a mistake; Nf3 was best.
const MOVES: [&str; 3] = ["e2e4", "e7e5", "d1h5"];

fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn game() -> StoredGame {
    let f = fens();
    StoredGame {
        user: UserId(LOCAL_USER.into()),
        source: SourceName::Lichess,
        source_id: "g1".into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: "ann".into(),
        black: "bob".into(),
        my_color: Some(Color::White),
        result: GameResult::WhiteWins,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: coach_core::details::GameDetails::default(),
        plies: MOVES
            .iter()
            .zip(["e4", "e5", "Qh5"])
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

/// What the fake engine says. Position before ply 2 (the puzzle): Nf3 is +50, d4 is -300 (two
/// lines). After d2d4 the opponent stands at -45 (so we are at +45); after Qh5 at +300.
fn map_file(dir: &Path) -> PathBuf {
    let f = fens();
    let after_d4 = f[2].after_uci("d2d4").unwrap();
    let rows = [
        (
            f[2].0.clone(),
            "info depth 10 multipv 1 score cp 50 pv g1f3 b8c6;info depth 10 multipv 2 score cp -300 pv d2d4 e5d4;bestmove g1f3".to_owned(),
        ),
        (
            after_d4.0,
            "info depth 10 score cp -45 pv e5d4;bestmove e5d4".to_owned(),
        ),
        (
            f[3].0.clone(),
            "info depth 10 score cp 300 pv g8f6;bestmove g8f6".to_owned(),
        ),
        // Step 10ap: the same puzzle with the colours swapped, one clear answer again
        (
            swapped_puzzle().fen.0,
            "info depth 10 multipv 1 score cp 50 pv g8f6 b1c3;info depth 10 multipv 2 score cp -300 pv d7d5 e2e4;bestmove g8f6".to_owned(),
        ),
    ];
    let text: String = rows
        .iter()
        .map(|(fen, answer)| format!("{fen}\t{answer}\n"))
        .collect();
    let path = dir.join("answers.tsv");
    std::fs::write(&path, text).unwrap();
    path
}

/// The puzzle position (before ply 2) and its line, with the colours swapped.
fn swapped_puzzle() -> coach_core::variants::Variant {
    coach_core::variants::colour_swap(&fens()[2], &["g1f3".to_owned(), "b8c6".to_owned()]).unwrap()
}

struct Setup {
    // kept so the temporary directory lives as long as the test
    _dir: tempfile::TempDir,
    config: PathBuf,
    db: PathBuf,
}

/// A database with the analysed game (the mistake labelled) unless `empty`.
async fn setup(empty: bool) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let map = map_file(dir.path());
    let fake =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../coach-adapters/tests/fake_uci.sh");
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
    std::fs::write(
        &config,
        format!("stockfish_path = {sf:?}\nanalysis_depth = 10\n"),
    )
    .unwrap();
    let db = dir.path().join("coach.db");
    let store = SqliteStore::open(&db).await.unwrap();
    if !empty {
        let id = store.save_game(&game()).await.unwrap().id;
        let rows: Vec<PlyEval> = (0..=3)
            .map(|p| PlyEval {
                label: (p == 2).then_some(MoveLabel::Mistake),
                depth: 10,
                best_uci: Some("g1f3".into()),
                ..PlyEval::bare(p, Eval::Cp(0))
            })
            .collect();
        store.save_ply_evals(id, &rows).await.unwrap();
    }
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

const DAY0: &str = "2026-11-16";

#[tokio::test]
async fn s6_13_next_builds_puzzles_and_shows_the_first_one() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "searched 1 of your mistakes: 1 new, 0 without",
        ))
        .stdout(predicate::str::contains(
            "puzzle 1: White to move (move 2., game 1)",
        ))
        .stdout(predicate::str::contains("  8  r n b q k b n r"))
        .stdout(predicate::str::contains(format!("FEN: {}", fens()[2].0)))
        .stdout(predicate::str::contains("coach puzzles solve 1 <move>"));
    // the second run searches nothing and shows the same puzzle
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("searched").not())
        .stdout(predicate::str::contains("puzzle 1: White to move"));
}

#[tokio::test]
async fn s6_13_next_without_puzzles_says_how_to_get_some() {
    let s = setup(true).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("no puzzles yet"))
        .stdout(predicate::str::contains("coach analyze --all"));
}

#[tokio::test]
async fn s6_14_the_best_move_is_correct_and_needs_no_engine() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    // a config whose engine does not exist: the best move is judged without it
    let broken = s.config.with_file_name("broken.toml");
    std::fs::write(&broken, "stockfish_path = \"/nonexistent/stockfish\"\n").unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .args(["puzzles", "solve", "1", "G1F3", "--today", DAY0, "--config"])
        .arg(&broken)
        .arg("--db")
        .arg(&s.db)
        .assert()
        .success()
        .stdout(predicate::str::starts_with("correct: Nf3 is the best move"))
        .stdout(predicate::str::contains(
            "review scheduled (first try, quality 5): due tomorrow (2026-11-17)",
        ));
}

#[tokio::test]
async fn s6_14_a_wrong_move_shows_the_better_move_and_counts_a_miss() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "solve", "1", "d1h5", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("wrong: Qh5 gives up"))
        .stdout(predicate::str::contains("the better move was Nf3 (g1f3)"))
        .stdout(predicate::str::contains(
            "wrong answers so far: 1 of 3; try again",
        ));
    // still due today, and the miss is shown
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("wrong answers so far: 1 of 3"));
    // the right answer after a miss is quality 3
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("after wrong answers, quality 3"));
}

#[tokio::test]
async fn s6_14_three_wrong_answers_fail_the_puzzle() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    for round in 1..=3 {
        let out = coach(&s, &["puzzles", "solve", "1", "d1h5", "--today", DAY0])
            .assert()
            .success();
        let text = String::from_utf8(out.get_output().stdout.clone()).unwrap();
        if round < 3 {
            assert!(
                text.contains(&format!("wrong answers so far: {round} of 3")),
                "{text}"
            );
        } else {
            assert!(text.contains("3 wrong answers: it starts over"), "{text}");
            assert!(text.contains("quality 1): due tomorrow"), "{text}");
        }
    }
}

#[tokio::test]
async fn s6_14_another_good_move_is_accepted_within_the_margin() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    // d4 leaves us at +45 against +50: a drop under 1 point
    coach(&s, &["puzzles", "solve", "1", "d2d4", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("correct: d4 also works"))
        .stdout(predicate::str::contains("the best move was Nf3"));
}

#[tokio::test]
async fn s6_14_an_illegal_move_or_unknown_puzzle_is_an_error_and_counts_for_nothing() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "solve", "1", "e2e5", "--today", DAY0])
        .assert()
        .failure()
        .stderr(predicate::str::contains("is not a legal move here"))
        .stderr(predicate::str::contains("not counted as an answer"));
    coach(&s, &["puzzles", "solve", "99", "g1f3", "--today", DAY0])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no puzzle 99"));
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", "soon"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "--today must look like 2026-11-16",
        ));
    // no miss was recorded by the illegal move
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("wrong answers so far").not());
}

#[tokio::test]
async fn s6_16_due_lists_today_and_the_schedule_moves_it() {
    let s = setup(true).await;
    coach(&s, &["due", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("no puzzles yet"));
    drop(s);

    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["due", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("1 puzzle due today"))
        .stdout(predicate::str::contains("new"))
        .stdout(predicate::str::contains("start with: coach puzzles next"));
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["due", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "nothing due today; the next puzzle is due tomorrow (2026-11-17)",
        ));
    coach(&s, &["due", "--today", "2026-11-17"])
        .assert()
        .success()
        .stdout(predicate::str::contains("1 puzzle due today"))
        .stdout(predicate::str::contains("1 in a row, last gap 1 day"));
    // solving again on the due day: the gap becomes 6 days, as SM-2 says
    coach(
        &s,
        &["puzzles", "solve", "1", "g1f3", "--today", "2026-11-17"],
    )
    .assert()
    .success()
    .stdout(predicate::str::contains("due in 6 days (2026-11-23)"));
    coach(&s, &["puzzles", "next", "--today", "2026-11-18"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "nothing due today; the next puzzle is due in 5 days (2026-11-23)",
        ));
}

#[tokio::test]
async fn s6_15_openings_lists_the_users_opening_with_games_and_score() {
    let s = setup(false).await;
    coach(&s, &["openings"])
        .assert()
        .success()
        .stdout(predicate::str::contains("opening"))
        .stdout(predicate::str::contains(
            "King's Pawn Game: Wayward Queen Attack",
        ))
        .stdout(predicate::str::contains("1-0-0"))
        .stdout(predicate::str::contains("100%"))
        .stdout(predicate::str::contains("1 opening over 1 game;"));
}

#[tokio::test]
async fn s6_15_openings_without_games_says_how_to_import() {
    let s = setup(true).await;
    coach(&s, &["openings"])
        .assert()
        .success()
        .stdout(predicate::str::contains("coach import"));
}

#[tokio::test]
async fn s6_17_the_commands_work_on_the_local_user_only() {
    let s = setup(false).await;
    // a puzzle-worthy game of another user is never offered
    let store = SqliteStore::open(&s.db).await.unwrap();
    let mut other = game();
    other.user = UserId("somebody".into());
    other.source_id = "other".into();
    let id = store.save_game(&other).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| PlyEval {
            label: (p == 2).then_some(MoveLabel::Blunder),
            depth: 10,
            ..PlyEval::bare(p, Eval::Cp(0))
        })
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    drop(store);
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("searched 1 of your mistakes"));
}

#[tokio::test]
async fn s6_14_answering_a_puzzle_that_is_not_due_is_practice_and_changes_nothing() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("due tomorrow (2026-11-17)"));
    // the same day, again: right and wrong answers are judged but not recorded
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("correct: Nf3 is the best move"))
        .stdout(predicate::str::contains(
            "not due until tomorrow (2026-11-17): this was practice",
        ))
        .stdout(predicate::str::contains("review scheduled").not());
    coach(&s, &["puzzles", "solve", "1", "d1h5", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("wrong: Qh5"))
        .stdout(predicate::str::contains("this was practice"))
        .stdout(predicate::str::contains("wrong answers so far").not());
    // the schedule is exactly what the first answer made it: one repetition, a gap of one day
    coach(&s, &["due", "--today", "2026-11-17"])
        .assert()
        .success()
        .stdout(predicate::str::contains("1 in a row, last gap 1 day"));
}

// ---- Step 10m: a puzzle can take more than one move ----

const MATE_IN_TWO: &str = "k7/8/2K5/8/8/8/8/5Q2 w - - 0 1";

/// The scripted game plus a second puzzle (ply 1, number 2): 1. Qf7 Kb8 2. Qb7#.
async fn with_two_move_puzzle() -> Setup {
    let s = setup(false).await;
    let store = SqliteStore::open(&s.db).await.unwrap();
    let day = time::Date::from_calendar_date(2026, time::Month::November, 16).unwrap();
    // puzzle 1 is built by `puzzles next`; save puzzle 2 after it so the numbers are stable
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    store
        .add_puzzle(
            &UserId(LOCAL_USER.into()),
            &NewPuzzle {
                kind: coach_core::model::PuzzleKind::Mistake,
                game: GameId(1),
                ply: 1,
                fen: Fen(MATE_IN_TWO.into()),
                best_uci: "f1f7".into(),
                line: vec!["f1f7".into(), "a8b8".into(), "f7b7".into()],
                best_eval: Eval::Mate(2),
            },
        )
        .await
        .unwrap();
    store
        .add_review(
            &UserId(LOCAL_USER.into()),
            ReviewItem::new(GameId(1), 1, day),
        )
        .await
        .unwrap();
    s
}

#[tokio::test]
async fn s10m_6_next_shows_the_story_and_how_many_moves_a_puzzle_takes() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "From your game vs bob, 14 Nov 2023, move 2: you played Qh5 (Mistake).",
        ));
    let s = with_two_move_puzzle().await;
    // answer puzzle 1 so the two-move one is the oldest due
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("puzzle 2:"))
        .stdout(predicate::str::contains(
            "this puzzle takes 2 moves; the app answers between them",
        ));
}

#[tokio::test]
async fn s10m_6_solve_takes_the_moves_in_order_and_schedules_once_at_the_end() {
    let s = with_two_move_puzzle().await;
    // one move of two: where it stands, and nothing is scheduled
    coach(&s, &["puzzles", "solve", "2", "f1f7", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "correct: Qf7 keeps the win; the app replies Kb8",
        ))
        .stdout(predicate::str::contains("step 2 of 2"))
        .stdout(predicate::str::contains("review scheduled").not());
    // both moves: one answer, scheduled
    coach(
        &s,
        &["puzzles", "solve", "2", "f1f7", "f7b7", "--today", DAY0],
    )
    .assert()
    .success()
    .stdout(predicate::str::contains("correct: Qb7# is the best move"))
    .stdout(predicate::str::contains(
        "review scheduled (first try, quality 5)",
    ));
}

#[tokio::test]
async fn s10m_6_moves_given_after_the_puzzle_has_ended_are_not_used() {
    let s = with_two_move_puzzle().await;
    coach(
        &s,
        &[
            "puzzles", "solve", "2", "f1f7", "f7b7", "b8a8", "--today", DAY0,
        ],
    )
    .assert()
    .success()
    .stdout(predicate::str::contains("the moves after it were not used"));
}

// ---------- Step 10n ----------

#[tokio::test]
async fn s10n_5_list_shows_the_sections_and_the_streak_grows_with_a_scheduled_answer() {
    let s = with_two_move_puzzle().await;
    coach(&s, &["puzzles", "list", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("reviews due: 0"))
        .stdout(predicate::str::contains("new: 2"))
        .stdout(predicate::str::contains("missed wins: 0"))
        .stdout(predicate::str::contains("streak: 0 days"));
    // a scheduled answer: the puzzle leaves New, the streak is one day
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "list", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("new: 1"))
        .stdout(predicate::str::contains("later: 1"))
        .stdout(predicate::str::contains("streak: 1 day"));
}

/// Themes on the plies of the two puzzles (ply 1 a fork, ply 2 a pin), as the facts rebuild saves them.
async fn save_themes(s: &Setup) {
    use coach_core::movefacts::{FACTS_VERSION, MoveFacts, MoveKinds, Phase, Piece};
    let store = SqliteStore::open(&s.db).await.unwrap();
    let row = |ply: u32, themes: u8| MoveFacts {
        ply,
        piece: Piece::Queen,
        kinds: MoveKinds::default(),
        phase: Phase::Opening,
        clock_share: None,
        gap: None,
        difficulty: 0,
        only_move: false,
        reason: None,
        turning_point: false,
        themes,
    };
    store
        .save_move_facts(
            GameId(1),
            FACTS_VERSION,
            &[
                row(1, coach_core::themes::FORK),
                row(2, coach_core::themes::PIN),
            ],
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn s10o_11_list_counts_the_themes_and_filters_by_one() {
    let s = with_two_move_puzzle().await;
    save_themes(&s).await;
    coach(&s, &["puzzles", "list", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("themes: fork 1, pin 1"))
        .stdout(predicate::str::contains("new: 2"));
    // one theme keeps one puzzle; the theme line still counts all of them
    coach(&s, &["puzzles", "list", "--theme", "fork", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("new: 1"))
        .stdout(predicate::str::contains("next: 2"))
        .stdout(predicate::str::contains("themes: fork 1, pin 1"));
    // a theme nobody has gives an empty hub, not an error; a word that is no theme is refused
    coach(
        &s,
        &["puzzles", "list", "--theme", "mate_in_1", "--today", DAY0],
    )
    .assert()
    .success()
    .stdout(predicate::str::contains("new: 0"));
    coach(
        &s,
        &["puzzles", "list", "--theme", "skewer", "--today", DAY0],
    )
    .assert()
    .failure()
    .stderr(predicate::str::contains("no theme called skewer"));
}

#[tokio::test]
async fn s10ap_11_looks_builds_and_checks_them_and_next_and_solve_use_the_look() {
    let s = setup(false).await;
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success();
    coach(&s, &["puzzles", "looks", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("looks kept: 1"))
        .stdout(predicate::str::contains("looks dropped"))
        .stdout(predicate::str::contains("Punish it puzzles made: 0"))
        .stdout(predicate::str::contains("searches: 1 in"));
    // the second run asks the engine nothing
    coach(&s, &["puzzles", "looks", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("looks kept: 0"))
        .stdout(predicate::str::contains("searches: 0 in"));
    // the first sight is as played, and the first scheduled answer moves the look on
    coach(&s, &["puzzles", "next", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("picture:").not())
        .stdout(predicate::str::contains(format!("FEN: {}", fens()[2].0)));
    coach(&s, &["puzzles", "solve", "1", "g1f3", "--today", DAY0])
        .assert()
        .success()
        .stdout(predicate::str::contains("review scheduled"));
    let later = "2026-11-20";
    let swapped = swapped_puzzle();
    coach(&s, &["puzzles", "next", "--today", later])
        .assert()
        .success()
        .stdout(predicate::str::contains("picture: colour swapped"))
        .stdout(predicate::str::contains(format!("FEN: {}", swapped.fen.0)))
        .stdout(predicate::str::contains(
            "From your game vs bob, 14 Nov 2023, move 2.",
        ))
        .stdout(predicate::str::contains("Black to move"));
    // the swapped answer is judged and scheduled as the same item
    coach(&s, &["puzzles", "solve", "1", "g8f6", "--today", later])
        .assert()
        .success()
        .stdout(predicate::str::contains("correct: Nf6 is the best move"))
        .stdout(predicate::str::contains("review scheduled"));
    // and the hub names the section
    coach(&s, &["puzzles", "list", "--today", later])
        .assert()
        .success()
        .stdout(predicate::str::contains("punish it: 0"));
}
