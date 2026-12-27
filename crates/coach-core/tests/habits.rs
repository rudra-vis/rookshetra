//! Step 10ay: the habit score and the two drops tags.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::human2::habits::{self, BANDS, Band, HabitError};
use coach_core::human2::pick1::Before;
use coach_core::model::Fen;

const GOLDEN: &str = include_str!("../data/habits/golden-habits.tsv");

/// The golden positions: the study's score of every legal move, the best of each turn 0.
/// One golden position: its name, the position, the moves before, and each legal move's score.
type Golden = (String, Fen, Before, Vec<(String, f64)>);

fn golden() -> Vec<Golden> {
    GOLDEN
        .lines()
        .skip(1)
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let before = match (f[2], f[3]) {
                ("-", _) => Before::default(),
                (prev, their) => Before {
                    prev: Some((Fen(prev.to_owned()), their.to_owned())),
                    own: (f[4] != "-").then(|| f[4].to_owned()),
                    own_weak: false,
                },
            };
            let wanted = f[5]
                .split(' ')
                .map(|w| {
                    let (uci, v) = w.split_once(':').unwrap();
                    (uci.to_owned(), v.parse().unwrap())
                })
                .collect();
            (f[0].to_owned(), Fen(f[1].to_owned()), before, wanted)
        })
        .collect()
}

#[test]
fn s10ay_5_every_golden_position_scores_as_the_study_scored_it() {
    let (mut positions, mut moves, mut worst) = (0, 0, 0.0_f64);
    for (band, fen, before, wanted) in golden() {
        let scores = habits::cached(&band)
            .unwrap()
            .scores(&fen, &before)
            .unwrap();
        assert_eq!(scores.len(), wanted.len(), "{band} {}", fen.0);
        for (uci, want) in &wanted {
            let (_, got) = scores.iter().find(|s| s.0 == *uci).unwrap();
            let gap = (got - want).abs();
            assert!(gap < 1e-4, "{band} {} {uci}: {got} against {want}", fen.0);
            worst = worst.max(gap);
            moves += 1;
        }
        positions += 1;
    }
    assert_eq!((positions, moves), (128, 4167));
    assert!(worst < 1e-4, "{worst}");
}

#[test]
fn s10ay_5_golden_covers_all_six_bands() {
    let found: std::collections::BTreeSet<String> = golden().into_iter().map(|g| g.0).collect();
    assert_eq!(found.len(), BANDS.len(), "{found:?}");
}

#[test]
fn s10ay_3_the_six_files_read_and_say_what_the_readme_says() {
    let games = [19_771, 109_541, 157_518, 163_675, 113_318, 20_068];
    for (name, games) in BANDS.iter().zip(games) {
        let band = Band::load(name).unwrap();
        assert_eq!((band.name.as_str(), band.games), (*name, games));
    }
}

#[test]
fn s10ay_4_a_damaged_file_is_an_error_not_a_panic() {
    let bytes = include_bytes!("../data/habits/habits-600-700.bin");
    // cut short, at every kind of place
    for cut in [0, 7, 8, 20, 100, 5_000, bytes.len() / 2, bytes.len() - 1] {
        assert!(Band::read(&bytes[..cut]).is_err(), "cut at {cut}");
    }
    // another first line
    let mut wrong = bytes.to_vec();
    wrong[0] = b'X';
    assert_eq!(Band::read(&wrong), Err(HabitError::Header));
    // leftover bytes
    let mut more = bytes.to_vec();
    more.extend_from_slice(&[1, 2, 3]);
    assert_eq!(Band::read(&more), Err(HabitError::Left(3)));
    // a name that is not text, a number of weights that is not 2,665
    let mut name = bytes.to_vec();
    name[24] = 0xff;
    assert_eq!(Band::read(&name), Err(HabitError::Name));
    let mut count = bytes.to_vec();
    count[31] = 9;
    assert!(
        matches!(Band::read(&count), Err(HabitError::Weights(_))),
        "{:?}",
        Band::read(&count)
    );
    // a band that does not exist
    assert_eq!(
        Band::load("1-2").unwrap_err(),
        HabitError::Unknown("1-2".into())
    );
}

