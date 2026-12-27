//! What a game knows about itself beyond its moves: how it ended, its speed, its opening
//! family and whose game it is (`docs/games.md`). Pure readers over the stored PGN, so old
//! rows can be filled in later without downloading anything.

use crate::model::{GameResult, Ply, SourceName, TimeControl};
use serde::{Deserialize, Serialize};
use shakmaty::Position;

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Termination {
    Checkmate,
    Resignation,
    Time,
    Abandoned,
    Stalemate,
    Repetition,
    InsufficientMaterial,
    FiftyMove,
    TimeoutVsInsufficient,
    Agreement,
    /// A draw that none of the other kinds explains (a Lichess draw by rule we cannot see).
    Draw,
    Unknown,
}

impl Termination {
    pub const ALL: [Termination; 12] = [
        Termination::Checkmate,
        Termination::Resignation,
        Termination::Time,
        Termination::Abandoned,
        Termination::Stalemate,
        Termination::Repetition,
        Termination::InsufficientMaterial,
        Termination::FiftyMove,
        Termination::TimeoutVsInsufficient,
        Termination::Agreement,
        Termination::Draw,
        Termination::Unknown,
    ];

    /// The text stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Termination::Checkmate => "checkmate",
            Termination::Resignation => "resignation",
            Termination::Time => "time",
            Termination::Abandoned => "abandoned",
            Termination::Stalemate => "stalemate",
            Termination::Repetition => "repetition",
            Termination::InsufficientMaterial => "insufficient_material",
            Termination::FiftyMove => "fifty_move",
            Termination::TimeoutVsInsufficient => "timeout_vs_insufficient",
            Termination::Agreement => "agreement",
            Termination::Draw => "draw",
            Termination::Unknown => "unknown",
        }
    }

    /// Reads the stored text back; anything unknown is `Unknown`.
    pub fn from_text(text: &str) -> Termination {
        Termination::ALL
            .into_iter()
            .find(|t| t.as_str() == text)
            .unwrap_or(Termination::Unknown)
    }

    /// The words shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Termination::Checkmate => "Checkmate",
            Termination::Resignation => "Resignation",
            Termination::Time => "On time",
            Termination::Abandoned => "Abandoned",
            Termination::Stalemate => "Stalemate",
            Termination::Repetition => "Repetition",
            Termination::InsufficientMaterial => "Insufficient material",
            Termination::FiftyMove => "50-move rule",
            Termination::TimeoutVsInsufficient => "Timeout vs insufficient material",
            Termination::Agreement => "Agreement",
            Termination::Draw => "Draw",
            Termination::Unknown => "Unknown",
        }
    }
}

/// How fast a game was: our own rule for both sites (`docs/games.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Speed {
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Daily,
    /// Played with no clock: the PGN says `TimeControl "-"` (Step 10ad).
    Unlimited,
    Unknown,
}

