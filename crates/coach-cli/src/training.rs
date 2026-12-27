//! `coach puzzles next`, `coach puzzles solve` and `coach due`: train on your own mistakes.
//!
//! Dates: "today" is today's date in UTC unless `--today YYYY-MM-DD` says otherwise (used by
//! tests and to try the schedule without waiting).

use crate::db;
use anyhow::{Context, Result, anyhow, bail};
use coach_adapters::sqlite::SqliteStore;
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine, pool_size_for_this_machine};
use coach_core::model::{Fen, LOCAL_USER, Look, Puzzle, PuzzleId, ReviewItem, UserId};
use coach_core::ports::Store;
use coach_core::puzzles::{
    Options, PuzzleError, Shown, VariantSummary, Verdict, build_puzzles, build_variants, judge,
    pick_look, reply_move, solver_moves, step_fen, step_move,
};
use coach_core::review::{self, Answered, MAX_MISSES};
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use time::{Date, Month};

/// Search depth for building puzzles and checking answers: the analysis depth of the config.
fn options(config: &coach_core::config::Config) -> Options {
    Options::from_config(config, config.analysis_depth)
}

/// `YYYY-MM-DD`, or today where the person is when `text` is `None`, as in the app.
pub fn parse_today(text: Option<&str>) -> Result<Date> {
    let Some(text) = text else {
        return Ok(coach_adapters::clock::today());
    };
    let bad = || anyhow!("--today must look like 2026-11-16, got {text:?}");
    let parts: Vec<&str> = text.split('-').collect();
    let digits = |p: &str, len: usize| p.len() == len && p.bytes().all(|b| b.is_ascii_digit());
    // a slice pattern takes the three parts apart, or falls into `else` for any other count
    let [y, m, d] = parts[..] else {
        return Err(bad());
    };
    if !(digits(y, 4) && digits(m, 2) && digits(d, 2)) {
        return Err(bad());
    }
    let month = m
        .parse::<u8>()
        .ok()
        .and_then(|v| Month::try_from(v).ok())
        .ok_or_else(bad)?;
    let (year, day) = (
        y.parse::<i32>().map_err(|_| bad())?,
        d.parse::<u8>().map_err(|_| bad())?,
    );
    Date::from_calendar_date(year, month, day).map_err(|_| bad())
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// `today`, `tomorrow` or `in 6 days (2026-11-22)`.
fn when(due: Date, today: Date) -> String {
    match (due - today).whole_days() {
        d if d <= 0 => "today".to_owned(),
        1 => format!("tomorrow ({due})"),
        d => format!("in {} ({due})", plural(d, "day", "days")),
    }
}

/// The board as text, with the side to move at the bottom. Capitals are White's pieces.
pub fn board(fen: &Fen) -> String {
    let field = fen.0.split_whitespace().next().unwrap_or("");
    let mut ranks: Vec<Vec<char>> = field
        .split('/')
        .map(|rank| {
            rank.chars()
                .flat_map(|c| match c.to_digit(10) {
                    Some(n) => vec!['.'; n as usize],
                    None => vec![c],
                })
                .collect()
        })
        .collect();
    let white_at_bottom = fen.white_to_move();
    let mut files = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];
    let mut labels: Vec<usize> = (1..=ranks.len()).rev().collect();
    if !white_at_bottom {
        ranks.reverse();
        labels.reverse();
        for r in &mut ranks {
            r.reverse();
        }
        files.reverse();
    }
    let mut out = String::new();
    for (label, rank) in labels.iter().zip(&ranks) {
        let row: Vec<String> = rank.iter().map(char::to_string).collect();
        out += &format!("  {label}  {}\n", row.join(" "));
    }
    out += &format!(
        "     {}\n",
        files
            .iter()
            .map(char::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
    out
}

/// The move number from the FEN's last field, written as in a score sheet (`14.` or `14...`).
fn move_text(fen: &Fen) -> String {
    let n = fen
        .0
        .split_whitespace()
        .nth(5)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1);
    format!("{n}{}", if fen.white_to_move() { "." } else { "..." })
}

fn side(fen: &Fen) -> &'static str {
    if fen.white_to_move() {
        "White"
    } else {
        "Black"
    }
}