#[test]
fn s10ay_5_one_changed_weight_fails_the_golden_check() {
    // the check bites: the same file with the weight of the habits' own rate changed scores differently
    let mut bytes = include_bytes!("../data/habits/habits-600-700.bin").to_vec();
    let band = Band::read(&bytes).unwrap();
    // 8 + 4 + 8 + 4 + 7 (the name) + 4 = 35 bytes of head, then the 2,665 weights; the number
    // 2,391 is the weight of how usual the piece-from-to is
    let at = 35 + 8 * 2_391;
    let mut whole = [0_u8; 8];
    whole.copy_from_slice(&bytes[at..at + 8]);
    let changed = f64::from_le_bytes(whole) + 1.0;
    bytes[at..at + 8].copy_from_slice(&changed.to_le_bytes());
    let broken = Band::read(&bytes).unwrap();
    assert_ne!(broken, band);
    let (_, fen, before, wanted) = golden().into_iter().next().unwrap();
    let scores = broken.scores(&fen, &before).unwrap();
    let off = wanted
        .iter()
        .any(|(u, w)| (scores.iter().find(|s| s.0 == *u).unwrap().1 - w).abs() > 1e-4);
    assert!(
        off,
        "one weight changed and the golden scores did not notice"
    );
}

// ---------------------------------------------------------------- the drops tags

use coach_core::human2;
use coach_core::model::{Eval, MapLine};

/// A searched turn where every legal move has a line of its own move only, except `lines`.
fn turn_with(fen: &str, lines: &[&[&str]]) -> human2::Turn {
    let fen = Fen(fen.to_owned());
    let found: Vec<MapLine> = fen
        .legal_ucis()
        .into_iter()
        .map(|uci| {
            let pv: Vec<String> = lines
                .iter()
                .find(|l| l[0] == uci)
                .map_or(vec![uci.clone()], |l| {
                    l.iter().map(|m| (*m).to_owned()).collect()
                });
            MapLine {
                eval: Eval::Cp(0),
                pv,
                uci,
            }
        })
        .collect();
    human2::turn(&fen, &found).unwrap()
}

/// `(drops_3, drops_5)` of the move whose line is `line`, the first of it.
fn drops_of(fen: &str, line: &[&str]) -> (bool, bool) {
    let turn = turn_with(fen, &[line]);
    let m = turn.moves.iter().find(|m| m.uci == line[0]).unwrap();
    (m.drops_3, m.drops_5)
}

const KNIGHT: &str = "4k3/8/8/3p4/8/2N5/8/4K3 w - - 0 1";

#[test]
fn s10ay_1_a_knight_lost_and_not_won_back_drops_3_but_not_5() {
    assert_eq!(
        drops_of(KNIGHT, &["c3e4", "d5e4", "e1e2", "e8e7"]),
        (true, false)
    );
}

#[test]
fn s10ay_1_a_queen_lost_and_won_back_drops_nothing() {
    let fen = "4k3/1q6/4p3/3p4/8/2N5/8/3QK3 w - - 0 1";
    // Qxd5 (+1), Qxd5 (-9), Nxd5 (+9), exd5 (-3): down 8 after two halfmoves, down 2 after four
    assert_eq!(
        drops_of(fen, &["d1d5", "b7d5", "c3d5", "e6d5"]),
        (false, false)
    );
}

#[test]
fn s10ay_1_an_even_trade_drops_nothing() {
    let fen = "3rk3/8/8/8/8/8/8/3RK3 w - - 0 1";
    assert_eq!(
        drops_of(fen, &["d1d8", "e8d8", "e1e2", "d8d7"]),
        (false, false)
    );
}

