//! The human levels in the app: whose profile Easy, Mid and Best play from, and the Remake button
//! that rebuilds it from the player's last analysed games. There are two engines, picked in
//! Settings: Step 10as's (the last 100 games, `coach_core::human2`), with a bot for each time
//! control since Step 10bh, and Step 10aj's (the last 50, `coach_core::human`), kept to compare. This is the wiring: the profiles in the store, the engine
//! pool and a progress the screen can ask for.

use crate::state::{AppState, local};
use coach_api::ApiError;
use coach_api::screens::{BotLine, ClockPlays, HumanStatus, RemakeView};
use coach_core::human::{self, HumanError, LAST_GAMES, Profile, Progress};
use coach_core::human2::pick1::{self, Picker};
use coach_core::human2::speeds::{self, Counts, GameBot, Made, SpeedBot, who_plays};
use coach_core::human2::{self, Profile2};
use coach_core::levels::HumanEngine;
use coach_core::ports::Store;
use std::sync::{Arc, Mutex, PoisonError};

/// How a Remake stands.
#[derive(Debug, Default)]
pub(crate) struct RemakeState {
    running: bool,
    view: Option<RemakeView>,
    /// The games counted last: the screen asks every second while a bot is made.
    counts: Option<Counts>,
}

/// The profile the levels play from, whose it is, and why the player's own was not used.
pub(crate) struct Chosen<P> {
    pub profile: P,
    pub own: bool,
    /// Why the saved profile could not be read, when it could not.
    pub damaged: Option<String>,
}

impl<P: Clone> Chosen<P> {
    /// The saved profile when there is one that reads, else the one that ships.
    fn of(
        saved: Option<Result<P, String>>,
        shipped: Result<&P, HumanError>,
    ) -> Result<Chosen<P>, ApiError> {
        let shipped = || {
            shipped
                .cloned()
                .map_err(|e| ApiError::new("bad_profile", e.to_string()))
        };
        Ok(match saved {
            Some(Ok(profile)) => Chosen {
                profile,
                own: true,
                damaged: None,
            },
            Some(Err(e)) => Chosen {
                profile: shipped()?,
                own: false,
                damaged: Some(e),
            },
            None => Chosen {
                profile: shipped()?,
                own: false,
                damaged: None,
            },
        })
    }
}

/// What the note of Step 10aj's engine is written from.
struct Facts {
    own: bool,
    damaged: Option<String>,
    built: String,
    outdated: bool,
    /// Analysed games of the player's, counted no further than `needed`.
    games: usize,
    needed: usize,
}

fn note(f: &Facts) -> String {
    let (needed, games) = (f.needed, f.games);
    let mut note = if let Some(why) = &f.damaged {
        format!(
            "Your profile cannot be read ({why}), so Easy, Mid and Best use the profile that ships with the app. Press Remake to make yours again."
        )
    } else if f.own {
        format!(
            "Easy, Mid and Best play like the opponents in your last {needed} analysed games (profile made {}).",
            f.built
        )
    } else if games < needed {
        format!(
            "Easy, Mid and Best use the profile that ships with the app, because your own needs {needed} analysed games and you have {games}."
        )
    } else {
        format!(
            "Easy, Mid and Best use the profile that ships with the app. Press Remake to make yours from your last {needed} analysed games."
        )
    };
    if f.outdated && f.damaged.is_none() {
        note.push_str(" The grade rules changed since it was made: press Remake.");
    }
    note
}

fn failed_profile(e: &HumanError) -> ApiError {
    ApiError::new("bad_profile", e.to_string())
}

fn store_failed(e: coach_core::error::StoreError) -> ApiError {
    ApiError::new("store_failed", e.to_string())
}

/// The one Remake that may run, and the bot it makes; dropping it lets the next start.
#[derive(Debug)]
pub struct RemakeGuard(Arc<Mutex<RemakeState>>, SpeedBot);