/// The text `coach puzzles next` prints for one puzzle: its story, the board, and how many moves
/// it takes.
pub fn render_puzzle(puzzle: &Puzzle, review: &ReviewItem, story: &str) -> String {
    let mut out = format!(
        "puzzle {}: {} to move (move {}, game {})\n{story}\n\n{}\n",
        puzzle.id.0,
        side(&puzzle.fen),
        move_text(&puzzle.fen),
        puzzle.game.0,
        board(&puzzle.fen)
    );
    out += &format!("FEN: {}\n", puzzle.fen.0);
    if review.misses > 0 {
        out += &format!("wrong answers so far: {} of {MAX_MISSES}\n", review.misses);
    }
    let moves = solver_moves(&puzzle.fen, &puzzle.line);
    if moves > 1 {
        out += &format!("this puzzle takes {moves} moves; the app answers between them\n");
    }
    out += &format!(
        "find the best move, then run: coach puzzles solve {} <move>   (a move like e2e4; e7e8q promotes; give all {moves} moves in order to play it to the end)\n",
        puzzle.id.0
    );
    out
}

/// The text `coach puzzles solve` prints for one move: `here` is the position he faced and
/// `best_uci` the line's move there. `played` is the answer as the user typed it.
pub fn render_step_answer(
    here: &Fen,
    best_uci: &str,
    played: &str,
    verdict: Verdict,
    answered: Option<&Answered>,
    due: Date,
    today: Date,
) -> String {
    let san = |uci: &str| here.san_of(uci).unwrap_or_else(|| uci.to_owned());
    let best = san(best_uci);
    let mut out = match verdict {
        Verdict::Best => format!("correct: {best} is the best move\n"),
        Verdict::Acceptable { drop } => format!(
            "correct: {} also works (it gives up {:.1} win-chance points; the best move was {best})\n",
            san(&played.trim().to_ascii_lowercase()),
            drop.max(0.0)
        ),
        Verdict::Wrong { drop } => format!(
            "wrong: {} gives up {:.1} win-chance points; the better move was {best} ({})\n",
            san(&played.trim().to_ascii_lowercase()),
            drop,
            best_uci
        ),
    };
    let Some(answered) = answered else {
        out += &format!(
            "not due until {}: this was practice and the schedule is unchanged\n",
            when(due, today)
        );
        return out;
    };
    match answered.quality {
        Some(q) => {
            let item = &answered.item;
            let note = if verdict.solved() {
                match q {
                    review::QUALITY_FIRST_TRY => "first try".to_owned(),
                    _ => "after wrong answers".to_owned(),
                }
            } else {
                format!("{MAX_MISSES} wrong answers: it starts over")
            };
            out += &format!(
                "review scheduled ({note}, quality {q}): due {}\n",
                when(item.due, today)
            );
        }
        None => {
            out += &format!(
                "wrong answers so far: {} of {MAX_MISSES}; try again\n",
                answered.item.misses
            );
        }
    }
    out
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

fn engine(config: &coach_core::config::Config) -> StockfishEngine {
    let mut sf = StockfishConfig::new(&config.stockfish_path);
    sf.pool_size = pool_size_for_this_machine();
    StockfishEngine::new(sf)
}

fn load(config: &Path) -> Result<coach_core::config::Config> {
    let (config, _) = crate::doctor::load_config(config)
        .map_err(|e| anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", config.display()))?;
    Ok(config)
}

fn user() -> UserId {
    UserId(LOCAL_USER.into())
}

fn store_err(e: coach_core::error::StoreError) -> anyhow::Error {
    anyhow!("{e}")
}

pub struct Args {
    pub config: PathBuf,
    pub db: Option<PathBuf>,
    pub today: Option<String>,
}

pub struct SolveArgs {
    pub id: i64,
    /// His moves in order; the app plays the replies from the puzzle's line.
    pub moves: Vec<String>,
    pub common: Args,
}

/// `coach puzzles list`: the hub's sections with their counts and the streak (Step 10n).
pub fn list(args: &Args, theme: Option<&str>) -> ExitCode {
    report("puzzles list", try_list(args, theme))
}

/// The theme bits of every puzzle's ply, from the move facts of its game (Step 10o).
async fn puzzle_themes(
    store: &SqliteStore,
    all: &[(Puzzle, ReviewItem)],
) -> Result<std::collections::HashMap<i64, u8>> {
    let mut by_game = std::collections::HashMap::new();
    let mut out = std::collections::HashMap::new();
    for (p, _) in all {
        if let std::collections::hash_map::Entry::Vacant(slot) = by_game.entry(p.game) {
            slot.insert(store.move_facts(p.game).await.map_err(store_err)?);
        }
        let themes = by_game
            .get(&p.game)
            .and_then(|facts| facts.iter().find(|f| f.ply == p.ply))
            .map_or(0, |f| f.themes);
        out.insert(p.id.0, themes);
    }
    Ok(out)
}

fn try_list(args: &Args, theme: Option<&str>) -> Result<String> {
    use coach_core::themes;
    let today = parse_today(args.today.as_deref())?;
    let wanted = theme
        .map(|key| {
            themes::bit_of(key).ok_or_else(|| {
                anyhow!(
                    "no theme called {key}; the themes are {}",
                    themes::ALL.map(|(_, k, _)| k).join(", ")
                )
            })
        })
        .transpose()?;
    runtime()?.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        let user = user();
        let everything = scheduled_puzzles(&store, &user).await?;
        let bits = puzzle_themes(&store, &everything).await?;
        let all: Vec<_> = everything
            .iter()
            .filter(|(p, _)| {
                wanted.is_none_or(|bit| bits.get(&p.id.0).is_some_and(|b| b & bit != 0))
            })
            .cloned()
            .collect();
        let sections = coach_core::puzzles::sections(&all, today);
        let days = store.puzzle_answer_days(&user).await.map_err(store_err)?;
        let endgames = store
            .endgame_reviews(&user)
            .await
            .map_err(store_err)?
            .iter()
            .filter(|r| r.due <= today)
            .count();
        let mut out = format!(
            "reviews due: {}\nnew: {}\nmissed wins: {}\npunish it: {}\nlater: {}\nstreak: {}\nendgames due: {}\n",
            sections.reviews_due.len(),
            sections.new.len(),
            sections.missed_wins.len(),
            sections.punish.len(),
            sections.later,
            plural(
                i64::from(coach_core::puzzles::streak(&days, today)),
                "day",
                "days"
            ),
            endgames
        );
        // how many of all the puzzles carry each theme (not only the ones the filter keeps)
        let counts: Vec<String> = themes::ALL
            .iter()
            .filter_map(|(bit, key, _)| {
                let n = bits.values().filter(|b| **b & bit != 0).count();
                (n > 0).then(|| format!("{key} {n}"))
            })
            .collect();
        out += &format!(
            "themes: {}\n",
            if counts.is_empty() {
                "none yet".to_owned()
            } else {
                counts.join(", ")
            }
        );
        out += &format!(
            "next: {}\n",
            sections
                .order()
                .iter()
                .take(5)
                .map(|id| id.0.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        Ok(out)
    })
}

pub fn next(args: &Args) -> ExitCode {
    report("puzzles next", try_next(args))
}

/// The picture a puzzle is shown in now: its next look after the one its review was last
/// scheduled with (Step 10ap).
async fn shown_puzzle(store: &SqliteStore, user: &UserId, puzzle: &Puzzle) -> Result<Shown> {
    let last = store
        .last_look(user, puzzle.game, puzzle.ply)
        .await
        .map_err(store_err)?;
    let looks = store.puzzle_looks(user).await.map_err(store_err)?;
    Ok(pick_look(puzzle, last, &looks))
}

/// What a picture is called on the screen, or `None` for the puzzle as it was played.
fn look_name(look: Look) -> Option<&'static str> {
    match look {
        Look::AsPlayed => None,
        Look::ColourSwap => Some("colour swapped"),
        Look::Mirror => Some("mirrored"),
    }
}

/// `coach puzzles looks`: builds the looks of your puzzles and the Punish it puzzles, checking each
/// with one search (Step 10ap). Run it with `--db <copy>`; it can take a while.
pub fn looks(args: &Args) -> ExitCode {
    report("puzzles looks", try_looks(args))
}

/// The lines `coach puzzles looks` prints once it has run.
pub fn render_variants(summary: &VariantSummary, seconds: u64) -> String {
    format!(
        "looks kept: {}\nlooks dropped (the engine did not confirm them): {}\nPunish it puzzles made: {}\nPunish it candidates the engine refused: {}\nsearches: {} in {}\n",
        summary.looks_kept,
        summary.looks_dropped,
        summary.punish_made,
        summary.punish_refused,
        summary.searched,
        if seconds >= 120 {
            format!("{} min", seconds / 60)
        } else {
            format!("{seconds} s")
        }
    )
}

fn try_looks(args: &Args) -> Result<String> {
    let config = load(&args.config)?;
    let today = parse_today(args.today.as_deref())?;
    runtime()?.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        let user = user();
        let bar = ProgressBar::new(0);
        bar.set_style(
            ProgressStyle::with_template(
                "{bar:40} {pos}/{len} looks and Punish it candidates searched",
            )
            .unwrap_or_else(|_| ProgressStyle::default_bar()),
        );
        let started = std::time::Instant::now();
        let summary = build_variants(
            &engine(&config),
            &store,
            &user,
            &options(&config),
            today,
            &|done, total| {
                bar.set_length(u64::from(total));
                bar.set_position(u64::from(done));
            },
        )
        .await
        .map_err(|e| anyhow!("{e}"))?;
        bar.finish_and_clear();
        Ok(render_variants(&summary, started.elapsed().as_secs()))
    })
}

