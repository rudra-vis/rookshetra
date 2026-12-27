//! Step 10s: the Progress page built from made-up games whose numbers are known.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::screens::{Dashboard, ProgressPage, PuzzleFacts, progress_page, puzzle_list};
use coach_core::model::{
    Color, Eval, Fen, GameId, GameResult, Page, Puzzle, PuzzleId, PuzzleKind, ReviewItem,
    TimeControl,
};
use coach_core::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
use coach_core::profile::{ProfileGame, ProfileMove};
use std::collections::BTreeMap;
use time::{Date, Month};

fn facts(reason: Option<MistakeReason>) -> MoveFacts {
    MoveFacts {
        ply: 0,
        piece: Piece::Pawn,
        kinds: MoveKinds::default(),
        phase: Phase::Middlegame,
        clock_share: None,
        gap: None,
        difficulty: 2,
        only_move: false,
        reason,
        turning_point: false,
        themes: 0,
    }
}

fn game(i: i64, reasons: &[(MistakeReason, usize)]) -> ProfileGame {
    let mut moves = Vec::new();
    for (reason, n) in reasons {
        for _ in 0..*n {
            moves.push(ProfileMove {
                ply: 0,
                san: "e4".into(),
                grade: None,
                facts: facts(Some(*reason)),
                chance_before: 60.0,
                chance_after: 50.0,
            });
        }
    }
    while moves.len() < 100 {
        moves.push(ProfileMove {
            ply: 0,
            san: "e4".into(),
            grade: None,
            facts: facts(None),
            chance_before: 60.0,
            chance_after: 59.0,
        });
    }
    ProfileGame {
        opponent: String::new(),
        id: GameId(i),
        played_at: Date::from_calendar_date(2026, Month::January, 1)
            .unwrap()
            .with_hms(12, 0, 0)
            .unwrap()
            .assume_utc()
            + time::Duration::days(i),
        color: Color::White,
        result: GameResult::WhiteWins,
        time_control: TimeControl::Unknown,
        speed: coach_core::details::Speed::Unknown,
        rating: None,
        family: None,
        accuracy: Some(70.0),
        moves,
    }
}

fn numbers() -> Dashboard {
    Dashboard {
        games_total: 130,
        games_analysed: 130,
        mistakes_per_game: vec![],
        puzzle_accuracy: Some(62.0),
        puzzles_tried: 140,
        reviews_due: 3,
        weakest_opening: None,
    }
}

/// 130 games: the oldest 30 have 12 hung pieces each, the newest 100 have 4 silly moves, 3 ignored
/// threats and 2 hung pieces each.
fn games() -> Vec<ProfileGame> {
    (0..130)
        .map(|i| {
            if i < 30 {
                game(i, &[(MistakeReason::HungPiece, 12)])
            } else {
                game(
                    i,
                    &[
                        (MistakeReason::Silly, 4),
                        (MistakeReason::IgnoredThreat, 3),
                        (MistakeReason::HungPiece, 2),
                    ],
                )
            }
        })
        .collect()
}

fn puzzles() -> BTreeMap<String, u32> {
    [
        ("reason:silly", 3),
        ("reason:ignored_threat", 32),
        ("reason:hung_piece", 16),
        ("reason:missed_win", 169),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_owned(), n))
    .collect()
}

fn page(all: bool) -> ProgressPage {
    progress_page(&games(), all, &puzzles(), numbers(), 20, None)
}

/// S10s-1: the top card names silly moves, has only Show me, says why, and names the next group
/// with puzzles under it.
#[test]
fn s10s_1_the_top_card_has_show_me_and_names_the_next_group_with_puzzles() {
    let p = page(false);
    assert_eq!(p.window, "last100");
    let top = p.top.expect("a top weakness");
    assert_eq!(top.key, "reason:silly");
    assert_eq!(top.label, "Silly move");
    assert!(
        top.sentence
            .starts_with("Your biggest weakness lately: silly moves")
    );
    assert_eq!(top.show_me, "silly");
    assert!(
        top.train.is_none(),
        "3 puzzles are too few: {:?}",
        top.train
    );
    assert_eq!(
        top.few_puzzles.as_deref(),
        Some("Few puzzles of this kind yet: look at the moments instead.")
    );
    let now = top.train_now.expect("the next group with puzzles");
    assert_eq!(now.key, "reason:ignored_threat");
    assert_eq!(now.sentence, "To train now: Ignored a threat (32 puzzles)");
    assert_eq!(now.train.to, "/puzzles?group=reason:ignored_threat");
}

