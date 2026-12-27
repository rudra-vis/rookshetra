//! Playing against the engine (Step 10k): the one live game lives in `AppState` and is saved after
//! every move, so closing the app mid-game and opening it again shows the game where it was. The
//! engine's reply is one `levels::play_move` on the shared pool; while it thinks the analysis queue
//! holds back (a flag of its own, never shown as "paused by you"). A saved game is an engine game:
//! origin `engine`, never in his numbers (`docs/play.md`).

use crate::explore::guard_open_explore;
use crate::state::{AppState, local};
use coach_api::ApiError;
use coach_api::screens::{
    BookLineView, BookMoveView, BookView, CheckView, ClockView, EvalPoint, LastGameView,
    LevelChoice, MoveHistory, OpponentRecordView, OwnOpeningView, PlayCard, PlayEnd, PlayHint,
    PlayMove, PlayStart, PlayState, PlaySuggestion, PlayThreat, Sentence, SquareControl,
    StuckPiece, eval_point, legal_moves, square_control_view,
};
use coach_core::assist::{AssistLevel, Helper, first_move, judge_threat, threat_position};
use coach_core::book::{self, Seen};
use coach_core::human::{self, TierProfile};
use coach_core::human2;
use coach_core::human2::speeds::GameBot;
use coach_core::levels::HumanEngine;
use coach_core::levels::{self, Plan, SplitMix64, label};
use coach_core::model::{
    Color, Eval, Fen, Finish, GameId, GameResult, Limits, Ply, StoredGame, Strength,
};
use coach_core::play::{EngineGameInfo, FromPosition, LiveGame, PlayError};
use coach_core::ports::Store;
use coach_core::stuck;
use time::OffsetDateTime;

/// The window label the card's move map searches under, so no screen's request cancels it.
const CARD_SEARCH: &str = "play-card";

/// An engine reply is shown no sooner than this, so a quick one is seen (Step 10ad).
const REPLY_FLOOR_MS: u64 = 500;
/// The longest control a custom clock may ask for: 180 minutes and 60 seconds a move.
const MAX_BASE_SECS: u32 = 180 * 60;
const MIN_BASE_SECS: u32 = 60;
const MAX_INCREMENT_SECS: u32 = 60;

/// `unlimited` is no clock; "600+5" is 10 minutes with 5 seconds a move.
pub(crate) fn parse_clock(text: &str) -> Result<Option<(u32, u32)>, ApiError> {
    if text == "unlimited" {
        return Ok(None);
    }
    text.split_once('+')
        .and_then(|(base, inc)| Some((base.parse::<u32>().ok()?, inc.parse::<u32>().ok()?)))
        .filter(|(base, inc)| {
            (MIN_BASE_SECS..=MAX_BASE_SECS).contains(base) && *inc <= MAX_INCREMENT_SECS
        })
        .map(Some)
        .ok_or_else(|| {
            problem(
                "bad_clock",
                format!(
                    "\"{text}\" is not a time control: unlimited, or 1 to 180 minutes with 0 to 60 seconds a move."
                ),
            )
        })
}

/// The live game, loaded from the store the first time anything asks for it.
#[derive(Default)]
pub(crate) struct LiveSlot {
    loaded: bool,
    pub(crate) game: Option<LiveGame>,
    /// The eval and card worked out for one state of the game (Step 10af).
    pub(crate) insight: Option<Insight>,
}

/// The longest list a book search returns.
const BOOK_SEARCH_LIMIT: usize = 30;
/// His games read to count the replies he meets.
const SEEN_GAMES: u32 = 5_000;

/// What `play_card` found, for the moves it was asked about.
#[derive(Clone)]
pub(crate) struct Insight {
    moves: Vec<String>,
    eval: Option<EvalPoint>,
    card: Option<PlayCard>,
}

pub(crate) fn problem(code: &str, message: impl Into<String>) -> ApiError {
    ApiError::new(code, message)
}

pub(crate) fn from_play(e: &PlayError) -> ApiError {
    match e {
        PlayError::BadStart(_) => problem(
            "bad_position",
            "That position is not a legal chess position.",
        ),
        PlayError::Illegal(uci) => {
            problem("illegal_move", format!("{uci} is not a legal move here."))
        }
        PlayError::Over => problem("game_over", "The game is over."),
        PlayError::NotOver => problem("game_not_over", "Finish the game first, or discard it."),
        PlayError::LevelFixed => problem(
            "level_fixed",
            "The assist level is fixed once you have made a move.",
        ),
        PlayError::NotYourTurn => problem("not_your_turn", "It is not your turn."),
        PlayError::NothingToUndo => {
            problem("nothing_to_undo", "There is no move of yours to take back.")
        }
        PlayError::Paused => problem("paused", "The game is paused. Resume it first."),
        PlayError::Untimed => problem("untimed", "This game has no clock to pause."),
    }
}

fn level_name(level: AssistLevel) -> &'static str {
    match level {
        AssistLevel::Full => "Full",
        AssistLevel::Coach => "Coach",
        AssistLevel::Light => "Light",
        AssistLevel::NoHelp => "None",
        AssistLevel::Custom => "Custom",
    }
}

/// The one refusal of a helper the game's level leaves out.
pub(crate) fn helper_off(game: &LiveGame, helper: Helper) -> ApiError {
    problem(
        "helper_off",
        format!(
            "{} is not part of this game's assist level ({}).",
            helper.name(),
            level_name(game.mode)
        ),
    )
}

/// Whether two FENs are one position: board, side to move, castling and en passant, never the move
/// counters. Read through the rules (`Fen::epd`), so an en passant square written where no capture
/// is possible does not make a different position; a FEN the rules cannot read is compared as text.
fn same_position(a: &Fen, b: &Fen) -> bool {
    let key = |f: &Fen| f.epd().unwrap_or_else(|| f.position_key());
    key(a) == key(b)
}

/// The refusal of a position helper on the live game's own position (Step 10ak).
fn helper_off_here(game: &LiveGame) -> ApiError {
    problem(
        "helper_off",
        format!(
            "This is the position of your game in progress in Play (level {}).",
            level_name(game.mode)
        ),
    )
}

pub(crate) fn parse_assist(text: &str) -> Result<AssistLevel, ApiError> {
    AssistLevel::from_text(text).ok_or_else(|| {
        problem(
            "bad_assist",
            format!("\"{text}\" is not an assist level: full, coach, light, none or custom."),
        )
    })
}

pub(crate) fn parse_helpers(texts: &[String]) -> Result<Vec<Helper>, ApiError> {
    texts
        .iter()
        .map(|t| {
            Helper::from_text(t)
                .ok_or_else(|| problem("bad_helper", format!("\"{t}\" is not a helper.")))
        })
        .collect()
}

