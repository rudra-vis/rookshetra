use crate::details::{GameDetails, Origin, Speed, Termination};
use crate::error::StoreError;
use crate::grades::Grade;
use crate::human2::speeds::SpeedBot;
use crate::model::*;
use crate::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
use crate::ports::Store;
use std::future::Future;
use time::{Date, Month, OffsetDateTime};

fn at(secs: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_700_000_000 + secs).expect("valid time")
}

fn plies() -> Vec<Ply> {
    vec![
        Ply {
            san: "e4".into(),
            uci: "e2e4".into(),
            fen_before: Fen(START_FEN.into()),
            clock_ms: Some(179_000),
        },
        Ply {
            san: "e5".into(),
            uci: "e7e5".into(),
            fen_before: Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into()),
            clock_ms: None,
        },
    ]
}

/// A game played `secs` seconds after a fixed start, so tests control the order of play.
fn game_at(user: &str, id: &str, secs: i64) -> StoredGame {
    StoredGame {
        user: UserId(user.into()),
        source: SourceName::Lichess,
        source_id: id.into(),
        pgn: format!("[Site \"{id}\"]\n\n1. e4 e5 *"),
        played_at: at(secs),
        white: user.into(),
        black: "rival".into(),
        my_color: Some(Color::White),
        result: GameResult::Draw,
        time_control: TimeControl::Clock {
            base_secs: 180,
            increment_secs: 2,
        },
        my_rating: Some(1500),
        opening_eco: Some("C20".into()),
        details: crate::details::GameDetails::default(),
        plies: plies(),
    }
}

fn game(user: &str, id: &str) -> StoredGame {
    game_at(user, id, 0)
}

fn day(d: u8) -> Date {
    Date::from_calendar_date(2026, Month::November, d).expect("valid date")
}

fn page(offset: u32, limit: u32) -> Page {
    Page { offset, limit }
}

/// `make` returns a fresh, empty store each time it is called.
/// It is async because real backends open files and run migrations to get one.
pub async fn store_contract<S, F, Fut>(make: F)
where
    S: Store,
    F: Fn() -> Fut,
    Fut: Future<Output = S>,
{
    saving_twice_returns_the_same_id(&make().await).await;
    the_same_site_game_is_separate_per_user(&make().await).await;
    games_are_per_user_and_paged(&make().await).await;
    plies_round_trip_with_the_game(&make().await).await;
    latest_games_are_newest_first(&make().await).await;
    sync_state_is_per_user_and_source(&make().await).await;
    ply_evals_round_trip(&make().await).await;
    saving_evals_replaces_only_the_plies_it_names(&make().await).await;
    evals_belong_to_their_game(&make().await).await;
    game_ids_and_game_lookup(&make().await).await;
    ply_evals_for_unknown_game_fail(&make().await).await;
    due_reviews_filter_by_date_and_user(&make().await).await;
    review_state_round_trips_and_is_per_user(&make().await).await;
    puzzles_round_trip_and_are_per_user(&make().await).await;
    puzzle_kinds_and_the_answers_log_are_kept(&make().await).await;
    puzzle_looks_and_the_last_look_are_kept_per_user(&make().await).await;
    outside_answers_and_levels_are_kept_apart_per_user(&make().await).await;
    analysis_queue_lists_unfinished_games_newest_first(&make().await).await;
    analysis_queue_window_takes_only_the_newest_own_games(&make().await).await;
    analysis_versions_are_per_user_and_counted(&make().await).await;
    move_maps_round_trip_by_position_and_depth(&make().await).await;
    human_searches_are_kept_by_position_and_limits(&make().await).await;
    human_profiles_are_one_per_user(&make().await).await;
    second_human_profiles_are_kept_apart(&make().await).await;
    a_profile_is_kept_for_each_speed(&make().await).await;
    game_details_round_trip(&make().await).await;
    set_game_details_fills_a_row_and_keeps_the_origin(&make().await).await;
    a_new_game_has_no_code_to_check_and_a_code_can_be_set(&make().await).await;
    kept_apart_games_never_count_in_numbers_about_the_user(
        &make().await,
        &make().await,
        Origin::Study,
    )
    .await;
    kept_apart_games_never_count_in_numbers_about_the_user(
        &make().await,
        &make().await,
        Origin::Engine,
    )
    .await;
    engine_games_keep_their_extras_and_wait_in_their_own_queue(&make().await).await;
    the_game_in_progress_is_one_per_user(&make().await).await;
    endgame_attempts_and_reviews_are_kept_apart_per_user(&make().await).await;
    every_puzzle_try_is_kept_and_a_visit_updates_its_own_row(&make().await).await;
    line_reviews_are_kept_apart_replaced_and_logged(&make().await).await;
    reviewed_games_keep_their_first_day_per_user(&make().await).await;
    a_star_is_on_or_off_for_any_game_of_the_user(&make().await).await;
    day_puzzles_are_kept_per_user_and_day_and_the_first_set_stays(&make().await).await;
    a_deleted_game_goes_with_what_hangs_on_it_and_site_games_never_come_back(&make().await).await;
    study_cards_are_their_own_paged_list(&make().await).await;
    study_games_wait_in_their_own_queue(&make().await).await;
    study_import_never_counts_in_numbers_about_the_user(&make().await, &make().await).await;
    game_stats_round_trip_and_unknown_games_fail(&make().await).await;
    game_cards_are_one_page_newest_first_per_user(&make().await).await;
    stale_stats_are_listed_again_and_hidden_from_cards(&make().await).await;
    move_facts_round_trip_and_replace(&make().await).await;
    profile_rows_are_the_users_own_analysed_games_with_their_facts(&make().await).await;
    search_finds_the_moments_each_word_names(&make().await).await;
    games_without_facts_of_this_version_are_listed(&make().await).await;
    search_finds_the_games_each_word_names(&make().await).await;
    search_pages_and_counts_and_never_crosses_users_or_views(&make().await).await;
    search_sorts_every_way(&make().await).await;
    search_facets_equal_the_search_for_every_value(&make().await).await;
    search_finds_engine_games_by_assist_level(&make().await).await;
    engine_games_keep_the_book_line_they_practised(&make().await).await;
    engine_games_keep_where_they_were_played_from(&make().await).await;
}

/// Step 10ak: a game keeps the moves of its book line, so a line whose name is shared (the B12
/// Caro-Kann Defense) comes back as itself; a game saved before (a name only) reads as the first
/// line of that name.
async fn engine_games_keep_the_book_line_they_practised<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let mut ids = Vec::new();
    for (id, secs) in [("k1", 100), ("k2", 200)] {
        let mut g = detailed("ann", id, secs, Origin::Engine);
        g.source = SourceName::Engine;
        ids.push(s.save_game(&g).await.expect("save").id);
    }
    let b12 = "e2e4 c7c6 d2d4";
    let mut practised = engine_info(3);
    practised.book_line = Some("Caro-Kann Defense".to_owned());
    practised.book_moves = Some(b12.to_owned());
    let mut old = practised.clone();
    old.book_moves = None;
    s.save_engine_game(&ann, ids[0], &practised)
        .await
        .expect("keep");
    s.save_engine_game(&ann, ids[1], &old).await.expect("keep");
    let back = s
        .engine_game(&ann, ids[0])
        .await
        .expect("read")
        .expect("kept");
    assert_eq!(
        back.book_moves.as_deref(),
        Some(b12),
        "the line's moves come back"
    );
    let line = crate::book::line_saved(back.book_moves.as_deref(), back.book_line.as_deref());
    assert_eq!(line.map(|l| l.eco.as_str()), Some("B12"));
    let back = s
        .engine_game(&ann, ids[1])
        .await
        .expect("read")
        .expect("kept");
    assert_eq!(back.book_moves, None);
    let line = crate::book::line_saved(back.book_moves.as_deref(), back.book_line.as_deref());
    assert_eq!(
        line.map(crate::book::BookLine::id).as_deref(),
        Some("e2e4 c7c6")
    );
}

/// Step 10af: the extras of an engine game come back whole, and the search finds games by level.
async fn search_finds_engine_games_by_assist_level<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let mut ids = Vec::new();
    for (id, secs) in [("a1", 100), ("a2", 200)] {
        let mut g = detailed("ann", id, secs, Origin::Engine);
        g.source = SourceName::Engine;
        ids.push(s.save_game(&g).await.expect("save").id);
    }
    let (first, second) = (ids[0], ids[1]);
    // the helper gives odd levels a book line and even ones none, so both kinds are stored
    assert!(engine_info(5).book_line.is_some() && engine_info(4).book_line.is_none());
    s.save_engine_game(&ann, second, &engine_info(5))
        .await
        .expect("keep");
    // another user, who has games of their own, never reads them; nor does an unknown game
    let bob = UserId("bob".into());
    s.save_game(&detailed("bob", "b1", 300, Origin::Engine))
        .await
        .expect("save");
    assert_eq!(s.engine_game(&bob, second).await.expect("read"), None);
    assert_eq!(
        s.engine_game(&ann, GameId(9_999)).await.expect("read"),
        None
    );
    // Step 10af: the extras come back whole, and the search finds games by their assist level
    use crate::assist::AssistLevel;
    use crate::search::{Filter, SearchQuery, Sort};
    let mut coached = engine_info(4);
    coached.mode = AssistLevel::Coach;
    coached.custom = Vec::new();
    s.save_engine_game(&ann, first, &coached)
        .await
        .expect("keep");
    assert_eq!(
        s.engine_game(&ann, first).await.expect("read"),
        Some(coached)
    );
    let find = |filters: Vec<Filter>| SearchQuery {
        view: Origin::Engine,
        filters,
        unknown: Vec::new(),
        sort: Sort::Newest,
        understood_words: 0,
    };
    for (level, expected) in [
        (AssistLevel::Coach, vec![first]),
        (AssistLevel::Custom, vec![second]),
        (AssistLevel::NoHelp, vec![]),
    ] {
        let found = s
            .search_games(&ann, &find(vec![Filter::Assist(level)]), page(0, 50))
            .await
            .expect("search");
        assert_eq!(
            found.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            expected,
            "assist {level:?}"
        );
        assert_eq!(found.total as usize, expected.len(), "assist {level:?}");
        assert!(found.cards.iter().all(|c| c.assist == Some(level)));
    }
    let all = s
        .search_games(&ann, &find(Vec::new()), page(0, 50))
        .await
        .expect("search");
    assert_eq!(
        all.cards.iter().map(|c| c.assist).collect::<Vec<_>>(),
        vec![Some(AssistLevel::Custom), Some(AssistLevel::Coach)]
    );
}

async fn saving_twice_returns_the_same_id<S: Store>(s: &S) {
    let a = s.save_game(&game("ann", "g1")).await.expect("save");
    let again = s.save_game(&game("ann", "g1")).await.expect("save again");
    let other = s.save_game(&game("ann", "g2")).await.expect("save other");
    assert_eq!(a.id, again.id, "same (user, source, source_id) must dedupe");
    assert!(a.is_new, "the first save is new");
    assert!(!again.is_new, "saving the same game again is not new");
    assert!(other.is_new, "a different game is new");
    assert_ne!(a.id, other.id, "different games get different ids");
    let all = s
        .games(&UserId("ann".into()), page(0, 10))
        .await
        .expect("games");
    assert_eq!(all.len(), 2, "duplicate must not be stored twice");
}

async fn the_same_site_game_is_separate_per_user<S: Store>(s: &S) {
    let a = s.save_game(&game("ann", "shared")).await.expect("ann");
    let b = s.save_game(&game("bob", "shared")).await.expect("bob");
    assert!(b.is_new, "another user's copy of the same site game is new");
    assert_ne!(a.id, b.id, "each user has their own row");
    let bob = s
        .games(&UserId("bob".into()), page(0, 10))
        .await
        .expect("games");
    assert_eq!(bob.len(), 1);
    assert_eq!(bob[0].user, UserId("bob".into()));
}

async fn games_are_per_user_and_paged<S: Store>(s: &S) {
    for i in 0..5 {
        s.save_game(&game("ann", &format!("a{i}")))
            .await
            .expect("save");
    }
    s.save_game(&game("bob", "b0")).await.expect("save");
    let ann = UserId("ann".into());
    let first = s
        .games(
            &ann,
            Page {
                offset: 0,
                limit: 2,
            },
        )
        .await
        .expect("page 1");
    let second = s
        .games(
            &ann,
            Page {
                offset: 2,
                limit: 2,
            },
        )
        .await
        .expect("page 2");
    let last = s
        .games(
            &ann,
            Page {
                offset: 4,
                limit: 2,
            },
        )
        .await
        .expect("page 3");
    assert_eq!(first.len(), 2);
    assert_eq!(second.len(), 2);
    assert_eq!(last.len(), 1);
    let everything = s
        .games(
            &ann,
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await
        .expect("all");
    let paged: Vec<StoredGame> = first.iter().chain(&second).chain(&last).cloned().collect();
    assert_eq!(
        paged, everything,
        "pages joined equal the full list, in the order saved"
    );
    let ids: Vec<&str> = everything.iter().map(|g| g.source_id.as_str()).collect();
    assert_eq!(ids, ["a0", "a1", "a2", "a3", "a4"], "oldest saved first");
    assert_ne!(first[0], second[0], "pages must not overlap");
    assert!(
        first
            .iter()
            .chain(&second)
            .chain(&last)
            .all(|g| g.user == ann),
        "no other user's games"
    );
    let none = s
        .games(
            &UserId("nobody".into()),
            Page {
                offset: 0,
                limit: 5,
            },
        )
        .await
        .expect("empty");
    assert!(none.is_empty());
}

async fn plies_round_trip_with_the_game<S: Store>(s: &S) {
    let saved = game("ann", "g1");
    s.save_game(&saved).await.expect("save");
    let back = s
        .games(&UserId("ann".into()), page(0, 5))
        .await
        .expect("games");
    assert_eq!(
        back,
        vec![saved],
        "every column and every ply comes back unchanged"
    );
    let plain = StoredGame {
        my_color: None,
        my_rating: None,
        opening_eco: None,
        time_control: TimeControl::Unknown,
        result: GameResult::Unfinished,
        plies: Vec::new(),
        ..game("ann", "g2")
    };
    s.save_game(&plain).await.expect("save plain");
    let all = s
        .games(&UserId("ann".into()), page(0, 5))
        .await
        .expect("games");
    assert_eq!(all[1], plain, "missing values stay missing");
    // checked field by field too, so a column that is dropped cannot hide behind `plain`
    assert_eq!(all[1].my_color, None);
    assert_eq!(all[1].my_rating, None);
    assert_eq!(all[1].opening_eco, None);
    assert_eq!(all[1].time_control, TimeControl::Unknown);
    assert_eq!(all[1].result, GameResult::Unfinished);
    assert!(all[1].plies.is_empty());
}

async fn latest_games_are_newest_first<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    assert!(s.latest_games(&ann, 5).await.expect("empty").is_empty());
    s.save_game(&game_at("ann", "old", 10)).await.expect("save");
    s.save_game(&game_at("ann", "new", 30)).await.expect("save");
    s.save_game(&game_at("ann", "mid", 20)).await.expect("save");
    s.save_game(&game_at("ann", "tie", 30)).await.expect("save");
    s.save_game(&game_at("bob", "bobs", 99))
        .await
        .expect("save");
    let ids = |games: Vec<StoredGame>| -> Vec<String> {
        games.into_iter().map(|g| g.source_id).collect()
    };
    assert_eq!(
        ids(s.latest_games(&ann, 10).await.expect("latest")),
        ["tie", "new", "mid", "old"],
        "newest played first; on a tie the one saved last"
    );
    assert_eq!(
        ids(s.latest_games(&ann, 2).await.expect("limited")),
        ["tie", "new"],
        "limit cuts the oldest"
    );
    assert!(s.latest_games(&ann, 0).await.expect("zero").is_empty());
}

async fn sync_state_is_per_user_and_source<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let state = |source, name: &str, secs| SyncState {
        source,
        username: name.into(),
        last_played_at: at(secs),
    };
    assert_eq!(
        s.sync_state(&ann, SourceName::Lichess).await.expect("none"),
        None
    );
    let first = state(SourceName::Lichess, "ann_li", 100);
    s.set_sync_state(&ann, &first).await.expect("set");
    assert_eq!(
        s.sync_state(&ann, SourceName::Lichess).await.expect("get"),
        Some(first)
    );
    let second = state(SourceName::Lichess, "ann_li", 200);
    s.set_sync_state(&ann, &second).await.expect("replace");
    assert_eq!(
        s.sync_state(&ann, SourceName::Lichess).await.expect("get"),
        Some(second.clone()),
        "setting again replaces the cursor"
    );
    assert_eq!(
        s.sync_state(&ann, SourceName::ChessCom)
            .await
            .expect("other site"),
        None,
        "another site has its own cursor"
    );
    assert_eq!(
        s.sync_state(&UserId("bob".into()), SourceName::Lichess)
            .await
            .expect("other user"),
        None,
        "another user has their own cursor"
    );
    let chesscom = state(SourceName::ChessCom, "ann_cc", 50);
    s.set_sync_state(&ann, &chesscom)
        .await
        .expect("set other site");
    assert_eq!(
        s.sync_state(&ann, SourceName::Lichess).await.expect("get"),
        Some(second),
        "setting one site leaves the other alone"
    );
}

