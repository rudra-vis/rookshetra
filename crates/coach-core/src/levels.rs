//! The levels you can play against (Step 10ac, remade in Step 10aj): Easy, Mid and Best play
//! like the opponents in the player's own games (`human`), and above them are Stockfish's own
//! strength limits. Nothing here does I/O: a position goes in, a move comes out.
//!
//! The stored number of a level never changes meaning: 1 to 8 were our own levels, which are
//! gone and are only named ("Level 3 (old)"); 9 to 16 are Stockfish; 17 to 19 are Easy, Mid and
//! Best.

use crate::error::EngineError;
use crate::human::{self, Profile, Tier};
use crate::human2::{self, pick1::Picker};
use crate::model::{Fen, Limits, Strength};
use crate::ports::Engine;

/// Levels 1 to this were our own and are gone: only old games have them.
pub const OLD_LEVELS: u8 = 8;
/// The first of Stockfish's own levels.
pub const FIRST_STOCKFISH: u8 = 9;
/// The last of Stockfish's own levels.
pub const LAST_STOCKFISH: u8 = 16;
/// The stored numbers of Easy, Mid and Best.
pub const EASY: u8 = 17;
pub const MID: u8 = 18;
pub const BEST: u8 = 19;
/// The levels a new game can have, weakest first.
pub const OFFERED: [u8; 11] = [EASY, MID, BEST, 9, 10, 11, 12, 13, 14, 15, 16];
/// Search depth of Stockfish's levels (its own limit decides the rest).
pub const STOCKFISH_DEPTH: u8 = 12;
/// `UCI_Elo` of Levels 9 to 16.
pub const STOCKFISH_ELOS: [u16; 8] = [1320, 1500, 1700, 1900, 2100, 2400, 2700, 3190];

/// How the engine plays a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Like the opponents of one tier of the player's profile.
    Human(Tier),
    /// The engine's own best move at a limited strength.
    Stockfish { elo: u16, depth: u8 },
}

/// What a level does; `None` for an old level and for a number that is no level.
pub fn plan(level: u8) -> Option<Plan> {
    match level {
        FIRST_STOCKFISH..=LAST_STOCKFISH => STOCKFISH_ELOS
            .get(usize::from(level - FIRST_STOCKFISH))
            .map(|&elo| Plan::Stockfish {
                elo,
                depth: STOCKFISH_DEPTH,
            }),
        EASY => Some(Plan::Human(Tier::Easy)),
        MID => Some(Plan::Human(Tier::Mid)),
        BEST => Some(Plan::Human(Tier::Best)),
        _ => None,
    }
}

/// The name the screens show: "Easy", "Stockfish 1320", and "Level 3 (old)" for a game at one
/// of the levels that are gone.
pub fn label(level: u8) -> String {
    match plan(level) {
        Some(Plan::Human(tier)) => tier.label().to_owned(),
        Some(Plan::Stockfish { elo, .. }) => format!("Stockfish {elo}"),
        None if (1..=OLD_LEVELS).contains(&level) => format!("Level {level} (old)"),
        None => format!("Level {level}"),
    }
}

/// The line the level picker shows under a level's name. `own` says the profile is the player's
/// own (else the one that ships with the app); `engine` which human engine the lines are about.
pub fn about(level: u8, own: bool, engine: HumanEngine) -> String {
    let count = if engine.second() {
        human2::LAST_GAMES
    } else {
        human::LAST_GAMES
    };
    let games = if own {
        format!("your last {count} games")
    } else {
        format!("the {count} games the app ships with")
    };
    match plan(level) {
        Some(Plan::Human(tier)) => {
            let who = match tier {
                Tier::Easy => "weaker",
                Tier::Mid => "middle",
                Tier::Best => "stronger",
            };
            let whose = if own { "your " } else { "the " };
            format!("Plays like {whose}{who} opponents from {games}.")
        }
        Some(Plan::Stockfish { elo, .. }) => {
            format!("The engine held to about rating {elo}.")
        }
        None => "This level is no longer played.".to_owned(),
    }
}