pub(crate) fn color_text(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Black => "black",
    }
}

/// A seed from the clock: the engine's picks are not repeatable in the app.
fn clock_seed() -> u64 {
    let now = OffsetDateTime::now_utc();
    u64::try_from(now.unix_timestamp_nanos() & i128::from(u64::MAX)).unwrap_or(0)
}

/// Where the engine's random picks get their seeds: the clock, unless a test fixed one (B-143: a
/// test that let the clock pick the book reply failed whenever the reply ended the book).
#[derive(Debug, Default)]
pub(crate) struct PickSeed {
    fixed: std::sync::OnceLock<u64>,
    drawn: std::sync::atomic::AtomicU64,
}

impl PickSeed {
    /// The next seed: the fixed one plus how many were drawn before it, else the clock.
    fn next(&self) -> u64 {
        match self.fixed.get() {
            Some(seed) => seed.wrapping_add(
                self.drawn
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ),
            None => clock_seed(),
        }
    }
}

/// `2026.11.24`, the PGN date.
fn pgn_date(now: OffsetDateTime) -> String {
    format!(
        "{:04}.{:02}.{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    )
}

/// The screen's view of a game: the moves with their SAN, whose turn it is, his legal moves, the
/// end, and what its level allows. The eval and card are left out unless the level has them.
pub(crate) fn state_of(
    game: &LiveGame,
    problem: Option<String>,
    last_engine_move: Option<String>,
    insight: Option<&Insight>,
) -> PlayState {
    let positions = game.positions();
    let moves: Vec<PlayMove> = game
        .moves
        .iter()
        .enumerate()
        .filter_map(|(i, uci)| {
            let before = positions.get(i)?;
            let san = before.san_of(uci)?;
            let number = before
                .0
                .split_whitespace()
                .nth(5)
                .and_then(|n| n.parse::<u32>().ok())
                .unwrap_or(1);
            let white = before.white_to_move();
            let fen_after = positions.get(i + 1)?.0.clone();
            Some(PlayMove {
                uci: uci.clone(),
                san,
                number: if white {
                    format!("{number}.")
                } else {
                    format!("{number}...")
                },
                engine: (if white { Color::White } else { Color::Black }) != game.my_color,
                fen_after,
            })
        })
        .collect();
    let fen = game.fen();
    let my_turn = game.my_turn();
    let ended = game.end().and_then(|end| {
        let result = game.result()?;
        let me = match (result, game.my_color) {
            (GameResult::WhiteWins, Color::White) | (GameResult::BlackWins, Color::Black) => "won",
            (GameResult::Draw, _) => "drew",
            _ => "lost",
        };
        Some(PlayEnd {
            by: end_label(end).to_owned(),
            result: result.as_pgn().to_owned(),
            you: me.to_owned(),
        })
    });
    let helpers: Vec<String> = Helper::ALL
        .into_iter()
        .filter(|h| game.allows(*h))
        .map(|h| h.as_str().to_owned())
        .collect();
    let current = insight.filter(|i| i.moves == game.moves);
    let eval = current
        .filter(|_| game.allows(Helper::EvalBar))
        .and_then(|i| i.eval.clone());
    let card = current
        .filter(|_| game.allows(Helper::Card))
        .and_then(|i| i.card.clone());
    let over = ended.is_some();
    let book = book_view(game, my_turn);
    PlayState {
        drill: crate::drills::drill_state(game),
        book,
        helpers,
        hints: game.hints,
        undos: game.undos,
        can_undo: !over && game.has_moved(),
        in_check: fen.in_check(),
        check: stuck::check(&fen)
            .filter(|_| game.to_move() == game.my_color)
            .map(|c| CheckView {
                square: c.king.to_string(),
                text: c.text,
            }),
        stuck: if my_turn {
            stuck::stuck(&fen)
                .into_iter()
                .map(|(at, why)| StuckPiece {
                    square: at.to_string(),
                    why,
                })
                .collect()
        } else {
            Vec::new()
        },
        level_open: !over && !game.has_moved(),
        eval,
        card,
        clock: game.clock.as_ref().map(|c| ClockView {
            control: format!("{}+{}", c.base_secs, c.increment_secs),
            white_ms: c.white_ms,
            black_ms: c.black_ms,
            running: c.running().then(|| color_text(game.to_move()).to_owned()),
            paused: game.paused(),
        }),
        legal: if my_turn {
            legal_moves(&fen)
        } else {
            Vec::new()
        },
        fen: fen.0,
        start_fen: game.start_fen.clone(),
        my_color: color_text(game.my_color).to_owned(),
        level: game.level,
        level_label: label(game.level),
        played_with: levels::played_with(game.level, game.human_engine),
        bot: bot_name(game),
        pace: (game.drill.is_none() && matches!(levels::plan(game.level), Some(Plan::Human(_))))
            .then_some(game.pace),
        mode: game.mode.as_str().to_owned(),
        moves,
        my_turn,
        ended,
        last_engine_move,
        problem,
    }
}

/// The bot of the game's clock that plays it (Step 10bh).
fn bot_name(game: &LiveGame) -> Option<String> {
    let engine = game.human_engine.filter(|e| e.second())?;
    levels::played_with(game.level, Some(engine))?;
    match game.bot {
        GameBot::Own(bot) => Some(bot.bot_name()),
        GameBot::Shipped => Some("the app's bot".to_owned()),
        GameBot::Before => None,
    }
}

/// The book help of a practice game: nothing when the level leaves it out.
fn book_view(game: &LiveGame, my_turn: bool) -> Option<BookView> {
    let line = game.book.as_ref().filter(|_| game.allows(Helper::Book))?;
    let fen = game.fen();
    let next = book::line_move(&game.moves, &line.moves)
        .filter(|_| my_turn)
        .and_then(|m| {
            Some(BookMoveView {
                san: fen.san_of(m)?,
                to: m.get(2..4)?.to_owned(),
            })
        });
    let moves = if my_turn {
        book::book_moves(&fen, &game.moves, &line.moves)
            .iter()
            .filter_map(|m| {
                Some(BookMoveView {
                    san: fen.san_of(m)?,
                    to: m.get(2..4)?.to_owned(),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let positions = game.positions();
    let plies: Vec<Ply> = game
        .moves
        .iter()
        .zip(&positions)
        .map(|(uci, before)| Ply {
            san: String::new(),
            uci: uci.clone(),
            fen_before: before.clone(),
            clock_ms: None,
        })
        .collect();
    let left = book::left_book(&game.moves, &line.moves, game.my_color).map(|left| {
        let named: Vec<&str> = left.book.iter().take(6).map(String::as_str).collect();
        format!(
            "You left the book here: book moves were {}.",
            named.join(", ")
        )
    });
    Some(BookView {
        chosen: line.name.clone(),
        reached: coach_core::openings::detect(&plies).map(|(o, _)| o.name.to_owned()),
        moves,
        next,
        left,
        line: book::line_sans(line),
        // the whole game so far is the line's own moves: the place in it, else off the line
        at: (game.moves.len() <= line.moves.len()
            && game.moves.iter().zip(&line.moves).all(|(a, b)| a == b))
        .then(|| u32::try_from(game.moves.len()).unwrap_or(u32::MAX)),
        ended_at: book::book_ended_at(&game.moves, &line.moves, game.my_color)
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX)),
    })
}

fn end_label(end: coach_core::play::End) -> &'static str {
    use coach_core::play::End;
    match end {
        End::Checkmate => "Checkmate",
        End::Stalemate => "Stalemate",
        End::InsufficientMaterial => "Insufficient material",
        End::Threefold => "Repetition",
        End::FiftyMove => "50-move rule",
        End::Resignation => "Resignation",
        End::Time => "Time",
        End::MoveLimit => "Move limit",
    }
}

/// What the analysis queue's `proceed` waits on: while a guard is alive, the engine is busy with his game.
pub struct ThinkGuard<'a>(&'a tokio::sync::watch::Sender<u32>);

impl Drop for ThinkGuard<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n = n.saturating_sub(1));
    }
}

