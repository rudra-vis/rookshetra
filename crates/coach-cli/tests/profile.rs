//! Step 10aj: `coach profile` builds, shows and checks the human levels' profile. Every action
//! names its database; none prints a name or a game id.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::{self, Count, Kind, Profile, Think, Tier, TierProfile};
use coach_core::human2::speeds::SpeedBot;
use coach_core::human2::{Calib, Opt, OptKind, Piece, Profile2, Tally};
use coach_core::model::{Eval, MapLine, START_FEN, UserId};
use coach_core::ports::Store;
use predicates::prelude::*;

/// A profile of his own: Easy finds a good move in 40% of its positions, Mid 60%, Best 80%.
fn own_profile() -> Profile {
    let mut p = Profile {
        built: "2026-12-02".into(),
        games: 50,
        clock: Some((600, 0)),
        ..Profile::default()
    };
    for (tier, good) in Tier::ALL.into_iter().zip([40, 60, 80]) {
        let mut t = TierProfile {
            games: 30,
            moves: 100,
            good,
            ..TierProfile::default()
        };
        t.groups[0] = Count {
            moves: 60,
            hit: good * 6 / 10,
        };
        t.groups[1] = Count { moves: 12, hit: 3 };
        t.kinds[Kind::HungPiece.index()] = 20;
        t.kinds[Kind::Slip.index()] = 40;
        t.book = vec![Count { moves: 10, hit: 9 }, Count { moves: 10, hit: 4 }];
        t.think = vec![
            Think {
                share: 1_000,
                common: true,
                clock: None,
                count: 3,
            },
            Think {
                share: 4_000,
                common: false,
                clock: None,
                count: 1,
            },
        ];
        p.tiers[tier.index()] = t;
    }
    p
}

async fn database(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("coach.db");
    let store = SqliteStore::open(&path).await.unwrap();
    store
        .save_human_profile(&UserId("local".into()), &own_profile().write())
        .await
        .unwrap();
    path
}

#[tokio::test]
async fn s10aj_26_show_prints_every_count_and_marks_the_groups_that_use_the_tier_share() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(dir.path()).await;
    let out = Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "show", "--engine", "10aj", "--db"])
        .arg(&db)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    for part in [
        "Own profile, built 2026-12-02",
        "Easy (30 games, 100 moves, good-or-better 40.0%)",
        "Best (30 games, 100 moves, good-or-better 80.0%)",
        "1 good move, quiet",
        "under 20: uses the tier share 40.0%",
        "Hung a piece",
        "Slip",
        "1: 90.0% (9/10)",
        "median 1.00% of the base time = 6.0 s of a 600 s game",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

#[tokio::test]
async fn s10aj_26_without_a_profile_of_his_own_show_prints_the_one_that_ships() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    SqliteStore::open(&db).await.unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "show", "--engine", "10aj", "--db"])
        .arg(&db)
        .assert()
        .success()
        .stdout(predicate::str::contains("Shipped default profile"));
}

#[test]
fn s10aj_26_every_action_needs_a_database_named() {
    for action in ["build", "show", "check", "play"] {
        let mut args = vec!["profile", action];
        if action == "play" {
            args.extend(["--tier", "easy"]);
        }
        Command::cargo_bin("coach")
            .unwrap()
            .args(&args)
            .assert()
            .failure()
            .stderr(predicate::str::contains("--db"));
    }
}

#[tokio::test]
async fn s10aj_26_build_needs_fifty_analysed_games_and_says_how_many_there_are() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    SqliteStore::open(&db).await.unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "build", "--engine", "10aj", "--db"])
        .arg(&db)
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("needs 50 analysed games")
                .and(predicate::str::contains("there are 0")),
        );
}

/// One search of the start position, as Stockfish scores it at depth 12 (g4 is the worst move).
fn start_search() -> Vec<MapLine> {
    let scores = [
        ("e2e4", 34),
        ("g1f3", 19),
        ("d2d4", 18),
        ("c2c4", 12),
        ("g2g3", 11),
        ("e2e3", 9),
        ("b1c3", 0),
        ("c2c3", 0),
        ("a2a3", -2),
        ("d2d3", -5),
        ("b2b3", -13),
        ("h2h3", -17),
        ("a2a4", -20),
        ("f2f4", -22),
        ("b2b4", -28),
        ("h2h4", -39),
        ("g1h3", -55),
        ("f2f3", -61),
        ("b1a3", -64),
        ("g2g4", -119),
    ];
    scores
        .iter()
        .map(|(uci, cp)| MapLine {
            eval: Eval::Cp(*cp),
            pv: vec![(*uci).to_owned()],
            uci: (*uci).to_owned(),
        })
        .collect()
}

