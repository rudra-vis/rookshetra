//! Step 10as, the test of part 4: bots from the player's 30-minute games and from judged sets
//! of outside games, twin games and matches between any two of them with any picker, and the rows
//! the report reads. Every test uses fixed seeds and fakes.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::error::EngineError;
use coach_core::fakes::FakeStore;
use coach_core::human::{self, Counted, Tier, Wanted};
use coach_core::human2::{
    Piece, matches,
    matches::{Player, Tally},
    pick1::Picker,
    selfplay,
    selfplay::{Bot, End, Record},
    sets, twin,
};
use coach_core::model::{
    Analysis, Color, EngineLine, Eval, Fen, GameResult, Limits, MapLine, Ply, PlyEval, SourceName,
    StoredGame, TimeControl, UserId,
};
use coach_core::ports::{Engine, Store};
use std::collections::HashMap;

/// Every legal move gets a line, all level.
struct Flat;

impl Engine for Flat {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        Ok(Analysis {
            lines: fen
                .legal_ucis()
                .into_iter()
                .take(usize::from(limits.multipv))
                .map(|uci| EngineLine {
                    eval: Eval::Cp(20),
                    pv: vec![uci],
                })
                .collect(),
        })
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let positions = coach_core::history::replay(start, moves)?;
        self.analyse(positions.last().unwrap_or(start), limits)
            .await
    }
}

/// White moves only knights, Black only pawns.
const SHUFFLE: &str = "Nf3 h6 Nc3 a6 Ne4 b6 Nh4 c6 Ng3 d6 Nf3 e6";

/// Four outside games in the sets' file format: ids 1 and 2 study White, 3 studies Black, 4 both.
fn set_file() -> String {
    let row = |id: u32, sides: &str, result: &str, sans: &str| {
        format!("{id}\t{sides}\trapid\t600+0\t960\t940\t{result}\t{sans}\n")
    };
    [
        row(1, "w", "1-0", SHUFFLE),
        row(2, "w", "0-1", "Nf3 h6 Nc3 a6 Ne4 b6 Nh4 c6"),
        row(3, "b", "1/2-1/2", SHUFFLE),
        row(4, "wb", "1-0", "Nf3 h6 Nc3 a6 Ne4 b6 Nh4 c6 Ng3 d6"),
    ]
    .concat()
}

/// A flat search of every position the games need.
async fn searched(store: &FakeStore, games: &[Vec<Ply>]) -> HashMap<String, Vec<MapLine>> {
    let wanted: Vec<Wanted> = games
        .iter()
        .flat_map(|plies| twin::searches(plies).into_iter().flatten())
        .collect();
    let wanted: Vec<&Wanted> = wanted.iter().collect();
    human::answers(store, &Flat, &wanted, 2, &|_| {})
        .await
        .unwrap()
        .0
}

#[test]
fn s10as_54_a_set_file_is_read_with_the_sides_it_studies() {
    let (games, skipped) = sets::parse(&format!("{}5\tw\trapid\n", set_file()));
    assert_eq!(games.len(), 4);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(games[0].id, 1);
    assert_eq!((games[0].white_elo, games[0].black_elo), (960, 940));
    assert_eq!(games[0].result, GameResult::WhiteWins);
    assert_eq!(games[2].result, GameResult::Draw);
    assert_eq!(games[0].plies[0].uci, "g1f3");
    assert_eq!(games[0].plies.len(), 12);
    let ids = |color| -> Vec<u64> { sets::studying(&games, color).iter().map(|g| g.id).collect() };
    assert_eq!(ids(Color::White), [1, 2, 4]);
    assert_eq!(ids(Color::Black), [3, 4]);
    // a move that cannot be read leaves its game out and says so
    let (games, skipped) = sets::parse("9\tw\trapid\t600+0\t960\t940\t1-0\tNf3 Qh4\n");
    assert!(games.is_empty());
    assert!(skipped[0].contains("game 9"), "{skipped:?}");
}