impl Drop for RemakeGuard {
    fn drop(&mut self) {
        let mut state = lock(&self.0);
        state.running = false;
        // a Remake that stopped without an answer (a panic, a cancelled task) is not still running
        if state.view.as_ref().is_some_and(|v| v.state == "running") {
            state.view = Some(view(
                "failed",
                Progress::default(),
                Some("It stopped before it was finished. Press the button to try again.".into()),
                self.1,
            ));
        }
    }
}

fn lock(state: &Mutex<RemakeState>) -> std::sync::MutexGuard<'_, RemakeState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn view(state: &str, p: Progress, message: Option<String>, bot: SpeedBot) -> RemakeView {
    let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    RemakeView {
        state: state.to_owned(),
        done: n(p.done),
        total: n(p.total),
        searched: n(p.searched),
        message,
        speed: Some(bot.as_str().to_owned()),
    }
}

fn failed(e: &HumanError, bot: SpeedBot) -> String {
    let needs = |needed: usize, have: usize, of: &str| {
        format!(
            "A bot needs {needed} analysed {of}games of yours and you have {have}. Analyse more of your games first."
        )
    };
    match e {
        HumanError::TooFew(have) => needs(LAST_GAMES, *have, ""),
        HumanError::TooFewNew(have) => {
            let of = match bot {
                SpeedBot::Mixed => String::new(),
                one => format!("{} ", one.as_str()),
            };
            needs(human2::LAST_GAMES, *have, &of)
        }
        HumanError::Engine(m) => format!("The chess engine could not search: {m}"),
        other => other.to_string(),
    }
}

/// The player's saved bots, each with its profile or why it cannot be read.
type Saved = Vec<(SpeedBot, Result<Profile2, String>)>;

/// Those of `saved` that can play.
fn made_of(saved: &Saved) -> Vec<SpeedBot> {
    saved
        .iter()
        .filter(|(_, p)| p.is_ok())
        .map(|(b, _)| *b)
        .collect()
}

/// Whether `profile` lacks what `engine` plays with: it was made before the pickers' weights, or
/// before the habits (Steps 10as and 10ay). The shipped ones are used until it is made again.
fn lacks(profile: &Profile2, engine: HumanEngine) -> bool {
    match engine {
        HumanEngine::OnePickHabits | HumanEngine::OnePickHabitsPlain => !pick1::has_habits(profile),
        HumanEngine::OnePick | HumanEngine::OnePickControl => {
            profile.levels.iter().any(|l| l.weights.is_none())
        }
        HumanEngine::New | HumanEngine::Aj => false,
    }
}

/// The lines of the Bot window. The one for all speeds together stands there only while it can
/// play: until a bot of one speed is made, and for a player who has 100 games but of no one speed.
fn bot_lines(saved: &Saved, counts: &Counts, engine: HumanEngine) -> Vec<BotLine> {
    let needed = human2::LAST_GAMES;
    let made = made_of(saved);
    let own_speed = SpeedBot::SPEEDS.iter().any(|b| made.contains(b));
    let own_soon = SpeedBot::SPEEDS
        .iter()
        .any(|b| counts.analysed.of(*b) >= needed);
    let has_mixed = saved.iter().any(|(b, _)| *b == SpeedBot::Mixed);
    let mixed =
        !own_speed && (has_mixed || (!own_soon && counts.analysed.of(SpeedBot::Mixed) >= needed));
    SpeedBot::ALL
        .into_iter()
        .filter(|b| *b != SpeedBot::Mixed || mixed)
        .map(|bot| {
            let state = match saved.iter().find(|(b, _)| *b == bot) {
                None => Made::No,
                Some((_, Err(_))) => Made::Damaged,
                Some((_, Ok(p))) => Made::Yes {
                    outdated: p.outdated() || lacks(p, engine),
                    // with enough games of one speed, that bot is the one to make
                    newer: if bot == SpeedBot::Mixed && own_soon {
                        0
                    } else {
                        counts.newer(bot, &p.built)
                    },
                    day: p.built.clone(),
                },
            };
            let plays = who_plays(
                Some(bot).filter(|b| *b != SpeedBot::Mixed),
                counts.most(),
                &made,
            );
            let line = speeds::line(bot, &state, counts.analysed.of(bot), needed, plays);
            BotLine {
                speed: bot.as_str().to_owned(),
                name: line.name.to_owned(),
                ready: line.ready,
                text: line.text,
                instead: line.instead,
                button: line.button.map(str::to_owned),
            }
        })
        .collect()
}

