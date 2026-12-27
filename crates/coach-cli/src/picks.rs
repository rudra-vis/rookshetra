//! `coach profile picks` (Step 10as, the test of part 4): the three pickers (New, One pick,
//! One pick + control) on bots from the player's games of one time control and from judged sets of
//! outside games. `judge` judges a set, `match` plays any bot against any bot, `his` and `set`
//! play twin games, and the report (`picks_report`) reads what they saved. A report, never a gate:
//! no row and no match fails a run. Nothing printed or written names a player, and nothing is saved
//! to the profile tables.

use crate::picks_report::{self, FIXTURES};
use crate::profile;
use crate::twin_report::{self, Answers, Written};
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::{
    self, Counted, HumanError, Progress, SEARCH_DEPTH, SEARCH_NODES, Tier, Whose, file_line,
    saved_file,
};
use coach_core::human2::pick1::Picker;
use coach_core::human2::selfplay::{Bot, End, Record};
use coach_core::human2::sets::{self, SetGame};
use coach_core::human2::{self, Profile2, matches, twin};
use coach_core::model::{Color, Eval, LOCAL_USER, TimeControl, UserId};
use coach_core::ports::{Engine, Store};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::task::JoinSet;

/// What the match and twin commands share.
#[derive(Debug, Clone, Args)]
pub struct Run {
    /// Database file (required): use a copy, searches are saved in it
    #[arg(long)]
    db: PathBuf,
    /// new, one-pick, one-pick-control, one-pick-habits or one-pick-habits-plain
    #[arg(long, value_parser = PICKERS)]
    picker: String,
    /// His bots are built from his games of this time control only
    #[arg(long, default_value = "1800+0")]
    clock: String,
    /// The folder of the result files
    #[arg(long, default_value = "target/picks-test/results")]
    out: PathBuf,
    /// Games at once, and engines
    #[arg(long, default_value_t = 8)]
    jobs: usize,
    /// Config file (TOML); stockfish_path defaults to vendor/stockfish
    #[arg(long, default_value = "coach.toml")]
    config: PathBuf,
}

/// The two Lichess sets.
#[derive(Debug, Clone, Args)]
pub struct SetDirs {
    /// The folder of the 1650-1750 set
    #[arg(long)]
    high: PathBuf,
    /// The folder of the 900-1000 set
    #[arg(long)]
    low: PathBuf,
}

