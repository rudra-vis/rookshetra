//! `coach profile` for the second human engine (Step 10as): build and show its profile, run the
//! checks table (also the oracle's "Human levels v2"), and play a game. Nothing printed names a
//! player or a game.

use anyhow::{Context, Result, bail};
use coach_adapters::sqlite::SqliteStore;
use coach_adapters::stockfish::StockfishEngine;
use coach_core::human::{
    self, GameClock, HumanError, Progress, SEARCH_DEPTH, SEARCH_NODES, Tier, TierProfile,
};
use coach_core::human2::speeds::SpeedBot;
use coach_core::human2::{
    self, Metrics, Opt, Piece, Profile2, Step, Why, check,
    check::{Pair, Row, SpreadRow},
    selfplay,
    selfplay::Record,
};
use coach_core::levels::{self, SplitMix64};
use coach_core::model::{Color, Fen, LOCAL_USER, MapLine, START_FEN, UserId};
use coach_core::ports::Store;
use coach_core::testing::oracle::report::Check;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::task::JoinSet;

/// Seeded starts of each level for the first moves.
pub const STARTS: u64 = 1_000;
/// The mistake options `show` lists for each level, most often made first.
const TOP_OPTIONS: usize = 12;
/// A think is never shorter than this when a game is played here (the app's reply floor).
const REPLY_FLOOR_MS: u64 = 500;
/// The plies of each self-play game printed beside it, as proof that no two are alike.
const OPENING: usize = 12;

fn user() -> UserId {
    UserId(LOCAL_USER.into())
}

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// The player's own profile in the database, else the one that ships; and whether it is their own.
async fn profile_of(store: &SqliteStore, bot: SpeedBot) -> Result<(Profile2, bool)> {
    match store.human2_profile(&user(), bot).await.map_err(text)? {
        Some(file) => Ok((Profile2::parse(&file).map_err(text)?, true)),
        None => Ok((human2::default_profile().map_err(text)?.clone(), false)),
    }
}

pub async fn build(
    store: &SqliteStore,
    engine: &StockfishEngine,
    bot: SpeedBot,
    out: Option<PathBuf>,
    jobs: usize,
    day: &str,
) -> Result<String> {
    let mut report = String::new();
    let counts = human2::count_speeds(store, &user()).await.map_err(text)?;
    let count = counts.analysed.of(bot);
    if count < human2::LAST_GAMES {
        return Err(text(HumanError::TooFewNew(count)));
    }
    let started = Instant::now();
    let shown = |p: Progress| {
        if p.done.is_multiple_of(200) || p.done == p.total {
            eprintln!(
                "{} of {} positions ({} searched now)",
                p.done, p.total, p.searched
            );
        }
    };
    let made = human2::remake(store, engine, &user(), bot, jobs, day, &shown)
        .await
        .map_err(text)?;
    let _ = writeln!(
        report,
        "bot: {}\npositions of the newest {} games: {}; searched now: {}; saved before: {}\nbuild time: {:.1} s with {jobs} engines",
        bot.label(),
        human2::LAST_GAMES,
        made.positions,
        made.searched,
        made.positions - made.searched,
        started.elapsed().as_secs_f64()
    );
    if let Some(path) = out {
        std::fs::write(&path, made.profile.write())
            .with_context(|| format!("cannot write {}", path.display()))?;
        let _ = writeln!(report, "profile file written: {}", path.display());
    }
    let _ = writeln!(report, "profile saved in the database");
    Ok(report)
}

/// The clock a think is asked for, from milliseconds.
pub fn on_clock(base_ms: u64, inc_ms: u64, left_ms: u64) -> GameClock {
    let secs = |ms: u64| u32::try_from(ms / 1000).unwrap_or(u32::MAX);
    GameClock {
        base_secs: secs(base_ms),
        increment_secs: secs(inc_ms),
        left_ms,
    }
}

fn percent(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

/// The ranks of a level's games.
fn ranks(tier: Tier) -> &'static str {
    match tier {
        Tier::Easy => "ranks 1-60",
        Tier::Mid => "ranks 21-80",
        Tier::Best => "ranks 41-100",
    }
}