/// Who plays each speed and a game without a clock, for the line under the picked clock.
fn clock_plays(made: &[SpeedBot], counts: &Counts) -> Vec<ClockPlays> {
    SpeedBot::SPEEDS
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|wanted| ClockPlays {
            speed: wanted.map_or("none", SpeedBot::as_str).to_owned(),
            text: speeds::before_start(
                wanted,
                who_plays(wanted, counts.most(), made),
                counts,
                human2::LAST_GAMES,
            ),
        })
        .collect()
}

impl AppState {
    /// The engine that plays Easy, Mid and Best in a new game: the one kept in Settings, Natural until
    /// the other is chosen (Step 10bp).
    pub(crate) fn chosen_engine(&self) -> Result<HumanEngine, ApiError> {
        if let Some(engine) = *self.played_as() {
            return Ok(engine);
        }
        let settings = self.get_settings()?;
        Ok(HumanEngine::from_text(&settings.human_engine)
            .unwrap_or(HumanEngine::OnePickHabitsPlain))
    }

    /// Plays Easy, Mid and Best with `engine` from now on: no screen offers this (Step 10as part 5),
    /// the tests of the engines that are kept use it.
    pub fn play_as(&self, engine: HumanEngine) {
        *self.played_as() = Some(engine);
    }

    fn played_as(&self) -> std::sync::MutexGuard<'_, Option<HumanEngine>> {
        self.played_as
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Step 10aj's profile: the player's own when they have made one, else the one that ships. A
    /// saved profile that cannot be read is not an error here: the Play screen, which holds the
    /// Remake button, and every game still work, with the profile that ships, and `damaged` says
    /// why so the screen can ask for a Remake.
    pub(crate) async fn human_profile(&self) -> Result<Chosen<Profile>, ApiError> {
        let saved = self
            .store
            .human_profile(&local())
            .await
            .map_err(store_failed)?;
        Chosen::of(saved.map(|f| Profile::parse(&f)), human::default_profile())
    }

    /// The second engine's profile a game plays from: that of its bot when it is there and reads,
    /// else the one that ships.
    pub(crate) async fn bot_profile(&self, bot: GameBot) -> Result<Profile2, ApiError> {
        let saved = match bot.saved() {
            Some(which) => self
                .store
                .human2_profile(&local(), which)
                .await
                .map_err(store_failed)?,
            None => None,
        };
        let shipped = human2::default_profile();
        Ok(Chosen::of(saved.map(|f| Profile2::parse(&f)), shipped)?.profile)
    }

    /// The player's saved bots of the second engine.
    async fn saved_bots(&self) -> Result<Saved, ApiError> {
        let mut saved = Vec::new();
        for bot in SpeedBot::ALL {
            let file = self
                .store
                .human2_profile(&local(), bot)
                .await
                .map_err(store_failed)?;
            saved.extend(file.map(|f| (bot, Profile2::parse(&f))));
        }
        Ok(saved)
    }

    async fn speed_counts(&self) -> Result<Counts, ApiError> {
        human2::count_speeds(&self.store, &local())
            .await
            .map_err(store_failed)
    }

    /// The bot a new game on `clock` (base and increment in seconds) starts with, for all of it.
    pub(crate) async fn bot_for(&self, clock: Option<(u32, u32)>) -> Result<GameBot, ApiError> {
        let made = made_of(&self.saved_bots().await?);
        let wanted = SpeedBot::of_clock(clock);
        // only a game without a clock asks what the player plays most
        let most = match wanted {
            None if !made.is_empty() => self.speed_counts().await?.most(),
            _ => None,
        };
        Ok(GameBot::new(who_plays(wanted, most, &made)))
    }

