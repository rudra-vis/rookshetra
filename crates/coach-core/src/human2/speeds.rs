//! A bot for each time control (Step 10bh): which profile plays a game, by the game's own clock.
//! The words the screens show for it are here too, so the desktop and the web say the same.

use crate::dates::day_text;
use crate::details::Speed;
use crate::model::TimeControl;
use serde::{Deserialize, Serialize};
use time::{Date, Month};

/// Whose games a profile of the second engine is made from: those of one speed, or of all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeedBot {
    Bullet,
    Blitz,
    Rapid,
    Classical,
    /// The newest games of every speed together: the only one there was before Step 10bh.
    Mixed,
}

impl SpeedBot {
    /// The four with a speed of their own.
    pub const SPEEDS: [SpeedBot; 4] = [
        SpeedBot::Bullet,
        SpeedBot::Blitz,
        SpeedBot::Rapid,
        SpeedBot::Classical,
    ];
    pub const ALL: [SpeedBot; 5] = [
        SpeedBot::Bullet,
        SpeedBot::Blitz,
        SpeedBot::Rapid,
        SpeedBot::Classical,
        SpeedBot::Mixed,
    ];

    /// What the database and the screens' calls name it.
    pub fn as_str(self) -> &'static str {
        match self {
            SpeedBot::Bullet => "bullet",
            SpeedBot::Blitz => "blitz",
            SpeedBot::Rapid => "rapid",
            SpeedBot::Classical => "classical",
            SpeedBot::Mixed => "mixed",
        }
    }

    pub fn from_text(text: &str) -> Option<SpeedBot> {
        SpeedBot::ALL.into_iter().find(|b| b.as_str() == text)
    }

    /// "Rapid", as a line of the Bot window starts.
    pub fn label(self) -> &'static str {
        match self {
            SpeedBot::Bullet => "Bullet",
            SpeedBot::Blitz => "Blitz",
            SpeedBot::Rapid => "Rapid",
            SpeedBot::Classical => "Classical",
            SpeedBot::Mixed => "All speeds",
        }
    }

    /// "Rapid bot", as it is called while it plays.
    pub fn bot_name(self) -> String {
        match self {
            SpeedBot::Mixed => "all-speeds bot".to_owned(),
            own => format!("{} bot", own.label()),
        }
    }

    /// The bot of a speed; `None` for a game without a clock, by post or of an unknown speed.
    pub fn of_speed(speed: Speed) -> Option<SpeedBot> {
        match speed {
            Speed::Bullet => Some(SpeedBot::Bullet),
            Speed::Blitz => Some(SpeedBot::Blitz),
            Speed::Rapid => Some(SpeedBot::Rapid),
            Speed::Classical => Some(SpeedBot::Classical),
            Speed::Daily | Speed::Unlimited | Speed::Unknown => None,
        }
    }

    /// The bot of a clock, base and increment in seconds (`Speed::of`); `None` without one.
    pub fn of_clock(clock: Option<(u32, u32)>) -> Option<SpeedBot> {
        let (base_secs, increment_secs) = clock?;
        SpeedBot::of_speed(Speed::of(TimeControl::Clock {
            base_secs,
            increment_secs,
        }))
    }

    /// Whether a game played at `clock` is one of those this bot is made from.
    pub fn takes(self, clock: Option<(u32, u32)>) -> bool {
        self == SpeedBot::Mixed || SpeedBot::of_clock(clock) == Some(self)
    }

    /// This speed, then the others from the closest on.
    fn closest(self) -> [SpeedBot; 4] {
        use SpeedBot::{Blitz, Bullet, Classical, Rapid};
        match self {
            Bullet => [Bullet, Blitz, Rapid, Classical],
            Blitz => [Blitz, Rapid, Bullet, Classical],
            Rapid | SpeedBot::Mixed => [Rapid, Classical, Blitz, Bullet],
            Classical => [Classical, Rapid, Blitz, Bullet],
        }
    }
}

/// The bot that plays a game of speed `wanted` (`None`: no clock, the speed the player has `most`
/// games of) out of those that are `made`: its own, else the closest speed's, else the mixed one.
/// `None`: the profile that ships with the app.
pub fn who_plays(
    wanted: Option<SpeedBot>,
    most: Option<SpeedBot>,
    made: &[SpeedBot],
) -> Option<SpeedBot> {
    wanted
        .or(most)
        .into_iter()
        .flat_map(SpeedBot::closest)
        .chain([SpeedBot::Mixed])
        .find(|bot| made.contains(bot))
}

/// The bot a game started with, kept with the game for all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameBot {
    /// A game from before Step 10bh: the mixed one if there is one, else the shipped.
    #[default]
    Before,
    /// The profile that ships with the app.
    Shipped,
    Own(SpeedBot),
}

impl GameBot {
    pub fn new(plays: Option<SpeedBot>) -> GameBot {
        plays.map_or(GameBot::Shipped, GameBot::Own)
    }

    /// The saved profile it plays from, if any.
    pub fn saved(self) -> Option<SpeedBot> {
        match self {
            GameBot::Before => Some(SpeedBot::Mixed),
            GameBot::Shipped => None,
            GameBot::Own(bot) => Some(bot),
        }
    }
}

/// A number for each bot, by `SpeedBot::ALL` (the last: games of every speed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PerBot([usize; 5]);

impl PerBot {
    pub fn of(&self, bot: SpeedBot) -> usize {
        SpeedBot::ALL
            .into_iter()
            .zip(self.0)
            .find(|(b, _)| *b == bot)
            .map_or(0, |(_, n)| n)
    }

