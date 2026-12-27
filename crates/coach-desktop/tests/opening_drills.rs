//! Step 10q: opening drill lines through the app's functions (the lists, one line, a finished
//! run), the hard rule (a run never changes his game numbers) and a live check on a copy of the
//! real data.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::config::Config;
use coach_core::details::{GameDetails, Origin};
use coach_core::fakes::FakeStore;
use coach_core::grades::Grade;
use coach_core::model::{
    Color, Eval, Fen, GameResult, LOCAL_USER, Ply, PlyEval, START_FEN, SourceName, StoredGame,
    TimeControl, UserId,
};
use coach_core::ports::Store;
use coach_desktop::commands::{
    answer_drill, dashboard, drill_line, drill_lines, games_with_evals, opening_tree,
};
use time::{Date, Month, OffsetDateTime};

fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

fn today() -> Date {
    Date::from_calendar_date(2026, Month::December, 10).unwrap()
}

fn plies(moves: &[&str]) -> Vec<Ply> {
    let mut fen = Fen(START_FEN.into());
    let mut out = Vec::new();
    for uci in moves {
        out.push(Ply {
            san: fen.san_of(uci).unwrap(),
            uci: (*uci).into(),
            fen_before: fen.clone(),
            clock_ms: None,
        });
        fen = fen.after_uci(uci).unwrap();
    }
    out
}

/// A Scandinavian game of his as Black that ends 3...Qa5 4.d4, with the grade of his slip.
async fn save_scandinavian(store: &FakeStore, key: &str, origin: Origin, grade: Grade) {
    let moves = ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5", "d2d4"];
    let mut g = StoredGame {
        user: local(),
        source: SourceName::Lichess,
        source_id: key.into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: "bob".into(),
        black: "ann".into(),
        my_color: Some(Color::Black),
        result: GameResult::BlackWins,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: GameDetails {
            origin,
            ..GameDetails::default()
        },
        plies: plies(&moves),
    };
    g.details.opening_family = coach_core::openings::game_family(&g);
    let id = store.save_game(&g).await.unwrap().id;
    let mut evals: Vec<PlyEval> = (0..=moves.len())
        .map(|i| PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(0)))
        .collect();
    evals[5].grade = Some(grade);
    evals[5].best_uci = Some("d5d6".into());
    evals[5].depth = 14;
    store.save_ply_evals(id, &evals).await.unwrap();
}

async fn with_habit() -> FakeStore {
    let store = FakeStore::default();
    for key in ["a", "b", "c"] {
        save_scandinavian(&store, key, Origin::Own, Grade::Mistake).await;
    }
    store
}

#[tokio::test]
async fn s10q_10_the_tree_marks_the_slip_node_and_only_that_one() {
    let store = with_habit().await;
    let lines = drill_lines(&store, &local(), today()).await.unwrap();
    let family = lines.due[0].family.clone();
    let tree = opening_tree(&store, &local(), &family, "black")
        .await
        .unwrap();
    // every node, depth first, with the moves that lead to it
    fn marked(
        nodes: &[coach_api::screens::TreeNodeView],
        out: &mut Vec<(String, u32, u32, String)>,
    ) {
        for n in nodes {
            if let Some(m) = &n.slip {
                out.push((n.san.clone(), m.games, m.of, m.drill.clone()));
            }
            marked(&n.children, out);
        }
    }
    let mut found = Vec::new();
    marked(&tree.children, &mut found);
    assert_eq!(
        found,
        vec![("Qa5".to_owned(), 3, 3, lines.due[0].id.clone())],
        "one mark, on his usual slip, naming its drill"
    );
}

