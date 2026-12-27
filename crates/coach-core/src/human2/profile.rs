//! The profile of Step 10as: counted from the last 100 analysed games, three levels of 60.

use super::habits::{self, Band};
use super::pick1::{self, Before, Weights};
use super::speeds::{Counts, SpeedBot};
use super::{
    AllGames, Calib, LAST_GAMES, LEVEL_GAMES, LEVEL_STEP, Opt, Piece, Tally, Turn, Weight,
    calibrate, stage_of, turn,
};
use crate::cards::RULES_VERSION;
use crate::grades::Grade;
use crate::human::{
    self, HumanError, ProfileGame, Progress, SEARCH_DEPTH, SEARCH_NODES, Tier, TierProfile, Whose,
};
use crate::model::{Fen, MapLine, UserId};
use crate::movefacts::{FACTS_VERSION, PROFILE_FACTS_VERSION};
use crate::ports::{Engine, Store};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// One rolled move of an opponent: the position, what came before it and the move they played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faced {
    pub fen: Fen,
    pub before: Before,
    pub turn: Turn,
    pub played: usize,
}

/// What one level's opponents did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Level {
    /// Games, rolled moves, good-or-better ones, book moves by number and thinks, counted as in
    /// Step 10aj (its groups and kinds are not used).
    pub habits: TierProfile,
    pub options: BTreeMap<Opt, Tally>,
    /// The good moves by stage and piece.
    pub pieces: BTreeMap<(u8, Piece), Weight>,
    /// The good moves by grade.
    pub grades: BTreeMap<Grade, Weight>,
    pub calib: Calib,
    /// The weights of One pick and One pick + control (part 4); `None` in a profile made before
    /// them.
    pub weights: Option<Weights>,
}

impl Level {
    /// The share of the rolled moves that were mistakes, 0 to 1.
    pub fn weak_share(&self) -> f64 {
        1.0 - self.habits.good_share()
    }

    /// The level's mistakes against what all games' chances expect on its own turns.
    pub fn factor(&self, all: &AllGames) -> f64 {
        let (made, expected) = self.options.iter().fold((0.0, 0.0), |(m, e), (o, t)| {
            (
                m + f64::from(t.made),
                e + all.chance(*o) * f64::from(t.possible),
            )
        });
        if expected > 0.0 { made / expected } else { 1.0 }
    }

    /// The level's chance of an option, leaning on the chance over all games scaled to it.
    pub fn chance(&self, all: &AllGames, factor: f64, option: Opt) -> f64 {
        super::shrunk(self.options.get(&option), all.chance(option) * factor)
    }

    /// Counts one rolled move: its options, and for a good move its piece and grade against an
    /// even pick among the good moves of the turn.
    pub(super) fn count(&mut self, f: &Faced) {
        let Some(played) = f.turn.moves.get(f.played) else {
            return;
        };
        self.habits.moves += 1;
        for (option, _) in f.turn.options() {
            let tally = self.options.entry(option).or_default();
            tally.possible += 1;
            tally.made += u32::from(played.option == Some(option));
        }
        if played.option.is_some() {
            return;
        }
        self.habits.good += 1;
        let stage = stage_of(f.turn.number);
        let pool = f.turn.pool();
        let part = 1.0 / pool.len() as f64;
        for m in pool.iter().filter_map(|at| f.turn.moves.get(*at)) {
            self.pieces.entry((stage, m.piece)).or_default().expected += part;
            self.grades.entry(m.grade).or_default().expected += part;
        }
        self.pieces.entry((stage, played.piece)).or_default().chosen += 1;
        self.grades.entry(played.grade).or_default().chosen += 1;
    }
}

/// Everything a profile file of Step 10as holds: counts, shares and the replayed numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile2 {
    /// The day it was built.
    pub built: String,
    pub games: u32,
    pub rules_version: u32,
    pub facts_version: u32,
    pub depth: u8,
    pub nodes: u64,
    /// The most common time control of its games: base and increment in seconds.
    pub clock: Option<(u32, u32)>,
    pub all: AllGames,
    /// By `Tier::ALL`.
    pub levels: [Level; 3],
    /// The rating band whose habits One pick + habits plays with (`habits::BANDS`): the one that
    /// fits the opponents best. `None` in a profile made before that engine.
    pub band: Option<String>,
}

impl Default for Profile2 {
    fn default() -> Self {
        Profile2 {
            built: String::new(),
            games: 0,
            rules_version: RULES_VERSION,
            facts_version: FACTS_VERSION,
            depth: SEARCH_DEPTH,
            nodes: SEARCH_NODES,
            clock: None,
            all: AllGames::default(),
            levels: Default::default(),
            band: None,
        }
    }
}

