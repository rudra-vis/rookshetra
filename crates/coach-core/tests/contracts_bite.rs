//! Proof that the contract suites bite: each one is run against an
//! implementation with one deliberate flaw and must panic with the matching
//! message. A suite that passes a broken backend would be worthless.
#![cfg(feature = "testing")]

use coach_core::endgames::Attempt;
use coach_core::error::*;
use coach_core::fakes::*;
use coach_core::human2::speeds::SpeedBot;
use coach_core::model::*;
use coach_core::movefacts::MoveFacts;
use coach_core::ports::*;
use coach_core::testing::*;
use time::{Date, Duration, OffsetDateTime};

// ---------- Store ----------

#[derive(Clone, Copy, PartialEq)]
enum StoreFlaw {
    NoDedupe,
    LeakUsers,
    NoPaging,
    DropEvals,
    AcceptUnknownGame,
    IgnoreDate,
    AcceptOrphanReview,
    NewestFirst,
    AlwaysNew,
    SharedAcrossUsers,
    DropPlies,
    LatestOldestFirst,
    LatestIgnoresLimit,
    LatestLeaksUsers,
    SyncNeverReplaced,
    SyncIgnoresSource,
    CodeNotSaved,
    SyncIgnoresUser,
    ReviewOthersGame,
    ReviewDuplicates,
    EvalsOnlyLastSave,
    EvalsUnsorted,
    EvalsLoseFields,
    EvalsIgnoreGame,
    GameIdsLeakUsers,
    ProfileRowsLeakUsers,
    ProfileRowsIgnoreWindow,
    MomentsLeakUsers,
    MomentsNewestFirst,
    MomentFacetsIgnoreQuery,
    GameIdsNewestFirst,
    GameLeaksUsers,
    GameUnknownIsBackendError,
    GameDropsPlies,
    ReviewStateLost,
    ReviewLeaksUsers,
    PuzzleDuplicates,
    PuzzleLeaksUsers,
    PuzzlesLeakUsers,
    PuzzleOrphanAccepted,
    PuzzleUnknownIsBackendError,
    PuzzleLosesLine,
    PuzzlesNewestFirst,
    PuzzleKindForgotten,
    LooksLeakUsers,
    LastLookForgotten,
    OutsideLeakUsers,
    OutsideLevelNotKept,
    AnswerDaysRepeat,
    AnswerDaysLeakUsers,
    PuzzleIdsFromZero,
    QueueOldestFirst,
    QueueKeepsFinished,
    /// Step 10ba: the window counts only the unanalysed games, so it slides to older games.
    QueueWindowSlides,
    QueueLeaksUsers,
    VersionNotStored,
    VersionOfOthersGame,
    CountsLeakUsers,
    CountsMergeV1WithNever,
    MapIgnoresDepth,
    MapNeverReplaced,
    MapLosesMates,
    HumanSearchIgnoresNodes,
    HumanSearchNeverReplaced,
    HumanProfileShared,
    SecondProfileInTheFirst,
    SpeedsShareAProfile,
    HumanEngineForgotten,
    /// A game played from another one forgets which (Step 10aw).
    PlayedFromForgotten,
    /// The games played from a game come back last move first (Step 10aw).
    PlayedFromOutOfOrder,
    CardsOldestFirst,
    CardsLeakUsers,
    StatsNeverReplaced,
    StaleStatsNotListed,
    WaitingGamesNeedStats,
    StaleStatsShownOnCards,
    StudyCardsLeakUsers,
    StudyCardsIncludeOwn,
    StudyTotalIsPageSize,
    SearchLeaksUsers,
    SearchIgnoresView,
    SearchTotalIsPageSize,
    SearchDropsLastFilter,
    /// Step 10ab: the store ignores the sort of a search.
    SearchIgnoresSort,
    /// Step 10an: facts of a game are added to, not replaced.
    FactsNeverReplaced,
    /// Step 10an: a fact loses a field on the way.
    FactsLoseFields,
    /// Step 10an: facts of any version count as present.
    FactsIgnoreVersion,
    /// Step 10o: a store keeps only the lowest theme bit of a row.
    FactsKeepOneTheme,
    /// Step 10ab: the store gives nothing for a very large page (what the panel's counts ask for).
    SearchRefusesAHugePage,
    StudyQueueIncludesOwn,
    /// Step 10k: the engine queue lists own games too.
    EngineQueueIncludesOwn,
    /// Step 10k: engine extras can be kept for a game that is not an engine game.
    EngineGameForAnyGame,
    /// Step 10k: the results come back oldest first.
    EngineResultsOldestFirst,
    /// Step 10k: a second save of the game in progress is ignored.
    LiveGameKeepsTheFirst,
    /// Step 10k: deleting the game in progress does nothing.
    LiveGameNotDeleted,
    /// Step 10af: a search ignores the assist level.
    SearchIgnoresAssist,
    /// Step 10ak: the book line's moves are not kept.
    EngineGameDropsBookMoves,
    /// Step 10l: a user reads another's drill reviews.
    DrillReviewsLeakUsers,
    /// Step 10q: a user reads another's line reviews.
    LineReviewsLeakUsers,
    /// Step 10q: saving a line review again adds a row instead of replacing it.
    LineReviewsNeverReplaced,
    /// `reviewed_games` shows every user's games (Step 10t).
    ReviewedLeaksUsers,
    /// Noting a game again replaces its first day (Step 10t).
    ReviewedKeepsLastDay,
    /// A study game can be noted as reviewed (Step 10t).
    ReviewedAcceptsAnyGame,
    /// `starred_games` shows every user's stars (Step 10br).
    StarsLeakUsers,
    /// A star cannot be taken off (Step 10br).
    StarStaysOn,
    /// Somebody else's game can be starred (Step 10br).
    StarAcceptsAnyGame,
    /// A deleted game's reviews stay behind (Step 10ax).
    DeleteKeepsReviews,
    /// A site game that was deleted comes back when it is saved again (Step 10ax).
    DeletedGameComesBack,
    /// The first five of a day are replaced by the next five kept (Step 10ax).
    DayPuzzlesKeepTheLast,
}

struct FlawedStore {
    inner: FakeStore,
    flaw: StoreFlaw,
    counter: std::sync::atomic::AtomicU32,
    seen_reviews: std::sync::Mutex<Vec<(GameId, u32)>>,
    reviewed_late: std::sync::Mutex<Vec<(UserId, GameId, Date)>>,
    kept_reviews: std::sync::Mutex<Vec<ReviewItem>>,
    day_late: std::sync::Mutex<Vec<(UserId, Date, Vec<PuzzleId>)>>,
    last_saved: std::sync::Mutex<Vec<u32>>,
}

fn flawed(flaw: StoreFlaw) -> FlawedStore {
    FlawedStore {
        inner: FakeStore::default(),
        flaw,
        counter: 0.into(),
        seen_reviews: Default::default(),
        reviewed_late: Default::default(),
        kept_reviews: Default::default(),
        day_late: Default::default(),
        last_saved: Default::default(),
    }
}

impl FlawedStore {
    async fn games_inner(&self, user: &UserId, page: Page) -> Result<Vec<StoredGame>, StoreError> {
        match self.flaw {
            StoreFlaw::LeakUsers => {
                let big = Page {
                    offset: 0,
                    limit: u32::MAX,
                };
                let mut all = self.inner.games(&UserId("ann".into()), big).await?;
                all.extend(self.inner.games(&UserId("bob".into()), big).await?);
                Ok(all
                    .into_iter()
                    .skip(page.offset as usize)
                    .take(page.limit as usize)
                    .collect())
            }
            StoreFlaw::NewestFirst => {
                let big = Page {
                    offset: 0,
                    limit: u32::MAX,
                };
                let mut all = self.inner.games(user, big).await?;
                all.reverse();
                Ok(all
                    .into_iter()
                    .skip(page.offset as usize)
                    .take(page.limit as usize)
                    .collect())
            }
            StoreFlaw::NoPaging => {
                self.inner
                    .games(
                        user,
                        Page {
                            offset: 0,
                            limit: u32::MAX,
                        },
                    )
                    .await
            }
            _ => self.inner.games(user, page).await,
        }
    }
}

impl FlawedStore {
    /// Which bot's profile is read and written: every speed's is one when the store forgets it.
    fn speed_kept(&self, bot: SpeedBot) -> SpeedBot {
        if self.flaw == StoreFlaw::SpeedsShareAProfile {
            SpeedBot::Mixed
        } else {
            bot
        }
    }

    /// Whose profile is read and written: everyone's is one when the store shares it.
    fn profile_owner(&self, user: &UserId) -> UserId {
        if self.flaw == StoreFlaw::HumanProfileShared {
            UserId("ann".into())
        } else {
            user.clone()
        }
    }
}