#[tokio::test]
async fn s10q_10_the_lists_one_line_and_a_finished_run() {
    let store = with_habit().await;
    let lines = drill_lines(&store, &local(), today()).await.unwrap();
    assert_eq!((lines.due.len(), lines.later.len()), (1, 0));
    let row = &lines.due[0];
    assert_eq!(
        row.text,
        "After 1.e4 d5 2.exd5 Qxd5 3.Nc3 you often play 3...Qa5."
    );
    assert_eq!(
        (row.slip_games, row.of_games, row.side.as_str()),
        (3, 3, "black")
    );
    assert!(
        !row.text.contains("Qd6") && !row.text.contains("Qd8"),
        "the answer is not told"
    );
    let line = drill_line(&store, &local(), &row.id, today())
        .await
        .unwrap();
    assert_eq!(line.path.len(), 5);
    assert_eq!(line.slip.san, "Qa5");
    assert_ne!(line.answer.uci, "d5a5");
    assert_eq!(line.source, "book");
    assert_eq!(
        line.fens.len(),
        line.follow.len() + 1,
        "one position per move after the question"
    );
    assert_eq!(
        line.path_fens.len(),
        line.path.len(),
        "one position per move of his usual line"
    );
    assert_eq!(
        line.path_fens.last().map(String::as_str),
        Some(line.fen.as_str()),
        "the last position of the path is the question"
    );
    assert!(!line.practice);
    // Step 10bi: the card says how often it was done; never yet
    assert_eq!((line.done, line.last_done.as_deref()), (0, None));
    // a clean run schedules it for tomorrow and counts for the streak
    assert!(store.puzzle_answer_days(&local()).await.unwrap().is_empty());
    let done = answer_drill(&store, &local(), &row.id, 0, today())
        .await
        .unwrap();
    assert_eq!(
        (done.quality, done.practice, done.next_due.as_str()),
        (5, false, "2026-12-11")
    );
    assert_eq!(
        store.puzzle_answer_days(&local()).await.unwrap(),
        vec![today()]
    );
    let played = drill_line(&store, &local(), &row.id, today())
        .await
        .unwrap();
    assert_eq!(
        (played.done, played.last_done.as_deref()),
        (1, Some("2026-12-10"))
    );
    let after = drill_lines(&store, &local(), today()).await.unwrap();
    assert_eq!((after.due.len(), after.later.len()), (0, 1));
    assert_eq!(after.later[0].due_on.as_deref(), Some("2026-12-11"));
    // another run today is practice: nothing moves, nothing is logged
    let again = answer_drill(&store, &local(), &row.id, 3, today())
        .await
        .unwrap();
    assert_eq!(
        (again.quality, again.practice, again.next_due.as_str()),
        (1, true, "2026-12-11")
    );
    assert_eq!(
        store.puzzle_answer_days(&local()).await.unwrap(),
        vec![today()]
    );
    // unknown lines and impossible miss counts are refused
    for bad in [
        answer_drill(&store, &local(), "black:e2e4", 0, today()).await,
        answer_drill(&store, &local(), &row.id, 4, today()).await,
    ] {
        assert!(bad.is_err());
    }
    assert!(drill_line(&store, &local(), "nope", today()).await.is_err());
}

#[tokio::test]
async fn s10q_5_study_engine_and_one_weak_game_make_no_line() {
    let store = FakeStore::default();
    save_scandinavian(&store, "a", Origin::Own, Grade::Mistake).await;
    save_scandinavian(&store, "b", Origin::Study, Grade::Mistake).await;
    save_scandinavian(&store, "c", Origin::Engine, Grade::Mistake).await;
    save_scandinavian(&store, "d", Origin::Own, Grade::Good).await;
    let lines = drill_lines(&store, &local(), today()).await.unwrap();
    assert!(lines.due.is_empty() && lines.later.is_empty(), "{lines:?}");
}

/// The hard rule: a run answers a line and moves nothing of his own: not the Dashboard, his
/// games, his puzzles or the reviews of his puzzles. Only the answers log (the streak) grows.
async fn his_numbers(store: &FakeStore) -> String {
    let dash = dashboard(store, &local(), today(), &Config::default().thresholds())
        .await
        .unwrap();
    let due = store.due_reviews(&local(), Date::MAX).await.unwrap();
    let puzzles = store.puzzles(&local()).await.unwrap();
    let games = format!("{:?}", store.latest_games(&local(), 50).await.unwrap());
    let evals = format!(
        "{:?}",
        games_with_evals(store, &local()).await.unwrap().len()
    );
    format!("{dash:?}\n{due:?}\n{puzzles:?}\n{games}\n{evals}")
}

#[tokio::test]
async fn s10q_8_runs_never_change_his_game_numbers() {
    let store = with_habit().await;
    let id = drill_lines(&store, &local(), today()).await.unwrap().due[0]
        .id
        .clone();
    let before = his_numbers(&store).await;
    for (n, misses) in [0, 1, 2, 3, 0].into_iter().enumerate() {
        let day = today() + time::Duration::days(i64::try_from(n * 3).unwrap());
        answer_drill(&store, &local(), &id, misses, day)
            .await
            .unwrap();
    }
    assert_eq!(his_numbers(&store).await, before);
    assert_eq!(store.line_reviews(&local()).await.unwrap().len(), 1);
    assert!(store.puzzle_answer_days(&local()).await.unwrap().len() >= 2);
}