#[tokio::test]
async fn s10as_54_a_sets_white_and_black_bot_count_only_that_colours_moves() {
    let store = FakeStore::default();
    let (games, _) = sets::parse(&set_file());
    let plies: Vec<Vec<Ply>> = games.iter().map(|g| g.plies.clone()).collect();
    let answers = searched(&store, &plies).await;
    for (color, piece, from) in [
        (Color::White, Piece::Knight, 3),
        (Color::Black, Piece::Pawn, 2),
    ] {
        let bot = sets::bot(&games, color, &answers, "d").unwrap();
        // one level, made from every game that studies the colour
        assert_eq!(bot.games, from);
        assert_eq!(bot.levels[0], bot.levels[1]);
        assert_eq!(bot.levels[0], bot.levels[2]);
        let level = bot.level(Tier::Easy);
        assert_eq!(level.habits.games, from);
        let want: u32 = sets::studying(&games, color)
            .iter()
            .map(|g| {
                let found = sets::profile_game(g, color);
                found.moves.iter().filter(|m| m.search.is_some()).count() as u32
            })
            .sum();
        assert!(want > 0);
        assert_eq!(level.habits.moves, want);
        assert!(
            level
                .pieces
                .iter()
                .filter(|(_, w)| w.chosen > 0)
                .all(|((_, p), _)| *p == piece)
        );
        assert!(level.weights.is_some());
    }
    assert!(sets::bot(&[], Color::White, &answers, "d").is_err());
}

#[test]
fn s10as_55_a_sets_twin_game_is_paired_with_a_real_game_of_the_set() {
    let (games, _) = sets::parse(&set_file());
    let pairs = sets::pairs(&games, 4);
    let found: Vec<(u64, usize, usize)> = pairs.iter().map(|p| (p.seed, p.game, p.plies)).collect();
    assert_eq!(found, [(1, 0, 12), (2, 1, 8), (3, 2, 12), (4, 3, 10)]);
    // fewer games than the set has are spread over it
    let two: Vec<usize> = sets::pairs(&games, 2).iter().map(|p| p.game).collect();
    assert_eq!(two, [0, 2]);
}

/// 100 analysed games of the player at each of two time controls, the 30-minute ones older.
async fn library() -> FakeStore {
    let store = FakeStore::default();
    for i in 0..230_u32 {
        let slow = i < 130;
        let moves: Vec<String> = ["g1f3", "h7h6", "b1c3", "a7a6", "c3e4", "b7b6"]
            .iter()
            .map(|m| (*m).to_owned())
            .collect();
        let game = StoredGame {
            user: UserId("local".into()),
            source: SourceName::Lichess,
            source_id: format!("g{i}"),
            pgn: String::new(),
            played_at: time::OffsetDateTime::UNIX_EPOCH + time::Duration::minutes(i.into()),
            white: "w".into(),
            black: "b".into(),
            my_color: Some(Color::White),
            result: GameResult::WhiteWins,
            time_control: TimeControl::Clock {
                base_secs: if slow { 1800 } else { 600 },
                increment_secs: 0,
            },
            my_rating: None,
            opening_eco: None,
            details: Default::default(),
            plies: twin::plies_of(&moves).unwrap(),
        };
        let saved = store.save_game(&game).await.unwrap();
        let rows: Vec<PlyEval> = (0..=game.plies.len())
            .map(|p| PlyEval {
                ply: u32::try_from(p).unwrap(),
                grade: None,
                eval: Eval::Cp(30),
                best_uci: None,
                pv: Vec::new(),
                second_best_uci: None,
                second: None,
                depth: 16,
                label: None,
                with_history: false,
            })
            .collect();
        store.save_ply_evals(saved.id, &rows).await.unwrap();
        let stats = coach_core::cards::GameStats {
            white_accuracy: Some(77.0),
            black_accuracy: Some(f64::from(i % 100)),
            white_counts: [0; 10],
            black_counts: [0; 10],
            white_has: 0,
            black_has: 0,
            rules_version: coach_core::cards::RULES_VERSION,
        };
        store.save_game_stats(saved.id, &stats).await.unwrap();
    }
    store
}