pub fn solve(args: &SolveArgs) -> ExitCode {
    report("puzzles solve", try_solve(args))
}

pub fn due(args: &Args) -> ExitCode {
    report("due", try_due(args))
}

fn report(name: &str, result: Result<String>) -> ExitCode {
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach {name}: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Every review that has its puzzle, earliest due date first.
async fn scheduled_puzzles(
    store: &SqliteStore,
    user: &UserId,
) -> Result<Vec<(Puzzle, ReviewItem)>> {
    let puzzles: HashMap<(i64, u32), Puzzle> = store
        .puzzles(user)
        .await
        .map_err(store_err)?
        .into_iter()
        .map(|p| ((p.game.0, p.ply), p))
        .collect();
    let reviews = store
        .due_reviews(user, Date::MAX)
        .await
        .map_err(store_err)?;
    Ok(reviews
        .into_iter()
        .filter_map(|r| Some((puzzles.get(&(r.game.0, r.ply))?.clone(), r)))
        .collect())
}

/// The part of `all` that is due on or before `today`.
fn due_today(all: &[(Puzzle, ReviewItem)], today: Date) -> Vec<(Puzzle, ReviewItem)> {
    all.iter()
        .filter(|(_, r)| r.due <= today)
        .cloned()
        .collect()
}

/// What to say when nothing is due: when the next one is, or how to get puzzles.
fn nothing_due(all: &[(Puzzle, ReviewItem)], today: Date) -> String {
    match all.iter().find(|(_, r)| r.due > today) {
        Some((_, next)) => format!("nothing due today; the next puzzle is due {}\n", when(next.due, today)),
        None => "no puzzles yet. Import and analyse your games first (coach import, then coach analyze --all); only mistakes with one clearly best move become puzzles\n".to_owned(),
    }
}

fn try_next(args: &Args) -> Result<String> {
    let config = load(&args.config)?;
    let today = parse_today(args.today.as_deref())?;
    runtime()?.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        let user = user();
        let bar = ProgressBar::new(0);
        bar.set_style(
            ProgressStyle::with_template("{bar:40} {pos}/{len} mistakes searched for puzzles")
                .unwrap_or_else(|_| ProgressStyle::default_bar()),
        );
        let summary = build_puzzles(
            &engine(&config),
            &store,
            &user,
            &options(&config),
            today,
            &|done, total| {
                bar.set_length(u64::from(total));
                bar.set_position(u64::from(done));
            },
        )
        .await
        .map_err(|e| anyhow!("{e}"))?;
        bar.finish_and_clear();
        let mut out = String::new();
        if summary.searched > 0 {
            out += &format!(
                "searched {} of your mistakes: {} new, {} without one clear best move\n\n",
                summary.searched, summary.created, summary.unclear
            );
        }
        let all = scheduled_puzzles(&store, &user).await?;
        if summary.missed_wins > 0 {
            out += &format!(
                "{} of your Misses became puzzles (found in the saved analysis, nothing searched)\n\n",
                summary.missed_wins
            );
        }
        // the hub's order: reviews due, then new puzzles and missed wins in turn
        let order = coach_core::puzzles::sections(&all, today).order();
        match order
            .first()
            .and_then(|id| all.iter().find(|(p, _)| p.id == *id))
        {
            Some((puzzle, review)) => {
                let shown = shown_puzzle(&store, &user, puzzle).await?;
                let story = coach_core::puzzles::story_in_look(&store, &user, puzzle, shown.look)
                    .await
                    .map_err(store_err)?;
                if let Some(name) = look_name(shown.look) {
                    out += &format!("picture: {name} (the same puzzle, seen another way)\n");
                }
                out += &render_puzzle(&shown.puzzle, review, &story);
            }
            None => out += &nothing_due(&all, today),
        }
        Ok(out)
    })
}