/// On a copy of the real data: every drill's better move is legal; every book better move leads
/// to a named book position; the line's moves are all legal; the counts.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs a copy of the real data folder in COACH_REAL_COPY"]
async fn s10q_live_the_drills_of_the_real_copy_are_sound() {
    let given =
        std::path::PathBuf::from(std::env::var("COACH_REAL_COPY").expect("set COACH_REAL_COPY"));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(given);
    assert!(
        dir.join("coach.db").exists(),
        "{} has no coach.db",
        dir.display()
    );
    assert!(
        dir.to_string_lossy().contains("target"),
        "a copy under target/ only"
    );
    let store = coach_adapters::sqlite::SqliteStore::open(&dir.join("coach.db"))
        .await
        .unwrap();
    let games = games_with_evals(&store, &local()).await.unwrap();
    // the opening book loads once (about 1.7 s in a debug build); the drills are timed after it
    let warm = std::time::Instant::now();
    let _ = coach_core::book::book_moves(&Fen(START_FEN.into()), &[], &[]);
    eprintln!("the book loaded in {:?}", warm.elapsed());
    let started = std::time::Instant::now();
    let listed = coach_core::opening_drills::drills_with(&games, false);
    let took = started.elapsed();
    let drills = coach_core::opening_drills::drills(&games);
    assert_eq!(
        listed.len(),
        drills.len(),
        "the list and the full form find the same drills"
    );
    let (mut book, mut engine, mut follow_plies, mut legal) = (0, 0, 0, 0);
    for d in &drills {
        // his usual moves are legal from the start, the question position is where they end
        let mut at = Fen(START_FEN.into());
        for s in &d.path {
            at = at.after_uci(&s.uci).expect("the path is legal");
        }
        assert_eq!(at.position_key(), d.fen.position_key(), "{}", d.id);
        assert!(
            d.fen.after_uci(&d.slip.uci).is_some(),
            "{}: his slip is legal",
            d.id
        );
        assert_ne!(d.answer.uci, d.slip.uci, "{}", d.id);
        let after = d
            .fen
            .after_uci(&d.answer.uci)
            .unwrap_or_else(|| panic!("{}: the answer is legal", d.id));
        legal += 1;
        match d.source {
            coach_core::opening_drills::Source::Book => {
                assert!(
                    coach_core::openings::leads_to_book(&d.fen, &d.answer.uci),
                    "{}: a book answer leads to a named book position",
                    d.id
                );
                book += 1;
            }
            coach_core::opening_drills::Source::Engine => engine += 1,
        }
        let mut next = after;
        for s in &d.follow {
            next = next
                .after_uci(&s.uci)
                .unwrap_or_else(|| panic!("{}: follow-up legal", d.id));
            follow_plies += 1;
        }
        assert!(d.follow.len() <= coach_core::opening_drills::FOLLOW_PLIES);
        assert!(d.slip_games >= 2 && d.slip_games <= d.of_games, "{}", d.id);
    }
    eprintln!(
        "{} games read; {} drill lines (the list form took {took:?}): {book} with a book answer, {engine} with the stored engine move; {legal} legal answers (100%), {follow_plies} follow-up plies",
        games.len(),
        drills.len()
    );
    for d in drills.iter().take(8) {
        // what the engine stored at that position in the games that slipped there (information only)
        let at = d.path.len();
        let mut stored: Vec<String> = games
            .iter()
            .filter(|(_, g, e)| {
                g.plies.len() > at
                    && e.len() == g.plies.len() + 1
                    && g.plies[at].uci == d.slip.uci
                    && g.plies
                        .iter()
                        .take(at)
                        .map(|p| &p.uci)
                        .eq(d.path.iter().map(|p| &p.uci))
            })
            .filter_map(|(_, g, e)| {
                let best = e[at].best_uci.clone()?;
                g.plies[at].fen_before.san_of(&best)
            })
            .collect();
        stored.sort();
        eprintln!("    engine stored at that position: {stored:?}");
        let sans: Vec<&str> = d.path.iter().map(|s| s.san.as_str()).collect();
        eprintln!(
            "  {} as {:?}: {} -> slip {} in {} of {}; better {} ({:?}); then {}",
            d.family,
            d.color,
            coach_api::screens::numbered_line(&sans),
            d.slip.san,
            d.slip_games,
            d.of_games,
            d.answer.san,
            d.source,
            d.follow
                .iter()
                .map(|s| s.san.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    assert!(took.as_secs_f64() < 1.0, "{took:?}");
}
