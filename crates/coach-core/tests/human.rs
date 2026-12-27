//! Step 10aj: the human levels. A profile counted from a player's opponents, and the roll that
//! plays it. Every test uses fixed seeds.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::details::Origin;
use coach_core::grades::Grade;
use coach_core::human::{
    self, Candidate, Count, GameClock, GameMove, Judged, Kind, Profile, ProfileGame, Think, Tier,
    TierProfile, Wanted, Why,
};
use coach_core::levels::SplitMix64;
use coach_core::model::Limits;
use coach_core::model::{
    Color, Eval, Fen, GameResult, MapLine, Ply, START_FEN, SourceName, StoredGame, TimeControl,
    UserId,
};
use coach_core::movefacts::MistakeReason;
use std::collections::{BTreeMap, HashMap};

fn start() -> Fen {
    Fen(START_FEN.to_owned())
}

/// One line for every legal move: the listed scores (White's view), `rest` for the others. The
/// second move of a line is the listed reply, when there is one.
fn lines(fen: &Fen, listed: &[(&str, i32)], rest: i32) -> Vec<MapLine> {
    fen.legal_ucis()
        .into_iter()
        .map(|uci| {
            let cp = listed
                .iter()
                .find(|(u, _)| *u == uci)
                .map_or(rest, |(_, cp)| *cp);
            MapLine {
                eval: Eval::Cp(cp),
                pv: vec![uci.clone()],
                uci,
            }
        })
        .collect()
}

fn good(uci: &str) -> Candidate {
    Candidate {
        uci: uci.to_owned(),
        grade: Grade::Excellent,
        good: true,
        kind: None,
    }
}

fn bad(uci: &str, grade: Grade, kind: Kind) -> Candidate {
    Candidate {
        uci: uci.to_owned(),
        grade,
        good: false,
        kind: Some(kind),
    }
}

fn judged(moves: Vec<Candidate>) -> Judged {
    Judged {
        capture: false,
        moves,
    }
}

/// A tier whose every group has the share `good` of 100 moves, no book and no thinks.
fn tier(good: u32, kinds: &[(Kind, u32)]) -> TierProfile {
    let mut t = TierProfile {
        games: 30,
        moves: 800,
        good: good * 8,
        ..TierProfile::default()
    };
    t.groups = [Count {
        moves: 100,
        hit: good,
    }; human::GROUPS];
    for (kind, n) in kinds {
        t.kinds[kind.index()] = *n;
    }
    t
}

/// How often each move is picked over `n` seeds.
fn tally(
    t: &TierProfile,
    j: &Judged,
    book: &[String],
    number: u32,
    n: u64,
) -> HashMap<String, u32> {
    let mut found = HashMap::new();
    for seed in 0..n {
        let pick = human::pick(t, j, book, number, &mut SplitMix64::new(seed)).unwrap();
        *found.entry(pick.uci).or_insert(0) += 1;
    }
    found
}

#[test]
fn s10aj_2_good_or_better_is_good_or_better_by_the_search() {
    let listed = [
        ("e2e4", 34),
        ("d2d4", 18),
        ("a2a3", -2),
        ("f2f3", -61),
        ("g2g4", -119),
    ];
    let j = human::judge(&start(), &lines(&start(), &listed, -300)).unwrap();
    let of = |uci: &str| j.moves.iter().find(|m| m.uci == uci).unwrap();
    for (uci, is_good) in [
        ("e2e4", true),
        ("d2d4", true),
        ("a2a3", true),
        ("f2f3", false),
        ("g2g4", false),
    ] {
        assert_eq!(of(uci).good, is_good, "{uci} {:?}", of(uci).grade);
        assert_eq!(of(uci).kind.is_none(), is_good, "{uci}");
    }
    // best first for the side to move, every legal move once
    assert_eq!(j.moves.len(), 20);
    assert_eq!(j.moves[0].uci, "e2e4");
    assert_eq!(j.good_count(), 3);
    assert!(!j.capture);
    // a position with no legal move, or no line, is not judged
    assert_eq!(human::judge(&start(), &[]), None);
}

#[test]
fn s10aj_2_the_group_counts_the_good_moves_and_whether_the_best_move_captures() {
    for (count, size) in [(1, 0), (2, 1), (3, 2), (4, 2), (5, 3), (30, 3)] {
        assert_eq!(human::group(count, false), size * 2, "{count} quiet");
        assert_eq!(human::group(count, true), size * 2 + 1, "{count} capture");
    }
    assert_eq!(human::group_name(0), "1 good move, quiet");
    assert_eq!(human::group_name(5), "3-4 good moves, capture");
    assert_eq!(human::group_name(7), "5+ good moves, capture");
    // the e4 pawn takes d5: the best move is a capture
    let fen = Fen("rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2".into());
    let j = human::judge(&fen, &lines(&fen, &[("e4d5", 80)], -300)).unwrap();
    assert!(j.capture);
    assert_eq!((j.good_count(), j.group()), (1, 1));
    // a check is not a capture
    let fen = Fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1".into());
    let j = human::judge(&fen, &lines(&fen, &[("a1a8", 900)], 0)).unwrap();
    assert!(!j.capture);
}

#[test]
fn s10aj_3_silly_other_and_time_trouble_are_slips_and_the_rest_keep_their_name() {
    use MistakeReason as R;
    let wanted = [
        (R::MissedMate, Kind::MissedMate),
        (R::GreedyCapture, Kind::GreedyCapture),
        (R::HungPiece, Kind::HungPiece),
        (R::IgnoredThreat, Kind::IgnoredThreat),
        (R::MissedOnlyMove, Kind::MissedOnlyMove),
        (R::MissedWin, Kind::MissedWin),
        (R::TimeTrouble, Kind::Slip),
        (R::Silly, Kind::Slip),
        (R::Other, Kind::Slip),
    ];
    assert_eq!(wanted.len(), MistakeReason::ALL.len());
    for (reason, kind) in wanted {
        assert_eq!(Kind::from_reason(reason), kind, "{reason:?}");
    }
    let labels: Vec<&str> = Kind::ALL.into_iter().map(Kind::label).collect();
    assert_eq!(
        labels,
        [
            "Missed a mate",
            "Hung a piece",
            "Ignored a threat",
            "Missed the only good move",
            "Missed a win",
            "Greedy capture",
            "Slip"
        ]
    );
    for kind in Kind::ALL {
        assert_eq!(Kind::from_name(kind.name()), Some(kind));
    }
}