fn full_eval(ply: u32, eval: Eval) -> PlyEval {
    PlyEval {
        ply,
        eval,
        best_uci: Some("e2e4".into()),
        pv: vec!["e2e4".into(), "e7e5".into()],
        second_best_uci: Some("d2d4".into()),
        second: Some(if ply.is_multiple_of(2) {
            Eval::Cp(-35)
        } else {
            Eval::Mate(4)
        }),
        grade: Some(if ply.is_multiple_of(2) {
            Grade::Great
        } else {
            Grade::Blunder
        }),
        depth: 16,
        label: Some(MoveLabel::Mistake),
        with_history: !ply.is_multiple_of(2),
    }
}

async fn ply_evals_round_trip<S: Store>(s: &S) {
    let id = s.save_game(&game("ann", "g1")).await.expect("save").id;
    assert!(
        s.ply_evals(id).await.expect("read").is_empty(),
        "no evals before saving"
    );
    let evals = vec![
        full_eval(0, Eval::Cp(20)),
        full_eval(1, Eval::Mate(-3)),
        PlyEval::bare(2, Eval::Mate(0)),
    ];
    s.save_ply_evals(id, &evals).await.expect("save evals");
    assert_eq!(
        s.ply_evals(id).await.expect("read"),
        evals,
        "every field comes back, a bare row too"
    );
}

async fn saving_evals_replaces_only_the_plies_it_names<S: Store>(s: &S) {
    let id = s.save_game(&game("ann", "g1")).await.expect("save").id;
    s.save_ply_evals(id, &[full_eval(0, Eval::Cp(1)), full_eval(1, Eval::Cp(2))])
        .await
        .expect("first");
    // a later run saves ply 2 (new) and ply 1 (changed, out of order); ply 0 is not mentioned
    s.save_ply_evals(
        id,
        &[full_eval(2, Eval::Cp(3)), PlyEval::bare(1, Eval::Cp(99))],
    )
    .await
    .expect("second");
    let got = s.ply_evals(id).await.expect("read");
    let plies: Vec<u32> = got.iter().map(|e| e.ply).collect();
    assert_eq!(plies, [0, 1, 2], "ordered by ply, nothing lost");
    assert_eq!(got[0], full_eval(0, Eval::Cp(1)), "ply 0 untouched");
    assert_eq!(got[1], PlyEval::bare(1, Eval::Cp(99)), "ply 1 replaced");
    assert_eq!(got[2].eval, Eval::Cp(3));
    s.save_ply_evals(id, &[]).await.expect("empty save");
    assert_eq!(
        s.ply_evals(id).await.expect("read").len(),
        3,
        "an empty save changes nothing"
    );
}

async fn evals_belong_to_their_game<S: Store>(s: &S) {
    let one = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let two = s.save_game(&game("ann", "g2")).await.expect("save").id;
    s.save_ply_evals(one, &[full_eval(0, Eval::Cp(5))])
        .await
        .expect("save");
    assert!(s.ply_evals(two).await.expect("read").is_empty());
}

async fn game_ids_and_game_lookup<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    assert!(s.game_ids(&ann).await.expect("ids").is_empty());
    let a1 = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let b1 = s.save_game(&game("bob", "g1")).await.expect("save").id;
    let a2 = s.save_game(&game("ann", "g2")).await.expect("save").id;
    assert_eq!(
        s.game_ids(&ann).await.expect("ids"),
        [a1, a2],
        "oldest first, only ann's"
    );
    assert_eq!(s.game_ids(&bob).await.expect("ids"), [b1]);
    s.save_game(&game("ann", "g1")).await.expect("again");
    assert_eq!(
        s.game_ids(&ann).await.expect("ids"),
        [a1, a2],
        "a duplicate adds no id"
    );
    let got = s.game(&ann, a2).await.expect("game");
    assert_eq!(got.source_id, "g2");
    assert_eq!(
        got.plies.len(),
        game("ann", "g2").plies.len(),
        "plies come with the game"
    );
    assert!(
        matches!(s.game(&ann, b1).await, Err(StoreError::NotFound(_))),
        "another user's game is not found"
    );
    assert!(
        matches!(
            s.game(&ann, GameId(999)).await,
            Err(StoreError::NotFound(_))
        ),
        "an unknown id is not found"
    );
}

async fn ply_evals_for_unknown_game_fail<S: Store>(s: &S) {
    let err = s.save_ply_evals(GameId(999), &[]).await;
    assert!(
        err.is_err(),
        "evals for a game that does not exist must fail"
    );
}

async fn due_reviews_filter_by_date_and_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let saved = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let item = |ply, due| ReviewItem::new(saved, ply, due);
    let orphan = ReviewItem::new(GameId(999), 1, day(1));
    assert!(
        s.add_review(&ann, orphan).await.is_err(),
        "a review for a game that does not exist must fail"
    );
    assert!(
        s.add_review(&UserId("bob".into()), item(1, day(1)))
            .await
            .is_err(),
        "a user cannot review a game that belongs to someone else"
    );
    s.add_review(&ann, item(5, day(10))).await.expect("add");
    s.add_review(&ann, item(3, day(8))).await.expect("add");
    s.add_review(&ann, item(7, day(20))).await.expect("add");
    let bob = UserId("bob".into());
    let bobs = s.save_game(&game("bob", "b1")).await.expect("save").id;
    let bobs_item = ReviewItem::new(bobs, 9, day(1));
    s.add_review(&bob, bobs_item).await.expect("add");
    let due = s.due_reviews(&ann, day(10)).await.expect("due");
    assert_eq!(
        due,
        vec![item(3, day(8)), item(5, day(10))],
        "due today included, future excluded, oldest first"
    );
    assert!(s.due_reviews(&ann, day(1)).await.expect("due").is_empty());
    s.add_review(&ann, item(5, day(30))).await.expect("re-add");
    assert_eq!(
        s.due_reviews(&ann, day(25)).await.expect("due"),
        vec![item(3, day(8)), item(7, day(20))],
        "adding a position again moves its due date instead of adding a second review"
    );
}

/// The test items must differ from a fresh review in every SM-2 field, or a store that drops a
/// field would still pass.
fn all_state_set(item: &ReviewItem) {
    let fresh = ReviewItem::new(item.game, item.ply, item.due);
    assert_ne!(item.interval_days, fresh.interval_days);
    assert_ne!(item.ease, fresh.ease);
    assert_ne!(item.reps, fresh.reps);
    assert_ne!(item.misses, fresh.misses);
}

async fn review_state_round_trips_and_is_per_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let g = s.save_game(&game("ann", "g1")).await.expect("save").id;
    assert_eq!(
        s.review(&ann, g, 4).await.expect("review"),
        None,
        "no review before one is added"
    );
    let item = ReviewItem {
        interval_days: 6,
        ease: 2.36,
        reps: 2,
        misses: 1,
        ..ReviewItem::new(g, 4, day(10))
    };
    all_state_set(&item);
    s.add_review(&ann, item).await.expect("add");
    assert_eq!(
        s.review(&ann, g, 4).await.expect("review"),
        Some(item),
        "the whole SM-2 state comes back"
    );
    assert_eq!(
        s.due_reviews(&ann, day(10)).await.expect("due"),
        vec![item],
        "due reviews carry the SM-2 state too"
    );
    assert_eq!(s.review(&ann, g, 5).await.expect("review"), None);
    assert_eq!(
        s.review(&bob, g, 4).await.expect("review"),
        None,
        "a review is private to its user"
    );
    let later = ReviewItem {
        interval_days: 16,
        ease: 2.7,
        reps: 3,
        misses: 2,
        ..ReviewItem::new(g, 4, day(26))
    };
    all_state_set(&later);
    s.add_review(&ann, later).await.expect("replace");
    assert_eq!(
        s.review(&ann, g, 4).await.expect("review"),
        Some(later),
        "adding again replaces the state"
    );
}

fn new_puzzle(game: GameId, ply: u32, best: &str) -> NewPuzzle {
    NewPuzzle {
        kind: crate::model::PuzzleKind::Mistake,
        game,
        ply,
        fen: Fen(START_FEN.into()),
        best_uci: best.into(),
        line: vec![best.into(), "e7e5".into(), "g1f3".into()],
        best_eval: Eval::Mate(3),
    }
}

/// Step 10n: a puzzle keeps its kind, and the answers log gives each day once, per user.
async fn puzzle_kinds_and_the_answers_log_are_kept<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let g = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let bobs = s.save_game(&game("bob", "b1")).await.expect("save").id;
    let mut missed = new_puzzle(g, 3, "d2d4");
    missed.kind = PuzzleKind::MissedWin;
    let first = s
        .add_puzzle(&ann, &new_puzzle(g, 2, "e2e4"))
        .await
        .expect("add");
    let second = s.add_puzzle(&ann, &missed).await.expect("add");
    assert_eq!(
        s.puzzle(&ann, first).await.expect("read").kind,
        PuzzleKind::Mistake,
        "a puzzle saved as a mistake reads back as a mistake"
    );
    assert_eq!(
        s.puzzle(&ann, second).await.expect("read").kind,
        PuzzleKind::MissedWin,
        "a puzzle keeps its kind"
    );
    let listed = s.puzzles(&ann).await.expect("list");
    assert_eq!(
        listed.iter().map(|p| p.kind).collect::<Vec<_>>(),
        vec![PuzzleKind::Mistake, PuzzleKind::MissedWin]
    );

    let day = |d: u8| Date::from_calendar_date(2026, Month::December, d).expect("date");
    assert!(
        s.puzzle_answer_days(&ann).await.expect("days").is_empty(),
        "an empty log has no days"
    );
    assert!(
        s.log_puzzle_answer(&ann, GameId(999), 2, day(1), 5)
            .await
            .is_err(),
        "an answer for a game that does not exist must fail"
    );
    assert!(
        s.log_puzzle_answer(&bob, g, 2, day(1), 5).await.is_err(),
        "a user cannot log an answer for someone else's game"
    );
    for (d, ply) in [(5, 2), (3, 3), (5, 3), (4, 2)] {
        s.log_puzzle_answer(&ann, g, ply, day(d), 5)
            .await
            .expect("log");
    }
    s.log_puzzle_answer(&bob, bobs, 2, day(9), 3)
        .await
        .expect("log");
    assert_eq!(
        s.puzzle_answer_days(&ann).await.expect("days"),
        vec![day(3), day(4), day(5)],
        "the days come back oldest first, each once"
    );
    assert_eq!(
        s.puzzle_answer_days(&bob).await.expect("days"),
        vec![day(9)],
        "the log is per user"
    );
    // the log itself (Step 10ax): every answer with its quality, oldest first, per user
    assert_eq!(
        s.puzzle_answer_log(&ann).await.expect("log"),
        vec![(g, 2, 5), (g, 3, 5), (g, 3, 5), (g, 2, 5)],
        "the answers come back in the order they were logged"
    );
    assert_eq!(
        s.puzzle_answer_log(&bob).await.expect("log"),
        vec![(bobs, 2, 3)],
        "the answer log is per user"
    );
}

/// Step 10bf: every try is kept with its day, its time (or none), and how it went; a visit that
/// goes on replaces its own row; a user sees only their own, and deleting a game takes its tries.
async fn every_puzzle_try_is_kept_and_a_visit_updates_its_own_row<S: Store>(s: &S) {
    let (ann, bob) = (UserId("ann".into()), UserId("bob".into()));
    let add = async |user: &str, id: &str, secs: i64| {
        s.save_game(&game_at(user, id, secs))
            .await
            .expect("save")
            .id
    };
    let g = add("ann", "tries", 0).await;
    let other = add("ann", "tries-2", 1).await;
    let bobs = add("bob", "tries-3", 2).await;
    let day = |d: u8| Date::from_calendar_date(2026, Month::December, d).expect("date");
    assert!(
        s.puzzle_tries(&ann).await.expect("tries").is_empty(),
        "no tries before the first one"
    );
    let old = PuzzleTry {
        game: g,
        ply: 2,
        day: day(1),
        at: None,
        solved: false,
        misses: None,
        practice: false,
    };
    let timed = PuzzleTry {
        game: other,
        ply: 3,
        day: day(2),
        at: Some(at(500)),
        solved: false,
        misses: Some(1),
        practice: true,
    };
    let first = s.add_puzzle_try(&ann, &old).await.expect("add");
    let second = s.add_puzzle_try(&ann, &timed).await.expect("add");
    assert!(second > first, "a later try has a bigger row number");
    assert!(
        s.add_puzzle_try(&bob, &old).await.is_err(),
        "a user cannot keep a try for someone else's game"
    );
    let bob_row = s
        .add_puzzle_try(&bob, &PuzzleTry { game: bobs, ..old })
        .await
        .expect("add");
    assert_eq!(
        s.puzzle_tries(&ann).await.expect("tries"),
        vec![(first, old), (second, timed)],
        "the tries come back as kept, oldest row first, the user's own only"
    );
    let finished = PuzzleTry {
        solved: true,
        at: Some(at(900)),
        misses: Some(2),
        ..timed
    };
    s.update_puzzle_try(&ann, second, &finished)
        .await
        .expect("update");
    assert_eq!(
        s.puzzle_tries(&ann).await.expect("tries"),
        vec![(first, old), (second, finished)],
        "an update replaces the row and adds none"
    );
    assert!(
        s.update_puzzle_try(&ann, bob_row, &finished).await.is_err(),
        "another user's row cannot be updated"
    );
    assert!(
        s.update_puzzle_try(&ann, first, &finished).await.is_err(),
        "a row of another position cannot be updated"
    );
    assert_eq!(
        s.puzzle_tries(&ann).await.expect("tries"),
        vec![(first, old), (second, finished)],
        "a refused update changes nothing"
    );
    assert_eq!(s.puzzle_tries(&bob).await.expect("tries").len(), 1);
    assert!(
        s.puzzle_answer_log(&ann).await.expect("log").is_empty()
            && s.puzzle_answer_days(&ann).await.expect("days").is_empty(),
        "a try is not a scheduled answer: the log and the streak stay as they were"
    );
    s.delete_game(&ann, g).await.expect("delete");
    assert_eq!(
        s.puzzle_tries(&ann).await.expect("tries"),
        vec![(second, finished)],
        "a deleted game takes its tries with it"
    );
}

