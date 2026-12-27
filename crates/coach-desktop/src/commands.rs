//! What the UI can ask for. Each function is generic over the ports, so tests run them against the
//! fakes without a window; `main.rs` registers thin Tauri commands that call `AppState`, which
//! calls these. The names mirror the `ApiClient` methods.

use coach_api::screens::PuzzleFacts;
use coach_api::screens::{
    AnalysisProgress, AnalysisSummary, Dashboard, DrillAnswer, DrillLineRow, DrillLineView,
    DrillLines, FamilyView, GameReview, LegalMove, LessonRow, LessonView, MapContext, MoveHistory,
    MoveMapView, OpeningFamilies, OpeningRow, OpeningTree, PuzzleAnswer, PuzzleHint, PuzzleList,
    PuzzleSolution, PuzzleView, Trap, WeaknessProfile, date_text, legal_moves as legal_moves_of,
    move_map_view, puzzle_list,
};
use coach_api::screens::{FromGame, PlayedFromRow};
use coach_api::screens::{MomentFacets, MomentList, ProgressPage};
use coach_api::{
    ApiError, GameCard, GameCardList, GameList, GamePage, GameSummary, ImportProgress,
    ImportSummary, PgnImportResult, Settings, Site, SiteFailure, SiteSummary,
};
use coach_core::analysis::{self, analyse_game};
use coach_core::details::Speed;
use coach_core::error::SourceError;
use coach_core::levels::{Outcome, shown_player};
use coach_core::model::Page;
use coach_core::model::{
    Color, Eval, Fen, GameId, Limits, Look, PlyEval, Puzzle, PuzzleId, ReviewItem, SourceName,
    StoredGame, Strength, UserId,
};
use coach_core::movefacts::MoveFacts;
use coach_core::ports::{Engine, GameSource, Store};
use coach_core::puzzles::{
    self, PuzzleError, Verdict, build_puzzles, build_variants, reply_move, solver_moves, step_fen,
    step_move,
};
use coach_core::review::{self, MAX_MISSES};
use coach_core::sync::{SyncError, SyncEvent, sync_source};
use coach_core::winchance::Thresholds;
use time::{Date, OffsetDateTime};

fn site_label(site: SourceName) -> &'static str {
    match site {
        SourceName::Lichess => "Lichess",
        SourceName::ChessCom => "Chess.com",
        SourceName::File => "PGN file",
        SourceName::Engine => "Played here",
    }
}

/// A sentence for the person for each way an import can fail.
pub fn api_error(e: &SyncError) -> ApiError {
    match e {
        SyncError::Fetch { site, user, cause } => match cause {
            SourceError::UserNotFound(_) => ApiError::new(
                "user_not_found",
                format!(
                    "{} has no player called {user}. Check the spelling.",
                    site_label(*site)
                ),
            ),
            SourceError::RateLimited { retry_after_secs } => ApiError::new(
                "rate_limited",
                format!(
                    "{} asked us to slow down. Try again in {retry_after_secs} seconds.",
                    site_label(*site)
                ),
            ),
            SourceError::Failed(why) => ApiError::new(
                "source_failed",
                format!("{} did not answer: {why}", site_label(*site)),
            ),
        },
        SyncError::Save { .. } | SyncError::Store(_) => {
            ApiError::new("store_failed", format!("Cannot save your games: {e}"))
        }
    }
}

/// The address sites get in the User-Agent: the saved one, else the environment's.
pub fn contact_email(settings: &Settings, env_value: Option<String>) -> Result<String, ApiError> {
    if !settings.contact_email.is_empty() {
        return Ok(settings.contact_email.clone());
    }
    env_value.filter(|v| !v.trim().is_empty()).ok_or_else(|| {
        ApiError::new(
            "no_contact_email",
            "Lichess and Chess.com ask for an email address they can reach if something goes wrong. \
             Enter yours in Settings (it is sent only to them).",
        )
    })
}

/// The user's games, most recently imported first, `page.limit` of them after `page.offset`.
pub async fn list_games<S: Store>(
    store: &S,
    user: &UserId,
    page: GamePage,
) -> Result<GameList, ApiError> {
    let failed = |e: coach_core::error::StoreError| {
        ApiError::new("store_failed", format!("Cannot read your games: {e}"))
    };
    let ids = store.game_ids(user).await.map_err(failed)?;
    let total = u32::try_from(ids.len()).unwrap_or(u32::MAX);
    let mut games = Vec::new();
    for id in ids
        .iter()
        .rev()
        .skip(page.offset as usize)
        .take(page.limit as usize)
    {
        let game = store.game(user, *id).await.map_err(failed)?;
        games.push(GameSummary::from_stored(id.0, &game));
    }
    Ok(GameList { games, total })
}

/// For a saved game against Easy, Mid or Best, the level and what played it (Step 10as), from
/// what was kept with the game.
async fn played_with<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
) -> Result<Option<String>, ApiError> {
    let info = store
        .engine_game(user, GameId(id))
        .await
        .map_err(store_failed)?;
    Ok(info.and_then(|i| coach_core::levels::played_with(i.level, i.human_engine)))
}

/// The number of the move that led to the position after `ply` half-moves; 0 at the start.
fn move_of(game: &StoredGame, ply: u32) -> u32 {
    ply.checked_sub(1)
        .and_then(|p| game.plies.get(p as usize))
        .map_or(0, |m| coach_core::play::move_number(&m.fen_before))
}

/// The game this one was played from, when it is still there (Step 10aw).
async fn played_from_game<S: Store>(
    store: &S,
    user: &UserId,
    id: GameId,
) -> Result<Option<FromGame>, ApiError> {
    let info = store.engine_game(user, id).await.map_err(store_failed)?;
    let Some((source, ply)) = info.and_then(|i| i.from_game.zip(i.from_ply)) else {
        return Ok(None);
    };
    let game = match store.game(user, source).await {
        Ok(game) => game,
        Err(coach_core::error::StoreError::NotFound(_)) => return Ok(None),
        Err(e) => return Err(store_failed(e)),
    };
    Ok(Some(FromGame {
        game_id: source.0,
        ply,
        move_number: move_of(&game, ply),
        game: format!(
            "{} vs {}",
            shown_player(&game.white),
            shown_player(&game.black)
        ),
        date: game.played_at.date().to_string(),
    }))
}

/// The games played from positions of this one, in move order (Step 10aw).
async fn games_played_from<S: Store>(
    store: &S,
    user: &UserId,
    id: GameId,
    game: &StoredGame,
) -> Result<Vec<PlayedFromRow>, ApiError> {
    let games = store
        .engine_games_from(user, id)
        .await
        .map_err(store_failed)?;
    Ok(games
        .into_iter()
        .map(|g| {
            let outcome = match coach_core::endgames::outcome_for(g.result, g.my_color) {
                Some(Outcome::Win) => "you won",
                Some(Outcome::Draw) => "you drew",
                Some(Outcome::Loss) => "you lost",
                None => "not finished",
            };
            PlayedFromRow {
                game_id: g.id.0,
                ply: g.ply,
                move_number: move_of(game, g.ply),
                side: match g.my_color {
                    Color::White => "white",
                    Color::Black => "black",
                }
                .to_owned(),
                level_label: coach_core::levels::label(g.level),
                outcome: outcome.to_owned(),
                date: g.played_at.date().to_string(),
            }
        })
        .collect())
}

/// Names what played each of the cards' games against the engine.
async fn name_players<S: Store>(
    store: &S,
    user: &UserId,
    cards: &mut [GameCard],
) -> Result<(), ApiError> {
    for card in cards.iter_mut().filter(|c| c.engine) {
        card.played_with = played_with(store, user, card.id).await?;
    }
    Ok(())
}

/// One page of the user's games as cards, most recently imported first, in one Store call.
/// `failed` are the games whose analysis failed in this run: their cards say so.
pub async fn list_game_cards<S: Store>(
    store: &S,
    user: &UserId,
    page: GamePage,
    failed: &[GameId],
) -> Result<GameCardList, ApiError> {
    let failed_err = |e: coach_core::error::StoreError| {
        ApiError::new("store_failed", format!("Cannot read your games: {e}"))
    };
    let total =
        u32::try_from(store.game_ids(user).await.map_err(failed_err)?.len()).unwrap_or(u32::MAX);
    let data = store
        .game_cards(
            user,
            coach_core::model::Page {
                offset: page.offset,
                limit: page.limit,
            },
        )
        .await
        .map_err(failed_err)?;
    let mut cards: Vec<GameCard> = data
        .iter()
        .map(|d| GameCard::from_data(d, failed.contains(&d.id)))
        .collect();
    name_players(store, user, &mut cards).await?;
    Ok(GameCardList { cards, total })
}

/// One page of the user's study games as cards, newest first, with how many there are.
pub async fn list_study_cards<S: Store>(
    store: &S,
    user: &UserId,
    page: GamePage,
    failed: &[GameId],
) -> Result<GameCardList, ApiError> {
    let found = store
        .study_cards(
            user,
            coach_core::model::Page {
                offset: page.offset,
                limit: page.limit,
            },
        )
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot read your study games: {e}")))?;
    Ok(GameCardList {
        cards: found
            .cards
            .iter()
            .map(|d| GameCard::from_data(d, failed.contains(&d.id)))
            .collect(),
        total: found.total,
    })
}