#[derive(Debug, Subcommand)]
pub enum PicksAction {
    /// Judge a set of outside games: search the sides it studies and write the files
    Judge {
        /// Database file (required): use a copy, searches are saved in it
        #[arg(long)]
        db: PathBuf,
        /// The set's folder (games.tsv)
        #[arg(long)]
        set: PathBuf,
        /// Where the judged files go (default: the set's judged/)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Searches at once, and engines
        #[arg(long, default_value_t = 8)]
        jobs: usize,
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// A match between any two bots: opp:<level>, his:<level> or set:<folder>
    Match {
        #[command(flatten)]
        run: Run,
        #[arg(long)]
        first: String,
        #[arg(long)]
        second: String,
        /// The result file's name
        #[arg(long)]
        name: String,
        #[arg(long, default_value_t = MATCH_GAMES)]
        games: u64,
    },
    /// The seven credibility matches of one picker
    Matches {
        #[command(flatten)]
        run: Run,
        #[command(flatten)]
        sets: SetDirs,
        #[arg(long, default_value_t = MATCH_GAMES)]
        games: u64,
    },
    /// His twin games of every level: his bot against his opponents' bot
    His {
        #[command(flatten)]
        run: Run,
        /// Twin games of each level
        #[arg(long, default_value_t = 60)]
        games: u64,
    },
    /// A set's twin games: its White bot against its Black bot
    Set {
        #[command(flatten)]
        run: Run,
        #[arg(long)]
        set: PathBuf,
        /// The set's name in the result file: lichess1700 or lichess950
        #[arg(long, value_parser = [picks_report::HIGH, picks_report::LOW])]
        name: String,
        #[arg(long, default_value_t = 60)]
        games: u64,
    },
    /// Write the report from the result files and the saved searches
    Report {
        /// Database file (required): the copy the run used
        #[arg(long)]
        db: PathBuf,
        #[command(flatten)]
        sets: SetDirs,
        /// The folder of results/, times.tsv and n.md
        #[arg(long, default_value = "target/picks-test")]
        dir: PathBuf,
        #[arg(long, default_value = "docs/evidence/step-10as-two-picks.md")]
        report: PathBuf,
        #[arg(long, default_value = "1800+0")]
        clock: String,
    },
}

fn common(run: &Run, games: u64) -> Common {
    Common {
        clock: run.clock.clone(),
        picker: run.picker.clone(),
        games,
        jobs: run.jobs,
        out: run.out.clone(),
        day: profile::today(),
    }
}

async fn opened(
    run: &Run,
) -> Result<(
    Arc<SqliteStore>,
    Arc<coach_adapters::stockfish::StockfishEngine>,
)> {
    Ok((
        Arc::new(profile::open(&run.db).await?),
        Arc::new(profile::engine(&run.config, run.jobs)?),
    ))
}

pub async fn go(action: PicksAction) -> Result<String> {
    match action {
        PicksAction::Judge {
            db,
            set,
            out,
            jobs,
            config,
        } => {
            let store = profile::open(&db).await?;
            let engine = profile::engine(&config, jobs)?;
            let out = out.unwrap_or_else(|| set.join("judged"));
            judge(&store, &engine, &set, &out, jobs).await
        }
        PicksAction::Match {
            run,
            first,
            second,
            name,
            games,
        } => {
            let (store, engine) = opened(&run).await?;
            play_match(
                store,
                engine,
                (&first, &second),
                &name,
                &common(&run, games),
            )
            .await
        }
        PicksAction::Matches { run, sets, games } => {
            let (store, engine) = opened(&run).await?;
            let bot = |name: &str| match name {
                "low" => format!("set:{}", sets.low.display()),
                "high" => format!("set:{}", sets.high.display()),
                other => other.to_owned(),
            };
            let mut said = String::new();
            let mut failed = Vec::new();
            for f in FIXTURES {
                let (first, second) = (bot(f.first), bot(f.second));
                let played = play_match(
                    store.clone(),
                    engine.clone(),
                    (&first, &second),
                    f.name,
                    &common(&run, games),
                )
                .await;
                match played {
                    Ok(found) => {
                        said.push_str(&found);
                        said.push('\n');
                    }
                    // the other matches still run
                    Err(e) => {
                        eprintln!("match {} failed: {e:#}", f.name);
                        failed.push(f.name);
                    }
                }
            }
            if failed.is_empty() {
                Ok(said)
            } else {
                print!("{said}");
                bail!("matches that failed: {}", failed.join(", "))
            }
        }
        PicksAction::His { run, games } => {
            let (store, engine) = opened(&run).await?;
            play_his(store, engine, &common(&run, games)).await
        }
        PicksAction::Set {
            run,
            set,
            name,
            games,
        } => {
            let (store, engine) = opened(&run).await?;
            play_set(store, engine, &set, &name, &common(&run, games)).await
        }
        PicksAction::Report {
            db,
            sets,
            dir,
            report,
            clock,
        } => {
            let store = profile::open(&db).await?;
            let options = picks_report::Options {
                dir,
                high: sets.high,
                low: sets.low,
                report,
                clock,
                day: profile::today(),
            };
            picks_report::run(&store, &options).await
        }
    }
}

/// The games of a match, and of each credibility match of the test.
pub const MATCH_GAMES: u64 = 10;
/// The pickers by name; New is the roll.
pub const PICKERS: [&str; 5] = [
    "new",
    "one-pick",
    "one-pick-control",
    "one-pick-habits",
    "one-pick-habits-plain",
];

pub fn user() -> UserId {
    UserId(LOCAL_USER.into())
}

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

/// The picker of a name; `None` for New, the roll.
pub fn picker_of(name: &str) -> Result<Option<Picker>> {
    match name {
        "new" => Ok(None),
        other => Picker::from_name(other)
            .map(Some)
            .with_context(|| format!("the picker is one of {}", PICKERS.join(", "))),
    }
}

/// The picker as the report names it.
pub fn picker_label(name: &str) -> &'static str {
    match name {
        "new" => "New",
        "one-pick" => "One pick",
        "one-pick-habits" => "One pick + habits",
        "one-pick-habits-plain" => "One pick + habits, no finishing part",
        _ => "One pick + control",
    }
}