impl AppState {
    /// Marks the engine as busy with the live game until the guard is dropped.
    pub fn think(&self) -> ThinkGuard<'_> {
        self.queue.thinking.send_modify(|n| *n += 1);
        ThinkGuard(&self.queue.thinking)
    }

    pub(crate) async fn load_live(&self, slot: &mut LiveSlot) -> Result<(), ApiError> {
        if slot.loaded {
            return Ok(());
        }
        let text = self
            .store
            .live_game(&local())
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        // a game in progress that cannot be read is dropped: it is better than a screen that never opens
        slot.game = text.and_then(|t| serde_json::from_str::<LiveGame>(&t).ok());
        slot.loaded = true;
        Ok(())
    }

    pub(crate) async fn persist_live(&self, game: Option<&LiveGame>) -> Result<(), ApiError> {
        let result = match game {
            Some(g) => {
                let text =
                    serde_json::to_string(g).map_err(|e| problem("store_failed", e.to_string()))?;
                self.store.save_live_game(&local(), &text).await
            }
            None => self.store.delete_live_game(&local()).await,
        };
        result.map_err(|e| problem("store_failed", e.to_string()))
    }

    /// The engine's reply when it is its turn. `Ok(None)` when it is not its turn or the game is over.
    /// A failure of the engine is a sentence for the person, not an error: the game keeps his move.
    pub(crate) async fn engine_reply(
        &self,
        game: &mut LiveGame,
    ) -> (Option<String>, Option<String>) {
        if game.end().is_some() || game.needs_verdict() || game.to_move() == game.my_color {
            return (None, None);
        }
        let _busy = self.think();
        let fen: Fen = game.fen();
        let mut rng = SplitMix64::new(self.picks.next());
        let asked = self.now_ms();
        // while the practised line or the book has a move, the engine answers from it (Step 10ae)
        let from_book = match &game.book {
            Some(line) => {
                let seen = match self.seen_replies().await {
                    Ok(seen) => seen,
                    Err(e) => return (None, Some(e.message)),
                };
                book::reply(&fen, &game.moves, &line.moves, &seen, self.picks.next())
            }
            None => None,
        };
        let plan = levels::plan(game.level);
        // what a human level thinks from: set when it was asked for a move
        let mut habits: Option<Habits> = None;
        // what the second engine says of its move: whether a rolled move was a mistake
        let mut mark: Option<Option<bool>> = None;
        // what a drill's search said of the position, kept with the game (Step 10bs)
        let mut noted = Vec::new();
        let answer = match from_book {
            Some(m) => Ok(Some(m)),
            // a drill's opponent is full-strength Stockfish (Step 10l)
            None if game.drill.is_some() => self
                .drill_move(&game.positions(), &game.moves, game.my_color)
                .await
                .map(|found| {
                    found.map(|(uci, marks)| {
                        noted = marks;
                        uci
                    })
                }),
            None if plan.is_none() => {
                return (
                    None,
                    Some(format!(
                        "{} is not played any more. Resign and save this game, or discard it, and start a new one.",
                        label(game.level)
                    )),
                );
            }
            None => match plan {
                // a game keeps the engine it started with; one left from before there were two
                // is 10aj's
                // New and both pickers play from the second engine's profile
                Some(Plan::Human(tier)) if game.human_engine.is_some_and(HumanEngine::second) => {
                    let found = match self.bot_profile(game.bot).await {
                        Ok(found) => found,
                        Err(e) => return (None, Some(e.message)),
                    };
                    habits = Some(Habits {
                        level: found.level(tier).habits.clone(),
                        clock: found.clock,
                    });
                    human2::play(
                        &self.engine,
                        &game.positions(),
                        &game.moves,
                        &game.marks,
                        &found,
                        tier,
                        game.human_engine.and_then(HumanEngine::picker),
                        game.book.is_none(),
                        &mut rng,
                    )
                    .await
                    .map(|picked| {
                        picked.map(|p| {
                            mark = Some(p.weak);
                            p.uci
                        })
                    })
                }
                _ => {
                    let loaded = match self.human_profile().await {
                        Ok(found) => found.profile,
                        Err(e) => return (None, Some(e.message)),
                    };
                    if let Some(Plan::Human(tier)) = plan {
                        habits = Some(Habits {
                            level: loaded.tier(tier).clone(),
                            clock: loaded.clock,
                        });
                    }
                    levels::play_move_after(
                        &self.engine,
                        &game.positions(),
                        &game.moves,
                        game.level,
                        &loaded,
                        game.book.is_none(),
                        &mut rng,
                    )
                    .await
                }
            },
        };
        let ready = self.now_ms();
        // Easy, Mid and Best think as long as their opponents did (Step 10aj); the move shows at
        // the later of that and the end of the search, and the bot's clock pays until then
        let think = match (&habits, &answer) {
            (Some(habits), Ok(Some(_))) if game.drill.is_none() && game.pace => {
                Some(self.think_for(game, habits, asked, &mut rng))
            }
            _ => None,
        };
        let hold = reply_hold(game.pace, think);
        let wait = (asked + hold).saturating_sub(ready);
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        let shown = self.now_ms();
        let thought = if think.is_some() { shown } else { ready };
        match answer {
            // the engine is charged its thinking; his clock starts when the move is shown
            Ok(Some(uci)) => match game.play(&uci, thought, shown) {
                Ok(()) => {
                    if let Some(weak) = mark {
                        game.mark_engine_move(weak);
                    }
                    game.note_drill(noted);
                    (Some(uci), None)
                }
                // its time ran out while it thought: the game is over, the move is not made
                Err(PlayError::Over) => (None, None),
                Err(e) => (
                    None,
                    Some(format!(
                        "The engine played a move that cannot be made: {e}."
                    )),
                ),
            },
            Ok(None) => (None, Some("The engine found no move.".to_owned())),
            Err(e) => (
                None,
                Some(crate::engine::friendly_problem(
                    &self.engine_program,
                    true,
                    Some(&e.to_string()),
                )),
            ),
        }
    }

    /// How long a level thinks in this game, in milliseconds: a think of its opponents, brought to
    /// the game's clock, at most a tenth of what is left on it (`human::think_of`). Without a
    /// clock, one of the profile's most common time control, in seconds.
    fn think_for(&self, game: &LiveGame, habits: &Habits, now: u64, rng: &mut SplitMix64) -> u64 {
        let clock = game.clock.as_ref().map(|c| {
            let me = game.to_move();
            human::GameClock {
                base_secs: c.base_secs,
                increment_secs: c.increment_secs,
                left_ms: c.remaining(me, me, now),
            }
        });
        human::think_of(&habits.level, habits.clock, clock, rng)
    }

    /// The replies he meets in his own games, counted the first time a practice game needs them.
    async fn seen_replies(&self) -> Result<std::sync::Arc<Seen>, ApiError> {
        if let Some(seen) = self.seen.get() {
            return Ok(seen.clone());
        }
        let games = self
            .store
            .latest_games(&local(), SEEN_GAMES)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        let seen = std::sync::Arc::new(book::seen_replies(&games));
        Ok(self.seen.get_or_init(|| seen).clone())
    }

    /// Book lines whose names hold every word of `text` (Step 10ae).
    pub fn book_lines(&self, text: &str) -> Vec<BookLineView> {
        book::search(text, BOOK_SEARCH_LIMIT)
            .into_iter()
            .map(|l| BookLineView {
                id: l.id(),
                eco: l.eco.clone(),
                name: l.name.clone(),
                moves: book::line_sans(l),
            })
            .collect()
    }

    /// His five most played openings with each colour, each with a line to practise.
    pub async fn book_openings(&self) -> Result<Vec<OwnOpeningView>, ApiError> {
        let games = self
            .store
            .latest_games(&local(), SEEN_GAMES)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        Ok(book::own_openings(&games)
            .into_iter()
            // only a family the book has a line named for can be practised: its first line
            .filter_map(|(color, name, games)| {
                let line = book::line_named(&name)?.id();
                Some(OwnOpeningView {
                    color: color_text(color).to_owned(),
                    name,
                    games,
                    line,
                })
            })
            .collect())
    }

    /// The time of the game clocks, in milliseconds.
    pub(crate) fn now_ms(&self) -> u64 {
        let run = u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
        run.saturating_add(self.skipped_ms.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Makes the engine's random picks (colour, book reply, level pick) repeatable from `seed`.
    /// Only tests call it; no command does. The first call wins.
    pub fn fix_pick_seed(&self, seed: u64) {
        let _ = self.picks.fixed.set(seed);
    }

    /// Moves the game clocks' time forward. Only tests call it; no command does.
    pub fn skip_game_time(&self, ms: u64) {
        self.skipped_ms
            .fetch_add(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// Takes the elapsed time off the live game's clock; a side that ran out ends the game, which
    /// stops a reply in progress. The clocks are saved with the game.
    pub(crate) async fn settle_clock(&self, slot: &mut LiveSlot) -> Result<(), ApiError> {
        self.settle_time(slot).await?;
        self.settle_drill(slot).await
    }

    async fn settle_time(&self, slot: &mut LiveSlot) -> Result<(), ApiError> {
        let now = self.now_ms();
        let Some(game) = slot.game.as_mut() else {
            return Ok(());
        };
        if game.clock.is_none() || game.end().is_some() {
            return Ok(());
        }
        if game.tick(now) {
            self.stop_reply();
        }
        let saved = game.clone();
        self.persist_live(Some(&saved)).await
    }

    /// Saves the time a running clock has used, and ends the game when it ran out. The app calls
    /// it every few seconds, so closing it any way, or a crash, loses at most those seconds.
    pub async fn save_clocks(&self) -> Result<(), ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        if slot.game.as_ref().is_some_and(|g| !g.paused()) {
            self.settle_clock(&mut slot).await?;
        }
        Ok(())
    }

    /// The game in progress, if there is one.
    pub async fn play_state(&self) -> Result<Option<PlayState>, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        self.settle_clock(&mut slot).await?;
        Ok(slot
            .game
            .as_ref()
            .map(|g| state_of(g, None, None, slot.insight.as_ref())))
    }

    /// Pauses a timed game: both clocks stop and a reply being worked out is dropped.
    pub async fn play_pause(&self) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        let now = self.now_ms();
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        let result = game.pause(now);
        self.stop_reply();
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        result.map_err(|e| from_play(&e))?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// Starts the clocks again after a pause or a restart.
    pub async fn play_resume(&self) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        let now = self.now_ms();
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        game.resume(now).map_err(|e| from_play(&e))?;
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// The guard of the helpers that act on the live game itself (hint, threats, undo, the card;
    /// Step 10af): while a game is live and not over, a helper its level leaves out is refused with
    /// `helper_off`, whichever screen or window asks.
    pub async fn allow_helper(&self, helper: Helper) -> Result<(), ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        match &slot.game {
            Some(game) if !game.allows(helper) => Err(helper_off(game, helper)),
            _ => Ok(()),
        }
    }

    /// The guard of the helpers that look at a position (the move map, Explore, Square control;
    /// Step 10ak): refused only when `fen` is the live game's own position (pieces, side to move,
    /// castling, en passant; never the move counters) and its level leaves the helper out. Reviews
    /// of other games, puzzles and Explore windows opened from them keep working; a line that
    /// reaches the live position is refused there, so the lock cannot be dodged.
    pub async fn allow_helper_at(&self, helper: Helper, fen: &str) -> Result<(), ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        match &slot.game {
            Some(game)
                if !game.allows(helper) && same_position(&Fen(fen.to_owned()), &game.fen()) =>
            {
                Err(helper_off_here(game))
            }
            _ => Ok(()),
        }
    }

    /// The label of a new Explore window on `fen`, when the live game allows it there and fewer
    /// than four are open.
    pub async fn explore_label(&self, open: &[String], fen: &str) -> Result<String, ApiError> {
        self.allow_helper_at(Helper::Map, fen).await?;
        guard_open_explore(open)
    }

    /// The link to the game a position was taken from (Step 10aw), when that game is his and has
    /// that many half-moves.
    async fn link_to(&self, game: Option<i64>, ply: Option<u32>) -> Option<FromPosition> {
        let (id, ply) = (GameId(game?), ply?);
        let source = self.store.game(&local(), id).await.ok()?;
        (ply as usize <= source.plies.len()).then_some(FromPosition { game: id, ply })
    }

    /// Starts a game. Only one game is live at a time: Save or Discard the last one first.
    pub async fn play_new(&self, start: &PlayStart) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        // a drill left on the board is replaced without asking (Step 10aw, B-219); a game never is
        if slot.game.as_ref().is_some_and(|g| g.drill.is_none()) {
            return Err(problem(
                "game_in_progress",
                "Finish, save or discard the game you are playing first.",
            ));
        }
        if levels::plan(start.level).is_none() {
            return Err(problem(
                "bad_level",
                "The level must be Easy, Mid, Best or one of Stockfish's.",
            ));
        }
        let mut settings = self.get_settings()?;
        let assist = parse_assist(start.assist.as_deref().unwrap_or(&settings.last_assist))?;
        let ticks = if start.assist.is_none() && start.custom.is_empty() {
            &settings.last_custom
        } else {
            &start.custom
        };
        // once each, in the screen's order
        let custom = AssistLevel::Custom.helpers(&parse_helpers(ticks)?);
        let control = start.clock.as_deref().unwrap_or(&settings.last_clock);
        let timed = parse_clock(control)?;
        let control = control.to_owned();
        let mut rng = SplitMix64::new(self.picks.next());
        let color = match start.color.as_str() {
            "white" => Color::White,
            "black" => Color::Black,
            "random" => {
                if rng.below(2) == 0 {
                    Color::White
                } else {
                    Color::Black
                }
            }
            other => {
                return Err(problem(
                    "bad_color",
                    format!("\"{other}\" is not a side: white, black or random."),
                ));
            }
        };
        let line = start
            .book_line
            .as_deref()
            .map(|id| {
                book::line_by_id(id).ok_or_else(|| {
                    problem(
                        "bad_line",
                        format!("The book has no line with the moves \"{id}\"."),
                    )
                })
            })
            .transpose()?;
        // book practice always starts from move 1
        let mut game = match start.fen.as_ref().filter(|_| line.is_none()) {
            None => LiveGame::from_start(color, start.level, assist),
            Some(fen) => {
                LiveGame::new(fen, color, start.level, assist).map_err(|e| from_play(&e))?
            }
        };
        game.book = line.cloned();
        // the normal start and a book line come from no game
        if start.fen.is_some() && line.is_none() {
            game.from = self.link_to(start.from_game, start.from_ply).await;
        }
        // a position that is already over (a review at the last move) is no game
        if game.end().is_some() {
            return Err(problem(
                "game_over",
                "That position is already the end of a game.",
            ));
        }
        if assist == AssistLevel::Custom {
            game.custom = custom.clone();
        }
        // the choice is remembered for the next game; a Custom choice keeps its ticks
        settings.last_assist = assist.as_str().to_owned();
        if assist == AssistLevel::Custom {
            settings.last_custom = custom.iter().map(|h| h.as_str().to_owned()).collect();
        }
        settings.last_clock = control;
        self.save_settings(&settings)?;
        if let Some((base, increment)) = timed {
            game.set_clock(base, increment);
            game.resume(self.now_ms()).map_err(|e| from_play(&e))?;
        }
        // Easy, Mid and Best keep the engine Settings picks now, for the whole game
        if matches!(levels::plan(game.level), Some(Plan::Human(_))) {
            let engine = self.chosen_engine()?;
            game.human_engine = Some(engine);
            // and the bot of the game's clock, also when another is made during it (Step 10bh)
            if engine.second() {
                game.bot = self.bot_for(timed).await?;
            }
        }
        // the engine's pace: on with a clock, off without one, unless he said (Step 10ax)
        game.pace = start.pace.unwrap_or(timed.is_some());
        if slot.game.is_some() {
            // the drill being replaced: a finished one is stored first, its search is stopped
            self.settle_drill(&mut slot).await?;
            self.stop_reply();
        }
        // Easy, Mid and Best may think for a long time: the game is shown first and the screen
        // asks for the opening move, so Start game does not wait and the clock is not held
        let thinks = matches!(levels::plan(game.level), Some(Plan::Human(_)));
        let (moved, trouble) = if thinks {
            (None, None)
        } else {
            self.engine_reply(&mut game).await
        };
        self.persist_live(Some(&game)).await?;
        slot.insight = None;
        let state = state_of(&game, trouble, moved, None);
        slot.game = Some(game);
        Ok(state)
    }

    /// Changes the assist level of the game in progress, only before his first move.
    pub async fn play_set_assist(
        &self,
        assist: &str,
        custom: &[String],
    ) -> Result<PlayState, ApiError> {
        let level = parse_assist(assist)?;
        let ticks = AssistLevel::Custom.helpers(&parse_helpers(custom)?);
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        let kept = if level == AssistLevel::Custom {
            ticks
        } else {
            Vec::new()
        };
        game.set_assist(level, kept).map_err(|e| from_play(&e))?;
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// Switches the engine's pace for the game in progress, at any moment (Step 10ax). Only Easy,
    /// Mid and Best have one.
    pub async fn play_set_pace(&self, on: bool) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        if game.drill.is_some() || !matches!(levels::plan(game.level), Some(Plan::Human(_))) {
            return Err(problem(
                "pace_not_here",
                "Only Easy, Mid and Best have a pace: Stockfish answers as soon as it has a move.",
            ));
        }
        game.pace = on;
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// His move, then the engine's reply. The game is not locked while the engine thinks, so Undo
    /// and Resign can stop the search.
    pub async fn play_move(&self, uci: &str) -> Result<PlayState, ApiError> {
        let (asked, turn) = {
            let mut slot = self.live.lock().await;
            self.load_live(&mut slot).await?;
            self.settle_clock(&mut slot).await?;
            let now = self.now_ms();
            let game = slot
                .game
                .as_mut()
                .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
            if game.end().is_some() {
                return Err(problem("game_over", "The game is over."));
            }
            if game.paused() {
                return Err(from_play(&PlayError::Paused));
            }
            if !game.my_turn() {
                return Err(problem("not_your_turn", "It is not your turn."));
            }
            game.play(uci, now, now).map_err(|e| from_play(&e))?;
            let asked = game.clone();
            self.persist_live(Some(&asked)).await?;
            (asked, self.reply_turn.subscribe())
        };
        self.answer(asked, turn).await
    }

    /// Asks the engine for its move again after a failure (its program was missing or died).
    pub async fn play_engine_move(&self) -> Result<PlayState, ApiError> {
        let (asked, turn) = {
            let mut slot = self.live.lock().await;
            self.load_live(&mut slot).await?;
            self.settle_clock(&mut slot).await?;
            let game = slot
                .game
                .as_ref()
                .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
            if game.paused() {
                return Err(from_play(&PlayError::Paused));
            }
            (game.clone(), self.reply_turn.subscribe())
        };
        self.answer(asked, turn).await
    }

    /// The engine's reply to the game as `asked`. It is dropped when anything else happened to the
    /// game meanwhile (Undo, Resign, another answer); then the game as it is now is returned.
    async fn answer(
        &self,
        asked: LiveGame,
        mut turn: tokio::sync::watch::Receiver<u64>,
    ) -> Result<PlayState, ApiError> {
        let started = *turn.borrow();
        let mut replied = asked.clone();
        let (moved, trouble) = tokio::select! {
            done = self.engine_reply(&mut replied) => done,
            _ = turn.wait_for(|n| *n != started) => (None, None),
        };
        let mut slot = self.live.lock().await;
        let game = slot
            .game
            .as_ref()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        // only a change to the game itself drops the reply: a look at the clocks meanwhile
        // (`play_state`) settles the times, and the reply already counts that time
        let changed =
            game.moves != asked.moves || game.resigned != asked.resigned || game.flag != asked.flag;
        if *self.reply_turn.borrow() != started || changed {
            return Ok(state_of(game, None, None, slot.insight.as_ref()));
        }
        keep_newer_choices(&mut replied, game);
        self.persist_live(Some(&replied)).await?;
        slot.game = Some(replied);
        // a drill that has just ended is stored; a failure is told, and tried again at the next look
        let trouble = match self.settle_drill(&mut slot).await {
            Ok(()) => trouble,
            Err(e) => Some(e.message),
        };
        let game = slot
            .game
            .as_ref()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        Ok(state_of(game, trouble, moved, slot.insight.as_ref()))
    }

    /// Stops a reply the engine is working on: the game has changed under it.
    pub(crate) fn stop_reply(&self) {
        self.reply_turn.send_modify(|n| *n += 1);
    }

    /// He resigns. The game stays until he saves or discards it.
    pub async fn play_resign(&self) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        self.settle_clock(&mut slot).await?;
        let now = self.now_ms();
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        game.resign().map_err(|e| from_play(&e))?;
        game.stop_clock(now);
        self.stop_reply();
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        self.settle_drill(&mut slot).await?;
        let game = slot
            .game
            .as_ref()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        Ok(state_of(game, None, None, slot.insight.as_ref()))
    }

    /// Takes back his last move (and the engine's reply); a reply still being worked out is stopped.
    pub async fn play_undo(&self) -> Result<PlayState, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        self.settle_clock(&mut slot).await?;
        let game = slot
            .game
            .as_mut()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        if !game.allows(Helper::Undo) {
            return Err(helper_off(game, Helper::Undo));
        }
        game.undo().map_err(|e| from_play(&e))?;
        self.stop_reply();
        let saved = game.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(state_of(&saved, None, None, slot.insight.as_ref()))
    }

    /// Works out the eval bar and the card of his last move, for the levels that have them.
    pub async fn play_card(&self) -> Result<PlayState, ApiError> {
        let game = self.live_copy().await?;
        let (bar, card) = (game.allows(Helper::EvalBar), game.allows(Helper::Card));
        if !bar && !card {
            return Err(helper_off(&game, Helper::Card));
        }
        let _busy = self.think();
        let card = if card {
            self.last_move_card(&game).await?
        } else {
            None
        };
        let eval = if bar {
            Some(self.position_eval(&game).await?)
        } else {
            None
        };
        let mut slot = self.live.lock().await;
        let now = slot
            .game
            .clone()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))?;
        if now.moves == game.moves {
            slot.insight = Some(Insight {
                moves: game.moves.clone(),
                eval,
                card,
            });
        }
        Ok(state_of(&now, None, None, slot.insight.as_ref()))
    }

    /// Show threats: the engine's best move if it were the opponent's turn now.
    /// The arrow Show threats draws, or `None` for "No threat right now" (Step 10al): the other
    /// side's best move with the turn handed to it, shown only when it threatens something.
    pub async fn play_threats(&self) -> Result<Option<PlayThreat>, ApiError> {
        self.allow_helper(Helper::Threats).await?;
        let game = self.live_copy().await?;
        let fen = game.fen();
        if fen.in_check() {
            return Err(problem(
                "in_check",
                "Threats are not shown while you are in check.",
            ));
        }
        let Some(passed) = threat_position(&fen) else {
            return Ok(None);
        };
        let _busy = self.think();
        // two searches: the position as it is, and with the turn handed over
        let mine = self.search_one(&fen).await?.lines;
        let theirs = self.search_one(&passed).await?.lines;
        let verdict = judge_threat(&fen, &mine, &passed, &theirs);
        // a third, only for an escape: does the piece threaten something from where it went?
        let follow = match verdict.follow_up() {
            Some(follow_up) => self.search_one(follow_up).await?.lines,
            None => Vec::new(),
        };
        Ok(verdict
            .resolve(&follow)
            .map(|(from, to)| PlayThreat { from, to }))
    }

    /// The Square control layer of a position, seen from `side` (`white` or `black`). A helper:
    /// refused on the live game's own position while its level leaves it out. No engine.
    pub async fn square_control(&self, fen: &str, side: &str) -> Result<SquareControl, ApiError> {
        self.allow_helper_at(Helper::Control, fen).await?;
        let side = match side {
            "white" => Color::White,
            "black" => Color::Black,
            other => {
                return Err(problem(
                    "bad_color",
                    format!("\"{other}\" is not a side: white or black."),
                ));
            }
        };
        square_control_view(&Fen(fen.to_owned()), side).ok_or_else(|| {
            problem(
                "bad_position",
                "That position is not a legal chess position.",
            )
        })
    }

    /// A hint: the first click on a position names the piece, the second the square too.
    pub async fn play_hint(&self) -> Result<PlayHint, ApiError> {
        self.allow_helper(Helper::Hint).await?;
        let game = self.live_copy().await?;
        if game.end().is_some() {
            return Err(problem("game_over", "The game is over."));
        }
        if !game.my_turn() {
            return Err(problem("not_your_turn", "It is not your turn."));
        }
        let _busy = self.think();
        let (from, to) = self
            .best_move(&game)
            .await?
            .ok_or_else(|| problem("no_hint", "The engine found no move."))?;
        let mut slot = self.live.lock().await;
        let now = slot
            .game
            .as_mut()
            .filter(|g| g.moves == game.moves)
            .ok_or_else(|| problem("moved_on", "The game moved on: ask for a hint again."))?;
        let second = now.take_hint().map_err(|e| from_play(&e))?;
        let saved = now.clone();
        self.persist_live(Some(&saved)).await?;
        Ok(PlayHint {
            from,
            to: second.then_some(to),
            hints: saved.hints,
        })
    }

    /// The game in progress as it stands, without holding the lock.
    async fn live_copy(&self) -> Result<LiveGame, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        slot.game
            .clone()
            .ok_or_else(|| problem("no_game", "There is no game in progress."))
    }

    /// One search at the move map's depth, one line, of a position alone.
    async fn search_one(&self, fen: &Fen) -> Result<coach_core::model::Analysis, ApiError> {
        self.search_after(std::slice::from_ref(fen), &[]).await
    }

    /// The same search of the last of `positions`, told the `moves` once a position repeated.
    async fn search_after(
        &self,
        positions: &[Fen],
        moves: &[String],
    ) -> Result<coach_core::model::Analysis, ApiError> {
        let limits = Limits {
            depth: self.get_settings()?.move_map_depth,
            multipv: 1,
            strength: Strength::Full,
            nodes: None,
        };
        coach_core::history::search(&self.engine, positions, moves, limits)
            .await
            .map_err(|e| {
                problem(
                    "engine_failed",
                    crate::engine::friendly_problem(
                        &self.engine_program,
                        true,
                        Some(&e.to_string()),
                    ),
                )
            })
    }

    async fn best_move(&self, game: &LiveGame) -> Result<Option<(String, String)>, ApiError> {
        let found = self.search_after(&game.positions(), &game.moves).await?;
        Ok(first_move(&game.fen(), &found.lines))
    }

    /// The eval bar's point for the position of the game, from White's view.
    async fn position_eval(&self, game: &LiveGame) -> Result<EvalPoint, ApiError> {
        let fen = game.fen();
        let ply = u32::try_from(game.moves.len()).unwrap_or(u32::MAX);
        // a finished position has no search: a mate is the winner's, anything else is level
        let finished = match fen.finished() {
            Some(Finish::Win(Color::White)) => Some(Eval::Mate(1)),
            Some(Finish::Win(Color::Black)) => Some(Eval::Mate(-1)),
            Some(Finish::Draw) => Some(Eval::Cp(0)),
            None => None,
        };
        if let Some(white) = finished {
            return Ok(eval_point(ply, white));
        }
        let positions = game.positions();
        // there for the third time: drawn, whatever the engine would play on
        if coach_core::history::third_occurrence(&positions) {
            return Ok(eval_point(ply, Eval::Cp(0)));
        }
        let found = self.search_after(&positions, &game.moves).await?;
        let line = found
            .lines
            .first()
            .ok_or_else(|| problem("engine_failed", "The engine gave no score."))?;
        Ok(eval_point(
            ply,
            line.eval.to_white_view(fen.white_to_move()),
        ))
    }

    /// The grade and words of his last move, from the move map of the position before it.
    async fn last_move_card(&self, game: &LiveGame) -> Result<Option<PlayCard>, ApiError> {
        let state = state_of(game, None, None, None);
        let Some(index) = state.moves.iter().rposition(|m| !m.engine) else {
            return Ok(None);
        };
        let (Some(mine), Some(before)) =
            (state.moves.get(index), game.positions().get(index).cloned())
        else {
            return Ok(None);
        };
        // the guard is the card's: this map is not the move map he is not allowed to see
        let history = MoveHistory {
            start: game.start_fen.clone(),
            moves: game.moves.get(..index).unwrap_or_default().to_vec(),
        };
        let map = self
            .map_search(CARD_SEARCH, &before.0, None, Some(&history))
            .await?;
        Ok(map.moves.into_iter().find(|m| m.uci == mine.uci).map(|m| {
            let said = said_in_play(m.said);
            PlayCard {
                number: mine.number.clone(),
                san: m.san,
                grade: m.grade,
                words: m.words,
                fact: coach_api::screens::joined(&said),
                said,
            }
        }))
    }

    /// Saves the finished game as an engine game and clears the live one. Returns the new game's id.
    pub async fn play_save(&self) -> Result<i64, ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        let game = slot
            .game
            .as_ref()
            .ok_or_else(|| problem("no_game", "There is no game to save."))?;
        if game.drill.is_some() {
            return Err(problem(
                "drill_not_saved",
                "A drill is not saved as a game: it is kept with your drills.",
            ));
        }
        let end = game
            .end()
            .ok_or_else(|| problem("game_not_over", "Finish the game first, or discard it."))?;
        let now = OffsetDateTime::now_utc();
        let id = format!("engine-{}", now.unix_timestamp_nanos());
        let stored = game
            .to_stored(&local(), &id, now, &pgn_date(now))
            .map_err(|e| problem("bad_game", format!("The game could not be saved: {e:?}")))?;
        let saved = self
            .store
            .save_game(&stored)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        // the game it came from may be gone by now
        let from = self
            .link_to(game.from.map(|f| f.game.0), game.from.map(|f| f.ply))
            .await;
        let info = EngineGameInfo {
            level: game.level,
            mode: game.mode,
            custom: game.custom.clone(),
            hints: game.hints,
            undos: game.undos,
            book_line: game.book.as_ref().map(|l| l.name.clone()),
            book_moves: game.book.as_ref().map(book::BookLine::id),
            start_fen: game.start_fen.clone(),
            from_game: from.map(|f| f.game),
            from_ply: from.map(|f| f.ply),
            ended_by: end,
            // a human game left from before there were two engines was played by 10aj
            human_engine: match levels::plan(game.level) {
                Some(Plan::Human(_)) => Some(game.human_engine.unwrap_or(HumanEngine::Aj)),
                _ => None,
            },
        };
        self.store
            .save_engine_game(&local(), saved.id, &info)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        slot.game = None;
        slot.insight = None;
        self.persist_live(None).await?;
        self.wake_queue();
        Ok(saved.id.0)
    }

    /// Throws the game away: nothing is saved.
    pub async fn play_discard(&self) -> Result<(), ApiError> {
        let mut slot = self.live.lock().await;
        self.load_live(&mut slot).await?;
        // a drill that ended but could not be stored then is stored before it goes
        self.settle_drill(&mut slot).await?;
        slot.game = None;
        slot.insight = None;
        self.stop_reply();
        self.persist_live(None).await
    }

    /// His newest own games, as stored (the book counts and the real-data check read them).
    pub async fn stored_games(&self, limit: u32) -> Result<Vec<StoredGame>, ApiError> {
        self.store
            .latest_games(&local(), limit)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))
    }

    /// What a saved game against the engine kept besides its moves.
    pub async fn engine_game_info(&self, id: i64) -> Result<Option<EngineGameInfo>, ApiError> {
        self.store
            .engine_game(&local(), GameId(id))
            .await
            .map_err(|e| problem("store_failed", e.to_string()))
    }

    /// The level to suggest from his latest own rating and his last games against the engine.
    pub async fn play_suggestion(&self) -> Result<PlaySuggestion, ApiError> {
        let user = local();
        let latest = self
            .store
            .latest_games(&user, 1)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        let rating = latest.first().and_then(|g| g.my_rating);
        // every finished game: the level suggestion reads the newest ten, the score all of them
        let results = self
            .store
            .engine_results(&user, u32::MAX)
            .await
            .map_err(|e| problem("store_failed", e.to_string()))?;
        let recent: Vec<(u8, levels::Outcome)> = results
            .iter()
            .take(10)
            .map(|r| (r.level, r.outcome()))
            .collect();
        let engine = self.chosen_engine()?;
        let own = self.own_profile(engine).await?;
        let level = levels::suggest_level(rating, own, &recent);
        let settings = self.get_settings()?;
        let next = levels::three_wins_level(&recent).and_then(levels::next_level);
        Ok(PlaySuggestion {
            clock: settings.last_clock,
            assist: settings.last_assist,
            custom: settings.last_custom,
            level,
            label: label(level),
            levels: levels::OFFERED
                .into_iter()
                .map(|l| LevelChoice {
                    level: l,
                    label: label(l),
                    about: levels::about(l, own, engine),
                })
                .collect(),
            rating,
            next_after_wins: next,
            next_label: next.map(label),
            records: levels::records(&results)
                .into_iter()
                .map(record_view)
                .collect(),
        })
    }
}