#[tokio::test]
async fn s10as_53_only_the_newest_hundred_games_of_one_time_control_are_taken() {
    let store = library().await;
    let all = human::load_counted(&store, &UserId("local".into()))
        .await
        .unwrap();
    assert_eq!(all.len(), 230);
    let slow = TimeControl::Clock {
        base_secs: 1800,
        increment_secs: 0,
    };
    let found: Vec<Counted> = human::newest_of_clock(all.clone(), slow, 100);
    assert_eq!(found.len(), 100);
    assert!(found.iter().all(|c| c.game.time_control == slow));
    // newest first: the 30-minute games are 0 to 129, so these are 129 down to 30
    assert_eq!(found[0].game.source_id, "g129");
    assert_eq!(found[99].game.source_id, "g30");
    assert_eq!(human::newest_of_clock(all, slow, 500).len(), 130);
}

/// A bot of a set made from the four games.
async fn bots(store: &FakeStore) -> (coach_core::human2::Profile2, coach_core::human2::Profile2) {
    let (games, _) = sets::parse(&set_file());
    let plies: Vec<Vec<Ply>> = games.iter().map(|g| g.plies.clone()).collect();
    let answers = searched(store, &plies).await;
    (
        sets::bot(&games, Color::White, &answers, "d").unwrap(),
        sets::bot(&games, Color::Black, &answers, "d").unwrap(),
    )
}

fn bot(profile: &coach_core::human2::Profile2, picker: Option<Picker>) -> Bot<'_> {
    Bot {
        profile,
        tier: Tier::Easy,
        picker,
    }
}

#[tokio::test]
async fn s10as_55_every_picker_plays_a_whole_game_the_same_seed_the_same_game() {
    let store = FakeStore::default();
    let (white, black) = bots(&store).await;
    let mut games = Vec::new();
    for picker in [None, Some(Picker::One), Some(Picker::Control)] {
        let play = |seed| {
            selfplay::bot_game(
                &store,
                &Flat,
                bot(&white, picker),
                bot(&black, picker),
                seed,
            )
        };
        let first = play(3).await.unwrap();
        assert_eq!(first, play(3).await.unwrap(), "{picker:?}");
        assert!(first.end != End::Unfinished || first.moves.len() == selfplay::MAX_PLIES);
        assert_ne!(first.moves, play(4).await.unwrap().moves, "{picker:?}");
        games.push(first.moves);
    }
    // the picker chooses the moves: the same seed plays another game with another picker
    assert_ne!(games[0], games[1]);
    // the roll's game is the one `twin_game` plays
    let roll = selfplay::twin_game(&store, &Flat, (&white, Tier::Easy), (&black, Tier::Easy), 3)
        .await
        .unwrap();
    assert_eq!(roll.moves, games[0]);
}

#[tokio::test]
async fn s10as_57_a_match_gives_each_player_each_colour_half_the_time() {
    let store = FakeStore::default();
    let (white, black) = bots(&store).await;
    let a = Player {
        white: bot(&white, None),
        black: bot(&black, None),
    };
    let b = Player {
        white: bot(&black, Some(Picker::One)),
        black: bot(&white, Some(Picker::One)),
    };
    let colours: Vec<Color> = (1..=10).map(matches::colour_of_first).collect();
    assert_eq!(colours.iter().filter(|c| **c == Color::White).count(), 5);
    // odd seeds: the first player has White, and plays it with its White bot
    let first = matches::game(&store, &Flat, &a, &b, 1).await.unwrap();
    let want = selfplay::bot_game(&store, &Flat, a.white, b.black, 1)
        .await
        .unwrap();
    assert_eq!(first, want);
    let second = matches::game(&store, &Flat, &a, &b, 2).await.unwrap();
    let want = selfplay::bot_game(&store, &Flat, b.white, a.black, 2)
        .await
        .unwrap();
    assert_eq!(second, want);
}

fn record(end: End, plies: usize) -> Record {
    Record {
        seed: 1,
        moves: vec!["g1f3".to_owned(); plies],
        san: Vec::new(),
        end,
        sides: Default::default(),
    }
}

