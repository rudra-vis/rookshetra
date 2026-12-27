//! What a game card shows: each side's accuracy and a count per grade, stored once when a game's
//! analysis finishes so a page of cards is one read (`docs/games.md`, Step 10g).
//!
//! One function, `stats_of`, makes the numbers. The analysis, the store backfill and the review's
//! accuracy all go through the same grading call, so a card and its review cannot disagree.

use crate::details::GameDetails;
use crate::grades::{GradedMove, accuracies, grade_counts, grade_game_with};
use crate::model::{
    ANALYSIS_VERSION, Color, Eval, Fen, GameId, GameResult, PlyEval, SourceName, StoredGame,
    TimeControl,
};
use crate::movefacts::{FACTS_VERSION, MoveFacts, facts_of};
use crate::winchance::GradeThresholds;
use time::OffsetDateTime;

/// Bumped whenever grading or accuracy changes meaning (2: Grades v2, Step 10x; 3: the "has a"
/// masks of Step 10ab; 4: a capture that promotes counts the new queen, B-120). Stats saved under an older number are
/// stale: the store lists them again and the backfill rewrites them.
pub const RULES_VERSION: u32 = 5;

/// The numbers on a card, for both sides. A count array is in `Grade::ALL` order.
// `Copy` lets a small struct be passed around by value without `.clone()`; `[u32; 10]` is Copy too
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameStats {
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub white_counts: [u32; 10],
    pub black_counts: [u32; 10],
    /// Which kinds of move each side played: a mask of `search::HasKind::bit` (Step 10ab).
    pub white_has: u8,
    pub black_has: u8,
    pub rules_version: u32,
}

impl GameStats {
    /// Stats of already graded moves, under the current rules.
    pub fn of_graded(graded: &[GradedMove]) -> GameStats {
        let acc = accuracies(graded);
        GameStats {
            white_accuracy: acc.white,
            black_accuracy: acc.black,
            white_counts: grade_counts(graded, Color::White),
            black_counts: grade_counts(graded, Color::Black),
            white_has: has_mask(graded, Color::White),
            black_has: has_mask(graded, Color::Black),
            rules_version: RULES_VERSION,
        }
    }

    /// Stats of graded moves with the move facts of the same game: the kinds of move, and the four
    /// "missed" themes of a Mistake, Miss or Blunder (Step 10o).
    pub fn of_graded_with_facts(graded: &[GradedMove], facts: &[MoveFacts]) -> GameStats {
        let mut stats = GameStats::of_graded(graded);
        stats.white_has |= missed_themes_mask(graded, facts, Color::White);
        stats.black_has |= missed_themes_mask(graded, facts, Color::Black);
        stats
    }

    /// The accuracy of `color`.
    pub fn accuracy(&self, color: Color) -> Option<f64> {
        match color {
            Color::White => self.white_accuracy,
            Color::Black => self.black_accuracy,
        }
    }

    /// The mask of kinds of move `color` played (`search::HasKind::bit`).
    pub fn has(&self, color: Color) -> u8 {
        match color {
            Color::White => self.white_has,
            Color::Black => self.black_has,
        }
    }

    /// The grade counts of `color`.
    pub fn counts(&self, color: Color) -> [u32; 10] {
        match color {
            Color::White => self.white_counts,
            Color::Black => self.black_counts,
        }
    }
}

/// The kinds of move `color` played, as a mask of `HasKind::bit`: a Blunder, a Miss, a Brilliant
/// move, and a missed mate (a Miss made by the missed-mate rule).
pub fn has_mask(graded: &[GradedMove], color: Color) -> u8 {
    use crate::grades::{Grade, Rule};
    use crate::search::HasKind;
    graded
        .iter()
        .filter(|g| g.color == color)
        .fold(0, |mask, g| {
            mask | match (g.grade, g.rule) {
                (Grade::Blunder, _) => HasKind::Blunder.bit(),
                (Grade::Miss, Rule::MissMate) => HasKind::Miss.bit() + HasKind::MissedMate.bit(),
                (Grade::Miss, _) => HasKind::Miss.bit(),
                (Grade::Brilliant, _) => HasKind::Brilliant.bit(),
                _ => 0,
            }
        })
}

