//! `coach profile` (Step 10aj): build the human levels' profile from the last 50 analysed games,
//! print it, check what the three tiers play, or play one game. Every action needs `--db`; none
//! prints a name or a game id.

use crate::{ProfileAction, picks, profile2, twin_report};
use anyhow::{Context, Result, bail};
use coach_adapters::sqlite::SqliteStore;
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::human::{
    self, Profile, Progress, SEARCH_DEPTH, SEARCH_NODES, Tier, TierProfile, Why, check,
};
use coach_core::human2::speeds::SpeedBot;
use coach_core::levels::{self, SplitMix64};
use coach_core::model::{Fen, Finish, LOCAL_USER, MapLine, START_FEN, UserId};
use coach_core::ports::Store;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

/// A think is never shorter than this when a game is played here (the app's reply floor).
const REPLY_FLOOR_MS: u64 = 500;
/// A game printed by `coach profile play` stops here.
const MAX_PLIES: usize = 160;

pub fn run(action: ProfileAction) -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("coach profile: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(go(action)) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach profile: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn user() -> UserId {
    UserId(LOCAL_USER.into())
}

pub(crate) async fn open(db: &Path) -> Result<SqliteStore> {
    SqliteStore::open(db)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("database {}", db.display()))
}

pub(crate) fn engine(config: &Path, pool: usize) -> Result<StockfishEngine> {
    let (config, _) = crate::doctor::load_config(config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", config.display()))?;
    let mut sf = StockfishConfig::new(&config.stockfish_path);
    sf.pool_size = pool.max(1);
    sf.search_timeout = std::time::Duration::from_secs(300);
    Ok(StockfishEngine::new(sf))
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// The profile in the database, else the one that ships; and whether it is the player's own.
async fn profile_of(store: &SqliteStore) -> Result<(Profile, bool)> {
    match store.human_profile(&user()).await.map_err(text)? {
        Some(file) => Ok((Profile::parse(&file).map_err(text)?, true)),
        None => Ok((human::default_profile().map_err(text)?.clone(), false)),
    }
}

const AJ: &str = "10aj";

fn tier_of(name: &str) -> Result<Tier> {
    Tier::from_name(name).context("the tier is easy, mid or best")
}

fn bot_of(name: &str) -> Result<SpeedBot> {
    SpeedBot::from_text(name).context("the speed is bullet, blitz, rapid, classical or mixed")
}

fn clock_of(clock: &str) -> Result<(u64, u64)> {
    clock
        .split_once('+')
        .and_then(|(b, i)| Some((b.parse::<u64>().ok()?, i.parse::<u64>().ok()?)))
        .context("the clock looks like 600+0")
}

async fn go(action: ProfileAction) -> Result<String> {
    match action {
        ProfileAction::Build {
            db,
            engine: which,
            speed,
            searches,
            out,
            record,
            jobs,
            config,
        } => {
            if which == AJ {
                return build(&db, searches.as_deref(), out, record, jobs, &config).await;
            }
            if record.is_some() {
                bail!("--record is the 10aj oracle's file: use it with --engine 10aj");
            }
            let store = open(&db).await?;
            let mut report = String::new();
            if let Some(file) = searches {
                let (new, known) = import(&store, &read(&file)?).await?;
                let _ = writeln!(
                    report,
                    "saved searches loaded from the file: {new} new, {known} already there"
                );
            }
            let engine = engine(&config, jobs)?;
            report.push_str(
                &profile2::build(&store, &engine, bot_of(&speed)?, out, jobs, &today()).await?,
            );
            Ok(report)
        }
        ProfileAction::Show {
            db,
            engine: which,
            speed,
        } => {
            let store = open(&db).await?;
            if which == AJ {
                let (profile, own) = profile_of(&store).await?;
                return Ok(render(&profile, own));
            }
            profile2::show(&store, bot_of(&speed)?).await
        }
        ProfileAction::Check {
            db,
            engine: which,
            speed,
            searches,
            seeds,
            games,
            spread,
            versus,
            jobs,
            config,
        } => {
            if which == AJ {
                return checks(&db, searches.as_deref(), seeds, &config).await;
            }
            if searches.is_some() {
                bail!("--searches is for --engine 10aj");
            }
            let store = Arc::new(open(&db).await?);
            let engine = Arc::new(engine(&config, jobs)?);
            let sizes = profile2::Sizes {
                starts: seeds,
                games,
                spread,
                versus,
            };
            let found = profile2::checked(store, engine, bot_of(&speed)?, sizes, jobs).await?;
            let out = found.render();
            if !found.failures().is_empty() {
                bail!("a check failed\n{out}");
            }
            Ok(out)
        }
        ProfileAction::Speeds { db, draws } => {
            let store = open(&db).await?;
            crate::speeds_report::run(&store, draws).await
        }
        ProfileAction::Picks { action } => picks::go(action).await,
        ProfileAction::Twin {
            db,
            games,
            search_only,
            out,
            report,
            jobs,
            config,
        } => {
            let store = Arc::new(open(&db).await?);
            let engine = Arc::new(engine(&config, jobs)?);
            let options = twin_report::Options {
                games,
                jobs,
                out,
                report,
                search_only,
                day: today(),
            };
            twin_report::run(store, engine, &options).await
        }
        ProfileAction::PickCheck { db, out } => {
            let store = open(&db).await?;
            crate::pick_check::run(&store, &out, &today()).await
        }
        ProfileAction::Play {
            db,
            engine: which,
            tier,
            seed,
            clock,
            selfplay,
            config,
        } => {
            let tier = tier_of(&tier)?;
            if which == AJ {
                if selfplay {
                    bail!("--selfplay is for the new levels");
                }
                return play(&db, tier, seed, &clock, &config).await;
            }
            let store = open(&db).await?;
            let engine = engine(&config, 2)?;
            if selfplay {
                profile2::self_game(&store, &engine, tier, seed).await
            } else {
                profile2::play(&store, &engine, tier, seed, clock_of(&clock)?, MAX_PLIES).await
            }
        }
    }
}

/// Saves every search of a file the database does not have yet; how many were new.
async fn import(store: &SqliteStore, file: &str) -> Result<(usize, usize)> {
    let (mut new, mut known) = (0, 0);
    for (key, lines) in human::saved_file(file) {
        if store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
            .is_some()
        {
            known += 1;
        } else {
            store
                .save_human_search(&key, SEARCH_DEPTH, SEARCH_NODES, &lines)
                .await
                .map_err(text)?;
            new += 1;
        }
    }
    Ok((new, known))
}

pub(crate) fn today() -> String {
    coach_adapters::clock::today().to_string()
}

async fn build(
    db: &Path,
    searches: Option<&Path>,
    out: Option<PathBuf>,
    record: Option<PathBuf>,
    jobs: usize,
    config: &Path,
) -> Result<String> {
    let store = open(db).await?;
    let mut report = String::new();
    if let Some(file) = searches {
        let (new, known) = import(&store, &read(file)?).await?;
        let _ = writeln!(
            report,
            "saved searches loaded from the file: {new} new, {known} already there"
        );
    }
    let games = human::load_games(&store, &user()).await.map_err(text)?;
    let _ = writeln!(report, "analysed own games: {}", games.len());
    let engine = engine(config, jobs)?;
    let started = Instant::now();
    let shown = |p: Progress| {
        if p.done.is_multiple_of(100) || p.done == p.total {
            eprintln!(
                "{} of {} positions ({} searched now)",
                p.done, p.total, p.searched
            );
        }
    };
    let made = human::remake(&store, &engine, &user(), jobs, &today(), &shown)
        .await
        .map_err(text)?;
    let seconds = started.elapsed().as_secs_f64();
    let _ = writeln!(
        report,
        "positions of the newest 50 games: {}; searched now: {}; saved before: {}\nbuild time: {seconds:.1} s with {jobs} engines",
        made.positions,
        made.searched,
        made.positions - made.searched
    );
    if let Some(path) = out {
        std::fs::write(&path, made.profile.write())
            .with_context(|| format!("cannot write {}", path.display()))?;
        let _ = writeln!(report, "profile file written: {}", path.display());
    }
    if let Some(path) = record {
        let mut file = String::new();
        let mut seen = 0;
        let start = Fen(START_FEN.to_owned());
        let mut wanted: Vec<String> = vec![start.0.clone()];
        wanted.extend(human::wanted(&games).iter().map(|w| w.key()));
        for key in wanted {
            let lines = match store
                .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
                .await
                .map_err(text)?
            {
                Some(lines) => lines,
                None => {
                    let lines = human::search(&engine, std::slice::from_ref(&start), &[])
                        .await
                        .map_err(text)?;
                    store
                        .save_human_search(&key, SEARCH_DEPTH, SEARCH_NODES, &lines)
                        .await
                        .map_err(text)?;
                    lines
                }
            };
            file.push_str(&human::file_line(&key, &lines));
            seen += 1;
        }
        std::fs::write(&path, file).with_context(|| format!("cannot write {}", path.display()))?;
        let _ = writeln!(report, "{seen} searches recorded: {}", path.display());
    }
    let _ = writeln!(report, "profile saved in the database");
    Ok(report)
}

fn percent(part: u32, whole: u32) -> String {
    if whole == 0 {
        "-".to_owned()
    } else {
        format!("{:.1}%", f64::from(part) * 100.0 / f64::from(whole))
    }
}

fn render_tier(out: &mut String, tier: Tier, t: &TierProfile, profile: &Profile) {
    let _ = writeln!(
        out,
        "\n{} ({} games, {} moves, good-or-better {})",
        tier.label(),
        t.games,
        t.moves,
        percent(t.good, t.moves)
    );
    let _ = writeln!(out, "  position group             moves   good  share");
    for (g, c) in t.groups.iter().enumerate() {
        let used = if c.moves < human::MIN_GROUP_MOVES {
            format!(
                "  under {}: uses the tier share {}",
                human::MIN_GROUP_MOVES,
                percent(t.good, t.moves)
            )
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "  {:<24} {:>6} {:>6}  {:>6}{used}",
            human::group_name(g),
            c.moves,
            c.hit,
            percent(c.hit, c.moves)
        );
    }
    let weak: u32 = t.kinds.iter().sum();
    let _ = writeln!(out, "  weak moves by kind        count  share");
    for (kind, n) in human::Kind::ALL.into_iter().zip(t.kinds) {
        let _ = writeln!(
            out,
            "  {:<24} {n:>6}  {:>6}",
            kind.label(),
            percent(n, weak)
        );
    }
    let book: Vec<String> = t
        .book
        .iter()
        .enumerate()
        .take(8)
        .map(|(i, c)| {
            format!(
                "{}: {} ({}/{})",
                i + 1,
                percent(c.hit, c.moves),
                c.hit,
                c.moves
            )
        })
        .collect();
    let _ = writeln!(out, "  book move at move number  {}", book.join("  "));
    let samples: u32 = t.think.iter().map(|s| s.count).sum();
    match (t.think_median(), profile.clock) {
        (Some(share), clock) => {
            let seconds = clock.map_or_else(String::new, |(base, _)| {
                format!(
                    " = {:.1} s of a {base} s game",
                    f64::from(share) / f64::from(human::SHARE_PARTS) * f64::from(base)
                )
            });
            let _ = writeln!(
                out,
                "  think time: median {:.2}% of the base time{seconds}; {samples} thinks",
                f64::from(share) / f64::from(human::SHARE_PARTS) * 100.0
            );
        }
        (None, _) => {
            let _ = writeln!(out, "  think time: no clocks in these games");
        }
    }
}

/// The profile as the person reads it.
pub fn render(profile: &Profile, own: bool) -> String {
    let mut out = format!(
        "{} profile, built {}, from the newest {} analysed games\ngrade rules {}, move facts {}{}; searches: depth {}, {} nodes at most\nmost common time control: {}\n",
        if own { "Own" } else { "Shipped default" },
        if profile.built.is_empty() {
            "-"
        } else {
            &profile.built
        },
        profile.games,
        profile.rules_version,
        profile.facts_version,
        if profile.outdated() {
            " (OUTDATED: remake it)"
        } else {
            ""
        },
        profile.depth,
        profile.nodes,
        profile
            .clock
            .map_or_else(|| "-".to_owned(), |(b, i)| format!("{b}+{i}")),
    );
    for tier in Tier::ALL {
        render_tier(&mut out, tier, profile.tier(tier), profile);
    }
    out
}

/// The position of a saved search key.
fn fen_of(key: &str) -> Fen {
    Fen(key.split(" after ").next().unwrap_or(key).to_owned())
}

async fn checks(db: &Path, searches: Option<&Path>, seeds: u64, config: &Path) -> Result<String> {
    let store = open(db).await?;
    let (profile, own) = profile_of(&store).await?;
    let positions: Vec<(Fen, Vec<MapLine>)> = match searches {
        Some(file) => human::saved_file(&read(file)?)
            .into_iter()
            .map(|(key, lines)| (fen_of(&key), lines))
            .collect(),
        None => {
            let games = human::load_games(&store, &user()).await.map_err(text)?;
            let mut found = Vec::new();
            for w in human::wanted(&games) {
                if let Some(lines) = store
                    .human_search(&w.key(), SEARCH_DEPTH, SEARCH_NODES)
                    .await
                    .map_err(text)?
                    && let Some(fen) = w.positions.last()
                {
                    found.push((fen.clone(), lines));
                }
            }
            found
        }
    };
    let start = Fen(START_FEN.to_owned());
    let lines = match store
        .human_search(START_FEN, SEARCH_DEPTH, SEARCH_NODES)
        .await
        .map_err(text)?
    {
        Some(lines) => lines,
        None => {
            let lines = human::search(&engine(config, 1)?, std::slice::from_ref(&start), &[])
                .await
                .map_err(text)?;
            store
                .save_human_search(START_FEN, SEARCH_DEPTH, SEARCH_NODES, &lines)
                .await
                .map_err(text)?;
            lines
        }
    };
    let mut out = format!(
        "{} profile; first moves as White from the start position, {seeds} seeded starts for each tier, no book line:\n",
        if own { "own" } else { "shipped default" }
    );
    let mut g4 = 0;
    for tier in Tier::ALL {
        let counts = check::first_moves(profile.tier(tier), &start, &lines, seeds);
        let mut sorted: Vec<(&String, &u32)> = counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let words: Vec<String> = sorted
            .iter()
            .map(|(uci, n)| {
                format!(
                    "{} {n}",
                    start.san_of(uci).unwrap_or_else(|| (*uci).clone())
                )
            })
            .collect();
        let _ = writeln!(out, "  {:<5} {}", tier.label(), words.join(", "));
        g4 += counts.get("g2g4").copied().unwrap_or(0);
    }
    let _ = writeln!(out, "  1.g4 played: {g4} times (it must be 0)");
    let shares = check::non_good_shares(&profile, &positions);
    let _ = writeln!(
        out,
        "\nshare of moves that are not good-or-better, one seeded move for each of {} saved opponent positions:",
        positions.len()
    );
    for (tier, share) in Tier::ALL.into_iter().zip(shares) {
        let real = 100.0 - profile.tier(tier).good_share() * 100.0;
        let _ = writeln!(
            out,
            "  {:<5} {:.1}%   (the tier's real opponents: {real:.1}%)",
            tier.label(),
            share * 100.0
        );
    }
    let ok = shares.first() > shares.get(2);
    let _ = writeln!(out, "  Easy above Best: {}", if ok { "yes" } else { "NO" });
    if g4 > 0 || !ok {
        bail!("a check failed\n{out}");
    }
    Ok(out)
}

/// "1. e4 e5", numbers on White's moves and after a pause.
fn numbered(fen: &Fen, san: &str) -> String {
    let number = human::move_number(fen);
    if fen.white_to_move() {
        format!("{number}. {san}")
    } else {
        format!("{number}... {san}")
    }
}

async fn play(db: &Path, tier: Tier, seed: u64, clock: &str, config: &Path) -> Result<String> {
    let store = open(db).await?;
    let (profile, own) = profile_of(&store).await?;
    let (base, increment) = clock_of(clock)?;
    let (base_ms, inc_ms) = (base * 1000, increment * 1000);
    let engine = engine(config, 2)?;
    let mut rng = SplitMix64::new(seed);
    let mut positions = vec![Fen(START_FEN.to_owned())];
    let mut moves: Vec<String> = Vec::new();
    let mut left = base_ms;
    let mut out = format!(
        "{} ({} profile, seed {seed}, {clock}) as Black against Stockfish 1320 as White\n",
        tier.label(),
        if own { "own" } else { "shipped" },
    );
    for _ in 0..MAX_PLIES {
        let Some(fen) = positions.last().cloned() else {
            break;
        };
        if let Some(end) = fen.finished() {
            let _ = writeln!(
                out,
                "game over: {}",
                match end {
                    Finish::Win(c) => format!("{c:?} wins"),
                    Finish::Draw => "draw".to_owned(),
                }
            );
            break;
        }
        let started = Instant::now();
        let bot = !fen.white_to_move();
        let (uci, note) = if bot {
            let pick = human::play(&engine, &positions, &moves, &profile, tier, true, &mut rng)
                .await
                .map_err(text)?
                .context("no legal move")?;
            let searched = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let think = human::think_ms(
                &profile,
                tier,
                Some(profile2::on_clock(base_ms, inc_ms, left)),
                &mut rng,
            );
            let shown = think.max(REPLY_FLOOR_MS).max(searched);
            left = (left + inc_ms).saturating_sub(shown);
            let why = match pick.why {
                Why::Only => "only move".to_owned(),
                Why::Book => "book move".to_owned(),
                Why::Good => "good move".to_owned(),
                Why::Mistake(kind) => format!("mistake: {}", kind.label()),
                Why::Inaccuracy => "inaccuracy".to_owned(),
                Why::Fallback => "no other choice".to_owned(),
            };
            (
                pick.uci,
                format!(
                    "   <- {}: {why}; think {:.1} s (search {:.1} s), clock left {:.0} s",
                    tier.label(),
                    shown as f64 / 1000.0,
                    searched as f64 / 1000.0,
                    left as f64 / 1000.0
                ),
            )
        } else {
            let uci = levels::play_move_after(
                &engine,
                &positions,
                &moves,
                levels::FIRST_STOCKFISH,
                &profile,
                false,
                &mut rng,
            )
            .await
            .map_err(text)?
            .context("no legal move")?;
            (uci, String::new())
        };
        let san = fen.san_of(&uci).context("an illegal move was played")?;
        let _ = writeln!(out, "{}{note}", numbered(&fen, &san));
        let next = fen.after_uci(&uci).context("an illegal move was played")?;
        moves.push(uci);
        positions.push(next);
    }
    Ok(out)
}
