//! Step 2: the Lichess and Chess.com sources against recorded responses served by wiremock.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_adapters::chesscom::ChessComSource;
use coach_adapters::http::user_agent;
use coach_adapters::lichess::LichessSource;
use coach_core::error::SourceError;
use coach_core::model::SourceName;
use coach_core::ports::GameSource;
use coach_core::testing::source_contract;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use time::OffsetDateTime;
use wiremock::matchers::{method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EMAIL: &str = "me@example.com";
const WAIT: Duration = Duration::from_millis(5);

fn recorded(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/recorded")
        .join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn ok(body: Vec<u8>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_bytes(body)
}

// ---------- Lichess ----------

fn lichess(server: &MockServer) -> LichessSource {
    LichessSource::new(EMAIL)
        .unwrap()
        .with_base_url(&server.uri())
        .with_rate_limit_wait(WAIT)
}

async fn lichess_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/games/user/DrNykterstein"))
        .respond_with(ok(recorded("lichess/user_page.pgn")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/games/user/nobody-by-this-name"))
        .respond_with(ResponseTemplate::new(404).set_body_bytes(recorded("lichess/not_found.html")))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn s2_6_lichess_normal_page_gives_games_oldest_first() {
    let server = lichess_server().await;
    let games = lichess(&server)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap();
    assert_eq!(games.len(), 3);
    assert!(games.windows(2).all(|w| w[0].played_at <= w[1].played_at));
    for g in &games {
        assert_eq!(g.source_id.len(), 8, "{}", g.source_id);
        assert!(g.pgn.starts_with("[Event "));
        assert!(
            g.pgn
                .contains(&format!("https://lichess.org/game/{}", g.source_id))
        );
        assert!(g.pgn.contains("[%clk"), "clocks=true is in the recording");
    }
    // the same games parse with the Step 1 parser
    let text: String = games
        .iter()
        .map(|g| g.pgn.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let parsed = coach_core::pgn::parse_games(&text);
    assert_eq!(parsed.len(), 3);
}

#[tokio::test]
async fn s2_6_lichess_asks_for_pgn_oldest_first_with_clocks_and_openings() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/games/user/DrNykterstein"))
        .and(query_param("sort", "dateAsc"))
        .and(query_param("clocks", "true"))
        .and(query_param("opening", "true"))
        .and(query_param("evals", "true"))
        .and(wiremock::matchers::header(
            "accept",
            "application/x-chess-pgn",
        ))
        .and(wiremock::matchers::header(
            "user-agent",
            user_agent(EMAIL).as_str(),
        ))
        .respond_with(ok(recorded("lichess/user_page.pgn")))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        lichess(&server)
            .fetch_since("DrNykterstein", None)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn s2_8_lichess_empty_user_gives_no_games() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok(recorded("lichess/empty_user.pgn")))
        .mount(&server)
        .await;
    assert!(
        lichess(&server)
            .fetch_since("arkh4ng31", None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn s2_9_lichess_404_is_user_not_found() {
    let server = lichess_server().await;
    let err = lichess(&server)
        .fetch_since("nobody-by-this-name", None)
        .await
        .unwrap_err();
    assert_eq!(err, SourceError::UserNotFound("nobody-by-this-name".into()));
}

#[tokio::test]
async fn s2_9_names_that_cannot_exist_never_reach_the_network() {
    let server = MockServer::start().await; // no mocks: any request would 404 and be visible
    for bad in ["", "a/b", "../x", "a b", "a?x=1"] {
        let err = lichess(&server).fetch_since(bad, None).await.unwrap_err();
        assert_eq!(err, SourceError::UserNotFound(bad.into()));
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn s2_10_lichess_429_then_success_returns_the_games() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ok(recorded("lichess/user_page.pgn")))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        lichess(&server)
            .fetch_since("DrNykterstein", None)
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn s2_4_lichess_stays_rate_limited_after_the_one_retry() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429))
        .expect(2)
        .mount(&server)
        .await;
    let err = lichess(&server)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap_err();
    assert!(matches!(err, SourceError::RateLimited { .. }));
}

#[tokio::test]
async fn s2_16_lichess_max_is_sent_to_the_site() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("max", "3"))
        .respond_with(ok(recorded("lichess/user_page.pgn")))
        .expect(1)
        .mount(&server)
        .await;
    lichess(&server)
        .with_max(3)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap();
}

#[tokio::test]
async fn s2_17_lichess_since_is_milliseconds_and_exclusive() {
    let page = lichess_server().await;
    let all = lichess(&page)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap();
    let first = all[0].played_at;

    let server = MockServer::start().await;
    let ms = (first.unix_timestamp() * 1000).to_string();
    Mock::given(method("GET"))
        .and(query_param("since", ms.as_str()))
        .respond_with(ok(recorded("lichess/user_page.pgn")))
        .expect(1)
        .mount(&server)
        .await;
    let after = lichess(&server)
        .fetch_since("DrNykterstein", Some(first))
        .await
        .unwrap();
    assert_eq!(after.len(), 2, "the game at `since` itself is not returned");
    assert!(after.iter().all(|g| g.played_at > first));
}

#[tokio::test]
async fn s2_12_lichess_passes_the_source_contract() {
    let server = lichess_server().await;
    source_contract(&lichess(&server), "DrNykterstein").await;
    assert_eq!(lichess(&server).name(), SourceName::Lichess);
}

#[tokio::test]
async fn lichess_server_errors_are_reported_not_hidden() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let err = lichess(&server)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, SourceError::Failed(m) if m.contains("503")),
        "{err:?}"
    );
}