#[test]
fn s10ay_1_a_promotion_counts_as_the_new_piece() {
    // Black queens on a1: Black is up 8 whatever White plays, so White's move drops 5 and 3
    let fen = "4k3/8/8/8/8/2N5/p7/4K3 w - - 0 1";
    assert_eq!(
        drops_of(fen, &["c3b5", "a2a1q", "e1d2", "e8d7"]),
        (true, true)
    );
    // and the mover's own promotion is a gain, not a drop
    let own = "4k3/P7/8/8/8/8/8/4K3 w - - 0 1";
    assert_eq!(
        drops_of(own, &["a7a8q", "e8d7", "e1e2", "d7c7"]),
        (false, false)
    );
}

#[test]
fn s10ay_1_a_line_keeps_its_last_value_when_it_is_short() {
    // one move: nothing to lose yet
    assert_eq!(drops_of(KNIGHT, &["c3d5"]), (false, false));
    // two moves, the second takes the knight: the fourth halfmove is the second's value again
    assert_eq!(drops_of(KNIGHT, &["c3e4", "d5e4"]), (true, false));
}

#[test]
fn s10ay_1_a_queen_lost_for_nothing_drops_5_too() {
    let fen = "3rk3/8/8/3p4/8/8/8/3QK3 w - - 0 1";
    assert_eq!(
        drops_of(fen, &["d1d5", "d8d5", "e1e2", "e8e7"]),
        (true, true)
    );
}

#[test]
fn s10ay_1_the_same_position_with_the_colours_swapped_gives_the_same_tags() {
    let mirrored = "4k3/8/2n5/8/3P4/8/8/4K3 b - - 0 1";
    assert_eq!(
        drops_of(mirrored, &["c6e5", "d4e5", "e8e7", "e1e2"]),
        drops_of(KNIGHT, &["c3e4", "d5e4", "e1e2", "e8e7"])
    );
}

#[test]
fn s10ay_1_the_other_moves_keep_to_their_own_line() {
    let turn = turn_with(KNIGHT, &[&["c3e4", "d5e4", "e1e2", "e8e7"]]);
    let mut others = turn.moves.iter().filter(|m| m.uci != "c3e4");
    assert!(others.clone().count() > 5 && others.all(|m| !m.drops_3 && !m.drops_5));
}

// ---------------------------------------------------------------- the band, the file, the draw

use coach_core::book;
use coach_core::grades::Grade;
use coach_core::human::Tier;
use coach_core::human2::{Faced, Profile2, pick1};
use coach_core::levels::SplitMix64;
use coach_core::model::START_FEN;

/// A made-up set of turns: the golden positions of one band, the move played the band's favourite.
fn made_up(band: &str) -> Vec<Faced> {
    golden()
        .into_iter()
        .filter(|g| g.0 == band)
        .map(|(_, fen, before, wanted)| {
            let turn = turn_with(&fen.0, &[]);
            let favourite = wanted.iter().find(|w| w.1 == 0.0).unwrap();
            let played = turn
                .moves
                .iter()
                .position(|m| m.uci == favourite.0)
                .unwrap();
            Faced {
                fen,
                before,
                turn,
                played,
            }
        })
        .collect()
}

/// "1 in N" of one band on the turns, scored here move by move.
fn one_in(name: &str, turns: &[Faced]) -> f64 {
    let band = Band::load(name).unwrap();
    let mut log = 0.0;
    for f in turns {
        let scores = band.scores(&f.fen, &f.before).unwrap();
        let played = &f.turn.moves[f.played].uci;
        let own = scores.iter().find(|s| s.0 == *played).unwrap().1;
        log += own - scores.iter().map(|s| s.1.exp()).sum::<f64>().ln();
    }
    (-log / turns.len() as f64).exp()
}

