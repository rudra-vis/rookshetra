//! `coach profile twin` (Step 10as, part 3): the opponents' bot of each level plays a bot made
//! from the player's own moves, every move of those games and of the 100 real ones is judged the
//! same way, and the two are compared. It writes a report, the games as PGN and every judged move
//! as TSV. Never a gate: no row fails the run. Nothing printed or written to the report names a
//! player or a real game, and nothing is saved to the profile tables.

use crate::profile2;
use anyhow::{Context, Result, bail};
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::{self, Counted, HumanError, Progress, SEARCH_DEPTH, SEARCH_NODES, Tier};
use coach_core::human::{Whose, file_line};
use coach_core::human2::speeds::SpeedBot;
use coach_core::human2::{
    self, Profile2,
    check::{self, Row},
    selfplay::{End, Record},
    twin::{self, GameRead, Judged, Pair, Section, TwinRow, Verdict},
};
use coach_core::model::{Color, Eval, GameResult, LOCAL_USER, MapLine, Ply, UserId};
use coach_core::ports::{Engine, Store};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::task::JoinSet;

/// The twin games of each level printed in the report as SAN.
const SHOWN: usize = 3;

#[derive(Debug, Clone)]
pub struct Options {
    /// Twin games of each level.
    pub games: u64,
    /// Games at once.
    pub jobs: usize,
    /// The folder of the PGN and TSV files.
    pub out: PathBuf,
    /// The report to write.
    pub report: PathBuf,
    /// Only search the player's positions and say how many and how long.
    pub search_only: bool,
    pub day: String,
}

fn user() -> UserId {
    UserId(LOCAL_USER.into())
}

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

pub type Answers = HashMap<String, Vec<MapLine>>;

/// A twin game that was played.
struct Played {
    pair: Pair,
    record: Record,
    /// The eval where it stopped, for a game stopped at its length limit.
    last: Option<Eval>,
    seconds: f64,
}

/// What was found for one level.
struct LevelTwin {
    tier: Tier,
    played: Vec<Played>,
    sections: Vec<Section>,
    /// Your bot on your own positions, and the same rows on games it was not built from.
    replay: Vec<Row>,
    held_out: Vec<Row>,
    /// The app's stored accuracy of the level's real games: yours, theirs.
    stored: (f64, f64),
}

/// A judged game, ready to be written out.
pub struct Written {
    pub id: u64,
    pub you: Color,
    pub plies: Vec<Ply>,
    pub judged: Vec<Judged>,
    pub result: &'static str,
}

fn progress_line(p: Progress) {
    if p.done.is_multiple_of(200) || p.done == p.total {
        eprintln!(
            "{} of {} positions ({} searched now)",
            p.done, p.total, p.searched
        );
    }
}

/// Reads the saved search of every ply that needs one into `answers`.
pub async fn saved(store: &SqliteStore, plies: &[Ply], answers: &mut Answers) -> Result<()> {
    for wanted in twin::searches(plies).into_iter().flatten() {
        let key = wanted.key();
        if answers.contains_key(&key) {
            continue;
        }
        let lines = store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
            .ok_or_else(|| text(HumanError::Missing(key.clone())))?;
        answers.insert(key, lines);
    }
    Ok(())
}