fn option_line(
    out: &mut String,
    level: &human2::Level,
    factor: f64,
    all: &human2::AllGames,
    o: &Opt,
    made: u32,
    possible: u32,
) {
    let _ = writeln!(
        out,
        "    {:<46} {:>11}   {}",
        o.label(),
        format!("{made} / {possible}"),
        percent(level.chance(all, factor, *o))
    );
}

fn render_level(out: &mut String, profile: &Profile2, tier: Tier) {
    let level = profile.level(tier);
    let h = &level.habits;
    let c = &level.calib;
    let _ = writeln!(
        out,
        "\n{} ({} by the opponent's accuracy): {} games, {} rolled moves, weak {}",
        tier.label(),
        ranks(tier),
        h.games,
        h.moves,
        percent(level.weak_share())
    );
    let _ = writeln!(
        out,
        "  counted numbers: K {}, d {:.2}, steadiness {}, scale {:.3}",
        c.depth,
        f64::from(c.step) / 100.0,
        c.kappa,
        c.scale
    );
    let [a, b, d, e] = c.danger;
    let _ = writeln!(
        out,
        "  danger factors, pieces in danger 0-1: {a:.2}, 2: {b:.2}, 3: {d:.2}, 4+: {e:.2}"
    );
    let factor = level.factor(&profile.all);
    let mut options: Vec<(&Opt, u32, u32)> = level
        .options
        .iter()
        .map(|(o, t)| (o, t.made, t.possible))
        .collect();
    options.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    let _ = writeln!(
        out,
        "  top mistake options ({} counted)            made / possible   chance",
        options.len()
    );
    for (o, made, possible) in options.into_iter().take(TOP_OPTIONS) {
        option_line(out, level, factor, &profile.all, o, made, possible);
    }
    let mut taken: Vec<(&Opt, u32, u32)> = level
        .options
        .iter()
        .filter(|(o, _)| o.kind.pawn_take().is_some())
        .map(|(o, t)| (o, t.made, t.possible))
        .collect();
    let never = taken.iter().filter(|(_, made, _)| *made == 0).count();
    taken.retain(|(_, made, _)| *made > 0);
    taken.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(y.0)));
    let _ = writeln!(
        out,
        "  every Pawn takes it option that was made   made / possible   chance ({never} more never made)"
    );
    for (o, made, possible) in taken {
        option_line(out, level, factor, &profile.all, o, made, possible);
    }
    for stage in 0..3 {
        let words: Vec<String> = Piece::MOVERS
            .into_iter()
            .filter_map(|p| {
                let w = level.pieces.get(&(stage, p))?;
                Some(format!("{} {:.2}", p.name(), w.ratio()))
            })
            .collect();
        if !words.is_empty() {
            let _ = writeln!(
                out,
                "  good-move piece weights, {}: {}",
                human2::stage_name(stage),
                words.join(", ")
            );
        }
    }
    let grades: Vec<String> = level
        .grades
        .iter()
        .map(|(g, w)| format!("{} {:.2}", g.name(), w.ratio()))
        .collect();
    if !grades.is_empty() {
        let _ = writeln!(out, "  good-move grade weights: {}", grades.join(", "));
    }
    let book: Vec<String> = (1..=8)
        .filter_map(|n| {
            let count = h.book.get(n - 1)?;
            Some(format!(
                "{n}: {} ({}/{})",
                percent(h.book_chance(n as u32)),
                count.hit,
                count.moves
            ))
        })
        .collect();
    let _ = writeln!(out, "  book move at move number  {}", book.join("  "));
    let mut clocks: BTreeMap<(u32, u32), TierProfile> = BTreeMap::new();
    for t in &h.think {
        let own = t.clock.or(profile.clock.filter(|_| t.common));
        clocks
            .entry(own.unwrap_or_default())
            .or_default()
            .think
            .push(*t);
    }
    if clocks.is_empty() {
        let _ = writeln!(out, "  think time: no clocks in these games");
    }
    for ((base, increment), habits) in clocks.iter().rev() {
        let samples: u32 = habits.think.iter().map(|t| t.count).sum();
        let share = f64::from(habits.think_median().unwrap_or(0)) / f64::from(human::SHARE_PARTS);
        let _ = if *base == 0 {
            writeln!(
                out,
                "  think time, clock not kept: median {:.2}% of the base time; {samples} thinks",
                share * 100.0
            )
        } else {
            writeln!(
                out,
                "  think time at {base}+{increment}: median {:.1} s; {samples} thinks",
                share * f64::from(*base)
            )
        };
    }
}

