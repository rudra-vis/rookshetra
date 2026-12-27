//! Step 10al: the exchange rule and Square control against references written apart from them.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::model::Fen;
use coach_core::testing::oracle::counting::{
    control_checks, exchange_checks, parse_perft, perft_check,
};
use coach_core::testing::oracle::fixtures::{POSITION_SEED, POSITIONS, parse_games, positions};

fn fens(list: &[&str]) -> Vec<Fen> {
    list.iter().map(|f| Fen((*f).to_owned())).collect()
}

#[test]
fn s10al_7_a_capture_that_promotes_counts_the_new_queen() {
    // b7xa8 wins the rook and makes a queen; in the second position the other rook takes back
    let (exact, _) = exchange_checks(&fens(&[
        "r6k/1P6/8/8/8/8/8/7K w - - 0 1",
        "rr5k/1P6/8/8/8/8/8/7K w - - 0 1",
        "4k3/8/8/8/8/8/1p6/R3K3 b - - 0 1",
    ]));
    assert!(exact.met(), "{}", exact.summary());
}

#[test]
fn s10al_8_covering_counts_match_with_pins_kings_and_checks_sorted_out() {
    let (walk, real) = control_checks(&fens(&[
        coach_core::model::START_FEN,
        "4k3/8/8/8/1b2p3/8/3N4/4K3 w - - 0 1",
        "4r1k1/8/8/3p4/8/2N5/3R4/3QK3 w - - 0 1",
        "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
    ]));
    assert!(walk.met(), "{}", walk.summary());
    assert!(real.met(), "{}", real.summary());
}

#[test]
fn s10al_9_perft_matches_the_published_counts() {
    let rows = parse_perft(include_str!("fixtures/oracle/perft.tsv")).unwrap();
    // the larger depths run in `make oracle`
    let check = perft_check(&rows, 500_000);
    assert!(check.met(), "{}", check.summary());
    assert!(check.total >= 25);
}

#[test]
fn s10al_4_a_wrong_expected_count_fails_the_suite() {
    let mut rows = parse_perft(include_str!("fixtures/oracle/perft.tsv")).unwrap();
    rows[2].nodes += 1;
    let check = perft_check(&rows, 500_000);
    assert!(!check.met());
    assert_eq!(check.misses.len(), 1);
}

fn corpus() -> Vec<Fen> {
    let games = parse_games(include_str!("fixtures/oracle/games.tsv")).unwrap();
    positions(&games, POSITIONS, POSITION_SEED)
}

#[test]
fn s10al_7_trades_match_the_second_search_on_the_corpus() {
    let list = corpus();
    assert_eq!(list.len(), POSITIONS);
    let (exact, orders) = exchange_checks(&list);
    assert!(exact.met(), "{}", exact.summary());
    assert!(exact.total > 300_000 && orders.total > 300_000);
}

#[test]
fn s10al_8_square_control_matches_both_second_counts_on_the_corpus() {
    let (walk, real) = control_checks(&corpus());
    assert!(walk.met(), "{}", walk.summary());
    assert!(real.met(), "{}", real.summary());
    assert_eq!(walk.total, POSITIONS * 128);
}