/// S10s-2: over all games the hung pieces come first, with Train this and their puzzle count.
#[test]
fn s10s_2_all_games_puts_hung_pieces_first_with_train_this() {
    let p = page(true);
    assert_eq!(p.window, "all");
    let top = p.top.expect("a top weakness");
    assert_eq!(top.key, "reason:hung_piece");
    assert_eq!(top.label, "Hung a piece");
    let train = top.train.expect("16 puzzles are enough");
    assert_eq!((train.kind.as_str(), train.puzzles), ("own", 16));
    assert_eq!(train.label, "Train this (16 puzzles)");
    assert_eq!(train.to, "/puzzles?group=reason:hung_piece");
    assert!(top.few_puzzles.is_none() && top.train_now.is_none());
}

/// The bars do not depend on the switch, and the trend does not either.
#[test]
fn the_bars_and_the_trend_do_not_depend_on_the_switch() {
    let (a, b) = (page(false), page(true));
    assert_eq!(a.bars, b.bars);
    assert_eq!(
        a.chart.as_ref().map(|c| c.comparable),
        b.chart.as_ref().map(|c| c.comparable)
    );
    assert_eq!(a.numbers, b.numbers);
    assert!(a.bars_note.is_none());
    // the newest 20 games against the 20 before are identical (silly 4 a game), so nothing moved
    let silly = a.bars.iter().find(|b| b.key == "reason:silly").unwrap();
    assert_eq!((silly.recent_hits, silly.recent_base), (80, 2000));
    assert_eq!((silly.before_hits, silly.before_base), (80, 2000));
    assert_eq!(silly.trend, "same");
    assert_eq!(
        silly.sentence,
        "Silly move: 4.0% lately (80 of 2,000), 4.0% before (80 of 2,000). About the same."
    );
    // the bars carry the group's Show me words and what they find, and Train this by the same rule
    assert_eq!(silly.show_me, "silly");
    assert!(silly.train.is_none());
    let missed_win = a
        .bars
        .iter()
        .find(|b| b.key == "reason:missed_win")
        .unwrap();
    assert_eq!(missed_win.train.as_ref().map(|t| t.puzzles), Some(169));
    // the old numbers are passed through as they were
    assert_eq!(a.numbers, numbers());
}

/// Fewer than 40 games: no bars, and the page says why.
#[test]
fn too_few_games_for_two_piles_say_so() {
    let few: Vec<ProfileGame> = games().into_iter().skip(100).collect();
    let p = progress_page(&few, false, &BTreeMap::new(), numbers(), 20, None);
    assert!(p.bars.is_empty());
    assert_eq!(
        p.bars_note.as_deref(),
        Some(
            "The bars compare your last 20 games with the 20 before: 30 analysed so far, 10 more needed."
        )
    );
    // no games at all: no top weakness, a sentence that says so
    let none = progress_page(&[], false, &BTreeMap::new(), numbers(), 20, None);
    assert!(none.top.is_none());
    assert!(
        none.headline.starts_with("Too few games"),
        "{}",
        none.headline
    );
}