/// A time control written `1800+0`.
pub fn clock_of(clock: &str) -> Result<TimeControl> {
    match TimeControl::from_pgn(clock) {
        found @ TimeControl::Clock { .. } => Ok(found),
        _ => bail!("the clock looks like 1800+0"),
    }
}

fn progress_line(p: Progress) {
    if p.done.is_multiple_of(500) || p.done == p.total {
        eprintln!(
            "{} of {} positions ({} searched now)",
            p.done, p.total, p.searched
        );
    }
}

/// The player's newest 100 analysed games of one time control.
pub async fn his_games(store: &SqliteStore, clock: &str) -> Result<Vec<Counted>> {
    let all = human::load_counted(store, &user()).await.map_err(text)?;
    let found = human::newest_of_clock(all, clock_of(clock)?, human2::LAST_GAMES);
    if found.len() < human2::LAST_GAMES {
        bail!(
            "{} analysed games at {clock}; a profile needs {}",
            found.len(),
            human2::LAST_GAMES
        );
    }
    Ok(found)
}

/// The bot of `whose` moves in those games, built as Remake builds it; nothing is saved but the
/// searches.
pub async fn his_profile<E: Engine>(
    store: &SqliteStore,
    engine: &E,
    games: &[Counted],
    whose: Whose,
    jobs: usize,
    day: &str,
) -> Result<Profile2> {
    let read: Vec<_> = games.iter().filter_map(|c| c.profile(whose)).collect();
    let profile = human2::made_of(store, engine, &read, jobs, day, &progress_line)
        .await
        .map_err(text)?
        .profile;
    // the rating band One pick + habits plays with (Step 10ay), told once per bot built
    eprintln!(
        "habits band of the bot of {}: {}",
        if matches!(whose, Whose::Own) {
            "his own moves"
        } else {
            "his opponents' moves"
        },
        profile.band.as_deref().unwrap_or("none")
    );
    Ok(profile)
}

/// A judged set: its games and the saved searches of the positions it studies.
pub struct Set {
    pub games: Vec<SetGame>,
    pub answers: Answers,
}

pub fn set_games(dir: &Path) -> Result<Vec<SetGame>> {
    let (games, skipped) = sets::parse(&read_text(&dir.join("games.tsv"))?);
    if !skipped.is_empty() {
        eprintln!(
            "{}: {} games left out: {skipped:?}",
            dir.display(),
            skipped.len()
        );
    }
    if games.is_empty() {
        bail!("{}: no games", dir.display());
    }
    Ok(games)
}

/// The searches of the positions a set studies, each once.
fn studied_searches(games: &[SetGame]) -> Vec<human::Wanted> {
    let mut seen = HashSet::new();
    let mut wanted = Vec::new();
    for g in games {
        for (ply, search) in g.plies.iter().zip(twin::searches(&g.plies)) {
            let color = if ply.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            if let Some(search) = search.filter(|_| g.studies(color))
                && seen.insert(search.key())
            {
                wanted.push(search);
            }
        }
    }
    wanted
}

/// Saves the searches of a set's cache file in the database, where they are not saved yet.
async fn import(store: &SqliteStore, cache: &Path) -> Result<usize> {
    if !cache.exists() {
        return Ok(0);
    }
    let mut added = 0;
    for (key, lines) in saved_file(&read_text(cache)?) {
        if store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
            .is_none()
        {
            store
                .save_human_search(&key, SEARCH_DEPTH, SEARCH_NODES, &lines)
                .await
                .map_err(text)?;
            added += 1;
        }
    }
    Ok(added)
}

/// A judged set read from its folder: the games, and the searches of its `judged/` cache.
pub async fn load_set(store: &SqliteStore, dir: &Path) -> Result<Set> {
    let games = set_games(dir)?;
    import(store, &dir.join("judged/searches-cache.tsv")).await?;
    let mut answers = Answers::new();
    for w in studied_searches(&games) {
        let key = w.key();
        let lines = store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
            .with_context(|| {
                format!(
                    "{}: a position is not judged yet: run `coach profile picks judge` first",
                    dir.display()
                )
            })?;
        answers.insert(key, lines);
    }
    Ok(Set { games, answers })
}