/// A player's name as the screens show it: the coach of a game saved at a level that is gone
/// reads "Coach Level 3 (old)". The stored name is not changed.
pub fn shown_player(name: &str) -> String {
    let old = name
        .strip_prefix("Coach Level ")
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=OLD_LEVELS).contains(&n));
    if old {
        format!("{name} (old)")
    } else {
        name.to_owned()
    }
}

/// A game's level and what played it, "Mid · Natural"; `None` for a Stockfish level and
/// when nothing was stored.
pub fn played_with(level: u8, engine: Option<HumanEngine>) -> Option<String> {
    match plan(level) {
        Some(Plan::Human(_)) => engine.map(|e| format!("{} · {}", label(level), e.label())),
        _ => None,
    }
}

/// Which engine plays Easy, Mid and Best: the second one (Step 10as), the same with one of its
/// pickers in place of the roll, or Step 10aj's, kept beside them so they can be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HumanEngine {
    #[serde(rename = "new")]
    New,
    #[serde(rename = "one-pick")]
    OnePick,
    #[serde(rename = "one-pick-control")]
    OnePickControl,
    #[serde(rename = "one-pick-habits")]
    OnePickHabits,
    #[serde(rename = "one-pick-habits-plain")]
    OnePickHabitsPlain,
    #[serde(rename = "10aj")]
    Aj,
}

impl HumanEngine {
    /// All six. The Play menu offers the two kinds of One pick + habits, which the screens call Natural
    /// and Unpredictable; saved games and the test tools name every one. Until 2026-12-25 Unpredictable
    /// was One pick + control, and the games played with it still say so.
    pub const ALL: [HumanEngine; 6] = [
        HumanEngine::New,
        HumanEngine::OnePick,
        HumanEngine::OnePickControl,
        HumanEngine::OnePickHabits,
        HumanEngine::OnePickHabitsPlain,
        HumanEngine::Aj,
    ];

    /// The two the Play menu offers, the first the one that is marked until the other is chosen.
    pub const OFFERED: [HumanEngine; 2] =
        [HumanEngine::OnePickHabits, HumanEngine::OnePickHabitsPlain];

    /// The text kept in the settings and with a saved game.
    pub fn as_str(self) -> &'static str {
        match self {
            HumanEngine::New => "new",
            HumanEngine::OnePick => Picker::One.name(),
            HumanEngine::OnePickControl => Picker::Control.name(),
            HumanEngine::OnePickHabits => Picker::Habits.name(),
            HumanEngine::OnePickHabitsPlain => Picker::HabitsPlain.name(),
            HumanEngine::Aj => "10aj",
        }
    }

    pub fn from_text(text: &str) -> Option<HumanEngine> {
        HumanEngine::ALL.into_iter().find(|e| e.as_str() == text)
    }

    /// The name the screens show.
    pub fn label(self) -> &'static str {
        match self {
            HumanEngine::New => "New",
            HumanEngine::OnePick => "One pick",
            HumanEngine::OnePickControl | HumanEngine::OnePickHabitsPlain => "Unpredictable",
            HumanEngine::OnePickHabits => "Natural",
            HumanEngine::Aj => "10aj",
        }
    }

    /// The picker that chooses its moves; `None` for the engine that rolls and for 10aj.
    pub fn picker(self) -> Option<Picker> {
        match self {
            HumanEngine::OnePick => Some(Picker::One),
            HumanEngine::OnePickControl => Some(Picker::Control),
            HumanEngine::OnePickHabits => Some(Picker::Habits),
            HumanEngine::OnePickHabitsPlain => Some(Picker::HabitsPlain),
            HumanEngine::New | HumanEngine::Aj => None,
        }
    }

    /// Whether it plays from the second engine's profile: New and both pickers.
    pub fn second(self) -> bool {
        self != HumanEngine::Aj
    }
}