#[test]
fn s10ay_6_the_band_chosen_is_the_best_of_the_six_scored_one_by_one() {
    for name in ["600-700", "2350-2450"] {
        let turns = made_up(name);
        assert!(turns.len() >= 3, "{name}: {}", turns.len());
        let refs: Vec<&Faced> = turns.iter().collect();
        let fits = habits::rank(&refs).unwrap();
        assert_eq!(fits.len(), 6);
        for fit in &fits {
            let by_hand = one_in(fit.band, &turns);
            assert!(
                (fit.one_in - by_hand).abs() < 1e-9,
                "{name} {}: {} {by_hand}",
                fit.band,
                fit.one_in
            );
        }
        let best = fits
            .iter()
            .min_by(|a, b| a.one_in.total_cmp(&b.one_in))
            .unwrap();
        assert_eq!(habits::choose(&refs).unwrap(), best.band);
        // a band's own favourite moves are its first choice every time
        let own = fits.iter().find(|f| f.band == name).unwrap();
        assert_eq!(own.first, 1.0, "{name}: {fits:?}");
    }
}

fn shipped() -> &'static Profile2 {
    human2::default_profile().unwrap()
}

/// The shipped profile as the file of format 4 and 3 an earlier build saved.
fn older(format: u32) -> String {
    let file = shipped().write();
    let keep = |l: &&str| {
        let habit = l.starts_with("weight\t") && l.contains("\tone-pick-habits\t");
        let any = l.starts_with("weight\t");
        !l.starts_with("band\t") && !habit && (format == 4 || !any)
    };
    let body: Vec<&str> = file.lines().filter(keep).collect();
    body.join("\n")
        .replacen("profile2\t5", &format!("profile2\t{format}"), 1)
        + "\n"
}

#[test]
fn s10ay_7_format_5_round_trips_and_holds_a_band_and_43_weights_a_level() {
    let file = shipped().write();
    assert_eq!(Profile2::parse(&file).as_ref(), Ok(shipped()));
    assert!(file.contains("\nprofile2\t5\n") && file.contains("\nband\t600-700\n"));
    assert_eq!(
        file.lines()
            .filter(|l| l.contains("\tone-pick-habits\t"))
            .count(),
        3 * 43
    );
    assert_eq!(shipped().band.as_deref(), Some("600-700"));
    for tier in Tier::ALL {
        let w = shipped().level(tier).weights.as_ref().unwrap();
        assert_eq!((w.one.len(), w.control.len(), w.habits.len()), (31, 40, 43));
    }
}

#[test]
fn s10ay_7_formats_3_and_4_are_still_read_and_have_no_band() {
    let four = Profile2::parse(&older(4)).unwrap();
    assert_eq!(four.band, None);
    assert!(
        four.levels
            .iter()
            .all(|l| l.weights.as_ref().unwrap().habits.is_empty())
    );
    assert!(!pick1::has_habits(&four));
    let three = Profile2::parse(&older(3)).unwrap();
    assert!(three.levels.iter().all(|l| l.weights.is_none()));
    // and writing them back gives the format they were
    assert!(four.write().contains("\nprofile2\t4\n") && three.write().contains("\nprofile2\t3\n"));
}