impl Speed {
    pub fn as_str(self) -> &'static str {
        match self {
            Speed::Bullet => "bullet",
            Speed::Blitz => "blitz",
            Speed::Rapid => "rapid",
            Speed::Classical => "classical",
            Speed::Daily => "daily",
            Speed::Unlimited => "unlimited",
            Speed::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Speed {
        [
            Speed::Bullet,
            Speed::Blitz,
            Speed::Rapid,
            Speed::Classical,
            Speed::Daily,
            Speed::Unlimited,
        ]
        .into_iter()
        .find(|s| s.as_str() == text)
        .unwrap_or(Speed::Unknown)
    }

    /// Estimated time = base + 40 x increment, in seconds. Under 3 minutes is Bullet, under 10
    /// Blitz, under 60 Rapid, else Classical. Correspondence is Daily, no clock is Unknown.
    pub fn of(time_control: TimeControl) -> Speed {
        match time_control {
            TimeControl::Clock {
                base_secs,
                increment_secs,
            } => {
                let estimated = u64::from(base_secs) + 40 * u64::from(increment_secs);
                match estimated {
                    0..=179 => Speed::Bullet,
                    180..=599 => Speed::Blitz,
                    600..=3599 => Speed::Rapid,
                    _ => Speed::Classical,
                }
            }
            TimeControl::Correspondence { .. } => Speed::Daily,
            TimeControl::Unknown => Speed::Unknown,
        }
    }

    /// "Rapid · 30 min": the speed with the base time in minutes (a clock game only).
    pub fn label(self, time_control: TimeControl) -> String {
        let name = match self {
            Speed::Bullet => "Bullet",
            Speed::Blitz => "Blitz",
            Speed::Rapid => "Rapid",
            Speed::Classical => "Classical",
            Speed::Daily => "Daily",
            Speed::Unlimited => "Unlimited",
            Speed::Unknown => "Unknown",
        };
        match time_control {
            TimeControl::Clock { base_secs, .. } if self != Speed::Unknown => {
                format!("{name} · {} min", base_secs.div_ceil(60))
            }
            _ => name.to_owned(),
        }
    }
}

/// Whose game it is. Study games never count in numbers about the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Origin {
    #[default]
    Own,
    Study,
    /// A game he played against the engine (Step 10k); never counts in his numbers.
    Engine,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Own => "own",
            Origin::Study => "study",
            Origin::Engine => "engine",
        }
    }

    /// Reads the stored text back. Text that is not an origin is `None`, never `Own`: a row of a
    /// kind this code does not know must not count as one of his own games (Step 10k).
    pub fn from_text(text: &str) -> Option<Origin> {
        match text {
            "own" => Some(Origin::Own),
            "study" => Some(Origin::Study),
            "engine" => Some(Origin::Engine),
            _ => None,
        }
    }
}

/// The stored facts about one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameDetails {
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    pub termination: Termination,
    pub speed: Speed,
    /// The opening name up to the first colon ("Sicilian Defense"); `None` when no name is known.
    pub opening_family: Option<String>,
    pub origin: Origin,
}

impl Default for GameDetails {
    fn default() -> Self {
        GameDetails {
            white_elo: None,
            black_elo: None,
            termination: Termination::Unknown,
            speed: Speed::Unknown,
            opening_family: None,
            origin: Origin::Own,
        }
    }
}

/// The family of an opening name: the part before the first colon, trimmed.
pub fn opening_family(name: &str) -> &str {
    name.split(':').next().unwrap_or("").trim()
}

/// How a game ended, from the PGN header, the result and the final position.
///
/// Chess.com writes it in words ("anna won by resignation", "Game drawn by repetition"); the
/// player name is never matched, only the wording. Lichess writes one short word ("Normal",
/// "Time forfeit", "Abandoned"), so for a normal ending the kind comes from the result and the
/// last position. A draw that no rule we can see explains is `Draw`; a game with no result is
/// `Unknown`.
pub fn termination_of(
    source: SourceName,
    pgn: &str,
    plies: &[Ply],
    result: GameResult,
) -> Termination {
    // the site is a hint only; both writing styles are tried so a file game also works
    let _ = source;
    let tag = crate::pgn::pgn_tag(pgn, "Termination").unwrap_or("");
    from_chesscom_words(tag, result)
        .or_else(|| from_lichess_word(tag))
        .or_else(|| from_position(plies, result))
        .unwrap_or(match result {
            GameResult::Draw => Termination::Draw,
            _ => Termination::Unknown,
        })
}

fn from_chesscom_words(tag: &str, result: GameResult) -> Option<Termination> {
    let t = tag.to_lowercase();
    if t.contains("drawn by") {
        let kind = if t.contains("timeout vs insufficient") {
            Termination::TimeoutVsInsufficient
        } else if t.contains("insufficient") {
            Termination::InsufficientMaterial
        } else if t.contains("stalemate") {
            Termination::Stalemate
        } else if t.contains("repetition") {
            Termination::Repetition
        } else if t.contains("50-move") || t.contains("50 move") {
            Termination::FiftyMove
        } else if t.contains("agreement") {
            Termination::Agreement
        } else {
            Termination::Draw
        };
        return Some(kind);
    }
    if !t.contains(" won ") {
        return None;
    }
    let decisive = matches!(result, GameResult::WhiteWins | GameResult::BlackWins);
    let kind = if t.contains("resignation") {
        Termination::Resignation
    } else if t.contains("checkmate") {
        Termination::Checkmate
    } else if t.contains("abandon") {
        Termination::Abandoned
    } else if t.contains("on time") {
        Termination::Time
    } else {
        return decisive.then_some(Termination::Unknown);
    };
    Some(kind)
}