    /// Counts one game played at `clock` for every bot that takes it.
    pub fn add(&mut self, clock: Option<(u32, u32)>) {
        for (bot, n) in SpeedBot::ALL.into_iter().zip(&mut self.0) {
            *n += usize::from(bot.takes(clock));
        }
    }

    /// Holds every number at `limit` at most.
    pub fn cap(&mut self, limit: usize) {
        for n in &mut self.0 {
            *n = (*n).min(limit);
        }
    }
}

/// The player's own games for each bot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counts {
    /// Those a profile counts, no further than it needs.
    pub analysed: PerBot,
    /// All of them.
    pub own: PerBot,
    /// The clock and the day ("2026-12-23") of each of them.
    pub played: Vec<(Option<(u32, u32)>, String)>,
}

impl Counts {
    /// The speed with the most games; of two with as many, the slower. `None` without any.
    pub fn most(&self) -> Option<SpeedBot> {
        SpeedBot::SPEEDS
            .into_iter()
            .filter(|b| self.own.of(*b) > 0)
            .max_by_key(|b| self.own.of(*b))
    }

    /// How many games of a bot were played after the day it was made.
    pub fn newer(&self, bot: SpeedBot, day: &str) -> usize {
        self.played
            .iter()
            .filter(|(clock, played)| bot.takes(*clock) && played.as_str() > day)
            .count()
    }
}

// ---- the words ----

/// Whether a bot is made, for its line in the Bot window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    No,
    /// The saved file cannot be read.
    Damaged,
    Yes {
        /// The day it was made, "2026-12-23".
        day: String,
        /// The grading changed since, or it lacks what the chosen bot plays with.
        outdated: bool,
        /// Games of its speed played since.
        newer: usize,
    },
}

/// A bot's line in the Bot window (Step 10bp: in parts, so the window can set them in columns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: &'static str,
    /// It is made and plays its own speed.
    pub ready: bool,
    /// What it is made from, or how far it is from being made.
    pub text: String,
    /// Who plays this speed while it is not ready.
    pub instead: Option<String>,
    pub button: Option<&'static str>,
}

/// "23 Dec 2026"; a day that is not one is shown as it is.
fn day_words(day: &str) -> String {
    let mut parts = day.split('-').map(str::parse::<i32>);
    let date = match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(year)), Some(Ok(month)), Some(Ok(d))) => u8::try_from(month)
            .ok()
            .and_then(|m| Month::try_from(m).ok())
            .zip(u8::try_from(d).ok())
            .and_then(|(m, d)| Date::from_calendar_date(year, m, d).ok()),
        _ => None,
    };
    date.map_or_else(|| day.to_owned(), day_text)
}

/// "your Rapid bot", or the one that ships.
fn whose(plays: Option<SpeedBot>) -> String {
    plays.map_or_else(
        || "the bot that comes with the app".to_owned(),
        |bot| format!("your {}", bot.bot_name()),
    )
}

/// "Rapid bot plays instead".
fn stands_in(plays: Option<SpeedBot>) -> String {
    match plays {
        None => "The app's bot plays instead".to_owned(),
        Some(SpeedBot::Mixed) => "All-speeds bot plays instead".to_owned(),
        Some(bot) => format!("{} plays instead", bot.bot_name()),
    }
}

/// `games`: the analysed games of its speed; `plays`: who plays that speed now; `needed`: what a
/// bot is made from.
pub fn line(
    bot: SpeedBot,
    made: &Made,
    games: usize,
    needed: usize,
    plays: Option<SpeedBot>,
) -> Line {
    let name = bot.label();
    let enough = games >= needed;
    let again = enough.then_some("Make again");
    let missing = |text: String, button| Line {
        name,
        ready: false,
        text,
        instead: Some(stands_in(plays)),
        button,
    };
    match made {
        Made::Yes {
            day,
            outdated,
            newer,
        } => {
            let mut text = format!("From your last {needed} games, {}", day_words(day));
            if *outdated && enough {
                text.push_str(". The app changed since, so make it again.");
            } else if *outdated {
                text.push_str(". The app changed since; it still plays.");
            } else if *newer > 0 {
                let games = if *newer == 1 { "game" } else { "games" };
                text.push_str(&format!(". {newer} newer {games} since."));
            }
            Line {
                name,
                ready: true,
                text,
                instead: None,
                button: again.filter(|_| *outdated || *newer > 0),
            }
        }
        Made::Damaged => missing("Its file cannot be read".to_owned(), again),
        Made::No if enough => missing("You have enough games".to_owned(), Some("Make it")),
        Made::No => missing(format!("{games} of {needed} games"), None),
    }
}

/// What the Play page says under the picked clock: who plays it, and why when it is not that
/// speed's own bot. `wanted` is `None` for a game without a clock.
pub fn before_start(
    wanted: Option<SpeedBot>,
    plays: Option<SpeedBot>,
    counts: &Counts,
    needed: usize,
) -> String {
    let who = whose(plays);
    let most = counts.most();
    let Some(speed) = wanted.or(most) else {
        return format!("Plays {who}.");
    };
    let small = speed.as_str();
    if plays == Some(speed) {
        return if wanted.is_none() {
            format!("Plays {who}: most of your games are {small}.")
        } else {
            format!("Plays {who}.")
        };
    }
    let games = counts.analysed.of(speed);
    if games >= needed {
        format!("Plays {who}: your {} is not made yet.", speed.bot_name())
    } else {
        format!("Plays {who}: only {games} of {needed} {small} games so far.")
    }
}