/// Judges a set: searches every position of the sides it studies (saved ones are read) and writes
/// into `out` the files of the twin report's format: `hlw-*` for White's moves, `hlb-*` for
/// Black's, and `searches-cache.tsv`.
pub async fn judge<E: Engine>(
    store: &SqliteStore,
    engine: &E,
    dir: &Path,
    out: &Path,
    jobs: usize,
) -> Result<String> {
    let started = Instant::now();
    let games = set_games(dir)?;
    let imported = import(store, &dir.join("judged/searches-cache.tsv")).await?
        + import(store, &out.join("searches-cache.tsv")).await?;
    let wanted = studied_searches(&games);
    let borrowed: Vec<&human::Wanted> = wanted.iter().collect();
    let (answers, progress) = human::answers(store, engine, &borrowed, jobs, &progress_line)
        .await
        .map_err(text)?;
    let mut said = format!(
        "{} games; {} positions studied; searched now {}; saved before {} ({imported} read from a cache file)\n",
        games.len(),
        wanted.len(),
        progress.searched,
        wanted.len() - progress.searched
    );
    std::fs::create_dir_all(out).with_context(|| format!("cannot make {}", out.display()))?;
    for (color, set) in [(Color::White, "hlw"), (Color::Black, "hlb")] {
        let mut written = Vec::new();
        for g in sets::studying(&games, color) {
            written.push(Written {
                id: g.id,
                // the studied side is written as "opp", the other as "me"
                you: other(color),
                plies: g.plies.clone(),
                judged: twin::judge_side(&g.plies, &answers, color).map_err(text)?,
                result: twin_report::result_of(g.result),
            });
        }
        if written.is_empty() {
            continue;
        }
        let [moves, probe, searches] = twin_report::tables(&written, &answers, true)?;
        for (name, body) in [
            ("real2", &moves),
            ("probe", &probe),
            ("searches", &searches),
        ] {
            twin_report::write(&out.join(format!("{set}-{name}.tsv")), body)?;
        }
        let _ = writeln!(
            said,
            "{set}: {} games, {} plies, {} candidate rows",
            written.len(),
            moves.lines().count(),
            probe.lines().count()
        );
    }
    let mut keys: Vec<&String> = answers.keys().collect();
    keys.sort();
    let cache: String = keys
        .iter()
        .filter_map(|k| Some(file_line(k, answers.get(*k)?)))
        .collect();
    twin_report::write(&out.join("searches-cache.tsv"), &cache)?;
    let _ = writeln!(
        said,
        "files in {}; {:.0} s",
        out.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(said)
}

pub fn other(color: Color) -> Color {
    match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    }
}

/// A bot as a game owns it.
#[derive(Debug, Clone)]
pub struct Seat {
    pub profile: Arc<Profile2>,
    pub tier: Tier,
}

impl Seat {
    fn bot(&self, picker: Option<Picker>) -> Bot<'_> {
        Bot {
            profile: &self.profile,
            tier: self.tier,
            picker,
        }
    }
}

/// A side of a match or a set: the bot for White and the bot for Black.
#[derive(Debug, Clone)]
pub struct Pairing {
    pub white: Seat,
    pub black: Seat,
}

/// What a match or twin command needs beside its bots.
#[derive(Debug, Clone)]
pub struct Common {
    pub clock: String,
    pub picker: String,
    pub games: u64,
    /// Games at once, and engines.
    pub jobs: usize,
    /// The folder of the result files.
    pub out: PathBuf,
    pub day: String,
}

/// A bot by its name: `opp:easy|mid|best` or `his:easy|mid|best` (his opponents' bot or his own,
/// from his games of the clock), or `set:<folder>` (a judged set's White and Black bot).
pub async fn pairing<E: Engine>(
    store: &SqliteStore,
    engine: &E,
    name: &str,
    common: &Common,
) -> Result<Pairing> {
    if let Some(dir) = name.strip_prefix("set:") {
        let set = load_set(store, Path::new(dir)).await?;
        let bot = |color| -> Result<Seat> {
            Ok(Seat {
                profile: Arc::new(
                    sets::bot(&set.games, color, &set.answers, &common.day).map_err(text)?,
                ),
                // a set's bot is one level
                tier: Tier::Mid,
            })
        };
        return Ok(Pairing {
            white: bot(Color::White)?,
            black: bot(Color::Black)?,
        });
    }
    let (whose, level) = match name.split_once(':') {
        Some(("opp", level)) => (Whose::Opponents, level),
        Some(("his", level)) => (Whose::Own, level),
        _ => bail!("a bot is opp:<level>, his:<level> or set:<folder>"),
    };
    let tier = Tier::from_name(level).context("the level is easy, mid or best")?;
    let games = his_games(store, &common.clock).await?;
    let seat = Seat {
        profile: Arc::new(
            his_profile(store, engine, &games, whose, common.jobs, &common.day).await?,
        ),
        tier,
    };
    Ok(Pairing {
        white: seat.clone(),
        black: seat,
    })
}