/// The profile as the person reads it.
pub fn render(profile: &Profile2, own: bool) -> String {
    let mut out = format!(
        "{} profile (human levels: new), built {}, from the newest {} analysed games\ngrade rules {}, move facts {}{}; searches: depth {}, {} nodes at most\nmost common time control: {}\n",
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
        render_level(&mut out, profile, tier);
    }
    out
}

pub async fn show(store: &SqliteStore, bot: SpeedBot) -> Result<String> {
    let (profile, own) = profile_of(store, bot).await?;
    Ok(render(&profile, own))
}

/// How many of each the checks play.
#[derive(Debug, Clone, Copy)]
pub struct Sizes {
    pub starts: u64,
    pub games: u64,
    /// Games cut to a real game's length, for the spread report.
    pub spread: u64,
    pub versus: u64,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes {
            starts: STARTS,
            games: selfplay::GAMES,
            spread: check::SPREAD_GAMES,
            versus: selfplay::VERSUS_GAMES,
        }
    }
}

/// What the checks found for one level.
pub struct LevelResult {
    pub tier: Tier,
    /// The opponents on their positions, and the level on the same ones.
    pub real: Metrics,
    pub bot: Metrics,
    pub rows: Vec<Row>,
    pub held_out: Vec<Row>,
    /// The level's games against itself, and what both sides of them did.
    pub games: Vec<Record>,
    pub own: Metrics,
    /// The games cut to real lengths, each with the pair it was cut to, and the spread report
    /// read from them: reported, never part of the gate.
    pub spread_games: Vec<(Pair, Record)>,
    pub spread: Vec<SpreadRow>,
    /// Its games against Stockfish's weakest level.
    pub versus: Vec<Record>,
    pub opponents: Vec<Vec<Step>>,
}

pub struct Checked {
    pub own_profile: bool,
    pub built: String,
    pub sizes: Sizes,
    /// The first moves of each level from the start position, in words.
    pub firsts: Vec<String>,
    pub g4: u32,
    pub levels: Vec<LevelResult>,
}

fn gated(tier: Tier) -> bool {
    tier != Tier::Mid
}

fn side_games(records: &[Record]) -> Vec<Vec<Step>> {
    records
        .iter()
        .flat_map(|r| r.sides.iter())
        .filter(|s| !s.is_empty())
        .cloned()
        .collect()
}

