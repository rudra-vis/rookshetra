//! Step 10as: the second engine of the human levels. Mistake chances counted over the turns a
//! mistake was possible, and a game that carries a tendency, a feel for danger and a memory of its
//! own mistakes. Every test uses fixed seeds.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::assist::AssistLevel;
use coach_core::error::EngineError;
use coach_core::fakes::FakeStore;
use coach_core::grades::Grade;
use coach_core::human::{GameMove, HumanError, ProfileGame, Tier, TierProfile, Wanted};
use coach_core::human2::pick1;
use coach_core::human2::{
    self, AllGames, Calib, Faced, Level, Mark, Memory, Move, Opt, OptKind, Piece, Player, Profile2,
    Rolled, Tally, Turn, Weight, Why,
    check::{self, Row},
    selfplay,
};
use coach_core::levels::{EASY, SplitMix64};
use coach_core::model::{Analysis, Color, EngineLine, Eval, Fen, Limits, MapLine, START_FEN};
use coach_core::play::LiveGame;
use coach_core::ports::Engine;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU32, Ordering};

fn opt(kind: OptKind, piece: Piece, stage: u8) -> Opt {
    Opt { kind, piece, stage }
}

fn good(uci: &str, piece: Piece, grade: Grade) -> Move {
    Move {
        uci: uci.to_owned(),
        piece,
        grade,
        option: None,
        given: None,
        hung: false,
        drops_3: false,
        drops_5: false,
    }
}

fn weak(uci: &str, piece: Piece, option: Opt) -> Move {
    Move {
        uci: uci.to_owned(),
        piece,
        grade: Grade::Mistake,
        option: Some(option),
        given: None,
        hung: option.kind == OptKind::HungPiece,
        drops_3: false,
        drops_5: false,
    }
}

fn turn(number: u32, moves: Vec<Move>) -> Turn {
    Turn {
        number,
        best: 0,
        moves,
    }
}

/// A level whose every option listed has the chance `made / possible` and no parent to lean on.
fn level(options: &[(Opt, u32, u32)]) -> (AllGames, Level) {
    let mut level = Level::default();
    let mut all = AllGames::default();
    for (o, possible, made) in options {
        let tally = Tally {
            possible: *possible,
            made: *made,
        };
        level.options.insert(*o, tally);
        all.options.insert(*o, tally);
        all.pairs.insert((o.kind, o.piece), tally);
        all.kinds.insert(o.kind, tally);
    }
    level.calib = Calib::default();
    (all, level)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} and {b}");
}

/// One line for every legal move: the listed scores (White's view) and replies, `rest` for the
/// others.
fn lines(fen: &Fen, listed: &[(&str, i32, &str)], rest: i32) -> Vec<MapLine> {
    fen.legal_ucis()
        .into_iter()
        .map(|uci| {
            let found = listed.iter().find(|(u, _, _)| *u == uci);
            let cp = found.map_or(rest, |f| f.1);
            let mut pv = vec![uci.clone()];
            if let Some((_, _, reply)) = found.filter(|f| !f.2.is_empty()) {
                pv.push((*reply).to_owned());
            }
            MapLine {
                eval: Eval::Cp(cp),
                pv,
                uci,
            }
        })
        .collect()
}

#[test]
fn s10as_1_an_option_is_the_kind_the_piece_and_the_stage() {
    // the knight steps to d5 where the b7 bishop takes it; the e1 king steps aside for less
    let fen = Fen("4k3/1b6/8/8/8/2N5/8/4K3 w - - 0 25".into());
    let found = lines(
        &fen,
        &[
            ("c3e4", 300, ""),
            ("c3d5", -200, "b7d5"),
            ("e1f2", 120, "b7a6"),
        ],
        290,
    );
    let t = human2::turn(&fen, &found).unwrap();
    assert_eq!(t.number, 25);
    assert_eq!(t.moves[0].uci, "c3e4", "best first");
    let of = |uci: &str| t.moves.iter().find(|m| m.uci == uci).unwrap();
    // hung a piece: the option names the piece the reply takes, in the third stage
    let hung = of("c3d5");
    assert_eq!(hung.piece, Piece::Knight);
    assert_eq!(hung.option, Some(opt(OptKind::HungPiece, Piece::Knight, 2)));
    assert_eq!(
        hung.given,
        Some(Piece::Knight),
        "500 centipawns and a knight taken"
    );
    // a slip names the piece moved; it ranks last of 13, so it is in the worse half
    let slip = of("e1f2");
    assert_eq!(slip.option, Some(opt(OptKind::SlipWorse, Piece::King, 2)));
    assert_eq!(slip.given, None);
    assert_eq!(of("c3e4").option, None, "the best move is no mistake");
}

#[test]
fn s10as_1_a_slip_in_the_better_half_and_the_stages() {
    assert_eq!(
        [1, 10, 11, 20, 21, 90].map(human2::stage_of),
        [0, 0, 1, 1, 2, 2]
    );
    // two weak moves of nearly the same score, ranked second and last
    let fen = Fen("4k3/8/8/8/8/8/8/4K2R w - - 0 5".into());
    let found = lines(&fen, &[("h1h8", 900, ""), ("h1h2", 500, "")], 400);
    let t = human2::turn(&fen, &found).unwrap();
    let second = &t.moves[1];
    assert_eq!(second.uci, "h1h2");
    assert_eq!(
        second.option.map(|o| (o.kind, o.stage)),
        Some((OptKind::SlipBetter, 0))
    );
    assert_eq!(
        t.moves.last().unwrap().option.map(|o| o.kind),
        Some(OptKind::SlipWorse)
    );
}

#[test]
fn s10as_2_a_chance_is_made_over_possible_leaning_on_its_parents() {
    let hung = opt(OptKind::HungPiece, Piece::Knight, 1);
    let moves = || {
        vec![
            good("a2a3", Piece::Pawn, Grade::Best),
            weak("b1c3", Piece::Knight, hung),
            weak("b1a3", Piece::Knight, hung),
        ]
    };
    let mut all = AllGames::default();
    // 40 turns with the option, taken 10 times; a turn without it does not count as possible
    for i in 0..40 {
        all.count(&turn(12, moves()), if i < 10 { 1 } else { 0 });
    }
    all.count(&turn(12, vec![good("a2a3", Piece::Pawn, Grade::Best)]), 0);
    let tally = all.options[&hung];
    assert_eq!(
        (tally.possible, tally.made),
        (40, 10),
        "once a turn, not once a move"
    );
    // kind 10/40 = 0.25; pair (10 + 20 * 0.25) / 60 = 0.25; option the same again
    close(all.chance(hung), 0.25);
    // an option never seen leans wholly on kind x piece, then on the kind
    close(all.chance(opt(OptKind::HungPiece, Piece::Knight, 2)), 0.25);
    close(all.chance(opt(OptKind::HungPiece, Piece::Rook, 0)), 0.25);
    close(all.chance(opt(OptKind::MissedMate, Piece::Rook, 0)), 0.0);

    // a level that took it 8 times of 10: its chance leans on the all-games one scaled to it
    let mut lvl = Level::default();
    lvl.options.insert(
        hung,
        Tally {
            possible: 10,
            made: 8,
        },
    );
    // the level made 8 mistakes where all games' chances expect 10 * 0.25 = 2.5: factor 3.2
    close(lvl.factor(&all), 3.2);
    close(
        lvl.chance(&all, lvl.factor(&all), hung),
        (8.0 + 20.0 * 0.25 * 3.2) / 30.0,
    );
    // an option the level never could play is the parent, scaled
    close(
        lvl.chance(&all, 3.2, opt(OptKind::HungPiece, Piece::Rook, 0)),
        0.8,
    );
}