/// One game to play.
#[derive(Debug, Clone)]
struct Job {
    seed: u64,
    /// The real game it is paired with: its place in the level's games or in the set; 0 in a match.
    reference: usize,
    /// The colour of the side the file is read from: you in his games, the first player of a
    /// match, White in a set.
    color: Color,
    /// The plies the per-move rows read; 0 in a match.
    window: usize,
    white: Seat,
    black: Seat,
}

/// A game that was played, as a result file keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub seed: u64,
    pub reference: usize,
    pub color: Color,
    pub window: usize,
    pub end: End,
    /// The eval (White's view) where a game stopped at 300 plies.
    pub last: Option<Eval>,
    pub seconds: f64,
    pub moves: Vec<String>,
}

impl Game {
    /// The game as `selfplay` hands it over.
    pub fn record(&self) -> Record {
        let san = twin::plies_of(&self.moves)
            .map(|plies| plies.into_iter().map(|p| p.san).collect())
            .unwrap_or_default();
        Record {
            seed: self.seed,
            moves: self.moves.clone(),
            san,
            end: self.end,
            sides: Default::default(),
        }
    }
}

const ENDS: [(End, &str); 6] = [
    (End::Won(Color::White), "white"),
    (End::Won(Color::Black), "black"),
    (End::Drawn, "draw"),
    (End::Repetition, "repetition"),
    (End::FiftyMoves, "fifty"),
    (End::Unfinished, "stopped"),
];

pub fn end_word(end: End) -> &'static str {
    ENDS.iter()
        .find(|(e, _)| *e == end)
        .map_or("stopped", |(_, w)| w)
}

fn colour_letter(color: Color) -> &'static str {
    match color {
        Color::White => "w",
        Color::Black => "b",
    }
}

const FILE_HEAD: &str = "seed\treference\tcolour\twindow\tend\tlast_eval\tseconds\tmoves\n";

pub fn file_of(games: &[Game]) -> String {
    let mut out = FILE_HEAD.to_owned();
    for g in games {
        let last = match g.last {
            Some(Eval::Cp(cp)) => format!("cp:{cp}"),
            Some(Eval::Mate(n)) => format!("mate:{n}"),
            None => "-".to_owned(),
        };
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{last}\t{:.1}\t{}",
            g.seed,
            g.reference,
            colour_letter(g.color),
            g.window,
            end_word(g.end),
            g.seconds,
            g.moves.join(" ")
        );
    }
    out
}

fn game_of(line: &str) -> Option<Game> {
    let cells: Vec<&str> = line.split('\t').collect();
    let [seed, reference, color, window, end, last, seconds, moves] = cells.as_slice() else {
        return None;
    };
    Some(Game {
        seed: seed.parse().ok()?,
        reference: reference.parse().ok()?,
        color: match *color {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return None,
        },
        window: window.parse().ok()?,
        end: ENDS.iter().find(|(_, w)| w == end)?.0,
        last: match last.split_once(':') {
            Some(("cp", n)) => Some(Eval::Cp(n.parse().ok()?)),
            Some(("mate", n)) => Some(Eval::Mate(n.parse().ok()?)),
            _ => None,
        },
        seconds: seconds.parse().ok()?,
        moves: moves.split_whitespace().map(str::to_owned).collect(),
    })
}