/// The "missed" bits of `color` (`HasKind::MissedFork` and the three after it): a Mistake, Miss or
/// Blunder whose better move's line held that theme (`move_facts.themes`).
pub fn missed_themes_mask(graded: &[GradedMove], facts: &[MoveFacts], color: Color) -> u8 {
    use crate::grades::Grade;
    use crate::search::HasKind;
    use crate::themes::{BACK_RANK_MATE, FORK, HANGING_PIECE, PIN};
    graded
        .iter()
        .filter(|g| {
            g.color == color && matches!(g.grade, Grade::Mistake | Grade::Miss | Grade::Blunder)
        })
        .filter_map(|g| facts.iter().find(|f| f.ply == g.ply))
        .fold(0, |mask, f| {
            [
                (FORK, HasKind::MissedFork),
                (PIN, HasKind::MissedPin),
                (HANGING_PIECE, HasKind::MissedFreePiece),
                (BACK_RANK_MATE, HasKind::MissedBackRankMate),
            ]
            .into_iter()
            .filter(|(theme, _)| f.themes & theme != 0)
            .fold(mask, |mask, (_, kind)| mask | kind.bit())
        })
}

/// The stats of a game from its saved evals; `None` when the game is not fully analysed (it
/// has no plies, or not one eval per position). This is the review's own grading call.
pub fn stats_of(
    rows: &[PlyEval],
    game: &StoredGame,
    thresholds: &GradeThresholds,
) -> Option<GameStats> {
    regrade(rows, game, thresholds).map(|(stats, _)| stats)
}

/// Grades a game again from its saved evals, with no engine run: the stats, and the saved rows
/// whose stored grade is not the grade the current rules give (the rows to write back).
pub fn regrade(
    rows: &[PlyEval],
    game: &StoredGame,
    thresholds: &GradeThresholds,
) -> Option<(GameStats, Vec<PlyEval>)> {
    let first = game.plies.first()?;
    if rows.len() != game.plies.len() + 1 {
        return None;
    }
    let first_color = if first.fen_before.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let seconds: Vec<Option<Eval>> = rows.iter().map(|r| r.second).collect();
    let graded = grade_game_with(rows, &game.plies, first_color, &seconds, thresholds);
    let changed = rows
        .iter()
        .filter_map(|row| {
            let want = graded.iter().find(|g| g.ply == row.ply).map(|g| g.grade);
            (row.grade != want).then(|| PlyEval {
                grade: want,
                ..row.clone()
            })
        })
        .collect();
    // the move facts are read from the same rows: they hold the themes of the better moves
    let stats = match crate::movefacts::facts_graded(rows, game, &graded) {
        Some(facts) => GameStats::of_graded_with_facts(&graded, &facts),
        None => GameStats::of_graded(&graded),
    };
    Some((stats, changed))
}

/// Inaccuracies, Mistakes, Misses and Blunders of one side, together (the card's mistake count).
pub fn mistake_count(counts: &[u32; 10]) -> u32 {
    use crate::grades::Grade;
    [
        Grade::Inaccuracy,
        Grade::Mistake,
        Grade::Miss,
        Grade::Blunder,
    ]
    .into_iter()
    // `get` gives None for a missing slot instead of panicking; `unwrap_or(0)` fills it
    .map(|g| counts.get(g as usize).copied().unwrap_or(0))
    .sum()
}

/// One page of study games as cards, with how many study games the user has in all.
#[derive(Debug, Clone, PartialEq)]
pub struct StudyCards {
    pub total: u32,
    pub cards: Vec<GameCardData>,
}

/// How many of a game's first half-moves a card carries for the "starts with" word.
pub const START_PLIES: usize = 20;

/// The game a card's game was played from (Step 10aw): "from <white> vs <black>, move N".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFrom {
    pub game: GameId,
    /// Half-moves before the position; 0 is the start.
    pub ply: u32,
    /// The number of the move that led to the position; 0 at the start.
    pub move_number: u32,
    pub white: String,
    pub black: String,
}