#[test]
fn s10ay_7_a_file_with_a_missing_or_unreadable_part_is_refused() {
    let file = shipped().write();
    // no band line, an unknown band, a band line twice
    assert!(Profile2::parse(&file.replacen("band\t600-700\n", "", 1)).is_err());
    assert!(Profile2::parse(&file.replacen("band\t600-700", "band\t1-2", 1)).is_err());
    assert!(
        Profile2::parse(&file.replacen("band\t600-700\n", "band\t600-700\nband\t600-700\n", 1))
            .is_err()
    );
    // a weight line gone, a weight that is not a number, a tag of the wrong picker
    let first = file
        .lines()
        .find(|l| l.contains("\tone-pick-habits\t"))
        .unwrap();
    assert!(Profile2::parse(&file.replacen(&format!("{first}\n"), "", 1)).is_err());
    let (head, _) = first.rsplit_once('\t').unwrap();
    assert!(Profile2::parse(&file.replacen(first, &format!("{head}\tnot-a-number"), 1)).is_err());
    assert!(
        Profile2::parse(&file.replacen(first, &first.replace("one-pick-habits", "one-pick"), 1))
            .is_err()
    );
    // the bot without the finishing part has no weights of its own
    let own = first.replace("one-pick-habits", "one-pick-habits-plain");
    assert!(Profile2::parse(&file.replacen(first, &own, 1)).is_err());
    assert!(!file.contains("one-pick-habits-plain"));
    // a habit weight in a format 4 file
    assert!(Profile2::parse(&file.replacen("profile2\t5", "profile2\t4", 1)).is_err());
}

#[test]
fn s10ay_8_a_profile_without_habits_plays_with_the_shipped_weights_and_band_together() {
    for format in [4, 3] {
        let old = Profile2::parse(&older(format)).unwrap();
        for tier in Tier::ALL {
            let (weights, band) = pick1::habit_weights(&old, tier).unwrap();
            assert!(std::ptr::eq(
                weights,
                shipped().level(tier).weights.as_ref().unwrap()
            ));
            assert_eq!(band, "600-700");
        }
    }
    // a profile with its own band and weights uses those, never a mix
    let (weights, band) = pick1::habit_weights(shipped(), Tier::Mid).unwrap();
    assert!(std::ptr::eq(
        weights,
        shipped().level(Tier::Mid).weights.as_ref().unwrap()
    ));
    assert_eq!(band, shipped().band.as_deref().unwrap());
    // One pick and One pick + control keep reading their own weights of an old profile
    let old = Profile2::parse(&older(4)).unwrap();
    assert!(std::ptr::eq(
        pick1::weights(&old, Tier::Easy).unwrap(),
        old.level(Tier::Easy).weights.as_ref().unwrap()
    ));
}

#[test]
fn s10ay_2_one_pick_control_is_still_40_wide_with_the_weights_it_had() {
    assert_eq!(pick1::Picker::One.width(), 31);
    assert_eq!(pick1::Picker::Control.width(), 40);
    assert_eq!(pick1::Picker::Habits.width(), 43);
    assert_eq!(pick1::TAGS.len(), 40);
    let names: Vec<&str> = pick1::tag_names().skip(40).collect();
    assert_eq!(names, ["drops_3", "drops_5", "habit"]);
    // a row of the control picker is 40 wide, of the habits picker 43
    let fen = Fen(START_FEN.to_owned());
    let turn = turn_with(START_FEN, &[]);
    let control = pick1::tags(pick1::Picker::Control, &fen, &turn, &Before::default()).unwrap();
    assert!(control.iter().all(|r| r.len() == 40));
    assert!(pick1::tags(pick1::Picker::Habits, &fen, &turn, &Before::default()).is_none());
    let band = habits::cached("600-700").unwrap();
    let habits = pick1::Picker::Habits;
    let both = pick1::habit_tags(habits, &fen, &turn, &Before::default(), band).unwrap();
    assert!(both.iter().all(|r| r.len() == 43));
    // the first 40 numbers are the same whichever picker asks
    for (a, b) in control.iter().zip(&both) {
        assert_eq!(a[..], b[..40]);
    }
    // the habit score is 0 for the band's favourite and below it for the rest
    assert!(both.iter().any(|r| r[42] == 0.0) && both.iter().all(|r| r[42] <= 0.0));
}

