//! The five ports. Backends implement these; core and the shells depend only on them.
//!
//! Native `async fn` in traits (no async-trait macro). The traits are not
//! object-safe; where a shell needs `Arc<dyn Store>`, the adapters crate will
//! provide a boxed wrapper (decided in the step that first needs one).

use crate::cards::{GameCardData, GameStats};
use crate::details::GameDetails;
use crate::endgames::Attempt;
use crate::error::{EngineError, LlmError, SourceError, StoreError, TablebaseError};
use crate::human2::speeds::SpeedBot;
use crate::model::*;
use crate::movefacts::MoveFacts;
use crate::play::{EngineGameInfo, EngineResult};
use time::{Date, OffsetDateTime};

// a trait is a contract; each method here is part of every Store contract test
pub trait Store: Send + Sync {
    /// Saves a game with its plies. Saving the same `(user, source, source_id)` again changes
    /// nothing and returns the first id with `is_new == false`. Another user may save the same
    /// site game under their own id. A site game the user deleted (`delete_game`) is not saved: it
    /// returns `is_new == false` with id 0.
    fn save_game(
        &self,
        game: &StoredGame,
    ) -> impl Future<Output = Result<SavedGame, StoreError>> + Send;
    /// A user's own games (never study games) in the order they were first saved (oldest first),
    /// so paging is stable.
    fn games(
        &self,
        user: &UserId,
        page: Page,
    ) -> impl Future<Output = Result<Vec<StoredGame>, StoreError>> + Send;
    /// The user's newest own games (latest `played_at` first, the one saved last first on a tie),
    /// at most `limit`. Never another user's.
    fn latest_games(
        &self,
        user: &UserId,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<StoredGame>, StoreError>> + Send;
    /// Games whose details (ending, speed, family, ratings) were never read, oldest first, at
    /// most `limit`, for every user: the rows saved before Step 10e. Used by the backfill only.
    fn games_without_details(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(GameId, StoredGame)>, StoreError>> + Send;
    /// Stores the details read for one game. `NotFound` when the game does not exist. The
    /// origin is not touched: only `save_game` decides whose game it is.
    fn set_game_details(
        &self,
        game: GameId,
        details: &GameDetails,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Games whose opening code was never taken from the book (the rows saved before Step 10bk),
    /// oldest first, at most `limit`, for every user. Used by the backfill only.
    fn games_with_unchecked_code(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(GameId, StoredGame)>, StoreError>> + Send;
    /// Stores a game's opening code and marks it as checked. `NotFound` when the game does not exist.
    fn set_opening_code(
        &self,
        game: GameId,
        code: Option<&str>,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// One page of the user's own games as cards, most recently imported first (newest id
    /// first), in one call: the numbers a card shows, the last move for the final position, and
    /// the stored stats (`None` while a game has none).
    fn game_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> impl Future<Output = Result<Vec<GameCardData>, StoreError>> + Send;
    /// One page of the user's study games (Step 10w) as cards, newest first, and how many study
    /// games the user has. Never an own game, never another user's.
    fn study_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> impl Future<Output = Result<crate::cards::StudyCards, StoreError>> + Send;
    /// One page of the user's games in the query's view (my games or study games) that pass
    /// every filter, as cards, newest first, with how many games pass in all (Step 10h). Words
    /// of one kind are OR, kinds are AND (`SearchQuery::matches` is the rule). Never another
    /// user's game; values are bound, never pasted into SQL.
    fn search_games(
        &self,
        user: &UserId,
        query: &crate::search::SearchQuery,
        page: Page,
    ) -> impl Future<Output = Result<crate::search::SearchResults, StoreError>> + Send;
    /// The filter panel's counts for a search (Step 10ab, `search::facets`): every game of the
    /// view is read once and counted in Rust, so the counts and `search_games` share one rule.
    /// A provided method: no store has its own.
    fn search_facets(
        &self,
        user: &UserId,
        query: &crate::search::SearchQuery,
        ctx: &crate::search::SearchContext,
    ) -> impl Future<Output = Result<crate::search::Facets, StoreError>> + Send
    where
        Self: Sync,
    {
        async move {
            let everything = crate::search::SearchQuery {
                view: query.view,
                filters: Vec::new(),
                unknown: Vec::new(),
                sort: crate::search::Sort::Newest,
                understood_words: 0,
            };
            let all = self
                .search_games(
                    user,
                    &everything,
                    Page {
                        offset: 0,
                        limit: 1_000_000,
                    },
                )
                .await?;
            Ok(crate::search::facets(&all.cards, query, ctx))
        }
    }
    /// Stores a game's card stats, replacing older ones. `NotFound` when the game does not exist.
    fn save_game_stats(
        &self,
        game: GameId,
        stats: &GameStats,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The stored stats of one game, or `None` when it has none.
    fn game_stats(
        &self,
        game: GameId,
    ) -> impl Future<Output = Result<Option<GameStats>, StoreError>> + Send;
    /// Fully analysed games (analysis version at `ANALYSIS_VERSION`) whose stats are missing or
    /// were saved under a different `rules_version`, oldest first, at most `limit`, for every
    /// user. Used by the stats backfill only.
    fn games_needing_stats(
        &self,
        rules_version: u32,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(GameId, StoredGame)>, StoreError>> + Send;
    /// Replaces every fact row of a game with these, saved under `version` (Step 10an).
    /// `NotFound` when the game does not exist.
    fn save_move_facts(
        &self,
        game: GameId,
        version: u32,
        facts: &[MoveFacts],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The stored facts of one game, ordered by ply; empty when it has none.
    fn move_facts(
        &self,
        game: GameId,
    ) -> impl Future<Output = Result<Vec<MoveFacts>, StoreError>> + Send;
    /// Fully analysed games (analysis version at `ANALYSIS_VERSION`) with no fact row saved
    /// under `version`, oldest first, at most `limit`, for every user. Used by the backfill only.
    fn games_needing_facts(
        &self,
        version: u32,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<(GameId, StoredGame)>, StoreError>> + Send;
    /// The moves a typed search finds (Step 10ar, `moments::search`): the user's own moves, the
    /// biggest swing first, one page, with how many were found. Built from the same rows as
    /// `profile_rows` (without the accuracy), so every store gives the same answer and a word means what its profile group counts.
    fn search_moments(
        &self,
        user: &UserId,
        query: &crate::moments::MomentQuery,
        page: Page,
    ) -> impl Future<Output = Result<crate::moments::MomentPage, StoreError>> + Send {
        async move {
            let rows = crate::profile::load(self, user, None, false).await?;
            Ok(crate::moments::search(&rows, query, page))
        }
    }

    /// The filter panel's counts for a moment search (`moments::facets`).
    fn moment_facets(
        &self,
        user: &UserId,
        query: &crate::moments::MomentQuery,
    ) -> impl Future<Output = Result<Vec<crate::moments::FacetGroup>, StoreError>> + Send {
        async move {
            let rows = crate::profile::load(self, user, None, false).await?;
            Ok(crate::moments::facets(&rows, query))
        }
    }

    /// The user's own analysed games with their stored move facts for the weakness profile
    /// (Step 10r): the newest `last` by date, or all, oldest first. Per game its date, colour,
    /// result, time control and accuracy; per move of the user's its facts, SAN and win chance
    /// before and after. Never a study or an engine game. The same on every store (built from
    /// the reads above), so the contract suite holds every store to it.
    fn profile_rows(
        &self,
        user: &UserId,
        last: Option<u32>,
    ) -> impl Future<Output = Result<Vec<crate::profile::ProfileGame>, StoreError>> + Send {
        async move { crate::profile::load(self, user, last, true).await }
    }
    /// The import cursor for this user and site, or `None` before the first import.
    fn sync_state(
        &self,
        user: &UserId,
        source: SourceName,
    ) -> impl Future<Output = Result<Option<SyncState>, StoreError>> + Send;
    /// Replaces the import cursor for this user and `state.source` (one row per pair).
    fn set_sync_state(
        &self,
        user: &UserId,
        state: &SyncState,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Ids of the user's own games in the order they were first saved (oldest first).
    fn game_ids(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<GameId>, StoreError>> + Send;
    /// One game of this user. `NotFound` when the id does not exist or is another user's.
    fn game(
        &self,
        user: &UserId,
        id: GameId,
    ) -> impl Future<Output = Result<StoredGame, StoreError>> + Send;
    /// Saves these evals; a row for a ply that already has one is replaced and every other ply
    /// is left alone, so a run that stopped half way keeps what it finished. `NotFound` when
    /// the game was never saved.
    fn save_ply_evals(
        &self,
        game: GameId,
        evals: &[PlyEval],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The game's evals, ordered by ply.
    fn ply_evals(
        &self,
        game: GameId,
    ) -> impl Future<Output = Result<Vec<PlyEval>, StoreError>> + Send;
    /// The user's own games whose analysis version is below `ANALYSIS_VERSION`, newest first
    /// (latest `played_at`, then the one saved last), with their version and ply count. Never
    /// another user's.
    fn games_to_analyse(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<QueuedGame>, StoreError>> + Send;
    /// Step 10ba: the same list, but only among the user's `newest` own games by play time (an
    /// analysed game still takes its place, so the window never slides to older games). `None` is
    /// every game, as `games_to_analyse`; `Some(0)` is none.
    fn games_to_analyse_newest(
        &self,
        user: &UserId,
        newest: Option<u32>,
    ) -> impl Future<Output = Result<Vec<QueuedGame>, StoreError>> + Send;
    /// The user's study games below `ANALYSIS_VERSION`, newest first. They are analysed after
    /// every own game and are never part of `games_to_analyse` or any count about the user.
    fn study_to_analyse(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<QueuedGame>, StoreError>> + Send;
    /// The user's games against the engine below `ANALYSIS_VERSION`, newest first (Step 10k).
    /// They are analysed after every own and study game and are in no other list or count.
    fn engine_to_analyse(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<QueuedGame>, StoreError>> + Send;
    /// Keeps what only engine games have. `NotFound` when the game is not one of the user's
    /// engine games.
    fn save_engine_game(
        &self,
        user: &UserId,
        game: GameId,
        info: &EngineGameInfo,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// What was kept for an engine game; `None` for any other game or another user's.
    fn engine_game(
        &self,
        user: &UserId,
        game: GameId,
    ) -> impl Future<Output = Result<Option<EngineGameInfo>, StoreError>> + Send;
    /// The user's games against the engine that were played from a position of `game` (Step
    /// 10aw), in move order, then oldest first.
    fn engine_games_from(
        &self,
        user: &UserId,
        game: GameId,
    ) -> impl Future<Output = Result<Vec<crate::play::PlayedFrom>, StoreError>> + Send;
    /// The user's finished engine games, newest first, at most `limit`, for the level suggestion.
    fn engine_results(
        &self,
        user: &UserId,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<EngineResult>, StoreError>> + Send;
    /// Keeps the one game in progress (the state as JSON), replacing the one there was.
    fn save_live_game(
        &self,
        user: &UserId,
        state: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The game in progress, if there is one.
    fn live_game(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Option<String>, StoreError>> + Send;
    /// Forgets the game in progress (nothing happens when there is none).
    fn delete_live_game(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Records that the game now has this analysis version (0 = never). `NotFound` when the id
    /// does not exist or is another user's.
    fn set_analysis_version(
        &self,
        user: &UserId,
        game: GameId,
        version: u8,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// How many of the user's own games are at each analysis version.
    fn analysis_counts(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<AnalysisCounts, StoreError>> + Send;
    /// Fails with `StoreError::NotFound` when `item.game` was never saved by this user.
    /// Adding the same game and ply again replaces its due date and SM-2 state (interval, ease,
    /// repetitions, misses); there is one review per position.
    fn add_review(
        &self,
        user: &UserId,
        item: ReviewItem,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Reviews of the user's own games whose `due` is on or before `today`, oldest first.
    fn due_reviews(
        &self,
        user: &UserId,
        today: Date,
    ) -> impl Future<Output = Result<Vec<ReviewItem>, StoreError>> + Send;
    /// The review of one position, or `None` when this user has none (also for another user's).
    fn review(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> impl Future<Output = Result<Option<ReviewItem>, StoreError>> + Send;
    /// Keeps one attempt at an endgame drill (Step 10l). `NotFound` when the game is not one of
    /// the user's own. Attempts are never games.
    fn save_endgame_attempt(
        &self,
        user: &UserId,
        attempt: &Attempt,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The user's drill attempts, oldest first (the one saved first on a tie).
    fn endgame_attempts(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<Attempt>, StoreError>> + Send;
    /// The SM-2 state of a drill: one per game and ply, replaced by the next. Kept apart from
    /// puzzle reviews, so `due_reviews` and `review` never see it. `NotFound` when the game is
    /// not one of the user's own.
    fn save_endgame_review(
        &self,
        user: &UserId,
        item: ReviewItem,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Every drill review of the user.
    fn endgame_reviews(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<ReviewItem>, StoreError>> + Send;
    /// The SM-2 state of an opening drill line (Step 10q): one per line id, replaced by the next.
    /// The `game` and `ply` of the item are not used (0). Kept apart from puzzle and endgame
    /// reviews, so `due_reviews` and `endgame_reviews` never see it.
    fn save_line_review(
        &self,
        user: &UserId,
        id: &str,
        item: ReviewItem,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Every line review of the user, by line id.
    fn line_reviews(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<(String, ReviewItem)>, StoreError>> + Send;
    /// Notes that the user opened the review of an own game on `day` (Step 10t). The first day is
    /// kept: noting a game again changes nothing. `NotFound` when the game is not one of the
    /// user's own (a study or engine game, another user's, an unknown id).
    fn mark_reviewed(
        &self,
        user: &UserId,
        game: GameId,
        day: Date,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The games the user has opened the review of, with the first day, by game id.
    fn reviewed_games(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<(GameId, Date)>, StoreError>> + Send;
    /// Puts a star on a game or takes it off (Step 10br). Any of the user's games may have one: an
    /// own game, a study game, a game against the engine. Starring twice is the same as once.
    /// `NotFound` when the game is not the user's.
    fn set_star(
        &self,
        user: &UserId,
        game: GameId,
        on: bool,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The games of the user with a star, by game id.
    fn starred_games(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<GameId>, StoreError>> + Send;
    /// The new puzzles kept for `day` (Step 10ax), in the order they were shown; `None` when none
    /// were kept for that day (or every one of them is gone since). Today asks for these first,
    /// so the day's five do not change after every answer.
    fn day_puzzles(
        &self,
        user: &UserId,
        day: Date,
    ) -> impl Future<Output = Result<Option<Vec<PuzzleId>>, StoreError>> + Send;
    /// Keeps the new puzzles of `day`, in order. The first set kept for a day stays: keeping
    /// again changes nothing. `NotFound` when a puzzle is not the user's; nothing is kept then.
    fn keep_day_puzzles(
        &self,
        user: &UserId,
        day: Date,
        ids: &[PuzzleId],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Deletes one of the user's games (Step 10ax) with its plies, evaluations, move facts, stats,
    /// puzzles, reviews and notes. A game that came from Lichess or Chess.com is remembered by its
    /// site id, so a later fetch does not save it again (`save_game` then says `is_new == false`
    /// with id 0); a file or engine game is not remembered. `NotFound` when the game is not the
    /// user's; nothing changes then. The answers log keeps its lines (the streak is history).
    fn delete_game(
        &self,
        user: &UserId,
        game: GameId,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Writes one answer of a line to the answers log (it counts for the streak, like a puzzle).
    fn log_line_answer(
        &self,
        user: &UserId,
        id: &str,
        day: Date,
        quality: u8,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The days a line's answers were scheduled (Step 10bi), oldest first, one per answer.
    /// Practice runs are not logged, so they are not in it.
    fn line_answers(
        &self,
        user: &UserId,
        id: &str,
    ) -> impl Future<Output = Result<Vec<Date>, StoreError>> + Send;
    /// The saved move map of a position at a search depth: one line per candidate move, best
    /// first. `key` is `Fen::position_key`. `None` when this position was never searched at this
    /// depth. Positions are public facts, so the cache is shared by every user.
    /// The saved search of a human level or profile under `key`, made with these limits
    /// (Step 10aj); `None` when that position was never searched so.
    fn human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
    ) -> impl Future<Output = Result<Option<Vec<MapLine>>, StoreError>> + Send;
    /// Saves a search under `key` and its limits, in place of an earlier one.
    fn save_human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
        lines: &[MapLine],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The user's own human profile, as its file text; `None` before the first remake.
    fn human_profile(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Option<String>, StoreError>> + Send;
    /// Saves the user's human profile in place of an earlier one.
    fn save_human_profile(
        &self,
        user: &UserId,
        profile: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The user's own profile of the second human engine (Step 10as) for one speed, or the one
    /// from games of every speed (Step 10bh), as its file text; `None` before it is made. Each is
    /// kept apart from the others and from `human_profile`.
    fn human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
    ) -> impl Future<Output = Result<Option<String>, StoreError>> + Send;
    /// Saves it in place of an earlier one.
    fn save_human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
        profile: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    fn move_map(
        &self,
        key: &str,
        depth: u8,
    ) -> impl Future<Output = Result<Option<Vec<MapLine>>, StoreError>> + Send;
    /// Saves a move map; saving the same `(key, depth)` again replaces it.
    fn save_move_map(
        &self,
        key: &str,
        depth: u8,
        lines: &[MapLine],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Saves a puzzle and returns its id. A position (game and ply) has one puzzle: adding it
    /// again changes nothing and returns the first id. `NotFound` when the user has no such game.
    fn add_puzzle(
        &self,
        user: &UserId,
        puzzle: &NewPuzzle,
    ) -> impl Future<Output = Result<PuzzleId, StoreError>> + Send;
    /// Writes one scheduled answer to the answers log (Step 10n): the position's review key, the
    /// day and the quality it was scheduled with. The log only grows; the streak reads it.
    fn log_puzzle_answer(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        day: Date,
        quality: u8,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Every scheduled puzzle answer of the user (Step 10ax): the position (game and ply) and the
    /// quality it was scheduled with, oldest first. Drill and endgame answers are not in it.
    fn puzzle_answer_log(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<(GameId, u32, u8)>, StoreError>> + Send;
    /// The days on which the user answered at least one puzzle, oldest first, each once.
    fn puzzle_answer_days(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<Date>, StoreError>> + Send;
    /// Keeps one try at a puzzle (Step 10bf) and returns its row number, a later try always a
    /// bigger one. `NotFound` when the user has no such game.
    fn add_puzzle_try(
        &self,
        user: &UserId,
        kept: &PuzzleTry,
    ) -> impl Future<Output = Result<i64, StoreError>> + Send;
    /// Replaces the try in `row`, what a visit that goes on does. `NotFound` when the user has no
    /// such row for that position; nothing changes then.
    fn update_puzzle_try(
        &self,
        user: &UserId,
        row: i64,
        kept: &PuzzleTry,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Every try of the user with its row number, by row number (the order first kept).
    fn puzzle_tries(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<(i64, PuzzleTry)>, StoreError>> + Send;
    /// One puzzle of this user. `NotFound` when the id does not exist or is another user's.
    fn puzzle(
        &self,
        user: &UserId,
        id: PuzzleId,
    ) -> impl Future<Output = Result<Puzzle, StoreError>> + Send;
    /// The user's puzzles from their own games, in the order they were added (oldest first).
    fn puzzles(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<Puzzle>, StoreError>> + Send;
    /// Saves the engine-checked looks of puzzles (Step 10ap), kept and dropped alike. A look of
    /// the same puzzle and kind replaces the earlier one. `NotFound` when a puzzle is not the
    /// user's; nothing is saved then.
    fn save_puzzle_looks(
        &self,
        user: &UserId,
        looks: &[PuzzleLook],
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// Every look of the user's puzzles that was checked, kept or dropped, in the order saved.
    fn puzzle_looks(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<PuzzleLook>, StoreError>> + Send;
    /// Remembers which look a position's review was last scheduled with (Step 10ap), so the next
    /// scheduled answer shows the next one. `NotFound` when the position has no review.
    fn set_last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        look: Look,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    /// The look the position's review was last scheduled with; `None` before its first scheduled
    /// answer, and for a position with no review.
    fn last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> impl Future<Output = Result<Option<Look>, StoreError>> + Send;

    /// Saves one answer to a Lichess practice puzzle (Step 10aq) and returns its order number.
    /// These answers are kept apart: no review, no schedule, and nothing that counts his own
    /// puzzles reads them.
    fn add_outside_answer(
        &self,
        user: &UserId,
        answer: &crate::outside::Answer,
    ) -> impl Future<Output = Result<i64, StoreError>> + Send;
    /// Every practice answer of the user, oldest first, with its order number.
    fn outside_answers(
        &self,
        user: &UserId,
    ) -> impl Future<Output = Result<Vec<crate::outside::Answer>, StoreError>> + Send;
    /// The user's band in a practice theme; `None` before the first answer in it.
    fn outside_level(
        &self,
        user: &UserId,
        theme: crate::outside::OutsideTheme,
    ) -> impl Future<Output = Result<Option<crate::outside::Level>, StoreError>> + Send;
    /// Sets the user's band in a practice theme.
    fn set_outside_level(
        &self,
        user: &UserId,
        theme: crate::outside::OutsideTheme,
        level: crate::outside::Level,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

pub trait Engine: Send + Sync {
    /// Best line plus `limits.multipv - 1` alternatives, best first.
    fn analyse(
        &self,
        fen: &Fen,
        limits: Limits,
    ) -> impl Future<Output = Result<Analysis, EngineError>> + Send;
    /// The same search of the position that `moves` (UCI) lead to from `start`, with the engine
    /// told those moves, so a repetition counts (Step 10am). A move that is not legal where it is
    /// played is `BadFen`.
    fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> impl Future<Output = Result<Analysis, EngineError>> + Send;
}

pub trait GameSource: Send + Sync {
    fn name(&self) -> SourceName;
    /// Games played after `since` (all games when `None`), oldest first.
    fn fetch_since(
        &self,
        user: &str,
        since: Option<OffsetDateTime>,
    ) -> impl Future<Output = Result<Vec<RawGame>, SourceError>> + Send;
}

pub trait LlmClient: Send + Sync {
    /// The response carries token counts so callers can price the call.
    fn complete(
        &self,
        req: LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, LlmError>> + Send;
}

/// Exact results of positions with few pieces (Syzygy tables).
pub trait Tablebase: Send + Sync {
    /// The result of `fen` for the side to move, counting the 50-move rule as starting now.
    /// `None` when the tables do not cover the position: too many pieces, castling still
    /// possible, or the files for its pieces are not there. `BadFen` for an illegal position.
    fn probe(
        &self,
        fen: &Fen,
    ) -> impl Future<Output = Result<Option<TbResult>, TablebaseError>> + Send;
}
