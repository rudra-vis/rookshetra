//! Step 10as, part 3: twin games. A bot built from the player's own moves plays the opponents'
//! bot, every move of both is judged like the real games, and the two are compared row by row.
//! Every test uses fixed seeds.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::error::EngineError;
use coach_core::fakes::FakeStore;
use coach_core::grades::{Grade, move_accuracy};
use coach_core::human::{self, Tier, Whose};
use coach_core::human2::speeds::SpeedBot;
use coach_core::human2::{
    self, Piece, selfplay,
    twin::{self, Lands, Stat, Verdict},
};
use coach_core::model::{
    Analysis, Color, EngineLine, Eval, Fen, GameResult, Limits, MapLine, Ply, PlyEval, START_FEN,
    SourceName, StoredGame, TimeControl, UserId,
};
use coach_core::openings;
use coach_core::ports::{Engine, Store};
use coach_core::winchance::grade_chance;
use std::collections::HashMap;

/// Every legal move gets a line, all level: the first legal move is the engine's best.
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

fn start() -> Fen {
    Fen(START_FEN.to_owned())
}

fn plies(moves: &[&str]) -> Vec<Ply> {
    let moves: Vec<String> = moves.iter().map(|m| (*m).to_owned()).collect();
    twin::plies_of(&moves).unwrap()
}

/// The user moves only knights, the opponent only pawns, whichever colour the user has.
const AS_WHITE: [&str; 8] = [
    "g1f3", "h7h6", "b1c3", "a7a6", "c3e4", "b7b6", "f3h4", "c7c6",
];
const AS_BLACK: [&str; 8] = [
    "a2a3", "g8f6", "h2h3", "b8c6", "b2b3", "c6e5", "c2c3", "f6h5",
];

/// 100 analysed own games; every third one the user has Black. The opponent's accuracy of game
/// `i` is `i`, so the ranks are known.
async fn library() -> FakeStore {
    library_of(100, |_| Some(600)).await
}