#[test]
fn s10as_57_a_match_is_tallied_from_one_players_side_and_a_stopped_game_counts_its_eval() {
    let mut tally = Tally::default();
    tally.add(&record(End::Won(Color::White), 40), None, Color::White);
    tally.add(&record(End::Won(Color::White), 60), None, Color::Black);
    tally.add(&record(End::Repetition, 80), None, Color::White);
    // stopped at its length limit with a level position: half a point
    tally.add(
        &record(End::Unfinished, 300),
        Some(Eval::Cp(0)),
        Color::Black,
    );
    assert_eq!(
        (tally.wins, tally.draws, tally.losses, tally.stopped),
        (1, 1, 1, 1)
    );
    assert_eq!(tally.games(), 4);
    assert!((tally.score().unwrap() - 50.0).abs() < 1e-9);
    // 40, 60, 80 and 300 plies from the start: 20, 30, 40 and 150 moves
    assert!((tally.average_moves().unwrap() - 60.0).abs() < 1e-9);
    assert_eq!(Tally::default().score(), None);
}

#[test]
fn s10as_57_the_elo_formula_says_what_a_rating_gap_should_score() {
    assert!((matches::expected(0.0) - 0.5).abs() < 1e-12);
    assert!((matches::expected(400.0) - 10.0 / 11.0).abs() < 1e-12);
    assert!((matches::expected(700.0) - 0.9825).abs() < 1e-4);
}

#[tokio::test]
async fn s10as_56_one_side_of_a_game_can_be_judged_alone() {
    let store = FakeStore::default();
    let (games, _) = sets::parse(&set_file());
    let plies = &games[0].plies;
    // only White's positions are searched
    let wanted: Vec<Wanted> = twin::searches(plies)
        .into_iter()
        .zip(plies)
        .filter(|(_, p)| p.fen_before.white_to_move())
        .filter_map(|(w, _)| w)
        .collect();
    let wanted: Vec<&Wanted> = wanted.iter().collect();
    let answers = human::answers(&store, &Flat, &wanted, 2, &|_| {})
        .await
        .unwrap()
        .0;
    assert!(twin::judge_game(plies, &answers).is_err());
    let judged = twin::judge_side(plies, &answers, Color::White).unwrap();
    assert_eq!(judged.len(), plies.len());
    assert!(
        judged
            .iter()
            .any(|j| j.color == Color::White && j.turn.is_some())
    );
    assert!(
        judged
            .iter()
            .filter(|j| j.color == Color::Black)
            .all(|j| j.turn.is_none() && !j.only)
    );
}

#[tokio::test]
async fn s10as_56_the_part_4_rows_read_each_played_move_by_its_tags() {
    let store = FakeStore::default();
    // 1.a4 h5 2.e4 d5 3.exd5 Qxd5 (takes back) 4.Nc3 Qe5+ (a check) 5.Qe2 f6 6.Nf3 Qa5 7.d4 g5
    // 8.Qd3 b6 9.Qg6+ (a check) Kd8
    let moves: Vec<String> = [
        "a2a4", "h7h5", "e2e4", "d7d5", "e4d5", "d8d5", "b1c3", "d5e5", "d1e2", "f7f6", "g1f3",
        "e5a5", "d2d4", "g7g5", "e2d3", "b7b6", "d3g6", "e8d8",
    ]
    .iter()
    .map(|m| (*m).to_owned())
    .collect();
    let plies = twin::plies_of(&moves).unwrap();
    let answers = searched(&store, std::slice::from_ref(&plies)).await;
    let judged = twin::judge_game(&plies, &answers).unwrap();
    let book = coach_core::openings::book_plies(&plies);
    // the hand count below reads from ply 3 on, past the book
    assert!(book <= 5, "{book}");
    let black = twin::tag_read(&plies, &judged, Color::Black, plies.len());
    let white = twin::tag_read(&plies, &judged, Color::White, plies.len());
    assert!(!black.white && white.white);
    let counted = judged
        .iter()
        .filter(|j| j.color == Color::Black && j.turn.is_some())
        .count() as u32;
    assert_eq!(black.moves, counted);
    assert!(black.checks >= 1 && black.captures >= 1, "{black:?}");
    assert_eq!(black.take_back.hits, 1, "{black:?}");
    // 9.Qg6+ is White's check
    assert!(white.checks >= 1, "{white:?}");
    // the window cuts it
    let cut = twin::tag_read(&plies, &judged, Color::White, book);
    assert_eq!(cut.moves, 0);
}