/// Step 10ap: the engine-checked looks of a puzzle (kept and dropped alike) and the look a review
/// was last scheduled with are kept per user, and a look cannot be saved for a puzzle that is not
/// the user's.
async fn puzzle_looks_and_the_last_look_are_kept_per_user<S: Store>(s: &S) {
    use crate::model::{Look, PuzzleLook};
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let g = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let bobs = s.save_game(&game("bob", "b1")).await.expect("save").id;
    let first = s
        .add_puzzle(&ann, &new_puzzle(g, 2, "e2e4"))
        .await
        .expect("add");
    let second = s
        .add_puzzle(&ann, &new_puzzle(g, 5, "d2d4"))
        .await
        .expect("add");
    let look = |puzzle: PuzzleId, which: Look, kept: bool, best: &str| PuzzleLook {
        puzzle,
        look: which,
        kept,
        fen: Fen("8/8/8/8/8/8/8/K6k w - - 0 1".into()),
        best_uci: best.into(),
        line: vec![best.into(), "h1g1".into()],
        best_eval: Eval::Mate(3),
    };
    assert!(
        s.puzzle_looks(&ann).await.expect("read").is_empty(),
        "a new store has no looks"
    );
    s.save_puzzle_looks(
        &ann,
        &[
            look(first, Look::ColourSwap, true, "e7e5"),
            look(first, Look::Mirror, false, "d7d5"),
            look(second, Look::ColourSwap, true, "c7c5"),
        ],
    )
    .await
    .expect("save looks");
    let saved = s.puzzle_looks(&ann).await.expect("read");
    assert_eq!(saved.len(), 3, "kept and dropped looks are both listed");
    let dropped: Vec<_> = saved.iter().filter(|l| !l.kept).collect();
    assert_eq!(dropped.len(), 1, "only the dropped look is marked dropped");
    assert_eq!(dropped[0].puzzle, first);
    assert_eq!(dropped[0].look, Look::Mirror);
    let swap = saved
        .iter()
        .find(|l| l.puzzle == first && l.look == Look::ColourSwap)
        .expect("the colour swap");
    assert_eq!(swap, &look(first, Look::ColourSwap, true, "e7e5"));
    // the same puzzle and look again replaces it
    s.save_puzzle_looks(&ann, &[look(first, Look::Mirror, true, "g7g5")])
        .await
        .expect("replace");
    let saved = s.puzzle_looks(&ann).await.expect("read");
    assert_eq!(
        saved.len(),
        3,
        "a look of the same kind replaces, never adds"
    );
    assert!(
        saved
            .iter()
            .any(|l| l.puzzle == first && l.look == Look::Mirror && l.kept && l.best_uci == "g7g5")
    );
    // another user sees none of them and cannot save one on a puzzle that is not theirs
    assert!(
        s.puzzle_looks(&bob).await.expect("read").is_empty(),
        "another user sees none of them"
    );
    assert!(
        s.save_puzzle_looks(&bob, &[look(first, Look::Mirror, true, "g7g5")])
            .await
            .is_err(),
        "a look for someone else's puzzle must fail"
    );
    assert!(
        s.save_puzzle_looks(
            &ann,
            &[
                look(second, Look::Mirror, true, "a"),
                look(PuzzleId(999), Look::Mirror, true, "b")
            ]
        )
        .await
        .is_err(),
        "a look for a puzzle that does not exist must fail, and saves nothing"
    );
    assert_eq!(s.puzzle_looks(&ann).await.expect("read").len(), 3);

    // the last look belongs to a review
    let day = Date::from_calendar_date(2026, Month::December, 9).expect("date");
    assert_eq!(s.last_look(&ann, g, 2).await.expect("read"), None);
    assert!(
        s.set_last_look(&ann, g, 2, Look::ColourSwap).await.is_err(),
        "a position with no review has no last look"
    );
    s.add_review(&ann, ReviewItem::new(g, 2, day))
        .await
        .expect("review");
    assert_eq!(
        s.last_look(&ann, g, 2).await.expect("read"),
        None,
        "a review never scheduled has no look yet"
    );
    s.set_last_look(&ann, g, 2, Look::ColourSwap)
        .await
        .expect("set");
    assert_eq!(
        s.last_look(&ann, g, 2).await.expect("read"),
        Some(Look::ColourSwap),
        "the last look is what was set"
    );
    // saving the review again (its next schedule) keeps the look
    let mut again = ReviewItem::new(g, 2, day);
    again.reps = 1;
    s.add_review(&ann, again).await.expect("review again");
    assert_eq!(
        s.last_look(&ann, g, 2).await.expect("read"),
        Some(Look::ColourSwap),
        "add_review leaves the last look alone"
    );
    s.set_last_look(&ann, g, 2, Look::Mirror)
        .await
        .expect("set");
    assert_eq!(
        s.last_look(&ann, g, 2).await.expect("read"),
        Some(Look::Mirror)
    );
    // per user, and a review of another game
    assert_eq!(s.last_look(&bob, bobs, 2).await.expect("read"), None);
    assert_eq!(s.last_look(&ann, g, 5).await.expect("read"), None);
    assert!(s.set_last_look(&bob, g, 2, Look::Mirror).await.is_err());
    // setting one review's look leaves the others alone: another position of the same game, and
    // the same position of another user's game
    s.add_review(&ann, ReviewItem::new(g, 5, day))
        .await
        .expect("review");
    s.add_review(&bob, ReviewItem::new(bobs, 2, day))
        .await
        .expect("review");
    s.set_last_look(&ann, g, 5, Look::ColourSwap)
        .await
        .expect("set");
    s.set_last_look(&bob, bobs, 2, Look::Mirror)
        .await
        .expect("set");
    s.set_last_look(&ann, g, 2, Look::ColourSwap)
        .await
        .expect("set again");
    assert_eq!(
        s.last_look(&ann, g, 5).await.expect("read"),
        Some(Look::ColourSwap),
        "another position of the same game keeps its look"
    );
    assert_eq!(
        s.last_look(&bob, bobs, 2).await.expect("read"),
        Some(Look::Mirror),
        "another user's look is not touched"
    );
    assert_eq!(
        s.last_look(&ann, g, 2).await.expect("read"),
        Some(Look::ColourSwap)
    );
}

async fn puzzles_round_trip_and_are_per_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let g = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let bobs = s.save_game(&game("bob", "b1")).await.expect("save").id;
    assert!(
        s.add_puzzle(&ann, &new_puzzle(GameId(999), 1, "e2e4"))
            .await
            .is_err(),
        "a puzzle for a game that does not exist must fail"
    );
    assert!(
        s.add_puzzle(&bob, &new_puzzle(g, 1, "e2e4")).await.is_err(),
        "a user cannot add a puzzle for someone else's game"
    );
    let first = s
        .add_puzzle(&ann, &new_puzzle(g, 2, "e2e4"))
        .await
        .expect("add");
    let second = s
        .add_puzzle(&ann, &new_puzzle(g, 5, "d2d4"))
        .await
        .expect("add");
    assert_ne!(first, second);
    assert!(
        first.0 > 0 && second.0 > first.0,
        "puzzle ids start above 0 and grow with each new puzzle"
    );
    let again = s
        .add_puzzle(&ann, &new_puzzle(g, 2, "c2c4"))
        .await
        .expect("add again");
    assert_eq!(
        again, first,
        "one puzzle per position: adding again keeps the first"
    );
    assert_eq!(
        s.puzzle(&ann, first).await.expect("puzzle"),
        new_puzzle(g, 2, "e2e4").with_id(first),
        "the puzzle comes back whole, with its line and score"
    );
    let all = s.puzzles(&ann).await.expect("puzzles");
    assert_eq!(
        all.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![first, second],
        "puzzles are listed oldest first, without duplicates"
    );
    assert_eq!(all[1].best_uci, "d2d4");
    let theirs = s
        .add_puzzle(&bob, &new_puzzle(bobs, 2, "e2e4"))
        .await
        .expect("add");
    assert_eq!(s.puzzles(&bob).await.expect("puzzles").len(), 1);
    assert_eq!(s.puzzles(&ann).await.expect("puzzles").len(), 2);
    assert!(
        matches!(s.puzzle(&bob, first).await, Err(StoreError::NotFound(_))),
        "another user's puzzle is NotFound"
    );
    assert!(
        matches!(s.puzzle(&ann, theirs).await, Err(StoreError::NotFound(_))),
        "another user's puzzle is NotFound"
    );
    assert!(
        matches!(
            s.puzzle(&ann, PuzzleId(999)).await,
            Err(StoreError::NotFound(_))
        ),
        "an unknown puzzle is NotFound, not a backend error"
    );
}

async fn analysis_queue_lists_unfinished_games_newest_first<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let old = s
        .save_game(&game_at("ann", "old", 10))
        .await
        .expect("save")
        .id;
    let new = s
        .save_game(&game_at("ann", "new", 30))
        .await
        .expect("save")
        .id;
    let mid = s
        .save_game(&game_at("ann", "mid", 20))
        .await
        .expect("save")
        .id;
    // same play time as `mid`, saved later: comes first, like `latest_games`
    let tie = s
        .save_game(&game_at("ann", "tie", 20))
        .await
        .expect("save")
        .id;
    s.save_game(&game_at("bob", "other", 99))
        .await
        .expect("save");
    let queue = s.games_to_analyse(&ann).await.expect("queue");
    assert_eq!(
        queue.iter().map(|q| q.id).collect::<Vec<_>>(),
        [new, tie, mid, old],
        "newest first, only this user's games"
    );
    assert!(
        queue.iter().all(|q| q.version == 0 && q.plies == 2),
        "a new game is version 0 and the queue knows its ply count"
    );
    s.set_analysis_version(&ann, tie, 1).await.expect("v1");
    s.set_analysis_version(&ann, new, ANALYSIS_VERSION)
        .await
        .expect("v2");
    let queue = s.games_to_analyse(&ann).await.expect("queue");
    assert_eq!(
        queue.iter().map(|q| (q.id, q.version)).collect::<Vec<_>>(),
        [(tie, 1), (mid, 0), (old, 0)],
        "a finished game leaves the queue, a v1 game stays with its version"
    );
    for q in &queue {
        s.set_analysis_version(&ann, q.id, ANALYSIS_VERSION)
            .await
            .expect("v2");
    }
    assert!(s.games_to_analyse(&ann).await.expect("queue").is_empty());
}

/// Step 10ba: "Analyse on its own" keeps the queue to the newest N own games (counting the games
/// already analysed), so a 1,000-game import does not queue 1,000 games.
async fn analysis_queue_window_takes_only_the_newest_own_games<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let mut ids = Vec::new();
    for (i, secs) in [10_i64, 20, 30, 40, 50].into_iter().enumerate() {
        ids.push(
            s.save_game(&game_at("ann", &format!("w{i}"), secs))
                .await
                .expect("save")
                .id,
        );
    }
    // another user's newer game never takes a place in ann's window
    s.save_game(&game_at("bob", "other", 99))
        .await
        .expect("save");
    let [oldest, old, mid, new, newest] = [ids[0], ids[1], ids[2], ids[3], ids[4]];
    let ids_of = |q: Vec<QueuedGame>| q.into_iter().map(|g| g.id).collect::<Vec<_>>();
    assert_eq!(
        ids_of(
            s.games_to_analyse_newest(&ann, Some(2))
                .await
                .expect("window")
        ),
        [newest, new],
        "the two newest, newest first"
    );
    assert_eq!(
        ids_of(s.games_to_analyse_newest(&ann, None).await.expect("all")),
        [newest, new, mid, old, oldest],
        "no window: every unanalysed game, as games_to_analyse"
    );
    // an analysed game still takes its place: the window does not slide down to older games
    s.set_analysis_version(&ann, newest, ANALYSIS_VERSION)
        .await
        .expect("v2");
    assert_eq!(
        ids_of(
            s.games_to_analyse_newest(&ann, Some(2))
                .await
                .expect("window")
        ),
        [new],
        "newest is analysed and still counts: only `new` is left in a window of two"
    );
    assert_eq!(
        ids_of(
            s.games_to_analyse_newest(&ann, Some(0))
                .await
                .expect("zero")
        ),
        Vec::<GameId>::new(),
        "a window of zero queues nothing"
    );
}

async fn analysis_versions_are_per_user_and_counted<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    assert_eq!(
        s.analysis_counts(&ann).await.expect("counts"),
        AnalysisCounts::default()
    );
    let a1 = s.save_game(&game("ann", "g1")).await.expect("save").id;
    let a2 = s.save_game(&game("ann", "g2")).await.expect("save").id;
    s.save_game(&game("ann", "g3")).await.expect("save");
    let b1 = s.save_game(&game("bob", "g1")).await.expect("save").id;
    s.set_analysis_version(&ann, a1, 1).await.expect("v1");
    s.set_analysis_version(&ann, a2, ANALYSIS_VERSION)
        .await
        .expect("v2");
    assert_eq!(
        s.analysis_counts(&ann).await.expect("counts"),
        AnalysisCounts {
            never: 1,
            v1: 1,
            v2: 1
        }
    );
    assert_eq!(s.analysis_counts(&ann).await.expect("counts").total(), 3);
    assert_eq!(
        s.analysis_counts(&bob).await.expect("counts"),
        AnalysisCounts {
            never: 1,
            v1: 0,
            v2: 0
        },
        "another user's versions are not mine"
    );
    // a version can go back down (a re-run), and another user's game cannot be touched
    s.set_analysis_version(&ann, a2, 0)
        .await
        .expect("back to 0");
    assert_eq!(s.analysis_counts(&ann).await.expect("counts").v2, 0);
    assert!(matches!(
        s.set_analysis_version(&ann, b1, ANALYSIS_VERSION).await,
        Err(StoreError::NotFound(_))
    ));
    assert!(matches!(
        s.set_analysis_version(&ann, GameId(9999), ANALYSIS_VERSION)
            .await,
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(s.analysis_counts(&bob).await.expect("counts").never, 1);
}

fn map_lines(n: usize) -> Vec<MapLine> {
    ["e2e4", "d2d4", "g1f3", "c2c4"]
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, uci)| MapLine {
            uci: (*uci).to_owned(),
            eval: if i == 1 {
                Eval::Mate(-2)
            } else {
                Eval::Cp(30 - 10 * i as i32)
            },
            pv: vec![(*uci).to_owned(), "e7e5".into(), "g1f3".into()],
        })
        .collect()
}

async fn move_maps_round_trip_by_position_and_depth<S: Store>(s: &S) {
    let key = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -";
    assert_eq!(
        s.move_map(key, 12).await.expect("read"),
        None,
        "nothing saved yet"
    );
    let lines = map_lines(4);
    s.save_move_map(key, 12, &lines).await.expect("save");
    assert_eq!(
        s.move_map(key, 12).await.expect("read"),
        Some(lines.clone()),
        "every line comes back in order, a mate score too"
    );
    assert_eq!(
        s.move_map(key, 16).await.expect("read"),
        None,
        "another depth is another map"
    );
    assert_eq!(
        s.move_map("8/8/8/8/8/8/8/K6k w - -", 12)
            .await
            .expect("read"),
        None,
        "another position is another map"
    );
    let shorter = map_lines(2);
    s.save_move_map(key, 12, &shorter)
        .await
        .expect("save again");
    assert_eq!(
        s.move_map(key, 12).await.expect("read"),
        Some(shorter),
        "saving the same position and depth replaces the map"
    );
    s.save_move_map(key, 16, &lines).await.expect("save at 16");
    assert_eq!(s.move_map(key, 16).await.expect("read"), Some(lines));
}

async fn human_searches_are_kept_by_position_and_limits<S: Store>(s: &S) {
    // a key with the moves to a repeated position is longer than a FEN
    let key = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 4 3 after x moves g1f3 g8f6";
    let read = |key: &'static str, depth, nodes| s.human_search(key, depth, nodes);
    assert_eq!(read(key, 12, 2_000_000).await.expect("read"), None);
    let lines = map_lines(4);
    s.save_human_search(key, 12, 2_000_000, &lines)
        .await
        .expect("save");
    assert_eq!(
        read(key, 12, 2_000_000).await.expect("read"),
        Some(lines.clone()),
        "every line comes back in order with its score and its moves, a mate too"
    );
    assert_eq!(
        read(key, 16, 2_000_000).await.expect("read"),
        None,
        "another depth is another search"
    );
    assert_eq!(
        read(key, 12, 1_000).await.expect("read"),
        None,
        "another node cap is another search"
    );
    assert_eq!(
        read("8/8/8/8/8/8/8/K6k w - - 0 1", 12, 2_000_000)
            .await
            .expect("read"),
        None,
        "another position is another search"
    );
    let shorter = map_lines(2);
    s.save_human_search(key, 12, 2_000_000, &shorter)
        .await
        .expect("save again");
    assert_eq!(
        read(key, 12, 2_000_000).await.expect("read"),
        Some(shorter),
        "saving the same search replaces it"
    );
    // a long game's key (a repeated position far into it) is kept as well as a short one, and
    // two keys that differ only at their very end are two searches
    let long = format!("{key} {}", "g1f3 g8f6 ".repeat(2_000));
    let longer = format!("{long}h2h3");
    let three = map_lines(3);
    s.save_human_search(&long, 12, 2_000_000, &three)
        .await
        .expect("a key of 20,000 characters is saved");
    assert_eq!(
        s.human_search(&long, 12, 2_000_000).await.expect("read"),
        Some(three)
    );
    assert_eq!(
        s.human_search(&longer, 12, 2_000_000).await.expect("read"),
        None,
        "a key that differs only at its end is another search"
    );
}

async fn human_profiles_are_one_per_user<S: Store>(s: &S) {
    let (ann, bob) = (UserId("ann".into()), UserId("bob".into()));
    assert_eq!(s.human_profile(&ann).await.expect("read"), None);
    s.save_human_profile(&ann, "profile\t1\nbuilt\tfirst")
        .await
        .expect("save");
    assert_eq!(
        s.human_profile(&bob).await.expect("read"),
        None,
        "one user's profile is not another's"
    );
    s.save_human_profile(&bob, "bob's").await.expect("save");
    s.save_human_profile(&ann, "profile\t1\nbuilt\tsecond")
        .await
        .expect("replace");
    assert_eq!(
        s.human_profile(&ann).await.expect("read").as_deref(),
        Some("profile\t1\nbuilt\tsecond")
    );
    assert_eq!(
        s.human_profile(&bob).await.expect("read").as_deref(),
        Some("bob's")
    );
}

/// Step 10as: the second engine's profile is one per user too, and never the first engine's.
async fn second_human_profiles_are_kept_apart<S: Store>(s: &S) {
    let (ann, bob) = (UserId("ann".into()), UserId("bob".into()));
    s.save_human_profile(&ann, "profile\t1")
        .await
        .expect("save");
    assert_eq!(
        s.human2_profile(&ann, SpeedBot::Mixed).await.expect("read"),
        None,
        "the first engine's profile is not the second's"
    );
    s.save_human2_profile(&ann, SpeedBot::Mixed, "profile2\t2\nbuilt\tfirst")
        .await
        .expect("save");
    assert_eq!(
        s.human2_profile(&bob, SpeedBot::Mixed).await.expect("read"),
        None,
        "one user's profile is not another's"
    );
    s.save_human2_profile(&bob, SpeedBot::Mixed, "bob's")
        .await
        .expect("save");
    s.save_human2_profile(&ann, SpeedBot::Mixed, "profile2\t2\nbuilt\tsecond")
        .await
        .expect("replace");
    assert_eq!(
        s.human2_profile(&ann, SpeedBot::Mixed)
            .await
            .expect("read")
            .as_deref(),
        Some("profile2\t2\nbuilt\tsecond")
    );
    assert_eq!(
        s.human2_profile(&bob, SpeedBot::Mixed)
            .await
            .expect("read")
            .as_deref(),
        Some("bob's")
    );
    assert_eq!(
        s.human_profile(&ann).await.expect("read").as_deref(),
        Some("profile\t1"),
        "the first engine's profile stays"
    );
}