/// The start position as an engine sees it: the usual first moves a little ahead, the odd ones
/// behind, so the grades and the mistakes are those of a real search.
fn start_turn() -> human2::Turn {
    let fen = Fen(START_FEN.to_owned());
    let score = |uci: &str| match uci {
        "e2e4" | "d2d4" => 35,
        "g1f3" => 30,
        "c2c4" => 25,
        "b1c3" | "e2e3" | "g2g3" | "b2b3" => 10,
        "a2a3" | "b1a3" | "g1h3" | "c2c3" | "d2d3" => 0,
        "h2h3" | "a2a4" | "b2b4" => -20,
        "f2f3" | "h2h4" | "g2g4" | "f2f4" => -60,
        _ => -10,
    };
    let lines: Vec<MapLine> = fen
        .legal_ucis()
        .into_iter()
        .map(|uci| MapLine {
            eval: Eval::Cp(score(&uci)),
            pv: vec![uci.clone()],
            uci,
        })
        .collect();
    human2::turn(&fen, &lines).unwrap()
}

fn first_move(profile: &Profile2, tier: Tier, picker: pick1::Picker, seed: u64) -> human2::Pick {
    let fen = Fen(START_FEN.to_owned());
    let moves = book::book_moves(&fen, &[], &[]);
    human2::pick_drawn(
        profile,
        tier,
        picker,
        &fen,
        &Before::default(),
        &start_turn(),
        &moves,
        &mut SplitMix64::new(seed),
    )
    .unwrap()
    .unwrap()
}

#[test]
fn s10ay_12_as_white_the_new_bot_opens_1_e4_about_as_often_as_players_do_and_never_1_g4() {
    for tier in Tier::ALL {
        let (mut e4, mut g4) = (0, 0);
        for seed in 0..3_000 {
            let pick = first_move(shipped(), tier, pick1::Picker::Habits, seed);
            e4 += usize::from(pick.uci == "e2e4");
            g4 += usize::from(pick.uci == "g2g4");
        }
        let share = e4 as f64 / 30.0;
        assert!(
            (54.0..=62.0).contains(&share),
            "{tier:?}: 1.e4 in {share:.1}%"
        );
        assert_eq!(g4, 0, "{tier:?}: 1.g4 played");
    }
}

#[test]
fn s10ay_12_the_book_chance_is_the_levels_for_both_bots_and_a_failed_draw_plays_the_normal_one() {
    let fen = Fen(START_FEN.to_owned());
    // one book move, a good one: the seeds that take the book branch are the same for both bots
    let why = |picker, seed| {
        human2::pick_drawn(
            shipped(),
            Tier::Easy,
            picker,
            &fen,
            &Before::default(),
            &start_turn(),
            &["e2e4".to_owned()],
            &mut SplitMix64::new(seed),
        )
        .unwrap()
        .unwrap()
        .why
    };
    let book_seeds = |picker| -> Vec<u64> {
        (0..400)
            .filter(|s| why(picker, *s) == human2::Why::Book)
            .collect()
    };
    let (control, habits) = (
        book_seeds(pick1::Picker::Control),
        book_seeds(pick1::Picker::Habits),
    );
    assert!(!control.is_empty());
    assert_eq!(control, habits);
    // a book move that is a mistake is not played as a book move: the normal draw plays instead
    let mut slip = start_turn();
    slip.moves
        .iter_mut()
        .find(|m| m.uci == "g2g4")
        .unwrap()
        .option = Some(human2::Opt {
        kind: human2::OptKind::SlipWorse,
        piece: human2::Piece::Pawn,
        stage: 0,
    });
    slip.moves
        .iter_mut()
        .find(|m| m.uci == "g2g4")
        .unwrap()
        .grade = Grade::Mistake;
    for seed in 0..200 {
        let pick = human2::pick_drawn(
            shipped(),
            Tier::Easy,
            pick1::Picker::Habits,
            &fen,
            &Before::default(),
            &slip,
            &["g2g4".to_owned()],
            &mut SplitMix64::new(seed),
        )
        .unwrap()
        .unwrap();
        assert_ne!(pick.why, human2::Why::Book, "seed {seed}");
    }
}