fn from_lichess_word(tag: &str) -> Option<Termination> {
    match tag.trim().to_lowercase().as_str() {
        "time forfeit" => Some(Termination::Time),
        "abandoned" => Some(Termination::Abandoned),
        _ => None,
    }
}

/// The kind a finished game's last position gives away; `None` when it gives nothing away.
fn from_position(plies: &[Ply], result: GameResult) -> Option<Termination> {
    let last = plies.last()?;
    let pos = last.fen_before.after_uci(&last.uci)?.position()?;
    if pos.is_checkmate() {
        return Some(Termination::Checkmate);
    }
    if pos.is_stalemate() {
        return Some(Termination::Stalemate);
    }
    if pos.is_insufficient_material() {
        return Some(Termination::InsufficientMaterial);
    }
    match result {
        GameResult::Draw => Some(Termination::Draw),
        GameResult::WhiteWins | GameResult::BlackWins => Some(Termination::Resignation),
        GameResult::Unfinished => Some(Termination::Unknown),
    }
}

/// Reads every detail of a game from what is already known about it. The opening family comes
/// from our own book (`openings::detect`) so both sites get the same names; the site's own
/// `Opening` tag is the fallback when the book knows nothing.
pub fn read_details(
    source: SourceName,
    pgn: &str,
    plies: &[Ply],
    result: GameResult,
    time_control: TimeControl,
    elos: (Option<u16>, Option<u16>),
    origin: Origin,
) -> GameDetails {
    let family = crate::openings::detect(plies)
        .map(|(opening, _)| opening_family(opening.name).to_owned())
        .or_else(|| {
            crate::pgn::pgn_tag(pgn, "Opening")
                .map(|name| opening_family(name).to_owned())
                .filter(|f| !f.is_empty())
        });
    GameDetails {
        white_elo: elos.0,
        black_elo: elos.1,
        termination: termination_of(source, pgn, plies, result),
        speed: match Speed::of(time_control) {
            // "-" is the PGN's word for no clock; a missing tag stays unknown
            Speed::Unknown if crate::pgn::pgn_tag(pgn, "TimeControl") == Some("-") => {
                Speed::Unlimited
            }
            other => other,
        },
        opening_family: family,
        origin,
    }
}

/// The details of a game that is already stored, re-read from its PGN (the backfill for rows
/// saved before Step 10e). The origin is kept as it is.
pub fn details_of_stored(game: &crate::model::StoredGame) -> GameDetails {
    let elo =
        |name| crate::pgn::pgn_tag(&game.pgn, name).and_then(|v| v.trim().parse::<u16>().ok());
    read_details(
        game.source,
        &game.pgn,
        &game.plies,
        game.result,
        game.time_control,
        (elo("WhiteElo"), elo("BlackElo")),
        game.details.origin,
    )
}

/// The opening's code: the book's, from the same line its name comes from; the site's `ECO` tag only
/// when the book knows nothing (Step 10bk).
pub fn opening_code(pgn: &str, plies: &[Ply]) -> Option<String> {
    crate::openings::detect(plies)
        .map(|(opening, _)| opening.eco.to_owned())
        .or_else(|| crate::pgn::pgn_tag(pgn, "ECO").map(str::to_owned))
}

/// Takes the code of games saved before Step 10bk from the book, once. Idempotent and resumable like
/// [`backfill_details`]: each game is marked as it is saved. Returns how many games it looked at.
pub async fn backfill_codes<S: crate::ports::Store>(
    store: &S,
) -> Result<u32, crate::error::StoreError> {
    let mut checked = 0;
    loop {
        let batch = store.games_with_unchecked_code(BACKFILL_BATCH).await?;
        if batch.is_empty() {
            return Ok(checked);
        }
        for (id, game) in &batch {
            store
                .set_opening_code(*id, opening_code(&game.pgn, &game.plies).as_deref())
                .await?;
            checked += 1;
        }
    }
}

/// How many games the backfill reads from the store at a time.
const BACKFILL_BATCH: u32 = 200;

