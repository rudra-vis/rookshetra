//! `coach import`: fetch games from the sites, save the new ones in the database and move the
//! sync cursor. The summary goes to stderr; `--pgn` also prints the fetched games as PGN on
//! stdout, so `coach import --pgn > games.pgn` stays a clean PGN file.

use crate::db;
use anyhow::{Context, Result, bail};
use coach_adapters::chesscom::ChessComSource;
use coach_adapters::lichess::LichessSource;
use coach_core::model::{LOCAL_USER, RawGame, UserId};
use coach_core::ports::Store;
use coach_core::sync::{Synced, sync_source};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time};

pub struct Args {
    pub lichess: Option<String>,
    pub chesscom: Option<String>,
    pub max: Option<u32>,
    pub since: Option<String>,
    pub config: PathBuf,
    pub db: Option<PathBuf>,
    pub pgn: bool,
    /// A PGN file to import as study games (Step 10w).
    pub file: Option<PathBuf>,
}

/// `now`, unix seconds, or `YYYY-MM-DD` (midnight UTC).
pub fn parse_since(text: &str, now: OffsetDateTime) -> Result<OffsetDateTime> {
    let text = text.trim();
    if text == "now" {
        return Ok(now);
    }
    // 1_000_000_000 is September 2001; smaller numbers are almost surely a mistyped date like 20260101
    if let Ok(secs) = text.parse::<i64>() {
        if secs < 1_000_000_000 {
            bail!(
                "--since {text} looks like a date without dashes; write it as YYYY-MM-DD (unix seconds start at 1000000000)"
            );
        }
        return OffsetDateTime::from_unix_timestamp(secs)
            .with_context(|| format!("{text} is not a valid unix time"));
    }
    let bad = || anyhow::anyhow!("--since must be `now`, unix seconds or YYYY-MM-DD, got {text:?}");
    let mut parts = text.split('-');
    let year: i32 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let month: u8 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let day: u8 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    if parts.next().is_some() {
        return Err(bad());
    }
    let date = Date::from_calendar_date(year, Month::try_from(month).map_err(|_| bad())?, day)
        .map_err(|_| bad())?;
    Ok(PrimitiveDateTime::new(date, Time::MIDNIGHT).assume_utc())
}

/// The contact address for the User-Agent: the config file's, else `COACH_CONTACT_EMAIL`.
pub fn contact_email(config_path: &Path, env_value: Option<String>) -> Result<String> {
    if config_path.exists() {
        let text = std::fs::read_to_string(config_path)
            .with_context(|| format!("cannot read {}", config_path.display()))?;
        let cfg = coach_adapters::config::config_from_toml(&text)
            .map_err(|e| anyhow::anyhow!("{}: {e}", config_path.display()))?;
        if let Some(email) = cfg.contact_email {
            return Ok(email);
        }
    }
    match env_value.filter(|e| !e.trim().is_empty()) {
        Some(email) => Ok(email),
        None => bail!(
            "no contact email. The sites ask for one in the User-Agent. Set contact_email in {} or COACH_CONTACT_EMAIL in the environment.",
            config_path.display()
        ),
    }
}

/// All the games as one PGN text, a blank line between games.
pub fn render(games: &[RawGame]) -> String {
    games
        .iter()
        .map(|g| g.pgn.trim_end().to_owned() + "\n\n")
        .collect()
}

async fn import<T: Store>(
    args: &Args,
    email: &str,
    since: Option<OffsetDateTime>,
    store: &T,
) -> Result<(Option<Synced>, Option<Synced>)> {
    // test hooks: point the sources at a local server instead of the real sites
    let lichess_url = std::env::var("COACH_LICHESS_URL").ok();
    let chesscom_url = std::env::var("COACH_CHESSCOM_URL").ok();
    let user = UserId(LOCAL_USER.into());
    let (mut from_lichess, mut from_chesscom) = (None, None);
    if let Some(name) = &args.lichess {
        let mut source = LichessSource::new(email).map_err(|e| anyhow::anyhow!("{e}"))?;
        if let Some(url) = &lichess_url {
            source = source.with_base_url(url);
        }
        if let Some(max) = args.max {
            source = source.with_max(max);
        }
        let done = sync_source(store, &user, &source, name, since, &|_| {}).await?;
        log_skipped(&done);
        eprintln!("{}", summary("lichess", &done));
        from_lichess = Some(done);
    }
    if let Some(name) = &args.chesscom {
        let mut source = ChessComSource::new(email).map_err(|e| anyhow::anyhow!("{e}"))?;
        if let Some(url) = &chesscom_url {
            source = source.with_base_url(url);
        }
        if let Some(max) = args.max {
            source = source.with_max(max as usize);
        }
        let done = sync_source(store, &user, &source, name, since, &|_| {}).await?;
        log_skipped(&done);
        eprintln!("{}", summary("chesscom", &done));
        from_chesscom = Some(done);
    }
    Ok((from_lichess, from_chesscom))
}

/// `RUST_LOG=debug` lists every game that could not be stored, with the reason.
fn log_skipped(done: &Synced) {
    for (game, reason) in &done.skipped_games {
        tracing::debug!(%game, %reason, "game not stored");
    }
}