/// The turn of two options and two good moves.
fn mixed() -> Turn {
    turn(
        5,
        vec![
            good("e2e4", Piece::Pawn, Grade::Best),
            good("g1f3", Piece::Knight, Grade::Good),
            weak(
                "g1h3",
                Piece::Knight,
                opt(OptKind::SlipBetter, Piece::Knight, 0),
            ),
            weak("f2f3", Piece::Pawn, opt(OptKind::HungPiece, Piece::Pawn, 0)),
            weak("g2g4", Piece::Pawn, opt(OptKind::HungPiece, Piece::Pawn, 0)),
        ],
    )
}

/// How often each move is rolled over `n` seeds with an empty memory.
fn tally(all: &AllGames, lvl: &Level, t: &Turn, memory: &Memory, n: u64) -> HashMap<String, f64> {
    let player = Player::new(all, lvl);
    let mut found: HashMap<String, f64> = HashMap::new();
    for seed in 0..n {
        let (at, _) = player.roll(t, memory, &mut SplitMix64::new(seed)).unwrap();
        *found.entry(t.moves[at].uci.clone()).or_default() += 1.0 / n as f64;
    }
    found
}

#[test]
fn s10as_3_an_option_that_is_not_possible_here_is_never_rolled() {
    // a certain mistake with the queen, and the queen cannot make it here
    let absent = opt(OptKind::MissedMate, Piece::Queen, 0);
    let (all, lvl) = level(&[(absent, 1000, 1000)]);
    let player = Player::new(&all, &lvl);
    let t = mixed();
    for seed in 0..500 {
        let (at, rolled) = player
            .roll(&t, &Memory::default(), &mut SplitMix64::new(seed))
            .unwrap();
        assert_eq!(rolled, Rolled::Good, "{seed}");
        assert!(t.moves[at].option.is_none());
    }
}

#[test]
fn s10as_4_one_roll_over_the_options_capped_at_95_percent() {
    let slip = opt(OptKind::SlipBetter, Piece::Knight, 0);
    let hung = opt(OptKind::HungPiece, Piece::Pawn, 0);
    // chances near 0.9 each: together 1.8, held at 0.95 in the same proportion
    let (all, lvl) = level(&[(slip, 1000, 900), (hung, 1000, 900)]);
    let player = Player::new(&all, &lvl);
    let chances = player.chances(&mixed(), &Memory::default());
    close(chances.iter().map(|c| c.chance).sum(), 0.95);
    close(chances[0].chance, chances[1].chance);
    let found = tally(&all, &lvl, &mixed(), &Memory::default(), 20_000);
    let good = found["e2e4"] + found["g1f3"];
    assert!((good - 0.05).abs() < 0.01, "{good}");
    // a hit plays any move of the option, each as often
    assert!((found["f2f3"] - found["g2g4"]).abs() < 0.02, "{found:?}");
    assert!((found["g1h3"] - 0.475).abs() < 0.02, "{found:?}");
}

#[test]
fn s10as_5_a_good_move_is_weighted_by_its_piece_and_its_grade() {
    let (all, mut lvl) = level(&[]);
    // the pawn was moved 3 times as often as an even pick would, the knight as often
    lvl.pieces.insert(
        (0, Piece::Pawn),
        Weight {
            chosen: 29,
            expected: 9.0,
        },
    );
    let found = tally(&all, &lvl, &mixed(), &Memory::default(), 20_000);
    assert!((found["e2e4"] - 0.75).abs() < 0.015, "{found:?}");
    // a weight of another stage does nothing here
    let mut other = level(&[]).1;
    other.pieces.insert(
        (2, Piece::Pawn),
        Weight {
            chosen: 29,
            expected: 9.0,
        },
    );
    let found = tally(&all, &other, &mixed(), &Memory::default(), 20_000);
    assert!((found["e2e4"] - 0.5).abs() < 0.015, "{found:?}");
    // grades multiply the pieces: Best chosen 3 times as often as an even pick
    lvl.grades.insert(
        Grade::Best,
        Weight {
            chosen: 29,
            expected: 9.0,
        },
    );
    let found = tally(&all, &lvl, &mixed(), &Memory::default(), 20_000);
    assert!((found["e2e4"] - 0.9).abs() < 0.015, "{found:?}");
    // with no good move at all, any move is picked by the same weights
    let none = turn(
        5,
        vec![weak(
            "f2f3",
            Piece::Pawn,
            opt(OptKind::MissedMate, Piece::Pawn, 0),
        )],
    );
    close(
        tally(&all, &lvl, &none, &Memory::default(), 10)["f2f3"],
        1.0,
    );
}

#[test]
fn s10as_6_the_tendency_builds_with_a_piece_and_fades_and_scales_its_moves() {
    let mut memory = Memory::default();
    assert_eq!(memory.tendency(Piece::Knight), 0.0);
    memory.record(Piece::Knight, Some(false));
    close(memory.tendency(Piece::Knight), 0.3);
    // a book move counts too
    memory.record(Piece::Pawn, None);
    close(memory.tendency(Piece::Knight), 0.18);
    close(memory.tendency(Piece::Pawn), 0.3);
    // a piece played every move settles near 0.75, about twice the weight
    for _ in 0..40 {
        memory.record(Piece::Rook, Some(false));
    }
    assert!((memory.tendency(Piece::Rook) - 0.75).abs() < 1e-6);

    // the knight's slip and its good move gain; a pawn hung gains nothing
    let slip = opt(OptKind::SlipBetter, Piece::Knight, 0);
    let hung = opt(OptKind::HungPiece, Piece::Knight, 0);
    let t = turn(
        5,
        vec![
            good("e2e4", Piece::Pawn, Grade::Best),
            good("g1f3", Piece::Knight, Grade::Best),
            weak("g1h3", Piece::Knight, slip),
            weak("g1e2", Piece::Knight, hung),
        ],
    );
    let (all, lvl) = level(&[(slip, 1000, 100), (hung, 1000, 100)]);
    let player = Player::new(&all, &lvl);
    let mut fresh = Memory::default();
    let before = player.chances(&t, &fresh);
    fresh.record(Piece::Knight, Some(false));
    let after = player.chances(&t, &fresh);
    close(after[0].chance, before[0].chance * 0.3_f64.exp());
    close(after[1].chance, before[1].chance);
    let found = tally(&all, &lvl, &t, &fresh, 40_000);
    let share = found["g1f3"] / (found["g1f3"] + found["e2e4"]);
    let wanted = 0.3_f64.exp() / (0.3_f64.exp() + 1.0);
    assert!((share - wanted).abs() < 0.01, "{share} {wanted}");
}

/// A turn on which the pieces named could each be lost.
fn at_risk(pieces: &[Piece]) -> Turn {
    let kinds = [
        OptKind::HungPiece,
        OptKind::GreedyCapture,
        OptKind::IgnoredThreat,
    ];
    let mut moves = vec![good("a2a3", Piece::Pawn, Grade::Best)];
    for (i, piece) in pieces.iter().enumerate() {
        moves.push(weak("h2h3", Piece::Pawn, opt(kinds[i % 3], *piece, 0)));
    }
    // a slip and a missed win put nothing at risk
    moves.push(weak(
        "h2h4",
        Piece::Pawn,
        opt(OptKind::SlipBetter, Piece::King, 0),
    ));
    moves.push(weak(
        "h2h4",
        Piece::Pawn,
        opt(OptKind::MissedWin, Piece::Queen, 0),
    ));
    turn(5, moves)
}