/// Fills in the details of games saved before Step 10e, from their stored PGN (no download).
/// Idempotent and resumable: it only touches games whose details were never read, each batch is
/// saved before the next is read, so a run that stops half way continues where it stopped, and a
/// second run changes nothing. Returns how many games it filled in.
pub async fn backfill_details<S: crate::ports::Store>(
    store: &S,
) -> Result<u32, crate::error::StoreError> {
    let mut filled = 0;
    loop {
        let batch = store.games_without_details(BACKFILL_BATCH).await?;
        if batch.is_empty() {
            return Ok(filled);
        }
        for (id, game) in &batch {
            store
                .set_game_details(*id, &details_of_stored(game))
                .await?;
            filled += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(termination: &str) -> String {
        format!("[Termination \"{termination}\"]\n")
    }

    /// Chess.com wording, taken from the real database with the player names replaced.
    #[test]
    fn s10e_1_chesscom_words_map_to_kinds() {
        let table = [
            (
                "anna won by resignation",
                GameResult::WhiteWins,
                Termination::Resignation,
            ),
            (
                "anna won by checkmate",
                GameResult::WhiteWins,
                Termination::Checkmate,
            ),
            (
                "anna won - game abandoned",
                GameResult::BlackWins,
                Termination::Abandoned,
            ),
            ("anna won on time", GameResult::WhiteWins, Termination::Time),
            (
                "Game drawn by stalemate",
                GameResult::Draw,
                Termination::Stalemate,
            ),
            (
                "Game drawn by repetition",
                GameResult::Draw,
                Termination::Repetition,
            ),
            (
                "Game drawn by agreement",
                GameResult::Draw,
                Termination::Agreement,
            ),
            (
                "Game drawn by insufficient material",
                GameResult::Draw,
                Termination::InsufficientMaterial,
            ),
            (
                "Game drawn by timeout vs insufficient material",
                GameResult::Draw,
                Termination::TimeoutVsInsufficient,
            ),
            (
                "Game drawn by the 50-move rule",
                GameResult::Draw,
                Termination::FiftyMove,
            ),
            ("something new", GameResult::Draw, Termination::Draw),
            ("something new", GameResult::WhiteWins, Termination::Unknown),
        ];
        for (text, result, want) in table {
            assert_eq!(
                termination_of(SourceName::ChessCom, &header(text), &[], result),
                want,
                "{text}"
            );
        }
    }

    /// A game as the tags and moves of a PGN: the final position is real.
    fn plies_of(moves: &str) -> Vec<Ply> {
        use shakmaty::{CastlingMode, EnPassantMode, Position, san::San, uci::UciMove};
        let mut pos = shakmaty::Chess::default();
        let mut out = Vec::new();
        for token in moves.split_whitespace().filter(|t| !t.ends_with('.')) {
            let mv = token.parse::<San>().unwrap().to_move(&pos).unwrap();
            out.push(Ply {
                san: token.to_owned(),
                uci: UciMove::from_move(mv, CastlingMode::Standard).to_string(),
                fen_before: crate::model::Fen(
                    shakmaty::fen::Fen::from_position(&pos, EnPassantMode::Legal).to_string(),
                ),
                clock_ms: None,
            });
            pos.play_unchecked(mv);
        }
        out
    }

    const FOOLS_MATE: &str = "1. f3 e5 2. g4 Qh4#";
    const STALEMATE: &str = "1. e3 a5 2. Qh5 Ra6 3. Qxa5 h5 4. h4 Rah6 5. Qxc7 f6 6. Qxd7+ Kf7 7. Qxb7 Qd3 8. Qxb8 Qh7 9. Qxc8 Kg6 10. Qe6";

    #[test]
    fn s10e_1_lichess_words_and_the_final_position() {
        let mate = plies_of(FOOLS_MATE);
        assert_eq!(mate.len(), 4);
        let l = SourceName::Lichess;
        assert_eq!(
            termination_of(l, &header("Normal"), &mate, GameResult::BlackWins),
            Termination::Checkmate
        );
        let quiet = plies_of("1. e4 e5 2. Nf3 Nc6");
        assert_eq!(
            termination_of(l, &header("Normal"), &quiet, GameResult::WhiteWins),
            Termination::Resignation
        );
        assert_eq!(
            termination_of(l, &header("Time forfeit"), &quiet, GameResult::WhiteWins),
            Termination::Time
        );
        assert_eq!(
            termination_of(l, &header("Abandoned"), &quiet, GameResult::WhiteWins),
            Termination::Abandoned
        );
        assert_eq!(
            termination_of(l, &header("Normal"), &quiet, GameResult::Draw),
            Termination::Draw,
            "a draw we cannot explain is just a draw"
        );
        let stale = plies_of(STALEMATE);
        assert_eq!(
            termination_of(l, &header("Normal"), &stale, GameResult::Draw),
            Termination::Stalemate
        );
        assert_eq!(
            termination_of(l, &header("Normal"), &quiet, GameResult::Unfinished),
            Termination::Unknown
        );
    }

    #[test]
    fn s10e_1_a_file_game_uses_either_site_style() {
        let f = SourceName::File;
        assert_eq!(
            termination_of(
                f,
                &header("bob won by resignation"),
                &[],
                GameResult::BlackWins
            ),
            Termination::Resignation
        );
        assert_eq!(
            termination_of(f, &header("Time forfeit"), &[], GameResult::BlackWins),
            Termination::Time
        );
        let mate = plies_of(FOOLS_MATE);
        assert_eq!(
            termination_of(f, "", &mate, GameResult::BlackWins),
            Termination::Checkmate
        );
    }

    #[test]
    fn s10e_1_termination_text_round_trips() {
        for t in Termination::ALL {
            assert_eq!(Termination::from_text(t.as_str()), t);
            assert!(!t.label().is_empty());
        }
        assert_eq!(Termination::from_text("nonsense"), Termination::Unknown);
    }

    fn clock(base_secs: u32, increment_secs: u32) -> TimeControl {
        TimeControl::Clock {
            base_secs,
            increment_secs,
        }
    }

    #[test]
    fn s10e_2_speed_table() {
        let table = [
            (clock(1800, 0), Speed::Rapid, "Rapid · 30 min"),
            (clock(600, 0), Speed::Rapid, "Rapid · 10 min"),
            (clock(900, 10), Speed::Rapid, "Rapid · 15 min"),
            (clock(300, 0), Speed::Blitz, "Blitz · 5 min"),
            (clock(60, 0), Speed::Bullet, "Bullet · 1 min"),
            (clock(180, 0), Speed::Blitz, "Blitz · 3 min"),
            (clock(120, 1), Speed::Bullet, "Bullet · 2 min"),
            (clock(120, 2), Speed::Blitz, "Blitz · 2 min"),
            (clock(179, 0), Speed::Bullet, "Bullet · 3 min"),
            (clock(599, 0), Speed::Blitz, "Blitz · 10 min"),
            (clock(3600, 0), Speed::Classical, "Classical · 60 min"),
            (clock(1800, 60), Speed::Classical, "Classical · 30 min"),
            (
                TimeControl::Correspondence {
                    secs_per_move: 86_400,
                },
                Speed::Daily,
                "Daily",
            ),
            (TimeControl::Unknown, Speed::Unknown, "Unknown"),
        ];
        for (tc, want, label) in table {
            assert_eq!(Speed::of(tc), want, "{tc:?}");
            assert_eq!(want.label(tc), label);
            assert_eq!(Speed::from_text(want.as_str()), want);
        }
        assert_eq!(Speed::from_text("???"), Speed::Unknown);
    }

    #[test]
    fn s10e_3_family_is_the_part_before_the_colon() {
        assert_eq!(
            opening_family("Sicilian Defense: Najdorf Variation"),
            "Sicilian Defense"
        );
        assert_eq!(opening_family("Saragossa Opening"), "Saragossa Opening");
        assert_eq!(opening_family("  Pirc Defense : Austrian "), "Pirc Defense");
        assert_eq!(opening_family(""), "");
    }

    #[test]
    fn s10k_origin_text_is_read_and_unknown_text_is_not_own() {
        assert_eq!(Origin::from_text("study"), Some(Origin::Study));
        assert_eq!(Origin::from_text("own"), Some(Origin::Own));
        assert_eq!(Origin::from_text("engine"), Some(Origin::Engine));
        // unknown text is not "own": it would count in his numbers (Step 10k)
        assert_eq!(Origin::from_text("anything"), None);
        assert_eq!(Origin::from_text(""), None);
        assert_eq!(Origin::default(), Origin::Own);
    }

    #[test]
    fn s10e_5_details_are_read_from_the_stored_pgn() {
        let pgn = "[WhiteElo \"1500\"]\n[BlackElo \"1612\"]\n[Termination \"Normal\"]\n[Opening \"Zukertort Opening: Something\"]\n\n1. f3 e5 2. g4 Qh4# 0-1\n";
        let plies = plies_of(FOOLS_MATE);
        let game = crate::model::StoredGame {
            user: crate::model::UserId("u".into()),
            source: SourceName::Lichess,
            source_id: "x".into(),
            pgn: pgn.into(),
            played_at: time::OffsetDateTime::UNIX_EPOCH,
            white: "a".into(),
            black: "b".into(),
            my_color: None,
            result: GameResult::BlackWins,
            time_control: clock(600, 0),
            my_rating: None,
            opening_eco: None,
            details: GameDetails {
                origin: Origin::Study,
                ..GameDetails::default()
            },
            plies,
        };
        let d = details_of_stored(&game);
        assert_eq!((d.white_elo, d.black_elo), (Some(1500), Some(1612)));
        assert_eq!(d.termination, Termination::Checkmate);
        assert_eq!(d.speed, Speed::Rapid);
        assert_eq!(d.origin, Origin::Study, "the origin is never re-guessed");
        // the book knows 1. f3 e5 2. g4 (Fool's Mate line) or nothing: either way a family or the tag
        assert!(d.opening_family.is_some());
        assert_eq!(
            details_of_stored(&game),
            d,
            "reading twice gives the same answer"
        );
    }

    #[test]
    fn s10i_mutants_every_label_and_text_is_the_word_shown() {
        use Termination::*;
        let words: Vec<&str> = Termination::ALL.iter().map(|t| t.label()).collect();
        assert!(words.iter().all(|w| !w.is_empty() && *w != "xyzzy"));
        assert_eq!(Checkmate.label(), "Checkmate");
        assert_eq!(Time.label(), "On time");
        assert_eq!(Origin::Own.as_str(), "own");
        assert_eq!(Origin::Study.as_str(), "study");
        for o in [Origin::Own, Origin::Study, Origin::Engine] {
            assert_eq!(Origin::from_text(o.as_str()), Some(o));
        }
    }

    #[test]
    fn s10i_mutants_an_unknown_speed_has_no_minutes() {
        let clock = TimeControl::Clock {
            base_secs: 300,
            increment_secs: 0,
        };
        assert_eq!(Speed::Blitz.label(clock), "Blitz · 5 min");
        assert_eq!(Speed::Unknown.label(clock), "Unknown");
        assert_eq!(Speed::Rapid.label(TimeControl::Unknown), "Rapid");
    }

    #[test]
    fn s10i_mutants_an_empty_opening_tag_is_no_family() {
        let read = |pgn: &str| {
            read_details(
                SourceName::Lichess,
                pgn,
                &[],
                GameResult::Draw,
                TimeControl::Unknown,
                (None, None),
                Origin::Own,
            )
            .opening_family
        };
        assert_eq!(read("[Opening \"\"]\n"), None);
        assert_eq!(
            read("[Opening \"Sicilian Defense: Najdorf\"]\n").as_deref(),
            Some("Sicilian Defense")
        );
        assert_eq!(read("[Event \"x\"]\n"), None);
    }

    #[test]
    fn s10_b4_7_only_a_dash_means_no_clock() {
        for (pgn, speed) in [
            ("[TimeControl \"-\"]\n\n*", Speed::Unlimited),
            ("[Event \"x\"]\n\n*", Speed::Unknown),
        ] {
            let details = read_details(
                SourceName::File,
                pgn,
                &[],
                GameResult::Unfinished,
                TimeControl::Unknown,
                (None, None),
                Origin::Own,
            );
            assert_eq!(details.speed, speed, "{pgn}");
        }
    }
}