/// One game as the games list shows it: no PGN, no plies, only what a card needs. The final
/// position is the last ply's position and move, so the reader can play it forward.
#[derive(Debug, Clone, PartialEq)]
pub struct GameCardData {
    pub id: GameId,
    pub source: SourceName,
    pub source_id: String,
    pub played_at: OffsetDateTime,
    pub white: String,
    pub black: String,
    pub my_color: Option<Color>,
    pub result: GameResult,
    pub time_control: TimeControl,
    pub my_rating: Option<u16>,
    pub opening_eco: Option<String>,
    pub details: GameDetails,
    pub ply_count: u32,
    /// The position before the last move and that move, when the game has moves.
    pub last_ply: Option<(Fen, String)>,
    /// The first moves of the game in SAN, at most `START_PLIES` (the "starts with" search word,
    /// Step 10p).
    pub start: Vec<String>,
    /// The analysis version stored with the game.
    pub analysis_version: u8,
    /// `None` until the game is analysed (or while its stats are stale).
    pub stats: Option<GameStats>,
    /// The value of the game's PGN `Date` tag ("1930.07.??"), when it has one. Only a file game
    /// shows it, because a file may give a date as vaguely as a year.
    pub pgn_date: Option<String>,
    /// The assist level of a game against the engine (Step 10af); `None` for every other game.
    pub assist: Option<crate::assist::AssistLevel>,
    /// The game this one was played from (Play from here, Step 10aw).
    pub from: Option<CardFrom>,
    /// The user put a star on it (Step 10br).
    pub starred: bool,
}

impl GameCardData {
    /// True when the game's analysis finished (at the current version).
    pub fn analysed(&self) -> bool {
        self.analysis_version >= ANALYSIS_VERSION
    }

    /// The game's page on its site: `https://lichess.org/<id>`, or `https://www.chess.com/game/
    /// live|daily/<id>`. `None` for a file game, or when the stored id is not made only of
    /// letters and digits (so the link can never carry anything else).
    pub fn site_url(&self) -> Option<String> {
        if self.source_id.is_empty() || !self.source_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        match self.source {
            SourceName::Lichess => Some(format!("https://lichess.org/{}", self.source_id)),
            SourceName::ChessCom => {
                let kind = if self.details.speed == crate::details::Speed::Daily {
                    "daily"
                } else {
                    "live"
                };
                Some(format!(
                    "https://www.chess.com/game/{kind}/{}",
                    self.source_id
                ))
            }
            SourceName::File | SourceName::Engine => None,
        }
    }

    /// The position after the last move; the start position of a game with no moves is `None`.
    pub fn final_fen(&self) -> Option<Fen> {
        let (before, uci) = self.last_ply.as_ref()?;
        before.after_uci(uci)
    }
}

/// How many games the stats backfill reads from the store at a time.
const BACKFILL_BATCH: u32 = 200;

/// Writes the stats of every analysed game that has none, or has them under older rules, from
/// the evals already saved (no engine). Idempotent and resumable. Returns how many it wrote.
pub async fn backfill_stats<S: crate::ports::Store>(
    store: &S,
) -> Result<u32, crate::error::StoreError> {
    backfill_stats_in(store, BACKFILL_BATCH).await
}