/// Searches the user's games with plain words (Step 10h): one page of cards, the total, and what
/// each word turned into. `ctx` carries today's date and the user's time zone, so a test can fix
/// them. Words that are not understood are returned, never dropped.
pub async fn search_games<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
    ctx: &coach_core::search::SearchContext,
    page: GamePage,
    sort: &str,
    failed: &[GameId],
) -> Result<coach_api::GameSearchResult, ApiError> {
    let mut query = coach_core::search::parse(text, ctx);
    query.sort = coach_core::search::Sort::from_key(sort);
    let found = store
        .search_games(
            user,
            &query,
            coach_core::model::Page {
                offset: page.offset,
                limit: page.limit,
            },
        )
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot search your games: {e}")))?;
    let mut cards: Vec<GameCard> = found
        .cards
        .iter()
        .map(|d| GameCard::from_data(d, failed.contains(&d.id)))
        .collect();
    name_players(store, user, &mut cards).await?;
    Ok(coach_api::GameSearchResult {
        cards,
        total: found.total,
        view: query.view.as_str().to_owned(),
        understood: query.filters.iter().map(|f| f.describe()).collect(),
        not_understood: query.unknown,
    })
}

/// The counts behind the filter panel for a search (Step 10ab).
pub async fn search_facets<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
    ctx: &coach_core::search::SearchContext,
) -> Result<coach_api::SearchFacets, ApiError> {
    let query = coach_core::search::parse(text, ctx);
    let facets = store
        .search_facets(user, &query, ctx)
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot count your games: {e}")))?;
    Ok(coach_api::SearchFacets::from_core(&facets, &query))
}

/// Imports the text of a PGN file as study games (Step 10w). `now` stands in for a game with no
/// date. A file that is too big, has too many games or has none saves nothing.
pub async fn import_pgn_file<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
    now: OffsetDateTime,
) -> Result<PgnImportResult, ApiError> {
    use coach_core::study::{ImportError, import_pgn};
    match import_pgn(store, user, text, now).await {
        Ok(report) => Ok(PgnImportResult::from_report(&report)),
        Err(e @ ImportError::TooLarge(_)) => Err(ApiError::new(
            "file_too_large",
            format!("{e}. Split the file and import the parts one at a time."),
        )),
        Err(e @ ImportError::TooMany(_)) => Err(ApiError::new(
            "too_many_games",
            format!("{e}. Split the file and import the parts one at a time."),
        )),
        Err(e @ ImportError::NoGames) => Err(ApiError::new(
            "no_games_in_file",
            format!("{e}. Pick a .pgn file with at least one game."),
        )),
        Err(ImportError::Store(e)) => Err(ApiError::new(
            "store_failed",
            format!("Cannot save the games: {e}"),
        )),
    }
}

async fn import_site<S: Store, G: GameSource, P: Fn(ImportProgress) + Sync>(
    site: Site,
    store: &S,
    user: &UserId,
    source: &G,
    name: &str,
    on_progress: &P,
) -> Result<SiteSummary, ApiError> {
    on_progress(ImportProgress::Fetching { site });
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let on_event = |e: SyncEvent| {
        on_progress(match e {
            SyncEvent::Fetched { total } => ImportProgress::Fetched {
                site,
                total: count(total),
            },
            SyncEvent::Saved { done, total } => ImportProgress::Saving {
                site,
                done: count(done),
                total: count(total),
            },
        });
    };
    let done = sync_source(store, user, source, name, None, &on_event)
        .await
        .map_err(|e| api_error(&e))?;
    Ok(SiteSummary {
        site,
        fetched: count(done.fetched),
        new: count(done.new),
        skipped: count(done.skipped),
    })
}

/// Imports the sites that have a name in `settings`, one after the other, reporting progress.
/// A site that fails does not stop the others: the games that were saved stay saved, and the
/// failure is listed in the summary. When every site fails, the first failure is the error.
/// Does not send the final `Finished` or `Failed` event; the caller does, with the result.
pub async fn run_import<S, L, C, P>(
    store: &S,
    user: &UserId,
    settings: &Settings,
    lichess: &L,
    chesscom: &C,
    on_progress: &P,
) -> Result<ImportSummary, ApiError>
where
    S: Store,
    L: GameSource,
    C: GameSource,
    P: Fn(ImportProgress) + Sync,
{
    let mut summary = ImportSummary::default();
    if !settings.lichess_username.is_empty() {
        let result = import_site(
            Site::Lichess,
            store,
            user,
            lichess,
            &settings.lichess_username,
            on_progress,
        )
        .await;
        record(&mut summary, Site::Lichess, result);
    }
    if !settings.chesscom_username.is_empty() {
        let result = import_site(
            Site::ChessCom,
            store,
            user,
            chesscom,
            &settings.chesscom_username,
            on_progress,
        )
        .await;
        record(&mut summary, Site::ChessCom, result);
    }
    match (summary.sites.is_empty(), summary.failures.first()) {
        (true, None) => Err(ApiError::new(
            "no_username",
            "Enter your Lichess or Chess.com name first.",
        )),
        (true, Some(first)) => Err(first.error.clone()),
        (false, _) => Ok(summary),
    }
}

fn record(summary: &mut ImportSummary, site: Site, result: Result<SiteSummary, ApiError>) {
    match result {
        Ok(done) => summary.sites.push(done),
        Err(error) => summary.failures.push(SiteFailure { site, error }),
    }
}

fn store_failed(e: coach_core::error::StoreError) -> ApiError {
    ApiError::new("store_failed", format!("Cannot read your data: {e}"))
}

/// Every game of the user with its saved engine scores (empty when never analysed).
pub async fn games_with_evals<S: Store>(
    store: &S,
    user: &UserId,
) -> Result<Vec<(GameId, StoredGame, Vec<PlyEval>)>, ApiError> {
    let mut out = Vec::new();
    for id in store.game_ids(user).await.map_err(store_failed)? {
        let game = store.game(user, id).await.map_err(store_failed)?;
        let evals = store.ply_evals(id).await.map_err(store_failed)?;
        out.push((id, game, evals));
    }
    Ok(out)
}

/// One game, move by move, with the labels `coach report` would give.
pub async fn review_game<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    thresholds: &Thresholds,
) -> Result<GameReview, ApiError> {
    let game_id = GameId(id);
    let game = store.game(user, game_id).await.map_err(|e| match e {
        coach_core::error::StoreError::NotFound(_) => ApiError::new(
            "game_not_found",
            "That game is not in your list any more. Go back to your games and pick another.",
        ),
        other => store_failed(other),
    })?;
    let evals = store.ply_evals(game_id).await.map_err(store_failed)?;
    let mut review = GameReview::build(game_id, &game, &evals, thresholds);
    if review.game.engine {
        review.played_with = played_with(store, user, id).await?;
        review.from = played_from_game(store, user, game_id).await?;
    }
    review.played_from = games_played_from(store, user, game_id, &game).await?;
    review.starred = store
        .starred_games(user)
        .await
        .map_err(store_failed)?
        .contains(&game_id);
    if !review.analysed {
        // games the queue reaches first: the ones before this game in its order
        let queue = store.games_to_analyse(user).await.map_err(store_failed)?;
        review.queue_ahead = queue
            .iter()
            .position(|q| q.id == game_id)
            .and_then(|n| u32::try_from(n).ok());
    }
    Ok(review)
}

/// A part of a file name from a player's name: letters, digits, `-` and `_`.
fn file_word(name: &str) -> String {
    // two names, a date and an id must fit a file name's 255 bytes, so the cap counts bytes
    let mut word = String::new();
    for c in name.chars() {
        let c = if c.is_alphanumeric() || c == '-' {
            c
        } else {
            '_'
        };
        if word.len() + c.len_utf8() > 80 {
            break;
        }
        word.push(c);
    }
    if word.is_empty() {
        "unknown".to_owned()
    } else {
        word
    }
}

/// Deletes one game with its analysis, puzzles and reviews (Step 10ax). A site game stays deleted
/// when the games are fetched again.
pub async fn delete_game<S: Store>(store: &S, user: &UserId, id: i64) -> Result<(), ApiError> {
    store
        .delete_game(user, GameId(id))
        .await
        .map_err(|e| match e {
            coach_core::error::StoreError::NotFound(_) => ApiError::new(
                "game_not_found",
                "That game is not in your list any more. Go back to your games and pick another.",
            ),
            other => store_failed(other),
        })
}