/// `lichess: 3 new games (3 fetched, 0 skipped)`
pub fn summary(site: &str, done: &Synced) -> String {
    format!(
        "{site}: {} new games ({} fetched, {} skipped)",
        done.new, done.fetched, done.skipped
    )
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("coach import: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// `coach import --file <path>`: the games of a PGN file, saved as study games.
fn import_file(path: &Path, db_path: Option<&Path>) -> Result<()> {
    use coach_core::study::{ImportError, import_pgn};
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let report = runtime.block_on(async {
        let store = db::open(db_path).await?;
        import_pgn(
            &store,
            &UserId(LOCAL_USER.to_owned()),
            &text,
            OffsetDateTime::now_utc(),
        )
        .await
        .map_err(|e| match e {
            ImportError::Store(e) => anyhow::Error::new(e),
            other => anyhow::anyhow!("{other}"),
        })
    })?;
    eprintln!("{}: {}", path.display(), report.summary());
    Ok(())
}

fn try_run(args: &Args) -> Result<()> {
    if let Some(file) = &args.file {
        return import_file(file, args.db.as_deref());
    }
    if args.lichess.is_none() && args.chesscom.is_none() {
        bail!("give at least one of --lichess <user> or --chesscom <user>");
    }
    let since = args
        .since
        .as_deref()
        .map(|s| parse_since(s, OffsetDateTime::now_utc()))
        .transpose()?;
    let email = contact_email(&args.config, std::env::var("COACH_CONTACT_EMAIL").ok())?;
    // a current-thread runtime is enough here: the requests run one after another anyway
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (lichess, chesscom) = runtime.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        import(args, &email, since, &store).await
    })?;
    if args.pgn {
        let text = lichess
            .iter()
            .chain(&chesscom)
            .map(|d| render(&d.raw))
            .collect::<String>();
        let mut out = std::io::stdout().lock();
        // a closed pipe (for example `| head`) is not an error; a full disk or read-only target is
        match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
            Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
                return Err(anyhow::Error::new(e).context("cannot write the games to stdout"));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    #[test]
    fn s2_15_since_accepts_now_unix_seconds_and_dates() {
        assert_eq!(parse_since("now", now()).unwrap(), now());
        assert_eq!(
            parse_since("1767225600", now()).unwrap().unix_timestamp(),
            1_767_225_600
        );
        assert_eq!(
            parse_since("2026-01-01", now()).unwrap().unix_timestamp(),
            1_767_225_600
        );
        assert_eq!(
            parse_since(" 2026-01-01 ", now()).unwrap().unix_timestamp(),
            1_767_225_600
        );
    }

    #[test]
    fn s2_15_since_rejects_nonsense_with_a_hint() {
        // a compact date must not be read as unix seconds
        assert!(
            parse_since("20260101", now())
                .unwrap_err()
                .to_string()
                .contains("YYYY-MM-DD")
        );
        for bad in [
            "",
            "yesterday",
            "2026-13-01",
            "2026-02-30",
            "2026-01",
            "2026-01-01-01",
            "99999999999999999",
        ] {
            let e = parse_since(bad, now()).unwrap_err().to_string();
            assert!(
                e.contains("--since") || e.contains("unix time"),
                "{bad}: {e}"
            );
        }
    }

    #[test]
    fn s2_18_contact_email_comes_from_config_then_environment_then_errors() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("coach.toml");
        let missing = dir.path().join("none.toml");
        std::fs::write(&cfg, "contact_email = \"cfg@example.com\"\n").unwrap();
        assert_eq!(
            contact_email(&cfg, Some("env@example.com".into())).unwrap(),
            "cfg@example.com"
        );
        assert_eq!(
            contact_email(&missing, Some("env@example.com".into())).unwrap(),
            "env@example.com"
        );
        let none = contact_email(&missing, None).unwrap_err().to_string();
        assert!(
            none.contains("COACH_CONTACT_EMAIL") && none.contains("contact_email"),
            "{none}"
        );
        assert!(contact_email(&missing, Some("  ".into())).is_err());
        // a config without the key falls through to the environment
        std::fs::write(&cfg, "data_dir = \"x\"\n").unwrap();
        assert_eq!(
            contact_email(&cfg, Some("env@example.com".into())).unwrap(),
            "env@example.com"
        );
        // a broken config is reported, not ignored
        std::fs::write(&cfg, "contact_email = \"nope\"\n").unwrap();
        assert!(contact_email(&cfg, Some("env@example.com".into())).is_err());
    }

    fn raw(id: &str, secs: i64) -> RawGame {
        RawGame {
            source_id: id.into(),
            pgn: format!("[Event \"{id}\"]\n\n1. e4 *\n"),
            played_at: OffsetDateTime::from_unix_timestamp(secs).unwrap(),
        }
    }

    #[test]
    fn s2_14_render_separates_games_with_a_blank_line() {
        let text = render(&[raw("a", 1), raw("b", 2)]);
        assert_eq!(
            text,
            "[Event \"a\"]\n\n1. e4 *\n\n[Event \"b\"]\n\n1. e4 *\n\n"
        );
        assert_eq!(render(&[]), "");
    }

    #[test]
    fn s2_14_at_least_one_user_is_required() {
        let args = Args {
            lichess: None,
            chesscom: None,
            max: None,
            since: None,
            config: PathBuf::from("x"),
            db: None,
            pgn: false,
            file: None,
        };
        assert!(
            try_run(&args)
                .unwrap_err()
                .to_string()
                .contains("--lichess")
        );
    }

    #[test]
    fn s3_11_summary_names_the_site_and_counts() {
        let done = Synced {
            fetched: 5,
            new: 3,
            skipped: 2,
            ..Synced::default()
        };
        assert_eq!(
            summary("lichess", &done),
            "lichess: 3 new games (5 fetched, 2 skipped)"
        );
    }
}