/// A small seeded generator (SplitMix64), because the workspace has no `rand` crate and this crate
/// stays pure. The desktop seeds it from the clock; tests use fixed seeds.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 (included) to 1 (not included).
    pub fn next_f64(&mut self) -> f64 {
        let top = u32::try_from(self.next_u64() >> 32).unwrap_or(0);
        f64::from(top) / 4_294_967_296.0
    }

    /// A number from 0 to `n - 1`; 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize {
        let n = u64::try_from(n).unwrap_or(u64::MAX).max(1);
        usize::try_from(self.next_u64() % n).unwrap_or(0)
    }
}

/// The move a level plays in a game: the last of `positions`, which `moves` lead to from the
/// first. Easy, Mid and Best search every legal move and roll on `profile` (`use_book` is false
/// while a book line is practised); Stockfish's levels take its best move at their Elo limit,
/// told the moves once a position has repeated (Step 10am). `Ok(None)` when the level is not
/// played or the position has no legal move.
pub async fn play_move_after<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
    level: u8,
    profile: &Profile,
    use_book: bool,
    rng: &mut SplitMix64,
) -> Result<Option<String>, EngineError> {
    let Some(fen) = positions.last() else {
        return Ok(None);
    };
    match plan(level) {
        None => Ok(None),
        Some(Plan::Human(tier)) => Ok(human::play(
            engine, positions, moves, profile, tier, use_book, rng,
        )
        .await?
        .map(|pick| pick.uci)),
        Some(Plan::Stockfish { elo, depth }) => {
            if fen.legal_ucis().is_empty() {
                return Ok(None);
            }
            let limits = Limits {
                depth,
                multipv: 1,
                strength: Strength::elo(elo),
                nodes: None,
            };
            let analysis = crate::history::search(engine, positions, moves, limits).await?;
            Ok(analysis.lines.first().and_then(|l| l.pv.first().cloned()))
        }
    }
}

/// How a game against the engine ended, for the suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Outcome {
    Win,
    Draw,
    Loss,
}

impl Outcome {
    /// The text stored in `endgame_attempts.result`.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Win => "win",
            Outcome::Draw => "draw",
            Outcome::Loss => "loss",
        }
    }

    pub fn from_text(text: &str) -> Option<Outcome> {
        [Outcome::Win, Outcome::Draw, Outcome::Loss]
            .into_iter()
            .find(|o| o.as_str() == text)
    }
}

/// The four opponents of the Play menu (Step 10ax): Easy, Mid, Best, and Stockfish with all its
/// strengths together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Opponent {
    Easy,
    Mid,
    Best,
    Stockfish,
}

/// The opponent a stored level belongs to; `None` for the old levels 1 to 8 and for a number that
/// is no level: those games count in no score (they stay under Games, Engine games).
pub fn opponent_of(level: u8) -> Option<Opponent> {
    match level {
        EASY => Some(Opponent::Easy),
        MID => Some(Opponent::Mid),
        BEST => Some(Opponent::Best),
        FIRST_STOCKFISH..=LAST_STOCKFISH => Some(Opponent::Stockfish),
        _ => None,
    }
}

/// The latest game against an opponent: how it ended, the level it was at (Stockfish names its
/// rating) and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LastGame {
    pub outcome: Outcome,
    pub level: u8,
    pub played_at: i64,
}

/// What he has scored against one opponent, over every finished game of his.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OpponentRecord {
    pub opponent: Opponent,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    pub last: Option<LastGame>,
}