/// Step 10bh: a user has one profile of the second engine per speed, each its own row.
async fn a_profile_is_kept_for_each_speed<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    for bot in SpeedBot::ALL {
        assert_eq!(s.human2_profile(&ann, bot).await.expect("read"), None);
        s.save_human2_profile(&ann, bot, bot.as_str())
            .await
            .expect("save");
    }
    s.save_human2_profile(&ann, SpeedBot::Rapid, "rapid, again")
        .await
        .expect("replace");
    for bot in SpeedBot::ALL {
        let wanted = match bot {
            SpeedBot::Rapid => "rapid, again",
            other => other.as_str(),
        };
        assert_eq!(
            s.human2_profile(&ann, bot).await.expect("read").as_deref(),
            Some(wanted)
        );
    }
}

fn detailed(user: &str, id: &str, secs: i64, origin: Origin) -> StoredGame {
    StoredGame {
        details: GameDetails {
            white_elo: Some(1500),
            black_elo: Some(1612),
            termination: Termination::Checkmate,
            speed: Speed::Rapid,
            opening_family: Some("Sicilian Defense".into()),
            origin,
        },
        ..game_at(user, id, secs)
    }
}

async fn game_details_round_trip<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let mut from_file = detailed("ann", "f1", 20, Origin::Own);
    from_file.source = SourceName::File;
    let mut bare = game_at("ann", "bare", 10);
    bare.details.termination = Termination::Unknown;
    s.save_game(&detailed("ann", "d1", 30, Origin::Own))
        .await
        .expect("save");
    s.save_game(&from_file).await.expect("a file game saves");
    s.save_game(&bare).await.expect("save");
    let games = s.games(&ann, page(0, 10)).await.expect("games");
    assert_eq!(games.len(), 3);
    assert_eq!(games[0], detailed("ann", "d1", 30, Origin::Own));
    assert_eq!(
        games[1].source,
        SourceName::File,
        "source `file` is accepted"
    );
    assert_eq!(games[1].details, from_file.details);
    assert_eq!(
        games[2].details, bare.details,
        "an unknown ending is stored as unknown"
    );
}

async fn set_game_details_fills_a_row_and_keeps_the_origin<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let own = s.save_game(&game("ann", "o")).await.expect("save").id;
    let study = s
        .save_game(&detailed("ann", "s", 5, Origin::Study))
        .await
        .expect("save")
        .id;
    let wanted = GameDetails {
        white_elo: Some(1400),
        black_elo: None,
        termination: Termination::Time,
        speed: Speed::Blitz,
        opening_family: Some("Pirc Defense".into()),
        origin: Origin::Study, // a caller cannot move a game to another origin through this call
    };
    s.set_game_details(own, &wanted).await.expect("set");
    s.set_game_details(study, &wanted).await.expect("set");
    let own = s.game(&ann, own).await.expect("game");
    assert_eq!(
        own.details,
        GameDetails {
            origin: Origin::Own,
            ..wanted.clone()
        }
    );
    let study = s.game(&ann, study).await.expect("a study game opens by id");
    assert_eq!(study.details, wanted);
    assert!(matches!(
        s.set_game_details(GameId(9999), &wanted).await,
        Err(StoreError::NotFound(_))
    ));
}

async fn a_new_game_has_no_code_to_check_and_a_code_can_be_set<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let own = s.save_game(&game("ann", "o")).await.expect("save").id;
    assert!(
        s.games_with_unchecked_code(10)
            .await
            .expect("list")
            .is_empty(),
        "a game saved now has its code already"
    );
    s.set_opening_code(own, Some("B01")).await.expect("set");
    assert_eq!(
        s.game(&ann, own)
            .await
            .expect("game")
            .opening_eco
            .as_deref(),
        Some("B01")
    );
    s.set_opening_code(own, None).await.expect("set none");
    assert_eq!(s.game(&ann, own).await.expect("game").opening_eco, None);
    assert!(matches!(
        s.set_opening_code(GameId(9999), Some("B01")).await,
        Err(StoreError::NotFound(_))
    ));
}

/// Everything the store says about the user, as text, for comparing two stores.
async fn about_the_user<S: Store>(s: &S, user: &UserId) -> Vec<String> {
    vec![
        format!("{:?}", s.games(user, page(0, 100)).await.expect("games")),
        format!("{:?}", s.latest_games(user, 100).await.expect("latest")),
        format!("{:?}", s.game_ids(user).await.expect("ids")),
        format!("{:?}", s.games_to_analyse(user).await.expect("queue")),
        format!(
            "{:?}",
            s.game_cards(user, page(0, 100)).await.expect("cards")
        ),
        format!("{:?}", s.analysis_counts(user).await.expect("counts")),
        format!("{:?}", s.puzzles(user).await.expect("puzzles")),
        format!("{:?}", s.due_reviews(user, day(30)).await.expect("due")),
    ]
}

/// The hard rule of Step 10e: a store with 5 own games plus 1 study game (with evals, a puzzle and
/// a review) answers every question about the user exactly like a store with the 5 own games.
async fn kept_apart_games_never_count_in_numbers_about_the_user<S: Store>(
    alone: &S,
    mixed: &S,
    origin: Origin,
) {
    let ann = UserId("ann".into());
    for store in [alone, mixed] {
        let mut ids = Vec::new();
        for (n, secs) in [100, 101, 102, 103, 104].into_iter().enumerate() {
            let id = store
                .save_game(&detailed("ann", &format!("own{n}"), secs, Origin::Own))
                .await
                .expect("save")
                .id;
            store
                .save_ply_evals(id, &[full_eval(0, Eval::Cp(10))])
                .await
                .expect("evals");
            ids.push(id);
        }
        // the first own game has a puzzle and a review; the first two are fully analysed
        store
            .add_puzzle(&ann, &new_puzzle(ids[0], 1, "e2e4"))
            .await
            .expect("puzzle");
        store
            .add_review(&ann, ReviewItem::new(ids[0], 1, day(10)))
            .await
            .expect("review");
        for id in &ids[..2] {
            store
                .set_analysis_version(&ann, *id, ANALYSIS_VERSION)
                .await
                .expect("version");
        }
    }
    // the study game is the newest, has evals, a puzzle and a review that is due
    let study = mixed
        .save_game(&detailed("ann", "apart1", 9_999, origin))
        .await
        .expect("save")
        .id;
    mixed
        .save_ply_evals(study, &[full_eval(0, Eval::Cp(300))])
        .await
        .expect("evals");
    mixed
        .add_puzzle(&ann, &new_puzzle(study, 1, "d2d4"))
        .await
        .expect("a puzzle of a kept-apart game can be stored");
    mixed
        .add_review(&ann, ReviewItem::new(study, 1, day(1)))
        .await
        .expect("a review of a kept-apart game can be stored");
    let want = about_the_user(alone, &ann).await;
    let got = about_the_user(mixed, &ann).await;
    for (i, (a, b)) in want.iter().zip(&got).enumerate() {
        assert_eq!(
            a, b,
            "about-you query #{i} changed when an apart game was added"
        );
    }
    // the study game is still a real game: it opens by id and keeps its evals
    let opened = mixed
        .game(&ann, study)
        .await
        .expect("a kept-apart game opens by id");
    assert_eq!(opened.details.origin, origin);
    assert_eq!(mixed.ply_evals(study).await.expect("evals").len(), 1);
}

fn stats(rules_version: u32) -> crate::cards::GameStats {
    crate::cards::GameStats {
        white_accuracy: Some(87.5),
        black_accuracy: None,
        white_counts: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        black_counts: [9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
        white_has: 0,
        black_has: 0,
        rules_version,
    }
}

async fn game_stats_round_trip_and_unknown_games_fail<S: Store>(s: &S) {
    let id = s.save_game(&game("ann", "a")).await.expect("save").id;
    assert_eq!(
        s.game_stats(id).await.expect("read"),
        None,
        "none before any save"
    );
    s.save_game_stats(id, &stats(1)).await.expect("save stats");
    assert_eq!(s.game_stats(id).await.expect("read"), Some(stats(1)));
    let newer = crate::cards::GameStats {
        white_accuracy: Some(60.0),
        ..stats(1)
    };
    s.save_game_stats(id, &newer).await.expect("replace");
    assert_eq!(
        s.game_stats(id).await.expect("read"),
        Some(newer),
        "saving again replaces"
    );
    let missing = s.save_game_stats(GameId(9999), &stats(1)).await;
    assert!(
        matches!(missing, Err(StoreError::NotFound(_))),
        "{missing:?}"
    );
}

/// Two rows with every field set one way and the other.
fn fact_rows() -> Vec<MoveFacts> {
    vec![
        MoveFacts {
            ply: 0,
            piece: Piece::Pawn,
            kinds: MoveKinds::default(),
            phase: Phase::Opening,
            clock_share: None,
            gap: None,
            difficulty: 0,
            only_move: false,
            reason: None,
            turning_point: false,
            themes: 0,
        },
        MoveFacts {
            ply: 1,
            piece: Piece::Queen,
            kinds: MoveKinds::CAPTURE.with(MoveKinds::CHECK),
            phase: Phase::Endgame,
            // a third: a store must give the number back exactly
            clock_share: Some(1.0 / 3.0),
            gap: Some(-0.125),
            difficulty: 4,
            only_move: true,
            reason: Some(MistakeReason::IgnoredThreat),
            turning_point: true,
            // a set of several themes, so a store that keeps one bit is caught
            themes: crate::themes::FORK | crate::themes::MATE_IN_2,
        },
    ]
}

async fn move_facts_round_trip_and_replace<S: Store>(s: &S) {
    let id = s.save_game(&game("ann", "a")).await.expect("save").id;
    let other = s.save_game(&game("ann", "b")).await.expect("save").id;
    assert!(
        s.move_facts(id).await.expect("read").is_empty(),
        "no facts before any save"
    );
    let rows = fact_rows();
    // saved out of order: they come back by ply
    let backwards: Vec<MoveFacts> = rows.iter().rev().cloned().collect();
    s.save_move_facts(id, 1, &backwards)
        .await
        .expect("save facts");
    assert_eq!(
        s.move_facts(id).await.expect("read"),
        rows,
        "every field comes back, ordered by ply"
    );
    assert!(
        s.move_facts(other).await.expect("read").is_empty(),
        "facts belong to their game"
    );
    let fewer = vec![MoveFacts {
        difficulty: 2,
        reason: Some(MistakeReason::Silly),
        ..rows[0].clone()
    }];
    s.save_move_facts(id, 2, &fewer).await.expect("replace");
    assert_eq!(
        s.move_facts(id).await.expect("read"),
        fewer,
        "saving again replaces every row of the game"
    );
    let missing = s.save_move_facts(GameId(9999), 1, &fewer).await;
    assert!(
        matches!(missing, Err(StoreError::NotFound(_))),
        "{missing:?}"
    );
}

/// Step 10r (S10r-11, S10r-12): `profile_rows` gives the user's own analysed games that have
/// facts, oldest first, the newest `last` of them, each with the user's moves only (their SAN,
/// facts and win chance before and after); never another user's, a study game, a game with no side
/// or one whose facts are not built yet.
async fn profile_rows_are_the_users_own_analysed_games_with_their_facts<S: Store>(s: &S) {
    use crate::grades::mover_chance;
    let ann = UserId("ann".into());
    let evals = |a: i32, b: i32, c: i32| {
        vec![
            PlyEval::bare(0, Eval::Cp(a)),
            PlyEval::bare(1, Eval::Cp(b)),
            PlyEval::bare(2, Eval::Cp(c)),
        ]
    };
    let mut ids = Vec::new();
    // two of ann's own analysed games with facts, saved newest first
    for (name, secs, e) in [
        ("new", 200, evals(0, -300, -300)),
        ("old", 100, evals(50, 40, 30)),
    ] {
        let id = s
            .save_game(&game_at("ann", name, secs))
            .await
            .expect("save")
            .id;
        s.save_ply_evals(id, &e).await.expect("evals");
        s.save_move_facts(id, 1, &fact_rows()).await.expect("facts");
        ids.push(id);
    }
    // facts not built yet, no known side, a study game, another user's game
    let no_facts = s
        .save_game(&game_at("ann", "nofacts", 300))
        .await
        .expect("save")
        .id;
    s.save_ply_evals(no_facts, &evals(0, 0, 0))
        .await
        .expect("evals");
    let no_side = StoredGame {
        my_color: None,
        ..game_at("ann", "noside", 400)
    };
    let no_side = s.save_game(&no_side).await.expect("save").id;
    let study = StoredGame {
        details: GameDetails {
            origin: Origin::Study,
            ..GameDetails::default()
        },
        ..game_at("ann", "study", 500)
    };
    let study = s.save_game(&study).await.expect("save").id;
    let bob = s
        .save_game(&game_at("bob", "bobs", 600))
        .await
        .expect("save")
        .id;
    for id in [no_side, study, bob] {
        s.save_ply_evals(id, &evals(0, 0, 0)).await.expect("evals");
        s.save_move_facts(id, 1, &fact_rows()).await.expect("facts");
    }
    let rows = s.profile_rows(&ann, None).await.expect("rows");
    assert_eq!(
        rows.iter().map(|g| g.id).collect::<Vec<_>>(),
        [ids[1], ids[0]],
        "oldest first; only her own analysed games with facts"
    );
    let newest = &rows[1];
    assert_eq!(newest.color, Color::White);
    assert_eq!(newest.result, GameResult::Draw);
    assert_eq!(
        newest.time_control,
        TimeControl::Clock {
            base_secs: 180,
            increment_secs: 2
        }
    );
    assert!(newest.accuracy.is_some());
    // ann is White: only ply 0 is hers; ply 1 is the rival's
    assert_eq!(newest.moves.len(), 1);
    let m = &newest.moves[0];
    assert_eq!((m.ply, m.san.as_str()), (0, "e4"));
    assert_eq!(m.facts, fact_rows()[0]);
    assert_eq!(m.chance_before, mover_chance(Color::White, Eval::Cp(0)));
    assert_eq!(m.chance_after, mover_chance(Color::White, Eval::Cp(-300)));
    assert!(m.cost() > 25.0, "she lost a lot with e4 here: {}", m.cost());
    // the window keeps the newest games
    let last = s.profile_rows(&ann, Some(1)).await.expect("rows");
    assert_eq!(
        last.iter().map(|g| g.id).collect::<Vec<_>>(),
        [ids[0]],
        "the window keeps the newest games"
    );
    // another user sees only their own
    let bobs = s
        .profile_rows(&UserId("bob".into()), None)
        .await
        .expect("rows");
    assert_eq!(
        bobs.iter().map(|g| g.id).collect::<Vec<_>>(),
        [bob],
        "another user sees only their own"
    );
    // adding a study game changed nothing (it was in the store from the start; so removing it
    // cannot be tried, but it is not in the rows above)
    assert!(
        rows.iter()
            .all(|g| g.id != study && g.id != no_side && g.id != no_facts)
    );
}

/// Step 10ar (S10ar-5): three of ann's games, each with one move of hers that has its own facts,
/// and a word of every kind finds exactly the games whose move carries it. Another user's game
/// and a study game never show up.
async fn search_finds_the_moments_each_word_names<S: Store>(s: &S) {
    use crate::details::{Origin, Speed};
    use crate::moments::parse;
    use crate::movefacts::{MoveKinds, Phase, Piece};
    let ann = UserId("ann".into());
    let big = Page {
        offset: 0,
        limit: 100,
    };
    let eval = |ply: u32, cp: i32, grade: Option<Grade>| PlyEval {
        grade,
        ..PlyEval::bare(ply, Eval::Cp(cp))
    };
    // (name, secs, result, speed, her move's facts, the evals, her grade)
    struct Case {
        name: &'static str,
        secs: i64,
        result: GameResult,
        speed: Speed,
        facts: MoveFacts,
        before: i32,
        after: i32,
        grade: Grade,
    }
    let quiet = fact_rows()[0].clone();
    let cases = [
        Case {
            name: "one",
            secs: 100,
            result: GameResult::WhiteWins,
            speed: Speed::Blitz,
            facts: MoveFacts {
                piece: Piece::Knight,
                kinds: MoveKinds::CAPTURE,
                phase: Phase::Opening,
                clock_share: Some(0.02),
                reason: Some(MistakeReason::HungPiece),
                turning_point: true,
                themes: crate::themes::FORK,
                ..quiet.clone()
            },
            before: 0,
            after: -400,
            grade: Grade::Blunder,
        },
        Case {
            name: "two",
            secs: 200,
            result: GameResult::BlackWins,
            speed: Speed::Rapid,
            facts: MoveFacts {
                piece: Piece::Queen,
                kinds: MoveKinds::CHECK,
                phase: Phase::Endgame,
                clock_share: Some(0.4),
                reason: Some(MistakeReason::Silly),
                ..quiet.clone()
            },
            before: 0,
            after: -60,
            grade: Grade::Mistake,
        },
        Case {
            name: "three",
            secs: 300,
            result: GameResult::Draw,
            speed: Speed::Classical,
            facts: MoveFacts {
                phase: Phase::Middlegame,
                // a pin she did not miss: the move was best, so no theme counts as missed
                themes: crate::themes::PIN,
                ..quiet.clone()
            },
            before: 350,
            after: 350,
            grade: Grade::Best,
        },
    ];
    let mut ids = Vec::new();
    for c in &cases {
        let mut g = game_at("ann", c.name, c.secs);
        g.result = c.result;
        g.details.speed = c.speed;
        let id = s.save_game(&g).await.expect("save").id;
        s.save_ply_evals(
            id,
            &[
                eval(0, c.before, Some(c.grade)),
                eval(1, c.after, None),
                eval(2, c.after, None),
            ],
        )
        .await
        .expect("evals");
        let rows = [
            c.facts.clone(),
            MoveFacts {
                ply: 1,
                ..quiet.clone()
            },
        ];
        s.save_move_facts(id, 1, &rows).await.expect("facts");
        ids.push(id);
    }
    // another user's game and a study game with the same kind of facts
    let bob = s
        .save_game(&game_at("bob", "bobs", 50))
        .await
        .expect("save")
        .id;
    let mut study = game_at("ann", "study", 60);
    study.details.origin = Origin::Study;
    let study = s.save_game(&study).await.expect("save").id;
    for id in [bob, study] {
        s.save_ply_evals(id, &[eval(0, 0, None), eval(1, 0, None), eval(2, 0, None)])
            .await
            .expect("evals");
        s.save_move_facts(id, 1, &fact_rows()).await.expect("facts");
    }
    // each word: the games (by the order they were made) it finds
    let words: [(&str, &[usize]); 38] = [
        ("", &[0, 1, 2]),
        ("capture", &[0]),
        ("check", &[1]),
        ("knight", &[0]),
        ("queen", &[1]),
        ("blunder", &[0]),
        ("mistake", &[1]),
        ("best", &[2]),
        // Step 10bj: she gave up 31.4 points in the first game and 5.5 in the second
        ("huge", &[]),
        ("big", &[0]),
        ("medium", &[]),
        ("small", &[1]),
        ("small big", &[0, 1]),
        ("big swing above 40", &[0]),
        ("even", &[0, 1]),
        ("winning", &[2]),
        ("losing", &[]),
        ("winning blunder", &[]),
        ("swing above 3", &[0, 1]),
        ("swing above 5", &[0, 1]),
        ("swing above 6", &[0]),
        ("swing above 30", &[0]),
        ("hung piece", &[0]),
        ("silly", &[1]),
        ("missed fork", &[0]),
        ("missed pin", &[]),
        ("not weak", &[]),
        ("opening", &[0]),
        ("endgame", &[1]),
        ("clock under 3", &[0]),
        ("clock 25 to 50", &[1]),
        ("turning point", &[0]),
        ("won", &[0]),
        ("lost", &[1]),
        ("drawn", &[2]),
        ("rapid", &[1]),
        ("blunder queen", &[]),
        ("knight queen", &[0, 1]),
    ];
    for (text, expected) in words {
        let found = s
            .search_moments(&ann, &parse(text), big)
            .await
            .expect("search");
        let got: Vec<GameId> = {
            let mut g: Vec<GameId> = found.moments.iter().map(|m| m.game).collect();
            g.sort_by_key(|g| g.0);
            g
        };
        let want: Vec<GameId> = expected.iter().map(|i| ids[*i]).collect();
        assert_eq!(got, want, "the moments word {text:?}");
        assert_eq!(found.total as usize, want.len(), "the total of {text:?}");
        assert_eq!(found.games as usize, want.len(), "the games of {text:?}");
    }
    // the biggest swing comes first, and a page is a page
    let all = s
        .search_moments(&ann, &parse(""), big)
        .await
        .expect("search");
    assert_eq!(
        all.moments.iter().map(|m| m.game).collect::<Vec<_>>(),
        [ids[0], ids[1], ids[2]],
        "the moments are ordered by the win chance they gave up"
    );
    let second = s
        .search_moments(
            &ann,
            &parse(""),
            Page {
                offset: 1,
                limit: 1,
            },
        )
        .await
        .expect("search");
    assert_eq!((second.total, second.moments.len()), (3, 1));
    assert_eq!(second.moments[0].game, ids[1]);
    // the panel counts what a click would find
    let facets = s.moment_facets(&ann, &parse("")).await.expect("facets");
    let count = |word: &str| {
        facets
            .iter()
            .flat_map(|g| &g.values)
            .find(|v| v.word == word)
            .map(|v| v.count)
    };
    assert_eq!(
        (count("silly"), count("rapid"), count("won")),
        (Some(1), Some(1), Some(1))
    );
    assert_eq!(count("clock under 3"), Some(1));
}

async fn games_without_facts_of_this_version_are_listed<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let mut ids = Vec::new();
    for (user, name) in [("ann", "a"), ("bob", "b"), ("ann", "c"), ("ann", "raw")] {
        ids.push(s.save_game(&game(user, name)).await.expect("save").id);
    }
    // the last game is not analysed
    for (user, id) in [(&ann, ids[0]), (&bob, ids[1]), (&ann, ids[2])] {
        s.set_analysis_version(user, id, ANALYSIS_VERSION)
            .await
            .expect("version");
    }
    // an async closure: it borrows the store and its future is awaited where it is called
    let listed = async |version: u32, limit: u32| -> Vec<GameId> {
        s.games_needing_facts(version, limit)
            .await
            .expect("list")
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    };
    assert_eq!(
        listed(1, 10).await,
        ids[..3],
        "every user's analysed games without facts, oldest first"
    );
    assert_eq!(listed(1, 2).await, ids[..2], "at most the limit");
    s.save_move_facts(ids[1], 1, &fact_rows())
        .await
        .expect("save");
    assert_eq!(listed(1, 10).await, [ids[0], ids[2]]);
    assert_eq!(
        listed(2, 10).await,
        ids[..3],
        "facts of another version do not count"
    );
    let (_, first) = s.games_needing_facts(1, 1).await.expect("list").remove(0);
    assert_eq!(first, game("ann", "a"), "the whole game comes with its id");
}