/// Writes one game's stored PGN to `<dir>/<white>-vs-<black>-<date>-<id>.pgn` (Step 10aw) and
/// gives back where it went. A file that is there already is kept: the next one gets -2, -3.
pub async fn save_pgn<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    dir: &std::path::Path,
) -> Result<String, ApiError> {
    use std::io::Write;
    let game = store.game(user, GameId(id)).await.map_err(|e| match e {
        coach_core::error::StoreError::NotFound(_) => ApiError::new(
            "game_not_found",
            "That game is not in your list any more. Go back to your games and pick another.",
        ),
        other => store_failed(other),
    })?;
    let failed = |e: std::io::Error| {
        ApiError::new(
            "pgn_not_saved",
            format!("The PGN could not be saved in {}: {e}", dir.display()),
        )
    };
    std::fs::create_dir_all(dir).map_err(failed)?;
    let name = format!(
        "{}-vs-{}-{}-{id}",
        file_word(&game.white),
        file_word(&game.black),
        game.played_at.date()
    );
    for n in 1..1_000 {
        let path = dir.join(match n {
            1 => format!("{name}.pgn"),
            n => format!("{name}-{n}.pgn"),
        });
        // Lx: create_new fails when the file is there, so nothing is ever written over
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(game.pgn.as_bytes()).map_err(failed)?;
                return Ok(path.display().to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err(ApiError::new(
        "pgn_not_saved",
        format!(
            "There are too many copies of that game in {}.",
            dir.display()
        ),
    ))
}

/// The legal moves of a position, for the board.
pub fn legal_moves(fen: &str) -> Result<Vec<LegalMove>, ApiError> {
    let fen = Fen(fen.to_owned());
    if !fen.is_legal_position() {
        return Err(ApiError::new(
            "bad_position",
            "That position is not a legal chess position.",
        ));
    }
    Ok(legal_moves_of(&fen))
}

/// The position a move map is asked for, with what is known about how it was reached.
#[derive(Debug, Clone, Copy)]
pub struct MapAsk<'a> {
    pub fen: &'a str,
    /// The game and ply, for the Miss rule.
    pub context: Option<MapContext>,
    /// The moves that led here, so a repetition counts (Step 10am).
    pub history: Option<&'a MoveHistory>,
}

/// The move map of a position (Step 10d): the saved one when this position was searched at this
/// depth before, else one search of every legal move, saved for next time. `context` says where in
/// which game the position is, so the opponent's last move can count for the Miss rule.
pub async fn move_map<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    asked: MapAsk<'_>,
    depth: u8,
    thresholds: &Thresholds,
) -> Result<MoveMapView, ApiError> {
    use coach_core::labels::first_mover;
    use coach_core::movemap::{OpponentMove, analyse_map, analyse_map_after, previous_for};
    use coach_core::winchance::GradeThresholds;
    let MapAsk {
        fen,
        context,
        history,
    } = asked;
    let fen = Fen(fen.to_owned());
    if !fen.is_legal_position() {
        return Err(ApiError::new(
            "bad_position",
            "That position is not a legal chess position.",
        ));
    }
    let t = GradeThresholds {
        labels: *thresholds,
        ..GradeThresholds::default()
    };
    // the opponent's last move comes from the game's saved scores; without them the Miss rule is off
    let (previous, game_book): (Option<OpponentMove>, Option<bool>) = match context {
        Some(c) => {
            let id = GameId(c.game_id);
            let game = store.game(user, id).await.map_err(store_failed)?;
            let rows = store.ply_evals(id).await.map_err(store_failed)?;
            // the context only counts when it really is this position of this game
            let here = game
                .plies
                .get(c.ply as usize)
                .map(|p| p.fen_before.position_key());
            if here.as_deref() == Some(fen.position_key().as_str()) {
                // the game is still in the book at this position until the book line ends
                let in_book = (c.ply as usize) <= coach_core::openings::book_plies(&game.plies);
                (
                    previous_for(&rows, &game.plies, first_mover(&game.plies), c.ply, &t),
                    Some(in_book),
                )
            } else {
                (None, None)
            }
        }
        None => (None, None),
    };
    // in a game, until the book line ends; outside a game, the position itself says
    // a position the book knows counts too, so a transposition gives the same answer with or without a game
    let in_book = game_book.unwrap_or(false) || coach_core::openings::in_book_position(&fen);
    let key = fen.position_key();
    // the moves count only when they end at this position, and matter once one has repeated
    let told = history.and_then(|h| {
        let positions = coach_core::history::replay(&Fen(h.start.clone()), &h.moves).ok()?;
        let here = positions.last()?.position_key() == key;
        let repeats = coach_core::history::first_repeat(&positions).is_some();
        (here && repeats).then_some((positions, &h.moves))
    });
    // a saved map is of the position alone: it neither answers nor keeps a search that saw more
    let saved = match told {
        Some(_) => None,
        None => store.move_map(&key, depth).await.map_err(store_failed)?,
    };
    if let Some(lines) = saved {
        return Ok(move_map_view(
            &fen,
            &lines,
            previous.as_ref(),
            in_book,
            &t,
            depth,
            true,
        ));
    }
    let found = match &told {
        Some((positions, moves)) => analyse_map_after(engine, positions, moves, depth).await,
        None => analyse_map(engine, &fen, depth).await,
    };
    let lines = found.map_err(|e| {
        ApiError::new(
            "engine_failed",
            format!(
                "The chess engine (Stockfish) did not work: {e}. Reinstall Rookshetra, or set COACH_STOCKFISH to its path."
            ),
        )
    })?;
    // a map with a move missing is shown but not kept: kept, it would be served for ever
    if told.is_none() && !lines.is_empty() && lines.len() == fen.legal_ucis().len() {
        store
            .save_move_map(&key, depth, &lines)
            .await
            .map_err(store_failed)?;
    }
    Ok(move_map_view(
        &fen,
        &lines,
        previous.as_ref(),
        in_book,
        &t,
        depth,
        false,
    ))
}

/// What the engine said after a capture, by the position after it and the depth: a question is
/// asked once per run (Step 10bq).
pub type TakeCache = std::sync::Mutex<std::collections::HashMap<(String, u8), (Eval, Vec<String>)>>;

/// How much deeper than the game's own analysis a capture is searched. It is one position, and the
/// two extra moves name what is lost more often than "leaves the king open" (measured on 60 questions
/// of real games: 8 instead of 5; 0.3 s became 0.7 s).
const TAKE_DEEPER: u8 = 2;

/// Why the capture that looks free after move `ply` of the game is not (Step 10bq); `None` when
/// nothing looks free, when it can be taken, or when the line shows no reason.
pub async fn can_take<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    (id, ply): (i64, u32),
    thresholds: &Thresholds,
    known: &TakeCache,
) -> Result<Option<Trap>, ApiError> {
    use coach_core::bait;
    let game_id = GameId(id);
    let game = store.game(user, game_id).await.map_err(store_failed)?;
    let rows = store.ply_evals(game_id).await.map_err(store_failed)?;
    let review = GameReview::build(game_id, &game, &rows, thresholds);
    let at = ply as usize;
    let Some(m) = review.moves.get(at).filter(|m| m.asks) else {
        return Ok(None);
    };
    let asked = bait::questions(&rows, &game.plies, at, m.better.is_some(), m.mine);
    for q in &asked {
        for offer in &q.offers {
            let Some(fen) = q.fen.after_uci(&offer.uci) else {
                continue;
            };
            let depth = q.depth.saturating_add(TAKE_DEEPER);
            let Some((after, rest)) = after_taking(engine, &fen, depth, known).await? else {
                continue;
            };
            if let Some(trap) = bait::trap(q, offer, after, &rest, game.my_color) {
                return Ok(Some(Trap::new(trap, Some(q.led.clone()))));
            }
        }
    }
    Ok(None)
}

/// How the position after a capture stands, White's view, and the line from there: from `known` when
/// it was searched before. `None` when the engine has no line.
async fn after_taking<E: Engine>(
    engine: &E,
    fen: &Fen,
    depth: u8,
    known: &TakeCache,
) -> Result<Option<(Eval, Vec<String>)>, ApiError> {
    let key = (fen.position_key(), depth);
    let seen = known
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
        .cloned();
    if seen.is_some() {
        return Ok(seen);
    }
    let limits = Limits {
        depth,
        multipv: 1,
        strength: Strength::Full,
        nodes: None,
    };
    let found = engine
        .analyse(fen, limits)
        .await
        .map_err(|e| analysis_failed(&analysis::AnalysisError::Engine(e)))?;
    let Some(line) = found.lines.into_iter().next() else {
        return Ok(None);
    };
    let answer = (line.eval.to_white_view(fen.white_to_move()), line.pv);
    known
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, answer.clone());
    Ok(Some(answer))
}

fn analysis_failed(e: &analysis::AnalysisError) -> ApiError {
    match e {
        analysis::AnalysisError::Engine(why) => ApiError::new(
            "engine_failed",
            format!(
                "The chess engine (Stockfish) did not work: {why}. Reinstall Rookshetra, or set COACH_STOCKFISH to its path."
            ),
        ),
        analysis::AnalysisError::Store(why) => store_failed_text(&why.to_string()),
        analysis::AnalysisError::BadGame(why) => {
            ApiError::new("bad_game", format!("This game cannot be analysed: {why}"))
        }
    }
}

fn store_failed_text(why: &str) -> ApiError {
    ApiError::new("store_failed", format!("Cannot read your data: {why}"))
}