#[test]
fn s10aj_3_a_judged_move_reads_its_reply_from_its_own_line() {
    // the knight steps to d5 where the e6 pawn takes it: hung a piece
    let fen = Fen("4k3/8/4p3/8/8/2N5/8/4K3 w - - 0 1".into());
    let mut found = lines(&fen, &[("c3b5", 300), ("c3d5", -100)], 250);
    for l in &mut found {
        if l.uci == "c3d5" {
            l.pv.push("e6d5".into());
        }
    }
    let j = human::judge(&fen, &found).unwrap();
    let hung = j.moves.iter().find(|m| m.uci == "c3d5").unwrap();
    assert_eq!(hung.kind, Some(Kind::HungPiece));
}

/// The kind of one move in a judged position, by its uci.
fn kind_of(j: &Judged, uci: &str) -> Option<Kind> {
    j.moves.iter().find(|m| m.uci == uci).unwrap().kind
}

#[test]
fn s10aj_mutants_a_move_that_gives_up_20_points_or_more_to_the_runner_up_is_an_only_move() {
    // e4 is far better than every other move: the weak ones missed the only move
    let found = human::judge(&start(), &lines(&start(), &[("e2e4", 400)], -300)).unwrap();
    assert_eq!(kind_of(&found, "f2f3"), Some(Kind::MissedOnlyMove));
    assert_eq!(kind_of(&found, "a2a3"), Some(Kind::MissedOnlyMove));
    // the same position with the runner-up close behind: the weak moves are plain slips
    let close = human::judge(
        &start(),
        &lines(&start(), &[("e2e4", 400), ("d2d4", 390)], -300),
    )
    .unwrap();
    assert_eq!(kind_of(&close, "f2f3"), Some(Kind::Slip));
    // the gap is a difference: a runner-up that is mated while the best move is itself bad
    // (chance about 19) gives up under 20 points, so it is not an only move
    let mut mated = lines(&start(), &[("e2e4", -400)], -300);
    for line in &mut mated {
        if line.uci != "e2e4" {
            line.eval = Eval::Mate(-1);
        }
    }
    let found = human::judge(&start(), &mated).unwrap();
    assert_eq!(kind_of(&found, "f2f3"), Some(Kind::Slip));
}

#[test]
fn s10aj_mutants_a_position_with_one_legal_move_has_no_only_move_gap() {
    // the king can only step to b1
    let fen = Fen("7k/8/8/8/8/8/6q1/K7 w - - 0 1".into());
    assert_eq!(fen.legal_ucis(), vec!["a1b1".to_owned()]);
    // a second line of the same move, far worse: still no runner-up to have given up points to
    let line = |cp: i32| MapLine {
        eval: Eval::Cp(cp),
        pv: vec!["a1b1".to_owned()],
        uci: "a1b1".to_owned(),
    };
    let found = human::judge(&fen, &[line(0), line(-900)]).unwrap();
    assert!(found.moves.len() >= 2);
    assert!(
        found
            .moves
            .iter()
            .all(|m| m.kind != Some(Kind::MissedOnlyMove)),
        "{:?}",
        found.moves
    );
}

#[test]
fn s10aj_mutants_a_weak_move_is_judged_by_the_reply_in_its_own_line_not_another() {
    // the knight d4 hangs to the bishop g7; the king step ignores that and the reply takes it
    let fen = Fen("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1".into());
    let mut found = lines(&fen, &[("h1h2", 100), ("e1e2", -300)], 90);
    for l in &mut found {
        if l.uci == "e1e2" {
            l.pv.push("g7d4".into());
        }
    }
    let j = human::judge(&fen, &found).unwrap();
    assert_eq!(kind_of(&j, "e1e2"), Some(Kind::IgnoredThreat));
}

// ---- building a profile ----

/// A game of the opponent's: one judged move of the start position, played as `played`.
fn game(accuracy: f64, moves: Vec<GameMove>) -> ProfileGame {
    ProfileGame {
        accuracy,
        clock: Some((600, 0)),
        moves,
    }
}

fn searched(number: u32, played: &str, think: Option<f64>) -> GameMove {
    GameMove {
        number,
        book: false,
        played: played.to_owned(),
        search: Some(Wanted {
            positions: vec![start()],
            moves: Vec::new(),
        }),
        think,
    }
}

fn booked(number: u32) -> GameMove {
    GameMove {
        number,
        book: true,
        played: "e2e4".to_owned(),
        search: None,
        think: Some(0.01),
    }
}

fn answers() -> HashMap<String, Vec<MapLine>> {
    let listed = [("e2e4", 34), ("d2d4", 18), ("f2f3", -61), ("g2g4", -119)];
    HashMap::from([(START_FEN.to_owned(), lines(&start(), &listed, -300))])
}

#[test]
fn s10aj_5_the_tiers_are_ranks_1_30_11_40_and_21_50_of_the_newest_fifty_by_accuracy() {
    // newest first; game i has accuracy (i * 37) % 60, all different
    let games: Vec<ProfileGame> = (0..60_u32)
        .map(|i| game(f64::from((i * 37) % 60), Vec::new()))
        .collect();
    let tiers = human::tiers_of(&games);
    let mut newest: Vec<f64> = games.iter().take(50).map(|g| g.accuracy).collect();
    newest.sort_by(f64::total_cmp);
    for (tier, from, to) in [
        (Tier::Easy, 0, 30),
        (Tier::Mid, 10, 40),
        (Tier::Best, 20, 50),
    ] {
        let got: Vec<f64> = tiers[tier.index()].iter().map(|g| g.accuracy).collect();
        assert_eq!(got, newest[from..to], "{tier:?}");
    }
}