/// The score against each of the four opponents, in the order of the menu. `games` may come in
/// any order: the last game is the one played latest.
pub fn records(games: &[crate::play::EngineResult]) -> Vec<OpponentRecord> {
    [
        Opponent::Easy,
        Opponent::Mid,
        Opponent::Best,
        Opponent::Stockfish,
    ]
    .into_iter()
    .map(|opponent| {
        let mut record = OpponentRecord {
            opponent,
            won: 0,
            drawn: 0,
            lost: 0,
            last: None,
        };
        for game in games
            .iter()
            .filter(|g| opponent_of(g.level) == Some(opponent))
        {
            let outcome = game.outcome();
            match outcome {
                Outcome::Win => record.won += 1,
                Outcome::Draw => record.drawn += 1,
                Outcome::Loss => record.lost += 1,
            }
            // a later game replaces the last one; on a tie the one seen first stays
            if record.last.is_none_or(|l| game.played_at > l.played_at) {
                record.last = Some(LastGame {
                    outcome,
                    level: game.level,
                    played_at: game.played_at,
                });
            }
        }
        record
    })
    .collect()
}

/// A level's place in the picker, weakest first.
fn place(level: u8) -> Option<usize> {
    OFFERED.iter().position(|&l| l == level)
}

/// The level after this one in the picker; the last one stays. `None` for a level that is not
/// offered.
pub fn next_level(level: u8) -> Option<u8> {
    let at = place(level)?;
    OFFERED.get(at + 1).or(OFFERED.get(at)).copied()
}

/// The level to suggest. `recent` are the games against the engine, newest first, as
/// (level, outcome). It is Mid, which plays like the player's usual opponents; with the shipped
/// profile (`own` false) and a rating the Stockfish levels reach, the nearest of those. Three
/// wins in a row at one level suggest the next one up.
pub fn suggest_level(rating: Option<u16>, own: bool, recent: &[(u8, Outcome)]) -> u8 {
    let base = match rating {
        Some(r) if !own && r >= STOCKFISH_ELOS.first().copied().unwrap_or(u16::MAX) => {
            nearest_stockfish_level(r)
        }
        _ => MID,
    };
    // the suggestion only goes up from the base, never down
    [Some(base), three_wins_level(recent).and_then(next_level)]
        .into_iter()
        .flatten()
        .max_by_key(|level| place(*level))
        .unwrap_or(base)
}

/// The level of the last three games when he won all three at that one level (`recent` is newest
/// first); `None` otherwise. The new-game panel offers the next level then.
pub fn three_wins_level(recent: &[(u8, Outcome)]) -> Option<u8> {
    match recent {
        [(a, Outcome::Win), (b, Outcome::Win), (c, Outcome::Win), ..] if a == b && b == c => {
            Some(*a)
        }
        _ => None,
    }
}