/// The same with `count` games, each at the base time `base_of` gives (`None`: no clock).
async fn library_of(count: u32, base_of: fn(u32) -> Option<u32>) -> FakeStore {
    let store = FakeStore::default();
    for i in 0..count {
        let black = i % 3 == 0;
        let moves = if black { AS_BLACK } else { AS_WHITE };
        let me = if black { Color::Black } else { Color::White };
        let game = StoredGame {
            user: UserId("local".into()),
            source: SourceName::Lichess,
            source_id: format!("g{i}"),
            pgn: String::new(),
            played_at: time::OffsetDateTime::UNIX_EPOCH + time::Duration::minutes(i.into()),
            white: "w".into(),
            black: "b".into(),
            my_color: Some(me),
            result: GameResult::WhiteWins,
            time_control: base_of(i).map_or(TimeControl::Unknown, |base_secs| TimeControl::Clock {
                base_secs,
                increment_secs: 0,
            }),
            my_rating: None,
            opening_eco: None,
            details: Default::default(),
            // game `i` is longer by two plies when `i` is even: lengths differ
            plies: plies(&moves[..if i % 2 == 0 { 8 } else { 6 }]),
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
        let (white, black_side) = if black {
            (f64::from(i % 100), 77.0)
        } else {
            (77.0, f64::from(i % 100))
        };
        let stats = coach_core::cards::GameStats {
            white_accuracy: Some(white),
            black_accuracy: Some(black_side),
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

fn user() -> UserId {
    UserId("local".into())
}

/// The moves of `whose` side a profile counts in a game: not Book, more than one legal move.
fn counted_plies(game: &StoredGame, own: bool) -> u32 {
    let me = game.my_color.unwrap();
    let book = openings::book_plies(&game.plies);
    game.plies
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let mover = if p.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            (mover == me) == own && *i >= book && p.fen_before.legal_ucis().len() > 1
        })
        .count() as u32
}

#[tokio::test]
async fn s10as_36_your_profile_counts_only_your_moves() {
    assert_eq!(Whose::default(), Whose::Opponents);
    let store = library().await;
    let own = human2::made(&store, &Flat, &user(), Whose::Own, 2, "d", &|_| {})
        .await
        .unwrap();
    let theirs = human2::made(&store, &Flat, &user(), Whose::Opponents, 2, "d", &|_| {})
        .await
        .unwrap();
    // making a profile saves nothing
    assert_eq!(
        store
            .human2_profile(&user(), SpeedBot::Mixed)
            .await
            .unwrap(),
        None
    );
    let counted = human::load_counted(&store, &user()).await.unwrap();
    assert_eq!(counted.len(), 100);
    let ranked = human::load_games_of(&store, &user(), Whose::Own)
        .await
        .unwrap();
    for tier in Tier::ALL {
        let places = &human2::tiers_of(&ranked)[tier.index()];
        for (made, is_own, piece) in [(&own, true, Piece::Knight), (&theirs, false, Piece::Pawn)] {
            let level = made.profile.level(tier);
            let want: u32 = places
                .iter()
                .map(|at| counted_plies(&counted[*at].game, is_own))
                .sum();
            assert!(want > 100, "{want}");
            assert_eq!(level.habits.moves, want, "{tier:?} own {is_own}");
            let chosen: Vec<Piece> = level
                .pieces
                .iter()
                .filter(|(_, w)| w.chosen > 0)
                .map(|((_, p), _)| *p)
                .collect();
            assert!(!chosen.is_empty());
            assert!(chosen.iter().all(|p| *p == piece), "{chosen:?}");
        }
    }
    // the levels are the same games whoever's moves are counted: ranked by the opponent
    let opp = human::load_games_of(&store, &user(), Whose::Opponents)
        .await
        .unwrap();
    assert_eq!(human2::tiers_of(&opp), human2::tiers_of(&ranked));
    assert_eq!(opp, human::load_games(&store, &user()).await.unwrap());
}

#[tokio::test]
async fn s10as_38_each_twin_game_takes_its_real_games_colour_and_length() {
    let store = library().await;
    let counted = human::load_counted(&store, &user()).await.unwrap();
    let ranked = human::load_games(&store, &user()).await.unwrap();
    for tier in Tier::ALL {
        let level = human2::tiers_of(&ranked)[tier.index()].clone();
        for count in [60_u64, 4] {
            let pairs = twin::pairs(&counted, tier, count);
            assert_eq!(pairs.len() as u64, count);
            for (seed, pair) in (1_u64..).zip(&pairs) {
                assert_eq!(pair.seed, seed);
                assert_eq!(pair.game, level[((seed - 1) * 60 / count) as usize]);
                let real = &counted[pair.game].game;
                assert_eq!(Some(pair.you), real.my_color);
                assert_eq!(pair.plies, real.plies.len());
            }
        }
    }
    let colours: Vec<Color> = twin::pairs(&counted, Tier::Easy, 60)
        .iter()
        .map(|p| p.you)
        .collect();
    assert!(colours.contains(&Color::White) && colours.contains(&Color::Black));
}

#[tokio::test]
async fn s10as_38_the_same_seed_gives_the_same_twin_game() {
    let store = library().await;
    let own = human2::made(&store, &Flat, &user(), Whose::Own, 2, "d", &|_| {})
        .await
        .unwrap()
        .profile;
    let theirs = human2::made(&store, &Flat, &user(), Whose::Opponents, 2, "d", &|_| {})
        .await
        .unwrap()
        .profile;
    let pair = |seed, you| twin::Pair {
        seed,
        game: 0,
        you,
        plies: 8,
    };
    let first = twin::play(
        &store,
        &Flat,
        &own,
        &theirs,
        Tier::Easy,
        &pair(1, Color::White),
    )
    .await
    .unwrap();
    let again = twin::play(
        &store,
        &Flat,
        &own,
        &theirs,
        Tier::Easy,
        &pair(1, Color::White),
    )
    .await
    .unwrap();
    assert_eq!(first, again);
    let other = twin::play(
        &store,
        &Flat,
        &own,
        &theirs,
        Tier::Easy,
        &pair(2, Color::White),
    )
    .await
    .unwrap();
    assert_ne!(first.moves, other.moves);
    // it is not cut at the real game's length: it is played to an end or 300 plies
    assert!(first.moves.len() > 8);
    assert!(first.end != selfplay::End::Unfinished || first.moves.len() == selfplay::MAX_PLIES);
    // your bot sits on the colour you had, theirs on the other
    let you_white =
        selfplay::twin_game(&store, &Flat, (&own, Tier::Easy), (&theirs, Tier::Easy), 1)
            .await
            .unwrap();
    assert_eq!(first, you_white);
    let you_black = twin::play(
        &store,
        &Flat,
        &own,
        &theirs,
        Tier::Easy,
        &pair(1, Color::Black),
    )
    .await
    .unwrap();
    let swapped = selfplay::twin_game(&store, &Flat, (&theirs, Tier::Easy), (&own, Tier::Easy), 1)
        .await
        .unwrap();
    assert_eq!(you_black, swapped);
    assert_ne!(you_black.moves, first.moves);
}

/// One line for every legal move of `fen`: `uci` scores `cp`, every other move `rest`.
fn lines(fen: &Fen, uci: &str, cp: i32, rest: i32) -> Vec<MapLine> {
    let mut lines: Vec<MapLine> = fen
        .legal_ucis()
        .into_iter()
        .map(|m| MapLine {
            eval: Eval::Cp(if m == uci { cp } else { rest }),
            pv: vec![m.clone()],
            uci: m,
        })
        .collect();
    // best first for White, who is to move in these tests
    lines.sort_by_key(|l| match l.eval {
        Eval::Cp(cp) => -cp,
        Eval::Mate(_) => 0,
    });
    lines
}

#[test]
fn s10as_39_every_ply_is_judged_the_same_way() {
    // 1. e4 e5 are Book; 3. Ke2 is not
    let game = plies(&["e2e4", "e7e5", "a2a3", "h7h6", "e1e2", "a7a6"]);
    let book = openings::book_plies(&game);
    assert!((2..=3).contains(&book), "{book}");
    let wanted = twin::searches(&game);
    assert_eq!(wanted.len(), 6);
    assert!(wanted[..book].iter().all(Option::is_none));
    assert!(wanted[book..].iter().all(Option::is_some));
    let answers: HashMap<String, Vec<MapLine>> = wanted
        .iter()
        .zip(&game)
        .filter_map(|(w, p)| {
            let w = w.as_ref()?;
            let found = if p.fen_before.white_to_move() {
                lines(&p.fen_before, &p.uci, -500, 100)
            } else {
                lines(&p.fen_before, &p.uci, 0, 0)
            };
            Some((w.key(), found))
        })
        .collect();
    let judged = twin::judge_game(&game, &answers).unwrap();
    assert_eq!(judged[0].grade, Grade::Book);
    assert_eq!(judged[0].accuracy, 100.0);
    assert!(judged[0].turn.is_none());
    let king = &judged[4];
    assert_eq!(king.grade, Grade::Blunder);
    let want = move_accuracy(grade_chance(Eval::Cp(100)) - grade_chance(Eval::Cp(-500)));
    assert!(
        (king.accuracy - want).abs() < 1e-9,
        "{} {want}",
        king.accuracy
    );
    let (turn, at) = king.turn.as_ref().unwrap();
    assert_eq!(turn.moves[*at].uci, "e1e2");
    // a search that is missing is an error, never a guess
    assert!(twin::judge_game(&game, &HashMap::new()).is_err());
}

#[test]
fn s10as_39_a_reading_stops_at_the_window() {
    let moves: Vec<&str> = AS_WHITE.to_vec();
    let game = plies(&moves);
    let answers: HashMap<String, Vec<MapLine>> = twin::searches(&game)
        .iter()
        .flatten()
        .map(|w| {
            let fen = w.positions.last().unwrap();
            (w.key(), lines(fen, "", 20, 20))
        })
        .collect();
    let judged = twin::judge_game(&game, &answers).unwrap();
    let whole = twin::read(&game, &judged, Color::White, 8, 100.0);
    let cut = twin::read(&game, &judged, Color::White, 4, 100.0);
    assert!(cut.you.steps.len() < whole.you.steps.len());
    assert!(cut.opponent.steps.len() < whole.opponent.steps.len());
    assert_eq!(cut.you.steps[..], whole.you.steps[..cut.you.steps.len()]);
    // whole-game readings do not move with the window
    assert_eq!(cut.length, whole.length);
    assert_eq!(whole.length, 4);
    assert!(whole.you.white && !whole.opponent.white);
    assert_eq!(whole.you.first.as_deref(), Some("Nf3"));
    assert_eq!(whole.opponent.first.as_deref(), Some("h6"));
    assert_eq!(whole.you.material, [None, None, None]);
}

#[test]
fn s10as_39_material_is_counted_and_three_pawns_ahead_must_stay() {
    let fen = |placement: &str, number: u32| Fen(format!("{placement} w - - 0 {number}"));
    let level = fen("r3k3/8/8/8/8/8/8/R3K3", 1);
    let up = fen("4k3/8/8/8/8/8/8/R3K3", 2);
    let back = fen("q3k3/8/8/8/8/8/8/R3K3", 3);
    assert_eq!(twin::material(&level), [5, 5]);
    assert_eq!(twin::material(&back), [5, 9]);
    assert_eq!(
        twin::ahead(&[level.clone(), up.clone(), up.clone()]),
        Some((Color::White, 2))
    );
    // ahead for a while, then not: it did not stay
    assert_eq!(
        twin::ahead(&[level.clone(), up.clone(), level.clone()]),
        None
    );
    // Black ends ahead: only the last unbroken run counts
    assert_eq!(
        twin::ahead(&[up, back.clone(), back]),
        Some((Color::Black, 3))
    );
}

#[test]
fn s10as_39_a_hung_piece_is_read_by_what_attacks_it_where_it_landed() {
    let fen = |text: &str| Fen(text.to_owned());
    // knight b1-c3: a pawn on b4 attacks it
    let pawn = fen("4k3/8/8/8/1p6/8/8/1N2K3 w - - 0 1");
    assert_eq!(twin::lands(&pawn, "b1c3"), Some(Lands::Pawn));
    // a bishop attacks it, and a queen: the cheapest counts
    let bishop = fen("4k3/8/8/b1q5/8/8/8/1N2K3 w - - 0 1");
    assert_eq!(twin::lands(&bishop, "b1c3"), Some(Lands::Minor));
    let rook = fen("2r1k3/8/8/8/8/8/8/1N2K3 w - - 0 1");
    assert_eq!(twin::lands(&rook, "b1c3"), Some(Lands::Rook));
    let free = fen("4k3/8/8/8/8/8/8/1N2K3 w - - 0 1");
    assert_eq!(twin::lands(&free, "b1c3"), Some(Lands::Nothing));
    // pawn and king moves are not read
    assert_eq!(twin::lands(&free, "e1e2"), None);
}

#[test]
fn s10as_39_your_score_is_the_result_or_the_eval_where_a_twin_stopped() {
    assert_eq!(
        twin::score_of_result(GameResult::WhiteWins, Color::White),
        Some(100.0)
    );
    assert_eq!(
        twin::score_of_result(GameResult::WhiteWins, Color::Black),
        Some(0.0)
    );
    assert_eq!(
        twin::score_of_result(GameResult::Draw, Color::Black),
        Some(50.0)
    );
    assert_eq!(
        twin::score_of_result(GameResult::Unfinished, Color::Black),
        None
    );
    let end = |e, eval| twin::score_of_end(e, eval, Color::Black);
    assert_eq!(end(selfplay::End::Won(Color::Black), None), Some(100.0));
    assert_eq!(end(selfplay::End::Repetition, None), Some(50.0));
    assert_eq!(end(selfplay::End::FiftyMoves, None), Some(50.0));
    // White is 300 centipawns up: Black's chance
    let got = end(selfplay::End::Unfinished, Some(Eval::Cp(300))).unwrap();
    assert!((got - grade_chance(Eval::Cp(-300))).abs() < 1e-9);
    assert_eq!(end(selfplay::End::Unfinished, None), None);
}

/// Cells of games whose share is `k` in 20, for each `k` given.
fn cells(ks: &[u32]) -> Vec<(f64, f64)> {
    ks.iter().map(|k| (100.0 * f64::from(*k), 20.0)).collect()
}

#[test]
fn s10as_40_a_rows_range_comes_from_the_real_games_only() {
    let real = cells(&(0..60).map(|i| 4 + i % 7).collect::<Vec<_>>());
    let like = cells(&(0..60).map(|i| 4 + i % 7).collect::<Vec<_>>());
    let far = cells(&[18; 60]);
    let a = twin::row("weak", Stat::Share, &real, &like);
    let b = twin::row("weak", Stat::Share, &real, &far);
    assert_eq!(a.range, b.range, "the twin's numbers never move the range");
    assert_eq!(a.real, b.real);
    let (low, high) = a.range.unwrap();
    assert!(
        low < 1.0 && high > 1.0 && low > 0.5 && high < 1.5,
        "{low} {high}"
    );
    assert_eq!(a.verdict, Verdict::Inside);
    assert!((a.ratio.unwrap() - 1.0).abs() < 1e-9);
    assert_eq!(b.verdict, Verdict::Out);
    // fewer twin games: a wider range
    let few = twin::row("weak", Stat::Share, &real, &like[..6]);
    assert!(few.range.unwrap().1 - few.range.unwrap().0 > high - low);
    // spreads: alike games spread less than real ones do
    let spread = twin::row("spread", Stat::Spread, &real, &far);
    assert_eq!(spread.twin, Some(0.0));
    assert_eq!(spread.verdict, Verdict::Out);
}

#[test]
fn s10as_40_a_row_the_real_games_never_show_or_cannot_be_read() {
    let never = cells(&[0; 10]);
    let same = twin::row("mate", Stat::Share, &never, &never);
    assert_eq!((same.ratio, same.range), (None, None));
    assert_eq!(same.verdict, Verdict::Inside);
    let shown = twin::row("mate", Stat::Share, &never, &cells(&[1; 10]));
    assert_eq!(shown.verdict, Verdict::Out);
    let empty = vec![(0.0, 0.0); 10];
    let none = twin::row("none", Stat::Share, &never, &empty);
    assert_eq!((none.twin, none.verdict), (None, Verdict::NoCase));
}

#[test]
fn s10as_40_every_row_of_the_entry_is_in_the_comparison() {
    let game = plies(&AS_WHITE);
    let answers: HashMap<String, Vec<MapLine>> = twin::searches(&game)
        .iter()
        .flatten()
        .map(|w| (w.key(), lines(w.positions.last().unwrap(), "", 20, 20)))
        .collect();
    let judged = twin::judge_game(&game, &answers).unwrap();
    let read = twin::read(&game, &judged, Color::White, 8, 100.0);
    let reads = vec![read.clone(), read];
    let sections = twin::sections(&reads, &reads);
    let names: Vec<String> = sections
        .iter()
        .flat_map(|s| {
            s.rows
                .iter()
                .map(move |r| format!("{}: {}", s.title, r.name))
        })
        .collect();
    for side in ["you", "opponent"] {
        for wanted in [
            "accuracy per game, average",
            "accuracy per game, spread",
            "weak moves per 100",
            "Best per 100",
            "Excellent per 100",
            "Good per 100",
            "Inaccuracy per 100",
            "Mistake per 100",
            "Blunder per 100",
            "Slip, better half per 100",
            "Slip, worse half per 100",
            "Pawn takes it, after a capture per 100",
            "Pawn takes it, quiet move per 100",
            "queen given away per 100",
            "hung, a pawn takes it per 100",
            "hung, nothing takes it per 100",
            "knight, % of moves",
            "spread of knight moves",
            "spread of weak moves",
            "same piece on the next move",
            "weak after weak",
            "weak after good",
            "weak 6-9 moves after a mistake",
            "material at move 30",
            "got 3 pawns ahead for good",
            "as White, first move Nf3",
        ] {
            // the opponent never had White in these two games
            if side == "opponent" && wanted.starts_with("as White") {
                continue;
            }
            assert!(
                names
                    .iter()
                    .any(|n| n.starts_with(side) && n.contains(wanted)),
                "{side}: {wanted}\n{names:#?}"
            );
        }
    }
    for wanted in [
        "your score",
        "game length",
        "move where the game was decided",
        "real game length against the twin's decided move",
    ] {
        assert!(names.iter().any(|n| n.contains(wanted)), "{wanted}");
    }
    // real against itself: nothing is out
    assert!(
        sections
            .iter()
            .flat_map(|s| &s.rows)
            .filter(|r| !r.name.starts_with("real game length against"))
            .all(|r| r.verdict != Verdict::Out)
    );
    // the start position is not special: a game of no moves reads without a panic
    let nothing = twin::read(&[], &[], Color::White, 0, 50.0);
    assert_eq!(nothing.length, 0);
    assert!(start().white_to_move());
}

// ---- Step 10bh: a bot for each time control ----

#[tokio::test]
async fn s10bh_1_a_bot_is_made_from_the_newest_hundred_games_of_its_speed_and_never_from_fewer() {
    // 100 rapid games, 99 blitz ones and one without a clock, mixed through each other
    let store = library_of(200, |i| match i {
        7 => None,
        _ if i % 2 == 0 => Some(1800),
        _ => Some(300),
    })
    .await;
    let counts = human2::count_speeds(&store, &user()).await.unwrap();
    assert_eq!(
        SpeedBot::ALL.map(|b| (counts.analysed.of(b), counts.own.of(b))),
        [(0, 0), (99, 99), (100, 100), (0, 0), (100, 200)]
    );
    assert_eq!(counts.most(), Some(SpeedBot::Rapid));
    let ann = user();
    let quiet = |_| {};
    let make = |bot| human2::remake(&store, &Flat, &ann, bot, 2, "2026-12-23", &quiet);
    for (bot, have) in [
        (SpeedBot::Bullet, 0),
        (SpeedBot::Blitz, 99),
        (SpeedBot::Classical, 0),
    ] {
        let refused = make(bot).await.unwrap_err();
        assert!(
            matches!(refused, human::HumanError::TooFewNew(n) if n == have),
            "{refused}"
        );
        assert_eq!(store.human2_profile(&user(), bot).await.unwrap(), None);
    }
    let rapid = make(SpeedBot::Rapid).await.unwrap();
    assert_eq!(rapid.profile.clock, Some((1800, 0)));
    for level in &rapid.profile.levels {
        assert_eq!(level.habits.games, 60);
    }
    // the games it reads are the rapid ones, all 100 of them
    let mut games = human::load_games(&store, &user()).await.unwrap();
    games.retain(|g| g.clock == Some((1800, 0)));
    assert_eq!(games.len(), 100);
    let read = human2::made_of(&store, &Flat, &games, 2, "2026-12-23", &|_| {})
        .await
        .unwrap();
    assert_eq!(read.profile, rapid.profile);
    assert_eq!(read.searched, 0, "the searches are shared");
    // saved as the rapid bot, and only as that
    for bot in SpeedBot::ALL {
        let saved = store.human2_profile(&user(), bot).await.unwrap();
        assert_eq!(saved.is_some(), bot == SpeedBot::Rapid, "{bot:?}");
    }
    let mixed = make(SpeedBot::Mixed).await.unwrap();
    assert_ne!(mixed.profile, rapid.profile);
}