/// The twin games of one level, `jobs` at once.
async fn played<E: Engine + 'static>(
    store: &Arc<SqliteStore>,
    engine: &Arc<E>,
    yours: &Arc<Profile2>,
    theirs: &Arc<Profile2>,
    tier: Tier,
    pairs: Vec<Pair>,
    jobs: usize,
) -> Result<Vec<Played>> {
    let mut found = Vec::new();
    let mut running = JoinSet::new();
    let mut pairs = pairs.into_iter();
    loop {
        while running.len() < jobs.max(1) {
            let Some(pair) = pairs.next() else { break };
            let (store, engine) = (store.clone(), engine.clone());
            let (yours, theirs) = (yours.clone(), theirs.clone());
            running.spawn(async move {
                let started = Instant::now();
                let record = twin::play(&*store, &*engine, &yours, &theirs, tier, &pair).await?;
                let last = if record.end == End::Unfinished {
                    twin::last_eval(&*store, &*engine, &record).await?
                } else {
                    None
                };
                Ok::<_, HumanError>(Played {
                    pair,
                    record,
                    last,
                    seconds: started.elapsed().as_secs_f64(),
                })
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        let game = done.map_err(text)?.map_err(text)?;
        eprintln!(
            "{} twin game {}: {} plies {} in {:.0} s",
            tier.label(),
            game.pair.seed,
            game.record.moves.len(),
            game.record.end.label(),
            game.seconds
        );
        found.push(game);
    }
    found.sort_by_key(|g| g.pair.seed);
    Ok(found)
}

pub fn result_of(result: GameResult) -> &'static str {
    match result {
        GameResult::WhiteWins => "1-0",
        GameResult::BlackWins => "0-1",
        GameResult::Draw => "1/2-1/2",
        GameResult::Unfinished => "*",
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let values: Vec<f64> = values.collect();
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

fn pgn(games: &[Written], event: &str) -> String {
    let mut out = String::new();
    for g in games {
        let (white, black) = match g.you {
            Color::White => ("You", "Opponent"),
            Color::Black => ("Opponent", "You"),
        };
        let _ = writeln!(
            out,
            "[Event \"{event}\"]\n[Round \"{}\"]\n[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{}\"]\n",
            g.id, g.result
        );
        let sans: Vec<&str> = g.plies.iter().map(|p| p.san.as_str()).collect();
        let _ = writeln!(out, "{}\n", movetext(&sans, g.result));
    }
    out
}

/// "1. e4 e5 2. Nf3 ... 0-1", for a game from the normal start.
fn movetext(sans: &[&str], result: &str) -> String {
    let mut out = String::new();
    for (number, pair) in (1..).zip(sans.chunks(2)) {
        let _ = write!(out, "{number}. {} ", pair.join(" "));
    }
    out.push_str(result);
    out
}

/// The three TSV files of a set of games, in the columns of `target/queen-probe/`: `real2.tsv`
/// (with the ply after the game id), `probe.tsv`'s CAND rows (with the game id and ply after
/// them, one block for each position, at the first game that reached it) and `searches.tsv`
/// (one line for each block, by its FEN).
/// With `one_side`, only the side that is not `you` was judged: `you`'s moves are written without
/// a grade (a set of outside games, one colour studied).
pub fn tables(games: &[Written], answers: &Answers, one_side: bool) -> Result<[String; 3]> {
    let (mut moves, mut probe, mut searches) = (String::new(), String::new(), String::new());
    let mut positions = HashSet::new();
    for g in games {
        for (ply, (p, j)) in g.plies.iter().zip(&g.judged).enumerate() {
            let who = if j.color == g.you { "me" } else { "opp" };
            let grade = if one_side && j.color == g.you {
                "-"
            } else {
                j.grade.name()
            };
            let _ = writeln!(
                moves,
                "{}\t{}\t{grade}\t{who}\t{}\t{ply}",
                p.fen_before.0, p.uci, g.id
            );
            let (Some(key), Some((turn, _))) = (&j.key, &j.turn) else {
                continue;
            };
            let lines = answers.get(key).context("a judged move has no search")?;
            if !positions.insert(p.fen_before.0.clone()) {
                continue;
            }
            // by the plain FEN, as the scripts look a block up: a search made with the game's
            // moves (a repeated position) is saved here under the position it answers
            searches.push_str(&file_line(&p.fen_before.0, lines));
            let judged =
                human::judge(&p.fen_before, lines).context("a position cannot be judged")?;
            for (rank, c) in judged.moves.iter().enumerate() {
                let Some(found) = turn.moves.iter().find(|m| m.uci == c.uci) else {
                    continue;
                };
                let letter = match found.piece.name() {
                    "knight" => 'N',
                    other => other.chars().next().unwrap_or('?').to_ascii_uppercase(),
                };
                let _ = writeln!(
                    probe,
                    "CAND\t{}\t{rank}\t{}\t{letter}\t{:?}\t{:?}\t{}\t{}\t{ply}",
                    p.fen_before.0,
                    c.uci,
                    c.grade,
                    c.kind,
                    judged.group(),
                    g.id
                );
            }
        }
    }
    Ok([moves, probe, searches])
}

pub fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

fn write_set(out: &Path, set: &str, games: &[Written], answers: &Answers) -> Result<()> {
    write(&out.join(format!("{set}.pgn")), &pgn(games, set))?;
    let [moves, probe, searches] = tables(games, answers, false)?;
    write(&out.join(format!("{set}-real2.tsv")), &moves)?;
    write(&out.join(format!("{set}-probe.tsv")), &probe)?;
    write(&out.join(format!("{set}-searches.tsv")), &searches)
}

/// Everything the report is written from.
struct Found {
    day: String,
    games: u64,
    searched: String,
    yours: Arc<Profile2>,
    theirs: Arc<Profile2>,
    /// Whether the opponents' bot built here equals the profile saved in the database.
    saved: Option<bool>,
    levels: Vec<LevelTwin>,
    seconds: f64,
}

fn number(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_infinite() => "inf".to_owned(),
        Some(v) => format!("{v:.2}"),
        None => "-".to_owned(),
    }
}

fn range(row: &TwinRow) -> String {
    row.range.map_or_else(
        || "-".to_owned(),
        |(low, high)| format!("{}-{}", number(Some(low)), number(Some(high))),
    )
}

fn verdict(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Inside => "inside",
        Verdict::Out => "OUT",
        Verdict::NoCase => "no case",
    }
}

fn row_cells(row: &TwinRow) -> String {
    format!(
        "{} | {} | {} | {} | {}",
        number(row.real),
        number(row.twin),
        number(row.ratio),
        range(row),
        verdict(row.verdict)
    )
}

fn rows_of(level: &LevelTwin, wanted: Verdict) -> Vec<(&str, &TwinRow)> {
    level
        .sections
        .iter()
        .flat_map(|s| s.rows.iter().map(move |r| (s.title.as_str(), r)))
        .filter(|(_, r)| r.verdict == wanted)
        .collect()
}

const HEAD: &str = "| real | twin | twin ÷ real | range of real games | result |";

fn replay_tables(out: &mut String, levels: &[LevelTwin]) {
    out.push_str("\n## Your bot on your own positions\n\nThe replay rows of the opponents' checks table, read on your positions: what you played there against what your bot plays there (20 seeds). Shares in percent. The bar and pass or FAIL are the opponents' check's, printed for comparison; nothing is gated here.\n\n| row | bar |");
    for l in levels {
        let name = l.tier.label();
        let _ = write!(out, " {name}: yours | {name}: bot | {name} |");
    }
    out.push_str("\n| --- | --- |");
    for _ in levels {
        out.push_str(" --- | --- | --- |");
    }
    out.push('\n');
    let first = levels
        .first()
        .map(|l| l.replay.as_slice())
        .unwrap_or_default();
    for (at, row) in first.iter().enumerate() {
        let _ = write!(out, "| {} | {} |", row.name, row.bar.label());
        for l in levels {
            match l.replay.get(at) {
                Some(r) => {
                    let _ = write!(
                        out,
                        " {:.2} | {:.2} | {} |",
                        r.theirs,
                        r.ours,
                        if r.pass { "pass" } else { "FAIL" }
                    );
                }
                None => out.push_str(" - | - | - |"),
            }
        }
        out.push('\n');
    }
    out.push('\n');
    for l in levels {
        let count = |rows: &[Row]| rows.iter().filter(|r| r.pass).count();
        let missed: Vec<String> = l
            .held_out
            .iter()
            .filter(|r| !r.pass)
            .map(|r| format!("{} ({:.2} / {:.2})", r.name, r.theirs, r.ours))
            .collect();
        let _ = writeln!(
            out,
            "- {}: {} of {} rows within the bar; held out (built on one half of the games, read on the other): {} of {}{}{}",
            l.tier.label(),
            count(&l.replay),
            l.replay.len(),
            count(&l.held_out),
            l.held_out.len(),
            if missed.is_empty() { "" } else { "; not: " },
            missed.join(", ")
        );
    }
}

fn render(found: &Found) -> String {
    let mut out = format!(
        "# Step 10as, part 3: twin games\n\n{}: your bot against the opponents' bot, level by level, {} twin games a level. This is **a report, not a gate**: no row fails anything, and no engine was changed. Made by `coach profile twin`.\n\n## Data and times\n\n{}",
        found.day, found.games, found.searched
    );
    for l in &found.levels {
        let seconds = || l.played.iter().map(|g| g.seconds);
        let stopped = l
            .played
            .iter()
            .filter(|g| g.record.end == End::Unfinished)
            .count();
        let _ = writeln!(
            out,
            "- {}: {} twin games, {:.0} plies on average, {stopped} stopped at 300 plies; a game took {:.1} s on average, the longest {:.1} s",
            l.tier.label(),
            l.played.len(),
            mean(l.played.iter().map(|g| g.record.moves.len() as f64)),
            mean(seconds()),
            seconds().fold(0.0, f64::max)
        );
    }
    let _ = writeln!(out, "- the whole run: {:.0} s", found.seconds);
    out.push_str("\n## Your bot\n\nThe same engine, counting your moves. Its counted numbers and top mistake options (made / possible), as `coach profile show` prints a profile:\n\n```\n");
    out.push_str(&profile2::render(&found.yours, true));
    out.push_str("```\n\n## The opponents' bot\n\n");
    let _ = writeln!(
        out,
        "Built here from the same games{}.\n",
        match found.saved {
            Some(true) => "; it equals the profile saved in this database (but for the build day)",
            Some(false) => "; it differs from the profile saved in this database",
            None => "; this database holds no saved profile",
        }
    );
    out.push_str("```\n");
    out.push_str(&profile2::render(&found.theirs, true));
    out.push_str("```\n");
    replay_tables(&mut out, &found.levels);

    out.push_str("\n## Rows that are OUT\n");
    for l in &found.levels {
        let rows = rows_of(l, Verdict::Out);
        let _ = writeln!(
            out,
            "\n### {} ({} rows)\n\n| side and group | row {HEAD}",
            l.tier.label(),
            rows.len()
        );
        out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
        for (title, r) in rows {
            let _ = writeln!(out, "| {title} | {} | {} |", r.name, row_cells(r));
        }
    }
    out.push_str("\n## Rows that agree\n");
    for l in &found.levels {
        let inside = rows_of(l, Verdict::Inside);
        let none = rows_of(l, Verdict::NoCase);
        let _ = writeln!(
            out,
            "\n### {}: {} inside, {} OUT, {} with no case\n",
            l.tier.label(),
            inside.len(),
            rows_of(l, Verdict::Out).len(),
            none.len()
        );
        for section in &l.sections {
            let names: Vec<&str> = section
                .rows
                .iter()
                .filter(|r| r.verdict == Verdict::Inside)
                .map(|r| r.name.as_str())
                .collect();
            if !names.is_empty() {
                let _ = writeln!(out, "- {}: {}", section.title, names.join("; "));
            }
        }
    }

    out.push_str("\n## Full tables\n");
    for l in &found.levels {
        let _ = writeln!(
            out,
            "\n### {}\n\nThe app's stored accuracy of this level's 60 real games, for reference (its own, deeper analysis): you {:.1}, opponents {:.1}.",
            l.tier.label(),
            l.stored.0,
            l.stored.1
        );
        for section in &l.sections {
            let _ = writeln!(
                out,
                "\n#### {}: {}\n\n| row {HEAD}",
                l.tier.label(),
                section.title
            );
            out.push_str("| --- | --- | --- | --- | --- | --- |\n");
            for r in &section.rows {
                let _ = writeln!(out, "| {} | {} |", r.name, row_cells(r));
            }
        }
    }

    out.push_str("\n## Twin games as SAN\n\nThe first three seeds of each level.\n");
    for l in &found.levels {
        let _ = writeln!(out, "\n### {}\n", l.tier.label());
        for g in l.played.iter().take(SHOWN) {
            let sans: Vec<&str> = g.record.san.iter().map(String::as_str).collect();
            let stopped = match (g.record.end, g.last) {
                (End::Unfinished, Some(eval)) => {
                    format!(", stopped there at {eval:?} (White's view)")
                }
                _ => String::new(),
            };
            let _ = writeln!(
                out,
                "- seed {}, your bot {}, {} plies, {:?}{stopped}\n\n  {}",
                g.pair.seed,
                if g.pair.you == Color::White {
                    "White"
                } else {
                    "Black"
                },
                g.record.moves.len(),
                g.record.end,
                movetext(&sans, g.record.end.label())
            );
        }
    }
    out.push_str(METHOD);
    out
}

const METHOD: &str = "
## How it is measured

- Your bot: the engine as after part 2, built by the same counting and calibration from your moves instead of your opponents'. The levels are the same games (ranked by the opponent's accuracy). Its chance of a book move at each move number is counted from your moves; which book move it plays is the engine's rule (an even pick of the app's opening book among the good ones), so it does not copy your openings.
- Twin game k of N takes the level's real game number (k - 1) x 60 / N in ranked order, your colour in it, seed k; it is played to mate, stalemate, a draw rule or 300 plies. No resigning.
- Judged alike, real and twin: a ply is Book by the app's rule (the opening-book match), an only legal move is not searched, every other ply gets the profile's all-moves search. \"Per 100\" rows count those judged moves. Accuracy per game uses all of a side's plies (Book and only moves 100, the others the app's formula on the win chance the search says was given up).
- Per-move rows (accuracy to openings) read a twin game's first P plies, P the plies of its paired real game. Rows marked \"whole game\" and the section \"the whole games\" read all of it.
- Range: 2,000 seeded draws with replacement from the level's real games, as many as the twin games against the 60: the 2.5th to 97.5th percentile of the ratio. A row the real games never show has no ratio: inside only if the twins never show it either. Spreads are the sample standard deviation between games. With about 80 rows a side and level, a few rows fall outside a 95% range by luck alone.
- \"hung, ... takes it\": Step 10aj's Hung a piece moves of a knight, bishop, rook or queen, by the cheapest enemy piece attacking where it landed (as fix3.out reads it).
- Material is a side's pieces in pawns (1, 3, 3, 5, 9) as that move number begins. A game is decided at the move from which one side is 3 pawns or more ahead to the end; never, and its whole length counts. A twin stopped at 300 plies counts your win chance there as your score.
- Files (not committed): PGN and TSV under target/twin/. `*-real2.tsv` is real2.tsv's columns plus the ply (`cut -f1-5` gives real2.tsv's exactly); `*-probe.tsv` holds probe.tsv's CAND rows plus game id and ply, one block per position; `*-searches.tsv` is searches.tsv's format, one line per block under its plain FEN. Twin game ids are 1000, 2000 or 3000 (Easy, Mid, Best) plus the seed.
";