// ---------- Chess.com ----------

fn chesscom(server: &MockServer) -> ChessComSource {
    ChessComSource::new(EMAIL)
        .unwrap()
        .with_base_url(&server.uri())
        .with_rate_limit_wait(WAIT)
}

const USER: &str = "7thrank_rk";

/// The real archive list, with the two recorded months mounted; the other eight months 404.
async fn chesscom_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/archives")))
        .respond_with(ok(recorded("chesscom/archives.json")))
        .mount(&server)
        .await;
    for (month, file) in [("2025/08", "month_2025_08"), ("2026/08", "month_2026_08")] {
        Mock::given(method("GET"))
            .and(path(format!("/pub/player/{USER}/games/{month}")))
            .respond_with(ok(recorded(&format!("chesscom/{file}.json"))))
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/pub/player/nobody-by-this-name/games/archives"))
        .respond_with(
            ResponseTemplate::new(404).set_body_bytes(recorded("chesscom/not_found.json")),
        )
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn s2_7_chesscom_archives_give_games_oldest_first() {
    let server = chesscom_server().await;
    let games = chesscom(&server).fetch_since(USER, None).await.unwrap();
    assert_eq!(games.len(), 3);
    assert!(games.windows(2).all(|w| w[0].played_at < w[1].played_at));
    assert_eq!(games[0].source_id, "100000000001");
    assert_eq!(games[0].played_at.unix_timestamp(), 1_754_494_139);
    assert!(
        games
            .iter()
            .all(|g| g.pgn.starts_with("[Event ") && g.pgn.contains("[%clk"))
    );
    let text: String = games
        .iter()
        .map(|g| g.pgn.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(coach_core::pgn::parse_games(&text).len(), 3);
}

#[tokio::test]
async fn s2_8_chesscom_months_without_games_give_no_games() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/archives")))
        .respond_with(ok(recorded("chesscom/archives.json")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"/games/\d{4}/\d{2}$"))
        .respond_with(ok(recorded("chesscom/empty_month.json")))
        .mount(&server)
        .await;
    assert!(
        chesscom(&server)
            .fetch_since(USER, None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn s2_9_chesscom_404_is_user_not_found() {
    let server = chesscom_server().await;
    let err = chesscom(&server)
        .fetch_since("nobody-by-this-name", None)
        .await
        .unwrap_err();
    assert_eq!(err, SourceError::UserNotFound("nobody-by-this-name".into()));
}

#[tokio::test]
async fn s2_10_chesscom_429_then_success_returns_the_games() {
    let server = chesscom_server().await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/2025/08")))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .with_priority(1)
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        chesscom(&server)
            .fetch_since(USER, None)
            .await
            .unwrap()
            .len(),
        3
    );
}

/// Captures what `tracing` logs while a test runs.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Captured;
    fn make_writer(&'a self) -> Captured {
        self.clone()
    }
}

#[tokio::test]
async fn s2_11_a_malformed_archive_is_skipped_with_a_warning_and_the_rest_loads() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/archives")))
        .respond_with(ok(recorded("chesscom/archives.json")))
        .mount(&server)
        .await;
    let whole = recorded("chesscom/month_2025_08.json");
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/2025/08")))
        .respond_with(ok(whole[..whole.len() / 2].to_vec())) // a truncated copy of a real response
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/2026/08")))
        .respond_with(ok(recorded("chesscom/month_2026_08.json")))
        .mount(&server)
        .await;

    let log = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(log.clone())
        .with_ansi(false)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let games = chesscom(&server).fetch_since(USER, None).await.unwrap();
    assert_eq!(games.len(), 2, "only the intact month");
    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(
        text.contains("malformed archive") && text.contains("2025/08"),
        "{text}"
    );
}

#[tokio::test]
async fn s2_17_chesscom_since_skips_whole_earlier_months_and_is_exclusive() {
    let server = chesscom_server().await;
    let all = chesscom(&server).fetch_since(USER, None).await.unwrap();
    let after = chesscom(&server)
        .fetch_since(USER, Some(all[1].played_at))
        .await
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].source_id, all[2].source_id);

    let fresh = chesscom_server().await;
    chesscom(&fresh)
        .fetch_since(USER, Some(all[2].played_at))
        .await
        .unwrap();
    let asked: Vec<String> = fresh
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert!(!asked.iter().any(|p| p.ends_with("/2025/08")), "{asked:?}");
}