#[test]
fn s10aj_6_each_tier_counts_groups_kinds_book_moves_and_thinks() {
    let games: Vec<ProfileGame> = (0..50_u32)
        .map(|i| {
            // the weaker half plays g4 (a slip in the worse half), the stronger half e4
            let played = if i < 25 { "g2g4" } else { "e2e4" };
            game(
                f64::from(i),
                vec![booked(1), searched(2, played, Some(0.02))],
            )
        })
        .collect();
    let p = human::build(&games, &answers(), "2026-12-02").unwrap();
    assert_eq!((p.games, p.clock), (50, Some((600, 0))));
    let easy = p.tier(Tier::Easy);
    // ranks 1-30 of the accuracies 0..49: 25 games played g4, 5 played e4
    assert_eq!((easy.games, easy.moves, easy.good), (30, 30, 5));
    let group = human::group(2, false);
    assert_eq!(easy.groups[group], Count { moves: 30, hit: 5 });
    assert_eq!(easy.kinds[Kind::Slip.index()], 25);
    assert_eq!(easy.kinds.iter().sum::<u32>(), 25);
    let best = p.tier(Tier::Best);
    assert_eq!((best.moves, best.good), (30, 25));
    // move 1: every opponent move was a book move; move 2: none
    assert_eq!(easy.book[0], Count { moves: 30, hit: 30 });
    assert_eq!(easy.book[1], Count { moves: 30, hit: 0 });
    assert!((easy.book_chance(1) - 1.0).abs() < 1e-9);
    assert!(easy.book_chance(2).abs() < 1e-9);
    assert!(easy.book_chance(40).abs() < 1e-9, "never seen: no book");
    // two thinks a game, one share each, all in the most common control
    assert_eq!(
        easy.think,
        vec![
            Think {
                share: 1000,
                common: true,
                clock: None,
                count: 30
            },
            Think {
                share: 2000,
                common: true,
                clock: None,
                count: 30
            },
        ]
    );
}

#[test]
fn s10aj_6_a_profile_needs_fifty_games_and_every_answer() {
    let games: Vec<ProfileGame> = (0..49)
        .map(|i| game(f64::from(i), vec![searched(2, "e2e4", None)]))
        .collect();
    assert_eq!(
        human::build(&games, &answers(), "d").unwrap_err(),
        human::HumanError::TooFew(49)
    );
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| game(f64::from(i), vec![searched(2, "e2e4", None)]))
        .collect();
    assert!(matches!(
        human::build(&games, &HashMap::new(), "d"),
        Err(human::HumanError::Missing(_))
    ));
}

/// A 3+2 game as it is stored: White is the user, Black the opponent.
fn stored(clocks: &[Option<u32>]) -> StoredGame {
    let moves = ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6"];
    let mut at = start();
    let plies = moves
        .iter()
        .zip(clocks)
        .map(|(uci, clock)| {
            let ply = Ply {
                san: at.san_of(uci).unwrap(),
                uci: (*uci).to_owned(),
                fen_before: at.clone(),
                clock_ms: *clock,
            };
            at = at.after_uci(uci).unwrap();
            ply
        })
        .collect();
    StoredGame {
        user: UserId("local".into()),
        source: SourceName::Lichess,
        source_id: "x".into(),
        pgn: String::new(),
        played_at: time::OffsetDateTime::UNIX_EPOCH,
        white: "me".into(),
        black: "them".into(),
        my_color: Some(Color::White),
        result: GameResult::Draw,
        time_control: TimeControl::Clock {
            base_secs: 180,
            increment_secs: 2,
        },
        my_rating: None,
        opening_eco: None,
        details: Default::default(),
        plies,
    }
}

#[test]
fn s10aj_6_think_is_the_clock_before_minus_after_plus_the_increment_over_the_base() {
    let game = stored(&[
        Some(182_000),
        Some(173_000),
        Some(180_000),
        Some(175_800),
        Some(170_000),
        None,
    ]);
    let rows = vec![
        coach_core::model::PlyEval {
            ply: 0,
            grade: None,
            eval: Eval::Cp(20),
            best_uci: None,
            pv: Vec::new(),
            second_best_uci: None,
            second: None,
            depth: 16,
            label: None,
            with_history: false,
        };
        game.plies.len() + 1
    ];
    let found = human::profile_game(&game, &rows, 71.5).unwrap();
    assert_eq!(found.clock, Some((180, 2)));
    // only the opponent's moves: Black's
    let numbers: Vec<u32> = found.moves.iter().map(|m| m.number).collect();
    assert_eq!(numbers, [1, 2, 3]);
    // 180 - 173 + 2 = 9 s of 180; 173 - 175.8 + 2 < 0 is 0; no clock after the third
    let thinks: Vec<Option<f64>> = found.moves.iter().map(|m| m.think).collect();
    assert_eq!(thinks.len(), 3);
    assert!((thinks[0].unwrap() - 9.0 / 180.0).abs() < 1e-9);
    assert!(thinks[1].unwrap().abs() < 1e-9);
    assert_eq!(thinks[2], None);
    // the moves of the opening book are counted but not searched
    assert!(found.moves[0].book);
    assert_eq!(found.moves[0].search, None);
}

#[test]
fn s10aj_7_the_profile_file_round_trips_and_holds_only_counts_and_shares() {
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| {
            game(
                f64::from(i),
                vec![booked(1), searched(2, "g2g4", Some(0.0125))],
            )
        })
        .collect();
    let p = human::build(&games, &answers(), "2026-12-02").unwrap();
    let text = p.write();
    assert_eq!(Profile::parse(&text), Ok(p));
    // every line is a known tag followed by numbers and fixed words
    let words = [
        "easy",
        "mid",
        "best",
        "common",
        "other",
        "missed_mate",
        "hung_piece",
        "ignored_threat",
        "missed_only_move",
        "missed_win",
        "greedy_capture",
        "slip",
    ];
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        for field in &fields[1..] {
            assert!(
                words.contains(field) || field.chars().all(|c| c.is_ascii_digit() || c == '-'),
                "{field} in {line}"
            );
        }
    }
}