/// The whole run: search the player's positions, build their bot and the opponents', play the
/// twin games, judge everything and write the report and the files. The report is returned.
pub async fn run<E: Engine + 'static>(
    store: Arc<SqliteStore>,
    engine: Arc<E>,
    options: &Options,
) -> Result<String> {
    let started = Instant::now();
    let counted = human::load_counted(&*store, &user()).await.map_err(text)?;
    if counted.len() < human2::LAST_GAMES {
        return Err(text(HumanError::TooFewNew(counted.len())));
    }
    let counted: Vec<Counted> = counted.into_iter().take(human2::LAST_GAMES).collect();

    let clock = Instant::now();
    let yours = human2::made(
        &*store,
        &*engine,
        &user(),
        Whose::Own,
        options.jobs,
        &options.day,
        &progress_line,
    )
    .await
    .map_err(text)?;
    let own_seconds = clock.elapsed().as_secs_f64();
    let mut searched = format!(
        "- your positions in the newest 100 games: {}; searched now: {}; saved before: {}; search and build: {own_seconds:.1} s with {} engines\n",
        yours.positions,
        yours.searched,
        yours.positions - yours.searched,
        options.jobs
    );
    if options.search_only {
        return Ok(searched);
    }
    if options.games == 0 {
        bail!("--games must be 1 or more");
    }
    let clock = Instant::now();
    let theirs = human2::made(
        &*store,
        &*engine,
        &user(),
        Whose::Opponents,
        options.jobs,
        &options.day,
        &progress_line,
    )
    .await
    .map_err(text)?;
    let _ = writeln!(
        searched,
        "- your opponents' positions: {}; searched now: {}; search and build: {:.1} s",
        theirs.positions,
        theirs.searched,
        clock.elapsed().as_secs_f64()
    );
    let saved_profile = match store
        .human2_profile(&user(), SpeedBot::Mixed)
        .await
        .map_err(text)?
    {
        Some(file) => Profile2::parse(&file).ok().map(|mut p| {
            p.built.clone_from(&theirs.profile.built);
            p == theirs.profile
        }),
        None => None,
    };
    let (yours, theirs) = (Arc::new(yours.profile), Arc::new(theirs.profile));

    // the real games, judged once
    let mut answers = Answers::new();
    let mut real = Vec::new();
    for c in &counted {
        saved(&store, &c.game.plies, &mut answers).await?;
        real.push(Written {
            id: u64::try_from(c.id.0).unwrap_or_default(),
            you: c.me,
            plies: c.game.plies.clone(),
            judged: twin::judge_game(&c.game.plies, &answers).map_err(text)?,
            result: result_of(c.game.result),
        });
    }
    let own_games = human::load_games_of(&*store, &user(), Whose::Own)
        .await
        .map_err(text)?;
    let mut own_answers = Answers::new();
    for w in human::wanted_of(&own_games, human2::LAST_GAMES) {
        let key = w.key();
        if let Some(lines) = answers.get(&key) {
            own_answers.insert(key, lines.clone());
        }
    }
    let rolled = human2::faced(&own_games, &own_answers).map_err(text)?;
    eprintln!("reading your bot's rows on games it was not built from");
    let held = check::held_out(&own_games, &own_answers).map_err(text)?;

    let mut levels = Vec::new();
    let mut twins = Vec::new();
    for (tier, held_out) in Tier::ALL.into_iter().zip(held) {
        let pairs = twin::pairs(&counted, tier, options.games);
        let games = played(&store, &engine, &yours, &theirs, tier, pairs, options.jobs).await?;
        let places = human2::tiers_of(&own_games)
            .into_iter()
            .nth(tier.index())
            .unwrap_or_default();
        let real_reads: Vec<GameRead> = places
            .iter()
            .filter_map(|at| Some((counted.get(*at)?, real.get(*at)?)))
            .map(|(c, w)| {
                twin::read(
                    &w.plies,
                    &w.judged,
                    c.me,
                    w.plies.len(),
                    twin::score_of_result(c.game.result, c.me),
                )
            })
            .collect();
        let mut twin_reads = Vec::new();
        for g in &games {
            let plies = twin::plies_of(&g.record.moves).context("a twin move is not legal")?;
            saved(&store, &plies, &mut answers).await?;
            let judged = twin::judge_game(&plies, &answers).map_err(text)?;
            twin_reads.push(twin::read(
                &plies,
                &judged,
                g.pair.you,
                g.pair.plies,
                twin::score_of_end(g.record.end, g.last, g.pair.you),
            ));
            twins.push(Written {
                id: 1000 * (tier.index() as u64 + 1) + g.pair.seed,
                you: g.pair.you,
                plies,
                judged,
                result: g.record.end.label(),
            });
        }
        let stored = |mine: bool| {
            mean(places.iter().filter_map(|at| {
                let c = counted.get(*at)?;
                let color = match (mine, c.me) {
                    (true, me) => me,
                    (false, Color::White) => Color::Black,
                    (false, Color::Black) => Color::White,
                };
                c.stats.accuracy(color)
            }))
        };
        let level_games = check::level_games(&own_games, &rolled, tier);
        let (mine, bot) = check::replayed(&yours, tier, &level_games);
        levels.push(LevelTwin {
            tier,
            sections: twin::sections(&real_reads, &twin_reads),
            replay: check::rows(&mine, &bot),
            held_out,
            stored: (stored(true), stored(false)),
            played: games,
        });
    }

    write_set(&options.out, "real", &real, &answers)?;
    write_set(&options.out, "twin", &twins, &answers)?;
    write(&options.out.join("your-bot.tsv"), &yours.write())?;
    let report = render(&Found {
        day: options.day.clone(),
        games: options.games,
        searched,
        yours,
        theirs,
        saved: saved_profile,
        levels,
        seconds: started.elapsed().as_secs_f64(),
    });
    write(&options.report, &report)?;
    Ok(report)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use coach_core::cards::{GameStats, RULES_VERSION};
    use coach_core::error::EngineError;
    use coach_core::model::{
        Analysis, EngineLine, Eval, Fen, GameResult, Limits, PlyEval, SourceName, StoredGame,
        TimeControl,
    };

    /// Every legal move gets a line, all level.
    pub(crate) struct Flat;

    impl Engine for Flat {
        async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
            Ok(Analysis {
                lines: fen
                    .legal_ucis()
                    .into_iter()
                    .take(usize::from(limits.multipv))
                    .map(|uci| EngineLine {
                        eval: Eval::Cp(20),
                        pv: vec![uci],
                    })
                    .collect(),
            })
        }

        async fn analyse_after(
            &self,
            start: &Fen,
            moves: &[String],
            limits: Limits,
        ) -> Result<Analysis, EngineError> {
            let positions = coach_core::history::replay(start, moves)?;
            self.analyse(positions.last().unwrap_or(start), limits)
                .await
        }
    }

    /// 100 analysed own games in a new database; every third one the player has Black.
    #[allow(clippy::unwrap_used)]
    pub(crate) async fn library(path: &Path) -> SqliteStore {
        let store = SqliteStore::open(path).await.unwrap();
        let as_white = [
            "g1f3", "h7h6", "b1c3", "a7a6", "c3e4", "b7b6", "f3h4", "c7c6",
        ];
        let as_black = [
            "a2a3", "g8f6", "h2h3", "b8c6", "b2b3", "c6e5", "c2c3", "f6h5",
        ];
        for i in 0..100_u32 {
            let black = i % 3 == 0;
            // one game shuffles its knights: its later searches are saved with the moves to them
            let shuffled = [
                "a2a3", "h7h6", "g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6",
            ];
            let moves: Vec<String> = if i == 1 {
                shuffled
            } else if black {
                as_black
            } else {
                as_white
            }
            .iter()
            .map(|m| (*m).to_owned())
            .collect();
            let plies = twin::plies_of(&moves).unwrap();
            let game = StoredGame {
                user: user(),
                source: SourceName::Lichess,
                source_id: format!("g{i}"),
                pgn: String::new(),
                played_at: time::OffsetDateTime::UNIX_EPOCH + time::Duration::minutes(i.into()),
                white: "a secret name".into(),
                black: "another name".into(),
                my_color: Some(if black { Color::Black } else { Color::White }),
                result: GameResult::WhiteWins,
                time_control: TimeControl::Clock {
                    base_secs: 600,
                    increment_secs: 0,
                },
                my_rating: None,
                opening_eco: None,
                details: Default::default(),
                plies,
            };
            let saved = store.save_game(&game).await.unwrap();
            let rows: Vec<PlyEval> = (0..=game.plies.len())
                .map(|p| PlyEval {
                    ply: u32::try_from(p).unwrap(),
                    grade: None,
                    eval: Eval::Cp(30),
                    best_uci: None,
                    pv: Vec::new(),
                    second_best_uci: None,
                    second: None,
                    depth: 16,
                    label: None,
                    with_history: false,
                })
                .collect();
            store.save_ply_evals(saved.id, &rows).await.unwrap();
            let accuracy = f64::from(i);
            let (white, other) = if black {
                (accuracy, 77.0)
            } else {
                (77.0, accuracy)
            };
            let stats = GameStats {
                white_accuracy: Some(white),
                black_accuracy: Some(other),
                white_counts: [0; 10],
                black_counts: [0; 10],
                white_has: 0,
                black_has: 0,
                rules_version: RULES_VERSION,
            };
            store.save_game_stats(saved.id, &stats).await.unwrap();
        }
        store
    }

    fn options(dir: &Path, games: u64, search_only: bool) -> Options {
        Options {
            games,
            jobs: 2,
            out: dir.join("out"),
            report: dir.join("report.md"),
            search_only,
            day: "2026-12-03".to_owned(),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_37_the_search_run_searches_your_positions_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(library(&dir.path().join("coach.db")).await);
        let said = run(
            store.clone(),
            Arc::new(Flat),
            &options(dir.path(), 60, true),
        )
        .await
        .unwrap();
        assert!(
            said.contains("your positions in the newest 100 games: "),
            "{said}"
        );
        assert!(said.contains("searched now: "), "{said}");
        assert!(!dir.path().join("report.md").exists());
        assert!(!dir.path().join("out").exists());
        // again: nothing left to search
        let again = run(store, Arc::new(Flat), &options(dir.path(), 60, true))
            .await
            .unwrap();
        assert!(again.contains("searched now: 0;"), "{again}");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_42_the_run_writes_the_report_and_the_files_and_no_profile() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(library(&dir.path().join("coach.db")).await);
        // s10as_40: rows are far outside here (the fake engine's twins run long), and the run
        // still succeeds: a report, never a gate
        let said = run(
            store.clone(),
            Arc::new(Flat),
            &options(dir.path(), 2, false),
        )
        .await
        .unwrap();
        let report = std::fs::read_to_string(dir.path().join("report.md")).unwrap();
        assert_eq!(said, report);
        for wanted in [
            "a report, not a gate",
            "## Your bot",
            "## Your bot on your own positions",
            "## Rows that are OUT",
            "## Rows that agree",
            "## Full tables",
            "## Twin games as SAN",
            "| OUT |",
            "| inside |",
        ] {
            assert!(report.contains(wanted), "{wanted}\n{report}");
        }
        assert!(!report.contains("GATE") && !report.contains("secret name"));
        let read = |name: &str| std::fs::read_to_string(dir.path().join("out").join(name)).unwrap();
        for set in ["twin", "real"] {
            let moves = read(&format!("{set}-real2.tsv"));
            assert!(moves.lines().count() > 20);
            for line in moves.lines() {
                let cells: Vec<&str> = line.split('\t').collect();
                // fen, move, grade, side, game id, ply
                assert_eq!(cells.len(), 6, "{line}");
                assert!(cells[3] == "me" || cells[3] == "opp");
                cells[4].parse::<u64>().unwrap();
                cells[5].parse::<u32>().unwrap();
            }
            let probe = read(&format!("{set}-probe.tsv"));
            for line in probe.lines() {
                let cells: Vec<&str> = line.split('\t').collect();
                // CAND, fen, rank, move, piece, grade, kind, group, game id, ply
                assert_eq!((cells.len(), cells[0]), (10, "CAND"), "{line}");
                assert!("PNBRQK".contains(cells[4]) && cells[4].len() == 1);
                assert!(cells[6] == "None" || cells[6].starts_with("Some("));
            }
            assert!(!probe.is_empty());
            // the scripts look a block's search up by its plain FEN, also where the game repeated
            let searches = read(&format!("{set}-searches.tsv"));
            let known: HashSet<&str> = searches
                .lines()
                .filter_map(|l| l.split('\t').next())
                .collect();
            assert!(
                probe
                    .lines()
                    .all(|l| l.split('\t').nth(1).is_some_and(|f| known.contains(f)))
            );
            let pgn = read(&format!("{set}.pgn"));
            assert!(!pgn.contains("secret name"));
        }
        // two twin games for each of the three levels, and the 100 real games
        assert_eq!(read("twin.pgn").matches("[Event ").count(), 6);
        assert_eq!(read("real.pgn").matches("[Event ").count(), 100);
        // nothing is written to the app's profile tables
        assert_eq!(
            store
                .human2_profile(&user(), SpeedBot::Mixed)
                .await
                .unwrap(),
            None
        );
    }
}