/// How long the engine's move is held back, in milliseconds: the floor, or the think of its
/// opponents when the game's pace is on (Step 10ax).
fn reply_hold(pace: bool, think: Option<u64>) -> u64 {
    match think {
        Some(t) if pace => t.max(REPLY_FLOOR_MS),
        _ => REPLY_FLOOR_MS,
    }
}

/// One opponent's score as the screens get it.
fn record_view(record: levels::OpponentRecord) -> OpponentRecordView {
    let word = |outcome| match outcome {
        levels::Outcome::Win => "won",
        levels::Outcome::Draw => "drawn",
        levels::Outcome::Loss => "lost",
    };
    OpponentRecordView {
        opponent: match record.opponent {
            levels::Opponent::Easy => "easy",
            levels::Opponent::Mid => "mid",
            levels::Opponent::Best => "best",
            levels::Opponent::Stockfish => "stockfish",
        }
        .to_owned(),
        won: record.won,
        drawn: record.drawn,
        lost: record.lost,
        last: record.last.map(|last| LastGameView {
            outcome: word(last.outcome).to_owned(),
            label: label(last.level),
            played_at: last.played_at,
        }),
    }
}

/// What a human level takes its thinks from: its opponents' thinks and the most common time
/// control of its profile.
struct Habits {
    level: TierProfile,
    clock: Option<(u32, u32)>,
}