fn puzzle_failed(e: &PuzzleError) -> ApiError {
    match e {
        PuzzleError::Engine(why) => ApiError::new(
            "engine_failed",
            format!(
                "The chess engine (Stockfish) did not work: {why}. Reinstall Rookshetra, or set COACH_STOCKFISH to its path."
            ),
        ),
        PuzzleError::Store(why) => store_failed_text(&why.to_string()),
        PuzzleError::IllegalMove(m) => ApiError::new(
            "illegal_move",
            format!("{m} is not a legal move here. That was not counted as an answer."),
        ),
        PuzzleError::NoAnswer => {
            ApiError::new("engine_failed", "The engine gave no answer. Try again.")
        }
    }
}

/// What the analysis job needs to know.
#[derive(Debug, Clone, Copy)]
pub struct AnalyseSettings {
    pub depth: u8,
    pub thresholds: Thresholds,
    pub puzzle: puzzles::Options,
}

/// Analyses one game, then looks for puzzles in every analysed game, reporting progress. Does not
/// send the final `Finished` or `Failed` event; the caller does, with the result.
pub async fn analyse_job<S, E, P>(
    store: &S,
    engine: &E,
    user: &UserId,
    game_id: i64,
    settings: &AnalyseSettings,
    today: Date,
    on_progress: &P,
) -> Result<AnalysisSummary, ApiError>
where
    S: Store,
    E: Engine,
    P: Fn(AnalysisProgress) + Sync,
{
    let options = analysis::Options {
        depth: settings.depth,
        thresholds: settings.thresholds,
    };
    let done = analyse_game(
        engine,
        store,
        user,
        GameId(game_id),
        &options,
        &|p: analysis::Progress| {
            on_progress(AnalysisProgress::Analysing {
                game_id,
                done: p.done,
                total: p.total,
            });
        },
    )
    .await
    .map_err(|e| analysis_failed(&e))?;
    // this game only (Step 10ba): the other games' puzzles were looked for when they were analysed
    let built = puzzles::build_puzzles_for_game(
        engine,
        store,
        user,
        &settings.puzzle,
        today,
        GameId(game_id),
        &|d, t| {
            on_progress(AnalysisProgress::FindingPuzzles { done: d, total: t });
        },
    )
    .await
    .map_err(|e| puzzle_failed(&e))?;
    // the looks and Punish it puzzles are extras: when they fail, the puzzles are still there
    if let Err(e) = puzzles::build_variants_for_game(
        engine,
        store,
        user,
        &settings.puzzle,
        today,
        GameId(game_id),
        &|d, t| {
            on_progress(AnalysisProgress::FindingPuzzles { done: d, total: t });
        },
    )
    .await
    {
        tracing::warn!(error = %e, "cannot build the puzzle looks");
    }
    Ok(AnalysisSummary {
        game_id,
        positions: done.positions,
        inaccuracies: done.inaccuracies,
        mistakes: done.mistakes,
        blunders: done.blunders,
        puzzles_created: built.created,
    })
}

/// Looks for puzzles in every fully analysed game. Rows from Analysis v2 hold both engine lines,
/// so those positions need no search.
pub async fn find_puzzles<S, E>(
    store: &S,
    engine: &E,
    user: &UserId,
    options: &puzzles::Options,
    today: Date,
) -> Result<(), ApiError>
where
    S: Store,
    E: Engine,
{
    build_puzzles(engine, store, user, options, today, &|_, _| {})
        .await
        .map_err(|e| puzzle_failed(&e))?;
    // the looks and Punish it puzzles are extras: when they fail, the puzzles are still there
    if let Err(e) = build_variants(engine, store, user, options, today, &|_, _| {}).await {
        tracing::warn!(error = %e, "cannot build the puzzle looks");
    }
    Ok(())
}

/// `find_puzzles` for one game (Step 10ba): the queue asks after each game it analyses, so the
/// work does not grow with the size of the account.
pub async fn find_puzzles_for_game<S, E>(
    store: &S,
    engine: &E,
    user: &UserId,
    options: &puzzles::Options,
    today: Date,
    game: GameId,
) -> Result<(), ApiError>
where
    S: Store,
    E: Engine,
{
    puzzles::build_puzzles_for_game(engine, store, user, options, today, game, &|_, _| {})
        .await
        .map_err(|e| puzzle_failed(&e))?;
    if let Err(e) =
        puzzles::build_variants_for_game(engine, store, user, options, today, game, &|_, _| {})
            .await
    {
        tracing::warn!(error = %e, "cannot build the puzzle looks");
    }
    Ok(())
}

async fn scheduled_puzzles<S: Store>(
    store: &S,
    user: &UserId,
) -> Result<Vec<(Puzzle, ReviewItem)>, ApiError> {
    let reviews = store
        .due_reviews(user, Date::MAX)
        .await
        .map_err(store_failed)?;
    let mut out = Vec::new();
    for p in store.puzzles(user).await.map_err(store_failed)? {
        if let Some(r) = reviews.iter().find(|r| r.game == p.game && r.ply == p.ply) {
            out.push((p, *r));
        }
    }
    Ok(out)
}

/// All puzzles with their review dates: due ones first, then the later ones.
pub async fn list_puzzles<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
) -> Result<PuzzleList, ApiError> {
    let days = store.puzzle_answer_days(user).await.map_err(store_failed)?;
    let endgames_due = store
        .endgame_reviews(user)
        .await
        .map_err(store_failed)?
        .iter()
        .filter(|r| r.due <= today)
        .count();
    let scheduled = scheduled_puzzles(store, user).await?;
    let facts = puzzle_facts(store, user, &scheduled).await?;
    Ok(puzzle_list(
        &scheduled,
        today,
        puzzles::streak(&days, today),
        u32::try_from(endgames_due).unwrap_or(u32::MAX),
        &facts,
    ))
}

/// What the hub's filters know about each puzzle: the themes of its ply and the phase from the
/// game's move facts, and the family of its game (Step 10o). A game with no facts built yet adds
/// nothing, and its puzzles are in no chip.
async fn puzzle_facts<S: Store>(
    store: &S,
    user: &UserId,
    puzzles: &[(Puzzle, ReviewItem)],
) -> Result<std::collections::HashMap<i64, PuzzleFacts>, ApiError> {
    type GameSide = (
        Vec<MoveFacts>,
        Option<String>,
        Option<coach_core::model::StoredGame>,
    );
    let mut by_game: std::collections::HashMap<GameId, GameSide> = std::collections::HashMap::new();
    let mut out = std::collections::HashMap::new();
    // what the scheduled answers say about each puzzle (Step 10ax)
    let answers =
        puzzles::answer_facts(&store.puzzle_answer_log(user).await.map_err(store_failed)?);
    // and how every try went (Step 10bf)
    let histories = puzzles::histories(&store.puzzle_tries(user).await.map_err(store_failed)?);
    for (p, _) in puzzles {
        if let std::collections::hash_map::Entry::Vacant(slot) = by_game.entry(p.game) {
            let facts = store.move_facts(p.game).await.map_err(store_failed)?;
            // a game that cannot be read costs the puzzle its family and its tint, nothing more
            let game = store.game(user, p.game).await.ok();
            let family = game.as_ref().and_then(|g| g.details.opening_family.clone());
            slot.insert((facts, family, game));
        }
        if let Some((facts, family, game)) = by_game.get(&p.game) {
            let at = facts.iter().find(|f| f.ply == p.ply);
            out.insert(
                p.id.0,
                PuzzleFacts {
                    themes: at.map_or(0, |f| f.themes),
                    phase: at.map(|f| f.phase),
                    family: family.clone(),
                    groups: at.map(coach_core::progress::groups_of).unwrap_or_default(),
                    last_move: game.as_ref().and_then(|g| {
                        puzzles::last_move_of(g, p.ply, &p.fen, coach_core::model::Look::AsPlayed)
                    }),
                    answers: answers.get(&(p.game, p.ply)).copied(),
                    opponent: game
                        .as_ref()
                        .and_then(|g| match g.my_color? {
                            Color::White => Some(g.black.clone()),
                            Color::Black => Some(g.white.clone()),
                        })
                        .unwrap_or_default(),
                    played_at: game.as_ref().map(|g| g.played_at.unix_timestamp()),
                    history: histories.get(&(p.game, p.ply)).copied(),
                },
            );
        }
    }
    Ok(out)
}

/// The stored puzzle, the picture it is shown in now (Step 10ap: the next look after the one its
/// review was last scheduled with) and its review. Judging and the board use the shown puzzle; the
/// game, the ply and the review stay the stored puzzle's, so every answer counts against one item.
async fn find_puzzle<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    today: Date,
    look: Option<&str>,
) -> Result<(Puzzle, puzzles::Shown, ReviewItem), ApiError> {
    let puzzle = store.puzzle(user, PuzzleId(id)).await.map_err(|_| {
        ApiError::new(
            "puzzle_not_found",
            "That puzzle does not exist. Go back to the puzzles and pick another.",
        )
    })?;
    let item = store
        .review(user, puzzle.game, puzzle.ply)
        .await
        .map_err(store_failed)?
        .unwrap_or_else(|| ReviewItem::new(puzzle.game, puzzle.ply, today));
    let looks = store.puzzle_looks(user).await.map_err(store_failed)?;
    let shown = match look.and_then(Look::parse) {
        // a follow-up call (hint, answer) names the look the screen drew: a scheduled answer in
        // between has already moved the next look on
        Some(look) => puzzles::shown_in(&puzzle, look, &looks),
        None => {
            let last = store
                .last_look(user, puzzle.game, puzzle.ply)
                .await
                .map_err(store_failed)?;
            puzzles::pick_look(&puzzle, last, &looks)
        }
    };
    Ok((puzzle, shown, item))
}