#[test]
fn s10aj_7_a_damaged_file_is_refused_with_the_line() {
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| game(f64::from(i), vec![searched(2, "e2e4", None)]))
        .collect();
    let text = human::build(&games, &answers(), "2026-12-02")
        .unwrap()
        .write();
    let broken = text.replace("tier\tmid", "tier\tmiddle");
    let error = Profile::parse(&broken).unwrap_err();
    assert!(error.contains("middle"), "{error}");
    let short: String = text
        .lines()
        .filter(|l| !l.starts_with("games\t"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(Profile::parse(&short).unwrap_err().contains("games"));
}

// ---- the roll ----

/// Two good moves, a slip near the top, a hung piece, a slip at the bottom and an inaccuracy.
fn mixed() -> Judged {
    judged(vec![
        good("a2a3"),
        good("b2b3"),
        bad("c2c3", Grade::Inaccuracy, Kind::Slip),
        bad("d2d3", Grade::Blunder, Kind::HungPiece),
        bad("e2e3", Grade::Mistake, Kind::HungPiece),
        bad("f2f3", Grade::Blunder, Kind::Slip),
    ])
}

#[test]
fn s10aj_8_the_roll_follows_the_groups_share_and_a_good_roll_plays_any_good_move() {
    let t = tier(70, &[(Kind::Slip, 1), (Kind::HungPiece, 1)]);
    let found = tally(&t, &mixed(), &[], 20, 10_000);
    let good_ones = found["a2a3"] + found["b2b3"];
    assert!((6850..=7150).contains(&good_ones), "{good_ones}");
    // evenly between the two good moves
    assert!(found["a2a3"].abs_diff(found["b2b3"]) < 300, "{found:?}");
    let pick = human::pick(&tier(100, &[]), &mixed(), &[], 20, &mut SplitMix64::new(1)).unwrap();
    assert_eq!(pick.why, Why::Good);
    // the same seed gives the same move
    for seed in 0..20 {
        let one = human::pick(&t, &mixed(), &[], 20, &mut SplitMix64::new(seed));
        assert_eq!(
            one,
            human::pick(&t, &mixed(), &[], 20, &mut SplitMix64::new(seed))
        );
    }
}

#[test]
fn s10aj_8_a_group_under_20_moves_uses_the_tiers_share() {
    // this position's group is "2 good moves, quiet"
    let group = mixed().group();
    let mut t = tier(90, &[(Kind::Slip, 1)]);
    t.moves = 100;
    t.good = 30;
    t.groups[group] = Count { moves: 19, hit: 19 };
    assert!((t.group_share(group) - 0.30).abs() < 1e-9);
    t.groups[group] = Count { moves: 20, hit: 19 };
    assert!((t.group_share(group) - 0.95).abs() < 1e-9);
}

#[test]
fn s10aj_9_a_bad_roll_picks_a_kind_by_the_table_among_the_kinds_possible_here() {
    // Missed a mate is the biggest row of the table and has no move here: the rest are rescaled
    let t = tier(
        0,
        &[
            (Kind::MissedMate, 600),
            (Kind::HungPiece, 300),
            (Kind::Slip, 100),
        ],
    );
    let found = tally(&t, &mixed(), &[], 20, 10_000);
    let hung = found["d2d3"] + found["e2e3"];
    assert!((7350..=7650).contains(&hung), "{found:?}");
    assert_eq!(hung + found["c2c3"], 10_000, "{found:?}");
    for seed in 0..200 {
        let pick = human::pick(&t, &mixed(), &[], 20, &mut SplitMix64::new(seed)).unwrap();
        let kind = mixed()
            .moves
            .iter()
            .find(|m| m.uci == pick.uci)
            .unwrap()
            .kind
            .unwrap();
        assert_eq!(pick.why, Why::Mistake(kind));
    }
}

#[test]
fn s10aj_10_a_slip_never_comes_from_the_worse_half_of_the_ranking() {
    let t = tier(0, &[(Kind::Slip, 1)]);
    // six moves: the better half is the first three, so only c2c3
    let found = tally(&t, &mixed(), &[], 20, 2_000);
    assert_eq!(found.keys().collect::<Vec<_>>(), ["c2c3"], "{found:?}");
    // five moves: the better half is the first three
    let five = judged(vec![
        good("a2a3"),
        bad("b2b3", Grade::Inaccuracy, Kind::Slip),
        bad("c2c3", Grade::Inaccuracy, Kind::Slip),
        bad("d2d3", Grade::Mistake, Kind::Slip),
        bad("e2e3", Grade::Blunder, Kind::Slip),
    ]);
    let found = tally(&t, &five, &[], 20, 2_000);
    let mut played: Vec<&String> = found.keys().collect();
    played.sort();
    assert_eq!(played, ["b2b3", "c2c3"]);
}

#[test]
fn s10aj_11_with_no_kind_possible_a_random_inaccuracy_is_played() {
    // the table knows only missed mates, and there is none here
    let t = tier(0, &[(Kind::MissedMate, 5)]);
    let j = judged(vec![
        good("a2a3"),
        bad("b2b3", Grade::Inaccuracy, Kind::Slip),
        bad("c2c3", Grade::Blunder, Kind::Slip),
        bad("d2d3", Grade::Inaccuracy, Kind::HungPiece),
        bad("e2e3", Grade::Blunder, Kind::Slip),
    ]);
    let found = tally(&t, &j, &[], 20, 1_000);
    let mut played: Vec<&String> = found.keys().collect();
    played.sort();
    assert_eq!(played, ["b2b3", "d2d3"]);
    let pick = human::pick(&t, &j, &[], 20, &mut SplitMix64::new(3)).unwrap();
    assert_eq!(pick.why, Why::Inaccuracy);
    // nothing of the kind and no inaccuracy: a good move
    let j = judged(vec![
        good("a2a3"),
        bad("c2c3", Grade::Blunder, Kind::HungPiece),
    ]);
    let pick = human::pick(&t, &j, &[], 20, &mut SplitMix64::new(3)).unwrap();
    assert_eq!((pick.uci.as_str(), pick.why), ("a2a3", Why::Fallback));
    // one move only is played without a roll
    let j = judged(vec![bad("c2c3", Grade::Blunder, Kind::Slip)]);
    let pick = human::pick(&t, &j, &[], 20, &mut SplitMix64::new(3)).unwrap();
    assert_eq!(pick.why, Why::Only);
}

#[test]
fn s10aj_12_a_book_move_is_played_with_the_tiers_chance_and_only_if_good() {
    let mut t = tier(100, &[]);
    t.book = vec![Count { moves: 10, hit: 9 }, Count { moves: 10, hit: 0 }];
    let book = vec!["b2b3".to_owned()];
    let from_book = |number: u32| {
        (0..10_000_u64)
            .filter(|&seed| {
                human::pick(&t, &mixed(), &book, number, &mut SplitMix64::new(seed))
                    .unwrap()
                    .why
                    == Why::Book
            })
            .count()
    };
    let first = from_book(1);
    assert!((8850..=9150).contains(&first), "{first}");
    assert_eq!(from_book(2), 0);
    assert_eq!(from_book(30), 0);
    // a book move that is not good-or-better is never played from the book
    let bad_book = vec!["f2f3".to_owned()];
    t.book = vec![Count { moves: 1, hit: 1 }];
    let found = tally(&t, &mixed(), &bad_book, 1, 1_000);
    assert!(!found.contains_key("f2f3"), "{found:?}");
}

#[test]
fn s10aj_12_a_free_piece_is_taken_instead_of_a_book_move() {
    // Black's bishop hangs on c4 after a blunder; the book move a2a3 gives the pawn nothing
    let fen = Fen("rn1qkbnr/pppppppp/8/8/2b5/1P6/P1PPPPPP/RNBQKBNR w KQkq - 0 3".into());
    let j = human::judge(&fen, &lines(&fen, &[("b3c4", 350), ("a2a3", -20)], -100)).unwrap();
    let mut t = tier(100, &[]);
    t.book = vec![Count { moves: 1, hit: 1 }; 3];
    for seed in 0..200 {
        let pick =
            human::pick(&t, &j, &["a2a3".to_owned()], 3, &mut SplitMix64::new(seed)).unwrap();
        assert_eq!((pick.uci.as_str(), pick.why), ("b3c4", Why::Good));
    }
}

// ---- think time ----

/// A clock without increment, in milliseconds.
fn on_clock(base_ms: u32, left_ms: u64) -> GameClock {
    GameClock {
        base_secs: base_ms / 1000,
        increment_secs: 0,
        left_ms,
    }
}

fn thinking(samples: &[(u32, bool, u32)]) -> Profile {
    let mut p = Profile {
        clock: Some((600, 0)),
        ..Profile::default()
    };
    p.tiers[0].think = samples
        .iter()
        .map(|&(share, common, count)| Think {
            share,
            common,
            clock: Some(if common { (600, 0) } else { (1800, 0) }),
            count,
        })
        .collect();
    p
}

#[test]
fn s10aj_14_think_is_a_real_one_brought_to_the_clock_capped_at_a_tenth_of_what_is_left() {
    // 12 s at 10 minutes and 720 s at 30, three to one
    let p = thinking(&[(2_000, true, 3), (40_000, false, 1)]);
    let mut found = BTreeMap::new();
    for seed in 0..4_000_u64 {
        let ms = human::think_ms(
            &p,
            Tier::Easy,
            Some(on_clock(300_000, 300_000)),
            &mut SplitMix64::new(seed),
        );
        *found.entry(ms).or_insert(0_u32) += 1;
    }
    // half the clock takes 0.73 times the think (Step 10bh), not half: 8.8 s; the long one is
    // capped at a tenth of the 300 s left
    assert_eq!(found.keys().copied().collect::<Vec<_>>(), [8_785, 30_000]);
    assert!((2850..=3150).contains(&found[&8_785]), "{found:?}");
    for seed in 0..50 {
        let low = human::think_ms(
            &p,
            Tier::Easy,
            Some(on_clock(300_000, 20_000)),
            &mut SplitMix64::new(seed),
        );
        assert_eq!(low, 2_000);
    }
    // a tier without samples does not wait
    assert_eq!(
        human::think_ms(
            &p,
            Tier::Mid,
            Some(on_clock(300_000, 300_000)),
            &mut SplitMix64::new(1)
        ),
        0
    );
}

#[test]
fn s10aj_15_without_a_clock_the_samples_of_the_most_common_control_are_seconds() {
    let p = thinking(&[(2_000, true, 1), (40_000, false, 9)]);
    for seed in 0..100 {
        // 2% of the common 10 minutes
        assert_eq!(
            human::think_ms(&p, Tier::Easy, None, &mut SplitMix64::new(seed)),
            12_000
        );
    }
    // none from the common control: every sample, at that control's base
    let p = thinking(&[(1_000, false, 1)]);
    assert_eq!(
        human::think_ms(&p, Tier::Easy, None, &mut SplitMix64::new(1)),
        6_000
    );
    // a profile without any clock does not wait
    let p = Profile { clock: None, ..p };
    assert_eq!(
        human::think_ms(&p, Tier::Easy, None, &mut SplitMix64::new(1)),
        0
    );
}

#[test]
fn s10aj_14_the_median_think_is_the_middle_sample() {
    let p = thinking(&[(1_000, true, 2), (3_000, true, 1), (9_000, false, 2)]);
    assert_eq!(p.tiers[0].think_median(), Some(3_000));
    assert_eq!(TierProfile::default().think_median(), None);
}

// ---- versions and the shipped profile ----

#[test]
fn s10aj_20_a_profile_of_other_rules_or_facts_versions_is_outdated() {
    let fresh = Profile::default();
    assert!(!fresh.outdated());
    let old = Profile {
        rules_version: fresh.rules_version + 1,
        ..fresh.clone()
    };
    assert!(old.outdated());
    let old = Profile {
        facts_version: coach_core::movefacts::PROFILE_FACTS_VERSION - 1,
        ..fresh.clone()
    };
    assert!(old.outdated());
    // 10bl: facts 5 changed only the turning point, which no profile reads: no Remake is asked
    let before = Profile {
        facts_version: coach_core::movefacts::PROFILE_FACTS_VERSION,
        ..fresh
    };
    assert!(!before.outdated());
}

#[test]
fn s10aj_21_the_shipped_default_profile_matches_the_code_and_names_nobody() {
    let p = human::default_profile().unwrap();
    assert!(!p.outdated());
    assert_eq!(
        (p.games, p.depth, p.nodes),
        (50, human::SEARCH_DEPTH, human::SEARCH_NODES)
    );
    for tier in Tier::ALL {
        let t = p.tier(tier);
        assert_eq!(t.games, 30, "{tier:?}");
        assert!(t.moves > 200, "{tier:?} {}", t.moves);
        assert!(t.think.iter().any(|s| s.common), "{tier:?}");
        assert!(t.kinds[Kind::Slip.index()] > 0, "{tier:?}");
    }
    // a file of counts: no game id, player name or position in it
    let text = include_str!("../data/human-profile.tsv");
    let data: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(
        data.iter().all(|l| !l.contains('/')),
        "no position or address"
    );
}

// ---- Remake ----

/// An engine that answers every search with a line for each legal move and counts the searches.
struct Counting {
    searched: std::sync::Mutex<Vec<(String, Limits)>>,
}

impl coach_core::ports::Engine for Counting {
    async fn analyse(
        &self,
        fen: &Fen,
        limits: Limits,
    ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
        self.searched.lock().unwrap().push((fen.0.clone(), limits));
        let mut lines: Vec<coach_core::model::EngineLine> = fen
            .legal_ucis()
            .into_iter()
            .enumerate()
            .map(|(i, uci)| coach_core::model::EngineLine {
                eval: Eval::Cp(50 - i32::try_from(i).unwrap_or(0) * 20),
                pv: vec![uci],
            })
            .collect();
        lines.truncate(usize::from(limits.multipv));
        Ok(coach_core::model::Analysis { lines })
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
        let positions = coach_core::history::replay(start, moves)?;
        self.analyse(positions.last().unwrap_or(start), limits)
            .await
    }
}

/// An analysed own game, White the user, in which Black answers with moves outside the book.
fn silly_game(id: &str, black: [&str; 3], accuracy_black: f64) -> StoredGame {
    let mut game = stored(&[Some(180_000); 6]);
    let moves = ["a2a3", black[0], "b2b3", black[1], "c2c3", black[2]];
    let mut at = start();
    game.plies = moves
        .iter()
        .enumerate()
        .map(|(i, uci)| {
            let ply = Ply {
                san: at.san_of(uci).unwrap(),
                uci: (*uci).to_owned(),
                fen_before: at.clone(),
                clock_ms: Some(180_000 - 3_000 * u32::try_from(i).unwrap()),
            };
            at = at.after_uci(uci).unwrap();
            ply
        })
        .collect();
    game.source_id = id.to_owned();
    game.played_at = time::OffsetDateTime::UNIX_EPOCH
        + time::Duration::minutes(i64::from(accuracy_black as i32));
    game
}

async fn save_analysed(store: &coach_core::fakes::FakeStore, game: &StoredGame, accuracy: f64) {
    use coach_core::ports::Store;
    let saved = store.save_game(game).await.unwrap();
    let rows: Vec<coach_core::model::PlyEval> = (0..=game.plies.len())
        .map(|i| coach_core::model::PlyEval {
            ply: u32::try_from(i).unwrap(),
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
        white_accuracy: Some(80.0),
        black_accuracy: Some(accuracy),
        white_counts: [0; 10],
        black_counts: [0; 10],
        white_has: 0,
        black_has: 0,
        rules_version: coach_core::cards::RULES_VERSION,
    };
    store.save_game_stats(saved.id, &stats).await.unwrap();
}

#[tokio::test]
async fn s10aj_18_remake_searches_only_new_positions_and_reports_progress() {
    use coach_core::fakes::FakeStore;
    use coach_core::ports::Store;
    let (store, user) = (FakeStore::default(), UserId("local".into()));
    for i in 0..50_u32 {
        save_analysed(
            &store,
            &silly_game(
                &format!("g{i}"),
                ["h7h6", "a7a6", "b7b6"],
                50.0 + f64::from(i),
            ),
            50.0 + f64::from(i),
        )
        .await;
    }
    let engine = Counting {
        searched: std::sync::Mutex::default(),
    };
    let seen = std::sync::Mutex::new(Vec::new());
    let on = |p: human::Progress| seen.lock().unwrap().push(p);
    let first = human::remake(&store, &engine, &user, 2, "2026-12-02", &on)
        .await
        .unwrap();
    // the three positions of Black's moves, each searched once however many games reach them
    assert_eq!((first.positions, first.searched), (3, 3));
    let asked = engine.searched.lock().unwrap().clone();
    assert_eq!(asked.len(), 3);
    assert!(
        asked
            .iter()
            .all(|(_, l)| l.depth == human::SEARCH_DEPTH && l.nodes == Some(human::SEARCH_NODES))
    );
    let progress = seen.lock().unwrap().clone();
    assert_eq!(
        (progress[0].total, progress[0].done),
        (3, 0),
        "first the total, nothing done"
    );
    assert_eq!(progress.last().map(|p| (p.done, p.searched)), Some((3, 3)));
    assert!(progress.windows(2).all(|w| w[0].done <= w[1].done));
    // the profile is saved for the user, in its file form
    let saved = store.human_profile(&user).await.unwrap().unwrap();
    assert_eq!(Profile::parse(&saved), Ok(first.profile.clone()));
    assert_eq!(first.profile.tier(Tier::Easy).moves, 90);
    // again: every answer is saved, nothing is searched
    let again = human::remake(&store, &engine, &user, 2, "2026-12-03", &|_| {})
        .await
        .unwrap();
    assert_eq!((again.positions, again.searched), (3, 0));
    assert_eq!(engine.searched.lock().unwrap().len(), 3);
    // a newer game with other moves: only its positions are searched
    save_analysed(
        &store,
        &silly_game("new", ["g7g6", "h7h5", "e7e6"], 99.0),
        99.0,
    )
    .await;
    let third = human::remake(&store, &engine, &user, 2, "2026-12-04", &|_| {})
        .await
        .unwrap();
    // Black's first move is answered from the position every game shares: two are new
    assert_eq!((third.positions, third.searched), (5, 2));
}

#[tokio::test]
async fn s10aj_19_under_fifty_analysed_games_there_is_no_profile_to_make() {
    use coach_core::fakes::FakeStore;
    use coach_core::ports::Store;
    let (store, user) = (FakeStore::default(), UserId("local".into()));
    for i in 0..49_u32 {
        save_analysed(
            &store,
            &silly_game(
                &format!("g{i}"),
                ["h7h6", "a7a6", "b7b6"],
                50.0 + f64::from(i),
            ),
            50.0 + f64::from(i),
        )
        .await;
    }
    let engine = Counting {
        searched: std::sync::Mutex::default(),
    };
    let error = human::remake(&store, &engine, &user, 2, "d", &|_| {})
        .await
        .unwrap_err();
    assert_eq!(error, human::HumanError::TooFew(49));
    assert_eq!(engine.searched.lock().unwrap().len(), 0);
    assert_eq!(store.human_profile(&user).await.unwrap(), None);
    // an engine that fails stops the remake with its words, and saves no profile
    for i in 49..50_u32 {
        save_analysed(
            &store,
            &silly_game(
                &format!("g{i}"),
                ["h7h6", "a7a6", "b7b6"],
                50.0 + f64::from(i),
            ),
            50.0 + f64::from(i),
        )
        .await;
    }
    struct Broken;
    impl coach_core::ports::Engine for Broken {
        async fn analyse(
            &self,
            _: &Fen,
            _: Limits,
        ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
            Err(coach_core::error::EngineError::Failed("no engine".into()))
        }
        async fn analyse_after(
            &self,
            _: &Fen,
            _: &[String],
            _: Limits,
        ) -> Result<coach_core::model::Analysis, coach_core::error::EngineError> {
            Err(coach_core::error::EngineError::Failed("no engine".into()))
        }
    }
    let error = human::remake(&store, &Broken, &user, 2, "d", &|_| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, human::HumanError::Engine(m) if m.contains("no engine")),
        "{error:?}"
    );
    assert_eq!(store.human_profile(&user).await.unwrap(), None);
}

#[tokio::test]
async fn s10aj_33_the_count_of_games_stops_at_the_number_wanted_and_agrees_with_the_games_loaded() {
    use coach_core::fakes::FakeStore;
    let (store, user) = (FakeStore::default(), UserId("local".into()));
    for i in 0..60_u32 {
        save_analysed(
            &store,
            &silly_game(
                &format!("g{i}"),
                ["h7h6", "a7a6", "b7b6"],
                50.0 + f64::from(i),
            ),
            50.0 + f64::from(i),
        )
        .await;
    }
    let all = human::load_games(&store, &user).await.unwrap().len();
    assert_eq!(all, 60);
    // it stops at the number wanted; below it, it counts exactly what the loading finds
    assert_eq!(human::count_games(&store, &user, 50).await.unwrap(), 50);
    assert_eq!(human::count_games(&store, &user, 7).await.unwrap(), 7);
    assert_eq!(human::count_games(&store, &user, 500).await.unwrap(), all);
    let empty = FakeStore::default();
    assert_eq!(human::count_games(&empty, &user, 50).await.unwrap(), 0);
}

#[test]
fn s10aj_14_a_tier_with_no_thinks_answers_at_the_floor_speed() {
    // games without clocks leave a tier with no thinks: no think is made up for it, and the
    // reply is held only by the floor (REPLY_FLOOR_MS in the desktop)
    let profile = Profile {
        clock: Some((600, 0)),
        ..Profile::default()
    };
    let mut rng = SplitMix64::new(7);
    assert_eq!(
        human::think_ms(
            &profile,
            Tier::Easy,
            Some(on_clock(600_000, 500_000)),
            &mut rng
        ),
        0
    );
    assert_eq!(human::think_ms(&profile, Tier::Easy, None, &mut rng), 0);
}

// ---- Step 10aj: tests for the mutants the checkpoint run missed ----

/// A first roll of exactly 0.0, which no chance below it can beat and an equal chance must not.
fn zero_roll() -> SplitMix64 {
    SplitMix64::new(0u64.wrapping_sub(0x9E37_79B9_7F4A_7C15))
}

#[test]
fn s10aj_mutants_the_zero_roll_is_zero() {
    assert!(zero_roll().next_f64().abs() < f64::EPSILON);
}

#[test]
fn s10aj_mutants_a_roll_equal_to_the_chance_is_not_a_book_move() {
    // no book move was ever seen at move 1: the chance is 0, and a roll of 0 does not beat it
    let t = tier(0, &[(Kind::HungPiece, 1)]);
    let j = judged(vec![
        good("e2e4"),
        bad("a2a3", Grade::Blunder, Kind::HungPiece),
    ]);
    let pick = human::pick(&t, &j, &["e2e4".to_owned()], 1, &mut zero_roll()).unwrap();
    assert_eq!(pick.why, Why::Mistake(Kind::HungPiece));
}

#[test]
fn s10aj_mutants_a_roll_equal_to_the_groups_share_is_not_a_good_move() {
    // the group never played a good move: share 0, and a roll of 0 does not beat it
    let t = tier(0, &[(Kind::HungPiece, 1)]);
    let j = judged(vec![
        good("e2e4"),
        bad("a2a3", Grade::Blunder, Kind::HungPiece),
    ]);
    let pick = human::pick(&t, &j, &[], 1, &mut zero_roll()).unwrap();
    assert_eq!(pick.why, Why::Mistake(Kind::HungPiece));
}

#[test]
fn s10aj_mutants_with_no_kind_possible_no_roll_is_spent_on_one() {
    // a tier that never made a mistake of any kind: the random inaccuracy is the next roll
    let t = tier(0, &[]);
    let j = judged(vec![
        good("e2e4"),
        bad("a2a3", Grade::Inaccuracy, Kind::Slip),
        bad("b2b3", Grade::Inaccuracy, Kind::Slip),
        bad("c2c3", Grade::Inaccuracy, Kind::Slip),
        bad("d2d3", Grade::Inaccuracy, Kind::Slip),
    ]);
    let inaccurate = ["a2a3", "b2b3", "c2c3", "d2d3"];
    for seed in 0..64 {
        let mut replay = SplitMix64::new(seed);
        let _group_roll = replay.next_f64();
        let expected = inaccurate[replay.below(inaccurate.len())];
        let pick = human::pick(&t, &j, &[], 1, &mut SplitMix64::new(seed)).unwrap();
        assert_eq!(
            (pick.uci.as_str(), pick.why),
            (expected, Why::Inaccuracy),
            "seed {seed}"
        );
    }
}

#[test]
fn s10aj_mutants_a_key_names_the_moves_only_once_a_position_has_repeated() {
    let fens = [
        START_FEN,
        "rnbqkbnr/pppppppp/8/8/8/5N2/PPPPPPPP/RNBQKB1R b KQkq - 1 1",
        "rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq - 2 2",
        "rnbqkb1r/pppppppp/5n2/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 3 2",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 4 3",
    ]
    .map(|f| Fen(f.to_owned()));
    let moves: Vec<String> = ["g1f3", "g8f6", "f3g1", "f6g8"].map(str::to_owned).into();
    let repeated = Wanted {
        positions: fens.to_vec(),
        moves: moves.clone(),
    };
    assert_eq!(
        repeated.key(),
        format!("{} after {START_FEN} moves g1f3 g8f6 f3g1 f6g8", fens[4].0)
    );
    let fresh = Wanted {
        positions: fens[..3].to_vec(),
        moves: moves[..2].to_vec(),
    };
    assert_eq!(fresh.key(), fens[2].0);
}

#[test]
fn s10aj_mutants_a_profile_names_its_day_and_the_clock_most_games_were_played_at() {
    // the newest game was a 5 minute game, the other 49 were 10 minute games
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| ProfileGame {
            clock: Some(if i == 0 { (300, 0) } else { (600, 0) }),
            ..game(f64::from(i), vec![searched(2, "e2e4", Some(0.01))])
        })
        .collect();
    let p = human::build(&games, &answers(), "2026-12-02").unwrap();
    assert_eq!(p.built, "2026-12-02");
    assert_eq!(p.clock, Some((600, 0)));
    // the 5 minute game's think is not in the common control, the others' are
    let thinks: Vec<&Think> = p.tiers.iter().flat_map(|t| &t.think).collect();
    let other: u32 = thinks.iter().filter(|t| !t.common).map(|t| t.count).sum();
    let common: u32 = thinks.iter().filter(|t| t.common).map(|t| t.count).sum();
    assert!(other >= 1, "{thinks:?}");
    assert!(common > other, "{thinks:?}");
}