fn try_solve(args: &SolveArgs) -> Result<String> {
    let config = load(&args.common.config)?;
    let today = parse_today(args.common.today.as_deref())?;
    runtime()?.block_on(async {
        let store = db::open(args.common.db.as_deref()).await?;
        let user = user();
        let stored = store
            .puzzle(&user, PuzzleId(args.id))
            .await
            .map_err(|_| anyhow!("no puzzle {}; coach puzzles next shows one", args.id))?;
        let item = store
            .review(&user, stored.game, stored.ply)
            .await
            .map_err(store_err)?
            .unwrap_or_else(|| ReviewItem::new(stored.game, stored.ply, today));
        // the picture he is shown now: judged and scheduled as the same item
        let Shown { puzzle, look } = shown_puzzle(&store, &user, &stored).await?;
        let engine = engine(&config);
        let options = options(&config);
        let total = solver_moves(&puzzle.fen, &puzzle.line);
        let played = coach_core::puzzles::played_move(&store, &user, &stored)
            .await
            .and_then(|m| coach_core::variants::map_move(look, &m));
        let mut out = String::new();
        if let Some(name) = look_name(look) {
            out += &format!("picture: {name} (the same puzzle, seen another way)\n");
        }
        for (step, typed) in args.moves.iter().enumerate() {
            let here = step_fen(&puzzle.fen, &puzzle.line, step)
                .ok_or_else(|| anyhow!("this puzzle takes {total} moves; {typed:?} is one too many"))?;
            let verdict = match judge(&engine, &puzzle, step, typed, played.as_deref(), &options).await {
                Ok(v) => v,
                Err(PuzzleError::IllegalMove(m)) => bail!(
                    "{m:?} is not a legal move here; write moves like e2e4 (e7e8q to promote). That was not counted as an answer"
                ),
                Err(e) => bail!("{e}"),
            };
            let line_move = if step == 0 {
                puzzle.best_uci.clone()
            } else {
                step_move(&puzzle.line, step).unwrap_or(&puzzle.best_uci).to_owned()
            };
            let won = verdict.solved()
                && (step + 1 >= total || !matches!(verdict, Verdict::Best));
            if verdict.solved() && !won {
                // right, and the puzzle goes on: the app replies, the schedule waits
                let played = typed.trim().to_ascii_lowercase();
                let reply = reply_move(&puzzle.line, step).unwrap_or_default();
                let reply_san = step_fen(&puzzle.fen, &puzzle.line, step + 1)
                    .and_then(|_| {
                        here.after_uci(&line_move).and_then(|f| f.san_of(reply))
                    })
                    .unwrap_or_else(|| reply.to_owned());
                out += &format!(
                    "correct: {} keeps the win; the app replies {reply_san}\n",
                    here.san_of(&played).unwrap_or(played)
                );
                continue;
            }
            // the puzzle is over (won, or a wrong move): the answer counts once, and the try is
            // kept like the app's (Step 10bf)
            let now = Some(time::OffsetDateTime::now_utc());
            coach_core::puzzles::keep_try(&store, &user, None, &item, won, today, now)
                .await
                .map_err(store_err)?;
            let answered = if item.due <= today {
                let answered = review::answer(&item, verdict.solved(), today);
                if let Some(q) = answered.quality {
                    coach_core::puzzles::log_answer(&store, &user, &answered.item, today, q)
                        .await
                        .map_err(store_err)?;
                }
                store.add_review(&user, answered.item).await.map_err(store_err)?;
                if answered.quality.is_some() {
                    // a scheduled answer: the next one shows the next look
                    store
                        .set_last_look(&user, stored.game, stored.ply, look)
                        .await
                        .map_err(store_err)?;
                }
                Some(answered)
            } else {
                None
            };
            out += &render_step_answer(&here, &line_move, typed, verdict, answered.as_ref(), item.due, today);
            if step + 1 < args.moves.len() {
                out += "the puzzle ended there; the moves after it were not used\n";
            }
            return Ok(out);
        }
        // every move was right and the puzzle goes on: say where it stands
        let done = args.moves.len();
        let there = step_fen(&puzzle.fen, &puzzle.line, done)
            .ok_or_else(|| anyhow!("give at least one move"))?;
        out += &format!(
            "step {} of {total}; FEN: {}\nnext: coach puzzles solve {} {} <move>\n",
            done + 1,
            there.0,
            puzzle.id.0,
            args.moves.join(" ")
        );
        Ok(out)
    })
}