/// One puzzle to solve (never its answer).
pub async fn get_puzzle<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    today: Date,
) -> Result<PuzzleView, ApiError> {
    let (stored, shown, item) = find_puzzle(store, user, id, today, None).await?;
    // the story is a caption: a game that cannot be read must not stop him practising the puzzle
    let story = puzzles::story_in_look(store, user, &stored, shown.look)
        .await
        .unwrap_or_else(|_| "From one of your games.".to_owned());
    // the mark on the board, like the story: without the game the puzzle is still solvable
    let last_move = store
        .game(user, stored.game)
        .await
        .ok()
        .and_then(|game| puzzles::last_move_of(&game, stored.ply, &stored.fen, shown.look));
    Ok(PuzzleView::build(
        &shown.puzzle,
        &item,
        today,
        MAX_MISSES,
        story,
        shown.look,
        last_move,
    ))
}

/// The square of the piece that should move at `step`.
pub async fn puzzle_hint<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    step: u32,
    today: Date,
    look: Option<&str>,
) -> Result<PuzzleHint, ApiError> {
    let (_, shown, _) = find_puzzle(store, user, id, today, look).await?;
    let puzzle = shown.puzzle;
    if step as usize >= solver_moves(&puzzle.fen, &puzzle.line) {
        return Err(ApiError::new(
            "puzzle_step",
            "That puzzle has no such move. Open it again from the list.",
        ));
    }
    let wanted = step_move(&puzzle.line, step as usize).unwrap_or(&puzzle.best_uci);
    Ok(PuzzleHint {
        from: wanted.chars().take(2).collect(),
    })
}

fn line_in_san(fen: &Fen, line: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut here = fen.clone();
    for uci in line {
        let (Some(san), Some(next)) = (here.san_of(uci), here.after_uci(uci)) else {
            break;
        };
        out.push(san);
        here = next;
    }
    out
}

/// The answer to a puzzle, for someone who gives up or wants to check.
pub async fn puzzle_solution<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
    today: Date,
    look: Option<&str>,
) -> Result<PuzzleSolution, ApiError> {
    let (stored, shown, _) = find_puzzle(store, user, id, today, look).await?;
    let puzzle = shown.puzzle;
    let best_san = puzzle
        .fen
        .san_of(&puzzle.best_uci)
        .unwrap_or_else(|| puzzle.best_uci.clone());
    Ok(PuzzleSolution {
        best_san,
        best_uci: puzzle.best_uci.clone(),
        line_san: line_in_san(&puzzle.fen, &puzzle.line),
        themes: puzzle_theme_words(store, &stored).await,
    })
}

/// The legal move the person meant: UCI (`g1f3`) or SAN (`Nf3`, with or without `+`/`#`).
pub(crate) fn pick_move(fen: &Fen, typed: &str) -> Option<LegalMove> {
    let clean = typed.trim();
    let bare = |s: &str| s.trim_end_matches(['+', '#', '!', '?']).to_owned();
    legal_moves_of(fen)
        .into_iter()
        .find(|m| m.uci.eq_ignore_ascii_case(clean) || bare(&m.san) == bare(clean))
}

/// What the screen knows about the visit an answer belongs to (Step 10bf).
#[derive(Debug, Clone, Copy, Default)]
pub struct Visit<'a> {
    /// The picture that is on the screen. A scheduled answer moves the next look on, so trying
    /// again without loading the page names the one still shown.
    pub look: Option<&'a str>,
    /// The try this visit is kept in so far.
    pub try_id: Option<i64>,
    /// The time now; `None` keeps the try with its day only.
    pub at: Option<time::OffsetDateTime>,
}

/// Judges his move at `step` of a puzzle. A puzzle is one SM-2 answer: a right move that leaves
/// more to play only moves the board on (the app replies), and the review is scheduled when the
/// puzzle ends (its last right move, or a right move that leaves the line) or when a move is
/// wrong. A puzzle that is not due is practice: judged, schedule unchanged.
#[allow(clippy::too_many_arguments)]
pub async fn answer_puzzle<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    id: i64,
    typed: &str,
    step: u32,
    today: Date,
    options: &puzzles::Options,
) -> Result<PuzzleAnswer, ApiError> {
    let visit = Visit::default();
    answer_puzzle_visit(store, engine, user, id, typed, step, today, options, visit).await
}

/// `answer_puzzle` with what the screen knows about the visit: every try is kept (Step 10bf).
#[allow(clippy::too_many_arguments)]
pub async fn answer_puzzle_visit<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    id: i64,
    typed: &str,
    step: u32,
    today: Date,
    options: &puzzles::Options,
    visit: Visit<'_>,
) -> Result<PuzzleAnswer, ApiError> {
    let (stored, shown, item) = find_puzzle(store, user, id, today, visit.look).await?;
    let look = shown.look;
    let puzzle = shown.puzzle;
    let step_no = step as usize;
    let total = solver_moves(&puzzle.fen, &puzzle.line);
    let here = if step_no < total {
        step_fen(&puzzle.fen, &puzzle.line, step_no)
    } else {
        None
    }
    .ok_or_else(|| {
        ApiError::new(
            "puzzle_step",
            "That puzzle has no such move. Open it again from the list.",
        )
    })?;
    let chosen = pick_move(&here, typed).ok_or_else(|| {
        ApiError::new(
            "illegal_move",
            format!("{typed:?} is not a legal move here. That was not counted as an answer."),
        )
    })?;
    // the move he played in the game, in the picture that is shown
    let played = puzzles::played_move(store, user, &stored)
        .await
        .and_then(|m| coach_core::variants::map_move(look, &m));
    let verdict = puzzles::judge(
        engine,
        &puzzle,
        step_no,
        &chosen.uci,
        played.as_deref(),
        options,
    )
    .await
    .map_err(|e| puzzle_failed(&e))?;
    let line_uci = if step_no == 0 {
        puzzle.best_uci.clone()
    } else {
        step_move(&puzzle.line, step_no)
            .unwrap_or(&puzzle.best_uci)
            .to_owned()
    };
    let best_san = here.san_of(&line_uci).unwrap_or_else(|| line_uci.clone());
    let solved = verdict.solved();
    let last = step_no + 1 >= total;
    // right, and either the line's last move or a move that leaves the line: the puzzle is won
    let won = solved && (last || !matches!(verdict, Verdict::Best));
    let due = item.due <= today;
    // a wrong move, or the end of the puzzle: the try is kept first, so nothing is lost if the
    // schedule then fails
    let try_id = if won || !solved {
        let row = puzzles::keep_try(store, user, visit.try_id, &item, won, today, visit.at)
            .await
            .map_err(store_failed)?;
        Some(row)
    } else {
        visit.try_id
    };
    let (item_after, quality) = if due && (won || !solved) {
        let answered = review::answer(&item, solved, today);
        // the log first: if the review then fails the answer is tried again, and a day counts once
        if let Some(q) = answered.quality {
            puzzles::log_answer(store, user, &answered.item, today, q)
                .await
                .map_err(store_failed)?;
        }
        store
            .add_review(user, answered.item)
            .await
            .map_err(store_failed)?;
        if answered.quality.is_some() {
            // a scheduled answer: the next one shows the next look
            store
                .set_last_look(user, stored.game, stored.ply, look)
                .await
                .map_err(store_failed)?;
        }
        (answered.item, answered.quality)
    } else {
        (item, None)
    };
    let finished = won || quality.is_some();
    let next_due = quality.map(|_| date_text(item_after.due));
    let goes_on = solved && !won;
    let reply = goes_on
        .then(|| reply_move(&puzzle.line, step_no))
        .flatten()
        .map(str::to_owned);
    let next_fen = goes_on
        .then(|| step_fen(&puzzle.fen, &puzzle.line, step_no + 1))
        .flatten()
        .map(|f| f.0);
    let reply_san = reply
        .as_deref()
        .and_then(|r| here.after_uci(&line_uci).and_then(|f| f.san_of(r)));
    let message = match verdict {
        Verdict::Best if goes_on => match &reply_san {
            Some(r) => format!(
                "Correct. {} keeps the win, and the reply is {r}. Your move again.",
                chosen.san
            ),
            None => format!("Correct. {} keeps the win. Your move again.", chosen.san),
        },
        Verdict::Best => format!("Correct. {best_san} is the best move."),
        Verdict::Acceptable { .. } if step_no == 0 && total == 1 => format!(
            "Correct. {} also works, and the best move was {best_san}.",
            chosen.san
        ),
        Verdict::Acceptable { .. } => {
            format!("Also good. The puzzle ends here. The line's move was {best_san}.")
        }
        Verdict::Wrong { .. } if finished => format!(
            "Not this time. {} loses ground. The best move was {best_san}. This puzzle comes back soon.",
            chosen.san
        ),
        Verdict::Wrong { .. } => format!(
            "Not quite: {} loses ground. Try again, or ask for a hint.",
            chosen.san
        ),
    };
    Ok(PuzzleAnswer {
        verdict: match verdict {
            Verdict::Best => "best",
            Verdict::Acceptable { .. } => "acceptable",
            Verdict::Wrong { .. } => "wrong",
        }
        .to_owned(),
        solved,
        finished,
        scheduled: quality.is_some(),
        misses: item_after.misses,
        misses_allowed: MAX_MISSES,
        best_san,
        message,
        next_due,
        step: if goes_on { step + 1 } else { step },
        themes: if finished {
            puzzle_theme_words(store, &stored).await
        } else {
            Vec::new()
        },
        reply_uci: reply,
        next_fen,
        try_id,
    })
}