/// The Stockfish level (9 to 16) whose Elo is nearest to `rating`.
fn nearest_stockfish_level(rating: u16) -> u8 {
    // on a tie the first, lower level wins: `min_by_key` keeps the first smallest
    let index = STOCKFISH_ELOS
        .iter()
        .enumerate()
        .min_by_key(|(_, elo)| elo.abs_diff(rating))
        .map_or(0, |(i, _)| i);
    FIRST_STOCKFISH + u8::try_from(index).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(level: u8, outcome: Outcome, played_at: i64) -> crate::play::EngineResult {
        use crate::model::{Color, GameResult};
        let (my_color, result) = match outcome {
            Outcome::Win => (Color::White, GameResult::WhiteWins),
            Outcome::Loss => (Color::White, GameResult::BlackWins),
            Outcome::Draw => (Color::Black, GameResult::Draw),
        };
        crate::play::EngineResult {
            level,
            my_color,
            result,
            played_at,
        }
    }

    #[test]
    fn opponent_of_groups_the_levels_of_the_menu() {
        assert_eq!(opponent_of(EASY), Some(Opponent::Easy));
        assert_eq!(opponent_of(MID), Some(Opponent::Mid));
        assert_eq!(opponent_of(BEST), Some(Opponent::Best));
        for level in FIRST_STOCKFISH..=LAST_STOCKFISH {
            assert_eq!(opponent_of(level), Some(Opponent::Stockfish));
        }
        // the old levels 1 to 8 and numbers that are no level count nowhere
        for level in [0, 1, OLD_LEVELS, 20, 255] {
            assert_eq!(opponent_of(level), None, "level {level}");
        }
    }

    #[test]
    fn records_count_each_opponent_and_name_the_last_game() {
        // newest first, as the store gives them
        let games = [
            result(MID, Outcome::Loss, 900),
            result(MID, Outcome::Win, 800),
            result(13, Outcome::Draw, 700),
            result(MID, Outcome::Win, 600),
            result(3, Outcome::Win, 500),
        ];
        let list = records(&games);
        assert_eq!(
            list.iter().map(|r| r.opponent).collect::<Vec<_>>(),
            vec![
                Opponent::Easy,
                Opponent::Mid,
                Opponent::Best,
                Opponent::Stockfish
            ]
        );
        assert_eq!(
            (list[0].won, list[0].drawn, list[0].lost, list[0].last),
            (0, 0, 0, None)
        );
        assert_eq!((list[1].won, list[1].drawn, list[1].lost), (2, 0, 1));
        assert_eq!(
            list[1].last,
            Some(LastGame {
                outcome: Outcome::Loss,
                level: MID,
                played_at: 900
            })
        );
        assert_eq!((list[3].won, list[3].drawn, list[3].lost), (0, 1, 0));
        // the last Stockfish game names the level it was played at
        assert_eq!(
            list[3].last,
            Some(LastGame {
                outcome: Outcome::Draw,
                level: 13,
                played_at: 700
            })
        );
    }

    #[test]
    fn the_last_game_is_the_latest_played_even_when_the_list_is_not_in_order() {
        let games = [
            result(BEST, Outcome::Win, 100),
            result(BEST, Outcome::Loss, 300),
            result(BEST, Outcome::Draw, 200),
        ];
        let list = records(&games);
        assert_eq!(list[2].last.map(|l| l.played_at), Some(300));
        assert_eq!((list[2].won, list[2].drawn, list[2].lost), (1, 1, 1));
    }

    // Step 10bb part 2 (a missed mutant): on a tie in time the game seen first stays the last one
    #[test]
    fn two_games_at_the_same_moment_leave_the_first_as_the_last() {
        // two Stockfish levels, one opponent
        let (a, b) = (FIRST_STOCKFISH, FIRST_STOCKFISH + 1);
        let games = [result(a, Outcome::Win, 500), result(b, Outcome::Loss, 500)];
        let last = |g: &[crate::play::EngineResult]| {
            records(g)
                .into_iter()
                .find(|r| r.opponent == Opponent::Stockfish)
                .and_then(|r| r.last)
                .map(|l| l.level)
        };
        assert_eq!(last(&games), Some(a));
        assert_eq!(last(&[games[1], games[0]]), Some(b));
    }

    #[test]
    fn no_games_gives_four_empty_records() {
        let list = records(&[]);
        assert_eq!(list.len(), 4);
        assert!(
            list.iter()
                .all(|r| r.won + r.drawn + r.lost == 0 && r.last.is_none())
        );
    }

    #[test]
    fn s10aj_22_the_levels_are_easy_mid_best_and_stockfish_and_own_levels_are_gone() {
        assert_eq!(plan(0), None);
        assert_eq!(plan(20), None);
        for old in 1..=OLD_LEVELS {
            assert_eq!(plan(old), None, "{old}");
            assert!(!OFFERED.contains(&old));
        }
        assert_eq!(
            plan(9),
            Some(Plan::Stockfish {
                elo: 1320,
                depth: 12
            })
        );
        assert_eq!(
            plan(16),
            Some(Plan::Stockfish {
                elo: 3190,
                depth: 12
            })
        );
        let names: Vec<String> = OFFERED.into_iter().map(label).collect();
        assert_eq!(
            names,
            [
                "Easy",
                "Mid",
                "Best",
                "Stockfish 1320",
                "Stockfish 1500",
                "Stockfish 1700",
                "Stockfish 1900",
                "Stockfish 2100",
                "Stockfish 2400",
                "Stockfish 2700",
                "Stockfish 3190"
            ]
        );
        assert!(OFFERED.into_iter().all(|l| plan(l).is_some()));
    }

    #[test]
    fn s10as_51_the_two_pickers_are_engines_with_their_own_names() {
        let kept: Vec<(&str, &str)> = HumanEngine::ALL
            .into_iter()
            .map(|e| (e.as_str(), e.label()))
            .collect();
        assert_eq!(
            kept,
            [
                ("new", "New"),
                ("one-pick", "One pick"),
                ("one-pick-control", "Unpredictable"),
                ("one-pick-habits", "Natural"),
                ("one-pick-habits-plain", "Unpredictable"),
                ("10aj", "10aj"),
            ]
        );
        for engine in HumanEngine::ALL {
            assert_eq!(HumanEngine::from_text(engine.as_str()), Some(engine));
            let said = serde_json::to_string(&engine).unwrap();
            assert_eq!(said, format!("\"{}\"", engine.as_str()));
        }
        assert_eq!(HumanEngine::New.picker(), None);
        assert_eq!(HumanEngine::Aj.picker(), None);
        assert_eq!(HumanEngine::OnePick.picker(), Some(Picker::One));
        assert_eq!(HumanEngine::OnePickControl.picker(), Some(Picker::Control));
        assert_eq!(HumanEngine::OnePickHabits.picker(), Some(Picker::Habits));
        assert_eq!(
            HumanEngine::OnePickHabitsPlain.picker(),
            Some(Picker::HabitsPlain)
        );
        assert_eq!(
            HumanEngine::OFFERED,
            [HumanEngine::OnePickHabits, HumanEngine::OnePickHabitsPlain]
        );
        assert_eq!(
            about(EASY, true, HumanEngine::OnePick),
            about(EASY, true, HumanEngine::New)
        );
    }

    #[test]
    fn s10as_51_a_game_is_named_by_its_level_and_what_played_it() {
        assert_eq!(
            played_with(MID, Some(HumanEngine::OnePickControl)).as_deref(),
            Some("Mid · Unpredictable")
        );
        assert_eq!(
            played_with(MID, Some(HumanEngine::OnePickHabitsPlain)).as_deref(),
            Some("Mid · Unpredictable")
        );
        assert_eq!(
            played_with(EASY, Some(HumanEngine::Aj)).as_deref(),
            Some("Easy · 10aj")
        );
        // nothing stored, or a Stockfish level: nothing to show
        assert_eq!(played_with(MID, None), None);
        assert_eq!(played_with(9, Some(HumanEngine::OnePick)), None);
    }

    #[test]
    fn s10as_13_the_picker_names_the_games_the_engine_counts() {
        assert_eq!(
            about(EASY, true, HumanEngine::New),
            "Plays like your weaker opponents from your last 100 games."
        );
        assert_eq!(
            about(BEST, false, HumanEngine::New),
            "Plays like the stronger opponents from the 100 games the app ships with."
        );
        assert_eq!(
            about(9, true, HumanEngine::New),
            about(9, true, HumanEngine::Aj)
        );
    }

    #[test]
    fn s10aj_25_every_level_has_one_plain_line_that_says_what_it_is() {
        assert_eq!(
            about(EASY, true, HumanEngine::Aj),
            "Plays like your weaker opponents from your last 50 games."
        );
        assert_eq!(
            about(MID, true, HumanEngine::Aj),
            "Plays like your middle opponents from your last 50 games."
        );
        assert_eq!(
            about(BEST, false, HumanEngine::Aj),
            "Plays like the stronger opponents from the 50 games the app ships with."
        );
        assert_eq!(
            about(11, true, HumanEngine::Aj),
            "The engine held to about rating 1700."
        );
        assert_eq!(
            about(3, true, HumanEngine::Aj),
            "This level is no longer played."
        );
    }

    #[test]
    fn s10aj_23_old_levels_keep_their_old_label_and_stored_names_are_only_shown_so() {
        assert_eq!(label(3), "Level 3 (old)");
        assert_eq!(label(8), "Level 8 (old)");
        assert_eq!(label(0), "Level 0");
        assert_eq!(shown_player("Coach Level 3"), "Coach Level 3 (old)");
        // Stockfish's old games, new names and people are shown as they are stored
        for name in [
            "Coach Level 9 (Stockfish 1320)",
            "Coach Level 3 (old)",
            "Coach Easy",
            "Coach Level 0",
            "You",
            "Level 3",
        ] {
            assert_eq!(shown_player(name), name);
        }
    }

    #[test]
    fn s10ac_3_the_generator_is_seeded_and_stays_in_range() {
        let (mut a, mut b) = (SplitMix64::new(7), SplitMix64::new(7));
        let xs: Vec<u64> = (0..5).map(|_| a.next_u64()).collect();
        assert_eq!(xs, (0..5).map(|_| b.next_u64()).collect::<Vec<_>>());
        // SplitMix64's published first output for seed 0
        assert_eq!(SplitMix64::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
        let mut r = SplitMix64::new(1);
        for _ in 0..1000 {
            let f = r.next_f64();
            assert!((0.0..1.0).contains(&f));
            assert!(r.below(5) < 5);
        }
        assert_eq!(r.below(0), 0);
    }

    #[test]
    fn s10aj_24_the_suggestion_is_mid_or_a_stockfish_level_then_follows_three_wins() {
        use Outcome::{Draw, Loss, Win};
        // his own profile: Mid whatever the rating, since its opponents are the player's own
        for rating in [None, Some(150), Some(2600)] {
            assert_eq!(suggest_level(rating, true, &[]), MID, "{rating:?}");
        }
        // the shipped profile: Mid below Stockfish's lowest level, else the nearest of its levels
        assert_eq!(suggest_level(None, false, &[]), MID);
        assert_eq!(suggest_level(Some(1319), false, &[]), MID);
        assert_eq!(suggest_level(Some(1320), false, &[]), 9);
        assert_eq!(suggest_level(Some(1590), false, &[]), 10);
        assert_eq!(suggest_level(Some(3000), false, &[]), 16);
        let won = |level| [(level, Win), (level, Win), (level, Win)];
        assert_eq!(suggest_level(None, true, &won(MID)), BEST);
        assert_eq!(suggest_level(None, true, &won(BEST)), 9);
        assert_eq!(suggest_level(None, true, &won(12)), 13);
        assert_eq!(suggest_level(None, true, &won(16)), 16);
        // three wins below the base, at an old level, or not three in a row change nothing
        assert_eq!(suggest_level(None, true, &won(EASY)), MID);
        assert_eq!(suggest_level(None, true, &won(3)), MID);
        // and below a Stockfish base too: three wins over Easy or Mid do not take it down
        assert_eq!(suggest_level(Some(3000), false, &won(EASY)), 16);
        assert_eq!(suggest_level(Some(3000), false, &won(MID)), 16);
        assert_eq!(suggest_level(Some(1320), false, &won(BEST)), 9);
        assert_eq!(suggest_level(Some(1320), false, &won(9)), 10);
        assert_eq!(suggest_level(None, true, &won(BEST)[..2]), MID);
        assert_eq!(
            suggest_level(None, true, &[(BEST, Win), (BEST, Draw), (BEST, Win)]),
            MID
        );
        assert_eq!(
            suggest_level(None, true, &[(BEST, Loss), (BEST, Win), (BEST, Win)]),
            MID
        );
        assert_eq!(next_level(EASY), Some(MID));
        assert_eq!(next_level(16), Some(16));
        assert_eq!(next_level(5), None);
        assert_eq!(three_wins_level(&won(BEST)), Some(BEST));
    }
}
