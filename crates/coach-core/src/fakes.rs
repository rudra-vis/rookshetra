//! In-memory fakes for the four ports. They back the contract suites and
//! every test that needs a port without a real backend.

use crate::cards::{GameCardData, GameStats};
use crate::error::*;
use crate::human2::speeds::SpeedBot;
use crate::model::*;
use crate::movefacts::MoveFacts;
use crate::ports::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use time::{Date, OffsetDateTime};

/// True when the game is this user's and one of their own.
fn own_by(games: &[(GameId, StoredGame)], id: GameId, user: &UserId) -> bool {
    games.iter().any(|(gid, g)| {
        *gid == id && &g.user == user && g.details.origin == crate::details::Origin::Own
    })
}

// a Mutex lets a shared fake be changed through &self; a poisoned lock still hands the data back
/// True when the game exists and is one of the user's own (not a study game).
fn own_game(games: &[(GameId, StoredGame)], id: GameId) -> bool {
    games
        .iter()
        .any(|(gid, g)| *gid == id && g.details.origin == crate::details::Origin::Own)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct StoreData {
    games: Vec<(GameId, StoredGame)>,
    evals: HashMap<GameId, Vec<PlyEval>>,
    versions: HashMap<GameId, u8>,
    reviews: Vec<(UserId, ReviewItem)>,
    sync: Vec<(UserId, SyncState)>,
    puzzles: Vec<(UserId, Puzzle)>,
    /// (user, game, ply, day, quality): the answers log of Step 10n
    puzzle_answers: Vec<(UserId, GameId, u32, Date, u8)>,
    /// (user, row, try): every puzzle try of Step 10bf
    puzzle_tries: Vec<(UserId, i64, PuzzleTry)>,
    last_try_row: i64,
    maps: HashMap<(String, u8), Vec<MapLine>>,
    /// The saved searches of the human levels and each user's own profile (Step 10aj).
    searches: HashMap<(String, u8, u64), Vec<MapLine>>,
    profiles: HashMap<UserId, String>,
    profiles2: HashMap<(UserId, SpeedBot), String>,
    fail_puzzle_writes: u32,
    fail_game_writes: u32,
    /// Games whose details were never read (a real store keeps a NULL termination for them).
    unread: std::collections::HashSet<GameId>,
    /// Games whose opening code still comes from before Step 10bk.
    unchecked_codes: std::collections::HashSet<GameId>,
    stats: HashMap<GameId, crate::cards::GameStats>,
    /// What only engine games have (Step 10k), and the one game in progress for each user.
    engine_games: HashMap<GameId, crate::play::EngineGameInfo>,
    live: HashMap<UserId, String>,
    attempts: Vec<(UserId, crate::endgames::Attempt)>,
    /// Each game's move facts and the version they were saved under (Step 10an).
    facts: HashMap<GameId, (u32, Vec<MoveFacts>)>,
    drill_reviews: Vec<(UserId, ReviewItem)>,
    line_reviews: Vec<(UserId, String, ReviewItem)>,
    line_answers: Vec<(UserId, String, Date)>,
    reviewed: Vec<(UserId, GameId, Date)>,
    starred: Vec<GameId>,
    day_puzzles: Vec<(UserId, Date, Vec<PuzzleId>)>,
    /// Site games he deleted (Step 10ax), and the last id handed out (ids are never reused).
    deleted: Vec<(UserId, SourceName, String)>,
    last_game: i64,
    /// The engine-checked looks of puzzles and the look each review was last scheduled with
    /// (Step 10ap).
    looks: Vec<(UserId, PuzzleLook)>,
    last_looks: Vec<(UserId, GameId, u32, Look)>,
    /// Lichess practice answers and the band in each theme (Step 10aq).
    outside_answers: Vec<(UserId, crate::outside::Answer)>,
    outside_levels: Vec<(UserId, crate::outside::OutsideTheme, crate::outside::Level)>,
}

#[derive(Default)]
pub struct FakeStore {
    data: Mutex<StoreData>,
}

impl FakeStore {
    /// The games of one origin below `ANALYSIS_VERSION`, newest first, among the `newest` games of
    /// that origin when a window is given (an analysed game still takes its place).
    fn queue_of(
        &self,
        user: &UserId,
        origin: crate::details::Origin,
        newest: Option<u32>,
    ) -> Vec<QueuedGame> {
        let d = lock(&self.data);
        let mut mine: Vec<(&GameId, &StoredGame)> = d
            .games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == origin)
            .map(|(id, g)| (id, g))
            .collect();
        mine.sort_by(|a, b| b.1.played_at.cmp(&a.1.played_at).then(b.0.0.cmp(&a.0.0)));
        mine.truncate(newest.map_or(usize::MAX, |n| n as usize));
        mine.into_iter()
            .filter_map(|(id, g)| {
                let version = d.versions.get(id).copied().unwrap_or(0);
                (version < ANALYSIS_VERSION).then(|| QueuedGame {
                    id: *id,
                    version,
                    plies: u32::try_from(g.plies.len()).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    /// Every card of one origin for one user, newest saved first.
    fn cards_of(&self, user: &UserId, origin: crate::details::Origin) -> Vec<GameCardData> {
        let d = lock(&self.data);
        d.games
            .iter()
            .rev()
            .filter(|(_, g)| &g.user == user && g.details.origin == origin)
            .map(|(id, g)| GameCardData {
                starred: d.starred.contains(id),
                assist: d.engine_games.get(id).map(|info| info.mode),
                from: d.engine_games.get(id).and_then(|info| {
                    let (source, ply) = (info.from_game?, info.from_ply?);
                    let (_, sg) = d
                        .games
                        .iter()
                        .find(|(sid, sg)| *sid == source && sg.user == g.user)?;
                    let led = ply.checked_sub(1).and_then(|p| sg.plies.get(p as usize));
                    Some(crate::cards::CardFrom {
                        game: source,
                        ply,
                        move_number: led.map_or(0, |m| crate::play::move_number(&m.fen_before)),
                        white: sg.white.clone(),
                        black: sg.black.clone(),
                    })
                }),
                id: *id,
                source: g.source,
                source_id: g.source_id.clone(),
                played_at: g.played_at,
                white: g.white.clone(),
                black: g.black.clone(),
                my_color: g.my_color,
                result: g.result,
                time_control: g.time_control,
                my_rating: g.my_rating,
                opening_eco: g.opening_eco.clone(),
                details: g.details.clone(),
                ply_count: u32::try_from(g.plies.len()).unwrap_or(u32::MAX),
                last_ply: g
                    .plies
                    .last()
                    .map(|p| (p.fen_before.clone(), p.uci.clone())),
                start: g
                    .plies
                    .iter()
                    .take(crate::cards::START_PLIES)
                    .map(|p| p.san.clone())
                    .collect(),
                analysis_version: d.versions.get(id).copied().unwrap_or(0),
                stats: d
                    .stats
                    .get(id)
                    .copied()
                    .filter(|s| s.rules_version == crate::cards::RULES_VERSION),
                pgn_date: crate::pgn::pgn_tag(&g.pgn, "Date").map(str::to_owned),
            })
            .collect()
    }

    /// Marks a game as saved before Step 10e: its details count as never read.
    pub fn forget_details(&self, id: GameId) {
        lock(&self.data).unread.insert(id);
    }

    /// Marks a game as saved before Step 10bk, with the code the site had written.
    pub fn forget_code(&self, id: GameId, code: &str) {
        let mut d = lock(&self.data);
        d.unchecked_codes.insert(id);
        if let Some((_, g)) = d.games.iter_mut().find(|(i, _)| *i == id) {
            g.opening_eco = Some(code.to_owned());
        }
    }

    /// The next `n` calls of `save_game` fail with a backend error, as a full disk would.
    pub fn fail_next_game_writes(&self, n: u32) {
        lock(&self.data).fail_game_writes = n;
    }

    /// The next `n` calls of `add_puzzle` fail with a backend error, as a full disk would.
    pub fn fail_next_puzzle_writes(&self, n: u32) {
        lock(&self.data).fail_puzzle_writes = n;
    }
}

impl Store for FakeStore {
    async fn save_game(&self, game: &StoredGame) -> Result<SavedGame, StoreError> {
        let mut d = lock(&self.data);
        if d.fail_game_writes > 0 {
            d.fail_game_writes -= 1;
            return Err(StoreError::Backend("cannot save the game".into()));
        }
        if d.deleted
            .iter()
            .any(|(u, src, sid)| *u == game.user && *src == game.source && *sid == game.source_id)
        {
            return Ok(SavedGame {
                id: GameId(0),
                is_new: false,
            });
        }
        if let Some((id, _)) = d.games.iter().find(|(_, g)| {
            g.user == game.user && g.source == game.source && g.source_id == game.source_id
        }) {
            return Ok(SavedGame {
                id: *id,
                is_new: false,
            });
        }
        // like AUTOINCREMENT, an id is never handed out twice, even after a delete
        let next = d
            .games
            .iter()
            .map(|(id, _)| id.0)
            .max()
            .unwrap_or(0)
            .max(d.last_game)
            + 1;
        d.last_game = next;
        let id = GameId(next);
        d.games.push((id, game.clone()));
        Ok(SavedGame { id, is_new: true })
    }

    async fn games(&self, user: &UserId, page: Page) -> Result<Vec<StoredGame>, StoreError> {
        let d = lock(&self.data);
        Ok(d.games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == crate::details::Origin::Own)
            .map(|(_, g)| g.clone())
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .collect())
    }

    async fn latest_games(&self, user: &UserId, limit: u32) -> Result<Vec<StoredGame>, StoreError> {
        let d = lock(&self.data);
        let mut mine: Vec<&(GameId, StoredGame)> = d
            .games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == crate::details::Origin::Own)
            .collect();
        // sort_by_key with Reverse puts the largest key first; the id breaks ties
        mine.sort_by_key(|(id, g)| std::cmp::Reverse((g.played_at, id.0)));
        Ok(mine
            .into_iter()
            .take(limit as usize)
            .map(|(_, g)| g.clone())
            .collect())
    }

    async fn games_without_details(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.games
            .iter()
            .filter(|(id, _)| d.unread.contains(id))
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn set_game_details(
        &self,
        game: GameId,
        details: &crate::details::GameDetails,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        let Some((_, g)) = d.games.iter_mut().find(|(id, _)| *id == game) else {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        };
        let origin = g.details.origin;
        g.details = details.clone();
        g.details.origin = origin;
        d.unread.remove(&game);
        Ok(())
    }

    async fn games_with_unchecked_code(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.games
            .iter()
            .filter(|(id, _)| d.unchecked_codes.contains(id))
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn set_opening_code(&self, game: GameId, code: Option<&str>) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        let Some((_, g)) = d.games.iter_mut().find(|(id, _)| *id == game) else {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        };
        g.opening_eco = code.map(str::to_owned);
        d.unchecked_codes.remove(&game);
        Ok(())
    }

    async fn sync_state(
        &self,
        user: &UserId,
        source: SourceName,
    ) -> Result<Option<SyncState>, StoreError> {
        Ok(lock(&self.data)
            .sync
            .iter()
            .find(|(u, s)| u == user && s.source == source)
            .map(|(_, s)| s.clone()))
    }

    async fn set_sync_state(&self, user: &UserId, state: &SyncState) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        d.sync
            .retain(|(u, s)| !(u == user && s.source == state.source));
        d.sync.push((user.clone(), state.clone()));
        Ok(())
    }

    async fn game_cards(&self, user: &UserId, page: Page) -> Result<Vec<GameCardData>, StoreError> {
        Ok(self
            .cards_of(user, crate::details::Origin::Own)
            .into_iter()
            .skip(page.offset as usize)
            .take(page.limit as usize)
            .collect())
    }

    async fn study_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> Result<crate::cards::StudyCards, StoreError> {
        let all = self.cards_of(user, crate::details::Origin::Study);
        Ok(crate::cards::StudyCards {
            total: u32::try_from(all.len()).unwrap_or(u32::MAX),
            cards: all
                .into_iter()
                .skip(page.offset as usize)
                .take(page.limit as usize)
                .collect(),
        })
    }

    async fn search_games(
        &self,
        user: &UserId,
        query: &crate::search::SearchQuery,
        page: Page,
    ) -> Result<crate::search::SearchResults, StoreError> {
        let mut found: Vec<GameCardData> = self
            .cards_of(user, query.view)
            .into_iter()
            .filter(|c| query.matches(c))
            .collect();
        found.sort_by(|a, b| query.sort.compare(a, b));
        Ok(crate::search::SearchResults {
            total: u32::try_from(found.len()).unwrap_or(u32::MAX),
            cards: found
                .into_iter()
                .skip(page.offset as usize)
                .take(page.limit as usize)
                .collect(),
        })
    }

    async fn save_game_stats(&self, game: GameId, stats: &GameStats) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, _)| *id == game) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        d.stats.insert(game, *stats);
        Ok(())
    }

    async fn game_stats(&self, game: GameId) -> Result<Option<GameStats>, StoreError> {
        Ok(lock(&self.data).stats.get(&game).copied())
    }

    async fn games_needing_stats(
        &self,
        rules_version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.games
            .iter()
            .filter(|(id, _)| {
                d.versions.get(id).copied().unwrap_or(0) >= ANALYSIS_VERSION
                    && d.stats
                        .get(id)
                        .is_none_or(|s| s.rules_version != rules_version)
            })
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn save_move_facts(
        &self,
        game: GameId,
        version: u32,
        facts: &[MoveFacts],
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, _)| *id == game) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        let mut sorted = facts.to_vec();
        sorted.sort_by_key(|f| f.ply);
        d.facts.insert(game, (version, sorted));
        Ok(())
    }

    async fn move_facts(&self, game: GameId) -> Result<Vec<MoveFacts>, StoreError> {
        let d = lock(&self.data);
        Ok(d.facts
            .get(&game)
            .map(|(_, f)| f.clone())
            .unwrap_or_default())
    }

    async fn games_needing_facts(
        &self,
        version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.games
            .iter()
            .filter(|(id, _)| {
                d.versions.get(id).copied().unwrap_or(0) >= ANALYSIS_VERSION
                    && d.facts
                        .get(id)
                        .is_none_or(|(v, f)| *v != version || f.is_empty())
            })
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn game_ids(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        Ok(lock(&self.data)
            .games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == crate::details::Origin::Own)
            .map(|(id, _)| *id)
            .collect())
    }

    async fn game(&self, user: &UserId, id: GameId) -> Result<StoredGame, StoreError> {
        lock(&self.data)
            .games
            .iter()
            .find(|(gid, g)| *gid == id && &g.user == user)
            .map(|(_, g)| g.clone())
            .ok_or_else(|| StoreError::NotFound(format!("game {}", id.0)))
    }

    async fn save_ply_evals(&self, game: GameId, evals: &[PlyEval]) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, _)| *id == game) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        let rows = d.evals.entry(game).or_default();
        for e in evals {
            rows.retain(|r| r.ply != e.ply);
            rows.push(e.clone());
        }
        rows.sort_by_key(|r| r.ply);
        Ok(())
    }

    async fn ply_evals(&self, game: GameId) -> Result<Vec<PlyEval>, StoreError> {
        Ok(lock(&self.data)
            .evals
            .get(&game)
            .cloned()
            .unwrap_or_default())
    }

    async fn human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
    ) -> Result<Option<Vec<MapLine>>, StoreError> {
        let key = (key.to_owned(), depth, nodes);
        Ok(lock(&self.data).searches.get(&key).cloned())
    }

    async fn save_human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        lock(&self.data)
            .searches
            .insert((key.to_owned(), depth, nodes), lines.to_vec());
        Ok(())
    }

    async fn human_profile(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        Ok(lock(&self.data).profiles.get(user).cloned())
    }

    async fn save_human_profile(&self, user: &UserId, profile: &str) -> Result<(), StoreError> {
        lock(&self.data)
            .profiles
            .insert(user.clone(), profile.to_owned());
        Ok(())
    }

    async fn human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
    ) -> Result<Option<String>, StoreError> {
        Ok(lock(&self.data)
            .profiles2
            .get(&(user.clone(), bot))
            .cloned())
    }

    async fn save_human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
        profile: &str,
    ) -> Result<(), StoreError> {
        lock(&self.data)
            .profiles2
            .insert((user.clone(), bot), profile.to_owned());
        Ok(())
    }

    async fn move_map(&self, key: &str, depth: u8) -> Result<Option<Vec<MapLine>>, StoreError> {
        Ok(lock(&self.data).maps.get(&(key.to_owned(), depth)).cloned())
    }

    async fn save_move_map(
        &self,
        key: &str,
        depth: u8,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        lock(&self.data)
            .maps
            .insert((key.to_owned(), depth), lines.to_vec());
        Ok(())
    }

    async fn games_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        Ok(self.queue_of(user, crate::details::Origin::Own, None))
    }

    async fn games_to_analyse_newest(
        &self,
        user: &UserId,
        newest: Option<u32>,
    ) -> Result<Vec<QueuedGame>, StoreError> {
        Ok(self.queue_of(user, crate::details::Origin::Own, newest))
    }

    async fn study_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        Ok(self.queue_of(user, crate::details::Origin::Study, None))
    }

    async fn engine_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        Ok(self.queue_of(user, crate::details::Origin::Engine, None))
    }

    async fn save_engine_game(
        &self,
        user: &UserId,
        game: GameId,
        info: &crate::play::EngineGameInfo,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        let ours = d.games.iter().any(|(id, g)| {
            *id == game && &g.user == user && g.details.origin == crate::details::Origin::Engine
        });
        if !ours {
            return Err(StoreError::NotFound(format!("engine game {}", game.0)));
        }
        d.engine_games.insert(game, info.clone());
        Ok(())
    }

    async fn engine_game(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Option<crate::play::EngineGameInfo>, StoreError> {
        let d = lock(&self.data);
        let ours = d.games.iter().any(|(id, g)| *id == game && &g.user == user);
        Ok(d.engine_games.get(&game).filter(|_| ours).cloned())
    }

    async fn engine_games_from(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Vec<crate::play::PlayedFrom>, StoreError> {
        let d = lock(&self.data);
        if !d.games.iter().any(|(id, g)| *id == game && &g.user == user) {
            return Ok(Vec::new());
        }
        let mut list: Vec<crate::play::PlayedFrom> = d
            .games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == crate::details::Origin::Engine)
            .filter_map(|(id, g)| {
                let info = d.engine_games.get(id)?;
                Some(crate::play::PlayedFrom {
                    id: *id,
                    ply: info.from_ply.filter(|_| info.from_game == Some(game))?,
                    level: info.level,
                    my_color: g.my_color?,
                    result: g.result,
                    played_at: g.played_at,
                })
            })
            .collect();
        list.sort_by(|a, b| {
            a.ply
                .cmp(&b.ply)
                .then(a.played_at.cmp(&b.played_at))
                .then(a.id.0.cmp(&b.id.0))
        });
        Ok(list)
    }

    async fn engine_results(
        &self,
        user: &UserId,
        limit: u32,
    ) -> Result<Vec<crate::play::EngineResult>, StoreError> {
        let d = lock(&self.data);
        let mut mine: Vec<(&GameId, &StoredGame)> = d
            .games
            .iter()
            .filter(|(id, g)| {
                &g.user == user
                    && g.details.origin == crate::details::Origin::Engine
                    && d.engine_games.contains_key(id)
            })
            .map(|(id, g)| (id, g))
            .collect();
        mine.sort_by(|a, b| b.1.played_at.cmp(&a.1.played_at).then(b.0.0.cmp(&a.0.0)));
        Ok(mine
            .into_iter()
            .filter_map(|(id, g)| {
                Some(crate::play::EngineResult {
                    level: d.engine_games.get(id)?.level,
                    my_color: g.my_color?,
                    result: g.result,
                    played_at: g.played_at.unix_timestamp(),
                })
            })
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect())
    }

    async fn save_live_game(&self, user: &UserId, state: &str) -> Result<(), StoreError> {
        lock(&self.data).live.insert(user.clone(), state.to_owned());
        Ok(())
    }

    async fn live_game(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        Ok(lock(&self.data).live.get(user).cloned())
    }

    async fn delete_live_game(&self, user: &UserId) -> Result<(), StoreError> {
        lock(&self.data).live.remove(user);
        Ok(())
    }

    async fn set_analysis_version(
        &self,
        user: &UserId,
        game: GameId,
        version: u8,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, g)| *id == game && &g.user == user) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        d.versions.insert(game, version);
        Ok(())
    }

    async fn analysis_counts(&self, user: &UserId) -> Result<AnalysisCounts, StoreError> {
        let d = lock(&self.data);
        let mut counts = AnalysisCounts::default();
        for (id, _) in d
            .games
            .iter()
            .filter(|(_, g)| &g.user == user && g.details.origin == crate::details::Origin::Own)
        {
            match d.versions.get(id).copied().unwrap_or(0) {
                0 => counts.never += 1,
                1 => counts.v1 += 1,
                _ => counts.v2 += 1,
            }
        }
        Ok(counts)
    }

    async fn add_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d
            .games
            .iter()
            .any(|(id, g)| *id == item.game && &g.user == user)
        {
            return Err(StoreError::NotFound(format!("game {}", item.game.0)));
        }
        d.reviews
            .retain(|(u, r)| !(u == user && r.game == item.game && r.ply == item.ply));
        d.reviews.push((user.clone(), item));
        Ok(())
    }

    async fn review(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<ReviewItem>, StoreError> {
        Ok(lock(&self.data)
            .reviews
            .iter()
            .find(|(u, r)| u == user && r.game == game && r.ply == ply)
            .map(|(_, r)| *r))
    }

    async fn save_endgame_attempt(
        &self,
        user: &UserId,
        attempt: &crate::endgames::Attempt,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !own_by(&d.games, attempt.game, user) {
            return Err(StoreError::NotFound(format!("game {}", attempt.game.0)));
        }
        d.attempts.push((user.clone(), attempt.clone()));
        Ok(())
    }

    async fn endgame_attempts(
        &self,
        user: &UserId,
    ) -> Result<Vec<crate::endgames::Attempt>, StoreError> {
        let mut mine: Vec<crate::endgames::Attempt> = lock(&self.data)
            .attempts
            .iter()
            .filter(|(u, _)| u == user)
            .map(|(_, a)| a.clone())
            .collect();
        // a stable sort keeps the order of saving on a tie
        mine.sort_by_key(|a| a.played_at);
        Ok(mine)
    }

    async fn save_endgame_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !own_by(&d.games, item.game, user) {
            return Err(StoreError::NotFound(format!("game {}", item.game.0)));
        }
        d.drill_reviews
            .retain(|(u, r)| !(u == user && r.game == item.game && r.ply == item.ply));
        d.drill_reviews.push((user.clone(), item));
        Ok(())
    }

    async fn endgame_reviews(&self, user: &UserId) -> Result<Vec<ReviewItem>, StoreError> {
        Ok(lock(&self.data)
            .drill_reviews
            .iter()
            .filter(|(u, _)| u == user)
            .map(|(_, r)| *r)
            .collect())
    }

    async fn save_line_review(
        &self,
        user: &UserId,
        id: &str,
        item: ReviewItem,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        d.line_reviews.retain(|(u, i, _)| !(u == user && i == id));
        d.line_reviews.push((user.clone(), id.to_owned(), item));
        Ok(())
    }

    async fn line_reviews(&self, user: &UserId) -> Result<Vec<(String, ReviewItem)>, StoreError> {
        let mut mine: Vec<(String, ReviewItem)> = lock(&self.data)
            .line_reviews
            .iter()
            .filter(|(u, ..)| u == user)
            .map(|(_, i, r)| (i.clone(), *r))
            .collect();
        mine.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(mine)
    }

    async fn mark_reviewed(
        &self,
        user: &UserId,
        game: GameId,
        day: Date,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !own_by(&d.games, game, user) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        if !d.reviewed.iter().any(|(u, g, _)| u == user && *g == game) {
            d.reviewed.push((user.clone(), game, day));
        }
        Ok(())
    }

    async fn reviewed_games(&self, user: &UserId) -> Result<Vec<(GameId, Date)>, StoreError> {
        let mut out: Vec<(GameId, Date)> = lock(&self.data)
            .reviewed
            .iter()
            .filter(|(u, _, _)| u == user)
            .map(|(_, g, d)| (*g, *d))
            .collect();
        out.sort_by_key(|(g, _)| g.0);
        Ok(out)
    }

    async fn set_star(&self, user: &UserId, game: GameId, on: bool) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, g)| *id == game && &g.user == user) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        d.starred.retain(|g| *g != game);
        if on {
            d.starred.push(game);
        }
        Ok(())
    }

    async fn starred_games(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        let d = lock(&self.data);
        // `games` is in the order the games were saved, so in the order of their ids
        Ok(d.games
            .iter()
            .filter(|(id, g)| &g.user == user && d.starred.contains(id))
            .map(|(id, _)| *id)
            .collect())
    }

    async fn delete_game(&self, user: &UserId, game: GameId) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        let Some(at) = d
            .games
            .iter()
            .position(|(id, g)| *id == game && &g.user == user)
        else {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        };
        let (_, gone) = d.games.remove(at);
        if matches!(gone.source, SourceName::Lichess | SourceName::ChessCom) {
            d.deleted.push((user.clone(), gone.source, gone.source_id));
        }
        d.evals.remove(&game);
        d.versions.remove(&game);
        d.unread.remove(&game);
        d.unchecked_codes.remove(&game);
        d.stats.remove(&game);
        d.engine_games.remove(&game);
        d.facts.remove(&game);
        d.reviews.retain(|(u, r)| !(u == user && r.game == game));
        d.puzzle_tries
            .retain(|(u, _, t)| !(u == user && t.game == game));
        d.drill_reviews
            .retain(|(u, r)| !(u == user && r.game == game));
        let dropped: Vec<PuzzleId> = d
            .puzzles
            .iter()
            .filter(|(_, p)| p.game == game)
            .map(|(_, p)| p.id)
            .collect();
        d.puzzles.retain(|(_, p)| p.game != game);
        for (_, _, ids) in &mut d.day_puzzles {
            ids.retain(|id| !dropped.contains(id));
        }
        d.looks.retain(|(_, l)| !dropped.contains(&l.puzzle));
        d.last_looks.retain(|(_, g, _, _)| *g != game);
        d.attempts.retain(|(_, a)| a.game != game);
        d.reviewed.retain(|(_, g, _)| *g != game);
        d.starred.retain(|g| *g != game);
        Ok(())
    }

    async fn day_puzzles(
        &self,
        user: &UserId,
        day: Date,
    ) -> Result<Option<Vec<PuzzleId>>, StoreError> {
        let d = lock(&self.data);
        let kept = d
            .day_puzzles
            .iter()
            .find(|(u, kept_day, _)| u == user && *kept_day == day)
            .map(|(_, _, ids)| ids.clone());
        // a puzzle whose game is gone drops out; with none left nothing is kept for the day
        let alive: Vec<PuzzleId> = kept
            .unwrap_or_default()
            .into_iter()
            .filter(|id| d.puzzles.iter().any(|(u, p)| u == user && p.id == *id))
            .collect();
        Ok((!alive.is_empty()).then_some(alive))
    }

    async fn keep_day_puzzles(
        &self,
        user: &UserId,
        day: Date,
        ids: &[PuzzleId],
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        for id in ids {
            if !d.puzzles.iter().any(|(u, p)| u == user && p.id == *id) {
                return Err(StoreError::NotFound(format!("puzzle {}", id.0)));
            }
        }
        let kept_alive = d
            .day_puzzles
            .iter()
            .any(|(u, kept_day, _)| u == user && *kept_day == day);
        if !kept_alive {
            d.day_puzzles.push((user.clone(), day, ids.to_vec()));
        }
        Ok(())
    }

    async fn log_line_answer(
        &self,
        user: &UserId,
        id: &str,
        day: Date,
        _quality: u8,
    ) -> Result<(), StoreError> {
        lock(&self.data)
            .line_answers
            .push((user.clone(), id.to_owned(), day));
        Ok(())
    }

    async fn line_answers(&self, user: &UserId, id: &str) -> Result<Vec<Date>, StoreError> {
        Ok(lock(&self.data)
            .line_answers
            .iter()
            .filter(|(u, line, _)| u == user && line == id)
            .map(|(_, _, day)| *day)
            .collect())
    }

    async fn add_puzzle(&self, user: &UserId, puzzle: &NewPuzzle) -> Result<PuzzleId, StoreError> {
        let mut d = lock(&self.data);
        if d.fail_puzzle_writes > 0 {
            d.fail_puzzle_writes -= 1;
            return Err(StoreError::Backend("cannot save the puzzle".into()));
        }
        if !d
            .games
            .iter()
            .any(|(id, g)| *id == puzzle.game && &g.user == user)
        {
            return Err(StoreError::NotFound(format!("game {}", puzzle.game.0)));
        }
        if let Some((_, p)) = d
            .puzzles
            .iter()
            .find(|(u, p)| u == user && p.game == puzzle.game && p.ply == puzzle.ply)
        {
            return Ok(p.id);
        }
        let id = PuzzleId(d.puzzles.len() as i64 + 1);
        d.puzzles.push((user.clone(), puzzle.clone().with_id(id)));
        Ok(id)
    }

    async fn log_puzzle_answer(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        day: Date,
        quality: u8,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d.games.iter().any(|(id, g)| *id == game && &g.user == user) {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        d.puzzle_answers
            .push((user.clone(), game, ply, day, quality));
        Ok(())
    }

    async fn puzzle_answer_log(&self, user: &UserId) -> Result<Vec<(GameId, u32, u8)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.puzzle_answers
            .iter()
            .filter(|(u, ..)| u == user)
            .map(|(_, game, ply, _, quality)| (*game, *ply, *quality))
            .collect())
    }

    async fn add_puzzle_try(&self, user: &UserId, kept: &PuzzleTry) -> Result<i64, StoreError> {
        let mut d = lock(&self.data);
        if !d
            .games
            .iter()
            .any(|(id, g)| *id == kept.game && &g.user == user)
        {
            return Err(StoreError::NotFound(format!("game {}", kept.game.0)));
        }
        d.last_try_row += 1;
        let row = d.last_try_row;
        d.puzzle_tries.push((user.clone(), row, *kept));
        Ok(row)
    }

    async fn update_puzzle_try(
        &self,
        user: &UserId,
        row: i64,
        kept: &PuzzleTry,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        let held = d
            .puzzle_tries
            .iter_mut()
            .find(|(u, r, t)| u == user && *r == row && t.game == kept.game && t.ply == kept.ply);
        match held {
            Some(held) => {
                held.2 = *kept;
                Ok(())
            }
            None => Err(StoreError::NotFound(format!("puzzle try {row}"))),
        }
    }

    async fn puzzle_tries(&self, user: &UserId) -> Result<Vec<(i64, PuzzleTry)>, StoreError> {
        let d = lock(&self.data);
        Ok(d.puzzle_tries
            .iter()
            .filter(|(u, ..)| u == user)
            .map(|(_, row, t)| (*row, *t))
            .collect())
    }

    async fn puzzle_answer_days(&self, user: &UserId) -> Result<Vec<Date>, StoreError> {
        let d = lock(&self.data);
        let mut days: Vec<Date> = d
            .puzzle_answers
            .iter()
            .filter(|(u, ..)| u == user)
            .map(|(_, _, _, day, _)| *day)
            .chain(
                d.line_answers
                    .iter()
                    .filter(|(u, ..)| u == user)
                    .map(|(_, _, day)| *day),
            )
            .collect();
        days.sort();
        days.dedup();
        Ok(days)
    }

    async fn puzzle(&self, user: &UserId, id: PuzzleId) -> Result<Puzzle, StoreError> {
        lock(&self.data)
            .puzzles
            .iter()
            .find(|(u, p)| u == user && p.id == id)
            .map(|(_, p)| p.clone())
            .ok_or_else(|| StoreError::NotFound(format!("puzzle {}", id.0)))
    }

    async fn puzzles(&self, user: &UserId) -> Result<Vec<Puzzle>, StoreError> {
        let d = lock(&self.data);
        Ok(d.puzzles
            .iter()
            .filter(|(u, p)| u == user && own_game(&d.games, p.game))
            .map(|(_, p)| p.clone())
            .collect())
    }

    async fn save_puzzle_looks(
        &self,
        user: &UserId,
        looks: &[PuzzleLook],
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if let Some(bad) = looks
            .iter()
            .find(|l| !d.puzzles.iter().any(|(u, p)| u == user && p.id == l.puzzle))
        {
            return Err(StoreError::NotFound(format!("puzzle {}", bad.puzzle.0)));
        }
        for look in looks {
            d.looks
                .retain(|(u, l)| !(u == user && l.puzzle == look.puzzle && l.look == look.look));
            d.looks.push((user.clone(), look.clone()));
        }
        Ok(())
    }

    async fn puzzle_looks(&self, user: &UserId) -> Result<Vec<PuzzleLook>, StoreError> {
        Ok(lock(&self.data)
            .looks
            .iter()
            .filter(|(u, _)| u == user)
            .map(|(_, l)| l.clone())
            .collect())
    }

    async fn set_last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        look: Look,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        if !d
            .reviews
            .iter()
            .any(|(u, r)| u == user && r.game == game && r.ply == ply)
        {
            return Err(StoreError::NotFound(format!("review {}:{ply}", game.0)));
        }
        d.last_looks
            .retain(|(u, g, p, _)| !(u == user && *g == game && *p == ply));
        d.last_looks.push((user.clone(), game, ply, look));
        Ok(())
    }

    async fn last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<Look>, StoreError> {
        Ok(lock(&self.data)
            .last_looks
            .iter()
            .find(|(u, g, p, _)| u == user && *g == game && *p == ply)
            .map(|(_, _, _, l)| *l))
    }

    async fn add_outside_answer(
        &self,
        user: &UserId,
        answer: &crate::outside::Answer,
    ) -> Result<i64, StoreError> {
        let mut d = lock(&self.data);
        let seq = d.outside_answers.len() as i64 + 1;
        let mut saved = answer.clone();
        saved.seq = seq;
        d.outside_answers.push((user.clone(), saved));
        Ok(seq)
    }

    async fn outside_answers(
        &self,
        user: &UserId,
    ) -> Result<Vec<crate::outside::Answer>, StoreError> {
        Ok(lock(&self.data)
            .outside_answers
            .iter()
            .filter(|(u, _)| u == user)
            .map(|(_, a)| a.clone())
            .collect())
    }

    async fn outside_level(
        &self,
        user: &UserId,
        theme: crate::outside::OutsideTheme,
    ) -> Result<Option<crate::outside::Level>, StoreError> {
        Ok(lock(&self.data)
            .outside_levels
            .iter()
            .find(|(u, t, _)| u == user && *t == theme)
            .map(|(_, _, l)| *l))
    }

    async fn set_outside_level(
        &self,
        user: &UserId,
        theme: crate::outside::OutsideTheme,
        level: crate::outside::Level,
    ) -> Result<(), StoreError> {
        let mut d = lock(&self.data);
        d.outside_levels
            .retain(|(u, t, _)| !(u == user && *t == theme));
        d.outside_levels.push((user.clone(), theme, level));
        Ok(())
    }

    async fn due_reviews(&self, user: &UserId, today: Date) -> Result<Vec<ReviewItem>, StoreError> {
        let d = lock(&self.data);
        let mut due: Vec<ReviewItem> = d
            .reviews
            .iter()
            .filter(|(u, r)| u == user && r.due <= today && own_game(&d.games, r.game))
            .map(|(_, r)| *r)
            .collect();
        due.sort_by_key(|r| r.due);
        Ok(due)
    }
}