fn state_text(item: &ReviewItem) -> String {
    if item.reps == 0 && item.interval_days == 0 {
        "new".to_owned()
    } else {
        format!(
            "{} in a row, last gap {}",
            item.reps,
            plural(i64::from(item.interval_days), "day", "days")
        )
    }
}

/// The text `coach due` prints.
pub fn render_due(rows: &[(Puzzle, ReviewItem)], today: Date) -> String {
    let mut out = format!(
        "{} due today\n{:>6}  {:>5}  {:<8}  {:<10}  {}\n",
        plural(
            i64::try_from(rows.len()).unwrap_or(i64::MAX),
            "puzzle",
            "puzzles"
        ),
        "puzzle",
        "game",
        "move",
        "due",
        "state"
    );
    for (p, r) in rows {
        let overdue = (today - r.due).whole_days();
        out += &format!(
            "{:>6}  {:>5}  {:<8}  {:<10}  {}{}\n",
            p.id.0,
            p.game.0,
            move_text(&p.fen),
            r.due,
            state_text(r),
            if overdue > 0 {
                format!(" ({overdue}d overdue)")
            } else {
                String::new()
            }
        );
    }
    if let Some((p, _)) = rows.first() {
        out += &format!("start with: coach puzzles next   (puzzle {})\n", p.id.0);
    }
    out
}