impl Store for FlawedStore {
    async fn save_game(&self, game: &StoredGame) -> Result<SavedGame, StoreError> {
        if self.flaw == StoreFlaw::DeletedGameComesBack {
            let saved = self.inner.save_game(game).await?;
            // a deleted game (id 0) is reported as a new one
            return Ok(SavedGame {
                is_new: saved.is_new || saved.id.0 == 0,
                ..saved
            });
        }
        if self.flaw == StoreFlaw::NoDedupe {
            let n = self
                .counter
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let g = StoredGame {
                source_id: format!("{}#{n}", game.source_id),
                ..game.clone()
            };
            return self.inner.save_game(&g).await;
        }
        if self.flaw == StoreFlaw::SharedAcrossUsers {
            // dedupes on (source, source_id) only, so the second user's copy is lost
            let g = StoredGame {
                user: UserId("ann".into()),
                ..game.clone()
            };
            return self.inner.save_game(&g).await;
        }
        let saved = self.inner.save_game(game).await?;
        Ok(SavedGame {
            is_new: saved.is_new || self.flaw == StoreFlaw::AlwaysNew,
            ..saved
        })
    }
    async fn games(&self, user: &UserId, page: Page) -> Result<Vec<StoredGame>, StoreError> {
        let mut games = self.games_inner(user, page).await?;
        if self.flaw == StoreFlaw::DropPlies {
            for g in &mut games {
                g.plies.clear();
            }
        }
        Ok(games)
    }
    async fn latest_games(&self, user: &UserId, limit: u32) -> Result<Vec<StoredGame>, StoreError> {
        let user = if self.flaw == StoreFlaw::LatestLeaksUsers {
            &UserId("bob".into())
        } else {
            user
        };
        let limit = if self.flaw == StoreFlaw::LatestIgnoresLimit {
            u32::MAX
        } else {
            limit
        };
        let mut games = self.inner.latest_games(user, limit).await?;
        if self.flaw == StoreFlaw::LatestOldestFirst {
            games.reverse();
        }
        Ok(games)
    }
    async fn study_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> Result<coach_core::cards::StudyCards, StoreError> {
        let user = if self.flaw == StoreFlaw::StudyCardsLeakUsers {
            &UserId("bob".into())
        } else {
            user
        };
        let mut found = self.inner.study_cards(user, page).await?;
        if self.flaw == StoreFlaw::StudyCardsIncludeOwn {
            found.cards.extend(self.inner.game_cards(user, page).await?);
        }
        if self.flaw == StoreFlaw::StudyTotalIsPageSize {
            found.total = u32::try_from(found.cards.len()).unwrap_or(0);
        }
        Ok(found)
    }
    async fn search_games(
        &self,
        user: &UserId,
        query: &coach_core::search::SearchQuery,
        page: Page,
    ) -> Result<coach_core::search::SearchResults, StoreError> {
        let mut assist_free = query.clone();
        if self.flaw == StoreFlaw::SearchIgnoresAssist {
            assist_free
                .filters
                .retain(|f| !matches!(f, coach_core::search::Filter::Assist(_)));
        }
        let query = &assist_free;
        let user = if self.flaw == StoreFlaw::SearchLeaksUsers {
            &UserId("bob".into())
        } else {
            user
        };
        let mut query = query.clone();
        if self.flaw == StoreFlaw::SearchDropsLastFilter {
            query.filters.pop();
        }
        if self.flaw == StoreFlaw::SearchIgnoresSort {
            query.sort = coach_core::search::Sort::Newest;
        }
        if self.flaw == StoreFlaw::SearchRefusesAHugePage && page.limit > 1000 {
            return Ok(coach_core::search::SearchResults {
                total: 0,
                cards: Vec::new(),
            });
        }
        let mut found = self.inner.search_games(user, &query, page).await?;
        if self.flaw == StoreFlaw::SearchIgnoresView {
            // asks for the other view too and adds its games
            query.view = match query.view {
                coach_core::details::Origin::Own => coach_core::details::Origin::Study,
                coach_core::details::Origin::Study | coach_core::details::Origin::Engine => {
                    coach_core::details::Origin::Own
                }
            };
            found
                .cards
                .extend(self.inner.search_games(user, &query, page).await?.cards);
        }
        if self.flaw == StoreFlaw::SearchTotalIsPageSize {
            found.total = u32::try_from(found.cards.len()).unwrap_or(0);
        }
        Ok(found)
    }
    async fn study_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        let mut all = self.inner.study_to_analyse(user).await?;
        if self.flaw == StoreFlaw::StudyQueueIncludesOwn {
            all.extend(self.inner.games_to_analyse(user).await?);
        }
        Ok(all)
    }
    async fn engine_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        let mut all = self.inner.engine_to_analyse(user).await?;
        if self.flaw == StoreFlaw::EngineQueueIncludesOwn {
            all.extend(self.inner.games_to_analyse(user).await?);
        }
        Ok(all)
    }
    async fn save_engine_game(
        &self,
        user: &UserId,
        game: GameId,
        info: &coach_core::play::EngineGameInfo,
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::EngineGameForAnyGame {
            return self
                .inner
                .save_engine_game(user, game, info)
                .await
                .or(Ok(()));
        }
        if self.flaw == StoreFlaw::EngineGameDropsBookMoves {
            let mut dropped = info.clone();
            dropped.book_moves = None;
            return self.inner.save_engine_game(user, game, &dropped).await;
        }
        if self.flaw == StoreFlaw::PlayedFromForgotten {
            let mut dropped = info.clone();
            dropped.from_game = None;
            dropped.from_ply = None;
            return self.inner.save_engine_game(user, game, &dropped).await;
        }
        if self.flaw == StoreFlaw::HumanEngineForgotten {
            let mut dropped = info.clone();
            dropped.human_engine = None;
            return self.inner.save_engine_game(user, game, &dropped).await;
        }
        self.inner.save_engine_game(user, game, info).await
    }
    async fn engine_game(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Option<coach_core::play::EngineGameInfo>, StoreError> {
        self.inner.engine_game(user, game).await
    }
    async fn engine_games_from(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Vec<coach_core::play::PlayedFrom>, StoreError> {
        let mut all = self.inner.engine_games_from(user, game).await?;
        if self.flaw == StoreFlaw::PlayedFromOutOfOrder {
            all.reverse();
        }
        Ok(all)
    }
    async fn engine_results(
        &self,
        user: &UserId,
        limit: u32,
    ) -> Result<Vec<coach_core::play::EngineResult>, StoreError> {
        let mut all = self.inner.engine_results(user, limit).await?;
        if self.flaw == StoreFlaw::EngineResultsOldestFirst {
            all.reverse();
        }
        Ok(all)
    }
    async fn save_live_game(&self, user: &UserId, state: &str) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::LiveGameKeepsTheFirst
            && self.inner.live_game(user).await?.is_some()
        {
            return Ok(());
        }
        self.inner.save_live_game(user, state).await
    }
    async fn live_game(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        self.inner.live_game(user).await
    }
    async fn delete_live_game(&self, user: &UserId) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::LiveGameNotDeleted {
            return Ok(());
        }
        self.inner.delete_live_game(user).await
    }
    async fn game_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> Result<Vec<coach_core::cards::GameCardData>, StoreError> {
        let user = if self.flaw == StoreFlaw::CardsLeakUsers {
            &UserId("bob".into())
        } else {
            user
        };
        let mut cards = self.inner.game_cards(user, page).await?;
        if self.flaw == StoreFlaw::CardsOldestFirst {
            cards.reverse();
        }
        if self.flaw == StoreFlaw::StaleStatsShownOnCards {
            for c in &mut cards {
                if c.stats.is_none() {
                    c.stats = self.inner.game_stats(c.id).await?;
                }
            }
        }
        Ok(cards)
    }
    async fn save_game_stats(
        &self,
        game: GameId,
        stats: &coach_core::cards::GameStats,
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::StatsNeverReplaced
            && self.inner.game_stats(game).await?.is_some()
        {
            return Ok(());
        }
        self.inner.save_game_stats(game, stats).await
    }
    async fn game_stats(
        &self,
        game: GameId,
    ) -> Result<Option<coach_core::cards::GameStats>, StoreError> {
        self.inner.game_stats(game).await
    }
    async fn games_needing_stats(
        &self,
        rules_version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        match self.flaw {
            // looks only for games with no stats at all
            StoreFlaw::StaleStatsNotListed => {
                let mut out = Vec::new();
                for (id, g) in self
                    .inner
                    .games_needing_stats(rules_version, u32::MAX)
                    .await?
                {
                    if self.inner.game_stats(id).await?.is_none() {
                        out.push((id, g));
                    }
                }
                out.truncate(limit as usize);
                Ok(out)
            }
            StoreFlaw::WaitingGamesNeedStats => {
                // lists every game, analysed or not, that has no current stats
                let mut out = Vec::new();
                let ids = self.inner.game_ids(&UserId("ann".into())).await?;
                for id in ids {
                    let g = self.inner.game(&UserId("ann".into()), id).await?;
                    let current = self.inner.game_stats(id).await?;
                    if current.is_none_or(|s| s.rules_version != rules_version) {
                        out.push((id, g));
                    }
                }
                out.truncate(limit as usize);
                Ok(out)
            }
            _ => self.inner.games_needing_stats(rules_version, limit).await,
        }
    }
    async fn save_move_facts(
        &self,
        game: GameId,
        version: u32,
        facts: &[MoveFacts],
    ) -> Result<(), StoreError> {
        let mut rows = facts.to_vec();
        if self.flaw == StoreFlaw::FactsNeverReplaced {
            let mut kept = self.inner.move_facts(game).await?;
            kept.retain(|k| rows.iter().all(|r| r.ply != k.ply));
            rows.extend(kept);
        }
        if self.flaw == StoreFlaw::FactsKeepOneTheme {
            for r in &mut rows {
                r.themes &= r.themes.wrapping_neg();
            }
        }
        if self.flaw == StoreFlaw::FactsLoseFields {
            for r in &mut rows {
                r.clock_share = None;
            }
        }
        self.inner.save_move_facts(game, version, &rows).await
    }
    async fn move_facts(&self, game: GameId) -> Result<Vec<MoveFacts>, StoreError> {
        self.inner.move_facts(game).await
    }
    async fn games_needing_facts(
        &self,
        version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        if self.flaw == StoreFlaw::FactsIgnoreVersion {
            let mut out = Vec::new();
            for (id, g) in self.inner.games_needing_facts(version, u32::MAX).await? {
                if self.inner.move_facts(id).await?.is_empty() {
                    out.push((id, g));
                }
            }
            out.truncate(limit as usize);
            return Ok(out);
        }
        self.inner.games_needing_facts(version, limit).await
    }
    async fn games_without_details(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        self.inner.games_without_details(limit).await
    }
    async fn set_game_details(
        &self,
        game: GameId,
        details: &coach_core::details::GameDetails,
    ) -> Result<(), StoreError> {
        self.inner.set_game_details(game, details).await
    }
    async fn games_with_unchecked_code(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        self.inner.games_with_unchecked_code(limit).await
    }
    async fn set_opening_code(&self, game: GameId, code: Option<&str>) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::CodeNotSaved {
            return Ok(());
        }
        self.inner.set_opening_code(game, code).await
    }
    async fn sync_state(
        &self,
        user: &UserId,
        source: SourceName,
    ) -> Result<Option<SyncState>, StoreError> {
        let user = if self.flaw == StoreFlaw::SyncIgnoresUser {
            &UserId("ann".into())
        } else {
            user
        };
        let source = if self.flaw == StoreFlaw::SyncIgnoresSource {
            SourceName::Lichess
        } else {
            source
        };
        self.inner.sync_state(user, source).await
    }
    async fn set_sync_state(&self, user: &UserId, state: &SyncState) -> Result<(), StoreError> {
        match self.flaw {
            StoreFlaw::SyncNeverReplaced
                if self.inner.sync_state(user, state.source).await?.is_some() =>
            {
                Ok(())
            }
            StoreFlaw::SyncIgnoresUser => {
                self.inner
                    .set_sync_state(&UserId("ann".into()), state)
                    .await
            }
            StoreFlaw::SyncIgnoresSource => {
                let s = SyncState {
                    source: SourceName::Lichess,
                    ..state.clone()
                };
                self.inner.set_sync_state(user, &s).await
            }
            _ => self.inner.set_sync_state(user, state).await,
        }
    }
    async fn save_ply_evals(&self, game: GameId, evals: &[PlyEval]) -> Result<(), StoreError> {
        match self.flaw {
            StoreFlaw::DropEvals => Ok(()),
            StoreFlaw::AcceptUnknownGame => match self.inner.save_ply_evals(game, evals).await {
                Err(StoreError::NotFound(_)) => Ok(()),
                other => other,
            },
            StoreFlaw::EvalsOnlyLastSave => {
                *self.last_saved.lock().unwrap_or_else(|e| e.into_inner()) =
                    evals.iter().map(|e| e.ply).collect();
                self.inner.save_ply_evals(game, evals).await
            }
            _ => self.inner.save_ply_evals(game, evals).await,
        }
    }
    async fn ply_evals(&self, game: GameId) -> Result<Vec<PlyEval>, StoreError> {
        match self.flaw {
            StoreFlaw::EvalsOnlyLastSave => {
                let keep = self
                    .last_saved
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let mut all = self.inner.ply_evals(game).await?;
                all.retain(|e| keep.contains(&e.ply));
                Ok(all)
            }
            StoreFlaw::EvalsUnsorted => {
                let mut all = self.inner.ply_evals(game).await?;
                all.reverse();
                Ok(all)
            }
            StoreFlaw::EvalsLoseFields => Ok(self
                .inner
                .ply_evals(game)
                .await?
                .into_iter()
                .map(|e| PlyEval::bare(e.ply, e.eval))
                .collect()),
            StoreFlaw::EvalsIgnoreGame => self.inner.ply_evals(GameId(1)).await,
            _ => self.inner.ply_evals(game).await,
        }
    }
    async fn search_moments(
        &self,
        user: &UserId,
        query: &coach_core::moments::MomentQuery,
        page: Page,
    ) -> Result<coach_core::moments::MomentPage, StoreError> {
        match self.flaw {
            // Step 10ar: another user's moves are found too
            StoreFlaw::MomentsLeakUsers => {
                let mut found = self.inner.search_moments(user, query, page).await?;
                let bobs = self
                    .inner
                    .search_moments(&UserId("bob".into()), query, page)
                    .await?;
                found.total += bobs.total;
                found.moments.extend(bobs.moments);
                Ok(found)
            }
            // Step 10ar: the smallest swing first
            StoreFlaw::MomentsNewestFirst => {
                let mut found = self.inner.search_moments(user, query, page).await?;
                found.moments.reverse();
                Ok(found)
            }
            _ => self.inner.search_moments(user, query, page).await,
        }
    }
    async fn moment_facets(
        &self,
        user: &UserId,
        query: &coach_core::moments::MomentQuery,
    ) -> Result<Vec<coach_core::moments::FacetGroup>, StoreError> {
        match self.flaw {
            // Step 10ar: counts that ignore which word was asked
            StoreFlaw::MomentFacetsIgnoreQuery => {
                let mut found = self.inner.moment_facets(user, query).await?;
                for g in &mut found {
                    for v in &mut g.values {
                        v.count = 0;
                    }
                }
                Ok(found)
            }
            _ => self.inner.moment_facets(user, query).await,
        }
    }
    async fn profile_rows(
        &self,
        user: &UserId,
        last: Option<u32>,
    ) -> Result<Vec<coach_core::profile::ProfileGame>, StoreError> {
        match self.flaw {
            // Step 10r: another user's games in the profile
            StoreFlaw::ProfileRowsLeakUsers => {
                let mut all = self.inner.profile_rows(&UserId("ann".into()), last).await?;
                all.extend(self.inner.profile_rows(&UserId("bob".into()), last).await?);
                Ok(all)
            }
            // Step 10r: every game, whatever window was asked for
            StoreFlaw::ProfileRowsIgnoreWindow => self.inner.profile_rows(user, None).await,
            _ => self.inner.profile_rows(user, last).await,
        }
    }
    async fn game_ids(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        match self.flaw {
            StoreFlaw::GameIdsLeakUsers => {
                let mut all = self.inner.game_ids(&UserId("ann".into())).await?;
                all.extend(self.inner.game_ids(&UserId("bob".into())).await?);
                all.sort_by_key(|g| g.0);
                Ok(all)
            }
            StoreFlaw::GameIdsNewestFirst => {
                let mut ids = self.inner.game_ids(user).await?;
                ids.reverse();
                Ok(ids)
            }
            _ => self.inner.game_ids(user).await,
        }
    }
    async fn game(&self, user: &UserId, id: GameId) -> Result<StoredGame, StoreError> {
        match self.flaw {
            StoreFlaw::GameLeaksUsers => {
                for who in ["ann", "bob"] {
                    if let Ok(g) = self.inner.game(&UserId(who.into()), id).await {
                        return Ok(g);
                    }
                }
                Err(StoreError::NotFound("game".into()))
            }
            StoreFlaw::GameUnknownIsBackendError => match self.inner.game(user, id).await {
                Err(StoreError::NotFound(m)) if id == GameId(999) => Err(StoreError::Backend(m)),
                other => other,
            },
            StoreFlaw::GameDropsPlies => {
                let mut g = self.inner.game(user, id).await?;
                g.plies.clear();
                Ok(g)
            }
            _ => self.inner.game(user, id).await,
        }
    }
    async fn games_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        match self.flaw {
            StoreFlaw::QueueOldestFirst => {
                let mut all = self.inner.games_to_analyse(user).await?;
                all.reverse();
                Ok(all)
            }
            StoreFlaw::QueueKeepsFinished => {
                let mut all = self.inner.games_to_analyse(user).await?;
                for q in &mut all {
                    q.version = 0;
                }
                let done = self.inner.analysis_counts(user).await?.v2;
                // a finished game still listed: pad with a copy of the first entry
                if let Some(first) = all.first().copied().filter(|_| done > 0) {
                    all.push(first);
                }
                Ok(all)
            }
            StoreFlaw::QueueLeaksUsers => {
                let mut all = self.inner.games_to_analyse(&UserId("ann".into())).await?;
                all.extend(self.inner.games_to_analyse(&UserId("bob".into())).await?);
                Ok(all)
            }
            _ => self.inner.games_to_analyse(user).await,
        }
    }
    async fn games_to_analyse_newest(
        &self,
        user: &UserId,
        newest: Option<u32>,
    ) -> Result<Vec<QueuedGame>, StoreError> {
        if self.flaw == StoreFlaw::QueueWindowSlides {
            let mut all = self.inner.games_to_analyse(user).await?;
            all.truncate(newest.map_or(usize::MAX, |n| n as usize));
            return Ok(all);
        }
        self.inner.games_to_analyse_newest(user, newest).await
    }
    async fn set_analysis_version(
        &self,
        user: &UserId,
        game: GameId,
        version: u8,
    ) -> Result<(), StoreError> {
        match self.flaw {
            StoreFlaw::VersionNotStored => Ok(()),
            StoreFlaw::VersionOfOthersGame => {
                // skips the owner check
                let owner = UserId("ann".into());
                let other = UserId("bob".into());
                match self.inner.set_analysis_version(&owner, game, version).await {
                    Err(StoreError::NotFound(_)) => {
                        self.inner.set_analysis_version(&other, game, version).await
                    }
                    r => r,
                }
            }
            _ => self.inner.set_analysis_version(user, game, version).await,
        }
    }
    async fn analysis_counts(&self, user: &UserId) -> Result<AnalysisCounts, StoreError> {
        match self.flaw {
            StoreFlaw::CountsLeakUsers => {
                let a = self.inner.analysis_counts(&UserId("ann".into())).await?;
                let b = self.inner.analysis_counts(&UserId("bob".into())).await?;
                Ok(AnalysisCounts {
                    never: a.never + b.never,
                    v1: a.v1 + b.v1,
                    v2: a.v2 + b.v2,
                })
            }
            StoreFlaw::CountsMergeV1WithNever => {
                let c = self.inner.analysis_counts(user).await?;
                Ok(AnalysisCounts {
                    never: c.never + c.v1,
                    v1: 0,
                    v2: c.v2,
                })
            }
            _ => self.inner.analysis_counts(user).await,
        }
    }
    async fn human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
    ) -> Result<Option<Vec<MapLine>>, StoreError> {
        let nodes = if self.flaw == StoreFlaw::HumanSearchIgnoresNodes {
            2_000_000
        } else {
            nodes
        };
        self.inner.human_search(key, depth, nodes).await
    }

    async fn save_human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::HumanSearchNeverReplaced
            && self.inner.human_search(key, depth, nodes).await?.is_some()
        {
            return Ok(());
        }
        self.inner.save_human_search(key, depth, nodes, lines).await
    }

    async fn human_profile(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        let user = self.profile_owner(user);
        self.inner.human_profile(&user).await
    }

    async fn save_human_profile(&self, user: &UserId, profile: &str) -> Result<(), StoreError> {
        let user = self.profile_owner(user);
        self.inner.save_human_profile(&user, profile).await
    }

    async fn human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
    ) -> Result<Option<String>, StoreError> {
        if self.flaw == StoreFlaw::SecondProfileInTheFirst {
            return self.inner.human_profile(user).await;
        }
        let bot = self.speed_kept(bot);
        self.inner.human2_profile(user, bot).await
    }

    async fn save_human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
        profile: &str,
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::SecondProfileInTheFirst {
            return self.inner.save_human_profile(user, profile).await;
        }
        let bot = self.speed_kept(bot);
        self.inner.save_human2_profile(user, bot, profile).await
    }

    async fn move_map(&self, key: &str, depth: u8) -> Result<Option<Vec<MapLine>>, StoreError> {
        // one map per position, whatever the depth
        let depth = if self.flaw == StoreFlaw::MapIgnoresDepth {
            12
        } else {
            depth
        };
        let map = self.inner.move_map(key, depth).await?;
        Ok(match (self.flaw, map) {
            (StoreFlaw::MapLosesMates, Some(lines)) => Some(
                lines
                    .into_iter()
                    .map(|l| MapLine {
                        eval: match l.eval {
                            Eval::Mate(_) => Eval::Cp(0),
                            other => other,
                        },
                        ..l
                    })
                    .collect(),
            ),
            (_, map) => map,
        })
    }
    async fn save_move_map(
        &self,
        key: &str,
        depth: u8,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        let depth = if self.flaw == StoreFlaw::MapIgnoresDepth {
            12
        } else {
            depth
        };
        // the first map saved for a position and depth is kept for ever
        if self.flaw == StoreFlaw::MapNeverReplaced
            && self.inner.move_map(key, depth).await?.is_some()
        {
            return Ok(());
        }
        self.inner.save_move_map(key, depth, lines).await
    }
    async fn add_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        let item = if self.flaw == StoreFlaw::ReviewStateLost {
            ReviewItem::new(item.game, item.ply, item.due)
        } else {
            item
        };
        if self.flaw == StoreFlaw::ReviewDuplicates {
            // the lock guard lives only inside this block, never across an .await
            let again = {
                let mut seen = self.seen_reviews.lock().unwrap_or_else(|e| e.into_inner());
                let again = seen.contains(&(item.game, item.ply));
                if !again {
                    seen.push((item.game, item.ply));
                }
                again
            };
            if again {
                // a second add keeps the old row and files a new one under another ply
                let twin = ReviewItem {
                    ply: item.ply + 1_000,
                    ..item
                };
                return self.inner.add_review(user, twin).await;
            }
        }
        if self.flaw == StoreFlaw::ReviewOthersGame {
            let owner = UserId("ann".into());
            return self.inner.add_review(&owner, item).await;
        }
        match self.inner.add_review(user, item).await {
            Err(StoreError::NotFound(_)) if self.flaw == StoreFlaw::AcceptOrphanReview => Ok(()),
            other => other,
        }
    }
    async fn due_reviews(&self, user: &UserId, today: Date) -> Result<Vec<ReviewItem>, StoreError> {
        let today = if self.flaw == StoreFlaw::IgnoreDate {
            Date::MAX
        } else {
            today
        };
        self.inner.due_reviews(user, today).await
    }
    async fn review(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<ReviewItem>, StoreError> {
        let user = if self.flaw == StoreFlaw::ReviewLeaksUsers {
            UserId("ann".into())
        } else {
            user.clone()
        };
        let found = self.inner.review(&user, game, ply).await?;
        if found.is_none() && self.flaw == StoreFlaw::DeleteKeepsReviews {
            let kept = self.kept_reviews.lock().unwrap_or_else(|e| e.into_inner());
            return Ok(kept
                .iter()
                .find(|r| r.game == game && r.ply == ply)
                .copied());
        }
        Ok(found)
    }
    async fn save_endgame_attempt(&self, user: &UserId, a: &Attempt) -> Result<(), StoreError> {
        self.inner.save_endgame_attempt(user, a).await
    }
    async fn endgame_attempts(&self, user: &UserId) -> Result<Vec<Attempt>, StoreError> {
        self.inner.endgame_attempts(user).await
    }
    async fn save_endgame_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        self.inner.save_endgame_review(user, item).await
    }
    async fn endgame_reviews(&self, user: &UserId) -> Result<Vec<ReviewItem>, StoreError> {
        let user = if self.flaw == StoreFlaw::DrillReviewsLeakUsers {
            UserId("ann".into())
        } else {
            user.clone()
        };
        self.inner.endgame_reviews(&user).await
    }
    async fn save_line_review(
        &self,
        user: &UserId,
        id: &str,
        item: ReviewItem,
    ) -> Result<(), StoreError> {
        let id = if self.flaw == StoreFlaw::LineReviewsNeverReplaced {
            // a new key every time: the old row stays
            let n = self
                .counter
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            format!("{id}#{n}")
        } else {
            id.to_owned()
        };
        self.inner.save_line_review(user, &id, item).await
    }
    async fn line_reviews(&self, user: &UserId) -> Result<Vec<(String, ReviewItem)>, StoreError> {
        let user = if self.flaw == StoreFlaw::LineReviewsLeakUsers {
            UserId("ann".into())
        } else {
            user.clone()
        };
        self.inner.line_reviews(&user).await
    }
    async fn mark_reviewed(
        &self,
        user: &UserId,
        game: GameId,
        day: Date,
    ) -> Result<(), StoreError> {
        match self.flaw {
            // the last day wins: the old one is not kept
            StoreFlaw::ReviewedKeepsLastDay => {
                let mut kept = self.reviewed_late.lock().unwrap_or_else(|e| e.into_inner());
                kept.retain(|(u, g, _)| !(u == user && *g == game));
                kept.push((user.clone(), game, day));
                Ok(())
            }
            // no check that it is an own game
            StoreFlaw::ReviewedAcceptsAnyGame => {
                let mut kept = self.reviewed_late.lock().unwrap_or_else(|e| e.into_inner());
                kept.push((user.clone(), game, day));
                Ok(())
            }
            _ => self.inner.mark_reviewed(user, game, day).await,
        }
    }
    async fn set_star(&self, user: &UserId, game: GameId, on: bool) -> Result<(), StoreError> {
        match self.flaw {
            StoreFlaw::StarStaysOn if !on => Ok(()),
            StoreFlaw::StarAcceptsAnyGame => {
                // whoever has the game gets the star
                let _ = self.inner.set_star(user, game, on).await;
                Ok(())
            }
            _ => self.inner.set_star(user, game, on).await,
        }
    }
    async fn starred_games(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        let user = if self.flaw == StoreFlaw::StarsLeakUsers {
            UserId("ann".into())
        } else {
            user.clone()
        };
        self.inner.starred_games(&user).await
    }
    async fn delete_game(&self, user: &UserId, game: GameId) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::DeleteKeepsReviews {
            // the game goes, but its review is written again afterwards
            let reviews = self.inner.review(user, game, 2).await?;
            self.inner.delete_game(user, game).await?;
            if let Some(r) = reviews {
                self.kept_reviews
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(r);
            }
            return Ok(());
        }
        self.inner.delete_game(user, game).await
    }
    async fn day_puzzles(
        &self,
        user: &UserId,
        day: Date,
    ) -> Result<Option<Vec<PuzzleId>>, StoreError> {
        if self.flaw == StoreFlaw::DayPuzzlesKeepTheLast {
            let late = self.day_late.lock().unwrap_or_else(|e| e.into_inner());
            return Ok(late
                .iter()
                .find(|(u, d, _)| u == user && *d == day)
                .map(|(_, _, ids)| ids.clone()));
        }
        self.inner.day_puzzles(user, day).await
    }
    async fn keep_day_puzzles(
        &self,
        user: &UserId,
        day: Date,
        ids: &[PuzzleId],
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::DayPuzzlesKeepTheLast {
            // the last five win: the first set is replaced
            self.inner.keep_day_puzzles(user, day, ids).await?;
            let mut late = self.day_late.lock().unwrap_or_else(|e| e.into_inner());
            late.retain(|(u, d, _)| !(u == user && *d == day));
            late.push((user.clone(), day, ids.to_vec()));
            return Ok(());
        }
        self.inner.keep_day_puzzles(user, day, ids).await
    }
    async fn reviewed_games(&self, user: &UserId) -> Result<Vec<(GameId, Date)>, StoreError> {
        let user = if self.flaw == StoreFlaw::ReviewedLeaksUsers {
            UserId("ann".into())
        } else {
            user.clone()
        };
        if matches!(
            self.flaw,
            StoreFlaw::ReviewedKeepsLastDay | StoreFlaw::ReviewedAcceptsAnyGame
        ) {
            let kept = self.reviewed_late.lock().unwrap_or_else(|e| e.into_inner());
            let mut out: Vec<(GameId, Date)> = kept
                .iter()
                .filter(|(u, _, _)| *u == user)
                .map(|(_, g, d)| (*g, *d))
                .collect();
            out.sort_by_key(|(g, _)| g.0);
            return Ok(out);
        }
        self.inner.reviewed_games(&user).await
    }
    async fn log_line_answer(
        &self,
        user: &UserId,
        id: &str,
        day: Date,
        quality: u8,
    ) -> Result<(), StoreError> {
        self.inner.log_line_answer(user, id, day, quality).await
    }
    async fn line_answers(&self, user: &UserId, id: &str) -> Result<Vec<Date>, StoreError> {
        self.inner.line_answers(user, id).await
    }
    async fn add_puzzle(&self, user: &UserId, puzzle: &NewPuzzle) -> Result<PuzzleId, StoreError> {
        if self.flaw == StoreFlaw::PuzzleDuplicates {
            let again = {
                let mut seen = self.seen_reviews.lock().unwrap_or_else(|e| e.into_inner());
                let again = seen.contains(&(puzzle.game, puzzle.ply));
                if !again {
                    seen.push((puzzle.game, puzzle.ply));
                }
                again
            };
            if again {
                let twin = NewPuzzle {
                    kind: coach_core::model::PuzzleKind::Mistake,
                    ply: puzzle.ply + 1_000,
                    ..puzzle.clone()
                };
                return self.inner.add_puzzle(user, &twin).await;
            }
        }
        match self.inner.add_puzzle(user, puzzle).await {
            Err(StoreError::NotFound(_)) if self.flaw == StoreFlaw::PuzzleOrphanAccepted => {
                Ok(PuzzleId(77))
            }
            Ok(id) if self.flaw == StoreFlaw::PuzzleIdsFromZero => Ok(PuzzleId(id.0 - 1)),
            other => other,
        }
    }
    async fn log_puzzle_answer(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        day: time::Date,
        quality: u8,
    ) -> Result<(), StoreError> {
        self.inner
            .log_puzzle_answer(user, game, ply, day, quality)
            .await
    }
    async fn puzzle_answer_log(&self, user: &UserId) -> Result<Vec<(GameId, u32, u8)>, StoreError> {
        self.inner.puzzle_answer_log(user).await
    }
    async fn add_puzzle_try(&self, user: &UserId, kept: &PuzzleTry) -> Result<i64, StoreError> {
        self.inner.add_puzzle_try(user, kept).await
    }
    async fn update_puzzle_try(
        &self,
        user: &UserId,
        row: i64,
        kept: &PuzzleTry,
    ) -> Result<(), StoreError> {
        self.inner.update_puzzle_try(user, row, kept).await
    }
    async fn puzzle_tries(&self, user: &UserId) -> Result<Vec<(i64, PuzzleTry)>, StoreError> {
        self.inner.puzzle_tries(user).await
    }
    async fn puzzle_answer_days(&self, user: &UserId) -> Result<Vec<time::Date>, StoreError> {
        match self.flaw {
            StoreFlaw::AnswerDaysRepeat => {
                // one entry per answer, not per day
                let mut days = self.inner.puzzle_answer_days(user).await?;
                if let Some(first) = days.first().copied() {
                    days.insert(0, first);
                }
                Ok(days)
            }
            StoreFlaw::AnswerDaysLeakUsers => {
                let mut all = self.inner.puzzle_answer_days(&UserId("ann".into())).await?;
                all.extend(self.inner.puzzle_answer_days(&UserId("bob".into())).await?);
                all.sort();
                all.dedup();
                Ok(all)
            }
            _ => self.inner.puzzle_answer_days(user).await,
        }
    }
    async fn puzzle(&self, user: &UserId, id: PuzzleId) -> Result<Puzzle, StoreError> {
        match self.flaw {
            StoreFlaw::PuzzleKindForgotten => {
                let mut p = self.inner.puzzle(user, id).await?;
                p.kind = PuzzleKind::Mistake;
                Ok(p)
            }
            StoreFlaw::PuzzleLeaksUsers => {
                let found = self.inner.puzzle(&UserId("ann".into()), id).await;
                match found {
                    Ok(p) => Ok(p),
                    Err(_) => self.inner.puzzle(&UserId("bob".into()), id).await,
                }
            }
            StoreFlaw::PuzzleUnknownIsBackendError => match self.inner.puzzle(user, id).await {
                Err(StoreError::NotFound(m)) if id == PuzzleId(999) => Err(StoreError::Backend(m)),
                other => other,
            },
            StoreFlaw::PuzzleLosesLine => {
                let mut p = self.inner.puzzle(user, id).await?;
                p.line.truncate(1);
                Ok(p)
            }
            _ => self.inner.puzzle(user, id).await,
        }
    }
    async fn puzzles(&self, user: &UserId) -> Result<Vec<Puzzle>, StoreError> {
        match self.flaw {
            StoreFlaw::PuzzlesLeakUsers => {
                let mut all = self.inner.puzzles(&UserId("ann".into())).await?;
                all.extend(self.inner.puzzles(&UserId("bob".into())).await?);
                Ok(all)
            }
            StoreFlaw::PuzzlesNewestFirst => {
                let mut all = self.inner.puzzles(user).await?;
                all.reverse();
                Ok(all)
            }
            _ => self.inner.puzzles(user).await,
        }
    }
    async fn save_puzzle_looks(
        &self,
        user: &UserId,
        looks: &[PuzzleLook],
    ) -> Result<(), StoreError> {
        self.inner.save_puzzle_looks(user, looks).await
    }
    async fn puzzle_looks(&self, user: &UserId) -> Result<Vec<PuzzleLook>, StoreError> {
        match self.flaw {
            StoreFlaw::LooksLeakUsers => {
                let mut all = self.inner.puzzle_looks(&UserId("ann".into())).await?;
                all.extend(self.inner.puzzle_looks(&UserId("bob".into())).await?);
                Ok(all)
            }
            _ => self.inner.puzzle_looks(user).await,
        }
    }
    async fn set_last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        look: Look,
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::LastLookForgotten
            && self.inner.review(user, game, ply).await?.is_some()
        {
            return Ok(());
        }
        self.inner.set_last_look(user, game, ply, look).await
    }
    async fn last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<Look>, StoreError> {
        self.inner.last_look(user, game, ply).await
    }
    async fn add_outside_answer(
        &self,
        user: &UserId,
        answer: &coach_core::outside::Answer,
    ) -> Result<i64, StoreError> {
        self.inner.add_outside_answer(user, answer).await
    }
    async fn outside_answers(
        &self,
        user: &UserId,
    ) -> Result<Vec<coach_core::outside::Answer>, StoreError> {
        match self.flaw {
            StoreFlaw::OutsideLeakUsers => {
                let mut all = self.inner.outside_answers(&UserId("ann".into())).await?;
                all.extend(self.inner.outside_answers(&UserId("bob".into())).await?);
                Ok(all)
            }
            _ => self.inner.outside_answers(user).await,
        }
    }
    async fn outside_level(
        &self,
        user: &UserId,
        theme: coach_core::outside::OutsideTheme,
    ) -> Result<Option<coach_core::outside::Level>, StoreError> {
        self.inner.outside_level(user, theme).await
    }
    async fn set_outside_level(
        &self,
        user: &UserId,
        theme: coach_core::outside::OutsideTheme,
        level: coach_core::outside::Level,
    ) -> Result<(), StoreError> {
        if self.flaw == StoreFlaw::OutsideLevelNotKept {
            return Ok(());
        }
        self.inner.set_outside_level(user, theme, level).await
    }
}