/// Answers `analyse` from a script of FEN -> lines.
#[derive(Default)]
pub struct FakeEngine {
    script: HashMap<Fen, Vec<EngineLine>>,
    /// Answers for a search that was told the moves, keyed by the start and those moves.
    after: HashMap<(Fen, Vec<String>), Vec<EngineLine>>,
}

impl FakeEngine {
    /// What `analyse_after(start, moves)` answers. Without it, it answers as `analyse` does for
    /// the position the moves lead to.
    pub fn with_after(mut self, start: Fen, moves: &[&str], lines: Vec<EngineLine>) -> Self {
        let moves = moves.iter().map(|m| (*m).to_owned()).collect();
        self.after.insert((start, moves), lines);
        self
    }

    pub fn with(mut self, fen: Fen, lines: Vec<EngineLine>) -> Self {
        self.script.insert(fen, lines);
        self
    }
}

impl Engine for FakeEngine {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        if !fen.looks_valid() {
            return Err(EngineError::BadFen(fen.0.clone()));
        }
        let lines = self
            .script
            .get(fen)
            .ok_or_else(|| EngineError::Failed(format!("no scripted answer for {}", fen.0)))?;
        Ok(Analysis {
            lines: lines
                .iter()
                .take(limits.multipv as usize)
                .cloned()
                .collect(),
        })
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let positions = crate::history::replay(start, moves)?;
        if let Some(lines) = self.after.get(&(start.clone(), moves.to_vec())) {
            let lines = lines
                .iter()
                .take(limits.multipv as usize)
                .cloned()
                .collect();
            return Ok(Analysis { lines });
        }
        let last = positions.last().unwrap_or(start);
        self.analyse(last, limits).await
    }
}