#[tokio::test]
async fn s10aj_27_check_counts_first_moves_and_compares_the_tiers_on_saved_positions() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(dir.path()).await;
    let file = dir.path().join("searches.tsv");
    // 200 saved positions: the start position again, under 200 different keys
    let saved: String = (0..200)
        .map(|i| {
            human::file_line(
                &format!("{START_FEN} after {START_FEN} moves {i}"),
                &start_search(),
            )
        })
        .collect();
    std::fs::write(&file, saved).unwrap();
    // the start search is also saved, so no engine is needed
    let store = SqliteStore::open(&db).await.unwrap();
    store
        .save_human_search(
            START_FEN,
            human::SEARCH_DEPTH,
            human::SEARCH_NODES,
            &start_search(),
        )
        .await
        .unwrap();
    drop(store);
    let out = Command::cargo_bin("coach")
        .unwrap()
        .args([
            "profile", "check", "--engine", "10aj", "--seeds", "200", "--db",
        ])
        .arg(&db)
        .arg("--searches")
        .arg(&file)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    for part in [
        "first moves as White from the start position, 200 seeded starts for each tier, no book line",
        "1.g4 played: 0 times",
        "Easy ",
        "one seeded move for each of 200 saved opponent positions",
        "Easy above Best:",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

/// A profile of the second engine with one counted option in each level.
fn own_second() -> Profile2 {
    let mut p = Profile2 {
        built: "2026-12-03".into(),
        games: 100,
        clock: Some((600, 0)),
        ..Profile2::default()
    };
    let hung = Opt {
        kind: OptKind::HungPiece,
        piece: Piece::Queen,
        stage: 1,
    };
    for (level, good) in p.levels.iter_mut().zip([40, 60, 80]) {
        level.habits.games = 60;
        level.habits.moves = 100;
        level.habits.good = good;
        level.habits.book = vec![Count { moves: 10, hit: 9 }];
        level.options.insert(
            hung,
            Tally {
                possible: 80,
                made: 12,
            },
        );
        level.options.insert(
            Opt {
                kind: OptKind::PawnTakesQuiet,
                piece: Piece::Knight,
                stage: 0,
            },
            Tally {
                possible: 90,
                made: 1,
            },
        );
        level.calib = Calib {
            kappa: 2,
            depth: 3,
            step: 18,
            scale: 1.11,
            danger: [1.0, 0.93, 0.76, 0.5],
        };
    }
    p
}

#[tokio::test]
async fn s10as_20_show_prints_each_levels_counted_numbers_and_top_mistakes() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(dir.path()).await;
    let store = SqliteStore::open(&db).await.unwrap();
    store
        .save_human2_profile(
            &UserId("local".into()),
            SpeedBot::Mixed,
            &own_second().write(),
        )
        .await
        .unwrap();
    drop(store);
    let out = Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "show", "--db"])
        .arg(&db)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    for part in [
        "Own profile (human levels: new), built 2026-12-03, from the newest 100 analysed games",
        "Easy (ranks 1-60 by the opponent's accuracy): 60 games, 100 rolled moves, weak 60.0%",
        "Mid (ranks 21-80 by the opponent's accuracy)",
        "Best (ranks 41-100 by the opponent's accuracy): 60 games, 100 rolled moves, weak 20.0%",
        "K 3, d 0.18, steadiness 2, scale 1.110",
        "pieces in danger 0-1: 1.00, 2: 0.93, 3: 0.76, 4+: 0.50",
        "Hung a piece, queen, moves 11-20",
        "12 / 80",
        "every Pawn takes it option that was made",
        "Pawn takes it, quiet move, knight, moves 1-10",
        "1 / 90",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

#[tokio::test]
async fn s10as_20_the_new_engine_is_the_default_and_keeps_its_own_profile() {
    // a database with only a 10aj profile: the new engine shows the one that ships
    let dir = tempfile::tempdir().unwrap();
    let db = database(dir.path()).await;
    Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "show", "--db"])
        .arg(&db)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Shipped default profile (human levels: new)",
        ));
}

#[tokio::test]
async fn s10as_13_build_needs_a_hundred_analysed_games() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    SqliteStore::open(&db).await.unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "build", "--db"])
        .arg(&db)
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("needs 100 analysed games")
                .and(predicate::str::contains("there are 0")),
        );
}

#[tokio::test]
async fn s10as_21_check_needs_the_players_own_profile_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    SqliteStore::open(&db).await.unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .args(["profile", "check", "--db"])
        .arg(&db)
        .assert()
        .failure()
        .stderr(predicate::str::contains("coach profile build"));
}
