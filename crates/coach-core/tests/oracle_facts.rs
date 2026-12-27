//! Step 10an: the move facts of the 10al corpus (its 50 games analysed by the recorded engine at
//! depth 16) against outside references, replayed offline.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::testing::oracle::engine_checks::{ScoreCase, parse_scores};
use coach_core::testing::oracle::facts::{
    ONLY_MOVE_LINES, ONLY_MOVE_SAMPLE, app_facts, facts_check, only_move_check,
    only_move_positions, verify_greedy, verify_hung, verify_ignored,
};
use coach_core::testing::oracle::fixtures::{Recorded, parse_answers, parse_games};
use coach_core::testing::oracle::lichess::{Analysed, analyse};

async fn corpus() -> Vec<Analysed> {
    let engine =
        Recorded::new(parse_answers(include_str!("fixtures/oracle/answers_games.tsv")).unwrap());
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    let mut analysed = Vec::new();
    for game in &games {
        analysed.push(analyse(&engine, game, 16).await.unwrap());
    }
    analysed
}

#[tokio::test]
async fn s10an_29_every_hung_piece_and_ignored_threat_on_the_corpus_passes_the_exchange_oracle() {
    let games = corpus().await;
    let check = facts_check(&games);
    println!("{}\n{:?}", check.result(), check.notes);
    assert!(check.met(), "{}", check.summary());
    assert!(check.total > 50, "{}", check.result());
}

#[tokio::test]
async fn s10aj_4_every_greedy_capture_on_the_corpus_loses_material_by_the_separate_search() {
    use coach_core::movefacts::MistakeReason::GreedyCapture;
    let (mut greedy, mut refused, mut others) = (0, 0, 0);
    for analysed in corpus().await {
        for f in app_facts(&analysed) {
            let Some(reason) = f.reason else { continue };
            let ply = &analysed.plies[f.ply as usize];
            let found = verify_greedy(&ply.fen_before, &ply.uci);
            if reason == GreedyCapture {
                greedy += 1;
                assert!(found.is_ok(), "{} in {}", ply.uci, ply.fen_before.0);
            } else {
                others += 1;
                refused += usize::from(found.is_err());
            }
        }
    }
    println!("greedy capture: {greedy}; refused {refused} of {others} other reasons");
    assert!(greedy > 10, "{greedy}");
    assert!(refused * 10 > others * 9, "{refused} of {others}");
}

/// The check bites: the same facts said of the moves that have another reason mostly do not
/// hold, so a rule that named them wrongly would be caught.
#[tokio::test]
async fn s10an_29_a_wrong_reason_is_caught_on_the_corpus() {
    use coach_core::movefacts::MistakeReason::{HungPiece, IgnoredThreat};
    let (mut hung_refused, mut ignored_refused) = (0, 0);
    for analysed in corpus().await {
        for f in app_facts(&analysed) {
            if f.reason
                .is_none_or(|r| r == HungPiece || r == IgnoredThreat)
            {
                continue;
            }
            let i = f.ply as usize;
            let ply = &analysed.plies[i];
            let reply = analysed.rows[i + 1].best_uci.as_deref();
            hung_refused += usize::from(verify_hung(&ply.fen_before, &ply.uci).is_err());
            ignored_refused +=
                usize::from(verify_ignored(&ply.fen_before, &ply.uci, reply).is_err());
        }
    }
    assert!(
        hung_refused > 100 && ignored_refused > 100,
        "{hung_refused} {ignored_refused}"
    );
}

#[tokio::test]
async fn s10an_30_plain_stockfish_agrees_on_the_recorded_only_moves() {
    let games = corpus().await;
    let cases = parse_scores(include_str!("fixtures/oracle/only_moves.tsv")).unwrap();
    // the recorded positions are the ones the seed picks from the app's facts today
    let picked = only_move_positions(&games);
    assert_eq!(picked.len(), ONLY_MOVE_SAMPLE);
    assert_eq!(
        cases.iter().map(|c| c.fen.clone()).collect::<Vec<_>>(),
        picked,
        "run `make oracle ORACLE_ARGS=--fill` after a change to the only-move rule"
    );
    assert!(cases.iter().all(|c| c.multipv == ONLY_MOVE_LINES));
    let check = only_move_check(&games, &cases);
    println!("{}", check.result());
    assert_eq!(check.total, ONLY_MOVE_SAMPLE);
    assert!(check.met(), "{}", check.summary());
}

/// A position where the second line is as good as the first is a miss.
#[tokio::test]
async fn s10an_30_a_close_second_line_is_a_miss() {
    let games = corpus().await;
    let cases: Vec<ScoreCase> = only_move_positions(&games)
        .into_iter()
        .take(10)
        .map(|fen| ScoreCase {
            fen,
            multipv: ONLY_MOVE_LINES,
            output: vec![
                "info depth 16 multipv 1 score cp 10 pv e2e4".to_owned(),
                "info depth 16 multipv 2 score cp 10 pv d2d4".to_owned(),
            ],
        })
        .collect();
    let check = only_move_check(&games, &cases);
    assert_eq!((check.total, check.passed), (10, 0));
    assert!(!check.met());
}