impl Profile2 {
    pub fn level(&self, tier: Tier) -> &Level {
        let [easy, mid, best] = &self.levels;
        match tier {
            Tier::Easy => easy,
            Tier::Mid => mid,
            Tier::Best => best,
        }
    }

    /// Built with other grade rules or move facts than the code has now.
    pub fn outdated(&self) -> bool {
        self.rules_version != RULES_VERSION
            || !(PROFILE_FACTS_VERSION..=FACTS_VERSION).contains(&self.facts_version)
    }
}

/// The games of each level, as places in `games` (newest first): the newest 100 ranked by the
/// opponent's accuracy, worst first, then ranks 1 to 60 (Easy), 21 to 80 (Mid) and 41 to 100
/// (Best).
pub fn tiers_of(games: &[ProfileGame]) -> [Vec<usize>; 3] {
    let mut ranked: Vec<(usize, &ProfileGame)> =
        games.iter().take(LAST_GAMES).enumerate().collect();
    // a stable sort: of two equal accuracies the newer game ranks first
    ranked.sort_by(|a, b| a.1.accuracy.total_cmp(&b.1.accuracy));
    Tier::ALL.map(|tier| {
        ranked
            .iter()
            .skip(tier.index() * LEVEL_STEP)
            .take(LEVEL_GAMES)
            .map(|(at, _)| *at)
            .collect()
    })
}

/// The rolled moves of one game, each with what came before it.
fn faced_in(
    game: &ProfileGame,
    answers: &HashMap<String, Vec<MapLine>>,
) -> Result<Vec<Faced>, HumanError> {
    // the counted side's last move, and whether it was a mistake (a book or only move is none)
    let mut own: Option<&str> = None;
    let mut own_weak = false;
    let mut found = Vec::new();
    for m in &game.moves {
        let mut weak = false;
        if let Some(wanted) = &m.search {
            let key = wanted.key();
            let counted = wanted
                .positions
                .last()
                .zip(answers.get(&key))
                .and_then(|(fen, lines)| {
                    let turn = turn(fen, lines)?;
                    let played = turn.moves.iter().position(|c| c.uci == m.played)?;
                    let prev = wanted
                        .positions
                        .iter()
                        .rev()
                        .nth(1)
                        .cloned()
                        .zip(wanted.moves.last().cloned());
                    Some(Faced {
                        fen: fen.clone(),
                        before: Before {
                            prev,
                            own: own.map(str::to_owned),
                            own_weak,
                        },
                        turn,
                        played,
                    })
                })
                .ok_or(HumanError::Missing(key))?;
            weak = counted
                .turn
                .moves
                .get(counted.played)
                .is_some_and(|c| c.option.is_some());
            found.push(counted);
        }
        own = Some(&m.played);
        own_weak = weak;
    }
    Ok(found)
}

/// The rolled moves of each of the newest 100 games, from the saved searches by `Wanted::key`.
pub fn faced(
    games: &[ProfileGame],
    answers: &HashMap<String, Vec<MapLine>>,
) -> Result<Vec<Vec<Faced>>, HumanError> {
    games
        .iter()
        .take(LAST_GAMES)
        .map(|game| faced_in(game, answers))
        .collect()
}

/// One level counted from its games and their rolled moves, and calibrated on them.
fn level_of(
    all: &AllGames,
    games: &[&ProfileGame],
    turns: &[&[Faced]],
    clock: Option<(u32, u32)>,
    band: &Band,
) -> Level {
    let mut level = Level {
        habits: human::habits(games, clock, true),
        ..Level::default()
    };
    for f in turns.iter().copied().flatten() {
        level.count(f);
    }
    level.calib = calibrate(all, &level, turns);
    level.weights = Some(pick1::level_weights(turns, Some(band)));
    level
}

/// The rating band that fits the rolled moves of all the games best (`habits::choose`), read and
/// kept for the levels' weights.
fn band_of(rolled: &[Vec<Faced>]) -> Result<&'static Band, HumanError> {
    let all: Vec<&Faced> = rolled.iter().flatten().collect();
    Ok(habits::cached(habits::choose(&all)?)?)
}

/// A profile of one level made from every game given, however many: its three levels are that
/// level (a set of outside games, Step 10as part 4's test).
pub fn one_level(
    games: &[ProfileGame],
    answers: &HashMap<String, Vec<MapLine>>,
    built: &str,
) -> Result<Profile2, HumanError> {
    if games.is_empty() {
        return Err(HumanError::TooFewNew(0));
    }
    let rolled: Vec<Vec<Faced>> = games
        .iter()
        .map(|game| faced_in(game, answers))
        .collect::<Result<_, _>>()?;
    let mut profile = Profile2 {
        built: built.to_owned(),
        games: u32::try_from(games.len()).unwrap_or(u32::MAX),
        ..Profile2::default()
    };
    for f in rolled.iter().flatten() {
        profile.all.count(&f.turn, f.played);
    }
    let own: Vec<&ProfileGame> = games.iter().collect();
    let turns: Vec<&[Faced]> = rolled.iter().map(Vec::as_slice).collect();
    let band = band_of(&rolled)?;
    profile.band = Some(band.name.clone());
    let level = level_of(&profile.all, &own, &turns, None, band);
    profile.levels = [level.clone(), level.clone(), level];
    Ok(profile)
}