#[test]
fn s10aj_mutants_games_without_a_clock_have_no_common_control() {
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| ProfileGame {
            clock: None,
            ..game(f64::from(i), vec![searched(2, "e2e4", Some(0.01))])
        })
        .collect();
    let p = human::build(&games, &answers(), "d").unwrap();
    assert_eq!(p.clock, None);
    let thinks: Vec<&Think> = p.tiers.iter().flat_map(|t| &t.think).collect();
    assert!(!thinks.is_empty());
    assert!(thinks.iter().all(|t| !t.common), "{thinks:?}");
}

/// One White ply of a position with a single legal move, as the game of the user playing Black.
fn lone_move_game() -> StoredGame {
    let fen = Fen("7k/8/8/8/8/8/6q1/K7 w - - 0 1".into());
    let mut game = stored(&[Some(180_000); 6]);
    game.my_color = Some(Color::Black);
    game.plies = vec![Ply {
        san: fen.san_of("a1b1").unwrap(),
        uci: "a1b1".to_owned(),
        fen_before: fen,
        clock_ms: Some(179_000),
    }];
    game
}

fn eval_rows(n: usize) -> Vec<coach_core::model::PlyEval> {
    (0..n)
        .map(|ply| coach_core::model::PlyEval {
            ply: u32::try_from(ply).unwrap(),
            grade: None,
            eval: Eval::Cp(20),
            best_uci: None,
            pv: Vec::new(),
            second_best_uci: None,
            second: None,
            depth: 16,
            label: None,
            with_history: false,
        })
        .collect()
}