/// The themes of a puzzle's ply in words (`Fork`, `Mate in 2`); none when its game has no facts.
async fn puzzle_theme_words<S: Store>(store: &S, puzzle: &Puzzle) -> Vec<String> {
    let facts = store.move_facts(puzzle.game).await.unwrap_or_default();
    facts
        .iter()
        .find(|f| f.ply == puzzle.ply)
        .map(|f| {
            coach_core::themes::Themes(f.themes)
                .labels()
                .into_iter()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The openings table, most played first.
pub async fn openings_report<S: Store>(
    store: &S,
    user: &UserId,
    thresholds: &Thresholds,
) -> Result<Vec<OpeningRow>, ApiError> {
    let games = games_with_evals(store, user).await?;
    Ok(coach_core::openings::report(&games, thresholds)
        .iter()
        .map(OpeningRow::from)
        .collect())
}

/// The weakness profile: the newest 100 analysed games, or every one (Step 10r).
pub async fn weakness_profile<S: Store>(
    store: &S,
    user: &UserId,
    all: bool,
) -> Result<WeaknessProfile, ApiError> {
    use coach_core::profile::{LAST_GAMES, Window, weaknesses};
    let window = if all {
        Window::All
    } else {
        Window::Last(LAST_GAMES)
    };
    let last = if all { None } else { Some(LAST_GAMES) };
    let rows = store
        .profile_rows(user, last)
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot read your games: {e}")))?;
    Ok(WeaknessProfile::from(&weaknesses(&rows, window)))
}

/// The Progress page (Step 10s): the weakness profile, the bars, his own puzzles by group and the
/// old numbers. `all` counts every game in the top card and the game lists, not the newest 100.
/// `pile` is the size of each pile of the comparison (Step 10bb, from the settings).
pub async fn progress_page<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
    thresholds: &Thresholds,
    all: bool,
    pile: usize,
    choice: &str,
) -> Result<ProgressPage, ApiError> {
    let mut rows = store
        .profile_rows(user, None)
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot read your games: {e}")))?;
    // one speed, or all of them (Step 10bi): every number below counts only these games
    let speeds = progress_speeds(&rows);
    let speed = chosen_speed(&speeds, choice);
    if let Some(speed) = speed {
        rows.retain(|g| g.speed == speed);
    }
    // his own puzzles (not the ones that punish an opponent's mistake) by the groups of their move
    let mut by_move: std::collections::HashMap<(i64, u32), &MoveFacts> =
        std::collections::HashMap::new();
    for g in &rows {
        for m in &g.moves {
            by_move.insert((g.id.0, m.ply), &m.facts);
        }
    }
    let puzzles = store.puzzles(user).await.map_err(store_failed)?;
    let facts: Vec<&MoveFacts> = puzzles
        .iter()
        .filter(|p| p.kind != coach_core::model::PuzzleKind::Punish)
        .filter_map(|p| by_move.get(&(p.game.0, p.ply)).copied())
        .collect();
    let counts = coach_core::progress::puzzle_counts(&facts);
    let numbers = dashboard_of(store, user, today, thresholds, speed).await?;
    let mut page = coach_api::screens::progress_page(&rows, all, &counts, numbers, pile, speed);
    // Step 10bo: practice is left out, as in the number itself; so are the puzzles of another speed
    let tries = store.puzzle_tries(user).await.map_err(store_failed)?;
    let solved: Vec<bool> = tries
        .iter()
        .filter(|(_, t)| !t.practice)
        .filter(|(_, t)| speed.is_none() || rows.iter().any(|g| g.id == t.game))
        .map(|(_, t)| t.solved)
        .collect();
    page.compare_puzzles(&solved);
    page.speeds = speeds
        .into_iter()
        .map(|(speed, games)| coach_api::screens::ProgressSpeed {
            key: speed.as_str().to_owned(),
            label: speed_name(speed).to_owned(),
            games,
        })
        .collect();
    Ok(page)
}

/// The speeds he has analysed games in with how many, in the order of the clocks. A game whose
/// clock is not known is in none of them; All counts it.
fn progress_speeds(rows: &[coach_core::profile::ProfileGame]) -> Vec<(Speed, u32)> {
    [
        Speed::Bullet,
        Speed::Blitz,
        Speed::Rapid,
        Speed::Classical,
        Speed::Daily,
        Speed::Unlimited,
    ]
    .into_iter()
    .filter_map(|speed| {
        let n = rows.iter().filter(|g| g.speed == speed).count();
        (n > 0).then(|| (speed, u32::try_from(n).unwrap_or(u32::MAX)))
    })
    .collect()
}

/// `all`, a speed he has games in, or else the one with most games (the first of two as big).
fn chosen_speed(speeds: &[(Speed, u32)], choice: &str) -> Option<Speed> {
    if choice == "all" {
        return None;
    }
    let listed = speeds.iter().find(|(s, _)| s.as_str() == choice);
    listed
        .or_else(|| {
            speeds
                .iter()
                .reduce(|best, next| if next.1 > best.1 { next } else { best })
        })
        .map(|(s, _)| *s)
}

fn speed_name(speed: Speed) -> &'static str {
    match speed {
        Speed::Bullet => "Bullet",
        Speed::Blitz => "Blitz",
        Speed::Rapid => "Rapid",
        Speed::Classical => "Classical",
        Speed::Daily => "Daily",
        Speed::Unlimited => "No clock",
        Speed::Unknown => "Unknown",
    }
}

/// The Today page (Step 10t): what is due, five new puzzles from the weakness he can train, one
/// game worth a look, the fetch status and the steps of one session. The only thing written is the
/// day's five new puzzles, the first time the day asks (Step 10ax).
pub async fn today_page<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
    thresholds: &Thresholds,
) -> Result<coach_api::screens::TodayPage, ApiError> {
    use coach_api::screens::{TodayGameInputs, TodayInputs, TodaySite};
    use coach_core::profile::{LAST_GAMES, Window, weaknesses, window_of};
    let read = |what: &'static str| {
        move |e: coach_core::error::StoreError| {
            ApiError::new("store_failed", format!("Cannot read {what}: {e}"))
        }
    };
    let rows = store
        .profile_rows(user, None)
        .await
        .map_err(read("your games"))?;
    let scheduled = scheduled_puzzles(store, user).await?;
    let facts = puzzle_facts(store, user, &scheduled).await?;
    let sections = puzzles::sections(&scheduled, today);
    let groups_of = |id: PuzzleId| -> Vec<String> {
        facts
            .get(&id.0)
            .map(|f| f.groups.clone())
            .unwrap_or_default()
    };
    // his own puzzles by group (the Train-this rule counts the ones that are not Punish it)
    let all: Vec<Vec<String>> = scheduled
        .iter()
        .filter(|(p, _)| p.kind != coach_core::model::PuzzleKind::Punish)
        .map(|(p, _)| groups_of(p.id))
        .collect();
    let new: Vec<(PuzzleId, Vec<String>)> = sections
        .new
        .iter()
        .map(|id| (*id, groups_of(*id)))
        .collect();
    let ranked = weaknesses(
        &window_of(rows.clone(), Window::Last(LAST_GAMES)),
        Window::Last(LAST_GAMES),
    )
    .ranked;
    // the day's five are kept (Step 10ax): the first pick of the day stays, whatever is answered
    let kept = store
        .day_puzzles(user, today)
        .await
        .map_err(read("your puzzles of the day"))?;
    let kept_pick = kept.as_ref().and_then(|ids| {
        let with_groups: Vec<(PuzzleId, Vec<String>)> =
            ids.iter().map(|id| (*id, groups_of(*id))).collect();
        coach_core::today::pick_kept(&ranked, &with_groups)
    });
    let picked = match kept_pick {
        Some(p) => Some(p),
        None => {
            let fresh = coach_core::today::pick_new(&ranked, &all, &new, today);
            if let Some(p) = &fresh
                && kept.is_none()
            {
                store
                    .keep_day_puzzles(user, today, &p.ids)
                    .await
                    .map_err(read("your puzzles of the day"))?;
            }
            fresh
        }
    };
    // answered = no longer new: the kept ones that are not in the never-answered pool
    let new_answered: Vec<PuzzleId> = picked
        .as_ref()
        .map(|p| {
            p.ids
                .iter()
                .copied()
                .filter(|id| !sections.new.contains(id))
                .collect()
        })
        .unwrap_or_default();

    let reviewed_days = store
        .reviewed_games(user)
        .await
        .map_err(read("your reviewed games"))?;
    let games_today = u32::try_from(reviewed_days.iter().filter(|(_, d)| *d == today).count())
        .unwrap_or(u32::MAX);
    let reviewed: std::collections::HashSet<GameId> =
        reviewed_days.into_iter().map(|(g, _)| g).collect();
    let pick = coach_core::today::pick_game(&rows, &reviewed);
    let game_data = match pick {
        Some(p) => {
            let stored = store.game(user, p.game).await.map_err(read("your game"))?;
            let evals = store.ply_evals(p.game).await.map_err(read("your game"))?;
            Some((p, stored, evals))
        }
        None => None,
    };

    let endgames_due = store
        .endgame_reviews(user)
        .await
        .map_err(read("your endgame drills"))?
        .iter()
        .filter(|r| r.due <= today)
        .count();
    let lines_due: Vec<String> = if rows.is_empty() {
        Vec::new()
    } else {
        drill_lines(store, user, today)
            .await?
            .due
            .into_iter()
            // a line never practised is not a review (like a new puzzle): only an answered one is due
            .filter(|l| l.due_on.is_some())
            .map(|l| l.id)
            .collect()
    };
    // openings learned with "Learn it" (Step 10br): each of them was finished once, so all can be due
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    let lessons_due: Vec<LessonRow> = coach_api::screens::lesson_rows(&reviews, today)
        .into_iter()
        .filter(|l| l.due)
        .collect();
    let mut sites = Vec::new();
    for (name, label) in [
        (SourceName::Lichess, "Lichess"),
        (SourceName::ChessCom, "Chess.com"),
    ] {
        if let Some(s) = store
            .sync_state(user, name)
            .await
            .map_err(read("your accounts"))?
        {
            sites.push(TodaySite {
                site: label.to_owned(),
                username: s.username,
                newest_game: Some(coach_api::screens::date_text(s.last_played_at.date())),
            });
        }
    }
    let game = game_data.as_ref().and_then(|(p, stored, evals)| {
        rows.iter()
            .find(|r| r.id == p.game)
            .map(|row| TodayGameInputs {
                pick: *p,
                row,
                stored,
                evals,
            })
    });
    Ok(coach_api::screens::today_page(&TodayInputs {
        today,
        analysed: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        reviews_due: &sections.reviews_due,
        endgames_due: u32::try_from(endgames_due).unwrap_or(u32::MAX),
        lines_due: &lines_due,
        lessons_due: &lessons_due,
        new: picked.as_ref(),
        new_answered: &new_answered,
        games_today,
        game,
        sites,
        thresholds,
    }))
}