/// Counts a profile from the games (newest first) and the saved searches, and calibrates each
/// level by replaying its own positions. The same games make the same profile.
pub fn build(
    games: &[ProfileGame],
    answers: &HashMap<String, Vec<MapLine>>,
    built: &str,
) -> Result<Profile2, HumanError> {
    if games.len() < LAST_GAMES {
        return Err(HumanError::TooFewNew(games.len()));
    }
    let rolled = faced(games, answers)?;
    let mut profile = Profile2 {
        built: built.to_owned(),
        games: u32::try_from(LAST_GAMES).unwrap_or(u32::MAX),
        clock: human::common_clock(games, LAST_GAMES),
        ..Profile2::default()
    };
    for f in rolled.iter().flatten() {
        profile.all.count(&f.turn, f.played);
    }
    let clock = profile.clock;
    let band = band_of(&rolled)?;
    profile.band = Some(band.name.clone());
    for (level, places) in profile.levels.iter_mut().zip(tiers_of(games)) {
        let own: Vec<&ProfileGame> = places.iter().filter_map(|at| games.get(*at)).collect();
        let turns: Vec<&[Faced]> = places
            .iter()
            .filter_map(|at| rolled.get(*at).map(Vec::as_slice))
            .collect();
        *level = level_of(&profile.all, &own, &turns, clock, band);
    }
    Ok(profile)
}

/// What a remake made.
#[derive(Debug, Clone, PartialEq)]
pub struct Remade {
    pub profile: Profile2,
    pub positions: usize,
    pub searched: usize,
}

/// How many analysed own games there are, counted no further than 100.
pub async fn count_games<S: Store>(
    store: &S,
    user: &UserId,
) -> Result<usize, crate::error::StoreError> {
    human::count_games(store, user, LAST_GAMES).await
}

/// The profile of `whose` moves in the last 100 analysed games of `user`, not saved anywhere.
/// Searches are the same as Step 10aj's and share its cache, so only positions never searched are
/// searched.
pub async fn made<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    whose: Whose,
    jobs: usize,
    built: &str,
    on_progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<Remade, HumanError> {
    let games = human::load_games_of(store, user, whose).await?;
    made_of(store, engine, &games, jobs, built, on_progress).await
}

/// The profile of the newest 100 of `games`, searching what was never searched; not saved.
pub async fn made_of<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    games: &[ProfileGame],
    jobs: usize,
    built: &str,
    on_progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<Remade, HumanError> {
    if games.len() < LAST_GAMES {
        return Err(HumanError::TooFewNew(games.len()));
    }
    let wanted = human::wanted_of(games, LAST_GAMES);
    let (answers, progress) = human::answers(store, engine, &wanted, jobs, on_progress).await?;
    let profile = build(games, &answers, built)?;
    Ok(Remade {
        profile,
        positions: wanted.len(),
        searched: progress.searched,
    })
}

/// How many analysed own games there are of each speed, each counted no further than 100 (the
/// evals of a game that can add to nothing are not read).
pub async fn count_speeds<S: Store>(
    store: &S,
    user: &UserId,
) -> Result<Counts, crate::error::StoreError> {
    human::count_speeds(store, user, LAST_GAMES).await
}

/// Rebuilds the bot `which` of `user` from their opponents' moves in the last 100 analysed games
/// of its speed (of all of them for the mixed one) and saves it.
pub async fn remake<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    user: &UserId,
    which: SpeedBot,
    jobs: usize,
    built: &str,
    on_progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<Remade, HumanError> {
    let mut games = human::load_games(store, user).await?;
    games.retain(|g| which.takes(g.clock));
    let made = made_of(store, engine, &games, jobs, built, on_progress).await?;
    store
        .save_human2_profile(user, which, &made.profile.write())
        .await?;
    Ok(made)
}

static DEFAULT: LazyLock<Result<Profile2, String>> =
    LazyLock::new(|| Profile2::parse(include_str!("../../data/human2-profile.tsv")));

/// The profile that ships with the app (`data/human2-profile.tsv`).
pub fn default_profile() -> Result<&'static Profile2, HumanError> {
    DEFAULT.as_ref().map_err(|e| HumanError::Damaged(e.clone()))
}