/// S10s-6: what a Show me button opens finds the count the page shows beside it, for every group.
#[test]
fn s10s_6_show_me_finds_the_count_the_page_shows() {
    use coach_core::moments::{parse, search};
    let rows = games();
    let p = page(true);
    let mut checked = 0;
    let lines = p
        .bars
        .iter()
        .map(|b| (&b.key, &b.show_me, b.show_count, &b.show_unit))
        .chain(
            p.game_groups
                .iter()
                .map(|g| (&g.key, &g.show_me, g.show_count, &g.show_unit)),
        );
    for (key, words, count, unit) in lines {
        if words.is_empty() {
            continue;
        }
        let found = search(
            &rows,
            &parse(words),
            Page {
                offset: 0,
                limit: 1,
            },
        );
        let got = if unit == "games" {
            found.games
        } else {
            found.total
        };
        assert_eq!(got, count, "{key}: {words:?}");
        checked += 1;
    }
    assert!(checked >= 30, "{checked}");
    // every group of the page that can be shown has words
    assert!(
        p.bars
            .iter()
            .filter(|b| b.key != "weak:all")
            .all(|b| !b.show_me.is_empty())
    );
}

/// S10s-5: the hub's group filter. Every puzzle lists the groups its move falls in, by the same rule
/// the page counts with, and the hub gets one chip for each group with at least one puzzle.
#[test]
fn s10s_5_the_hub_lists_the_groups_of_each_puzzle_and_one_chip_per_group() {
    let today = Date::from_calendar_date(2026, Month::December, 10).unwrap();
    let puzzle = |id: i64, ply: u32| {
        let p = Puzzle {
            id: PuzzleId(id),
            kind: PuzzleKind::Mistake,
            game: GameId(1),
            ply,
            fen: Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into()),
            best_uci: "e2e4".into(),
            line: vec![],
            best_eval: Eval::Cp(20),
        };
        let item = ReviewItem::new(GameId(1), ply, today);
        (p, item)
    };
    let list = [puzzle(1, 4), puzzle(2, 6), puzzle(3, 8)];
    let mut silly = facts(Some(MistakeReason::Silly));
    silly.phase = Phase::Endgame;
    let hung = facts(Some(MistakeReason::HungPiece));
    let facts_of = |id: i64, f: &MoveFacts| {
        (
            id,
            PuzzleFacts {
                themes: f.themes,
                phase: Some(f.phase),
                family: None,
                groups: coach_core::progress::groups_of(f),
                ..PuzzleFacts::default()
            },
        )
    };
    let facts: std::collections::HashMap<i64, PuzzleFacts> =
        [facts_of(1, &silly), facts_of(2, &hung), facts_of(3, &hung)]
            .into_iter()
            .collect();
    let hub = puzzle_list(&list, today, 0, 0, &facts);
    let one = hub.puzzles.iter().find(|p| p.id == 1).unwrap();
    assert!(one.groups.contains(&"reason:silly".to_owned()));
    assert!(one.groups.contains(&"phase:endgame".to_owned()));
    assert!(!one.groups.contains(&"reason:hung_piece".to_owned()));
    let chip = |key: &str| {
        hub.filters
            .groups
            .iter()
            .find(|c| c.key == key)
            .map(|c| c.count)
    };
    assert_eq!(chip("reason:hung_piece"), Some(2));
    assert_eq!(chip("reason:silly"), Some(1));
    assert_eq!(chip("phase:endgame"), Some(1));
    assert_eq!(chip("phase:middlegame"), Some(2));
    // a group nobody has a puzzle in has no chip, and "all weak moves" is never a chip
    assert_eq!(chip("reason:missed_mate"), None);
    assert_eq!(chip("weak:all"), None);
    // the biggest group comes first
    assert_eq!(hub.filters.groups.first().map(|c| c.count), Some(3));
}