async fn game_cards_are_one_page_newest_first_per_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let mut ids = Vec::new();
    for i in 0..5 {
        ids.push(
            s.save_game(&game_at("ann", &format!("g{i}"), i))
                .await
                .expect("save")
                .id,
        );
    }
    s.save_game(&game("bob", "b")).await.expect("save bob");
    s.save_game(&detailed("ann", "study", 9, Origin::Study))
        .await
        .expect("study");
    s.set_analysis_version(&ann, ids[3], ANALYSIS_VERSION)
        .await
        .expect("version");
    s.save_game_stats(ids[3], &stats(crate::cards::RULES_VERSION))
        .await
        .expect("stats");
    let first = s.game_cards(&ann, page(0, 2)).await.expect("cards");
    let second = s.game_cards(&ann, page(2, 2)).await.expect("cards");
    let rest = s.game_cards(&ann, page(4, 10)).await.expect("cards");
    let order: Vec<GameId> = first
        .iter()
        .chain(&second)
        .chain(&rest)
        .map(|c| c.id)
        .collect();
    let newest_first: Vec<GameId> = ids.iter().rev().copied().collect();
    assert_eq!(
        order, newest_first,
        "newest id first, own games of this user only"
    );
    assert_eq!((first.len(), second.len(), rest.len()), (2, 2, 1));
    let analysed = &first[1];
    assert_eq!(analysed.id, ids[3]);
    assert_eq!(analysed.stats, Some(stats(crate::cards::RULES_VERSION)));
    assert_eq!(analysed.analysis_version, ANALYSIS_VERSION);
    assert!(analysed.analysed());
    assert_eq!(first[0].stats, None, "a game with no stats has none");
    assert!(!first[0].analysed());
    let card = &first[0];
    assert_eq!(card.ply_count, 2);
    assert_eq!(card.source_id, "g4");
    assert_eq!(card.white, "ann");
    assert_eq!(card.my_rating, Some(1500));
    assert_eq!(card.opening_eco.as_deref(), Some("C20"));
    let last = &plies()[1];
    assert_eq!(
        card.last_ply,
        Some((last.fen_before.clone(), last.uci.clone()))
    );
    assert!(card.final_fen().is_some(), "the last move can be played");
}

async fn stale_stats_are_listed_again_and_hidden_from_cards<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let a = s.save_game(&game_at("ann", "a", 0)).await.expect("save").id;
    let b = s.save_game(&game_at("ann", "b", 1)).await.expect("save").id;
    let waiting = s.save_game(&game_at("ann", "w", 2)).await.expect("save").id;
    for id in [a, b] {
        s.set_analysis_version(&ann, id, ANALYSIS_VERSION)
            .await
            .expect("version");
    }
    // any other version counts as older rules: the store compares with `!=`
    let (now, old) = (
        crate::cards::RULES_VERSION,
        crate::cards::RULES_VERSION.wrapping_add(1),
    );
    let ids = |l: Vec<(GameId, StoredGame)>| l.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
    let needing = ids(s.games_needing_stats(now, 10).await.expect("list"));
    assert_eq!(
        needing,
        vec![a, b],
        "analysed games without stats; never a waiting one"
    );
    s.save_game_stats(a, &stats(now)).await.expect("save");
    s.save_game_stats(b, &stats(old)).await.expect("save");
    let needing = ids(s.games_needing_stats(now, 10).await.expect("list"));
    assert_eq!(needing, vec![b], "stats under other rules are stale");
    let needing = ids(s.games_needing_stats(old, 10).await.expect("list"));
    assert_eq!(needing, vec![a], "and the other way round");
    assert_eq!(
        s.games_needing_stats(now, 0).await.expect("list").len(),
        0,
        "limit 0 lists nothing"
    );
    let cards = s.game_cards(&ann, page(0, 10)).await.expect("cards");
    let card_b = cards.iter().find(|c| c.id == b).expect("b");
    assert_eq!(
        card_b.stats, None,
        "stats under other rules are hidden until rewritten"
    );
    let _ = waiting;
}

async fn study_cards_are_their_own_paged_list<S: Store>(s: &S) {
    let (ann, bob) = (UserId("ann".into()), UserId("bob".into()));
    let own = s
        .save_game(&detailed("ann", "o1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let mut dated = detailed("ann", "s1", 200, Origin::Study);
    dated.pgn = "[Event \"x\"]\n[Date \"1930.??.??\"]\n\n1. e4 *".into();
    let first = s.save_game(&dated).await.expect("save").id;
    let second = s
        .save_game(&detailed("ann", "s2", 300, Origin::Study))
        .await
        .expect("save")
        .id;
    s.save_game(&detailed("bob", "s3", 400, Origin::Study))
        .await
        .expect("save");
    let all = s.study_cards(&ann, page(0, 10)).await.expect("cards");
    assert_eq!(all.total, 2, "only ann's study games are counted");
    let ids: Vec<GameId> = all.cards.iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![second, first], "newest saved first, no own game");
    let one = s.study_cards(&ann, page(0, 1)).await.expect("page 1");
    let two = s.study_cards(&ann, page(1, 1)).await.expect("page 2");
    assert_eq!((one.total, two.total), (2, 2), "the total ignores the page");
    assert_eq!(one.cards[0].id, second);
    assert_eq!(two.cards[0].id, first);
    assert!(one.cards[0].details.origin == Origin::Study);
    assert_eq!(one.cards[0].pgn_date, None, "no Date tag, no date");
    assert_eq!(
        two.cards[0].pgn_date.as_deref(),
        Some("1930.??.??"),
        "the file's own date text, as vague as the file wrote it"
    );
    let mine = s.game_cards(&ann, page(0, 10)).await.expect("own cards");
    assert_eq!(mine.iter().map(|c| c.id).collect::<Vec<_>>(), vec![own]);
    assert_eq!(
        s.study_cards(&bob, page(0, 10)).await.expect("bob").total,
        1
    );
    assert_eq!(
        s.study_cards(&UserId("nobody".into()), page(0, 10))
            .await
            .expect("empty")
            .total,
        0
    );
}

async fn study_games_wait_in_their_own_queue<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    s.save_game(&detailed("ann", "o1", 100, Origin::Own))
        .await
        .expect("save");
    let old = s
        .save_game(&detailed("ann", "s1", 200, Origin::Study))
        .await
        .expect("save")
        .id;
    let new = s
        .save_game(&detailed("ann", "s2", 300, Origin::Study))
        .await
        .expect("save")
        .id;
    s.save_game(&detailed("bob", "s3", 400, Origin::Study))
        .await
        .expect("save");
    let queue = s.study_to_analyse(&ann).await.expect("study queue");
    assert_eq!(
        queue.iter().map(|q| q.id).collect::<Vec<_>>(),
        vec![new, old],
        "ann's study games only, newest first"
    );
    assert_eq!(s.games_to_analyse(&ann).await.expect("own queue").len(), 1);
    s.set_analysis_version(&ann, new, ANALYSIS_VERSION)
        .await
        .expect("version");
    let queue = s.study_to_analyse(&ann).await.expect("study queue");
    assert_eq!(queue.iter().map(|q| q.id).collect::<Vec<_>>(), vec![old]);
}

/// Step 10aw: a game played from a position of another game keeps that game and ply. The games
/// played from one game come back in move order, per user, and a card names the game it came from.
async fn engine_games_keep_where_they_were_played_from<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let mut source = detailed("ann", "src", 100, Origin::Own);
    source.white = "Ann".into();
    source.black = "Rival".into();
    // two more half-moves, so there is a position before White's second move and after it
    for (san, uci, fen) in [
        (
            "Nf3",
            "g1f3",
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
        ),
        (
            "Nc6",
            "b8c6",
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2",
        ),
    ] {
        source.plies.push(Ply {
            san: san.into(),
            uci: uci.into(),
            fen_before: Fen(fen.into()),
            clock_ms: None,
        });
    }
    let source = s.save_game(&source).await.expect("save").id;
    let mut ids = Vec::new();
    for (id, secs) in [("f1", 200), ("f2", 300), ("f3", 400), ("f4", 500)] {
        let mut g = detailed("ann", id, secs, Origin::Engine);
        g.source = SourceName::Engine;
        ids.push(s.save_game(&g).await.expect("save").id);
    }
    // three from the source, saved out of move order; the fourth from the normal start
    for (id, ply, level) in [(ids[0], 3, 3), (ids[1], 0, 4), (ids[2], 1, 5)] {
        let mut info = engine_info(level);
        info.from_game = Some(source);
        info.from_ply = Some(ply);
        s.save_engine_game(&ann, id, &info).await.expect("keep");
    }
    s.save_engine_game(&ann, ids[3], &engine_info(6))
        .await
        .expect("keep");

    let back = s
        .engine_game(&ann, ids[0])
        .await
        .expect("read")
        .expect("kept");
    assert_eq!((back.from_game, back.from_ply), (Some(source), Some(3)));
    let back = s
        .engine_game(&ann, ids[3])
        .await
        .expect("read")
        .expect("kept");
    assert_eq!((back.from_game, back.from_ply), (None, None));

    let played = s.engine_games_from(&ann, source).await.expect("list");
    assert_eq!(
        played
            .iter()
            .map(|g| (g.id, g.ply, g.level))
            .collect::<Vec<_>>(),
        vec![(ids[1], 0, 4), (ids[2], 1, 5), (ids[0], 3, 3)],
        "in move order"
    );
    assert_eq!(
        s.engine_games_from(&bob, source).await.expect("list"),
        Vec::new()
    );
    assert_eq!(
        s.engine_games_from(&ann, ids[3]).await.expect("list"),
        Vec::new()
    );

    let engine_games = crate::search::SearchQuery {
        view: Origin::Engine,
        filters: Vec::new(),
        unknown: Vec::new(),
        sort: crate::search::Sort::Newest,
        understood_words: 0,
    };
    let cards = s
        .search_games(&ann, &engine_games, page(0, 10))
        .await
        .expect("search")
        .cards;
    let card = |id| cards.iter().find(|c| c.id == id).expect("a card");
    let from = card(ids[0]).from.clone().expect("a from line");
    assert_eq!(
        (
            from.game,
            from.ply,
            from.white.as_str(),
            from.black.as_str()
        ),
        (source, 3, "Ann", "Rival")
    );
    // ply 3 is after White's second move
    assert_eq!(from.move_number, 2);
    let start = card(ids[1]).from.clone().expect("a from line");
    assert_eq!((start.ply, start.move_number), (0, 0));
    assert_eq!(card(ids[3]).from, None);
}

fn engine_info(level: u8) -> crate::play::EngineGameInfo {
    crate::play::EngineGameInfo {
        level,
        mode: crate::assist::AssistLevel::Custom,
        custom: vec![crate::assist::Helper::Card, crate::assist::Helper::Undo],
        hints: u32::from(level),
        undos: 2,
        book_line: (level % 2 == 1).then(|| "Scandinavian Defense".to_owned()),
        book_moves: (level % 2 == 1).then(|| "e2e4 d7d5".to_owned()),
        start_fen: START_FEN.into(),
        from_game: None,
        from_ply: None,
        ended_by: crate::play::End::Checkmate,
        human_engine: match level {
            3 => Some(crate::levels::HumanEngine::New),
            4 => Some(crate::levels::HumanEngine::Aj),
            _ => None,
        },
    }
}