/// Pieces given away in each game, on average, for each piece.
fn given_per_game(games: &[Vec<Step>]) -> String {
    let n = games.len().max(1) as f64;
    Piece::MOVERS
        .into_iter()
        .filter(|p| *p != Piece::King)
        .map(|piece| {
            let found = games
                .iter()
                .flatten()
                .filter(|s| s.given == Some(piece))
                .count();
            format!("{} {:.2}", piece.name(), found as f64 / n)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl Checked {
    fn level(&self, tier: Tier) -> Option<&LevelResult> {
        self.levels.iter().find(|l| l.tier == tier)
    }

    /// Every gated thing that did not hold, in words. Mid is reported only, and so is the spread
    /// report.
    pub fn failures(&self) -> Vec<String> {
        let mut found = Vec::new();
        for level in &self.levels {
            let name = level.tier.label();
            if gated(level.tier) {
                for r in level.rows.iter().filter(|r| !r.pass) {
                    found.push(format!(
                        "{name}: {}: opponents {:.1}, bot {:.1} (bar {})",
                        r.name,
                        r.theirs,
                        r.ours,
                        r.bar.label()
                    ));
                }
            }
            let distinct = selfplay::distinct(&level.games);
            if distinct != level.games.len() {
                found.push(format!(
                    "{name}: only {distinct} of {} self-play games differ",
                    level.games.len()
                ));
            }
        }
        if self.g4 > 0 {
            found.push(format!("1.g4 was played {} times", self.g4));
        }
        if let (Some(easy), Some(best)) = (self.level(Tier::Easy), self.level(Tier::Best))
            && easy.bot.weak() <= best.bot.weak()
        {
            found.push(format!(
                "Easy errs no more than Best: {:.1}% and {:.1}%",
                easy.bot.weak(),
                best.bot.weak()
            ));
        }
        found
    }

    pub fn render(&self) -> String {
        let mut out = format!(
            "{} profile (human levels: new), built {}\nfirst moves as White, {} seeded starts each: {}\n1.g4 played: {} times (it must be 0)\n",
            if self.own_profile {
                "Own"
            } else {
                "Shipped default"
            },
            self.built,
            self.sizes.starts,
            self.firsts.join("; "),
            self.g4
        );
        for level in &self.levels {
            render_checked(&mut out, level);
        }
        let weak: Vec<String> = self
            .levels
            .iter()
            .map(|l| {
                format!(
                    "{} {:.1}% (opponents {:.1}%)",
                    l.tier.label(),
                    l.bot.weak(),
                    l.real.weak()
                )
            })
            .collect();
        let _ = writeln!(out, "\nweak moves, replayed: {}", weak.join(", "));
        for tier in Tier::ALL {
            let Some(l) = self.level(tier) else { continue };
            let _ = writeln!(
                out,
                "{}: {} of {} rows pass{}; spread: {} of {} inside (reported, not gated)",
                tier.label(),
                l.rows.iter().filter(|r| r.pass).count(),
                l.rows.len(),
                if gated(tier) { "" } else { " (reported only)" },
                l.spread.iter().filter(|r| r.inside()).count(),
                l.spread.len()
            );
        }
        let failures = self.failures();
        if failures.is_empty() {
            out.push_str("GATE: passed\n");
        } else {
            let _ = writeln!(out, "GATE: FAILED ({})", failures.len());
            for f in failures {
                let _ = writeln!(out, "  {f}");
            }
        }
        out
    }

    /// The same as one check of the correctness report.
    pub fn oracle_check(&self) -> Check {
        let mut check = Check::new(
            "human-levels-v2",
            "Human levels v2: every replay row of the checks table on Easy and Best (Mid reported; the spread rows reported, not gated), no 1.g4, Easy errs more than Best, and no two self-play games the same",
            "every case",
            Some(1.0),
        );
        let failures = self.failures();
        for level in &self.levels {
            if gated(level.tier) {
                for r in &level.rows {
                    check.count(r.pass, || {
                        format!(
                            "{}: {}: opponents {:.1}, bot {:.1} (bar {})",
                            level.tier.label(),
                            r.name,
                            r.theirs,
                            r.ours,
                            r.bar.label()
                        )
                    });
                }
            }
            check.count(
                selfplay::distinct(&level.games) == level.games.len(),
                || format!("{}: two self-play games are the same", level.tier.label()),
            );
        }
        check.count(self.g4 == 0, || {
            format!("1.g4 was played {} times", self.g4)
        });
        let order = failures.iter().find(|f| f.starts_with("Easy errs no more"));
        check.count(order.is_none(), || order.cloned().unwrap_or_default());
        for line in self.render().lines().filter(|l| !l.trim().is_empty()) {
            check.notes.push(format!("`{}`", line.trim_end()));
        }
        check
    }
}

fn table(out: &mut String, rows: &[Row]) {
    let _ = writeln!(
        out,
        "  {:<54} {:>9} {:>7}  {:<12} result",
        "row", "opponents", "bot", "bar"
    );
    for r in rows {
        let _ = writeln!(
            out,
            "  {:<54} {:>9.2} {:>7.2}  {:<12} {}",
            r.name,
            r.theirs,
            r.ours,
            r.bar.label(),
            if r.pass { "pass" } else { "FAIL" }
        );
    }
}

/// The two pawn-takes-it rows read on games the level was not built from, beside the bar.
fn held_pawn_takes(out: &mut String, held: &[Row]) {
    let words: Vec<String> = held
        .iter()
        .filter(|r| r.name.starts_with("pieces put where a pawn takes them"))
        .map(|r| {
            format!(
                "{}: opponents {:.2}, bot {:.2}",
                r.name.rsplit(", ").next().unwrap_or_default(),
                r.theirs,
                r.ours
            )
        })
        .collect();
    let _ = writeln!(
        out,
        "  held out, pawn takes it per 100 moves: {}",
        words.join("; ")
    );
}

fn spread_table(out: &mut String, level: &LevelResult) {
    let read: usize = level
        .spread_games
        .iter()
        .filter(|(pair, record)| side_of(record, pair).is_some_and(|s| s.len() >= pair.moves))
        .count();
    let _ = writeln!(
        out,
        "  spread between games, reported, not gated: {} games, each paired with a real game of the level by its seed and read over as many moves; {read} of them reached that length",
        level.spread_games.len()
    );
    let _ = writeln!(
        out,
        "  {:<46} {:>9} {:>7} {:>6}  {:<13} result",
        "row", "opponents", "bot", "ratio", "95% range"
    );
    for r in &level.spread {
        let _ = writeln!(
            out,
            "  {:<46} {:>9.2} {:>7.2} {:>6.2}  {:<13} {}",
            r.name,
            r.theirs,
            r.ours,
            r.ratio,
            format!("{:.2}-{:.2}", r.low, r.high),
            if r.inside() { "inside" } else { "OUT" }
        );
    }
}

/// The moves of the side a spread game is read on.
fn side_of<'a>(record: &'a Record, pair: &Pair) -> Option<&'a Vec<Step>> {
    record.sides.get(usize::from(pair.side == Color::Black))
}

fn render_checked(out: &mut String, level: &LevelResult) {
    let name = level.tier.label();
    let _ = writeln!(
        out,
        "\n{name} against its opponents ({}), replayed on their {} positions with {} seeds{}",
        ranks(level.tier),
        level.real.moves.cases,
        check::SEEDS,
        if gated(level.tier) {
            ""
        } else {
            " (reported only)"
        }
    );
    table(out, &level.rows);
    let missed: Vec<String> = level
        .held_out
        .iter()
        .filter(|r| !r.pass)
        .map(|r| format!("{} ({:.1} / {:.1})", r.name, r.theirs, r.ours))
        .collect();
    let _ = writeln!(
        out,
        "  held out, built on one half and read on the other (not gated): {} of {} rows pass{}{}",
        level.held_out.len() - missed.len(),
        level.held_out.len(),
        if missed.is_empty() { "" } else { "; not: " },
        missed.join(", ")
    );
    held_pawn_takes(out, &level.held_out);
    spread_table(out, level);
    let _ = writeln!(
        out,
        "  its own whole games: {} against itself, {} different",
        level.games.len(),
        selfplay::distinct(&level.games)
    );
    let _ = writeln!(
        out,
        "  weak moves in them {:.1}% (opponents {:.1}%)",
        level.own.weak(),
        level.real.weak()
    );
    let _ = writeln!(
        out,
        "  pieces given away per game per side: opponents {}\n                                       bot       {}",
        given_per_game(&level.opponents),
        given_per_game(&side_games(&level.games))
    );
    for r in &level.games {
        let weak: Vec<String> = r
            .sides
            .iter()
            .map(|s| format!("{}/{}", s.iter().filter(|m| m.weak).count(), s.len()))
            .collect();
        let opening: Vec<&str> = r.san.iter().take(OPENING).map(String::as_str).collect();
        let _ = writeln!(
            out,
            "    seed {:>2}: {:>3} plies {:<7} weak W {} B {}  {}",
            r.seed,
            r.moves.len(),
            r.end.label(),
            weak.first().map_or("-", String::as_str),
            weak.get(1).map_or("-", String::as_str),
            opening.join(" ")
        );
    }
    if !level.versus.is_empty() {
        let games = side_games(&level.versus);
        let lost_queen = games
            .iter()
            .filter(|g| g.iter().any(|s| s.given == Some(Piece::Queen)))
            .count();
        let won = level
            .versus
            .iter()
            .filter(|r| {
                let white = !r.sides[0].is_empty();
                r.end == selfplay::End::Won(if white { Color::White } else { Color::Black })
            })
            .count();
        let total: usize = games.iter().flatten().filter(|s| s.given.is_some()).count();
        let _ = writeln!(
            out,
            "  against Stockfish 1320, {} games: won {won}; pieces and pawns given away {total}; per game {}; games with the queen given away: {lost_queen}; resignations: 0 (the bot never resigns)",
            level.versus.len(),
            given_per_game(&games)
        );
    }
}

/// A kind of game the checks play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Played {
    /// A level against itself, with the seed.
    Own(u64),
    /// The level against Stockfish 1320, with the seed.
    Versus(u64),
    /// A level against itself, cut to the length of the real game paired with it.
    Spread(Pair),
}