/// S10ax-33: the four answers of the new Progress page come with the page.
#[test]
fn s10ax_33_the_page_carries_the_four_answers() {
    let p = page(false);
    // 1. Am I getting better: the newest 20 games are the 20 before (4 silly moves a game)
    let better = p.better.expect("40 games or more give an answer");
    assert_eq!(better.trend, "same");
    assert_eq!(better.title, "No real change yet");
    assert!(
        better.sentence.contains("in your last 20 games") && better.sentence.contains("luck"),
        "{}",
        better.sentence
    );
    // 2. What costs me most: the ranking of the window, biggest first, at most six, with Train this
    assert!(!p.costs.is_empty() && p.costs.len() <= 6);
    assert_eq!(p.costs[0].key, "reason:silly");
    assert!(p.costs.windows(2).all(|w| w[0].rate >= w[1].rate));
    let all = page(true);
    assert_eq!(all.costs[0].key, "reason:hung_piece");
    assert_eq!(
        all.costs[0].train.as_ref().map(|t| t.puzzles),
        Some(16),
        "Train this comes with the row"
    );
    // 3. Do I win my won games: the counts of the two conversion groups, with Show me
    let won = p.won.expect("the conversion groups");
    assert_eq!(won.won + won.drawn + won.lost, won.reached);
    // 4. no rating in these games: the chart has no speed
    assert!(p.chart.as_ref().is_some_and(|c| c.speed.is_none()));
    // too few games: no answer, the note says how many are missing
    let few: Vec<ProfileGame> = games().into_iter().skip(100).collect();
    let none = progress_page(&few, false, &BTreeMap::new(), numbers(), 20, None);
    assert!(none.better.is_none() && none.bars_note.is_some());
}

/// S10bo-24: Puzzles right gets its arrow, and the page says how many tries it compares.
#[test]
fn s10bo_24_puzzles_right_has_an_arrow_and_the_page_says_what_it_compares() {
    let mut p = page(false);
    let games = p.arrows.clone();
    p.compare_puzzles(&[true, false]);
    assert_eq!((&p.arrows, p.puzzle_pile), (&games, 0));
    let tries: Vec<bool> = (0..20).map(|i| i >= 10).collect();
    p.compare_puzzles(&tries);
    let a = p.arrows.last().unwrap();
    assert_eq!(
        (a.key.as_str(), a.up, a.trend.as_str(), p.puzzle_pile),
        ("puzzles:right", true, "better", 10)
    );
    assert_eq!(p.arrows.len(), games.len() + 1);
}

/// S10ax-33: an unlucky-looking change is named only when it is beyond luck.
#[test]
fn s10ax_33_better_and_worse_are_said_only_beyond_luck() {
    use coach_core::plain::{progress_better_line, progress_better_title};
    assert_eq!(progress_better_title("better"), "Fewer weak moves now");
    assert_eq!(progress_better_title("worse"), "More weak moves now");
    assert_eq!(progress_better_title("same"), "No real change yet");
    assert_eq!(progress_better_title("unknown"), "Not enough moves yet");
    assert_eq!(
        progress_better_line(Some(6.0), Some(14.0), "better", 20),
        "6 in 100 moves were weak in your last 20 games, 14 in the 20 before. That is more than luck."
    );
    assert_eq!(
        progress_better_line(Some(33.4), Some(37.6), "same", 20),
        "33 in 100 moves were weak in your last 20 games, 38 in the 20 before. That can still be luck."
    );
    assert_eq!(
        progress_better_line(None, Some(3.0), "unknown", 20),
        "Too few moves in one of the two piles of games to say."
    );
}

/// S10bb-4: the rating tab has the speed named and one rating per game of that speed.
#[test]
fn s10bb_4_the_rating_chart_names_its_speed_and_has_a_rating_per_game() {
    let mut rated = games();
    for (i, g) in rated.iter_mut().enumerate() {
        g.speed = coach_core::details::Speed::Blitz;
        g.rating = Some(1400 + u16::try_from(i).unwrap_or(0));
    }
    let p = progress_page(&rated, false, &puzzles(), numbers(), 25, None);
    let chart = p.chart.expect("130 analysed games");
    assert_eq!(chart.speed.as_deref(), Some("blitz"));
    assert!(chart.points.iter().all(|pt| pt.rating.is_some()));
    assert_eq!(chart.points.last().unwrap().rating, Some(1529));
    assert_eq!(chart.rating_change, Some(25));
    // no rating in the games: no speed, no rating point
    let plain = page(false).chart.unwrap();
    assert!(plain.speed.is_none() && plain.points.iter().all(|pt| pt.rating.is_none()));
}