pub struct FakeSource {
    name: SourceName,
    users: HashMap<String, Vec<RawGame>>,
    rate_limited: bool,
}

impl FakeSource {
    pub fn new(name: SourceName) -> Self {
        Self {
            name,
            users: HashMap::new(),
            rate_limited: false,
        }
    }

    pub fn with_user(mut self, user: &str, games: Vec<RawGame>) -> Self {
        self.users.insert(user.to_string(), games);
        self
    }

    /// Makes every call fail with a 429-style error.
    pub fn rate_limited(mut self) -> Self {
        self.rate_limited = true;
        self
    }
}

impl GameSource for FakeSource {
    fn name(&self) -> SourceName {
        self.name
    }

    async fn fetch_since(
        &self,
        user: &str,
        since: Option<OffsetDateTime>,
    ) -> Result<Vec<RawGame>, SourceError> {
        if self.rate_limited {
            return Err(SourceError::RateLimited {
                retry_after_secs: 60,
            });
        }
        let games = self
            .users
            .get(user)
            .ok_or_else(|| SourceError::UserNotFound(user.to_string()))?;
        let mut out: Vec<RawGame> = games
            .iter()
            .filter(|g| since.is_none_or(|s| g.played_at > s))
            .cloned()
            .collect();
        out.sort_by_key(|g| g.played_at);
        Ok(out)
    }
}