/// The games of a result file; `None` when there is none.
pub fn read_file(path: &Path) -> Result<Option<Vec<Game>>> {
    if !path.exists() {
        return Ok(None);
    }
    read_text(path)?
        .lines()
        .skip(1)
        .map(|line| game_of(line).with_context(|| format!("{}: a broken line", path.display())))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

/// Written whole or not at all: a run that dies leaves no half file to be skipped over.
fn write_games(path: &Path, games: &[Game]) -> Result<()> {
    let part = path.with_extension("part");
    twin_report::write(&part, &file_of(games))?;
    std::fs::rename(&part, path).with_context(|| format!("cannot write {}", path.display()))
}

/// Plays the jobs, `parallel` at once.
async fn play_all<E: Engine + 'static>(
    store: &Arc<SqliteStore>,
    engine: &Arc<E>,
    picker: Option<Picker>,
    jobs: Vec<Job>,
    parallel: usize,
    label: &str,
) -> Result<Vec<Game>> {
    let total = jobs.len();
    let mut found = Vec::new();
    let mut running = JoinSet::new();
    let mut waiting = jobs.into_iter();
    loop {
        while running.len() < parallel.max(1) {
            let Some(job) = waiting.next() else { break };
            let (store, engine) = (store.clone(), engine.clone());
            running.spawn(async move {
                let started = Instant::now();
                let record = coach_core::human2::selfplay::bot_game(
                    &*store,
                    &*engine,
                    job.white.bot(picker),
                    job.black.bot(picker),
                    job.seed,
                )
                .await?;
                let last = if record.end == End::Unfinished {
                    twin::last_eval(&*store, &*engine, &record).await?
                } else {
                    None
                };
                Ok::<_, HumanError>(Game {
                    seed: job.seed,
                    reference: job.reference,
                    color: job.color,
                    window: job.window,
                    end: record.end,
                    last,
                    seconds: started.elapsed().as_secs_f64(),
                    moves: record.moves,
                })
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let game = done.map_err(text)?.map_err(text)?;
        found.push(game.clone());
        eprintln!(
            "{label} game {} ({} of {total}): {} plies, {}, {:.0} s",
            game.seed,
            found.len(),
            game.moves.len(),
            end_word(game.end),
            game.seconds
        );
    }
    found.sort_by_key(|g| g.seed);
    Ok(found)
}

/// "1. e4 e5 ... 0-1" of a played game.
pub fn san(game: &Game) -> String {
    game.record().movetext()
}

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| format!("{v:.1}"))
}

/// A match as its games say it: the first player's wins, draws, losses and score, the average
/// length and every game as SAN.
pub fn match_text(first: &str, second: &str, picker: &str, games: &[Game]) -> String {
    let mut tally = matches::Tally::default();
    for g in games {
        tally.add(&g.record(), g.last, g.color);
    }
    let mut out = format!(
        "{first} against {second}, {}: {} games\n{first}: wins {}, draws {}, losses {}, stopped at 300 plies {}; score {}% (a stopped game counts the eval where it stopped)\naverage length {} moves\n\n",
        picker_label(picker),
        games.len(),
        tally.wins,
        tally.draws,
        tally.losses,
        tally.stopped,
        number(tally.score()),
        number(tally.average_moves())
    );
    for g in games {
        let (white, black) = match g.color {
            Color::White => (first, second),
            Color::Black => (second, first),
        };
        let _ = writeln!(
            out,
            "seed {}: {white} (White) against {black} (Black), {} plies, {}\n{}\n",
            g.seed,
            g.moves.len(),
            end_word(g.end),
            san(g)
        );
    }
    out
}

/// `match-<name>-<picker>.tsv`: the games between two bots, the colours half and half, a seed a
/// game. A match whose file is there is not played again.
pub async fn play_match<E: Engine + 'static>(
    store: Arc<SqliteStore>,
    engine: Arc<E>,
    (first, second): (&str, &str),
    name: &str,
    common: &Common,
) -> Result<String> {
    let picker = picker_of(&common.picker)?;
    let path = common
        .out
        .join(format!("match-{name}-{}.tsv", common.picker));
    if let Some(games) = read_file(&path)? {
        return Ok(format!(
            "{} is there already\n{}",
            path.display(),
            match_text(first, second, &common.picker, &games)
        ));
    }
    let a = pairing(&store, &*engine, first, common).await?;
    let b = pairing(&store, &*engine, second, common).await?;
    let jobs = (1..=common.games)
        .map(|seed| {
            let color = matches::colour_of_first(seed);
            let (white, black) = match color {
                Color::White => (a.white.clone(), b.black.clone()),
                Color::Black => (b.white.clone(), a.black.clone()),
            };
            Job {
                seed,
                reference: 0,
                color,
                window: 0,
                white,
                black,
            }
        })
        .collect();
    let label = format!("match {name} {}", common.picker);
    let games = play_all(&store, &engine, picker, jobs, common.jobs, &label).await?;
    write_games(&path, &games)?;
    Ok(match_text(first, second, &common.picker, &games))
}