#[tokio::test]
async fn s2_16_chesscom_max_stops_early_and_keeps_the_oldest() {
    let server = chesscom_server().await;
    let games = chesscom(&server)
        .with_max(1)
        .fetch_since(USER, None)
        .await
        .unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].source_id, "100000000001");
    let asked: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.path().to_owned())
        .collect();
    assert!(
        !asked.iter().any(|p| p.ends_with("/2026/08")),
        "stopped before the newest month: {asked:?}"
    );
}

#[tokio::test]
async fn archive_urls_on_other_hosts_are_not_followed() {
    // the recorded list names api.chess.com, but every request must go to the configured base
    let server = chesscom_server().await;
    chesscom(&server).fetch_since(USER, None).await.unwrap();
    let hosts: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.url.host_str().unwrap_or_default().to_owned())
        .collect();
    assert!(!hosts.is_empty());
    assert!(
        hosts.iter().all(|h| h == "127.0.0.1" || h == "localhost"),
        "{hosts:?}"
    );
}

#[tokio::test]
async fn s2_12_chesscom_passes_the_source_contract() {
    let server = chesscom_server().await;
    source_contract(&chesscom(&server), USER).await;
    assert_eq!(chesscom(&server).name(), SourceName::ChessCom);
}

#[tokio::test]
async fn chesscom_invalid_archive_list_is_a_clear_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ok(b"<html>oops</html>".to_vec()))
        .mount(&server)
        .await;
    let err = chesscom(&server).fetch_since(USER, None).await.unwrap_err();
    assert!(
        matches!(&err, SourceError::Failed(m) if m.contains("not valid JSON")),
        "{err:?}"
    );
}

#[tokio::test]
async fn s2_11_a_server_error_on_one_month_stops_the_import_instead_of_hiding_a_gap() {
    let server = chesscom_server().await;
    Mock::given(method("GET"))
        .and(path(format!("/pub/player/{USER}/games/2026/08")))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .mount(&server)
        .await;
    let err = chesscom(&server).fetch_since(USER, None).await.unwrap_err();
    assert!(
        matches!(&err, SourceError::Failed(m) if m.contains("503") && m.contains("2026/08")),
        "{err:?}"
    );
}

#[tokio::test]
async fn s2_16_lichess_never_returns_more_than_max_even_if_the_site_does() {
    let server = lichess_server().await;
    let games = lichess(&server)
        .with_max(2)
        .fetch_since("DrNykterstein", None)
        .await
        .unwrap();
    assert_eq!(games.len(), 2);
    assert_eq!(games[0].source_id, "8QEMMnKj", "the oldest are kept");
}

// ---------- live (run with `make check-live`) ----------

fn live_email() -> String {
    std::env::var("COACH_CONTACT_EMAIL")
        .expect("set COACH_CONTACT_EMAIL (see .env.example) to run the live tests")
}

#[tokio::test]
#[ignore = "live: calls lichess.org"]
async fn s2_13_live_lichess_returns_two_games() {
    let source = LichessSource::new(&live_email()).unwrap().with_max(2);
    let games = source
        .fetch_since("DrNykterstein", Some(OffsetDateTime::UNIX_EPOCH))
        .await
        .unwrap();
    assert_eq!(games.len(), 2);
}

#[tokio::test]
#[ignore = "live: calls api.chess.com"]
async fn s2_13_live_chesscom_returns_one_game() {
    let source = ChessComSource::new(&live_email()).unwrap().with_max(1);
    let games = source.fetch_since("hikaru", None).await.unwrap();
    assert_eq!(games.len(), 1);
}
