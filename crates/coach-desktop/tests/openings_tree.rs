//! Step 10p: the opening tree and the family lists through the app's functions, and the link of
//! every tree node against the Games search. The live test runs on a copy of the real data.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::screens::tree_search;
use coach_core::config::Config;
use coach_core::details::{GameDetails, Origin};
use coach_core::fakes::FakeStore;
use coach_core::model::{
    Color, Fen, GameResult, LOCAL_USER, Page, Ply, START_FEN, SourceName, StoredGame, TimeControl,
    UserId,
};
use coach_core::ports::Store;
use coach_core::search::{SearchContext, parse};
use coach_core::tree::{Node, build, walk};
use coach_desktop::commands::{games_with_evals, opening_families, opening_tree};
use std::collections::BTreeSet;
use time::{Date, Month, OffsetDateTime};

fn local() -> UserId {
    UserId(LOCAL_USER.into())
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

fn game(key: &str, moves: &[&str], color: Color, result: GameResult, origin: Origin) -> StoredGame {
    let mut g = StoredGame {
        user: local(),
        source: SourceName::Lichess,
        source_id: key.into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: if color == Color::White { "ann" } else { "bob" }.into(),
        black: if color == Color::Black { "ann" } else { "bob" }.into(),
        my_color: Some(color),
        result,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: GameDetails {
            origin,
            ..GameDetails::default()
        },
        plies: plies(moves),
    };
    g.details.opening_family = coach_core::openings::game_family(&g);
    g
}

fn context() -> SearchContext {
    SearchContext {
        today: Date::from_calendar_date(2026, Month::December, 9).unwrap(),
        offset: time::UtcOffset::UTC,
    }
}

/// Every node of every tree of the store's games: its link (as the app builds it) lists exactly
/// the games through it. Returns how many nodes were checked.
async fn every_link_lists_its_games<S: Store>(store: &S) -> usize {
    let games = games_with_evals(store, &local()).await.unwrap();
    let found = coach_core::openings::families(&games, &Config::default().thresholds());
    let mut checked = 0;
    for (color, side, rows) in [
        (Color::White, "white", &found.white),
        (Color::Black, "black", &found.black),
    ] {
        for row in rows {
            let tree = build(&games, &row.family, color);
            assert_eq!(
                u32::try_from(tree.games.len()).unwrap(),
                row.games,
                "{} as {side}: the list and the tree count the same games",
                row.family
            );
            // the family's own link: all its games with this colour
            let root = store
                .search_games(
                    &local(),
                    &parse(&tree_search(&row.family, side, &[]), &context()),
                    Page {
                        offset: 0,
                        limit: 5000,
                    },
                )
                .await
                .unwrap();
            let root_ids: BTreeSet<i64> = root.cards.iter().map(|c| c.id.0).collect();
            let want: BTreeSet<i64> = tree.games.iter().map(|g| g.0).collect();
            assert_eq!(root_ids, want, "{} as {side}: the family link", row.family);
            let mut path = Vec::new();
            fn go<'a>(
                nodes: &'a [Node],
                out: &mut Vec<(Vec<String>, &'a Node)>,
                path: &mut Vec<String>,
            ) {
                for n in nodes {
                    path.push(coach_core::search::san_key(&n.san).to_owned());
                    out.push((path.clone(), n));
                    go(&n.children, out, path);
                    path.pop();
                }
            }
            let mut nodes = Vec::new();
            go(&tree.children, &mut nodes, &mut path);
            assert_eq!(nodes.len(), walk(&tree).len());
            for (path, node) in nodes {
                let text = tree_search(&row.family, side, &path);
                let query = parse(&text, &context());
                assert!(
                    query.unknown.is_empty(),
                    "{text:?}: every word is understood, left over {:?}",
                    query.unknown
                );
                let hit = store
                    .search_games(
                        &local(),
                        &query,
                        Page {
                            offset: 0,
                            limit: 5000,
                        },
                    )
                    .await
                    .unwrap();
                let ids: BTreeSet<i64> = hit.cards.iter().map(|c| c.id.0).collect();
                let want: BTreeSet<i64> = node.games.iter().map(|g| g.0).collect();
                assert_eq!(
                    ids, want,
                    "the link {text:?} lists exactly the node's games"
                );
                checked += 1;
            }
        }
    }
    checked
}

async fn fixture() -> FakeStore {
    let store = FakeStore::default();
    let scan = ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5a5"];
    let own = Origin::Own;
    let all = [
        game("s1", &scan, Color::Black, GameResult::BlackWins, own),
        game("s2", &scan, Color::Black, GameResult::WhiteWins, own),
        game(
            "s3",
            &["e2e4", "d7d5", "e4d5", "d8d5", "g1f3", "g8f6"],
            Color::Black,
            GameResult::Draw,
            own,
        ),
        game(
            "s4",
            &["e2e4", "d7d5", "b1c3", "d5d4"],
            Color::Black,
            GameResult::BlackWins,
            own,
        ),
        game(
            "i1",
            &["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5"],
            Color::White,
            GameResult::WhiteWins,
            own,
        ),
        game(
            "i2",
            &["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5"],
            Color::White,
            GameResult::Draw,
            own,
        ),
        // the same moves as an own game, but a study game and an engine game: never in a tree
        game("st", &scan, Color::Black, GameResult::Draw, Origin::Study),
        game("en", &scan, Color::Black, GameResult::Draw, Origin::Engine),
    ];
    for g in &all {
        store.save_game(g).await.unwrap();
    }
    store
}

#[tokio::test]
async fn s10p_5_every_node_link_lists_exactly_the_games_through_it() {
    let store = fixture().await;
    let checked = every_link_lists_its_games(&store).await;
    assert!(checked >= 12, "{checked} nodes checked");
}

#[tokio::test]
async fn s10p_3_the_lists_and_the_view_leave_study_and_engine_games_out() {
    let store = fixture().await;
    let found = opening_families(&store, &local(), &Config::default().thresholds())
        .await
        .unwrap();
    assert_eq!(found.black.len(), 1);
    assert_eq!(found.black[0].family, "Scandinavian Defense");
    assert_eq!(
        found.black[0].games, 4,
        "the study and engine games are not counted"
    );
    assert_eq!(found.white[0].family, "Italian Game");
    let view = opening_tree(&store, &local(), "Scandinavian Defense", "black")
        .await
        .unwrap();
    assert_eq!((view.games, view.side.as_str()), (4, "black"));
    let e4 = &view.children[0];
    assert_eq!(
        (e4.san.as_str(), e4.games, e4.of, e4.mover.as_str()),
        ("e4", 4, 4, "white")
    );
    assert_eq!(
        e4.search,
        "opening scandinavian defense black starts with e4"
    );
    let d5 = &e4.children[0];
    assert_eq!((d5.games, d5.of, d5.book), (4, 4, true));
    // a family he never played, and a bad side
    let none = opening_tree(&store, &local(), "Sicilian Defense", "white")
        .await
        .unwrap();
    assert_eq!((none.games, none.children.len()), (0, 0));
    assert_eq!(
        opening_tree(&store, &local(), "Italian Game", "green")
            .await
            .unwrap_err()
            .code,
        "bad_side"
    );
}

#[tokio::test]
async fn s10p_10_a_database_with_no_games_gives_empty_lists() {
    let store = FakeStore::default();
    let found = opening_families(&store, &local(), &Config::default().thresholds())
        .await
        .unwrap();
    assert!(found.white.is_empty() && found.black.is_empty());
    let view = opening_tree(&store, &local(), "Scandinavian Defense", "black")
        .await
        .unwrap();
    assert_eq!(view.games, 0);
}

/// Step 10p on a copy of the real data (`COACH_REAL_COPY=target/real-db-b6 cargo test -p
/// coach-desktop --test openings_tree s10p_live -- --ignored --nocapture`): the Scandinavian
/// Defense as Black has 24 games, every family builds in well under a second, the lists and the
/// trees count the same games, and every node's link lists exactly its games.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs a copy of the real data folder in COACH_REAL_COPY"]
async fn s10p_live_the_trees_of_the_real_copy_hold_together() {
    // the path is relative to the workspace root, not to the crate the test runs in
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
    let found = coach_core::openings::families(&games, &Config::default().thresholds());
    eprintln!("{} games read", games.len());
    let scan = found
        .black
        .iter()
        .find(|f| f.family == "Scandinavian Defense")
        .unwrap();
    assert_eq!(scan.games, 24);
    let started = std::time::Instant::now();
    let mut trees = 0;
    for (color, rows) in [(Color::White, &found.white), (Color::Black, &found.black)] {
        for row in rows {
            let tree = build(&games, &row.family, color);
            assert_eq!(u32::try_from(tree.games.len()).unwrap(), row.games);
            trees += 1;
        }
    }
    let took = started.elapsed();
    eprintln!(
        "{trees} trees built in {took:?} ({} white families, {} black)",
        found.white.len(),
        found.black.len()
    );
    assert!(took.as_secs_f64() < 1.0, "{took:?}");
    let tree = build(&games, "Scandinavian Defense", Color::Black);
    assert_eq!(tree.games.len(), 24);
    let first: usize = tree.children.iter().map(|n| n.games.len()).sum();
    assert_eq!(first, 24, "the first-move counts add up");
    let checked = every_link_lists_its_games(&store).await;
    eprintln!("{checked} node links checked against the Games search");
}