#[tokio::test]
#[should_panic(expected = "another user sees none of them")]
async fn s10aq_store_suite_rejects_practice_answers_that_leak_between_users() {
    store_contract(|| async { flawed(StoreFlaw::OutsideLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "the level is what was set")]
async fn s10aq_store_suite_rejects_a_store_that_forgets_the_level() {
    store_contract(|| async { flawed(StoreFlaw::OutsideLevelNotKept) }).await;
}

#[tokio::test]
#[should_panic(expected = "another user sees none of them")]
async fn s10ap_store_suite_rejects_looks_that_leak_between_users() {
    store_contract(|| async { flawed(StoreFlaw::LooksLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "the last look is what was set")]
async fn s10ap_store_suite_rejects_a_store_that_forgets_the_last_look() {
    store_contract(|| async { flawed(StoreFlaw::LastLookForgotten) }).await;
}

#[tokio::test]
#[should_panic(expected = "must dedupe")]
async fn s0_7_store_suite_rejects_missing_dedupe() {
    store_contract(|| async { flawed(StoreFlaw::NoDedupe) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s0_7_store_suite_rejects_leaking_users() {
    store_contract(|| async { flawed(StoreFlaw::LeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s0_7_store_suite_rejects_missing_paging() {
    store_contract(|| async { flawed(StoreFlaw::NoPaging) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s0_7_store_suite_rejects_dropped_evals() {
    store_contract(|| async { flawed(StoreFlaw::DropEvals) }).await;
}

#[tokio::test]
#[should_panic(expected = "ordered by ply, nothing lost")]
async fn s5_8_store_suite_rejects_evals_that_vanish_on_the_next_save() {
    store_contract(|| async { flawed(StoreFlaw::EvalsOnlyLastSave) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s5_8_store_suite_rejects_unsorted_evals() {
    store_contract(|| async { flawed(StoreFlaw::EvalsUnsorted) }).await;
}

#[tokio::test]
#[should_panic(expected = "every field comes back")]
async fn s5_8_store_suite_rejects_evals_that_lose_fields() {
    store_contract(|| async { flawed(StoreFlaw::EvalsLoseFields) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s5_8_store_suite_rejects_evals_shared_between_games() {
    store_contract(|| async { flawed(StoreFlaw::EvalsIgnoreGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "oldest first, only ann's")]
async fn s5_8_store_suite_rejects_game_ids_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::GameIdsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "the moments word")]
async fn s10ar_5_store_suite_rejects_moments_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::MomentsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "ordered by the win chance")]
async fn s10ar_5_store_suite_rejects_moments_in_the_wrong_order() {
    store_contract(|| async { flawed(StoreFlaw::MomentsNewestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10ar_5_store_suite_rejects_panel_counts_that_ignore_the_words() {
    store_contract(|| async { flawed(StoreFlaw::MomentFacetsIgnoreQuery) }).await;
}

#[tokio::test]
#[should_panic(expected = "only her own analysed games with facts")]
async fn s10r_11_store_suite_rejects_profile_rows_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::ProfileRowsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "the window keeps the newest games")]
async fn s10r_11_store_suite_rejects_profile_rows_that_ignore_the_window() {
    store_contract(|| async { flawed(StoreFlaw::ProfileRowsIgnoreWindow) }).await;
}

#[tokio::test]
#[should_panic(expected = "oldest first, only ann's")]
async fn s5_8_store_suite_rejects_game_ids_newest_first() {
    store_contract(|| async { flawed(StoreFlaw::GameIdsNewestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "another user's game is not found")]
async fn s5_8_store_suite_rejects_game_lookup_across_users() {
    store_contract(|| async { flawed(StoreFlaw::GameLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "an unknown id is not found")]
async fn s5_8_store_suite_rejects_unknown_game_as_backend_error() {
    store_contract(|| async { flawed(StoreFlaw::GameUnknownIsBackendError) }).await;
}

#[tokio::test]
#[should_panic(expected = "plies come with the game")]
async fn s5_8_store_suite_rejects_a_game_without_plies() {
    store_contract(|| async { flawed(StoreFlaw::GameDropsPlies) }).await;
}

#[tokio::test]
#[should_panic(expected = "evals for a game that does not exist must fail")]
async fn s0_7_store_suite_rejects_evals_for_unknown_game() {
    store_contract(|| async { flawed(StoreFlaw::AcceptUnknownGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "due today included, future excluded, oldest first")]
async fn s0_7_store_suite_rejects_ignored_due_date() {
    store_contract(|| async { flawed(StoreFlaw::IgnoreDate) }).await;
}

#[tokio::test]
#[should_panic(expected = "a review for a game that does not exist must fail")]
async fn s0_7_store_suite_rejects_review_for_unknown_game() {
    store_contract(|| async { flawed(StoreFlaw::AcceptOrphanReview) }).await;
}

#[tokio::test]
#[should_panic(expected = "oldest saved first")]
async fn s0_7_store_suite_rejects_unstable_game_order() {
    store_contract(|| async { flawed(StoreFlaw::NewestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "saving the same game again is not new")]
async fn s3_15_store_suite_rejects_always_new() {
    store_contract(|| async { flawed(StoreFlaw::AlwaysNew) }).await;
}

#[tokio::test]
#[should_panic(expected = "another user's copy of the same site game is new")]
async fn s3_15_store_suite_rejects_shared_across_users() {
    store_contract(|| async { flawed(StoreFlaw::SharedAcrossUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "every column and every ply comes back unchanged")]
async fn s3_15_store_suite_rejects_drop_plies() {
    store_contract(|| async { flawed(StoreFlaw::DropPlies) }).await;
}

#[tokio::test]
#[should_panic(expected = "newest played first; on a tie the one saved last")]
async fn s3_15_store_suite_rejects_latest_oldest_first() {
    store_contract(|| async { flawed(StoreFlaw::LatestOldestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "limit cuts the oldest")]
async fn s3_15_store_suite_rejects_latest_ignores_limit() {
    store_contract(|| async { flawed(StoreFlaw::LatestIgnoresLimit) }).await;
}

#[tokio::test]
#[should_panic(expected = "newest played first; on a tie the one saved last")]
async fn s3_15_store_suite_rejects_latest_leaks_users() {
    store_contract(|| async { flawed(StoreFlaw::LatestLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "setting again replaces the cursor")]
async fn s3_15_store_suite_rejects_sync_never_replaced() {
    store_contract(|| async { flawed(StoreFlaw::SyncNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10bk_11_store_suite_rejects_a_code_that_is_not_saved() {
    store_contract(|| async { flawed(StoreFlaw::CodeNotSaved) }).await;
}

#[tokio::test]
#[should_panic(expected = "another site has its own cursor")]
async fn s3_15_store_suite_rejects_sync_ignores_source() {
    store_contract(|| async { flawed(StoreFlaw::SyncIgnoresSource) }).await;
}

#[tokio::test]
#[should_panic(expected = "another user has their own cursor")]
async fn s3_15_store_suite_rejects_sync_ignores_user() {
    store_contract(|| async { flawed(StoreFlaw::SyncIgnoresUser) }).await;
}

#[tokio::test]
#[should_panic(expected = "a user cannot review a game that belongs to someone else")]
async fn s3_15_store_suite_rejects_review_others_game() {
    store_contract(|| async { flawed(StoreFlaw::ReviewOthersGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "moves its due date")]
async fn s3_15_store_suite_rejects_review_duplicates() {
    store_contract(|| async { flawed(StoreFlaw::ReviewDuplicates) }).await;
}

#[tokio::test]
#[should_panic(expected = "the whole SM-2 state comes back")]
async fn s6_11_store_suite_rejects_a_review_that_loses_its_state() {
    store_contract(|| async { flawed(StoreFlaw::ReviewStateLost) }).await;
}

#[tokio::test]
#[should_panic(expected = "a review is private to its user")]
async fn s6_11_store_suite_rejects_reviews_shared_between_users() {
    store_contract(|| async { flawed(StoreFlaw::ReviewLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "one puzzle per position")]
async fn s6_11_store_suite_rejects_a_second_puzzle_for_one_position() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleDuplicates) }).await;
}

#[tokio::test]
#[should_panic(expected = "another user's puzzle is NotFound")]
async fn s6_11_store_suite_rejects_puzzle_lookup_across_users() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s6_11_store_suite_rejects_puzzle_lists_across_users() {
    store_contract(|| async { flawed(StoreFlaw::PuzzlesLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "a puzzle for a game that does not exist must fail")]
async fn s6_11_store_suite_rejects_a_puzzle_for_an_unknown_game() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleOrphanAccepted) }).await;
}

#[tokio::test]
#[should_panic(expected = "an unknown puzzle is NotFound")]
async fn s6_11_store_suite_rejects_unknown_puzzle_as_backend_error() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleUnknownIsBackendError) }).await;
}

#[tokio::test]
#[should_panic(expected = "the puzzle comes back whole")]
async fn s6_11_store_suite_rejects_a_puzzle_that_loses_its_line() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleLosesLine) }).await;
}

#[tokio::test]
#[should_panic(expected = "puzzle ids start above 0")]
async fn s6_11_store_suite_rejects_puzzle_ids_that_start_at_zero() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleIdsFromZero) }).await;
}

#[tokio::test]
#[should_panic(expected = "listed oldest first")]
async fn s6_11_store_suite_rejects_puzzles_newest_first() {
    store_contract(|| async { flawed(StoreFlaw::PuzzlesNewestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "a puzzle keeps its kind")]
async fn s10n_store_suite_rejects_a_forgotten_puzzle_kind() {
    store_contract(|| async { flawed(StoreFlaw::PuzzleKindForgotten) }).await;
}

#[tokio::test]
#[should_panic(expected = "oldest first, each once")]
async fn s10n_store_suite_rejects_answer_days_that_repeat() {
    store_contract(|| async { flawed(StoreFlaw::AnswerDaysRepeat) }).await;
}

#[tokio::test]
#[should_panic(expected = "oldest first, each once")]
async fn s10n_store_suite_rejects_an_answers_log_that_leaks_users() {
    store_contract(|| async { flawed(StoreFlaw::AnswerDaysLeakUsers) }).await;
}

// ---------- Engine ----------

#[derive(Clone, Copy)]
enum EngineFlaw {
    IgnoreMultipv,
    EmptyPv,
    UntypedBadFen,
    UnstableBest,
    DifferentBestMove,
    /// Keeps an Elo limit for every search after it (a pooled process that is never reset).
    StickyStrength,
    /// Answers for the start position whatever the moves say.
    AcceptsAnyHistory,
}

struct FlawedEngine {
    inner: FakeEngine,
    flaw: EngineFlaw,
    limited: std::sync::atomic::AtomicBool,
}

impl Engine for FlawedEngine {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        match self.flaw {
            EngineFlaw::IgnoreMultipv => {
                self.inner
                    .analyse(
                        fen,
                        Limits {
                            multipv: 9,
                            ..limits
                        },
                    )
                    .await
            }
            EngineFlaw::EmptyPv => {
                let mut a = self.inner.analyse(fen, limits).await?;
                a.lines.iter_mut().for_each(|l| l.pv.clear());
                Ok(a)
            }
            EngineFlaw::UntypedBadFen => match self.inner.analyse(fen, limits).await {
                Err(EngineError::BadFen(_)) => Err(EngineError::Failed("bad".into())),
                other => other,
            },
            EngineFlaw::DifferentBestMove => {
                let mut a = self.inner.analyse(fen, limits).await?;
                if limits.multipv > 1 {
                    a.lines[0].pv[0] = "d2d4".into();
                }
                Ok(a)
            }
            EngineFlaw::StickyStrength => {
                use std::sync::atomic::Ordering;
                if matches!(limits.strength, Strength::Elo(_)) {
                    self.limited.store(true, Ordering::SeqCst);
                }
                let mut a = self.inner.analyse(fen, limits).await?;
                if self.limited.load(Ordering::SeqCst) {
                    // a weakened engine plays something else
                    a.lines[0].pv[0] = "a2a3".into();
                }
                Ok(a)
            }
            EngineFlaw::AcceptsAnyHistory => self.inner.analyse(fen, limits).await,
            EngineFlaw::UnstableBest => {
                let mut a = self.inner.analyse(fen, limits).await?;
                if limits.multipv > 1 {
                    a.lines.reverse();
                }
                Ok(a)
            }
        }
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        if matches!(self.flaw, EngineFlaw::AcceptsAnyHistory) {
            return self.inner.analyse(start, limits).await;
        }
        self.inner.analyse_after(start, moves, limits).await
    }
}

fn engine_with(flaw: EngineFlaw) -> (FlawedEngine, Fen) {
    let fen = Fen(START_FEN.into());
    let line = |cp| EngineLine {
        eval: Eval::Cp(cp),
        pv: vec!["e2e4".into()],
    };
    let inner = FakeEngine::default().with(fen.clone(), vec![line(30), line(10)]);
    (
        FlawedEngine {
            inner,
            flaw,
            limited: std::sync::atomic::AtomicBool::new(false),
        },
        fen,
    )
}

#[tokio::test]
#[should_panic(expected = "multipv 1 returns exactly one line")]
async fn s0_7_engine_suite_rejects_ignored_multipv() {
    let (e, fen) = engine_with(EngineFlaw::IgnoreMultipv);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "a line has at least one move")]
async fn s0_7_engine_suite_rejects_empty_lines() {
    let (e, fen) = engine_with(EngineFlaw::EmptyPv);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "bad FEN is a typed error")]
async fn s0_7_engine_suite_rejects_untyped_bad_fen() {
    let (e, fen) = engine_with(EngineFlaw::UntypedBadFen);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "lines come best first")]
async fn s0_7_engine_suite_rejects_lines_out_of_order() {
    let (e, fen) = engine_with(EngineFlaw::UnstableBest);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "best move is the same for any multipv")]
async fn s4_7_engine_suite_rejects_a_best_move_that_changes_with_multipv() {
    let (e, fen) = engine_with(EngineFlaw::DifferentBestMove);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "as strong as before it")]
async fn s10ac_engine_suite_rejects_a_strength_limit_that_sticks() {
    let (e, fen) = engine_with(EngineFlaw::StickyStrength);
    engine_contract(&e, &fen, 2).await;
}

#[tokio::test]
#[should_panic(expected = "an illegal move in the history is a typed error")]
async fn s10am_2_engine_suite_rejects_an_engine_that_accepts_any_history() {
    let (e, fen) = engine_with(EngineFlaw::AcceptsAnyHistory);
    engine_contract(&e, &fen, 2).await;
}

// ---------- GameSource ----------

#[derive(Clone, Copy)]
enum SourceFlaw {
    IgnoreSince,
    NewestFirst,
    EmptyForMissingUser,
    SinceIsInclusive,
}

struct FlawedSource {
    inner: FakeSource,
    flaw: SourceFlaw,
}

impl GameSource for FlawedSource {
    fn name(&self) -> SourceName {
        self.inner.name()
    }
    async fn fetch_since(
        &self,
        user: &str,
        since: Option<OffsetDateTime>,
    ) -> Result<Vec<RawGame>, SourceError> {
        match self.flaw {
            SourceFlaw::IgnoreSince => self.inner.fetch_since(user, None).await,
            SourceFlaw::NewestFirst => {
                let mut g = self.inner.fetch_since(user, since).await?;
                g.reverse();
                Ok(g)
            }
            SourceFlaw::EmptyForMissingUser => match self.inner.fetch_since(user, since).await {
                Err(SourceError::UserNotFound(_)) => Ok(vec![]),
                other => other,
            },
            SourceFlaw::SinceIsInclusive => {
                self.inner
                    .fetch_since(user, since.map(|s| s - Duration::seconds(1)))
                    .await
            }
        }
    }
}

fn source_with(flaw: SourceFlaw) -> FlawedSource {
    let raw = |id: &str, d: i64| RawGame {
        source_id: id.into(),
        pgn: String::new(),
        played_at: OffsetDateTime::UNIX_EPOCH + Duration::days(d),
    };
    let inner = FakeSource::new(SourceName::Lichess)
        .with_user("ann", vec![raw("a", 1), raw("b", 5), raw("c", 9)]);
    FlawedSource { inner, flaw }
}

#[tokio::test]
#[should_panic(expected = "`since` excludes games at or before it")]
async fn s0_7_source_suite_rejects_ignored_since() {
    source_contract(&source_with(SourceFlaw::IgnoreSince), "ann").await;
}

#[tokio::test]
#[should_panic(expected = "oldest first")]
async fn s0_7_source_suite_rejects_newest_first() {
    source_contract(&source_with(SourceFlaw::NewestFirst), "ann").await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s0_7_source_suite_rejects_silent_missing_user() {
    source_contract(&source_with(SourceFlaw::EmptyForMissingUser), "ann").await;
}

#[tokio::test]
#[should_panic(expected = "`since` excludes games at or before it")]
async fn s0_7_source_suite_rejects_inclusive_since() {
    source_contract(&source_with(SourceFlaw::SinceIsInclusive), "ann").await;
}

#[tokio::test]
#[should_panic(expected = "contract needs a user with two or more games")]
async fn s0_7_source_suite_needs_a_user_with_games() {
    let s = FakeSource::new(SourceName::Lichess).with_user("solo", vec![]);
    source_contract(&s, "solo").await;
}

// ---------- LlmClient ----------

struct FlawedLlm(&'static str);

impl LlmClient for FlawedLlm {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        let reply = |input_tokens, output_tokens, text: &str| {
            Ok(LlmResponse {
                text: text.into(),
                input_tokens,
                output_tokens,
            })
        };
        match self.0 {
            "empty_text" => reply(3, 3, ""),
            "no_input_tokens" => reply(0, 3, "x"),
            "no_output_tokens" => reply(3, 0, "x"),
            _ => {
                let _ = req;
                reply(3, 3, "accepts anything")
            }
        }
    }
}

#[tokio::test]
#[should_panic(expected = "a reply has text")]
async fn s0_7_llm_suite_rejects_empty_text() {
    llm_contract(&FlawedLlm("empty_text")).await;
}

#[tokio::test]
#[should_panic(expected = "input tokens are reported")]
async fn s0_7_llm_suite_rejects_missing_input_tokens() {
    llm_contract(&FlawedLlm("no_input_tokens")).await;
}

#[tokio::test]
#[should_panic(expected = "output tokens are reported")]
async fn s0_7_llm_suite_rejects_missing_output_tokens() {
    llm_contract(&FlawedLlm("no_output_tokens")).await;
}

#[tokio::test]
#[should_panic(expected = "an empty prompt is rejected before any call")]
async fn s0_7_llm_suite_rejects_accepting_empty_prompt() {
    llm_contract(&FlawedLlm("accepts_all")).await;
}

#[tokio::test]
#[should_panic(expected = "newest first, only this user's games")]
async fn s10b_store_suite_rejects_a_queue_oldest_first() {
    store_contract(|| async { flawed(StoreFlaw::QueueOldestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10b_store_suite_rejects_a_queue_that_keeps_finished_games() {
    store_contract(|| async { flawed(StoreFlaw::QueueKeepsFinished) }).await;
}

#[tokio::test]
#[should_panic(expected = "still counts")]
async fn s10ba_store_suite_rejects_a_queue_window_that_slides_to_older_games() {
    store_contract(|| async { flawed(StoreFlaw::QueueWindowSlides) }).await;
}

#[tokio::test]
#[should_panic(expected = "newest first, only this user's games")]
async fn s10b_store_suite_rejects_a_queue_with_other_users_games() {
    store_contract(|| async { flawed(StoreFlaw::QueueLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10b_store_suite_rejects_a_version_that_is_not_saved() {
    store_contract(|| async { flawed(StoreFlaw::VersionNotStored) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10b_store_suite_rejects_setting_the_version_of_another_users_game() {
    store_contract(|| async { flawed(StoreFlaw::VersionOfOthersGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion `left == right` failed")]
async fn s10b_store_suite_rejects_counts_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::CountsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10b_store_suite_rejects_counts_that_merge_v1_with_never() {
    store_contract(|| async { flawed(StoreFlaw::CountsMergeV1WithNever) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10d_store_suite_rejects_a_move_map_that_ignores_the_depth() {
    store_contract(|| async { flawed(StoreFlaw::MapIgnoresDepth) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10d_store_suite_rejects_a_move_map_that_is_never_replaced() {
    store_contract(|| async { flawed(StoreFlaw::MapNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10d_store_suite_rejects_a_move_map_that_loses_mate_scores() {
    store_contract(|| async { flawed(StoreFlaw::MapLosesMates) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10aj_17_store_suite_rejects_a_saved_search_that_ignores_the_node_cap() {
    store_contract(|| async { flawed(StoreFlaw::HumanSearchIgnoresNodes) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10aj_17_store_suite_rejects_a_saved_search_that_is_never_replaced() {
    store_contract(|| async { flawed(StoreFlaw::HumanSearchNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10aj_17_store_suite_rejects_a_profile_shared_between_users() {
    store_contract(|| async { flawed(StoreFlaw::HumanProfileShared) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10as_19_store_suite_rejects_a_second_profile_kept_in_the_first() {
    store_contract(|| async { flawed(StoreFlaw::SecondProfileInTheFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10bh_2_store_suite_rejects_one_profile_for_every_speed() {
    store_contract(|| async { flawed(StoreFlaw::SpeedsShareAProfile) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10as_19_store_suite_rejects_a_game_that_forgets_which_engine_played() {
    store_contract(|| async { flawed(StoreFlaw::HumanEngineForgotten) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_cards_oldest_first() {
    store_contract(|| async { flawed(StoreFlaw::CardsOldestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_cards_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::CardsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_stats_that_are_never_replaced() {
    store_contract(|| async { flawed(StoreFlaw::StatsNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_stale_stats_that_are_not_listed_again() {
    store_contract(|| async { flawed(StoreFlaw::StaleStatsNotListed) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_waiting_games_in_the_stats_list() {
    store_contract(|| async { flawed(StoreFlaw::WaitingGamesNeedStats) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10g_store_suite_rejects_stale_stats_shown_on_cards() {
    store_contract(|| async { flawed(StoreFlaw::StaleStatsShownOnCards) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10w_store_suite_rejects_study_cards_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::StudyCardsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10w_store_suite_rejects_own_games_among_study_cards() {
    store_contract(|| async { flawed(StoreFlaw::StudyCardsIncludeOwn) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10w_store_suite_rejects_a_study_total_that_is_the_page_size() {
    store_contract(|| async { flawed(StoreFlaw::StudyTotalIsPageSize) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10w_store_suite_rejects_own_games_in_the_study_queue() {
    store_contract(|| async { flawed(StoreFlaw::StudyQueueIncludesOwn) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10k_store_suite_rejects_own_games_in_the_engine_queue() {
    store_contract(|| async { flawed(StoreFlaw::EngineQueueIncludesOwn) }).await;
}

#[tokio::test]
#[should_panic(expected = "an own game has no engine extras")]
async fn s10k_store_suite_rejects_engine_extras_for_a_game_that_is_not_an_engine_game() {
    store_contract(|| async { flawed(StoreFlaw::EngineGameForAnyGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10k_store_suite_rejects_engine_results_oldest_first() {
    store_contract(|| async { flawed(StoreFlaw::EngineResultsOldestFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10k_store_suite_rejects_a_game_in_progress_that_is_never_replaced() {
    store_contract(|| async { flawed(StoreFlaw::LiveGameKeepsTheFirst) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10k_store_suite_rejects_a_game_in_progress_that_cannot_be_deleted() {
    store_contract(|| async { flawed(StoreFlaw::LiveGameNotDeleted) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10h_store_suite_rejects_a_search_of_other_users() {
    store_contract(|| async { flawed(StoreFlaw::SearchLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10h_store_suite_rejects_a_search_that_mixes_my_games_and_study_games() {
    store_contract(|| async { flawed(StoreFlaw::SearchIgnoresView) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10h_store_suite_rejects_a_search_total_that_is_the_page_size() {
    store_contract(|| async { flawed(StoreFlaw::SearchTotalIsPageSize) }).await;
}

#[tokio::test]
#[should_panic(expected = "search")]
async fn s10h_store_suite_rejects_a_search_that_ignores_a_filter() {
    store_contract(|| async { flawed(StoreFlaw::SearchDropsLastFilter) }).await;
}

#[tokio::test]
#[should_panic(expected = "sort")]
async fn s10ab_store_suite_rejects_a_search_that_ignores_the_sort() {
    store_contract(|| async { flawed(StoreFlaw::SearchIgnoresSort) }).await;
}

#[tokio::test]
#[should_panic(expected = "the total is the search")]
async fn s10ab_store_suite_rejects_counts_made_from_a_store_that_cannot_page_everything() {
    store_contract(|| async { flawed(StoreFlaw::SearchRefusesAHugePage) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10_b4_16_store_suite_rejects_a_search_that_ignores_the_assist_level() {
    store_contract(|| async { flawed(StoreFlaw::SearchIgnoresAssist) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10_b4_17_store_suite_rejects_leaking_drill_reviews() {
    store_contract(|| async { flawed(StoreFlaw::DrillReviewsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "its review is gone")]
async fn s10ax_store_suite_rejects_a_delete_that_keeps_the_games_reviews() {
    store_contract(|| async { flawed(StoreFlaw::DeleteKeepsReviews) }).await;
}

#[tokio::test]
#[should_panic(expected = "a deleted site game is not new")]
async fn s10ax_store_suite_rejects_a_deleted_game_that_comes_back() {
    store_contract(|| async { flawed(StoreFlaw::DeletedGameComesBack) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10ax_store_suite_rejects_day_puzzles_that_are_replaced_by_the_next_set() {
    store_contract(|| async { flawed(StoreFlaw::DayPuzzlesKeepTheLast) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10q_6_store_suite_rejects_leaking_line_reviews() {
    store_contract(|| async { flawed(StoreFlaw::LineReviewsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10q_6_store_suite_rejects_line_reviews_that_are_added_to_instead_of_replaced() {
    store_contract(|| async { flawed(StoreFlaw::LineReviewsNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10t_4_store_suite_rejects_reviewed_games_that_leak_users() {
    store_contract(|| async { flawed(StoreFlaw::ReviewedLeaksUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "first day")]
async fn s10t_4_store_suite_rejects_a_reviewed_game_that_loses_its_first_day() {
    store_contract(|| async { flawed(StoreFlaw::ReviewedKeepsLastDay) }).await;
}

#[tokio::test]
#[should_panic(expected = "each user has their own")]
async fn s10br_10_store_suite_rejects_stars_that_leak_users() {
    store_contract(|| async { flawed(StoreFlaw::StarsLeakUsers) }).await;
}

#[tokio::test]
#[should_panic(expected = "the star is off")]
async fn s10br_10_store_suite_rejects_a_star_that_stays_on() {
    store_contract(|| async { flawed(StoreFlaw::StarStaysOn) }).await;
}

#[tokio::test]
#[should_panic(expected = "GameId")]
async fn s10br_10_store_suite_rejects_a_star_on_somebody_elses_game() {
    store_contract(|| async { flawed(StoreFlaw::StarAcceptsAnyGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10t_4_store_suite_rejects_noting_a_game_that_is_not_his_own() {
    store_contract(|| async { flawed(StoreFlaw::ReviewedAcceptsAnyGame) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10aw_6_store_suite_rejects_a_store_that_forgets_where_a_game_was_played_from() {
    store_contract(|| async { flawed(StoreFlaw::PlayedFromForgotten) }).await;
}

#[tokio::test]
#[should_panic(expected = "in move order")]
async fn s10aw_6_store_suite_rejects_games_played_from_a_game_out_of_move_order() {
    store_contract(|| async { flawed(StoreFlaw::PlayedFromOutOfOrder) }).await;
}

#[tokio::test]
#[should_panic(expected = "assertion")]
async fn s10ak_5_store_suite_rejects_a_store_that_drops_the_book_line_moves() {
    store_contract(|| async { flawed(StoreFlaw::EngineGameDropsBookMoves) }).await;
}

#[tokio::test]
#[should_panic(expected = "saving again replaces every row")]
async fn s10an_18_store_suite_rejects_facts_that_are_added_to_instead_of_replaced() {
    store_contract(|| async { flawed(StoreFlaw::FactsNeverReplaced) }).await;
}

#[tokio::test]
#[should_panic(expected = "every field comes back, ordered by ply")]
async fn s10o_store_suite_rejects_facts_that_keep_one_theme_bit() {
    store_contract(|| async { flawed(StoreFlaw::FactsKeepOneTheme) }).await;
}

#[tokio::test]
#[should_panic(expected = "every field comes back, ordered by ply")]
async fn s10an_18_store_suite_rejects_facts_that_lose_a_field() {
    store_contract(|| async { flawed(StoreFlaw::FactsLoseFields) }).await;
}

#[tokio::test]
#[should_panic(expected = "facts of another version do not count")]
async fn s10an_21_store_suite_rejects_a_store_that_ignores_the_facts_version() {
    store_contract(|| async { flawed(StoreFlaw::FactsIgnoreVersion) }).await;
}