    /// Whether the levels of `engine` play from a profile of the player's own.
    pub(crate) async fn own_profile(&self, engine: HumanEngine) -> Result<bool, ApiError> {
        Ok(if engine.second() {
            !made_of(&self.saved_bots().await?).is_empty()
        } else {
            self.human_profile().await?.own
        })
    }

    /// Puts `text` in the place of the saved 10aj profile as it is (tests: a file that is damaged).
    pub async fn keep_profile_text(&self, text: &str) -> Result<(), ApiError> {
        self.store
            .save_human_profile(&local(), text)
            .await
            .map_err(store_failed)
    }

    /// Keeps `profile` as the player's own 10aj profile (a Remake does this itself; tests use it).
    pub async fn save_profile(&self, profile: &Profile) -> Result<(), ApiError> {
        self.keep_profile_text(&profile.write()).await
    }

    /// Keeps `profile` as their bot of all speeds (tests; making a bot saves it itself).
    pub async fn save_second_profile(&self, profile: &Profile2) -> Result<(), ApiError> {
        self.save_bot(SpeedBot::Mixed, profile).await
    }

    /// Keeps `profile` as their bot `bot` (tests).
    pub async fn save_bot(&self, bot: SpeedBot, profile: &Profile2) -> Result<(), ApiError> {
        self.keep_bot_text(bot, &profile.write()).await
    }

    /// Puts `text` in the place of the profile of `bot` as it is (tests: a file that is damaged).
    pub async fn keep_bot_text(&self, bot: SpeedBot, text: &str) -> Result<(), ApiError> {
        self.store
            .save_human2_profile(&local(), bot, text)
            .await
            .map_err(store_failed)
    }

    /// Puts `game` in progress as it is (tests: a game left by an older version).
    pub async fn keep_live_game(&self, game: &coach_core::play::LiveGame) -> Result<(), ApiError> {
        self.persist_live(Some(game)).await
    }

    /// Whose games the levels of the chosen engine come from, and how a Remake stands.
    pub async fn human_status(&self) -> Result<HumanStatus, ApiError> {
        let engine = self.chosen_engine()?;
        if engine.second() {
            self.bots_status(engine).await
        } else {
            self.first_status().await
        }
    }

    /// The status of the engine of Step 10aj, which has one profile.
    async fn first_status(&self) -> Result<HumanStatus, ApiError> {
        // enough is all the screen asks: the count stops at what a profile needs
        let games = human::count_games(&self.store, &local(), LAST_GAMES)
            .await
            .map_err(store_failed)?;
        let found = self.human_profile().await?;
        let facts = Facts {
            own: found.own,
            outdated: found.profile.outdated(),
            damaged: found.damaged,
            built: found.profile.built,
            games,
            needed: LAST_GAMES,
        };
        Ok(HumanStatus {
            own: facts.own,
            bots: Vec::new(),
            plays: Vec::new(),
            note: note(&facts),
            games: u32::try_from(facts.games).unwrap_or(u32::MAX),
            needed: u32::try_from(facts.needed).unwrap_or(u32::MAX),
            outdated: facts.damaged.is_some() || facts.outdated,
            can_remake: facts.games >= facts.needed,
            remake: self.remake_view(),
        })
    }