#[test]
fn s10as_7_danger_is_the_number_of_pieces_that_could_be_lost_this_turn() {
    use Piece::{Bishop as B, Knight as N, Pawn as P, Queen as Q, Rook as R};
    for (pieces, group) in [
        (vec![], 0),
        (vec![N], 0),
        (vec![N, N, N], 0),
        (vec![N, B], 1),
        (vec![N, B, R], 2),
        (vec![N, B, R, Q], 3),
        (vec![N, B, R, Q, P], 3),
    ] {
        assert_eq!(at_risk(&pieces).danger(), group, "{pieces:?}");
    }
    // the group's factor multiplies every mistake chance
    let slip = opt(OptKind::SlipBetter, Piece::King, 0);
    let (all, mut lvl) = level(&[(slip, 1000, 100)]);
    lvl.calib.danger = [1.0, 2.0, 3.0, 0.5];
    let player = Player::new(&all, &lvl);
    let of = |t: &Turn| {
        player
            .chances(t, &Memory::default())
            .iter()
            .find(|c| c.option == slip)
            .unwrap()
            .chance
    };
    let calm = of(&at_risk(&[]));
    close(of(&at_risk(&[N, B])), 2.0 * calm);
    close(of(&at_risk(&[N, B, R])), 3.0 * calm);
    close(of(&at_risk(&[N, B, R, Q])), 0.5 * calm);
}

#[test]
fn s10as_8_the_reversed_prng_drops_after_a_mistake_and_comes_back() {
    let at = |n: Option<u32>| human2::prng(n, 3, 0.2);
    close(at(None), 1.0);
    for (n, want) in [
        (1, 1.0),
        (2, 0.8),
        (3, 0.6),
        (4, 0.8),
        (5, 1.0),
        (6, 1.0),
        (40, 1.0),
    ] {
        close(at(Some(n)), want);
    }
    // never below the floor, and no step means no change
    close(human2::prng(Some(4), 4, 0.5), 0.05);
    close(human2::prng(Some(3), 3, 0.0), 1.0);
    // N counts the moves since the last mistake of this game
    let mut memory = Memory::default();
    assert_eq!(memory.since_mistake(), None);
    memory.record(Piece::Pawn, Some(false));
    assert_eq!(memory.since_mistake(), None);
    memory.record(Piece::Pawn, Some(true));
    assert_eq!(memory.since_mistake(), Some(1));
    memory.record(Piece::Pawn, Some(false));
    memory.record(Piece::Pawn, None);
    assert_eq!(memory.since_mistake(), Some(3));
    memory.record(Piece::Pawn, Some(true));
    assert_eq!(memory.since_mistake(), Some(1));
}

#[test]
fn s10as_10_steadiness_pulls_back_and_ignores_the_last_four_moves() {
    // weak moves older than four moves: run = (4 + 6 * 0.25) / (4 + 6)
    let old = [true, true, true, true, false, false, false, false];
    close(
        human2::steadiness(&old, 0.25, 2.0),
        (-2.0 * (0.55 - 0.25_f64)).exp(),
    );
    // the same four moves in the last four places count for nothing
    let new = [false, false, false, false, true, true, true, true];
    close(
        human2::steadiness(&new, 0.25, 2.0),
        human2::steadiness(&[false; 8], 0.25, 2.0),
    );
    // fewer than four moves: the run is the level's own share
    close(human2::steadiness(&[true, true, true], 0.25, 6.0), 1.0);
    close(human2::steadiness(&old, 0.25, 0.0), 1.0);
    // a book move is not in the run
    let mut memory = Memory::default();
    memory.record(Piece::Pawn, None);
    memory.record(Piece::Pawn, Some(true));
    assert_eq!(memory.rolled(), [true]);
}

#[test]
fn s10as_6_a_memory_is_rebuilt_from_the_games_moves_and_marks() {
    let start = Fen(START_FEN.to_owned());
    let moves: Vec<String> = ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4"]
        .map(String::from)
        .to_vec();
    let positions = coach_core::history::replay(&start, &moves).unwrap();
    // the bot is White: its moves are plies 0, 2 and 4
    let marks = [
        Mark { ply: 0, weak: None },
        Mark {
            ply: 2,
            weak: Some(true),
        },
        Mark {
            ply: 4,
            weak: Some(false),
        },
        // left from a move that was taken back
        Mark {
            ply: 8,
            weak: Some(true),
        },
    ];
    let got = Memory::recall(&positions, &moves, Color::White, &marks);
    let mut want = Memory::default();
    want.record(Piece::Pawn, None);
    want.record(Piece::Knight, Some(true));
    want.record(Piece::Bishop, Some(false));
    assert_eq!(got, want);
    assert_eq!(got.since_mistake(), Some(2));
}

// ---- profiles ----

/// A search of the start position: two good moves, two slips, and a knight left to be taken.
/// The start position with the move number `n`.
fn at_move(n: u32) -> Fen {
    let head = START_FEN.strip_suffix('1').expect("the start is move 1");
    Fen(format!("{head}{n}"))
}

fn answers() -> HashMap<String, Vec<MapLine>> {
    let found = lines(
        &Fen(START_FEN.to_owned()),
        &[
            ("e2e4", 40, ""),
            ("d2d4", 38, ""),
            ("g1f3", 35, ""),
            ("a2a3", -60, ""),
            ("h2h3", -70, ""),
            ("b1a3", -80, ""),
        ],
        -350,
    );
    (1..=16).map(|n| (at_move(n).0, found.clone())).collect()
}

/// One searched move from the start position, as an opponent played it.
fn searched(number: u32, played: &str) -> GameMove {
    GameMove {
        number,
        book: false,
        played: played.to_owned(),
        search: Some(Wanted {
            positions: vec![at_move(number)],
            moves: Vec::new(),
        }),
        think: Some(0.01),
    }
}

/// 120 games, newest first; game `i` has the accuracy `i`. The weaker the game, the more weak
/// moves it holds, and they come in runs.
fn games() -> Vec<ProfileGame> {
    (0..120_u32)
        .map(|i| {
            let moves = (1..=16)
                .map(|n| {
                    let weak = (n + i) % 11 < 6 - i.min(99) / 25;
                    let played = match (weak, (n + i) % 3) {
                        (true, 0) => "a2a3",
                        (true, 1) => "h2h3",
                        (true, _) => "b1a3",
                        (false, 0) => "e2e4",
                        (false, 1) => "d2d4",
                        (false, _) => "g1f3",
                    };
                    searched(n, played)
                })
                .collect();
            ProfileGame {
                accuracy: f64::from(i),
                clock: Some((600, 0)),
                moves,
            }
        })
        .collect()
}

#[test]
fn s10as_12_the_levels_are_ranks_1_60_21_80_and_41_100_of_the_newest_hundred() {
    let games = games();
    let tiers = human2::tiers_of(&games);
    let ranks = |t: usize| -> Vec<f64> { tiers[t].iter().map(|g| games[*g].accuracy).collect() };
    for (t, from) in [(0, 0), (1, 20), (2, 40)] {
        let want: Vec<f64> = (from..from + 60).map(f64::from).collect();
        assert_eq!(ranks(t), want, "level {t}");
    }
}

#[test]
fn s10as_13_under_a_hundred_analysed_games_there_is_no_profile_to_make() {
    let games = games();
    assert_eq!(
        human2::build(&games[..99], &answers(), "d").unwrap_err(),
        HumanError::TooFewNew(99)
    );
    assert_eq!(
        human2::build(&games, &HashMap::new(), "d").unwrap_err(),
        HumanError::Missing(START_FEN.to_owned())
    );
}