/// `coach today`: the plan for the day (Step 10t): what is due, five new puzzles from the weakness
/// he can train, one game worth a look.
pub fn today(args: &Args) -> ExitCode {
    report("today", try_today(args))
}

fn try_today(args: &Args) -> Result<String> {
    use coach_core::profile::{LAST_GAMES, Window, weaknesses, window_of};
    use std::collections::HashSet;
    use std::fmt::Write as _;
    let today = parse_today(args.today.as_deref())?;
    load(&args.config)?;
    runtime()?.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        let user = user();
        let rows = store.profile_rows(&user, None).await.map_err(store_err)?;
        let all = scheduled_puzzles(&store, &user).await?;
        let sections = coach_core::puzzles::sections(&all, today);
        let mut by_move = HashMap::new();
        for g in &rows {
            for m in &g.moves {
                by_move.insert((g.id.0, m.ply), coach_core::progress::groups_of(&m.facts));
            }
        }
        let groups = |p: &Puzzle| by_move.get(&(p.game.0, p.ply)).cloned().unwrap_or_default();
        let own: Vec<Vec<String>> = all
            .iter()
            .filter(|(p, _)| p.kind != coach_core::model::PuzzleKind::Punish)
            .map(|(p, _)| groups(p))
            .collect();
        let new: Vec<(PuzzleId, Vec<String>)> = sections
            .new
            .iter()
            .filter_map(|id| all.iter().find(|(p, _)| p.id == *id))
            .map(|(p, _)| (p.id, groups(p)))
            .collect();
        let ranked = weaknesses(
            &window_of(rows.clone(), Window::Last(LAST_GAMES)),
            Window::Last(LAST_GAMES),
        )
        .ranked;
        let endgames = store
            .endgame_reviews(&user)
            .await
            .map_err(store_err)?
            .iter()
            .filter(|r| r.due <= today)
            .count();
        let reviewed: HashSet<_> = store
            .reviewed_games(&user)
            .await
            .map_err(store_err)?
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        let mut out = format!("Today, {today}\n");
        let _ = writeln!(
            out,
            "Reviews due: {} puzzles and {endgames} endgames.",
            sections.reviews_due.len()
        );
        match coach_core::today::pick_new(&ranked, &own, &new, today) {
            Some(n) => {
                let label = coach_core::progress::rules()
                    .into_iter()
                    .find(|r| r.key == n.key)
                    .map_or(n.key.clone(), |r| r.label);
                let ids: Vec<String> = n.ids.iter().map(|i| i.0.to_string()).collect();
                let _ = writeln!(
                    out,
                    "New puzzles: {}. {} ({}).",
                    n.ids.len(),
                    coach_core::plain::today_new_line(n.rank, &label),
                    ids.join(", ")
                );
            }
            None => out.push_str("New puzzles: none (no weakness has 5 puzzles to train).\n"),
        }
        match coach_core::today::pick_game(&rows, &reviewed) {
            Some(g) => {
                let _ = writeln!(
                    out,
                    "Game to look at: {} at move {} ({:.0} points).",
                    g.game.0,
                    g.ply + 1,
                    g.cost
                );
            }
            None => out.push_str("Game to look at: none.\n"),
        }
        Ok(out)
    })
}