    /// The status of the second engine: a line for each bot, and who plays each clock.
    async fn bots_status(&self, engine: HumanEngine) -> Result<HumanStatus, ApiError> {
        let counted = {
            let state = lock(&self.remake);
            state.counts.clone().filter(|_| state.running)
        };
        let counts = match counted {
            Some(counts) => counts,
            None => {
                let counts = self.speed_counts().await?;
                lock(&self.remake).counts = Some(counts.clone());
                counts
            }
        };
        let saved = self.saved_bots().await?;
        let made = made_of(&saved);
        let bots = bot_lines(&saved, &counts, engine);
        let shipped = human2::default_profile().map_err(|e| failed_profile(&e))?;
        let note = if engine.picker().is_some_and(Picker::has_band) {
            // the band of the bot of the speed played most
            let band = who_plays(None, counts.most(), &made)
                .and_then(|bot| saved.iter().find(|(b, _)| *b == bot))
                .and_then(|(_, p)| p.as_ref().ok())
                .filter(|p| pick1::has_habits(p))
                .unwrap_or(shipped)
                .band
                .clone()
                .unwrap_or_default();
            format!(
                "{} learned from Lichess players rated {band}.",
                engine.label()
            )
        } else {
            String::new()
        };
        let outdated = saved.iter().any(|(_, p)| match p {
            Ok(p) => p.outdated() || lacks(p, engine),
            Err(_) => true,
        });
        Ok(HumanStatus {
            own: !made.is_empty(),
            plays: clock_plays(&made, &counts),
            note,
            games: u32::try_from(counts.analysed.of(SpeedBot::Mixed)).unwrap_or(u32::MAX),
            needed: u32::try_from(human2::LAST_GAMES).unwrap_or(u32::MAX),
            outdated,
            can_remake: bots.iter().any(|b| b.button.is_some()),
            bots,
            remake: self.remake_view(),
        })
    }

    fn remake_view(&self) -> RemakeView {
        lock(&self.remake)
            .view
            .clone()
            .unwrap_or_else(|| RemakeView {
                speed: None,
                ..view("idle", Progress::default(), None, SpeedBot::Mixed)
            })
    }

    /// Claims the one Remake slot for `bot`, or says one is already running. The engine of Step
    /// 10aj has one profile, whatever `bot` says.
    pub fn begin_remake(&self, bot: SpeedBot) -> Result<RemakeGuard, ApiError> {
        let mut state = lock(&self.remake);
        if state.running {
            return Err(ApiError::new(
                "remake_running",
                "A bot is being made already. Wait until it is finished.",
            ));
        }
        state.running = true;
        state.view = Some(view("running", Progress::default(), None, bot));
        Ok(RemakeGuard(Arc::clone(&self.remake), bot))
    }

    /// Makes the bot of the guard again from the player's last analysed games of its speed,
    /// searching only positions that were never searched, and says how it went through
    /// `human_status`. Ends by letting the next Remake start.
    pub async fn remake_job(&self, guard: RemakeGuard) {
        let bot = guard.1;
        let jobs = coach_adapters::stockfish::pool_size_for_this_machine()
            .max(2)
            .saturating_sub(1);
        let state = Arc::clone(&self.remake);
        let on = move |p: Progress| lock(&state).view = Some(view("running", p, None, bot));
        let day = self.today().to_string();
        let made = match self.chosen_engine() {
            Ok(HumanEngine::Aj) => {
                human::remake(&self.store, &self.engine, &local(), jobs, &day, &on)
                    .await
                    .map(|m| (m.positions, m.searched, "Your profile".to_owned()))
                    .map_err(|e| failed(&e, bot))
            }
            Ok(_) => human2::remake(&self.store, &self.engine, &local(), bot, jobs, &day, &on)
                .await
                .map(|m| (m.positions, m.searched, format!("Your {}", bot.bot_name())))
                .map_err(|e| failed(&e, bot)),
            Err(e) => Err(e.message),
        };
        lock(&self.remake).view = Some(match made {
            Ok((positions, searched, what)) => view(
                "done",
                Progress {
                    total: positions,
                    done: positions,
                    searched,
                },
                Some(format!(
                    "{what} is made: {positions} positions, {searched} searched now."
                )),
                bot,
            ),
            Err(why) => view("failed", Progress::default(), Some(why), bot),
        });
        drop(guard);
    }
}