/// `backfill_stats` with the batch size as a parameter (a test uses a small one).
///
/// A game that cannot be graded (no plies, or not one eval per position) never gets a row, so
/// the store lists it again every time. Each such game is remembered and the next read asks for
/// that many more, so the games behind them are still reached.
pub async fn backfill_stats_in<S: crate::ports::Store>(
    store: &S,
    batch_size: u32,
) -> Result<u32, crate::error::StoreError> {
    let mut written = 0;
    let mut skipped: std::collections::HashSet<GameId> = std::collections::HashSet::new();
    let mut saved: std::collections::HashSet<GameId> = std::collections::HashSet::new();
    loop {
        let asked = batch_size.saturating_add(u32::try_from(skipped.len()).unwrap_or(u32::MAX));
        let batch = store.games_needing_stats(RULES_VERSION, asked).await?;
        let fresh: Vec<_> = batch
            .iter()
            .filter(|(id, _)| !skipped.contains(id))
            .collect();
        if fresh.is_empty() {
            return Ok(written);
        }
        for (id, game) in fresh {
            let rows = store.ply_evals(*id).await?;
            match regrade(&rows, game, &GradeThresholds::default()) {
                Some((stats, changed)) => {
                    // a game the store lists again after its stats were saved means the store does
                    // not keep them: stop with an error instead of looping for ever
                    if !saved.insert(*id) {
                        return Err(crate::error::StoreError::Backend(format!(
                            "the stats of game {} were not kept",
                            id.0
                        )));
                    }
                    // the rows first: if this stops half way the stats are still stale, so the
                    // next open does the game again
                    if !changed.is_empty() {
                        store.save_ply_evals(*id, &changed).await?;
                    }
                    // the move facts are read from the grades, so they are made again with them
                    if let Some(facts) = facts_of(&rows, game, &GradeThresholds::default()) {
                        store.save_move_facts(*id, FACTS_VERSION, &facts).await?;
                    }
                    store.save_game_stats(*id, &stats).await?;
                    written += 1;
                }
                None => {
                    skipped.insert(*id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grades::Grade;

    fn mv(ply: u32, color: Color, grade: Grade, accuracy: f64) -> GradedMove {
        GradedMove {
            ply,
            color,
            grade,
            rule: crate::grades::Rule::Good,
            label: None,
            drop: 0.0,
            accuracy,
        }
    }

    fn facts_with_themes(ply: u32, themes: u8) -> MoveFacts {
        MoveFacts {
            ply,
            piece: crate::movefacts::Piece::Pawn,
            kinds: crate::movefacts::MoveKinds::default(),
            phase: crate::movefacts::Phase::Middlegame,
            clock_share: None,
            gap: None,
            difficulty: 0,
            only_move: false,
            reason: None,
            turning_point: false,
            themes,
        }
    }

    #[test]
    fn s10o_7_the_missed_theme_bits_come_from_a_weak_moves_themes_only() {
        use crate::search::HasKind;
        use crate::themes::{BACK_RANK_MATE, FORK, HANGING_PIECE, MATE_IN_2, PIN};
        let graded = [
            mv(0, Color::White, Grade::Blunder, 5.0),
            mv(2, Color::White, Grade::Good, 95.0),
            mv(4, Color::White, Grade::Inaccuracy, 80.0),
            mv(1, Color::Black, Grade::Miss, 40.0),
            mv(3, Color::Black, Grade::Mistake, 50.0),
        ];
        let facts = [
            facts_with_themes(0, FORK | MATE_IN_2),
            // a good move's best line is not "missed" even when it holds a pin
            facts_with_themes(2, PIN),
            // an Inaccuracy is not weak enough to say "missed"
            facts_with_themes(4, HANGING_PIECE),
            facts_with_themes(1, BACK_RANK_MATE),
            facts_with_themes(3, PIN | HANGING_PIECE),
        ];
        let stats = GameStats::of_graded_with_facts(&graded, &facts);
        // White: a Blunder (bit 1) that missed a fork; the mate length is no "missed" word
        assert_eq!(
            stats.has(Color::White),
            HasKind::Blunder.bit() | HasKind::MissedFork.bit()
        );
        // Black: a Miss that missed a back-rank mate, a Mistake that missed a pin and a free piece
        assert_eq!(
            stats.has(Color::Black),
            HasKind::Miss.bit()
                | HasKind::MissedBackRankMate.bit()
                | HasKind::MissedPin.bit()
                | HasKind::MissedFreePiece.bit()
        );
        // the four new bits are the four free ones, none shared with an old one
        let all: u8 = HasKind::ALL.iter().map(|k| k.bit()).fold(0, |a, b| {
            assert_eq!(a & b, 0, "a bit is used twice");
            a | b
        });
        assert_eq!(all, 255);
    }

    /// Mutant (Batch 6 checkpoint): the same theme missed twice still sets its bit once.
    #[test]
    fn s10o_mut_the_same_missed_theme_twice_keeps_its_bit() {
        use crate::search::HasKind;
        use crate::themes::FORK;
        let graded = [
            mv(0, Color::White, Grade::Blunder, 5.0),
            mv(2, Color::White, Grade::Mistake, 50.0),
        ];
        let facts = [facts_with_themes(0, FORK), facts_with_themes(2, FORK)];
        assert_eq!(
            missed_themes_mask(&graded, &facts, Color::White),
            HasKind::MissedFork.bit()
        );
    }

    #[test]
    fn s10g_1_mistake_count_adds_inaccuracy_mistake_miss_and_blunder_only() {
        let graded = [
            mv(0, Color::White, Grade::Best, 100.0),
            mv(2, Color::White, Grade::Inaccuracy, 80.0),
            mv(4, Color::White, Grade::Mistake, 50.0),
            mv(6, Color::White, Grade::Miss, 40.0),
            mv(8, Color::White, Grade::Blunder, 5.0),
            mv(10, Color::White, Grade::Good, 95.0),
            mv(1, Color::Black, Grade::Blunder, 5.0),
        ];
        let stats = GameStats::of_graded(&graded);
        assert_eq!(mistake_count(&stats.white_counts), 4);
        assert_eq!(mistake_count(&stats.black_counts), 1);
        assert_eq!(stats.counts(Color::White), stats.white_counts);
        assert_eq!(stats.accuracy(Color::Black), stats.black_accuracy);
        assert_eq!(stats.rules_version, RULES_VERSION);
    }

    fn card(source: SourceName, id: &str, speed: crate::details::Speed) -> GameCardData {
        GameCardData {
            starred: false,
            assist: None,
            id: GameId(1),
            source,
            source_id: id.into(),
            played_at: OffsetDateTime::UNIX_EPOCH,
            white: "a".into(),
            black: "b".into(),
            my_color: None,
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: GameDetails {
                speed,
                ..GameDetails::default()
            },
            ply_count: 0,
            last_ply: None,
            start: Vec::new(),
            analysis_version: 0,
            stats: None,
            pgn_date: None,
            from: None,
        }
    }

    #[test]
    fn s10g_10_the_site_link_is_built_from_letters_and_digits_only() {
        use crate::details::Speed;
        let lichess = card(SourceName::Lichess, "AbCd1234", Speed::Blitz);
        assert_eq!(
            lichess.site_url().as_deref(),
            Some("https://lichess.org/AbCd1234")
        );
        let live = card(SourceName::ChessCom, "1234567", Speed::Rapid);
        assert_eq!(
            live.site_url().as_deref(),
            Some("https://www.chess.com/game/live/1234567")
        );
        let daily = card(SourceName::ChessCom, "1234567", Speed::Daily);
        assert_eq!(
            daily.site_url().as_deref(),
            Some("https://www.chess.com/game/daily/1234567")
        );
        assert_eq!(
            card(SourceName::File, "x1", Speed::Unknown).site_url(),
            None
        );
        for bad in ["", "a/b", "a?b=1", "a b", "../x", "a#b", "ä1"] {
            assert_eq!(
                card(SourceName::Lichess, bad, Speed::Blitz).site_url(),
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn s10g_7_a_side_with_no_graded_move_has_no_accuracy() {
        let stats = GameStats::of_graded(&[mv(0, Color::White, Grade::Best, 100.0)]);
        assert_eq!(stats.black_accuracy, None);
        assert_eq!(stats.white_accuracy, Some(100.0));
        assert_eq!(GameStats::of_graded(&[]).white_accuracy, None);
    }

    /// S10ab: the "has a" mask of each side, one bit per kind, and only that side's moves count.
    #[test]
    fn s10ab_has_mask_sets_one_bit_per_kind_for_one_side() {
        use crate::grades::Rule;
        use crate::search::HasKind;
        let with = |color, grade, rule| GradedMove {
            rule,
            ..mv(0, color, grade, 50.0)
        };
        let graded = vec![
            with(Color::White, Grade::Blunder, Rule::Blunder),
            with(Color::White, Grade::Brilliant, Rule::Brilliant),
            with(Color::White, Grade::Miss, Rule::MissMate),
            with(Color::Black, Grade::Miss, Rule::MissMaterial),
            with(Color::Black, Grade::Good, Rule::Good),
        ];
        let white = has_mask(&graded, Color::White);
        let black = has_mask(&graded, Color::Black);
        assert_eq!(
            white,
            HasKind::Blunder.bit()
                | HasKind::Brilliant.bit()
                | HasKind::Miss.bit()
                | HasKind::MissedMate.bit()
        );
        assert_eq!(white, 1 | 2 | 4 | 8);
        // a Miss that is not a missed mate is "has miss" only
        assert_eq!(black, HasKind::Miss.bit());
        assert_eq!(
            has_mask(&graded[4..], Color::Black),
            0,
            "a Good move has no kind"
        );
        assert_eq!(has_mask(&[], Color::White), 0);
        // each kind alone
        for (grade, rule, want) in [
            (Grade::Blunder, Rule::Blunder, 1),
            (Grade::Miss, Rule::MissGift, 2),
            (Grade::Brilliant, Rule::Brilliant, 4),
            (Grade::Miss, Rule::MissMate, 2 | 8),
            (Grade::Mistake, Rule::Mistake, 0),
            (Grade::Great, Rule::Great, 0),
        ] {
            assert_eq!(
                has_mask(&[with(Color::White, grade, rule)], Color::White),
                want,
                "{grade:?}"
            );
        }
        // two moves of one kind set the bit once (a mask is not a count)
        let twice = [
            with(Color::White, Grade::Blunder, Rule::Blunder),
            with(Color::White, Grade::Blunder, Rule::Blunder),
        ];
        assert_eq!(has_mask(&twice, Color::White), 1);
        // the stats expose it per side
        let stats = GameStats::of_graded(&graded);
        assert_eq!(
            (stats.has(Color::White), stats.has(Color::Black)),
            (white, black)
        );
    }
}