#[tokio::test]
async fn s10as_56_mate_in_one_and_taking_back_are_read_over_the_turns_that_could() {
    let store = FakeStore::default();
    // 1.e4 e5 2.Qh5 Nc6 3.Bc4 Nf6 4.Nc3 a6 5.d3 a5 ... White to mate with Qxf7 at ply 8 and plays
    // a3 instead; later takes it
    let moves: Vec<String> = [
        "e2e4", "e7e5", "d1h5", "b8c6", "f1c4", "g8f6", "a2a3", "a7a6", "h2h3", "a6a5", "h5f7",
    ]
    .iter()
    .map(|m| (*m).to_owned())
    .collect();
    let plies = twin::plies_of(&moves).unwrap();
    let answers = searched(&store, std::slice::from_ref(&plies)).await;
    let judged = twin::judge_game(&plies, &answers).unwrap();
    assert!(coach_core::openings::book_plies(&plies) <= 6);
    let white = twin::tag_read(&plies, &judged, Color::White, plies.len());
    // Qxf7 mates on the turns of plies 6, 8 and 10; only the last played it
    assert_eq!((white.mate.cases, white.mate.hits), (3, 1), "{white:?}");
    // nothing of Black's was taken just before a White turn
    assert_eq!(white.take_back.cases, 0, "{white:?}");
}

#[tokio::test]
async fn s10as_56_the_set_rows_name_the_two_colours_and_hold_the_part_4_rows() {
    let store = FakeStore::default();
    let (games, _) = sets::parse(&set_file());
    let plies: Vec<Vec<Ply>> = games.iter().map(|g| g.plies.clone()).collect();
    let answers = searched(&store, &plies).await;
    let judged: Vec<Vec<twin::Judged>> = plies
        .iter()
        .map(|p| twin::judge_game(p, &answers).unwrap())
        .collect();
    let reads: Vec<twin::GameRead> = plies
        .iter()
        .zip(&judged)
        .map(|(p, j)| twin::read(p, j, Color::White, p.len(), Some(100.0)))
        .collect();
    let white: Vec<twin::SideRead> = reads.iter().map(|r| r.you.clone()).collect();
    let black: Vec<twin::SideRead> = reads.iter().map(|r| r.opponent.clone()).collect();
    let sides = twin::Sides {
        names: ["White", "Black"],
        real: [&white, &black],
        twin: [&white, &black],
    };
    let sections = twin::sections_of(&sides, &reads, &reads);
    let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
    assert!(titles.contains(&"White: pieces") && titles.contains(&"Black: streaks"));
    let names: Vec<&str> = sections
        .iter()
        .flat_map(|s| s.rows.iter().map(|r| r.name.as_str()))
        .collect();
    assert!(names.contains(&"White's score, % (a stopped twin counts the eval there)"));
    // a set against itself agrees everywhere
    assert!(
        sections
            .iter()
            .flat_map(|s| &s.rows)
            .all(|r| r.verdict != twin::Verdict::Out || r.name.starts_with("real game length"))
    );
    let tags: Vec<twin::TagRead> = plies
        .iter()
        .zip(&judged)
        .map(|(p, j)| twin::tag_read(p, j, Color::White, p.len()))
        .collect();
    let rows = twin::tag_rows(&tags, &tags);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "captures per 100",
            "checks per 100",
            "takes back, % of the turns it could",
            "mate in one played, % of the turns with one",
            "lands on a square they control per 100",
            "brings a new piece in per 100",
            "keeps using a piece in the fight per 100",
        ]
    );
}