/// The choices he can change while the engine thinks (the assist level before his first move, and
/// the engine's pace at any moment) are kept from the game as it is now, not from the copy the
/// reply was worked out on.
fn keep_newer_choices(replied: &mut LiveGame, now: &LiveGame) {
    replied.mode = now.mode;
    replied.custom.clone_from(&now.custom);
    replied.pace = now.pace;
}

/// What a card says while the game goes on: the better move is not named (Step 10bq).
fn said_in_play(said: Vec<Sentence>) -> Vec<Sentence> {
    said.into_iter().filter(|s| !s.better).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B-225: a pace switched while the engine thought was undone by the reply that followed.
    #[test]
    fn s10bq_5_the_card_of_a_game_in_progress_never_names_the_better_move() {
        let say = |text: &str, better| Sentence {
            text: text.to_owned(),
            show: None,
            better,
        };
        let kept = said_in_play(vec![
            say("b3 controls the c4 square.", false),
            say("It misses Nxe5, which wins a pawn.", true),
        ]);
        assert_eq!(kept, [say("b3 controls the c4 square.", false)]);
    }

    #[test]
    fn b_225_a_pace_switched_during_the_think_is_kept() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let asked = LiveGame::new(start, Color::White, 18, AssistLevel::Light).unwrap();
        let mut replied = asked.clone();
        let mut now = asked;
        now.pace = !replied.pace;
        keep_newer_choices(&mut replied, &now);
        assert_eq!(replied.pace, now.pace);
    }

    #[test]
    fn s10ax_reply_hold_is_the_floor_unless_the_engine_is_asked_to_take_its_time() {
        // off: the floor, however long its opponents thought
        assert_eq!(reply_hold(false, Some(5_000)), REPLY_FLOOR_MS);
        assert_eq!(reply_hold(false, None), REPLY_FLOOR_MS);
        // on: the think of its opponents, never under the floor
        assert_eq!(reply_hold(true, Some(5_000)), 5_000);
        assert_eq!(reply_hold(true, Some(100)), REPLY_FLOOR_MS);
        assert_eq!(reply_hold(true, None), REPLY_FLOOR_MS);
    }

    #[test]
    fn s10ak_24_one_position_whatever_its_counters_or_a_dead_en_passant_square() {
        let after_e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
        let fen = |s: &str| Fen(s.to_owned());
        // other move counters, and an en passant square no pawn can use: the same position
        assert!(same_position(
            &fen(after_e4),
            &fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 4 9")
        ));
        assert!(same_position(
            &fen(after_e4),
            &fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1")
        ));
        // another side to move or other castling rights: another position
        assert!(!same_position(
            &fen(after_e4),
            &fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 1")
        ));
        assert!(!same_position(
            &fen(after_e4),
            &fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b Kkq - 0 1")
        ));
        // text the rules cannot read is compared as text
        assert!(same_position(
            &fen("nonsense a b c 1 2"),
            &fen("nonsense a b c 3 4")
        ));
    }
}