/// The check says how many of each it looked at, and looked at every one the app named.
#[tokio::test]
async fn s10an_mutants_the_facts_check_counts_every_reason_it_looks_at() {
    use coach_core::movefacts::MistakeReason::{GreedyCapture, HungPiece, IgnoredThreat};
    let games = corpus().await;
    let mut counted = [0_usize; 3];
    for analysed in &games {
        for f in app_facts(analysed) {
            match f.reason {
                Some(GreedyCapture) => counted[0] += 1,
                Some(HungPiece) => counted[1] += 1,
                Some(IgnoredThreat) => counted[2] += 1,
                _ => {}
            }
        }
    }
    assert!(counted.iter().all(|n| *n > 0), "{counted:?}");
    let check = facts_check(&games);
    assert_eq!(check.total, counted.iter().sum::<usize>());
    assert_eq!(
        check.notes,
        vec![format!(
            "greedy capture: {}; hung a piece: {}; ignored a threat: {}",
            counted[0], counted[1], counted[2]
        )]
    );
}

/// Step 10r (S10r-9): the app's phase of every move of the corpus against the port of Lichess's
/// divider. Every move the app calls an endgame (6 or fewer pieces besides kings and pawns) the
/// divider calls an endgame too, and the two agree on most of the rest.
#[tokio::test]
async fn s10r_9_the_phase_of_every_corpus_move_agrees_with_the_divider_port() {
    use coach_core::testing::oracle::divider::Agreement;
    let mut total = Agreement::default();
    for analysed in corpus().await {
        let fens: Vec<_> = analysed
            .plies
            .iter()
            .map(|p| p.fen_before.clone())
            .collect();
        let mine: Vec<_> = app_facts(&analysed)
            .iter()
            .map(|f| (f.ply, f.phase))
            .collect();
        total.add(&fens, &mine);
    }
    println!("{total:?} = {:.1}%", total.percent());
    assert!(total.moves > 500, "{total:?}");
    assert_eq!(total.endgame_same, total.endgame, "{total:?}");
    assert!(total.percent() > 85.0, "{total:?}");
}

/// Step 10ar (S10ar-6): on the corpus games (put in a store as White's games, with their evals
/// and facts), every reason, theme, piece and phase word finds all the White moves that carry it
/// and no others, counted again by a plain loop over the facts.
#[tokio::test]
async fn s10ar_6_each_word_finds_the_moves_that_carry_it_on_the_corpus() {
    use coach_core::fakes::FakeStore;
    use coach_core::model::{GameResult, Page, SourceName, StoredGame, TimeControl, UserId};
    use coach_core::moments::{MomentFilter, parse};
    use coach_core::movefacts::{FACTS_VERSION, MistakeReason, Phase, Piece};
    use coach_core::ports::Store;
    let user = UserId("ann".into());
    let store = FakeStore::default();
    let mut all = Vec::new();
    for (n, analysed) in corpus().await.into_iter().enumerate() {
        let facts = app_facts(&analysed);
        let game = StoredGame {
            user: user.clone(),
            source: SourceName::Lichess,
            source_id: format!("corpus-{n}"),
            pgn: String::new(),
            played_at: time::OffsetDateTime::UNIX_EPOCH
                + time::Duration::days(i64::try_from(n).unwrap()),
            white: "ann".into(),
            black: "rival".into(),
            my_color: Some(coach_core::model::Color::White),
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: coach_core::details::GameDetails::default(),
            plies: analysed.plies.clone(),
        };
        let id = store.save_game(&game).await.unwrap().id;
        store.save_ply_evals(id, &analysed.rows).await.unwrap();
        store
            .save_move_facts(id, FACTS_VERSION, &facts)
            .await
            .unwrap();
        // White's moves are the even plies
        all.extend(facts.into_iter().filter(|f| f.ply % 2 == 0));
    }
    let big = Page {
        offset: 0,
        limit: u32::MAX,
    };
    // each word with the number a plain loop over the facts counts
    let mut cases: Vec<(String, usize)> = Vec::new();
    for r in MistakeReason::ALL {
        cases.push((
            MomentFilter::Reason(Some(r)).word(),
            all.iter().filter(|f| f.reason == Some(r)).count(),
        ));
    }
    for p in Piece::ALL {
        cases.push((
            p.name().to_owned(),
            all.iter().filter(|f| f.piece == p).count(),
        ));
    }
    for ph in Phase::ALL {
        cases.push((
            ph.name().to_owned(),
            all.iter().filter(|f| f.phase == ph).count(),
        ));
    }
    for (bit, _, _) in coach_core::themes::ALL {
        cases.push((
            MomentFilter::Theme(bit).word(),
            all.iter()
                .filter(|f| f.reason.is_some() && f.themes & bit != 0)
                .count(),
        ));
    }
    let mut total = 0;
    for (word, plain) in &cases {
        let query = parse(word);
        assert!(query.unknown.is_empty(), "{word}");
        let found = store.search_moments(&user, &query, big).await.unwrap();
        assert_eq!(found.total as usize, *plain, "{word}");
        total += plain;
    }
    println!(
        "{} words, {total} moves over {} White moves",
        cases.len(),
        all.len()
    );
    assert_eq!(cases.len(), 9 + 6 + 3 + 8);
    assert!(all.len() > 1000 && total > 3000, "{} {total}", all.len());
}