impl Played {
    fn seed(self) -> u64 {
        match self {
            Played::Own(seed) | Played::Versus(seed) => seed,
            Played::Spread(pair) => pair.seed,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Played::Own(_) => "self-play",
            Played::Versus(_) => "Stockfish",
            Played::Spread(_) => "spread",
        }
    }
}

/// Games played at once: each is its own task, and the engine pool bounds the searches.
async fn played(
    store: &Arc<SqliteStore>,
    engine: &Arc<StockfishEngine>,
    profile: &Arc<Profile2>,
    tier: Tier,
    games: Vec<Played>,
    jobs: usize,
) -> Result<Vec<(Played, Record)>> {
    let mut found = Vec::new();
    let mut running = JoinSet::new();
    let mut games = games.into_iter();
    loop {
        while running.len() < jobs.max(1) {
            let Some(game) = games.next() else { break };
            let (store, engine, profile) = (store.clone(), engine.clone(), profile.clone());
            running.spawn(async move {
                let record = match game {
                    Played::Own(seed) => {
                        selfplay::game(&*store, &*engine, &profile, tier, seed).await
                    }
                    Played::Versus(seed) => {
                        // the colours take turns
                        let bot = if seed % 2 == 1 {
                            Color::White
                        } else {
                            Color::Black
                        };
                        selfplay::versus(&*store, &*engine, &profile, tier, seed, bot).await
                    }
                    Played::Spread(pair) => {
                        selfplay::spread_game(&*store, &*engine, &profile, tier, &pair).await
                    }
                };
                record.map(|r| (game, r))
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let (game, record) = done.map_err(text)?.map_err(text)?;
        eprintln!(
            "{} {} game {}: {} plies {}",
            tier.label(),
            game.name(),
            record.seed,
            record.moves.len(),
            record.end.label()
        );
        found.push((game, record));
    }
    found.sort_by_key(|(game, _)| game.seed());
    Ok(found)
}

/// Runs every check of the table on the player's own profile and games.
pub async fn checked(
    store: Arc<SqliteStore>,
    engine: Arc<StockfishEngine>,
    bot: SpeedBot,
    sizes: Sizes,
    jobs: usize,
) -> Result<Checked> {
    let Some(file) = store.human2_profile(&user(), bot).await.map_err(text)? else {
        bail!(
            "the database has no profile of the new human levels: run `coach profile build` first"
        );
    };
    let profile = Arc::new(Profile2::parse(&file).map_err(text)?);
    let mut games = human::load_games(&*store, &user()).await.map_err(text)?;
    games.retain(|g| bot.takes(g.clock));
    if games.len() < human2::LAST_GAMES {
        return Err(text(HumanError::TooFewNew(games.len())));
    }
    let mut answers = std::collections::HashMap::new();
    for w in human::wanted_of(&games, human2::LAST_GAMES) {
        let key = w.key();
        if let Some(lines) = store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
        {
            answers.insert(key, lines);
        }
    }
    let rolled = human2::faced(&games, &answers).map_err(text)?;
    eprintln!("reading the rows on games the levels were not built from");
    let held = check::held_out(&games, &answers).map_err(text)?;

    let start = Fen(START_FEN.to_owned());
    let lines = start_search(&store, &engine, &start).await?;
    let mut firsts = Vec::new();
    let mut g4 = 0;
    for tier in Tier::ALL {
        let counts = check::first_moves(&profile, tier, &start, &lines, sizes.starts);
        g4 += counts.get("g2g4").copied().unwrap_or(0);
        let mut sorted: Vec<(&String, &u32)> = counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let words: Vec<String> = sorted
            .iter()
            .take(6)
            .map(|(uci, n)| {
                format!(
                    "{} {n}",
                    start.san_of(uci).unwrap_or_else(|| (*uci).clone())
                )
            })
            .collect();
        firsts.push(format!("{}: {}", tier.label(), words.join(", ")));
    }

    let mut levels = Vec::new();
    for (tier, held_out) in Tier::ALL.into_iter().zip(held) {
        let own_games = check::level_games(&games, &rolled, tier);
        let (real, bot) = check::replayed(&profile, tier, &own_games);
        let records: Vec<Record> = played(
            &store,
            &engine,
            &profile,
            tier,
            (1..=sizes.games).map(Played::Own).collect(),
            jobs,
        )
        .await?
        .into_iter()
        .map(|(_, r)| r)
        .collect();
        let own = human2::measure(&[side_games(&records)]);
        let pairs = check::pairs(&games, &rolled, tier, sizes.spread);
        let spread_games: Vec<(Pair, Record)> = played(
            &store,
            &engine,
            &profile,
            tier,
            pairs.into_iter().map(Played::Spread).collect(),
            jobs,
        )
        .await?
        .into_iter()
        .filter_map(|(game, r)| match game {
            Played::Spread(pair) => Some((pair, r)),
            _ => None,
        })
        .collect();
        let read: Vec<Vec<Step>> = spread_games
            .iter()
            .filter_map(|(pair, r)| side_of(r, pair).cloned())
            .collect();
        let opponents = human2::played_steps(&own_games);
        let versus: Vec<Record> = played(
            &store,
            &engine,
            &profile,
            tier,
            (1..=sizes.versus).map(Played::Versus).collect(),
            jobs,
        )
        .await?
        .into_iter()
        .map(|(_, r)| r)
        .collect();
        levels.push(LevelResult {
            tier,
            rows: check::rows(&real, &bot),
            spread: check::spread_report(&opponents, &read),
            spread_games,
            opponents,
            real,
            bot,
            held_out,
            games: records,
            own,
            versus,
        });
    }
    Ok(Checked {
        own_profile: true,
        built: profile.built.clone(),
        sizes,
        firsts,
        g4,
        levels,
    })
}

async fn start_search(
    store: &SqliteStore,
    engine: &StockfishEngine,
    start: &Fen,
) -> Result<Vec<MapLine>> {
    if let Some(lines) = store
        .human_search(START_FEN, SEARCH_DEPTH, SEARCH_NODES)
        .await
        .map_err(text)?
    {
        return Ok(lines);
    }
    let lines = human::search(engine, std::slice::from_ref(start), &[])
        .await
        .map_err(text)?;
    store
        .save_human_search(START_FEN, SEARCH_DEPTH, SEARCH_NODES, &lines)
        .await
        .map_err(text)?;
    Ok(lines)
}

/// One game of a level against itself, as SAN.
pub async fn self_game(
    db: &SqliteStore,
    engine: &StockfishEngine,
    tier: Tier,
    seed: u64,
) -> Result<String> {
    let (profile, own) = profile_of(db, SpeedBot::Mixed).await?;
    let record = selfplay::game(db, engine, &profile, tier, seed)
        .await
        .map_err(text)?;
    Ok(format!(
        "{} against itself ({} profile, seed {seed}), {} plies, {:?}\n{}\n",
        tier.label(),
        if own { "own" } else { "shipped" },
        record.moves.len(),
        record.end,
        record.movetext()
    ))
}

/// One game of a level as Black against Stockfish 1320, with its think times.
pub async fn play(
    store: &SqliteStore,
    engine: &StockfishEngine,
    tier: Tier,
    seed: u64,
    (base, increment): (u64, u64),
    max_plies: usize,
) -> Result<String> {
    let (profile, own) = profile_of(store, SpeedBot::Mixed).await?;
    let stockfish = human::Profile::default();
    let (base_ms, inc_ms) = (base * 1000, increment * 1000);
    let mut rng = SplitMix64::new(seed);
    let mut positions = vec![Fen(START_FEN.to_owned())];
    let mut moves: Vec<String> = Vec::new();
    let mut marks: Vec<human2::Mark> = Vec::new();
    let mut left = base_ms;
    let mut out = format!(
        "{} ({} profile, seed {seed}, {base}+{increment}) as Black against Stockfish 1320 as White\n",
        tier.label(),
        if own { "own" } else { "shipped" },
    );
    for _ in 0..max_plies {
        let Some(fen) = positions.last().cloned() else {
            break;
        };
        if let Some(end) = fen.finished() {
            let _ = writeln!(out, "game over: {end:?}");
            break;
        }
        let started = Instant::now();
        let (uci, note) = if fen.white_to_move() {
            let uci = levels::play_move_after(
                engine,
                &positions,
                &moves,
                levels::FIRST_STOCKFISH,
                &stockfish,
                false,
                &mut rng,
            )
            .await
            .map_err(text)?
            .context("no legal move")?;
            (uci, String::new())
        } else {
            let pick = human2::play(
                engine, &positions, &moves, &marks, &profile, tier, None, true, &mut rng,
            )
            .await
            .map_err(text)?
            .context("no legal move")?;
            marks.push(human2::Mark {
                ply: u32::try_from(moves.len()).unwrap_or(u32::MAX),
                weak: pick.weak,
            });
            let searched = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let think = human::think_of(
                &profile.level(tier).habits,
                profile.clock,
                Some(on_clock(base_ms, inc_ms, left)),
                &mut rng,
            );
            let shown = think.max(REPLY_FLOOR_MS).max(searched);
            left = (left + inc_ms).saturating_sub(shown);
            let why = match pick.why {
                Why::Only => "only move".to_owned(),
                Why::Book => "book move".to_owned(),
                Why::Good => "good move".to_owned(),
                Why::Mistake(kind) => format!("mistake: {}", kind.label()),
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
        };
        let san = fen.san_of(&uci).context("an illegal move was played")?;
        let number = human::move_number(&fen);
        let dots = if fen.white_to_move() { "." } else { "..." };
        let _ = writeln!(out, "{number}{dots} {san}{note}");
        let next = fen.after_uci(&uci).context("an illegal move was played")?;
        moves.push(uci);
        positions.push(next);
    }
    Ok(out)
}

/// Opens the database the checks work on.
pub async fn open_copy(db: &Path) -> Result<SqliteStore> {
    SqliteStore::open(db)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("database {}", db.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::human2::Share;

    /// A level whose spread rows are all far outside, and nothing else wrong.
    fn level(tier: Tier, weak: u32) -> LevelResult {
        let bot = Metrics {
            moves: Share {
                cases: 100,
                hits: weak,
            },
            ..Metrics::default()
        };
        let out = SpreadRow {
            name: "spread of weak moves between games".to_owned(),
            theirs: 10.0,
            ours: 90.0,
            ratio: 9.0,
            low: 0.7,
            high: 1.4,
        };
        LevelResult {
            tier,
            real: bot.clone(),
            bot,
            rows: Vec::new(),
            held_out: Vec::new(),
            games: Vec::new(),
            own: Metrics::default(),
            spread_games: Vec::new(),
            spread: vec![out; 7],
            versus: Vec::new(),
            opponents: Vec::new(),
        }
    }

    #[test]
    fn s10as_32_the_spread_report_never_fails_the_check() {
        let found = Checked {
            own_profile: true,
            built: "2026-12-03".to_owned(),
            sizes: Sizes::default(),
            firsts: Vec::new(),
            g4: 0,
            levels: vec![
                level(Tier::Easy, 40),
                level(Tier::Mid, 35),
                level(Tier::Best, 30),
            ],
        };
        assert_eq!(found.failures(), Vec::<String>::new());
        let report = found.render();
        assert!(
            report.contains(" OUT\n") && report.contains("GATE: passed"),
            "{report}"
        );
        assert!(
            report.contains("spread: 0 of 7 inside (reported, not gated)"),
            "{report}"
        );
        let check = found.oracle_check();
        assert!(check.met(), "{}", check.summary());
        assert!(check.misses.is_empty(), "{:?}", check.misses);
    }
}