/// Notes that he opened the review of one of his own games today (Step 10t). Quiet: the first day
/// is kept, and a game that is not his own is simply not noted.
pub async fn mark_reviewed<S: Store>(
    store: &S,
    user: &UserId,
    game: i64,
    today: Date,
) -> Result<(), ApiError> {
    match store.mark_reviewed(user, GameId(game), today).await {
        Ok(()) | Err(coach_core::error::StoreError::NotFound(_)) => Ok(()),
        Err(e) => Err(ApiError::new(
            "store_failed",
            format!("Cannot note the reviewed game: {e}"),
        )),
    }
}

/// Puts a star on a game or takes it off (Step 10br).
pub async fn set_star<S: Store>(
    store: &S,
    user: &UserId,
    game: i64,
    on: bool,
) -> Result<(), ApiError> {
    store
        .set_star(user, GameId(game), on)
        .await
        .map_err(|e| match e {
            coach_core::error::StoreError::NotFound(_) => {
                ApiError::new("not_found", "That game is not here any more.")
            }
            other => ApiError::new("store_failed", format!("Cannot keep the star: {other}")),
        })
}

/// The most moves one answer of the moment search gives (Steps 10ar, 10bj): each is drawn with its
/// board and its sentence. A page is 100 at most; coming back asks for all the pages that were open.
pub const MOMENT_PAGE_MAX: u32 = 500;

/// The moments a typed sentence finds, one page, each with its sentence, small board and game line.
pub async fn search_moments<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
    page: GamePage,
    thresholds: &Thresholds,
) -> Result<MomentList, ApiError> {
    let offset = page.offset;
    let query = coach_core::moments::parse(text);
    let page = store
        .search_moments(
            user,
            &query,
            Page {
                offset,
                limit: page.limit.clamp(1, MOMENT_PAGE_MAX),
            },
        )
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot read your moves: {e}")))?;
    let mut ids: Vec<GameId> = page.moments.iter().map(|m| m.game).collect();
    ids.sort_by_key(|g| g.0);
    ids.dedup();
    let mut games = Vec::new();
    for id in ids {
        let game = store
            .game(user, id)
            .await
            .map_err(|e| ApiError::new("store_failed", format!("Cannot read your games: {e}")))?;
        let evals = store
            .ply_evals(id)
            .await
            .map_err(|e| ApiError::new("store_failed", format!("Cannot read your games: {e}")))?;
        games.push((id, game, evals));
    }
    Ok(coach_api::screens::moment_list(
        &query, &page, offset, &games, thresholds,
    ))
}

/// The Moments filter panel's counts for a typed sentence.
pub async fn moment_facets<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
) -> Result<MomentFacets, ApiError> {
    let query = coach_core::moments::parse(text);
    let groups = store
        .moment_facets(user, &query)
        .await
        .map_err(|e| ApiError::new("store_failed", format!("Cannot read your moves: {e}")))?;
    Ok(MomentFacets::from_core(&groups))
}

/// The Openings screen's two lists, one per colour (Step 10p). Each family carries its own line for
/// the small board, and the one he should work on first is marked (Step 10ax).
pub async fn opening_families<S: Store>(
    store: &S,
    user: &UserId,
    thresholds: &Thresholds,
) -> Result<OpeningFamilies, ApiError> {
    let games = games_with_evals(store, user).await?;
    let found = coach_core::openings::families(&games, thresholds);
    let view = |rows: &[coach_core::openings::FamilyRow], color: Color| {
        let roots = coach_core::opening_pages::roots(&games, color);
        let work = coach_core::opening_pages::work_on(
            rows.iter().map(|r| (r.family.as_str(), r.games, r.score())),
        );
        rows.iter()
            .map(|r| {
                let mut v = FamilyView::from(r);
                v.line = roots
                    .get(&r.family)
                    .map(|l| {
                        l.iter()
                            .map(coach_api::screens::LineMoveView::from)
                            .collect()
                    })
                    .unwrap_or_default();
                v.work_on = work == Some(r.family.as_str());
                v
            })
            .collect()
    };
    Ok(OpeningFamilies {
        white: view(&found.white, Color::White),
        black: view(&found.black, Color::Black),
        all: coach_core::opening_pages::every_opening()
            .iter()
            .map(coach_api::screens::BookOpeningView::from)
            .collect(),
        counted: coach_core::openings_played::total(),
    })
}

fn side_color(side: &str) -> Result<Color, ApiError> {
    match side {
        "white" => Ok(Color::White),
        "black" => Ok(Color::Black),
        _ => Err(ApiError::new(
            "bad_side",
            "An opening is for White or for Black. Open it from your openings list.",
        )),
    }
}

/// One opening with one colour as its own page: the line that plays on the board, how he scores, his
/// best and worst game, the variations he played and the ones he never did (Step 10ax). A family he
/// never played has a page too.
pub async fn opening_page<S: Store>(
    store: &S,
    user: &UserId,
    family: &str,
    side: &str,
    thresholds: &Thresholds,
) -> Result<coach_api::screens::OpeningPage, ApiError> {
    let color = side_color(side)?;
    let games = games_with_evals(store, user).await?;
    let mut accuracy = std::collections::HashMap::new();
    for (id, game, _) in &games {
        if game.my_color == Some(color)
            && let Some(stats) = store.game_stats(*id).await.map_err(store_failed)?
            && let Some(a) = stats.accuracy(color)
        {
            accuracy.insert(*id, a);
        }
    }
    let page = coach_core::opening_pages::page(&games, &accuracy, family, color, thresholds);
    Ok(coach_api::screens::OpeningPage::from(&page))
}