#[test]
fn s10as_9_the_numbers_come_from_the_short_lists_and_the_scale_holds_the_weak_share() {
    let games = games();
    let profile = human2::build(&games, &answers(), "2026-12-03").unwrap();
    assert_eq!(profile.games, 100);
    for tier in Tier::ALL {
        let level = profile.level(tier);
        assert_eq!(level.habits.games, 60);
        assert_eq!(level.habits.moves, 960);
        let c = &level.calib;
        assert!(human2::KAPPAS.contains(&c.kappa), "{c:?}");
        assert!((2..=4).contains(&c.depth), "{c:?}");
        assert!([0, 6, 12, 18, 24].contains(&c.step), "{c:?}");
        // replayed on its own positions, the bot errs as often as the opponents (S10as-11)
        let faced = human2::faced(&games, &answers()).unwrap();
        let own: Vec<&[Faced]> = human2::tiers_of(&games)[tier.index()]
            .iter()
            .map(|g| faced[*g].as_slice())
            .collect();
        let mut weak = 0.0;
        for seed in 10..20 {
            let run = human2::replay(&profile.all, level, &own, seed);
            weak += human2::measure(&[run]).weak() / 10.0;
        }
        let real = 100.0 - level.habits.good_share() * 100.0;
        assert!((weak - real).abs() < 2.0, "{tier:?}: {weak} {real}");
    }
}

#[test]
fn s10as_15_the_same_games_make_the_same_profile() {
    let a = human2::build(&games(), &answers(), "2026-12-03").unwrap();
    let b = human2::build(&games(), &answers(), "2026-12-03").unwrap();
    assert_eq!(a, b);
}

#[test]
fn s10as_14_the_profile_file_round_trips_and_holds_counts_only() {
    let profile = human2::build(&games(), &answers(), "2026-12-03").unwrap();
    let file = profile.write();
    assert_eq!(Profile2::parse(&file), Ok(profile.clone()));
    assert!(file.contains("\nprofile2\t6\n"));
    for word in [START_FEN, "e2e4", "g1f3"] {
        assert!(!file.contains(word), "{word}");
    }
    // a 10aj file is not one of these, and a file that lacks a part is refused
    let old = coach_core::human::default_profile().unwrap().write();
    assert!(Profile2::parse(&old).is_err());
    let cut: String = file
        .lines()
        .filter(|l| !l.starts_with("calib\tmid"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(Profile2::parse(&cut).unwrap_err().contains("calib"));
    let bad = file.replacen("calib\teasy\t", "calib\teasy\tx", 1);
    assert!(Profile2::parse(&bad).unwrap_err().starts_with("line "));
    let mut old_rules = profile.clone();
    old_rules.rules_version -= 1;
    assert!(old_rules.outdated() && !profile.outdated());
}

#[test]
fn s10as_5_the_weights_are_counted_over_the_good_moves_chosen() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let level = profile.level(Tier::Best);
    // three good moves each turn, two pawns and one knight: an even pick takes a pawn 2 of 3
    let pawn = level.pieces[&(0, Piece::Pawn)];
    let knight = level.pieces[&(0, Piece::Knight)];
    let chosen = f64::from(pawn.chosen + knight.chosen);
    close(pawn.expected, chosen * 2.0 / 3.0);
    close(knight.expected, chosen / 3.0);
    // stages: moves 1 to 10 and 11 to 20 are kept apart, and none is past 20
    let stages: std::collections::BTreeSet<u8> =
        level.pieces.keys().map(|(stage, _)| *stage).collect();
    assert_eq!(stages.into_iter().collect::<Vec<_>>(), [0, 1]);
    let grades: BTreeMap<Grade, Weight> = level.grades.clone();
    let all: u32 = grades.values().map(|w| w.chosen).sum();
    assert_eq!(all, pawn.chosen + knight.chosen + other_chosen(level));
}

fn other_chosen(level: &Level) -> u32 {
    level
        .pieces
        .iter()
        .filter(|((stage, _), _)| *stage != 0)
        .map(|(_, w)| w.chosen)
        .sum()
}

#[test]
fn s10as_18_a_level_keeps_its_book_and_think_habits() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let habits: &TierProfile = &profile.level(Tier::Easy).habits;
    assert_eq!(habits.book.len(), 16);
    assert_eq!(habits.think.iter().map(|t| t.count).sum::<u32>(), 960);
    assert_eq!(profile.clock, Some((600, 0)));
}

#[test]
fn s10as_3_a_book_move_is_played_only_when_good_and_a_single_move_needs_no_roll() {
    let mut profile = human2::build(&games(), &answers(), "d").unwrap();
    profile.levels[0].habits.book = vec![coach_core::human::Count { moves: 1, hit: 1 }];
    let start = Fen(START_FEN.to_owned());
    let t = human2::turn(&start, &answers()[START_FEN]).unwrap();
    let pick = |book: &str, seed| {
        human2::pick(
            &profile,
            Tier::Easy,
            &t,
            &[book.to_owned()],
            &Memory::default(),
            &mut SplitMix64::new(seed),
        )
        .unwrap()
    };
    let booked = pick("d2d4", 1);
    assert_eq!(
        (booked.uci.as_str(), booked.why, booked.weak),
        ("d2d4", Why::Book, None)
    );
    for seed in 0..50 {
        assert_ne!(pick("b1a3", seed).why, Why::Book);
        let rolled = pick("b1a3", seed);
        assert!(rolled.weak.is_some());
    }
    let lone = turn(7, vec![good("e1e2", Piece::King, Grade::Best)]);
    let only = human2::pick(
        &profile,
        Tier::Easy,
        &lone,
        &[],
        &Memory::default(),
        &mut SplitMix64::new(1),
    )
    .unwrap();
    assert_eq!(
        (only.why, only.weak, only.piece),
        (Why::Only, None, Piece::King)
    );
}

/// The games a level's opponents played, from the fixture.
fn own_games(rolled: &[Vec<Faced>], tier: Tier) -> Vec<&[Faced]> {
    human2::tiers_of(&games())[tier.index()]
        .iter()
        .map(|g| rolled[*g].as_slice())
        .collect()
}

fn failed(rows: &[Row]) -> Vec<&str> {
    rows.iter()
        .filter(|r| !r.pass)
        .map(|r| r.name.as_str())
        .collect()
}

#[test]
fn s10as_21_every_row_of_the_checks_table_is_judged() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let rolled = human2::faced(&games(), &answers()).unwrap();
    let own = own_games(&rolled, Tier::Easy);
    let real = human2::measure(&[human2::played_steps(&own)]);
    let rows = check::rows(&real, &real);
    assert_eq!(rows.len(), 27);
    assert_eq!(
        failed(&rows),
        Vec::<&str>::new(),
        "a bot equal to its opponents"
    );
    // a level that never errs fails the rows about errors
    let mut silent = profile.level(Tier::Easy).clone();
    silent.calib.scale = 0.0;
    let bot = human2::measure(&[human2::replay(&profile.all, &silent, &own, 1)]);
    let rows = check::rows(&real, &bot);
    for name in [
        "weak move after a good move",
        "weak move after a weak move",
        "weak move 1 move after a mistake",
    ] {
        assert!(failed(&rows).contains(&name), "{name}: {rows:?}");
    }
}

#[test]
fn s10as_21_a_piece_given_away_or_moved_too_often_fails_its_row() {
    let share = |hits| human2::Share { cases: 1000, hits };
    let real = human2::Metrics {
        moves: share(300),
        hung: share(30),
        given: [20, 20, 20, 10, 10, 0].map(share),
        moved: [300, 200, 200, 100, 100, 100].map(share),
        ..human2::Metrics::default()
    };
    let mut bot = real.clone();
    // the knight at 1.6 times, the bishop at 0.4 times, the queen moved 5 points more
    bot.given[1] = share(32);
    bot.given[2] = share(8);
    bot.moved[4] = share(150);
    bot.hung = share(40);
    let rows = check::rows(&real, &bot);
    assert_eq!(
        failed(&rows),
        [
            "knights given away",
            "bishops given away",
            "queen moves",
            "hung pieces"
        ]
    );
    // at the bars themselves they pass
    bot.given[1] = share(30);
    bot.given[2] = share(10);
    bot.moved[4] = share(140);
    bot.hung = share(39);
    assert_eq!(failed(&check::rows(&real, &bot)), Vec::<&str>::new());
}