/// Step 10k: engine games keep their level, mode, start and ending; they wait in a queue of their
/// own (never the own or study one); the results come back newest first and per user.
async fn engine_games_keep_their_extras_and_wait_in_their_own_queue<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let mine = |id: &str, secs: i64, result: GameResult, color: Color| {
        let mut g = detailed("ann", id, secs, Origin::Engine);
        g.source = SourceName::Engine;
        g.result = result;
        g.my_color = Some(color);
        g
    };
    let first = s
        .save_game(&mine("e1", 100, GameResult::WhiteWins, Color::White))
        .await
        .expect("save")
        .id;
    let second = s
        .save_game(&mine("e2", 200, GameResult::WhiteWins, Color::Black))
        .await
        .expect("save")
        .id;
    let own = s
        .save_game(&detailed("ann", "o1", 300, Origin::Own))
        .await
        .expect("save")
        .id;
    let mut theirs = detailed("bob", "e3", 400, Origin::Engine);
    theirs.source = SourceName::Engine;
    let bobs = s.save_game(&theirs).await.expect("save").id;
    assert_eq!(
        s.engine_game(&ann, first).await.expect("read"),
        None,
        "nothing kept yet"
    );
    s.save_engine_game(&ann, first, &engine_info(3))
        .await
        .expect("keep");
    s.save_engine_game(&ann, second, &engine_info(5))
        .await
        .expect("keep");
    assert_eq!(
        s.engine_game(&ann, first).await.expect("read"),
        Some(engine_info(3))
    );
    s.save_engine_game(&ann, second, &engine_info(4))
        .await
        .expect("keep");
    assert_eq!(
        s.engine_game(&ann, second).await.expect("read"),
        Some(engine_info(4)),
        "which engine played is kept"
    );
    s.save_engine_game(&ann, second, &engine_info(5))
        .await
        .expect("keep");
    // keeping again replaces
    s.save_engine_game(&ann, first, &engine_info(4))
        .await
        .expect("keep again");
    assert_eq!(
        s.engine_game(&ann, first)
            .await
            .expect("read")
            .map(|i| i.level),
        Some(4)
    );
    // only his own engine games: not an own game, not another user's, not a missing one
    assert!(
        s.save_engine_game(&ann, own, &engine_info(1))
            .await
            .is_err(),
        "an own game has no engine extras"
    );
    assert!(
        s.save_engine_game(&ann, bobs, &engine_info(1))
            .await
            .is_err(),
        "another user's game"
    );
    assert!(
        s.save_engine_game(&ann, GameId(9999), &engine_info(1))
            .await
            .is_err()
    );
    assert_eq!(
        s.engine_game(&ann, bobs).await.expect("read"),
        None,
        "never another user's"
    );
    assert_eq!(s.engine_game(&ann, own).await.expect("read"), None);
    // the queue: his engine games only, newest first, apart from the other two
    let queue = s.engine_to_analyse(&ann).await.expect("queue");
    assert_eq!(
        queue.iter().map(|q| q.id).collect::<Vec<_>>(),
        vec![second, first]
    );
    assert_eq!(
        s.games_to_analyse(&ann)
            .await
            .expect("own")
            .iter()
            .map(|q| q.id)
            .collect::<Vec<_>>(),
        vec![own]
    );
    assert!(s.study_to_analyse(&ann).await.expect("study").is_empty());
    s.set_analysis_version(&ann, second, ANALYSIS_VERSION)
        .await
        .expect("version");
    assert_eq!(s.engine_to_analyse(&ann).await.expect("queue").len(), 1);
    // results: newest first, with level and colour, at most `limit`, never another user's
    let results = s.engine_results(&ann, 10).await.expect("results");
    assert_eq!(
        results
            .iter()
            .map(|r| (r.level, r.my_color))
            .collect::<Vec<_>>(),
        vec![(5, Color::Black), (4, Color::White)]
    );
    assert_eq!(results[0].outcome(), crate::levels::Outcome::Loss);
    assert_eq!(results[1].outcome(), crate::levels::Outcome::Win);
    // each result says when it was played (Step 10ax: "Last: lost · 16 Dec" under an opponent)
    assert_eq!(
        results[0].played_at - results[1].played_at,
        100,
        "the games were played 100 seconds apart, newest first"
    );
    assert!(results[1].played_at > 0);
    assert_eq!(s.engine_results(&ann, 1).await.expect("results").len(), 1);
    assert!(
        s.engine_results(&bob, 10)
            .await
            .expect("results")
            .is_empty(),
        "bob never saved an engine extra"
    );
}

/// Step 10l: attempts and drill reviews are per user, only for own games, and never show up as
/// puzzle reviews or games.
/// Step 10q: an opening drill line's SM-2 state is one row per line and user, replaced by the
/// next, and invisible to puzzle and endgame reviews; its answers count for the streak.
async fn line_reviews_are_kept_apart_replaced_and_logged<S: Store>(s: &S) {
    let (ann, bob) = (UserId("ann".into()), UserId("bob".into()));
    let line = "black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5";
    let other = "white:d2d4 d7d5 c2c4 e7e6 b1c3 g8f6";
    let mut item = ReviewItem::new(GameId(0), 0, day(1));
    assert!(s.line_reviews(&ann).await.expect("read").is_empty());
    s.save_line_review(&ann, line, item).await.expect("save");
    item.due = day(8);
    item.reps = 2;
    item.interval_days = 6;
    s.save_line_review(&ann, line, item).await.expect("replace");
    s.save_line_review(&ann, other, ReviewItem::new(GameId(0), 0, day(3)))
        .await
        .expect("save");
    s.save_line_review(&bob, line, ReviewItem::new(GameId(0), 0, day(5)))
        .await
        .expect("save");
    let mine = s.line_reviews(&ann).await.expect("read");
    assert_eq!(mine.len(), 2, "replacing keeps one row per line: {mine:?}");
    assert_eq!(
        mine.iter().find(|(i, _)| i == line).map(|(_, r)| *r),
        Some(item)
    );
    let theirs = s.line_reviews(&bob).await.expect("read");
    assert_eq!(theirs.len(), 1);
    assert_eq!(
        theirs[0].1.due,
        day(5),
        "another user's review is theirs alone"
    );
    // puzzle and endgame reviews never see a line
    assert!(s.due_reviews(&ann, day(30)).await.expect("due").is_empty());
    assert!(s.endgame_reviews(&ann).await.expect("read").is_empty());
    // an answer counts for the streak: its day is listed once, beside the puzzle days
    assert!(s.puzzle_answer_days(&ann).await.expect("days").is_empty());
    s.log_line_answer(&ann, line, day(2), 5).await.expect("log");
    s.log_line_answer(&ann, other, day(2), 3)
        .await
        .expect("log");
    assert_eq!(
        s.puzzle_answer_days(&ann).await.expect("days"),
        vec![day(2)]
    );
    assert!(s.puzzle_answer_days(&bob).await.expect("days").is_empty());
    // Step 10bi: a line's own answers, oldest first, never another line's or another user's
    s.log_line_answer(&ann, line, day(3), 3).await.expect("log");
    assert_eq!(
        s.line_answers(&ann, line).await.expect("answers"),
        vec![day(2), day(3)]
    );
    assert_eq!(
        s.line_answers(&ann, other).await.expect("answers"),
        vec![day(2)]
    );
    assert!(
        s.line_answers(&bob, line)
            .await
            .expect("answers")
            .is_empty()
    );
    assert!(
        s.line_answers(&ann, "black:nothing")
            .await
            .expect("answers")
            .is_empty()
    );
}