/// S10bb-3: one point per analysed game in the range, with what its card shows.
#[test]
fn s10bb_3_the_page_carries_one_point_per_game_in_the_range() {
    let mut named = games();
    named[129].opponent = "Magnus".into();
    named[129].result = GameResult::BlackWins;
    let p = progress_page(&named, false, &puzzles(), numbers(), 25, None);
    let chart = p.chart.expect("analysed games");
    assert_eq!(p.pile, 25);
    assert!(chart.comparable);
    // Last 100 of 130 games: games 30 to 129
    assert_eq!(chart.points.len(), 100);
    assert_eq!(chart.points[0].game, 30);
    let last = chart.points.last().unwrap();
    assert_eq!(
        (last.game, last.opponent.as_str(), last.result.as_str()),
        (129, "Magnus", "lost")
    );
    assert_eq!(
        last.date, "2026-05-10",
        "the 130th day after 1 January is 10 May"
    );
    assert_eq!(
        (last.accuracy, last.weak, last.band.as_str()),
        (Some(70.0), 9, "recent")
    );
    let band_at = |i: usize| chart.points[i].band.as_str();
    assert_eq!(
        (band_at(49), band_at(50), band_at(74), band_at(75)),
        ("older", "before", "before", "recent")
    );
    // All games: every one of the 130
    let all = progress_page(&named, true, &puzzles(), numbers(), 25, None);
    assert_eq!(all.chart.unwrap().points.len(), 130);
    // the facts are of the last 25 games, whichever games the switch counts
    let a = page(false).chart.unwrap();
    let b = page(true).chart.unwrap();
    assert_eq!((a.best, a.worst), (b.best, b.worst));
}

/// S10bb-7: the sentence and the bars follow the chosen pile; the page says which pile it used.
#[test]
fn s10bb_7_the_sentence_and_the_bars_follow_the_pile() {
    for (pile, base) in [(10_u32, 1000_u32), (25, 2500), (50, 5000)] {
        let p = progress_page(&games(), false, &puzzles(), numbers(), pile as usize, None);
        assert_eq!(p.pile, pile);
        let better = p
            .better
            .expect("130 games are enough for every pile up to 50");
        assert!(
            better
                .sentence
                .contains(&format!("in your last {pile} games, ")),
            "{}",
            better.sentence
        );
        assert!(better.sentence.contains(&format!("in the {pile} before.")));
        let silly = p.bars.iter().find(|b| b.key == "reason:silly").unwrap();
        assert_eq!(silly.recent_base, base);
        assert_eq!(silly.before_base, base);
    }
    // the piles are always the newest 2N analysed games: 65 older games change nothing
    let a = progress_page(&games(), true, &puzzles(), numbers(), 25, None);
    let b = progress_page(&games(), false, &puzzles(), numbers(), 25, None);
    assert_eq!(a.bars, b.bars);
}

/// S10bb-9: fewer than 2N analysed games say how many more are needed, and no sentence is made up.
#[test]
fn s10bb_9_too_few_games_for_the_chosen_pile_say_so() {
    let few: Vec<ProfileGame> = games().into_iter().skip(100).collect();
    let p = progress_page(&few, false, &BTreeMap::new(), numbers(), 25, None);
    assert!(p.bars.is_empty() && p.better.is_none());
    assert_eq!(
        p.bars_note.as_deref(),
        Some(
            "The bars compare your last 25 games with the 25 before: 30 analysed so far, 20 more needed."
        )
    );
    assert_eq!(p.analysed_rows, 30);
    let chart = p.chart.unwrap();
    assert!(!chart.comparable);
    assert_eq!(chart.points.len(), 30);
    assert!(chart.points.iter().all(|pt| pt.band == "older"));
    // no analysed game: no chart at all
    let none = progress_page(&[], false, &BTreeMap::new(), numbers(), 25, None);
    assert!(none.chart.is_none());
    assert_eq!(none.analysed_rows, 0);
    // one game: a chart of one dot
    let one = progress_page(&few[..1], false, &BTreeMap::new(), numbers(), 10, None);
    assert_eq!(one.chart.unwrap().points.len(), 1);
}