#[test]
fn s10as_23_games_that_are_all_alike_are_out_in_the_spread_report() {
    let rolled = human2::faced(&games(), &answers()).unwrap();
    let own = own_games(&rolled, Tier::Easy);
    let played = human2::played_steps(&own);
    let rows = check::spread_report(&played, &played);
    assert_eq!(rows.len(), 7);
    close(rows[0].ratio, 1.0);
    let alike = vec![played[0].clone(); 40];
    let rows = check::spread_report(&played, &alike);
    assert!(!rows[0].inside(), "{rows:?}");
}

#[test]
fn s10as_21_the_rows_are_also_read_on_games_the_level_was_not_built_from() {
    let found = check::held_out(&games(), &answers()).unwrap();
    for rows in &found {
        assert_eq!(rows.len(), 27);
    }
    assert_eq!(
        check::held_out(&games()[..99], &answers()).unwrap_err(),
        HumanError::TooFewNew(99)
    );
}

/// An engine for any position: every legal move, scored by a fixed mix of the position and the
/// move, so a game can be played to its end.
#[derive(Default)]
struct Anywhere {
    searches: AtomicU32,
}

impl Engine for Anywhere {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.searches.fetch_add(1, Ordering::SeqCst);
        let key = fen.position_key();
        let mut lines: Vec<(i32, String)> = fen
            .legal_ucis()
            .into_iter()
            .map(|uci| {
                let mix = format!("{key} {uci}")
                    .bytes()
                    .fold(17_u64, |h, b| h.wrapping_mul(1_000_003) ^ u64::from(b));
                (i32::try_from(mix % 500).unwrap() - 250, uci)
            })
            .collect();
        lines.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        Ok(Analysis {
            lines: lines
                .into_iter()
                .take(limits.multipv as usize)
                .map(|(cp, uci)| EngineLine {
                    eval: Eval::Cp(cp),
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

#[tokio::test]
async fn s10as_23_self_play_games_are_seeded_saved_and_differ() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let (store, engine) = (FakeStore::default(), Anywhere::default());
    let first = selfplay::game(&store, &engine, &profile, Tier::Easy, 1)
        .await
        .unwrap();
    let searched = engine.searches.load(Ordering::SeqCst);
    assert!(searched > 0);
    let again = selfplay::game(&store, &engine, &profile, Tier::Easy, 1)
        .await
        .unwrap();
    assert_eq!(first, again, "the same seed plays the same game");
    assert_eq!(
        engine.searches.load(Ordering::SeqCst),
        searched,
        "every search was saved"
    );
    let other = selfplay::game(&store, &engine, &profile, Tier::Easy, 2)
        .await
        .unwrap();
    assert_ne!(first.moves, other.moves);
    assert_eq!(selfplay::distinct(&[first.clone(), again, other]), 2);
    assert!(!first.moves.is_empty() && first.moves.len() <= selfplay::MAX_PLIES);
    assert_eq!(first.san.len(), first.moves.len());
    // each side's measured moves are its rolled ones
    for (side, steps) in first.sides.iter().enumerate() {
        assert!(steps.len() <= first.moves.len().div_ceil(2), "side {side}");
        assert!(!steps.is_empty(), "side {side}");
    }
    assert!(first.movetext().starts_with("1. "), "{}", first.movetext());
    // the end is true of the last position
    let mut positions = vec![Fen(START_FEN.to_owned())];
    for uci in &first.moves {
        let next = positions.last().unwrap().after_uci(uci).unwrap();
        positions.push(next);
    }
    let last = positions.last().unwrap();
    match first.end {
        selfplay::End::Won(_) | selfplay::End::Drawn => assert!(last.finished().is_some()),
        selfplay::End::Repetition => assert!(coach_core::history::third_occurrence(&positions)),
        selfplay::End::FiftyMoves => {
            assert!(last.0.split(' ').nth(4).unwrap().parse::<u32>().unwrap() >= 100)
        }
        selfplay::End::Unfinished => assert_eq!(first.moves.len(), selfplay::MAX_PLIES),
    }
}

#[tokio::test]
async fn s10as_24_against_stockfish_only_the_bots_moves_are_measured() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let (store, engine) = (FakeStore::default(), Anywhere::default());
    let found = selfplay::versus(&store, &engine, &profile, Tier::Best, 5, Color::Black)
        .await
        .unwrap();
    assert!(found.sides[0].is_empty(), "White is Stockfish");
    assert!(!found.sides[1].is_empty());
}

#[test]
fn s10as_14_the_shipped_default_is_a_full_profile_of_counts_only() {
    let profile = human2::default_profile().unwrap();
    assert_eq!(profile.games, 100);
    assert_eq!(profile.built.len(), 10, "a day: {}", profile.built);
    assert!(!profile.outdated());
    for tier in Tier::ALL {
        let level = profile.level(tier);
        assert_eq!(level.habits.games, 60, "{tier:?}");
        assert!(level.habits.moves > 500, "{tier:?}");
        assert!(!level.habits.book.is_empty() && !level.habits.think.is_empty());
        assert!(!level.options.is_empty() && !level.pieces.is_empty());
        let weights = level.weights.as_ref().unwrap();
        assert_eq!(
            (
                weights.one.len(),
                weights.control.len(),
                weights.habits.len()
            ),
            (31, 40, 43)
        );
        assert!(weights.control.iter().all(|w| w.is_finite()));
    }
    let weak = Tier::ALL.map(|t| profile.level(t).weak_share());
    assert!(weak[0] > weak[1] && weak[1] > weak[2], "{weak:?}");
    // the file holds nothing but what the profile itself writes: no names, no ids, no positions
    assert_eq!(profile.write(), include_str!("../data/human2-profile.tsv"));
}

#[test]
fn s10as_6_taking_a_move_back_forgets_its_mark() {
    let mut game = LiveGame::from_start(Color::Black, EASY, AssistLevel::Full);
    let mark = |ply, weak| Mark { ply, weak };
    game.play("e2e4", 0, 0).unwrap();
    game.mark_engine_move(Some(true));
    game.play("e7e5", 0, 0).unwrap();
    game.play("g1f3", 0, 0).unwrap();
    game.mark_engine_move(Some(false));
    game.play("b8c6", 0, 0).unwrap();
    assert_eq!(game.marks, [mark(0, Some(true)), mark(2, Some(false))]);
    game.undo().unwrap();
    assert_eq!(game.marks, [mark(0, Some(true)), mark(2, Some(false))]);
    game.undo().unwrap();
    assert_eq!(game.marks, [mark(0, Some(true))]);
    // the game as it is saved and read back keeps them
    let text = serde_json::to_string(&game).unwrap();
    let back: LiveGame = serde_json::from_str(&text).unwrap();
    assert_eq!(back.marks, game.marks);
}

// ---- part 2: pawn squares, 1.g4, the spread report ----

/// White to move at move `number`: the knight can take the d5 knight (guarded by the e6 pawn),
/// walk to b5 (guarded by the a6 pawn) or to e4 (guarded by nothing); the b4 pawn can walk to b5.
fn guarded(number: u32) -> Fen {
    Fen(format!("4k3/8/p3p3/3n4/1P6/2N5/8/4K3 w - - 0 {number}"))
}

/// `guarded` searched: `best` scores 300, the other moves listed lose with their replies.
fn guarded_turn(best: &str) -> Turn {
    let listed: Vec<(&str, i32, &str)> = [
        ("c3d5", -200, "e6d5"),
        ("c3b5", -250, "a6b5"),
        ("c3e4", -300, "d5c3"),
        ("b4b5", -220, "a6b5"),
        ("e1f2", -260, "d5c3"),
    ]
    .into_iter()
    .map(|m| if m.0 == best { (m.0, 300, "") } else { m })
    .chain((best == "e1d2").then_some(("e1d2", 300, "")))
    .collect();
    human2::turn(&guarded(25), &lines(&guarded(25), &listed, -280)).unwrap()
}

fn at(t: &Turn, uci: &str) -> usize {
    t.moves.iter().position(|m| m.uci == uci).unwrap()
}

fn option_of(t: &Turn, uci: &str) -> Option<Opt> {
    t.moves[at(t, uci)].option
}

#[test]
fn s10as_28_a_weak_piece_move_onto_a_pawn_attacked_square_is_pawn_takes_it() {
    let t = guarded_turn("e1d2");
    let taken = |kind| opt(kind, Piece::Knight, 2);
    // quiet onto b5, and a capture onto d5: the option's piece is the knight that moved
    assert_eq!(option_of(&t, "c3b5"), Some(taken(OptKind::PawnTakesQuiet)));
    assert_eq!(
        option_of(&t, "c3d5"),
        Some(taken(OptKind::PawnTakesCapture))
    );
    // no pawn attacks e4; a pawn move and a king move are never these
    for uci in ["c3e4", "b4b5", "e1f2"] {
        let kind = option_of(&t, uci).unwrap().kind;
        assert!(
            !matches!(kind, OptKind::PawnTakesQuiet | OptKind::PawnTakesCapture),
            "{uci}: {kind:?}"
        );
    }
    // a good move there is no mistake at all
    assert_eq!(option_of(&guarded_turn("c3d5"), "c3d5"), None);
    assert_eq!(option_of(&guarded_turn("c3b5"), "c3b5"), None);
    // each such move is in its one option and in no other
    let options = t.options();
    for uci in ["c3b5", "c3d5"] {
        let holding: Vec<OptKind> = options
            .iter()
            .filter(|(_, moves)| moves.contains(&at(&t, uci)))
            .map(|(o, _)| o.kind)
            .collect();
        assert_eq!(holding.len(), 1, "{uci}: {holding:?}");
    }
    // it takes the place of the 10aj kind, but "hung pieces" still counts what 10aj calls hung
    assert!(t.moves[at(&t, "c3b5")].hung);
    assert!(human2::step(&t, at(&t, "c3b5")).unwrap().hung);
    // a knight, bishop, rook or queen: the bishop too, in the stage of the move number
    let fen = Fen("4k3/8/4p3/8/8/3B4/8/4K3 w - - 0 5".into());
    let found = lines(&fen, &[("d3c4", 100, ""), ("d3f5", -400, "e6f5")], 90);
    let t = human2::turn(&fen, &found).unwrap();
    // c4 is guarded by nothing; f5 by the e6 pawn
    assert_eq!(
        option_of(&t, "d3f5"),
        Some(opt(OptKind::PawnTakesQuiet, Piece::Bishop, 0))
    );
    // counted like every kind: made over possible
    let mut all = AllGames::default();
    all.count(&t, at(&t, "d3f5"));
    all.count(&t, at(&t, "d3c4"));
    let tally = all.options[&opt(OptKind::PawnTakesQuiet, Piece::Bishop, 0)];
    assert_eq!((tally.possible, tally.made), (2, 1));
}

#[test]
fn s10as_28_the_new_kinds_have_names_that_read_back() {
    for (kind, name, label) in [
        (
            OptKind::PawnTakesCapture,
            "pawn_takes_capture",
            "Pawn takes it, after a capture",
        ),
        (
            OptKind::PawnTakesQuiet,
            "pawn_takes_quiet",
            "Pawn takes it, quiet move",
        ),
    ] {
        assert!(OptKind::ALL.contains(&kind));
        assert_eq!((kind.name(), kind.label()), (name, label));
        assert_eq!(OptKind::from_name(name), Some(kind));
        assert!(!kind.slip(), "no tendency is added to it");
    }
}

#[test]
fn s10as_29_both_new_kinds_count_as_pieces_at_risk() {
    let weak_of = |kind, piece| weak("h2h3", Piece::Pawn, opt(kind, piece, 0));
    let t = turn(
        5,
        vec![
            good("a2a3", Piece::Pawn, Grade::Best),
            weak_of(OptKind::PawnTakesQuiet, Piece::Knight),
            weak_of(OptKind::PawnTakesCapture, Piece::Bishop),
            weak_of(OptKind::HungPiece, Piece::Rook),
        ],
    );
    assert_eq!(t.danger(), 2, "knight, bishop and rook: three pieces");
}

#[test]
fn s10as_30_no_worse_half_slip_is_rolled_on_move_one() {
    let worse = opt(OptKind::SlipWorse, Piece::Pawn, 0);
    let better = opt(OptKind::SlipBetter, Piece::Pawn, 0);
    let (all, lvl) = level(&[(worse, 100, 90)]);
    let moves = || {
        vec![
            good("e2e4", Piece::Pawn, Grade::Best),
            weak("g2g4", Piece::Pawn, worse),
        ]
    };
    let player = Player::new(&all, &lvl);
    assert!(
        player
            .chances(&turn(1, moves()), &Memory::default())
            .is_empty()
    );
    for seed in 0..500 {
        let (at, rolled) = player
            .roll(
                &turn(1, moves()),
                &Memory::default(),
                &mut SplitMix64::new(seed),
            )
            .unwrap();
        assert_eq!((at, rolled), (0, Rolled::Good), "{seed}");
    }
    // from move 2 it is rolled as counted
    assert!(tally(&all, &lvl, &turn(2, moves()), &Memory::default(), 500)["g2g4"] > 0.5);
    // a better-half slip is rolled on move 1
    let (all, lvl) = level(&[(better, 100, 90)]);
    let t = turn(
        1,
        vec![
            good("e2e4", Piece::Pawn, Grade::Best),
            weak("a2a3", Piece::Pawn, better),
        ],
    );
    assert!(tally(&all, &lvl, &t, &Memory::default(), 500)["a2a3"] > 0.5);
}

/// The start position as Stockfish scores it at depth 12: g4 is the worst move.
fn start_lines() -> Vec<MapLine> {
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
    lines(
        &Fen(START_FEN.to_owned()),
        &scores.map(|(u, cp)| (u, cp, "")),
        0,
    )
}

#[test]
fn s10as_30_1_g4_is_never_played_in_3000_seeded_starts() {
    let profile = human2::default_profile().unwrap();
    let start = Fen(START_FEN.to_owned());
    let found = human2::turn(&start, &start_lines()).unwrap();
    let g4 = &found.moves[at(&found, "g2g4")];
    assert_eq!(g4.option.map(|o| o.kind), Some(OptKind::SlipWorse));
    let mut starts = 0;
    for tier in Tier::ALL {
        let counts = check::first_moves(profile, tier, &start, &start_lines(), 1_000);
        starts += counts.values().sum::<u32>();
        assert_eq!(counts.get("g2g4"), None, "{tier:?}: {counts:?}");
    }
    assert_eq!(starts, 3_000);
}

#[test]
fn s10as_31_pieces_put_where_a_pawn_takes_them_are_read_per_100_moves() {
    let t = guarded_turn("e1d2");
    // ten moves: one quiet, two after a capture
    let game: Vec<_> = [
        "c3b5", "c3d5", "c3d5", "e1d2", "e1d2", "e1d2", "e1d2", "e1d2", "b4b5", "c3e4",
    ]
    .iter()
    .map(|uci| human2::step(&t, at(&t, uci)).unwrap())
    .collect();
    let found = human2::measure(&[vec![game]]);
    let rows = check::rows(&found, &found);
    let row = |name: &str| rows.iter().find(|r| r.name == name).unwrap();
    let quiet = row("pieces put where a pawn takes them, quiet move");
    let capture = row("pieces put where a pawn takes them, after a capture");
    close(quiet.theirs, 10.0);
    close(capture.theirs, 20.0);
    for r in [quiet, capture] {
        assert_eq!(r.bar, check::Bar::Times(0.5, 1.5), "{}", r.name);
        assert!(r.pass);
    }
}

#[test]
fn s10as_33_a_format_2_profile_is_refused_and_says_it_is_an_earlier_one() {
    let file = human2::default_profile().unwrap().write();
    assert!(file.contains("\nprofile2\t5\n"));
    let old = file.replacen("profile2\t5\n", "profile2\t2\n", 1);
    let why = Profile2::parse(&old).unwrap_err();
    assert!(why.contains("earlier version"), "{why}");
}

/// `n` real games of 20 moves: game `i` has `i` mod 9 + 1 mistakes and as many queen moves.
fn uneven_games(n: usize) -> Vec<Vec<human2::Step>> {
    let t = guarded_turn("e1d2");
    let weak = human2::step(&t, at(&t, "c3b5")).unwrap();
    let good = human2::step(&t, at(&t, "e1d2")).unwrap();
    (0..n)
        .map(|i| {
            (0..20)
                .map(|m| if m <= i % 9 { weak } else { good })
                .collect()
        })
        .collect()
}

#[test]
fn s10as_32_a_spread_row_says_whether_it_is_inside_what_real_games_give() {
    let real = uneven_games(60);
    // the same games as the bot's: the ratio is 1, inside
    let rows = check::spread_report(&real, &real[..40]);
    assert_eq!(rows.len(), 7);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names[0], "spread of weak moves between games");
    assert_eq!(names[6], "spread of king moves between games");
    let weak = &rows[0];
    assert!(weak.low < 1.0 && 1.0 < weak.high, "{weak:?}");
    close(weak.ratio, weak.ours / weak.theirs);
    assert!(weak.inside(), "{weak:?}");
    // games all alike have no spread: out
    let alike = vec![real[0].clone(); 40];
    let rows = check::spread_report(&real, &alike);
    close(rows[0].ratio, 0.0);
    assert!(!rows[0].inside(), "{:?}", rows[0]);
    // seeded: the same twice
    assert_eq!(check::spread_report(&real, &alike), rows);
    // the sample deviation between games, in points: 1, 5 and 1 mistakes in 20 moves
    let three = [
        uneven_games(1),
        uneven_games(5)[4..].to_vec(),
        uneven_games(10)[9..].to_vec(),
    ]
    .concat();
    let rows = check::spread_report(&three, &three);
    let shares: [f64; 3] = [5.0, 25.0, 5.0];
    let mean = shares.iter().sum::<f64>() / 3.0;
    let want = (shares.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 2.0).sqrt();
    close(rows[0].theirs, want);
}

#[test]
fn s10as_32_a_spread_game_is_paired_with_a_real_game_of_its_level_by_its_seed() {
    let all = games();
    let rolled = human2::faced(&all, &answers()).unwrap();
    let pairs = check::pairs(&all, &rolled, Tier::Mid, 40);
    assert_eq!(pairs.len(), 40);
    let level = human2::tiers_of(&all)[Tier::Mid.index()].clone();
    // seed s is paired with game (s - 1) * 60 / 40 of the level's 60, in ranked order
    for (seed, pair) in (1_u64..).zip(&pairs) {
        assert_eq!(pair.seed, seed);
        let game = level[(seed as usize - 1) * 60 / 40];
        assert_eq!(pair.moves, rolled[game].len());
        assert_eq!(
            pair.side,
            Color::White,
            "the fixture's opponents move as White"
        );
    }
}

#[tokio::test]
async fn s10as_32_a_spread_game_stops_at_its_paired_games_length() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    let (store, engine) = (FakeStore::default(), Anywhere::default());
    let whole = selfplay::game(&store, &engine, &profile, Tier::Easy, 3)
        .await
        .unwrap();
    let pair = check::Pair {
        seed: 3,
        side: Color::Black,
        moves: 4,
    };
    let cut = selfplay::spread_game(&store, &engine, &profile, Tier::Easy, &pair)
        .await
        .unwrap();
    assert_eq!(cut.sides[1].len(), 4, "the paired side's rolled moves");
    assert!(cut.moves.len() < whole.moves.len());
    // the same game, only shorter
    assert_eq!(cut.moves[..], whole.moves[..cut.moves.len()]);
    assert_eq!(cut.sides[1][..], whole.sides[1][..4]);
    // it stops on the paired side's last move: Black's
    assert_eq!(cut.moves.len() % 2, 0);
}

#[test]
fn s10as_47_remake_fits_the_weights_and_the_file_keeps_them() {
    let profile = human2::build(&games(), &answers(), "2026-12-03").unwrap();
    let file = profile.write();
    for tier in Tier::ALL {
        let weights = profile.level(tier).weights.as_ref().unwrap();
        assert_eq!((weights.one.len(), weights.control.len()), (31, 40));
        assert!(weights.one.iter().any(|w| *w != 0.0));
    }
    assert_eq!(
        file.lines().filter(|l| l.starts_with("weight\t")).count(),
        3 * (31 + 40 + 43)
    );
    // a weight line is a level, a picker, a tag and a number
    assert!(file.contains("\nweight\teasy\tone-pick\tg_exc\t"));
    assert!(file.contains("\nweight\tbest\tone-pick-control\tcontrol_material\t"));
    assert_eq!(Profile2::parse(&file), Ok(profile));
    // a weight that is missing, or twice, refuses the file
    let first = file.lines().find(|l| l.starts_with("weight\t")).unwrap();
    let cut = file.replacen(&format!("{first}\n"), "", 1);
    assert!(Profile2::parse(&cut).unwrap_err().contains("weight"));
    let twice = file.replacen(first, &format!("{first}\n{first}"), 1);
    assert!(Profile2::parse(&twice).unwrap_err().contains("weight"));
}

#[test]
fn s10as_47_a_profile_without_weights_is_read_and_plays_with_the_shipped_ones() {
    let mut profile = human2::build(&games(), &answers(), "2026-12-03").unwrap();
    for level in &mut profile.levels {
        level.weights = None;
    }
    // a format 3 file has no band either
    profile.band = None;
    // what an earlier build saved: format 3, no weight lines
    let file = profile.write();
    assert!(file.contains("\nprofile2\t3\n") && !file.contains("\nweight\t"));
    let read = Profile2::parse(&file).unwrap();
    assert_eq!(read, profile);
    let shipped = human2::default_profile().unwrap();
    for tier in Tier::ALL {
        assert_eq!(
            Some(pick1::weights(&read, tier).unwrap()),
            shipped.level(tier).weights.as_ref()
        );
    }
    // a profile with weights of its own plays with them
    let own = human2::build(&games(), &answers(), "d").unwrap();
    assert_eq!(
        Some(pick1::weights(&own, Tier::Mid).unwrap()),
        own.level(Tier::Mid).weights.as_ref()
    );
}

#[test]
fn s10as_46_a_counted_turn_knows_what_came_before_it() {
    let played = ["a2a3", "e7e5", "g1f3", "b8c6", "d2d3", "g8f6", "e2e4"];
    let mut positions = vec![Fen(START_FEN.to_owned())];
    for uci in played {
        let next = positions.last().unwrap().after_uci(uci).unwrap();
        positions.push(next);
    }
    let moves: Vec<String> = played.map(str::to_owned).to_vec();
    // White's four moves: the third is a book move, not searched
    let own: Vec<GameMove> = [0, 2, 4, 6]
        .into_iter()
        .map(|i| GameMove {
            number: u32::try_from(i / 2 + 1).unwrap(),
            book: i == 4,
            played: moves[i].clone(),
            search: (i != 4).then(|| Wanted {
                positions: positions[..=i].to_vec(),
                moves: moves[..i].to_vec(),
            }),
            think: None,
        })
        .collect();
    let answers: HashMap<String, Vec<MapLine>> = own
        .iter()
        .filter_map(|m| m.search.as_ref())
        .map(|w| {
            let fen = w.positions.last().unwrap();
            // every move even, but the rook-pawn push loses 4 pawns
            (w.key(), lines(fen, &[("a2a3", -400, "")], 0))
        })
        .collect();
    let game = ProfileGame {
        accuracy: 50.0,
        clock: None,
        moves: own,
    };
    let faced = human2::faced(&[game], &answers).unwrap();
    let before: Vec<_> = faced[0].iter().map(|f| f.before.clone()).collect();
    assert_eq!(
        before[0],
        pick1::Before::default(),
        "the first move of the game"
    );
    assert_eq!(
        before[1],
        pick1::Before {
            prev: Some((positions[1].clone(), "e7e5".to_owned())),
            own: Some("a2a3".to_owned()),
            own_weak: true,
        }
    );
    // after a book move: that move is the side's last, and it was no mistake
    assert_eq!(
        before[2],
        pick1::Before {
            prev: Some((positions[5].clone(), "g8f6".to_owned())),
            own: Some("d2d3".to_owned()),
            own_weak: false,
        }
    );
    assert_eq!(faced[0][1].fen, positions[2]);
}

/// A profile whose Easy level weighs one thing only: tag `name`, by `weight`.
fn leaning(name: &str, weight: f64) -> Profile2 {
    let mut profile = human2::build(&games(), &answers(), "d").unwrap();
    let at = pick1::TAGS.iter().position(|t| *t == name).unwrap();
    let mut one = vec![0.0; pick1::Picker::One.width()];
    let mut control = vec![0.0; pick1::Picker::Control.width()];
    let mut habits = vec![0.0; pick1::Picker::Habits.width()];
    one[at] = weight;
    control[at] = weight;
    habits[at] = weight;
    profile.levels[0].weights = Some(pick1::Weights {
        one,
        control,
        habits,
    });
    profile
}

fn drawn(
    profile: &Profile2,
    picker: pick1::Picker,
    turn: &Turn,
    book: &[String],
    seed: u64,
) -> human2::Pick {
    human2::pick_drawn(
        profile,
        Tier::Easy,
        picker,
        &Fen(START_FEN.to_owned()),
        &pick1::Before::default(),
        turn,
        book,
        &mut SplitMix64::new(seed),
    )
    .unwrap()
    .unwrap()
}

fn opening(number: u32) -> Turn {
    turn(
        number,
        vec![
            good("e2e4", Piece::Pawn, Grade::Best),
            weak("g2g4", Piece::Pawn, opt(OptKind::SlipWorse, Piece::Pawn, 0)),
        ],
    )
}

#[test]
fn s10as_49_a_picker_never_slips_from_the_worse_half_on_move_one() {
    let profile = leaning("k_slip_worse", 8.0);
    for picker in pick1::Picker::ALL {
        let mut later = 0;
        for seed in 0..200 {
            let first = drawn(&profile, picker, &opening(1), &[], seed);
            assert_eq!((first.uci.as_str(), first.weak), ("e2e4", Some(false)));
            let second = drawn(&profile, picker, &opening(2), &[], seed);
            if second.uci == "g2g4" {
                later += 1;
                assert_eq!(
                    (second.why, second.weak),
                    (Why::Mistake(OptKind::SlipWorse), Some(true))
                );
            }
        }
        assert!(later > 190, "{later}");
    }
}

#[test]
fn s10as_49_a_picker_keeps_the_only_move_and_the_book_move() {
    let mut profile = leaning("k_slip_worse", 8.0);
    // the level always plays book at moves 1 and 2
    profile.levels[0].habits.book = vec![coach_core::human::Count { moves: 1, hit: 1 }; 2];
    let two = opening(2);
    let booked = drawn(&profile, pick1::Picker::One, &two, &["e2e4".to_owned()], 3);
    assert_eq!((booked.why, booked.weak), (Why::Book, None));
    let lone = turn(7, vec![good("e2e4", Piece::Pawn, Grade::Best)]);
    let only = drawn(&profile, pick1::Picker::Control, &lone, &[], 3);
    assert_eq!((only.why, only.weak), (Why::Only, None));
}

#[test]
fn s10as_49_what_came_before_a_bot_move_is_read_from_the_game() {
    let start = Fen(START_FEN.to_owned());
    let moves: Vec<String> = ["e2e4", "e7e5", "g1f3"].map(str::to_owned).to_vec();
    let mut positions = vec![start.clone()];
    positions.extend((1..=moves.len()).map(|n| {
        coach_core::history::replay(&start, &moves[..n])
            .unwrap()
            .pop()
            .unwrap()
    }));
    // Black to move: White's knight move is the move to answer, Black's own last move is e7e5
    let marks = [Mark {
        ply: 1,
        weak: Some(true),
    }];
    let memory = Memory::recall(&positions, &moves, Color::Black, &marks);
    let found = human2::before_of(&positions, &moves, &memory);
    assert_eq!(
        found,
        pick1::Before {
            prev: Some((positions[2].clone(), "g1f3".to_owned())),
            own: Some("e7e5".to_owned()),
            own_weak: true,
        }
    );
    // nothing before the first move; one move gives no move of one's own
    let none = human2::before_of(&positions[..1], &[], &Memory::default());
    assert_eq!(none, pick1::Before::default());
    let one = human2::before_of(&positions[..2], &moves[..1], &Memory::default());
    assert!(one.prev.is_some() && one.own.is_none() && !one.own_weak);
}

/// A whole game of Easy against itself with a picker, on the any-position engine.
async fn picked_game(profile: &Profile2, picker: pick1::Picker, seed: u64) -> Vec<String> {
    let engine = Anywhere::default();
    let mut rng = SplitMix64::new(seed);
    let start = Fen(START_FEN.to_owned());
    let mut positions = vec![start.clone()];
    let (mut moves, mut marks): (Vec<String>, Vec<Mark>) = (Vec::new(), Vec::new());
    while moves.len() < 40 {
        let Some(found) = human2::play(
            &engine,
            &positions,
            &moves,
            &marks,
            profile,
            Tier::Easy,
            Some(picker),
            true,
            &mut rng,
        )
        .await
        .unwrap() else {
            break;
        };
        marks.push(Mark {
            ply: u32::try_from(moves.len()).unwrap(),
            weak: found.weak,
        });
        moves.push(found.uci);
        positions.push(
            coach_core::history::replay(&start, &moves)
                .unwrap()
                .pop()
                .unwrap(),
        );
    }
    moves
}

#[tokio::test]
async fn s10as_49_a_seeded_game_with_a_picker_repeats_move_for_move() {
    let profile = human2::build(&games(), &answers(), "d").unwrap();
    for picker in pick1::Picker::ALL {
        let first = picked_game(&profile, picker, 7).await;
        assert!(first.len() > 10, "{first:?}");
        assert_eq!(first, picked_game(&profile, picker, 7).await);
        assert_ne!(first, picked_game(&profile, picker, 8).await);
    }
}

#[test]
fn s10as_mutants_the_stages_and_a_mistakes_label_are_named_in_words() {
    assert_eq!(human2::stage_name(0), "moves 1-10");
    assert_eq!(human2::stage_name(1), "moves 11-20");
    assert_eq!(human2::stage_name(2), "moves 21+");
    assert_eq!(
        opt(OptKind::HungPiece, Piece::Knight, 1).label(),
        "Hung a piece, knight, moves 11-20"
    );
}
