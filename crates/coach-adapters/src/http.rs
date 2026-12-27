//! A polite HTTP client for the public game sites: one request at a time, a
//! 30 s timeout, a `User-Agent` with a contact address, and one patient retry
//! after HTTP 429.

use std::time::Duration;

use coach_core::error::SourceError;
use reqwest::{Response, StatusCode};
use tokio::sync::Mutex;

/// Both sites ask for 60 s after a 429.
pub const DEFAULT_RATE_LIMIT_WAIT: Duration = Duration::from_secs(60);
/// Connecting, and each wait for more data, may take 30 s. A total limit would cut off
/// a long Lichess export that is still flowing.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Never wait longer than this because a server asked for it.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(300);

pub struct PoliteClient {
    client: reqwest::Client,
    rate_limit_wait: Duration,
    // async code shares state through a Mutex; holding it across `.await` makes requests take turns
    turn: Mutex<()>,
}

/// `chess-coach/<version> (contact: <email>)`.
pub fn user_agent(contact_email: &str) -> String {
    format!(
        "chess-coach/{} (contact: {contact_email})",
        env!("CARGO_PKG_VERSION")
    )
}

/// Usernames on both sites are letters, digits, `_` and `-`. Anything else cannot exist
/// and must never be pasted into a URL path.
pub fn valid_username(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// How long to wait after a 429: the `Retry-After` seconds when the server sent a usable
/// value (at most five minutes), else the default.
pub fn retry_wait(retry_after: Option<&str>, default: Duration) -> Duration {
    match retry_after.and_then(|v| v.trim().parse::<u64>().ok()) {
        Some(secs) => Duration::from_secs(secs).min(MAX_RETRY_AFTER),
        None => default,
    }
}

/// Sleeps for the 429 wait. A separate function so a test can run it under paused time.
pub async fn wait_after_rate_limit(wait: Duration) {
    tokio::time::sleep(wait).await;
}

impl PoliteClient {
    pub fn new(contact_email: &str) -> Result<Self, SourceError> {
        if contact_email.trim().is_empty() {
            return Err(SourceError::Failed(
                "a contact email is required for the User-Agent".into(),
            ));
        }
        Ok(Self {
            client: Self::build(&user_agent(contact_email))?,
            rate_limit_wait: DEFAULT_RATE_LIMIT_WAIT,
            turn: Mutex::new(()),
        })
    }

    /// A client with a plain name and no contact address, for public files that need none.
    pub fn named(user_agent: &str) -> Result<Self, SourceError> {
        let mut client = Self::new("none")?;
        client.client = Self::build(user_agent)?;
        Ok(client)
    }

    fn build(user_agent: &str) -> Result<reqwest::Client, SourceError> {
        reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(TIMEOUT)
            .read_timeout(TIMEOUT)
            .build()
            .map_err(|e| SourceError::Failed(format!("cannot build HTTP client: {e}")))
    }

    /// Changes the wait after a 429 (tests use a few milliseconds).
    pub fn with_rate_limit_wait(mut self, wait: Duration) -> Self {
        self.rate_limit_wait = wait;
        self
    }

    /// GETs `url`. On 429 waits, then tries once more; a second 429 is `RateLimited`.
    /// Any other status (including 404) is returned for the caller to judge.
    pub async fn get(&self, url: &str, accept: Option<&str>) -> Result<Response, SourceError> {
        let _turn = self.turn.lock().await;
        let mut waited = self.rate_limit_wait;
        for attempt in 0..2 {
            let mut request = self.client.get(url);
            if let Some(accept) = accept {
                request = request.header(reqwest::header::ACCEPT, accept);
            }
            let response = request
                .send()
                .await
                .map_err(|e| SourceError::Failed(format!("request to {url} failed: {e}")))?;
            if response.status() != StatusCode::TOO_MANY_REQUESTS {
                return Ok(response);
            }
            let header = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            waited = retry_wait(header, self.rate_limit_wait);
            tracing::warn!(
                url,
                attempt,
                wait_secs = waited.as_secs(),
                "HTTP 429, waiting before retrying"
            );
            if attempt == 0 {
                wait_after_rate_limit(waited).await;
            }
        }
        Err(SourceError::RateLimited {
            retry_after_secs: waited.as_secs(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client() -> PoliteClient {
        PoliteClient::new("me@example.com")
            .unwrap()
            .with_rate_limit_wait(Duration::from_millis(5))
    }

    #[test]
    fn s2_3_user_agent_names_the_tool_version_and_contact() {
        let ua = user_agent("me@example.com");
        assert_eq!(
            ua,
            format!(
                "chess-coach/{} (contact: me@example.com)",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn s2_9_only_plain_usernames_are_accepted() {
        for ok in ["DrNykterstein", "7thrank_rk", "a_b-c"] {
            assert!(valid_username(ok), "{ok}");
        }
        for bad in ["", "a b", "a/b", "../x", "a?b", "a#b", "ü", &"x".repeat(65)] {
            assert!(!valid_username(bad), "{bad}");
        }
    }

    #[test]
    fn s2_18_a_blank_contact_email_is_refused() {
        assert!(matches!(
            PoliteClient::new("  "),
            Err(SourceError::Failed(_))
        ));
    }

    #[tokio::test]
    async fn s2_3_every_request_carries_the_user_agent_and_accept() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/x"))
            .and(header("user-agent", user_agent("me@example.com").as_str()))
            .and(header("accept", "application/x-chess-pgn"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;
        let response = client()
            .get(
                &format!("{}/x", server.uri()),
                Some("application/x-chess-pgn"),
            )
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "ok");
    }

    #[tokio::test]
    async fn s2_4_one_429_then_success_retries_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .expect(1)
            .mount(&server)
            .await;
        let response = client().get(&server.uri(), None).await.unwrap();
        assert_eq!(response.status(), 200);
    }

    #[tokio::test]
    async fn s2_4_two_429s_in_a_row_is_rate_limited_after_exactly_two_requests() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429))
            .expect(2)
            .mount(&server)
            .await;
        let err = client().get(&server.uri(), None).await.unwrap_err();
        assert_eq!(
            err,
            SourceError::RateLimited {
                retry_after_secs: 0
            }
        );
    }

    #[tokio::test]
    async fn s2_4_other_statuses_are_returned_not_retried() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            client().get(&server.uri(), None).await.unwrap().status(),
            404
        );
    }

    #[test]
    fn s2_4_retry_after_is_honoured_but_capped() {
        let default = Duration::from_secs(60);
        assert_eq!(retry_wait(None, default), default);
        assert_eq!(retry_wait(Some("120"), default), Duration::from_secs(120));
        assert_eq!(retry_wait(Some(" 7 "), default), Duration::from_secs(7));
        assert_eq!(retry_wait(Some("99999"), default), Duration::from_secs(300));
        assert_eq!(
            retry_wait(Some("Wed, 21 Oct 2026 07:28:00 GMT"), default),
            default
        );
        assert_eq!(retry_wait(Some("-5"), default), default);
    }

    #[tokio::test]
    async fn s2_4_the_error_reports_the_wait_the_server_asked_for() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
            .expect(2)
            .mount(&server)
            .await;
        let slow = PoliteClient::new("me@example.com").unwrap(); // default wait is 60 s
        let err = slow.get(&server.uri(), None).await.unwrap_err();
        assert_eq!(
            err,
            SourceError::RateLimited {
                retry_after_secs: 0
            }
        ); // Retry-After: 0 beat the 60 s default
    }

    #[test]
    fn s2_4_the_default_wait_is_sixty_seconds() {
        assert_eq!(DEFAULT_RATE_LIMIT_WAIT, Duration::from_secs(60));
    }

    #[tokio::test(start_paused = true)]
    async fn s2_4_the_wait_function_really_waits_the_given_time() {
        let before = tokio::time::Instant::now();
        wait_after_rate_limit(DEFAULT_RATE_LIMIT_WAIT).await;
        assert_eq!(before.elapsed(), Duration::from_secs(60));
    }

    #[tokio::test]
    async fn s2_3_an_unreachable_host_is_a_clear_error() {
        let err = client().get("http://127.0.0.1:1/", None).await.unwrap_err();
        assert!(
            matches!(&err, SourceError::Failed(m) if m.contains("127.0.0.1:1")),
            "{err:?}"
        );
    }
}