/// The Openings search over the whole book: openings and variations whose name has the words in
/// it, with how he scores in each he played (Step 10ax).
pub async fn opening_find<S: Store>(
    store: &S,
    user: &UserId,
    text: &str,
    side: &str,
    thresholds: &Thresholds,
) -> Result<Vec<coach_api::screens::OpeningHit>, ApiError> {
    let color = side_color(side)?;
    let hits = coach_core::opening_pages::find(text);
    if hits.is_empty() {
        return Ok(Vec::new());
    }
    let games = games_with_evals(store, user).await?;
    let found = coach_core::openings::families(&games, thresholds);
    let rows = match color {
        Color::White => &found.white,
        Color::Black => &found.black,
    };
    let mut out: Vec<coach_api::screens::OpeningHit> = hits
        .into_iter()
        .map(|h| {
            let family = rows.iter().find(|f| f.family == h.family);
            let (games, score, avg_loss) = match (&h.variation, family) {
                (None, Some(f)) => (f.games, f.score(), f.avg_loss),
                (Some(v), Some(f)) => {
                    let name = format!("{}: {v}", h.family);
                    let same: Vec<_> = f.variations.iter().filter(|r| r.name == name).collect();
                    let n: u32 = same.iter().map(|r| r.games).sum();
                    let (w, d, l) = same.iter().fold((0, 0, 0), |a, r| {
                        (a.0 + r.wins, a.1 + r.draws, a.2 + r.losses)
                    });
                    let finished = w + d + l;
                    let score = (finished > 0)
                        .then(|| (f64::from(w) + f64::from(d) / 2.0) / f64::from(finished));
                    (n, score, None)
                }
                (_, None) => (0, None, None),
            };
            coach_api::screens::OpeningHit {
                family: h.family,
                variation: h.variation,
                games,
                score,
                avg_loss,
            }
        })
        .collect();
    // played ones first, the most played at the top; the book's order inside a tie
    out.sort_by(|a, b| b.games.cmp(&a.games));
    Ok(out)
}

/// The tree of one family with one colour (Step 10p). A family he never played gives an empty
/// tree, not an error.
pub async fn opening_tree<S: Store>(
    store: &S,
    user: &UserId,
    family: &str,
    side: &str,
) -> Result<OpeningTree, ApiError> {
    let color = match side {
        "white" => coach_core::model::Color::White,
        "black" => coach_core::model::Color::Black,
        _ => {
            return Err(ApiError::new(
                "bad_side",
                "An opening tree is for White or for Black. Open it from your openings list.",
            ));
        }
    };
    let games = games_with_evals(store, user).await?;
    let tree = coach_core::tree::build(&games, family, color);
    let mut view = OpeningTree::from_core(&tree);
    view.mark_slips(&coach_core::opening_drills::drills_with(&games, false));
    Ok(view)
}

/// Every drill line of his own games: slips he repeats, with the ones due now first (Step 10q).
pub async fn drill_lines<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
) -> Result<DrillLines, ApiError> {
    let games = games_with_evals(store, user).await?;
    let drills = coach_core::opening_drills::drills_with(&games, false);
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    let mut out = DrillLines {
        due: Vec::new(),
        later: Vec::new(),
    };
    for d in &drills {
        let review = reviews.iter().find(|(id, _)| *id == d.id).map(|(_, r)| r);
        let row = DrillLineRow::from_core(d, review, today);
        if row.due {
            out.due.push(row);
        } else {
            out.later.push(row);
        }
    }
    out.later
        .sort_by(|a, b| a.due_on.cmp(&b.due_on).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// One drill line to play, by its id. `NotFound` when his games no longer show that slip.
pub async fn drill_line<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    today: Date,
) -> Result<DrillLineView, ApiError> {
    let games = games_with_evals(store, user).await?;
    let drills = coach_core::opening_drills::drills(&games);
    let Some(d) = drills.iter().find(|d| d.id == id) else {
        return Err(ApiError::new(
            "no_such_line",
            "That line is no longer one of your habits. Open your openings list again.",
        ));
    };
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    let review = reviews.iter().find(|(i, _)| i == id).map(|(_, r)| r);
    let answered = store.line_answers(user, id).await.map_err(store_failed)?;
    Ok(DrillLineView::from_core(d, review, today, &answered))
}

/// A finished run: `misses` wrong moves before it ended. Schedules the line (practice runs do not
/// move it) and logs the answer for the streak. Never touches his games or his game numbers.
pub async fn answer_drill<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    misses: u32,
    today: Date,
) -> Result<DrillAnswer, ApiError> {
    if misses > coach_core::review::MAX_MISSES {
        return Err(ApiError::new(
            "bad_misses",
            "A run ends at the third wrong move.",
        ));
    }
    let games = games_with_evals(store, user).await?;
    if !coach_core::opening_drills::drills_with(&games, false)
        .iter()
        .any(|d| d.id == id)
    {
        return Err(ApiError::new(
            "no_such_line",
            "That line is no longer one of your habits. Open your openings list again.",
        ));
    }
    save_run(store, user, id, misses, today).await
}

/// The openings the user has learned, those that come back first at the top (Step 10br).
pub async fn lessons<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
) -> Result<Vec<LessonRow>, ApiError> {
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    Ok(coach_api::screens::lesson_rows(&reviews, today))
}

fn no_such_lesson() -> ApiError {
    ApiError::new(
        "no_such_lesson",
        "The book has no opening with that name. Open your openings list again.",
    )
}

/// "Learn it" on one opening or one variation, by its id ("white:Scotch Game"): the line that its
/// page shows, then the answers players really give, each with the best reply (Step 10br).
pub async fn lesson<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    today: Date,
) -> Result<LessonView, ApiError> {
    let subject = coach_core::learn::Subject::read(id).ok_or_else(no_such_lesson)?;
    let games = games_with_evals(store, user).await?;
    let lesson = coach_core::opening_pages::line_to_learn(&games, &subject)
        .and_then(|moves| {
            coach_core::learn::lesson(moves, subject.color, coach_core::openings_played::spot)
        })
        .ok_or_else(no_such_lesson)?;
    let key = subject.key();
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    let review = reviews.iter().find(|(k, _)| *k == key).map(|(_, r)| r);
    let answered = store.line_answers(user, &key).await.map_err(store_failed)?;
    Ok(LessonView::from_core(
        &subject, &lesson, review, today, &answered,
    ))
}

/// A lesson played from memory to its end, with `misses` wrong moves on the way: it comes back on a
/// later day, like a drill, and counts for the streak. A run before that day is practice and moves
/// nothing.
pub async fn finish_lesson<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    misses: u32,
    today: Date,
) -> Result<DrillAnswer, ApiError> {
    let subject = coach_core::learn::Subject::read(id)
        .filter(|s| coach_core::opening_pages::in_book(&s.family, s.variation.as_deref()))
        .ok_or_else(no_such_lesson)?;
    let misses = misses.min(coach_core::review::MAX_MISSES);
    save_run(store, user, &subject.key(), misses, today).await
}

/// Schedules a finished run of a line or a lesson and logs it for the streak; a practice run changes
/// nothing. Never touches the user's games or their numbers.
async fn save_run<S: Store>(
    store: &S,
    user: &UserId,
    key: &str,
    misses: u32,
    today: Date,
) -> Result<DrillAnswer, ApiError> {
    let reviews = store.line_reviews(user).await.map_err(store_failed)?;
    let current = reviews.iter().find(|(k, _)| k == key).map(|(_, r)| *r);
    let run = coach_core::opening_drills::finish(current.as_ref(), misses, today);
    if !run.practice {
        store
            .save_line_review(user, key, run.item)
            .await
            .map_err(store_failed)?;
        store
            .log_line_answer(user, key, today, run.quality)
            .await
            .map_err(store_failed)?;
    }
    Ok(DrillAnswer {
        quality: run.quality,
        practice: run.practice,
        next_due: date_text(run.item.due),
    })
}

/// The five dashboard numbers.
pub async fn dashboard<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
    thresholds: &Thresholds,
) -> Result<Dashboard, ApiError> {
    dashboard_of(store, user, today, thresholds, None).await
}

/// The dashboard of the games of one speed, or of all of them.
async fn dashboard_of<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
    thresholds: &Thresholds,
    speed: Option<Speed>,
) -> Result<Dashboard, ApiError> {
    let mut games = games_with_evals(store, user).await?;
    let mut reviews = store
        .due_reviews(user, Date::MAX)
        .await
        .map_err(store_failed)?;
    if let Some(speed) = speed {
        games.retain(|(_, game, _)| coach_core::details::details_of_stored(game).speed == speed);
        reviews.retain(|r| games.iter().any(|(id, ..)| *id == r.game));
    }
    let openings = coach_core::openings::report(&games, thresholds);
    Ok(Dashboard::build(
        &games, &reviews, &openings, today, thresholds,
    ))
}

#[cfg(test)]
mod tests {
    use super::file_word;

    #[test]
    fn s10aw_8_a_long_name_in_any_script_still_fits_a_file_name() {
        let long = "棋".repeat(60);
        let name = format!("{0}-vs-{0}-2026-12-15-123456-2.pgn", file_word(&long));
        assert!(name.len() <= 255, "{} bytes", name.len());
        assert_eq!(file_word("Ann O'Neil"), "Ann_O_Neil");
        // Step 10bb part 2 (missed mutants): the cap is 80 bytes, not 79 and not 81
        assert_eq!(file_word(&"a".repeat(100)).len(), 80);
        assert_eq!(file_word(&"a".repeat(80)).len(), 80);
        assert_eq!(
            file_word(&"棋".repeat(60)).chars().count(),
            26,
            "26 x 3 bytes fit 80, a 27th would not"
        );
    }
}