/// Step 10ba (item 6): everything "All the numbers" shows is on the page, from the same games as
/// the cards: the weak moves, the rate by part of the game, clock and piece, every cost, and the
/// castling games with their score and what they are out of.
#[test]
fn s10ba_6_the_page_carries_every_number_of_the_numbers_view() {
    let p = page(false);
    // 100 games of 100 moves; 9 weak moves in each
    assert_eq!((p.games, p.moves, p.weak), (100, 10_000, 900));
    let rate = |key: &str| p.rates.iter().find(|r| r.key == key).unwrap();
    let mid = rate("phase:middlegame");
    assert_eq!(
        (mid.weak, mid.moves, mid.section.as_str()),
        (900, 10_000, "phase")
    );
    assert_eq!(mid.rate.map(|r| (r * 10.0).round() / 10.0), Some(9.0));
    // no opening moves at all: no rate, no made-up number
    let opening = rate("phase:opening");
    assert_eq!((opening.weak, opening.moves, opening.rate), (0, 0, None));
    assert_eq!(rate("piece:pawn").moves, 10_000);
    // the sections of the three lists, nothing else
    assert!(
        p.rates
            .iter()
            .all(|r| ["phase", "clock", "piece"].contains(&r.section.as_str()))
    );
    assert!(p.rates.iter().any(|r| r.section == "clock"));
    // every cost, not only the six of the card; the first is the same
    assert!(p.all_costs.len() >= p.costs.len());
    assert_eq!(
        p.all_costs.first().map(|c| c.key.as_str()),
        Some("reason:silly")
    );
    assert_eq!(p.costs.first(), p.all_costs.first());
    // a cost row says how many weak moves in how many games, and where Show me goes
    let silly = p.all_costs.first().unwrap();
    assert_eq!((silly.moves, silly.games), (400, 100));
    assert_eq!(
        (silly.show_me.as_str(), silly.show_unit.as_str()),
        ("silly", "moves")
    );
    // a castling group by game says what it is out of
    let never = p
        .game_groups
        .iter()
        .find(|g| g.key == "castle:never")
        .unwrap();
    assert_eq!((never.count, never.of), (100, Some(100)));
    let kingside = p
        .game_groups
        .iter()
        .find(|g| g.key == "castle:kingside")
        .unwrap();
    assert_eq!(kingside.of, None);
}

/// Step 10bb part 2 (missed mutants): the won-positions card counts what the games hold, and the
/// better sentence is the one for all weak moves.
#[test]
fn s10ax_33_the_won_positions_card_counts_wins_and_saves_from_the_games() {
    let result_of = |r: u8| match r {
        0 => GameResult::WhiteWins,
        1 => GameResult::Draw,
        _ => GameResult::BlackWins,
    };
    let mut set = Vec::new();
    // 6 games that were winning (90%): 3 won, 1 drawn, 2 lost
    for (i, r) in [0u8, 0, 0, 1, 2, 2].into_iter().enumerate() {
        let mut g = game(i as i64, &[]);
        g.moves[0].chance_before = 90.0;
        g.result = result_of(r);
        set.push(g);
    }
    // 5 games that were lost (5%): 1 won, 1 drawn, 3 lost
    for (i, r) in [0u8, 1, 2, 2, 2].into_iter().enumerate() {
        let mut g = game(10 + i as i64, &[]);
        g.moves[0].chance_before = 5.0;
        g.result = result_of(r);
        set.push(g);
    }
    let p = progress_page(&set, true, &BTreeMap::new(), numbers(), 20, None);
    let won = p.won.expect("the conversion groups");
    assert_eq!(
        (won.reached, won.won, won.drawn, won.lost),
        (6, 3, 1, 2),
        "the winning games"
    );
    assert_eq!(
        (won.lost_reached, won.saved),
        (5, 2),
        "1 won and 1 drawn of the lost ones are saved"
    );
}

#[test]
fn s10ax_33_the_better_sentence_counts_all_weak_moves() {
    let better = page(false).better.expect("40 games or more give an answer");
    assert_eq!(
        better.sentence,
        "9 in 100 moves were weak in your last 20 games, 9 in the 20 before. That can still be luck."
    );
}
