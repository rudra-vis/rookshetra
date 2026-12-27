//! The fakes pass their own contract suites (Acceptance S0-6 and S0-7).
#![cfg(feature = "testing")]

use coach_core::error::*;
use coach_core::fakes::*;
use coach_core::model::*;
use coach_core::ports::*;
use coach_core::testing::*;
use time::{Duration, OffsetDateTime};

fn t(days: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::days(days)
}

fn raw(id: &str, days: i64) -> RawGame {
    RawGame {
        source_id: id.into(),
        pgn: "1. e4 *".into(),
        played_at: t(days),
    }
}

fn line(cp: i32) -> EngineLine {
    EngineLine {
        eval: Eval::Cp(cp),
        pv: vec!["e2e4".into()],
    }
}

#[tokio::test]
async fn s0_7_fake_store_passes_the_store_contract() {
    store_contract(|| async { FakeStore::default() }).await;
}

#[tokio::test]
async fn s0_7_fake_engine_passes_the_engine_contract() {
    let fen = Fen(START_FEN.into());
    let e = FakeEngine::default().with(fen.clone(), vec![line(30), line(10)]);
    engine_contract(&e, &fen, 2).await;
    let one = FakeEngine::default().with(fen.clone(), vec![line(30)]);
    engine_contract(&one, &fen, 1).await;
}

#[tokio::test]
async fn s0_6_fake_engine_without_script_fails_clearly() {
    let err = FakeEngine::default()
        .analyse(
            &Fen(START_FEN.into()),
            Limits {
                depth: 1,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await;
    assert!(matches!(err, Err(EngineError::Failed(_))));
}

#[tokio::test]
async fn s0_7_fake_source_passes_the_source_contract() {
    let s = FakeSource::new(SourceName::Lichess)
        .with_user("ann", vec![raw("b", 5), raw("a", 1), raw("c", 9)]);
    source_contract(&s, "ann").await;
    assert_eq!(s.name(), SourceName::Lichess);
}

#[tokio::test]
async fn s0_6_fake_source_can_be_rate_limited() {
    let s = FakeSource::new(SourceName::ChessCom).rate_limited();
    assert_eq!(
        s.fetch_since("ann", None).await.err(),
        Some(SourceError::RateLimited {
            retry_after_secs: 60
        })
    );
}

#[tokio::test]
async fn s0_7_fake_llm_passes_the_llm_contract() {
    llm_contract(&FakeLlm::new("It lost a knight.")).await;
}

#[tokio::test]
async fn s0_6_fake_llm_counts_words_as_tokens() {
    let r = FakeLlm::new("one two three")
        .complete(LlmRequest {
            system: "a b".into(),
            prompt: "c d e".into(),
            max_tokens: 9,
        })
        .await
        .unwrap();
    assert_eq!((r.input_tokens, r.output_tokens), (5, 3));
}

#[tokio::test]
async fn s0_6_fake_store_ids_start_at_one_and_count_up() {
    let s = FakeStore::default();
    let g = |id: &str| StoredGame {
        user: UserId("ann".into()),
        source: SourceName::Lichess,
        source_id: id.into(),
        pgn: String::new(),
        played_at: time::OffsetDateTime::UNIX_EPOCH,
        white: String::new(),
        black: String::new(),
        my_color: None,
        result: GameResult::Unfinished,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: coach_core::details::GameDetails::default(),
        plies: Vec::new(),
    };
    let id = |saved: SavedGame| saved.id;
    assert_eq!(id(s.save_game(&g("a")).await.unwrap()), GameId(1));
    assert_eq!(id(s.save_game(&g("b")).await.unwrap()), GameId(2));
    assert_eq!(id(s.save_game(&g("a")).await.unwrap()), GameId(1));
    assert_eq!(id(s.save_game(&g("c")).await.unwrap()), GameId(3));
}

#[tokio::test]
async fn s3_5_fake_store_passes_the_contract() {
    store_contract(|| async { FakeStore::default() }).await;
}

#[tokio::test]
async fn s10al_18_fake_tablebase_passes_the_tablebase_contract() {
    let mut tables = FakeTablebase::default();
    for (fen, result) in TABLEBASE_CASES {
        tables = tables.with(fen, *result);
    }
    tablebase_contract(&tables).await;
}