/// Replies with a fixed text; token counts are word counts so tests can predict them.
pub struct FakeLlm {
    reply: String,
}

impl FakeLlm {
    pub fn new(reply: &str) -> Self {
        Self {
            reply: reply.to_string(),
        }
    }
}

impl LlmClient for FakeLlm {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        if req.prompt.trim().is_empty() {
            return Err(LlmError::InvalidRequest("prompt is empty".into()));
        }
        let words = |s: &str| s.split_whitespace().count() as u32;
        Ok(LlmResponse {
            text: self.reply.clone(),
            input_tokens: words(&req.system) + words(&req.prompt),
            output_tokens: words(&self.reply),
        })
    }
}

/// A tablebase that answers from a list, the fake for the `Tablebase` port.
#[derive(Default)]
pub struct FakeTablebase {
    answers: HashMap<String, TbResult>,
}

impl FakeTablebase {
    pub fn with(mut self, fen: &str, result: TbResult) -> Self {
        self.answers.insert(fen.to_owned(), result);
        self
    }
}

impl Tablebase for FakeTablebase {
    async fn probe(&self, fen: &Fen) -> Result<Option<TbResult>, TablebaseError> {
        if !fen.is_legal_position() {
            return Err(TablebaseError::BadFen(fen.0.clone()));
        }
        Ok(self.answers.get(&fen.0).copied())
    }
}