fn summary(label: &str, games: &[Game]) -> String {
    let n = games.len().max(1) as f64;
    let plies: usize = games.iter().map(|g| g.moves.len()).sum();
    let seconds: f64 = games.iter().map(|g| g.seconds).sum();
    format!(
        "{label}: {} games, {:.0} plies on average, {} stopped at 300 plies; a game took {:.1} s on average\n",
        games.len(),
        plies as f64 / n,
        games.iter().filter(|g| g.end == End::Unfinished).count(),
        seconds / n
    )
}

/// His twin games of every level: his bot against his opponents' bot, both choosing by the
/// picker, each game paired with a real game of the level as part 3 pairs them.
/// `his-<level>-<picker>.tsv`.
pub async fn play_his<E: Engine + 'static>(
    store: Arc<SqliteStore>,
    engine: Arc<E>,
    common: &Common,
) -> Result<String> {
    let picker = picker_of(&common.picker)?;
    let counted = his_games(&store, &common.clock).await?;
    let (clock, jobs, day) = (&common.clock, common.jobs, &common.day);
    let yours = Arc::new(his_profile(&store, &*engine, &counted, Whose::Own, jobs, day).await?);
    let theirs =
        Arc::new(his_profile(&store, &*engine, &counted, Whose::Opponents, jobs, day).await?);
    let mut said = format!("his newest {} analysed games at {clock}\n", counted.len());
    for tier in Tier::ALL {
        let path = common
            .out
            .join(format!("his-{}-{}.tsv", tier.name(), common.picker));
        let label = format!("his {} {}", tier.name(), common.picker);
        let games = match read_file(&path)? {
            Some(found) => found,
            None => {
                let work = twin::pairs(&counted, tier, common.games)
                    .into_iter()
                    .map(|pair| {
                        let seat = |profile: &Arc<Profile2>| Seat {
                            profile: profile.clone(),
                            tier,
                        };
                        let (you, them) = (seat(&yours), seat(&theirs));
                        let (white, black) = match pair.you {
                            Color::White => (you, them),
                            Color::Black => (them, you),
                        };
                        Job {
                            seed: pair.seed,
                            reference: pair.game,
                            color: pair.you,
                            window: pair.plies,
                            white,
                            black,
                        }
                    })
                    .collect();
                let games = play_all(&store, &engine, picker, work, jobs, &label).await?;
                write_games(&path, &games)?;
                games
            }
        };
        said.push_str(&summary(&label, &games));
    }
    Ok(said)
}

/// A set's twin games: its White bot against its Black bot, each game paired with a real game of
/// the set. `set-<name>-<picker>.tsv`.
pub async fn play_set<E: Engine + 'static>(
    store: Arc<SqliteStore>,
    engine: Arc<E>,
    dir: &Path,
    name: &str,
    common: &Common,
) -> Result<String> {
    let picker = picker_of(&common.picker)?;
    let path = common.out.join(format!("set-{name}-{}.tsv", common.picker));
    let label = format!("set {name} {}", common.picker);
    if let Some(games) = read_file(&path)? {
        return Ok(summary(&label, &games));
    }
    let set = format!("set:{}", dir.display());
    let bots = pairing(&store, &*engine, &set, common).await?;
    let work = sets::pairs(&set_games(dir)?, common.games)
        .into_iter()
        .map(|pair| Job {
            seed: pair.seed,
            reference: pair.game,
            color: Color::White,
            window: pair.plies,
            white: bots.white.clone(),
            black: bots.black.clone(),
        })
        .collect();
    let games = play_all(&store, &engine, picker, work, common.jobs, &label).await?;
    write_games(&path, &games)?;
    Ok(summary(&label, &games))
}

/// The names of the result files of a folder, for the report.
pub fn results(dir: &Path) -> Result<BTreeMap<String, Vec<Game>>> {
    let mut found = BTreeMap::new();
    if !dir.exists() {
        return Ok(found);
    }
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if let Some(stem) = name.strip_suffix(".tsv")
            && let Some(games) = read_file(&path)?
        {
            found.insert(stem.to_owned(), games);
        }
    }
    Ok(found)
}
