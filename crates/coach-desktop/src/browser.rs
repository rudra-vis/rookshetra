//! Opening a web page in the system browser: a game from the Games screen, or a link in the app's text.
//!
//! No plugin: the address is checked first (`coach_api::is_game_link`: only
//! `https://lichess.org/<id>` and `https://www.chess.com/game/<live|daily>/<id>`, letters and
//! digits only), then handed to the operating system's own opener as one argument, never through
//! a shell. The spawner is a parameter, so the tests run without opening anything.

use coach_api::ApiError;
use std::process::{Command, Stdio};

/// The program and arguments that open `url` on this system.
pub fn opener_command(url: &str) -> (&'static str, Vec<String>) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    (program, vec![url.to_owned()])
}

/// Starts the system opener for `url` and returns without waiting for the browser.
pub fn spawn_opener(program: &str, args: &[String]) -> std::io::Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // the opener exits at once; collecting it here keeps it from lingering as a zombie
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Runs `spawn` with the opener command for `url`, which has already been checked.
fn hand_over<F>(url: &str, spawn: F, instead: &str) -> Result<(), ApiError>
where
    F: FnOnce(&str, &[String]) -> std::io::Result<()>,
{
    let (program, args) = opener_command(url);
    spawn(program, &args).map_err(|e| {
        ApiError::new(
            "open_failed",
            format!("Cannot open your browser ({program}: {e}). {instead}"),
        )
    })
}

/// Refuses anything but the sites the app's own text links to (Step 10bi).
pub fn open_site_link<F>(url: &str, spawn: F) -> Result<(), ApiError>
where
    F: FnOnce(&str, &[String]) -> std::io::Result<()>,
{
    if !coach_api::is_site_link(url) {
        return Err(ApiError::new(
            "link_not_allowed",
            "Only the pages the app itself links to can be opened from here.",
        ));
    }
    hand_over(url, spawn, &format!("The address is {url}"))
}

/// Refuses anything but a game page, then runs `spawn` with the opener command.
// a generic `F: FnOnce` takes any closure, so a test passes one that records instead of opening a browser
pub fn open_game_link<F>(url: &str, spawn: F) -> Result<(), ApiError>
where
    F: FnOnce(&str, &[String]) -> std::io::Result<()>,
{
    if !coach_api::is_game_link(url) {
        return Err(ApiError::new(
            "link_not_allowed",
            "Only game pages on lichess.org and chess.com can be opened from here.",
        ));
    }
    hand_over(url, spawn, "Open the game from the site instead.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn s10g_10_a_game_page_is_handed_to_the_opener_as_one_argument() {
        let seen = RefCell::new(None);
        open_game_link("https://lichess.org/AbCd1234", |program, args| {
            *seen.borrow_mut() = Some((program.to_owned(), args.to_vec()));
            Ok(())
        })
        .unwrap();
        let (program, args) = seen.into_inner().unwrap();
        assert!(["xdg-open", "open", "explorer"].contains(&program.as_str()));
        assert_eq!(args, vec!["https://lichess.org/AbCd1234".to_owned()]);
    }

    #[test]
    fn s10bi_12_a_linked_site_is_opened_and_another_is_refused() {
        let seen = RefCell::new(Vec::new());
        let record = |_: &str, args: &[String]| {
            seen.borrow_mut().extend_from_slice(args);
            Ok(())
        };
        open_site_link("https://database.lichess.org/#puzzles", record).unwrap();
        let err = open_site_link("https://evil.example/x", record).unwrap_err();
        assert_eq!(err.code, "link_not_allowed");
        assert_eq!(
            seen.into_inner(),
            vec!["https://database.lichess.org/#puzzles"]
        );
    }

    #[test]
    fn s10g_10_anything_else_is_refused_and_nothing_is_started() {
        for url in [
            "https://evil.example/x",
            "https://lichess.org/AbCd1234?x=1",
            "file:///etc/passwd",
            "https://lichess.org/a;rm -rf ~",
            "--help",
            "",
        ] {
            let started = RefCell::new(false);
            let err = open_game_link(url, |_, _| {
                *started.borrow_mut() = true;
                Ok(())
            })
            .unwrap_err();
            assert_eq!(err.code, "link_not_allowed", "{url}");
            assert!(!started.into_inner(), "{url} must not start anything");
        }
    }

    #[test]
    fn s10g_10_a_missing_opener_is_a_plain_error_with_the_program_name() {
        let err = open_game_link("https://www.chess.com/game/live/123", |_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no such file",
            ))
        })
        .unwrap_err();
        assert_eq!(err.code, "open_failed");
        assert!(err.message.contains("no such file"), "{}", err.message);
    }
}