/// Step 10br: any game of the user's can have a star, twice is once, it can be taken off, and
/// nobody can star a game of somebody else (S10br-10).
async fn a_star_is_on_or_off_for_any_game_of_the_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let mut ids = Vec::new();
    for (key, secs, origin) in [
        ("o1", 100, Origin::Own),
        ("o2", 200, Origin::Own),
        ("s1", 300, Origin::Study),
        ("e1", 400, Origin::Engine),
    ] {
        let game = detailed("ann", key, secs, origin);
        ids.push(s.save_game(&game).await.expect("save").id);
    }
    let theirs = s
        .save_game(&detailed("bob", "b1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let stars = async |user: &UserId| s.starred_games(user).await.expect("read");
    assert!(stars(&ann).await.is_empty());
    for id in [ids[2], ids[0], ids[3], ids[0]] {
        s.set_star(&ann, id, true).await.expect("star");
    }
    s.set_star(&bob, theirs, true).await.expect("bob stars");
    assert_eq!(stars(&ann).await, vec![ids[0], ids[2], ids[3]], "by id");
    assert_eq!(stars(&bob).await, vec![theirs], "each user has their own");
    // the card of a game says it too
    let cards = s.game_cards(&ann, page(0, 10)).await.expect("cards");
    let on: Vec<GameId> = cards.iter().filter(|c| c.starred).map(|c| c.id).collect();
    assert_eq!(on, vec![ids[0]]);
    // off, and off again
    s.set_star(&ann, ids[0], false).await.expect("off");
    s.set_star(&ann, ids[0], false).await.expect("still off");
    s.set_star(&ann, ids[1], false).await.expect("never on");
    assert_eq!(stars(&ann).await, vec![ids[2], ids[3]], "the star is off");
    for (user, game) in [(&bob, ids[1]), (&ann, theirs), (&ann, GameId(9_999))] {
        for on in [true, false] {
            assert!(
                matches!(
                    s.set_star(user, game, on).await,
                    Err(StoreError::NotFound(_))
                ),
                "{user:?} {game:?} {on}"
            );
        }
    }
    assert_eq!(stars(&bob).await, vec![theirs]);
}

/// Step 10t: a reviewed game keeps the first day, is per user, never changes a schedule, and only
/// an own game can be noted (S10t-4).
async fn reviewed_games_keep_their_first_day_per_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let day = |d: u8| Date::from_calendar_date(2026, time::Month::December, d).expect("date");
    let own = s
        .save_game(&detailed("ann", "o1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let other = s
        .save_game(&detailed("ann", "o2", 200, Origin::Own))
        .await
        .expect("save")
        .id;
    let study = s
        .save_game(&detailed("ann", "s1", 300, Origin::Study))
        .await
        .expect("save")
        .id;
    assert!(s.reviewed_games(&ann).await.expect("read").is_empty());
    s.mark_reviewed(&ann, other, day(9)).await.expect("note");
    s.mark_reviewed(&ann, own, day(8)).await.expect("note");
    // noting again keeps the first day
    s.mark_reviewed(&ann, own, day(10))
        .await
        .expect("note again");
    assert_eq!(
        s.reviewed_games(&ann).await.expect("read"),
        vec![(own, day(8)), (other, day(9))],
        "by game id, with the first day"
    );
    assert!(s.reviewed_games(&bob).await.expect("read").is_empty());
    for (user, game) in [(&bob, own), (&ann, study), (&ann, GameId(9_999))] {
        assert!(
            matches!(
                s.mark_reviewed(user, game, day(1)).await,
                Err(StoreError::NotFound(_))
            ),
            "{user:?} {game:?}"
        );
    }
    // nothing leaked into the schedules or the answers log
    assert!(s.puzzle_answer_days(&ann).await.expect("days").is_empty());
}

/// Step 10ax: the five new puzzles of a day are kept for that day (the first set stays), per user
/// and per day, in order, and a puzzle that is gone (its game was deleted) drops out of the set.
async fn day_puzzles_are_kept_per_user_and_day_and_the_first_set_stays<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let day = |d: u8| Date::from_calendar_date(2026, time::Month::December, d).expect("date");
    let g = s
        .save_game(&detailed("ann", "d1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let g2 = s
        .save_game(&detailed("ann", "d2", 200, Origin::Own))
        .await
        .expect("save")
        .id;
    let a = s
        .add_puzzle(&ann, &new_puzzle(g, 2, "e2e4"))
        .await
        .expect("add");
    let b = s
        .add_puzzle(&ann, &new_puzzle(g, 4, "d2d4"))
        .await
        .expect("add");
    let c = s
        .add_puzzle(&ann, &new_puzzle(g2, 2, "g1f3"))
        .await
        .expect("add");
    assert_eq!(
        s.day_puzzles(&ann, day(8)).await.expect("read"),
        None,
        "nothing kept yet"
    );
    // kept in the order given, not the order of the ids
    s.keep_day_puzzles(&ann, day(8), &[c, a, b])
        .await
        .expect("keep");
    assert_eq!(
        s.day_puzzles(&ann, day(8)).await.expect("read"),
        Some(vec![c, a, b])
    );
    // the first set stays: keeping another changes nothing
    s.keep_day_puzzles(&ann, day(8), &[b])
        .await
        .expect("keep again");
    assert_eq!(
        s.day_puzzles(&ann, day(8)).await.expect("read"),
        Some(vec![c, a, b])
    );
    // another day and another user are apart
    assert_eq!(s.day_puzzles(&ann, day(9)).await.expect("read"), None);
    assert_eq!(s.day_puzzles(&bob, day(8)).await.expect("read"), None);
    s.keep_day_puzzles(&ann, day(9), &[b]).await.expect("keep");
    assert_eq!(
        s.day_puzzles(&ann, day(9)).await.expect("read"),
        Some(vec![b])
    );
    // a puzzle that is not his, or does not exist, is refused and nothing is kept
    for bad in [PuzzleId(9_999)] {
        assert!(
            matches!(
                s.keep_day_puzzles(&ann, day(10), &[a, bad]).await,
                Err(StoreError::NotFound(_))
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        s.keep_day_puzzles(&bob, day(10), &[a]).await,
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(s.day_puzzles(&ann, day(10)).await.expect("read"), None);
}

/// Step 10ax: deleting a game takes its plies, evaluations, puzzles, reviews and notes with it, is
/// per user, and a game that came from a site is never saved again by a later fetch (a file game
/// can be imported again).
async fn a_deleted_game_goes_with_what_hangs_on_it_and_site_games_never_come_back<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let day = Date::from_calendar_date(2026, time::Month::December, 8).expect("date");
    let gone = s
        .save_game(&detailed("ann", "x1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let kept = s
        .save_game(&detailed("ann", "x2", 200, Origin::Own))
        .await
        .expect("save")
        .id;
    let mut study = detailed("ann", "s1", 300, Origin::Study);
    study.source = SourceName::File;
    let study_id = s.save_game(&study).await.expect("save").id;
    let theirs = s
        .save_game(&detailed("bob", "x1", 100, Origin::Own))
        .await
        .expect("bob saves the same site game under his own id")
        .id;
    for g in [gone, kept] {
        s.add_puzzle(&ann, &new_puzzle(g, 2, "e2e4"))
            .await
            .expect("puzzle");
        s.add_review(&ann, ReviewItem::new(g, 2, day))
            .await
            .expect("review");
    }
    s.mark_reviewed(&ann, gone, day).await.expect("note");
    s.set_star(&ann, gone, true).await.expect("star");
    // not his game, or no game: nothing happens
    for (user, game) in [(&bob, gone), (&ann, GameId(9_999))] {
        assert!(
            matches!(
                s.delete_game(user, game).await,
                Err(StoreError::NotFound(_))
            ),
            "{user:?} {game:?}"
        );
    }
    assert!(
        s.game(&ann, gone).await.is_ok(),
        "the refused delete changed nothing"
    );

    s.delete_game(&ann, gone).await.expect("delete");
    assert!(matches!(
        s.game(&ann, gone).await,
        Err(StoreError::NotFound(_))
    ));
    assert_eq!(
        s.review(&ann, gone, 2).await.expect("read"),
        None,
        "its review is gone"
    );
    assert!(
        s.review(&ann, kept, 2).await.expect("read").is_some(),
        "the other game's stays"
    );
    let puzzles = s.puzzles(&ann).await.expect("puzzles");
    assert_eq!(
        puzzles.iter().map(|p| p.game).collect::<Vec<_>>(),
        vec![kept]
    );
    assert!(s.reviewed_games(&ann).await.expect("read").is_empty());
    assert!(s.starred_games(&ann).await.expect("read").is_empty());
    assert!(s.ply_evals(gone).await.expect("read").is_empty());
    assert!(s.game(&bob, theirs).await.is_ok(), "bob's copy stays");

    // a later fetch sends it again: it is not saved, and nothing new is counted
    let again = s
        .save_game(&detailed("ann", "x1", 100, Origin::Own))
        .await
        .expect("save again");
    assert!(!again.is_new, "a deleted site game is not new");
    assert_eq!(
        s.game_ids(&ann).await.expect("ids"),
        vec![kept],
        "only his own games count"
    );
    // another user can still have it
    assert!(s.game(&bob, theirs).await.is_ok());
    // a deleted game blocks only itself: a new game of his, and a new game of bob's, still come in
    assert!(
        s.save_game(&detailed("ann", "x3", 400, Origin::Own))
            .await
            .expect("save")
            .is_new,
        "another game of his is new"
    );
    assert!(
        s.save_game(&detailed("bob", "x3", 400, Origin::Own))
            .await
            .expect("save")
            .is_new,
        "the same id under another user is new"
    );

    // a file game may be imported again after it was deleted
    s.delete_game(&ann, study_id)
        .await
        .expect("delete the study game");
    assert!(s.save_game(&study).await.expect("save").is_new);
}

async fn endgame_attempts_and_reviews_are_kept_apart_per_user<S: Store>(s: &S) {
    use crate::endgames::Attempt;
    use crate::levels::Outcome;
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let own = s
        .save_game(&detailed("ann", "o1", 100, Origin::Own))
        .await
        .expect("save")
        .id;
    let study = s
        .save_game(&detailed("ann", "s1", 200, Origin::Study))
        .await
        .expect("save")
        .id;
    let attempt = |game, secs: i64, result| Attempt {
        game,
        ply: 7,
        result,
        moves: vec!["a1a8".into(), "e8d7".into()],
        played_at: OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(secs),
    };
    let before = format!("{:?}", s.latest_games(&ann, 10).await.expect("games"));
    assert!(s.endgame_attempts(&ann).await.expect("read").is_empty());
    s.save_endgame_attempt(&ann, &attempt(own, 900, Outcome::Win))
        .await
        .expect("save");
    s.save_endgame_attempt(&ann, &attempt(own, 500, Outcome::Loss))
        .await
        .expect("save");
    assert_eq!(
        s.endgame_attempts(&ann).await.expect("read"),
        vec![
            attempt(own, 500, Outcome::Loss),
            attempt(own, 900, Outcome::Win)
        ]
    );
    assert!(s.endgame_attempts(&bob).await.expect("read").is_empty());
    for (user, game) in [(&bob, own), (&ann, study), (&ann, GameId(9_999))] {
        assert!(matches!(
            s.save_endgame_attempt(user, &attempt(game, 1, Outcome::Draw))
                .await,
            Err(StoreError::NotFound(_))
        ));
        assert!(matches!(
            s.save_endgame_review(user, ReviewItem::new(game, 7, day(1)))
                .await,
            Err(StoreError::NotFound(_))
        ));
    }
    let mut item = ReviewItem::new(own, 7, day(1));
    s.save_endgame_review(&ann, item).await.expect("save");
    item.due = day(8);
    item.reps = 2;
    s.save_endgame_review(&ann, item).await.expect("replace");
    assert_eq!(s.endgame_reviews(&ann).await.expect("read"), vec![item]);
    assert!(s.endgame_reviews(&bob).await.expect("read").is_empty());
    // a puzzle review of the same position lives beside it
    assert_eq!(s.review(&ann, own, 7).await.expect("read"), None);
    assert!(s.due_reviews(&ann, day(30)).await.expect("due").is_empty());
    s.add_review(&ann, ReviewItem::new(own, 7, day(2)))
        .await
        .expect("puzzle review");
    assert_eq!(s.endgame_reviews(&ann).await.expect("read"), vec![item]);
    assert_eq!(
        format!("{:?}", s.latest_games(&ann, 10).await.expect("games")),
        before
    );
    // replacing one review leaves another ply, another game and another user alone
    let second = s
        .save_game(&detailed("ann", "o2", 300, Origin::Own))
        .await
        .expect("save")
        .id;
    let theirs = s
        .save_game(&detailed("bob", "o3", 400, Origin::Own))
        .await
        .expect("save")
        .id;
    let other_ply = ReviewItem::new(own, 9, day(3));
    let other_game = ReviewItem::new(second, 7, day(3));
    let other_user = ReviewItem::new(theirs, 7, day(3));
    for (user, review) in [(&ann, other_ply), (&ann, other_game), (&bob, other_user)] {
        s.save_endgame_review(user, review).await.expect("save");
    }
    s.save_endgame_review(&ann, item).await.expect("replace");
    let mut kept = s.endgame_reviews(&ann).await.expect("read");
    kept.sort_by_key(|r| (r.game.0, r.ply));
    assert_eq!(kept, vec![item, other_ply, other_game]);
    assert_eq!(
        s.endgame_reviews(&bob).await.expect("read"),
        vec![other_user]
    );
}

/// Step 10k: one game in progress per user, replaced by the next save, gone after a delete.
async fn the_game_in_progress_is_one_per_user<S: Store>(s: &S) {
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    assert_eq!(s.live_game(&ann).await.expect("read"), None);
    s.save_live_game(&ann, "{\"moves\":[]}")
        .await
        .expect("save");
    s.save_live_game(&bob, "bob's").await.expect("save");
    s.save_live_game(&ann, "{\"moves\":[\"e2e4\"]}")
        .await
        .expect("replace");
    assert_eq!(
        s.live_game(&ann).await.expect("read").as_deref(),
        Some("{\"moves\":[\"e2e4\"]}")
    );
    assert_eq!(
        s.live_game(&bob).await.expect("read").as_deref(),
        Some("bob's")
    );
    s.delete_live_game(&ann).await.expect("delete");
    assert_eq!(s.live_game(&ann).await.expect("read"), None);
    assert_eq!(
        s.live_game(&bob).await.expect("read").as_deref(),
        Some("bob's"),
        "bob's is untouched"
    );
    s.delete_live_game(&ann)
        .await
        .expect("deleting nothing is fine");
}

/// The hard rule of Step 10w, through the real import path: importing a file of study games
/// into a store with own games changes no answer about the user.
async fn study_import_never_counts_in_numbers_about_the_user<S: Store>(alone: &S, mixed: &S) {
    const FILE: &str = concat!(
        include_str!("../../tests/fixtures/lichess_1.pgn"),
        "\n\n",
        include_str!("../../tests/fixtures/chesscom_1.pgn"),
        "\n\n",
        include_str!("../../tests/fixtures/lichess_2.pgn"),
    );
    let ann = UserId("ann".into());
    for store in [alone, mixed] {
        let mut ids = Vec::new();
        for (n, secs) in [100, 101, 102, 103].into_iter().enumerate() {
            ids.push(
                store
                    .save_game(&detailed("ann", &format!("own{n}"), secs, Origin::Own))
                    .await
                    .expect("save")
                    .id,
            );
        }
        for id in &ids[..2] {
            store
                .set_analysis_version(&ann, *id, ANALYSIS_VERSION)
                .await
                .expect("version");
        }
    }
    let want = about_the_user(alone, &ann).await;
    let report = crate::study::import_pgn(mixed, &ann, FILE, at(5_000))
        .await
        .expect("import");
    assert_eq!(report.added, 3, "{report:?}");
    let again = crate::study::import_pgn(mixed, &ann, FILE, at(5_000))
        .await
        .expect("import again");
    assert_eq!((again.added, again.already_there), (0, 3));
    let got = about_the_user(mixed, &ann).await;
    for (i, (a, b)) in want.iter().zip(&got).enumerate() {
        assert_eq!(a, b, "about-you query #{i} changed after a file import");
    }
    assert_eq!(
        mixed
            .study_cards(&ann, page(0, 10))
            .await
            .expect("cards")
            .total,
        3
    );
    let queue = mixed.study_to_analyse(&ann).await.expect("queue");
    assert_eq!(queue.len(), 3, "the imported games wait for analysis");
}

// ---- Step 10h: search

/// A game with `n` plies (the two test plies repeated), for the length words.
fn plies_n(n: usize) -> Vec<Ply> {
    plies().into_iter().cycle().take(n).collect()
}

struct Fixture {
    ann: UserId,
    /// (key, id) in the order saved.
    ids: Vec<(&'static str, GameId)>,
}

/// One set of games for every search test, with a second user's games that match every word.
async fn search_fixture<S: Store>(s: &S) -> Fixture {
    const DAY: i64 = 86_400;
    struct G {
        key: &'static str,
        secs: i64,
        mine: Option<Color>,
        result: GameResult,
        speed: Speed,
        family: Option<&'static str>,
        end: Termination,
        white: &'static str,
        black: &'static str,
        plies: usize,
        origin: Origin,
        acc: Option<(f64, f64)>,
    }
    let own = |key, secs, mine, result, speed, family, end, white, black, plies, acc| G {
        key,
        secs,
        mine,
        result,
        speed,
        family,
        end,
        white,
        black,
        plies,
        origin: Origin::Own,
        acc,
    };
    let study = |key, secs, result, family, end, white, black, acc| G {
        key,
        secs,
        mine: None,
        result,
        speed: Speed::Unknown,
        family,
        end,
        white,
        black,
        plies: 2,
        origin: Origin::Study,
        acc,
    };
    use GameResult::{BlackWins as BW, Draw as D, WhiteWins as WW};
    let games = vec![
        own(
            "a",
            0,
            Some(Color::White),
            WW,
            Speed::Rapid,
            Some("Sicilian Defense"),
            Termination::Checkmate,
            "ann",
            "rival",
            20,
            Some((95.0, 50.0)),
        ),
        own(
            "b",
            2 * DAY,
            Some(Color::Black),
            WW,
            Speed::Blitz,
            Some("Queen's Gambit Declined"),
            Termination::Resignation,
            "O'Brien_%",
            "ann",
            90,
            Some((80.0, 70.0)),
        ),
        own(
            "c",
            6 * DAY,
            Some(Color::White),
            BW,
            Speed::Bullet,
            Some("Caro-Kann Defense"),
            Termination::Time,
            "ann",
            "rival",
            30,
            Some((60.0, 99.0)),
        ),
        own(
            "d",
            8 * DAY,
            Some(Color::Black),
            BW,
            Speed::Classical,
            Some("Sicilian Defense"),
            Termination::Abandoned,
            "rival",
            "ann",
            100,
            None,
        ),
        own(
            "e",
            -20 * DAY,
            Some(Color::White),
            D,
            Speed::Daily,
            None,
            Termination::Stalemate,
            "ann",
            "rival",
            2,
            None,
        ),
        study(
            "s1",
            DAY,
            WW,
            Some("Sicilian Defense"),
            Termination::Checkmate,
            "Najdorf, M",
            "Opponent",
            None,
        ),
        study(
            "s2",
            3 * DAY,
            BW,
            Some("Queen's Gambit"),
            Termination::Time,
            "Karpov",
            "Kasparov",
            Some((40.0, 85.0)),
        ),
    ];
    let mut ids = Vec::new();
    for g in &games {
        let mut game = game_at("ann", g.key, g.secs);
        game.my_color = g.mine;
        game.result = g.result;
        game.white = g.white.into();
        game.black = g.black.into();
        game.plies = plies_n(g.plies);
        // ratings (white, black) and what each side's moves were (Step 10ab); the counts are in
        // `Grade::ALL` order, so slot 6 is Inaccuracy, 7 Mistake, 8 Miss and 9 Blunder
        let (white_elo, black_elo) = match g.key {
            "a" => (Some(1500), Some(1600)),
            "b" => (Some(1000), Some(1250)),
            "c" => (Some(1800), Some(1700)),
            "d" => (Some(1400), Some(1100)),
            _ => (None, None),
        };
        game.details = GameDetails {
            termination: g.end,
            speed: g.speed,
            opening_family: g.family.map(str::to_owned),
            origin: g.origin,
            white_elo,
            black_elo,
        };
        let id = s.save_game(&game).await.expect("save").id;
        if let Some((white, black)) = g.acc {
            let (white_counts, black_counts, white_has, black_has) = match g.key {
                "a" => ([0, 0, 0, 0, 0, 0, 0, 0, 0, 1], [0; 10], 1, 0),
                // a Miss (2) that is a missed mate (8)
                "b" => ([0; 10], [0, 0, 0, 0, 0, 0, 0, 2, 1, 0], 0, 10),
                "c" => ([0, 0, 0, 0, 0, 0, 1, 0, 0, 0], [0; 10], 4, 0),
                _ => ([0; 10], [0; 10], 2, 1),
            };
            let stats = crate::cards::GameStats {
                white_accuracy: Some(white),
                black_accuracy: Some(black),
                white_counts,
                black_counts,
                white_has,
                black_has,
                rules_version: crate::cards::RULES_VERSION,
            };
            s.save_game_stats(id, &stats).await.expect("stats");
            // the games with stats are the analysed ones
            s.set_analysis_version(&UserId("ann".into()), id, ANALYSIS_VERSION)
                .await
                .expect("analysed");
        }
        // Step 10br: one own game and one study game have a star
        if matches!(g.key, "c" | "s2") {
            s.set_star(&UserId("ann".into()), id, true)
                .await
                .expect("star");
        }
        ids.push((g.key, id));
    }
    // bob's games would match nearly every word: they must never show up for ann
    for (key, origin) in [("bob-own", Origin::Own), ("bob-study", Origin::Study)] {
        let mut game = game_at("bob", key, 7 * DAY);
        game.details = GameDetails {
            termination: Termination::Checkmate,
            speed: Speed::Rapid,
            opening_family: Some("Sicilian Defense".into()),
            origin,
            ..GameDetails::default()
        };
        game.result = GameResult::WhiteWins;
        let id = s.save_game(&game).await.expect("save bob").id;
        s.set_star(&UserId("bob".into()), id, true)
            .await
            .expect("bob's star");
    }
    Fixture {
        ann: UserId("ann".into()),
        ids,
    }
}

fn search_context() -> crate::search::SearchContext {
    // 2023-11-22 is a Wednesday; the fixture's first game is on 2023-11-14 (UTC)
    crate::search::SearchContext {
        today: Date::from_calendar_date(2023, Month::November, 22).expect("date"),
        offset: time::UtcOffset::UTC,
    }
}

async fn search_keys<S: Store>(s: &S, fx: &Fixture, text: &str) -> Vec<&'static str> {
    let query = crate::search::parse(text, &search_context());
    let found = s
        .search_games(&fx.ann, &query, page(0, 100))
        .await
        .unwrap_or_else(|e| panic!("search {text:?}: {e}"));
    assert_eq!(
        found.total as usize,
        found.cards.len(),
        "{text:?}: the total counts what the page shows when it fits"
    );
    found
        .cards
        .iter()
        .map(|c| {
            fx.ids
                .iter()
                .find(|(_, id)| *id == c.id)
                .map_or("?", |(k, _)| *k)
        })
        .collect()
}

async fn search_finds_the_games_each_word_names<S: Store>(s: &S) {
    let fx = search_fixture(s).await;
    // (words, the games it must find, newest saved first)
    let table: &[(&str, &[&str])] = &[
        ("", &["e", "d", "c", "b", "a"]),
        ("lost", &["c", "b"]),
        ("won", &["d", "a"]),
        ("drawn", &["e"]),
        ("lost black", &["b"]),
        ("white", &["e", "c", "a"]),
        ("rapid sicilian", &["a"]),
        ("sicilian", &["d", "a"]),
        ("blitz rapid", &["b", "a"]),
        ("lost blitz", &["b"]),
        ("daily", &["e"]),
        ("queen's gambit", &["b"]),
        ("caro-kann", &["c"]),
        ("vs rival", &["e", "d", "c", "a"]),
        ("vs o'brien", &["b"]),
        ("vs o_brien", &[]),
        ("under 10 moves", &["e"]),
        ("under 11 moves", &["e", "a"]),
        ("over 40 moves", &["d", "b"]),
        ("accuracy below 70", &["c"]),
        ("accuracy above 90", &["a"]),
        ("resigned", &["b"]),
        ("on time", &["c"]),
        ("checkmate", &["a"]),
        ("stalemate", &["e"]),
        ("abandoned", &["d"]),
        ("today", &["d"]),
        ("this week", &["d", "c"]),
        ("last month", &["e"]),
        ("in october", &["e"]),
        ("since 2023-11-16", &["d", "c", "b"]),
        ("this year", &["e", "d", "c", "b", "a"]),
        ("blah lost", &["c", "b"]),
        ("study", &["s2", "s1"]),
        ("study games", &["s2", "s1"]),
        ("my games lost", &["c", "b"]),
        ("study white won", &["s1"]),
        ("study black won", &["s2"]),
        ("study draw", &[]),
        ("study vs najdorf", &["s1"]),
        ("study accuracy above 80", &["s2"]),
        ("study sicilian", &["s1"]),
        // Step 10ab: ratings, analysed, has a, ranges, date phrases
        ("rating above 1250", &["c", "a"]),
        ("rating below 1200", &["d"]),
        ("rating between 1100 and 1250", &["d", "b"]),
        ("rival above 1500", &["c", "a"]),
        ("rival below 1100", &["b"]),
        ("rival between 1400 and 1600", &["d", "a"]),
        ("rating above 1250 rival above 1650", &["c"]),
        ("analysed", &["c", "b", "a"]),
        ("not analysed", &["e", "d"]),
        ("has blunder", &["a"]),
        ("has miss", &["b"]),
        ("has missed mate", &["b"]),
        ("has brilliant", &["c"]),
        ("has miss has brilliant", &["c", "b"]),
        ("study has miss", &["s2"]),
        ("study has blunder", &["s2"]),
        ("accuracy between 55 and 85", &["c", "b"]),
        ("between 30 and 50 moves", &["d", "b"]),
        ("last 7 days", &["d", "c", "b"]),
        ("last 30 days", &["e", "d", "c", "b", "a"]),
        ("between 2023-11-15 and 2023-11-20", &["c", "b"]),
        // Step 10p: starts with (every fixture game plays e4 e5 e4 e5 ... as far as it goes)
        ("starts with e4 e5", &["e", "d", "c", "b", "a"]),
        ("starts with 1.e4 e5 2.e4", &["d", "c", "b", "a"]),
        ("starts with e5", &[]),
        (
            "starts with e4 e5 e4 e5 e4 e5 e4 e5 e4 e5 e4 e5 e4 e5 e4 e5 e4 e5 e4 e5",
            &["d", "c", "b", "a"],
        ),
        ("study starts with e4", &["s2", "s1"]),
        // the whole family name only: "queen's gambit" is the start of "queen's gambit declined"
        ("opening queen's gambit declined", &["b"]),
        ("opening queen's gambit", &[]),
        ("queen's gambit", &["b"]),
        ("opening sicilian defense white", &["a"]),
        // Step 10br: the star
        ("starred", &["c"]),
        ("not starred", &["e", "d", "b", "a"]),
        ("starred lost", &["c"]),
        ("starred won", &[]),
        ("study starred", &["s2"]),
    ];
    for (text, expected) in table {
        let found = search_keys(s, &fx, text).await;
        assert_eq!(&found, expected, "search {text:?}");
    }
    // the store and the in-memory rule agree on every word of the table
    let mut cards = s.game_cards(&fx.ann, page(0, 100)).await.expect("own");
    cards.extend(
        s.study_cards(&fx.ann, page(0, 100))
            .await
            .expect("study")
            .cards,
    );
    for (text, _) in table {
        let query = crate::search::parse(text, &search_context());
        let mut by_rule: Vec<GameId> = cards
            .iter()
            .filter(|c| query.matches(c))
            .map(|c| c.id)
            .collect();
        by_rule.sort_by_key(|id| std::cmp::Reverse(id.0));
        let found = s
            .search_games(&fx.ann, &query, page(0, 100))
            .await
            .expect("search");
        let by_store: Vec<GameId> = found.cards.iter().map(|c| c.id).collect();
        assert_eq!(
            by_store, by_rule,
            "the store and SearchQuery::matches differ on {text:?}"
        );
    }
}

/// Step 10ab: every sort gives the order the Rust rule gives, with the explicit order on the
/// fixture (ties newest first, games without a value last).
async fn search_sorts_every_way<S: Store>(s: &S) {
    use crate::search::Sort;
    let fx = search_fixture(s).await;
    let expected: &[(Sort, &[&str])] = &[
        (Sort::Newest, &["e", "d", "c", "b", "a"]),
        (Sort::Oldest, &["a", "b", "c", "d", "e"]),
        (Sort::AccuracyLow, &["c", "b", "a", "e", "d"]),
        (Sort::AccuracyHigh, &["a", "b", "c", "e", "d"]),
        (Sort::MostMistakes, &["b", "c", "a", "e", "d"]),
        (Sort::BiggestRatingGap, &["d", "b", "c", "a", "e"]),
        (Sort::Longest, &["d", "b", "c", "a", "e"]),
        (Sort::Shortest, &["e", "a", "c", "b", "d"]),
    ];
    let cards = s.game_cards(&fx.ann, page(0, 100)).await.expect("own");
    for (sort, keys) in expected {
        let mut query = crate::search::parse("", &search_context());
        query.sort = *sort;
        let found = s
            .search_games(&fx.ann, &query, page(0, 100))
            .await
            .expect("search");
        let got: Vec<&str> = found
            .cards
            .iter()
            .map(|c| {
                fx.ids
                    .iter()
                    .find(|(_, id)| *id == c.id)
                    .map_or("?", |(k, _)| *k)
            })
            .collect();
        assert_eq!(&got, keys, "sort {sort:?}");
        let mut by_rule = cards.clone();
        by_rule.sort_by(|a, b| sort.compare(a, b));
        assert_eq!(
            found.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            by_rule.iter().map(|c| c.id).collect::<Vec<_>>(),
            "the store and Sort::compare differ on {sort:?}"
        );
    }
    // a sort combines with filters and with paging
    let mut query = crate::search::parse("rapid blitz bullet", &search_context());
    query.sort = Sort::AccuracyLow;
    let one = s
        .search_games(&fx.ann, &query, page(1, 1))
        .await
        .expect("page");
    assert_eq!(one.total, 3);
    assert_eq!(one.cards.len(), 1, "the second of three under accuracy low");
}

/// Step 10ab: the filter panel's counts equal what the search finds, for every value of every
/// group: ticking a value with the other kinds applied shows exactly `count` games.
async fn search_facets_equal_the_search_for_every_value<S: Store>(s: &S) {
    let fx = search_fixture(s).await;
    let ctx = search_context();
    for text in [
        "",
        "lost",
        "lost blitz",
        "rapid sicilian",
        "has miss",
        "analysed rating above 1000",
        "starred",
        "study",
        "study sicilian",
    ] {
        let query = crate::search::parse(text, &ctx);
        let facets = s
            .search_facets(&fx.ann, &query, &ctx)
            .await
            .unwrap_or_else(|e| panic!("facets {text:?}: {e}"));
        let found = s
            .search_games(&fx.ann, &query, page(0, 100))
            .await
            .expect("search");
        assert_eq!(
            facets.total, found.total,
            "{text:?}: the total is the search's"
        );
        for group in &facets.groups {
            for value in &group.values {
                let mut other = query.clone();
                other.filters.retain(|f| f.kind() != group.kind);
                other.filters.push(value.filter.clone());
                let shown = s
                    .search_games(&fx.ann, &other, page(0, 100))
                    .await
                    .expect("search")
                    .total;
                assert_eq!(
                    value.count,
                    shown,
                    "{text:?}: {:?} {:?} counts {} but ticking it shows {shown}",
                    group.kind,
                    value.filter.describe(),
                    value.count
                );
                assert_eq!(
                    value.selected,
                    query.filters.contains(&value.filter),
                    "{text:?}: {:?} selected",
                    value.filter.describe()
                );
            }
        }
    }
    // an empty search: the ranges are the lowest and highest of the data
    let all = s
        .search_facets(&fx.ann, &crate::search::parse("", &ctx), &ctx)
        .await
        .expect("facets");
    let range = |kind| {
        all.groups
            .iter()
            .find(|g| g.kind == kind)
            .and_then(|g| g.range)
            .map(|r| (r.min, r.max))
    };
    assert_eq!(
        range(crate::search::FilterKind::Rating),
        Some((1100.0, 1800.0))
    );
    assert_eq!(
        range(crate::search::FilterKind::Rival),
        Some((1000.0, 1700.0))
    );
    assert_eq!(range(crate::search::FilterKind::Length), Some((1.0, 50.0)));
    assert_eq!(all.all, 5, "my games: five");
}

async fn search_pages_and_counts_and_never_crosses_users_or_views<S: Store>(s: &S) {
    let fx = search_fixture(s).await;
    let q = crate::search::parse("lost", &search_context());
    let first = s
        .search_games(&fx.ann, &q, page(0, 1))
        .await
        .expect("page 1");
    let second = s
        .search_games(&fx.ann, &q, page(1, 1))
        .await
        .expect("page 2");
    assert_eq!(
        (first.total, second.total),
        (2, 2),
        "the total ignores the page"
    );
    assert_eq!((first.cards.len(), second.cards.len()), (1, 1));
    assert_ne!(first.cards[0].id, second.cards[0].id);
    let nobody = UserId("nobody".into());
    let none = s
        .search_games(&nobody, &q, page(0, 10))
        .await
        .expect("search");
    assert_eq!(
        (none.total, none.cards.len()),
        (0, 0),
        "another user's games are never found"
    );
    // a search in my games never returns a study game, and the other way round
    let everything = crate::search::parse("", &search_context());
    let mine = s
        .search_games(&fx.ann, &everything, page(0, 100))
        .await
        .expect("mine");
    assert!(mine.cards.iter().all(|c| c.details.origin == Origin::Own));
    assert_eq!(mine.total, 5);
    let study = crate::search::parse("study", &search_context());
    let theirs = s
        .search_games(&fx.ann, &study, page(0, 100))
        .await
        .expect("study");
    assert!(
        theirs
            .cards
            .iter()
            .all(|c| c.details.origin == Origin::Study)
    );
    assert_eq!(theirs.total, 2);
    // a name with quotes, a semicolon and wildcards is only text
    let nasty = crate::search::parse("vs x');drop", &search_context());
    assert_eq!(nasty.filters.len(), 1, "the name is understood as one word");
    let found = s
        .search_games(&fx.ann, &nasty, page(0, 10))
        .await
        .expect("no SQL error");
    assert_eq!(found.total, 0);
    assert_eq!(
        s.games(&fx.ann, page(0, 100)).await.expect("games").len(),
        5,
        "nothing was dropped"
    );
}

/// Step 10aq: practice answers come back in the order they were saved with their order numbers,
/// per user; a band is one per user and theme and is replaced by the next one set; and none of it
/// touches the user's own puzzles, reviews or answers log.
async fn outside_answers_and_levels_are_kept_apart_per_user<S: Store>(s: &S) {
    use crate::outside::{Answer, Band, Level, OutsideTheme};
    let ann = UserId("ann".into());
    let bob = UserId("bob".into());
    let day = Date::from_calendar_date(2026, time::Month::December, 9).expect("date");
    let answer = |puzzle: &str, theme: OutsideTheme, band: Band, solved: bool| Answer {
        seq: 0,
        puzzle: puzzle.to_owned(),
        theme,
        band,
        day,
        solved,
    };
    assert!(
        s.outside_answers(&ann).await.expect("read").is_empty(),
        "a new store has no practice answers"
    );
    assert_eq!(
        s.outside_level(&ann, OutsideTheme::Fork)
            .await
            .expect("read"),
        None
    );
    let one = s
        .add_outside_answer(&ann, &answer("00abc", OutsideTheme::Fork, Band::Easy, true))
        .await
        .expect("add");
    let two = s
        .add_outside_answer(
            &ann,
            &answer("00abc", OutsideTheme::Pin, Band::Middle, false),
        )
        .await
        .expect("add");
    let theirs = s
        .add_outside_answer(&bob, &answer("00xyz", OutsideTheme::Fork, Band::Easy, true))
        .await
        .expect("add");
    assert!(
        0 < one && one < two && two < theirs,
        "order numbers start above zero and grow with each save"
    );
    let mine = s.outside_answers(&ann).await.expect("read");
    assert_eq!(
        mine.iter()
            .map(|a| (a.seq, a.puzzle.as_str(), a.theme, a.band, a.solved))
            .collect::<Vec<_>>(),
        vec![
            (one, "00abc", OutsideTheme::Fork, Band::Easy, true),
            (two, "00abc", OutsideTheme::Pin, Band::Middle, false),
        ],
        "another user sees none of them: only my own answers, oldest first, with everything that was saved"
    );
    assert_eq!(mine[0].day, day);
    assert_eq!(
        s.outside_answers(&bob).await.expect("read").len(),
        1,
        "another user sees only their own answers"
    );
    // the band of a theme: one per user, replaced by the next
    s.set_outside_level(
        &ann,
        OutsideTheme::Fork,
        Level {
            band: Band::Middle,
            since: one,
        },
    )
    .await
    .expect("set");
    assert_eq!(
        s.outside_level(&ann, OutsideTheme::Fork)
            .await
            .expect("read"),
        Some(Level {
            band: Band::Middle,
            since: one
        }),
        "the level is what was set"
    );
    assert_eq!(
        s.outside_level(&ann, OutsideTheme::Pin)
            .await
            .expect("read"),
        None
    );
    assert_eq!(
        s.outside_level(&bob, OutsideTheme::Fork)
            .await
            .expect("read"),
        None
    );
    s.set_outside_level(
        &ann,
        OutsideTheme::Fork,
        Level {
            band: Band::Easy,
            since: two,
        },
    )
    .await
    .expect("set");
    assert_eq!(
        s.outside_level(&ann, OutsideTheme::Fork)
            .await
            .expect("read"),
        Some(Level {
            band: Band::Easy,
            since: two
        }),
        "setting a level again replaces it"
    );
    // replacing one level touches no other theme's level and no other user's
    s.set_outside_level(
        &ann,
        OutsideTheme::Pin,
        Level {
            band: Band::Harder,
            since: two,
        },
    )
    .await
    .expect("set");
    s.set_outside_level(
        &bob,
        OutsideTheme::Fork,
        Level {
            band: Band::Middle,
            since: theirs,
        },
    )
    .await
    .expect("set");
    s.set_outside_level(
        &ann,
        OutsideTheme::Fork,
        Level {
            band: Band::Middle,
            since: theirs,
        },
    )
    .await
    .expect("replace");
    assert_eq!(
        s.outside_level(&ann, OutsideTheme::Pin)
            .await
            .expect("read"),
        Some(Level {
            band: Band::Harder,
            since: two
        }),
        "another theme keeps its level"
    );
    assert_eq!(
        s.outside_level(&bob, OutsideTheme::Fork)
            .await
            .expect("read"),
        Some(Level {
            band: Band::Middle,
            since: theirs
        }),
        "another user keeps their level"
    );
    // kept apart: no puzzle, no review, no answers-log day came out of any of it
    assert!(s.puzzles(&ann).await.expect("read").is_empty());
    assert!(s.puzzle_answer_days(&ann).await.expect("read").is_empty());
    assert!(
        s.due_reviews(&ann, Date::MAX)
            .await
            .expect("read")
            .is_empty(),
        "practice answers make no review"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> ReviewItem {
        ReviewItem {
            interval_days: 6,
            ease: 2.36,
            reps: 2,
            misses: 1,
            ..ReviewItem::new(GameId(1), 4, day(10))
        }
    }

    #[test]
    fn b062_the_fixtures_hold_the_numbers_the_round_trips_rely_on() {
        assert_eq!(full_eval(0, Eval::Cp(1)).second, Some(Eval::Cp(-35)));
        assert_eq!(full_eval(1, Eval::Cp(1)).second, Some(Eval::Mate(4)));
        let evals: Vec<Eval> = map_lines(4).iter().map(|l| l.eval).collect();
        assert_eq!(
            evals,
            [Eval::Cp(30), Eval::Mate(-2), Eval::Cp(10), Eval::Cp(0)]
        );
    }

    #[test]
    fn s6_11_the_fixture_check_accepts_a_full_item_and_names_every_missing_field() {
        all_state_set(&full());
        let fresh = ReviewItem::new(GameId(1), 4, day(10));
        let each = [
            ReviewItem {
                interval_days: fresh.interval_days,
                ..full()
            },
            ReviewItem {
                ease: fresh.ease,
                ..full()
            },
            ReviewItem {
                reps: fresh.reps,
                ..full()
            },
            ReviewItem {
                misses: fresh.misses,
                ..full()
            },
        ];
        for item in each {
            let result = std::panic::catch_unwind(|| all_state_set(&item));
            assert!(result.is_err(), "{item:?} must be refused");
        }
    }

    /// Runs a future that never waits (every fake store answer is ready at once).
    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    /// A contract function that did nothing would pass every store, so each one is run once on the
    /// fake and what it leaves behind is checked: the mutant "this function does nothing" fails.
    #[test]
    fn s10i_mutants_each_contract_function_does_real_work_on_the_fake_store() {
        use crate::fakes::FakeStore;
        let ann = UserId("ann".into());
        let own = |s: &FakeStore| block_on(s.games(&ann, page(0, 100))).expect("games");
        let study = |s: &FakeStore| block_on(s.study_cards(&ann, page(0, 100))).expect("study");

        let s = FakeStore::default();
        block_on(game_details_round_trip(&s));
        assert_eq!(own(&s).len(), 3);

        let s = FakeStore::default();
        block_on(set_game_details_fills_a_row_and_keeps_the_origin(&s));
        assert_eq!(own(&s).len(), 1);
        assert_eq!(study(&s).total, 1);

        let (alone, mixed) = (FakeStore::default(), FakeStore::default());
        block_on(kept_apart_games_never_count_in_numbers_about_the_user(
            &alone,
            &mixed,
            Origin::Study,
        ));
        assert_eq!((own(&alone).len(), own(&mixed).len()), (5, 5));
        assert_eq!((study(&alone).total, study(&mixed).total), (0, 1));

        let s = FakeStore::default();
        block_on(study_games_wait_in_their_own_queue(&s));
        assert_eq!(block_on(s.study_to_analyse(&ann)).expect("queue").len(), 1);

        let (alone, mixed) = (FakeStore::default(), FakeStore::default());
        block_on(study_import_never_counts_in_numbers_about_the_user(
            &alone, &mixed,
        ));
        assert_eq!((own(&alone).len(), own(&mixed).len()), (4, 4));
        assert_eq!((study(&alone).total, study(&mixed).total), (0, 3));
    }

    #[test]
    fn s10i_mutants_about_the_user_lists_every_answer_of_the_store() {
        use crate::fakes::FakeStore;
        let ann = UserId("ann".into());
        let s = FakeStore::default();
        block_on(s.save_game(&game("ann", "a"))).expect("save");
        let all = block_on(about_the_user(&s, &ann));
        assert_eq!(all.len(), 8);
        assert!(all[0].contains("source_id: \"a\""), "{}", all[0]);
        assert!(all.iter().all(|a| !a.is_empty() && a != "xyzzy"));
    }

    #[test]
    fn s10i_mutants_the_search_fixture_holds_bobs_games_with_the_details_every_word_would_match() {
        use crate::fakes::FakeStore;
        let bob = UserId("bob".into());
        let s = FakeStore::default();
        block_on(search_fixture(&s));
        let own = block_on(s.games(&bob, page(0, 10))).expect("bob's games");
        let study = block_on(s.study_cards(&bob, page(0, 10))).expect("bob's study");
        assert_eq!((own.len(), study.total), (1, 1));
        let expected = |origin| GameDetails {
            termination: Termination::Checkmate,
            speed: Speed::Rapid,
            opening_family: Some("Sicilian Defense".into()),
            origin,
            ..GameDetails::default()
        };
        assert_eq!(own[0].details, expected(Origin::Own));
        assert_eq!(own[0].played_at, at(7 * 86_400));
        assert_eq!(study.cards[0].details, expected(Origin::Study));
    }
}