#[test]
fn s10aj_mutants_a_position_with_one_legal_move_is_not_searched() {
    let game = lone_move_game();
    let found = human::profile_game(&game, &eval_rows(2), 50.0).unwrap();
    assert_eq!(found.moves.len(), 1);
    assert!(!found.moves[0].book);
    assert_eq!(found.moves[0].search, None);
}

#[test]
fn s10aj_mutants_a_game_that_is_not_an_own_analysed_game_is_not_a_profile_game() {
    let own = stored(&[Some(180_000); 6]);
    assert!(human::profile_game(&own, &eval_rows(7), 50.0).is_some());
    // a study game, alone
    let mut study = own.clone();
    study.details.origin = Origin::Study;
    assert_eq!(human::profile_game(&study, &eval_rows(7), 50.0), None);
    // no moves, alone (one eval of the start)
    let mut empty = own.clone();
    empty.plies.clear();
    assert_eq!(human::profile_game(&empty, &eval_rows(1), 50.0), None);
    // an eval missing, alone
    assert_eq!(human::profile_game(&own, &eval_rows(6), 50.0), None);
    assert_eq!(human::profile_game(&own, &eval_rows(8), 50.0), None);
    // no side
    let mut nobody = own;
    nobody.my_color = None;
    assert_eq!(human::profile_game(&nobody, &eval_rows(7), 50.0), None);
}

