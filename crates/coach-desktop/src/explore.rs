//! The Explore window (Step 10j): which label a new window gets, what its title and address are.
//! Pure functions, so they are tested without a window; `main.rs` builds the window itself.

use coach_api::ApiError;
use coach_api::screens::ExploreStart;

/// How many Explore windows can be open at once; the capability file lists the same labels.
pub const MAX_EXPLORE_WINDOWS: usize = 4;

/// The one place that decides whether an Explore window may open now, and under which label.
/// `open` are the labels of the windows that exist. Step 10af adds the No assist lock here.
pub fn guard_open_explore(open: &[String]) -> Result<String, ApiError> {
    (1..=MAX_EXPLORE_WINDOWS)
        .map(|n| format!("explore-{n}"))
        .find(|label| !open.contains(label))
        .ok_or_else(|| {
            ApiError::new(
                "too_many_windows",
                "Close an Explore window first: four are open.",
            )
        })
}

/// Text safe inside an address: everything but letters, digits and `-_.~` becomes `%XX`.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The address of the screen an Explore window shows (HashRouter route `/explore`).
pub fn explore_url(start: &ExploreStart) -> String {
    let mut url = format!(
        "index.html#/explore?fen={}&side={}&title={}",
        encode(&start.fen),
        encode(&start.side),
        encode(&start.title),
    );
    if !start.line.is_empty() {
        url.push_str("&line=");
        url.push_str(&encode(&start.line.join(",")));
    }
    if let Some(played) = &start.played {
        url.push_str("&played=");
        url.push_str(&encode(played));
    }
    if let Some(history) = &start.history {
        url.push_str("&start=");
        url.push_str(&encode(&history.start));
        url.push_str("&moves=");
        url.push_str(&encode(&history.moves.join(",")));
    }
    if let Some(part) = &start.part {
        url.push_str("&part=");
        url.push_str(&encode(part));
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> ExploreStart {
        ExploreStart {
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_owned(),
            line: vec!["d2d4".to_owned(), "d7d5".to_owned()],
            played: Some("e2e4".to_owned()),
            side: "white".to_owned(),
            title: "Explore: vs Rival & Co, move 22".to_owned(),
            history: None,
            part: None,
        }
    }

    #[test]
    fn s10ax_the_address_carries_the_place_the_window_was_opened_from() {
        assert!(!explore_url(&start()).contains("&part="));
        let told = ExploreStart {
            part: Some("games".to_owned()),
            ..start()
        };
        assert!(
            explore_url(&told).ends_with("&part=games"),
            "{}",
            explore_url(&told)
        );
    }

    #[test]
    fn s10am_9_the_address_carries_the_moves_that_led_to_the_position() {
        assert!(!explore_url(&start()).contains("&start="));
        let told = ExploreStart {
            history: Some(coach_api::screens::MoveHistory {
                start: "8/8/8/8/8/8/8/K6k w - - 0 1".to_owned(),
                moves: vec!["a1a2".to_owned(), "h1h2".to_owned()],
            }),
            ..start()
        };
        let url = explore_url(&told);
        assert!(url.contains("&start=8%2F8%2F8"), "{url}");
        assert!(url.ends_with("&moves=a1a2%2Ch1h2"), "{url}");
    }

    #[test]
    fn s10j_explore_url_carries_every_part_and_escapes_the_text() {
        let url = explore_url(&start());
        assert_eq!(
            url,
            "index.html#/explore?fen=rnbqkbnr%2Fpppppppp%2F8%2F8%2F8%2F8%2FPPPPPPPP%2FRNBQKBNR%20w%20KQkq%20-%200%201\
             &side=white&title=Explore%3A%20vs%20Rival%20%26%20Co%2C%20move%2022&line=d2d4%2Cd7d5&played=e2e4"
        );
        // no raw space, ampersand or slash from the values can break the address apart
        let query = url.split_once('?').unwrap().1;
        assert_eq!(query.matches('&').count(), 4, "{query}");
        assert!(!query.contains(' ') && !query.contains('/'));
    }

    #[test]
    fn s10j_explore_url_leaves_out_an_empty_line_and_no_played_move() {
        let mut s = start();
        s.line.clear();
        s.played = None;
        let url = explore_url(&s);
        assert!(!url.contains("line=") && !url.contains("played="), "{url}");
    }

    #[test]
    fn s10j_explore_url_escapes_non_ascii_names_as_utf8() {
        let mut s = start();
        s.title = "Explore: vs Zoë".to_owned();
        assert!(explore_url(&s).contains("Zo%C3%AB"));
    }

    #[test]
    fn s10j_the_capability_file_lists_exactly_the_windows_the_guard_can_hand_out() {
        let file = include_str!("../capabilities/default.json");
        let json: serde_json::Value = serde_json::from_str(file).unwrap();
        let listed: Vec<&str> = json["windows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w.as_str())
            .collect();
        let mut wanted = vec!["main".to_owned()];
        wanted.extend((1..=MAX_EXPLORE_WINDOWS).map(|n| format!("explore-{n}")));
        assert_eq!(listed, wanted);
        // nothing beyond what the main window may do
        assert_eq!(json["permissions"], serde_json::json!(["core:default"]));
    }

    #[test]
    fn s10j_the_guard_hands_out_the_lowest_free_label_and_refuses_a_fifth() {
        assert_eq!(guard_open_explore(&[]).unwrap(), "explore-1");
        let open = |labels: &[&str]| labels.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // a closed window's label is used again; other windows do not matter
        assert_eq!(
            guard_open_explore(&open(&["main", "explore-1", "explore-3"])).unwrap(),
            "explore-2"
        );
        let full = open(&["explore-1", "explore-2", "explore-3", "explore-4"]);
        let err = guard_open_explore(&full).unwrap_err();
        assert_eq!(err.code, "too_many_windows");
        assert!(err.message.contains("Close an Explore window first"));
    }
}