fn try_due(args: &Args) -> Result<String> {
    let today = parse_today(args.today.as_deref())?;
    // the config is only read to report a broken file the same way as every other command
    load(&args.config)?;
    runtime()?.block_on(async {
        let store = db::open(args.db.as_deref()).await?;
        let user = user();
        let all = scheduled_puzzles(&store, &user).await?;
        let rows = due_today(&all, today);
        if rows.is_empty() {
            return Ok(nothing_due(&all, today));
        }
        Ok(render_due(&rows, today))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::{Eval, GameId, NewPuzzle, START_FEN};
    use time::Duration;

    fn day(n: i64) -> Date {
        Date::from_calendar_date(2026, Month::November, 16).unwrap() + Duration::days(n)
    }

    fn puzzle(fen: &str, best: &str) -> Puzzle {
        NewPuzzle {
            kind: coach_core::model::PuzzleKind::Mistake,
            game: GameId(3),
            ply: 2,
            fen: Fen(fen.into()),
            best_uci: best.into(),
            line: vec![best.into()],
            best_eval: Eval::Cp(50),
        }
        .with_id(PuzzleId(12))
    }

    const AFTER_E4_E5: &str = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2";

    #[test]
    fn s6_13_the_board_puts_the_side_to_move_at_the_bottom() {
        let white = board(&Fen(START_FEN.into()));
        let lines: Vec<&str> = white.lines().collect();
        assert_eq!(lines[0], "  8  r n b q k b n r");
        assert_eq!(lines[7], "  1  R N B Q K B N R");
        assert_eq!(lines[8], "     a b c d e f g h");
        let black = board(&Fen(
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        ));
        let lines: Vec<&str> = black.lines().collect();
        assert_eq!(lines[0], "  1  R N B K Q B N R");
        assert_eq!(lines[7], "  8  r n b k q b n r");
        assert_eq!(lines[8], "     h g f e d c b a");
        assert!(white.contains(". . . . . . . ."));
    }

    #[test]
    fn s6_13_a_puzzle_shows_the_side_the_move_number_and_how_to_answer() {
        let text = render_puzzle(
            &puzzle(AFTER_E4_E5, "g1f3"),
            &ReviewItem::new(GameId(3), 2, day(0)),
            "From your game vs bob, 14 Nov 2023, move 2: you played Qh5 (Blunder).",
        );
        assert!(
            text.starts_with("puzzle 12: White to move (move 2., game 3)\nFrom your game vs bob"),
            "{text}"
        );
        assert!(text.contains(&format!("FEN: {AFTER_E4_E5}")));
        assert!(text.contains("coach puzzles solve 12 <move>"));
        assert!(!text.contains("wrong answers so far"));
        let black = render_puzzle(
            &puzzle(
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
                "e7e5",
            ),
            &ReviewItem {
                misses: 2,
                ..ReviewItem::new(GameId(3), 2, day(0))
            },
            "story",
        );
        assert!(black.contains("Black to move (move 1...,"), "{black}");
        assert!(black.contains("wrong answers so far: 2 of 3"), "{black}");
    }

    #[test]
    fn s6_14_a_correct_answer_says_correct_and_when_it_comes_back() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let item = ReviewItem::new(GameId(3), 2, day(0));
        let answered = review::answer(&item, true, day(0));
        let text = render_step_answer(
            &p.fen,
            &p.best_uci,
            "g1f3",
            Verdict::Best,
            Some(&answered),
            day(0),
            day(0),
        );
        assert!(
            text.starts_with("correct: Nf3 is the best move\n"),
            "{text}"
        );
        assert!(
            text.contains("review scheduled (first try, quality 5): due tomorrow (2026-11-17)"),
            "{text}"
        );
    }

    #[test]
    fn s6_14_an_acceptable_move_is_correct_and_names_the_best_one() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let item = ReviewItem {
            misses: 1,
            ..ReviewItem::new(GameId(3), 2, day(0))
        };
        let answered = review::answer(&item, true, day(0));
        let text = render_step_answer(
            &p.fen,
            &p.best_uci,
            "D2D4 ",
            Verdict::Acceptable { drop: 1.234 },
            Some(&answered),
            day(0),
            day(0),
        );
        assert!(
            text.starts_with(
                "correct: d4 also works (it gives up 1.2 win-chance points; the best move was Nf3)"
            ),
            "{text}"
        );
        assert!(text.contains("after wrong answers, quality 3"), "{text}");
    }

    #[test]
    fn s6_14_a_wrong_answer_shows_the_better_move_and_counts_the_miss() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let item = ReviewItem::new(GameId(3), 2, day(0));
        let answered = review::answer(&item, false, day(0));
        let text = render_step_answer(
            &p.fen,
            &p.best_uci,
            "d1h5",
            Verdict::Wrong { drop: 29.7 },
            Some(&answered),
            day(0),
            day(0),
        );
        assert!(
            text.starts_with(
                "wrong: Qh5 gives up 29.7 win-chance points; the better move was Nf3 (g1f3)"
            ),
            "{text}"
        );
        assert!(
            text.contains("wrong answers so far: 1 of 3; try again"),
            "{text}"
        );
    }

    #[test]
    fn s6_14_the_third_wrong_answer_fails_the_puzzle() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let item = ReviewItem {
            misses: 2,
            ..ReviewItem::new(GameId(3), 2, day(0))
        };
        let answered = review::answer(&item, false, day(0));
        let text = render_step_answer(
            &p.fen,
            &p.best_uci,
            "d1h5",
            Verdict::Wrong { drop: 29.7 },
            Some(&answered),
            day(0),
            day(0),
        );
        assert!(text.contains("3 wrong answers: it starts over"), "{text}");
        assert!(text.contains("quality 1): due tomorrow"), "{text}");
    }

    #[test]
    fn s6_14_a_puzzle_that_is_not_due_is_practice_and_says_so() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let text = render_step_answer(
            &p.fen,
            &p.best_uci,
            "g1f3",
            Verdict::Best,
            None,
            day(6),
            day(0),
        );
        assert!(
            text.starts_with("correct: Nf3 is the best move\n"),
            "{text}"
        );
        assert!(
            text.contains("not due until in 6 days (2026-11-22): this was practice and the schedule is unchanged"),
            "{text}"
        );
        assert!(!text.contains("review scheduled"), "{text}");
    }

    #[test]
    fn s6_16_nothing_due_names_the_next_date_or_how_to_get_puzzles() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let all = vec![
            (p.clone(), ReviewItem::new(GameId(3), 2, day(-1))),
            (p.clone(), ReviewItem::new(GameId(3), 2, day(4))),
            (p, ReviewItem::new(GameId(3), 2, day(9))),
        ];
        assert_eq!(due_today(&all, day(0)).len(), 1);
        assert_eq!(due_today(&all, day(4)).len(), 2);
        assert!(nothing_due(&all, day(0)).contains("next puzzle is due in 4 days (2026-11-20)"));
        assert!(nothing_due(&[], day(0)).contains("no puzzles yet"));
        // everything already due: nothing is "next"
        assert!(nothing_due(&all[..1], day(0)).contains("no puzzles yet"));
    }

    #[test]
    fn s6_16_due_lists_each_puzzle_with_its_state_and_lateness() {
        let p = puzzle(AFTER_E4_E5, "g1f3");
        let fresh = ReviewItem::new(GameId(3), 2, day(0));
        let late = ReviewItem {
            interval_days: 6,
            reps: 2,
            ..ReviewItem::new(GameId(3), 2, day(-3))
        };
        let text = render_due(&[(p.clone(), fresh), (p, late)], day(0));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "2 puzzles due today");
        assert!(
            lines[2].contains("12") && lines[2].contains("2.") && lines[2].contains("new"),
            "{text}"
        );
        assert!(
            lines[3].contains("2 in a row, last gap 6 days (3d overdue)"),
            "{text}"
        );
        assert!(text.ends_with("start with: coach puzzles next   (puzzle 12)\n"));
        assert!(render_due(&[], day(0)).starts_with("0 puzzles due today"));
    }

    #[test]
    fn s6_13_today_is_read_from_the_flag() {
        assert_eq!(parse_today(Some("2026-11-16")).unwrap(), day(0));
        for bad in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-30",
            "2026-11-16-1",
            "x-y-z",
            "2026-11",
        ] {
            let err = parse_today(Some(bad)).unwrap_err().to_string();
            assert!(
                err.contains("--today must look like 2026-11-16"),
                "{bad}: {err}"
            );
        }
        assert_eq!(parse_today(None).unwrap(), coach_adapters::clock::today());
    }

    #[test]
    fn s6_16_when_words_the_distance() {
        assert_eq!(when(day(0), day(0)), "today");
        assert_eq!(when(day(-2), day(0)), "today");
        assert_eq!(when(day(1), day(0)), "tomorrow (2026-11-17)");
        assert_eq!(when(day(6), day(0)), "in 6 days (2026-11-22)");
    }

    #[test]
    fn s10ap_11_the_looks_summary_says_what_was_kept_dropped_and_how_long_it_took() {
        let text = render_variants(
            &VariantSummary {
                looks_kept: 400,
                looks_dropped: 12,
                punish_made: 30,
                punish_refused: 5,
                searched: 447,
            },
            1500,
        );
        assert!(text.contains("looks kept: 400"));
        assert!(text.contains("looks dropped (the engine did not confirm them): 12"));
        assert!(text.contains("Punish it puzzles made: 30"));
        assert!(text.contains("searches: 447 in 25 min"));
        assert!(render_variants(&VariantSummary::default(), 42).contains("searches: 0 in 42 s"));
    }
}