#[test]
fn s10aj_mutants_a_game_without_a_base_time_has_no_clock() {
    let mut game = stored(&[Some(180_000); 6]);
    game.time_control = TimeControl::Clock {
        base_secs: 0,
        increment_secs: 5,
    };
    let found = human::profile_game(&game, &eval_rows(7), 50.0).unwrap();
    assert_eq!(found.clock, None);
    game.time_control = TimeControl::Clock {
        base_secs: 1,
        increment_secs: 0,
    };
    let found = human::profile_game(&game, &eval_rows(7), 50.0).unwrap();
    assert_eq!(found.clock, Some((1, 0)));
}

#[test]
fn s10aj_mutants_a_profile_without_a_clock_is_written_and_read_back() {
    let games: Vec<ProfileGame> = (0..50)
        .map(|i| ProfileGame {
            clock: None,
            ..game(f64::from(i), vec![searched(2, "e2e4", Some(0.01))])
        })
        .collect();
    let p = human::build(&games, &answers(), "d").unwrap();
    assert_eq!(p.clock, None);
    let text = p.write();
    assert!(text.contains("clock\t-\t-"), "{text}");
    assert_eq!(Profile::parse(&text), Ok(p));
}

#[test]
fn s10aj_mutants_the_share_of_weak_moves_is_weak_over_all_the_moves_of_a_tier() {
    use coach_core::human::check::non_good_shares;
    // Easy never plays a good move when it has a choice, Mid and Best always do
    let mut profile = Profile::default();
    profile.tiers[Tier::Easy.index()] = tier(0, &[(Kind::Slip, 1)]);
    profile.tiers[Tier::Mid.index()] = tier(100, &[]);
    profile.tiers[Tier::Best.index()] = tier(100, &[]);
    let listed = [("e2e4", 34), ("d2d4", 18), ("a2a3", -2), ("f2f3", -61)];
    // a position with a choice, and one with a single legal move (always the only move)
    let lone = Fen("7k/8/8/8/8/8/6q1/K7 w - - 0 1".into());
    let lone_line = MapLine {
        eval: Eval::Cp(0),
        pv: vec!["a1b1".to_owned()],
        uci: "a1b1".to_owned(),
    };
    let positions = vec![
        (start(), lines(&start(), &listed, -300)),
        (lone, vec![lone_line]),
    ];
    let shares = non_good_shares(&profile, &positions);
    assert!(
        (shares[Tier::Easy.index()] - 0.5).abs() < 1e-9,
        "{shares:?}"
    );
    assert!(shares[Tier::Mid.index()].abs() < 1e-9, "{shares:?}");
    assert!(shares[Tier::Best.index()].abs() < 1e-9, "{shares:?}");
    // no position: nothing was counted, no share
    assert_eq!(non_good_shares(&profile, &[]), [0.0; 3]);
}
