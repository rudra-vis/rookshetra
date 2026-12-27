//! `coach oracle` (`make oracle`): the chess correctness check run live (Step 10al). Every kind
//! of number the app shows is compared with an outside reference, and the report is written to
//! `docs/evidence/oracle-report.md`. With `--record` the corpus is picked from the sources and
//! saved, with every engine answer, as the fixtures `cargo test` replays offline.

pub(crate) mod corpus;
pub mod pack;
pub(crate) mod sources;

use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_adapters::syzygy::{Downloader, SyzygyTables};
use coach_core::grades::GradedMove;
use coach_core::model::{Eval, Fen, Limits, MapLine, Strength};
use coach_core::ports::{Engine, Tablebase};
use coach_core::puzzles::Options;
use coach_core::testing::oracle::counting::{
    control_checks, exchange_checks, parse_perft, perft_check,
};
use coach_core::testing::oracle::engine_checks::{
    HINT_DEPTH, ScoreCase, checker_check, hint_check, keeps_win_check, looks_check,
    looks_offline_checks, parse_scores, scores_check, threat_check, write_scores,
};
use coach_core::testing::oracle::facts;
use coach_core::testing::oracle::fixtures::{
    Answers, LichessGame, POSITION_SEED, POSITIONS, Puzzle, Recorded, Recorder, fill_answers,
    parse_answers, parse_games, parse_puzzles, positions, write_answers, write_games,
    write_puzzles,
};
use coach_core::testing::oracle::lichess::{
    self, Analysed, accuracy_check, accuracy_gap, grade_gaps, judgment_check,
};
use coach_core::testing::oracle::report::{Check, markdown};
use coach_core::testing::oracle::tables::{self, Answer, estimate_check, tablebase_check};
use sources::{PUZZLE_DB, PlainEngine, Web, each_puzzle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

/// The depth of a game review in the app.
const REVIEW_DEPTH: u8 = 16;
/// The depth of the second look at a hint or threat miss.
const SECOND_LOOK: u8 = 20;
/// The depth of the third opinion on a move the two engines score differently.
const DEEP_REVIEW: u8 = 22;
/// Positions of four pieces or fewer that are replayed offline with the small table files.
const REPLAY_TABLES: usize = 100;
/// Positions of five pieces or fewer compared live.
const LIVE_TABLES: usize = 500;
/// Engine processes at once.
const POOL: usize = 4;

pub struct Args {
    pub record: bool,
    /// Keep the corpus and add only the engine answers it lacks (Step 10ak).
    pub fill: bool,
    /// Only the puzzle checks, and the answers they lack (Step 10ap).
    pub puzzles_only: bool,
    pub fixtures: PathBuf,
    pub work: PathBuf,
    pub report: PathBuf,
    pub config: PathBuf,
    /// A database with the player's analysed games and their profile of the new human levels.
    pub db: Option<PathBuf>,
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

fn said(check: &Check) {
    let verdict = match (check.needed, check.met()) {
        (None, _) => "reported",
        (Some(_), true) => "met",
        (Some(_), false) => "MISSED",
    };
    println!("{:<22} {:<28} {verdict}", check.id, check.result());
}

/// Today, as `2026-11-26`.
fn today() -> String {
    time::OffsetDateTime::now_utc().date().to_string()
}

/// "Human levels v2": needs the player's games, so it is only reported as not run without a
/// database (a copy, never the app's own).
async fn human_second(args: &Args, cfg: &StockfishConfig) -> Result<Check> {
    let Some(db) = &args.db else {
        let mut check = Check::new(
            "human-levels-v2",
            "Human levels v2: not run, it needs --db with the player's analysed games and profile",
            "",
            None,
        );
        check.skip("no database named");
        return Ok(check);
    };
    let store = std::sync::Arc::new(crate::profile2::open_copy(db).await?);
    let mut cfg = cfg.clone();
    cfg.pool_size = POOL;
    cfg.search_timeout = std::time::Duration::from_secs(300);
    let engine = std::sync::Arc::new(StockfishEngine::new(cfg));
    let sizes = crate::profile2::Sizes::default();
    let found = crate::profile2::checked(
        store,
        engine,
        coach_core::human2::speeds::SpeedBot::Mixed,
        sizes,
        POOL,
    )
    .await?;
    print!("{}", found.render());
    Ok(found.oracle_check())
}

/// The recorded puzzles are still the database's rows.
fn puzzle_rows_check(database: &Path, puzzles: &[Puzzle]) -> Result<Check> {
    let mut wanted: HashMap<&str, &Puzzle> = puzzles.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut check = Check::new(
        "corpus-puzzles",
        "The recorded puzzles are the database's rows today",
        "100%",
        Some(1.0),
    );
    let mut changed = Vec::new();
    each_puzzle(database, |row| {
        if let Some(mine) = wanted.remove(row.puzzle.id.as_str()) {
            let same = mine.fen == row.puzzle.fen && mine.moves == row.puzzle.moves;
            changed.push((same, mine.id.clone()));
        }
    })?;
    for (same, id) in changed {
        check.count(same, || format!("puzzle {id} changed in the database"));
    }
    for id in wanted.keys() {
        check.count(false, || {
            format!("puzzle {id} is no longer in the database")
        });
    }
    Ok(check)
}

/// The recorded games are still what Lichess exports.
async fn games_check(web: &Web, games: &[LichessGame]) -> Result<Check> {
    let mut check = Check::new(
        "corpus-games",
        "The recorded games are what Lichess exports today",
        "",
        None,
    );
    for game in games {
        let now = web.game(&game.id).await?;
        check.count(now.as_ref() == Some(game), || {
            format!(
                "game {}: Lichess's export differs from the recording (analysed again?)",
                game.id
            )
        });
    }
    Ok(check)
}

async fn scores<E: Engine>(
    engine: &E,
    program: &Path,
    positions: &[Fen],
) -> Result<(Check, Vec<ScoreCase>, String)> {
    let mut plain = PlainEngine::start(program)?;
    let mut cases = Vec::new();
    let mut app = Vec::new();
    for (i, fen) in positions.iter().enumerate() {
        // every fifth position with two lines, as a game review asks
        let multipv = if i % 5 == 0 { 2 } else { 1 };
        cases.push(ScoreCase {
            fen: fen.clone(),
            multipv,
            output: plain.search(fen, HINT_DEPTH, multipv)?,
        });
        let answer = engine
            .analyse(
                fen,
                Limits {
                    depth: HINT_DEPTH,
                    multipv,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await?;
        app.push(Some(answer.lines));
    }
    let check = scores_check(
        "app-scores",
        "Scores: what the app reads from Stockfish, against plain Stockfish asked directly",
        &cases,
        &app,
    );
    Ok((check, cases, plain.name.clone()))
}

/// Plain Stockfish on each position, two lines, as the only-move check reads them.
fn only_moves(program: &Path, positions: &[Fen]) -> Result<Vec<ScoreCase>> {
    let mut plain = PlainEngine::start(program)?;
    positions
        .iter()
        .map(|fen| {
            Ok(ScoreCase {
                fen: fen.clone(),
                multipv: facts::ONLY_MOVE_LINES,
                output: plain.search(fen, facts::ONLY_MOVE_DEPTH, facts::ONLY_MOVE_LINES)?,
            })
        })
        .collect()
}

/// Every game analysed by the app's own pipeline, four at a time (one engine each), in the
/// games' order.
async fn analyse_all<E: Engine>(engine: &E, games: &[LichessGame]) -> Result<Vec<Analysed>> {
    let one = |game| lichess::analyse(engine, game, REVIEW_DEPTH);
    let mut done = Vec::with_capacity(games.len());
    // as_chunks splits a slice into arrays of a fixed size and what is left over
    let (fours, rest) = games.as_chunks::<POOL>();
    for [a, b, c, d] in fours {
        let (a, b, c, d) = tokio::join!(one(a), one(b), one(c), one(d));
        done.extend([a?, b?, c?, d?]);
        println!("analysed {} of {} games", done.len(), games.len());
    }
    for game in rest {
        done.push(one(game).await?);
    }
    Ok(done)
}

/// Every position searched as the human levels search it (every legal move, depth 12, the node
/// cap), four at a time.
async fn human_searches<E: Engine>(engine: &E, fens: &[Fen]) -> Result<Vec<Vec<MapLine>>> {
    async fn one<E: Engine>(engine: &E, fen: &Fen) -> Result<Vec<MapLine>> {
        coach_core::human::search(engine, std::slice::from_ref(fen), &[])
            .await
            .map_err(|e| anyhow::anyhow!("{e} in {}", fen.0))
    }
    let mut done = Vec::with_capacity(fens.len());
    // as_chunks splits a slice into arrays of a fixed size and what is left over
    let (fours, rest) = fens.as_chunks::<POOL>();
    for [a, b, c, d] in fours {
        let (a, b, c, d) = tokio::join!(
            one(engine, a),
            one(engine, b),
            one(engine, c),
            one(engine, d)
        );
        done.extend([a?, b?, c?, d?]);
        if done.len() % 100 < POOL {
            println!(
                "human levels: searched {} of {} positions",
                done.len(),
                fens.len()
            );
        }
    }
    for fen in rest {
        done.push(one(engine, fen).await?);
    }
    Ok(done)
}

/// A game with Lichess's numbers, the app's rows for it and the app's grades.
type Graded<'a, 'b> = (&'a LichessGame, &'b Analysed, Vec<GradedMove>);

fn gaps<'a>(list: &[Graded<'a, '_>]) -> Vec<(&'a LichessGame, Vec<GradedMove>)> {
    list.iter()
        .map(|(g, _, graded)| (*g, graded.clone()))
        .collect()
}

fn lichess_checks(games: &[LichessGame], ours: &[Analysed]) -> Vec<Check> {
    let mine: Vec<_> = games
        .iter()
        .zip(ours)
        .map(|(g, a)| (g, a, lichess::app_grades(a)))
        .collect();
    let theirs: Vec<(&LichessGame, Analysed)> = games
        .iter()
        .filter_map(|g| lichess::lichess_rows(g).map(|a| (g, a)))
        .collect();
    let on_their_scores: Vec<_> = theirs
        .iter()
        .map(|(g, a)| (*g, a, lichess::app_grades(a)))
        .collect();
    vec![
        judgment_check(games),
        accuracy_check(games),
        accuracy_gap(
            "accuracy-app",
            "Accuracy as the app shows it (its engine, its settings) next to Lichess's number",
            &gaps(&mine),
        ),
        accuracy_gap(
            "accuracy-rules",
            "Accuracy with the app's settings on Lichess's own scores: the part that is the formula",
            &gaps(&on_their_scores),
        ),
        grade_gaps(
            "grades-app",
            "Move grades as the app shows them next to Lichess's judgments (moves two or more steps apart are listed)",
            &mine,
        ),
        grade_gaps(
            "grades-rules",
            "The app's grade rules on Lichess's own scores: the part that is the rules",
            &on_their_scores,
        ),
    ]
}

struct TableRun {
    checks: Vec<Check>,
    replay: Vec<Answer>,
    live: Vec<Answer>,
}

async fn ask_all(web: &Web, positions: &[Fen]) -> Result<Vec<Answer>> {
    let mut out = Vec::new();
    for (i, fen) in positions.iter().enumerate() {
        out.push(Answer {
            fen: fen.clone(),
            category: web.tablebase_category(fen).await?,
        });
        if (i + 1) % 100 == 0 {
            println!("tablebase answers: {} of {}", i + 1, positions.len());
        }
    }
    Ok(out)
}

/// The positions to ask about: picked from the database when recording, else the recorded ones.
async fn table_positions(
    args: &Args,
    picked: Option<&corpus::FromDatabase>,
) -> Result<(Vec<Fen>, usize)> {
    let Some(db) = picked else {
        let live = tables::parse_answers(&read(&args.fixtures.join("tablebase_live.tsv"))?)
            .map_err(anyhow::Error::msg)?;
        return Ok((live.into_iter().map(|a| a.fen).collect(), 0));
    };
    // the replayed ones are those the small committed files cover
    let small = SyzygyTables::new(args.fixtures.join("syzygy"));
    let mut covered = Vec::new();
    let mut rest = Vec::new();
    for fen in &db.four {
        if covered.len() < REPLAY_TABLES && small.probe(fen).await?.is_some() {
            covered.push(fen.clone());
        } else {
            rest.push(fen.clone());
        }
    }
    if covered.len() < REPLAY_TABLES {
        bail!(
            "only {} small endgames are covered by the fixture files",
            covered.len()
        );
    }
    let replayed = covered.len();
    let mut live = covered;
    // the rest of the live set: five pieces mostly, then more of four
    live.extend(db.five.iter().cloned());
    live.extend(rest);
    live.truncate(LIVE_TABLES);
    live.extend(db.seven.iter().cloned());
    Ok((live, replayed))
}

async fn table_checks<E: Engine>(
    args: &Args,
    web: &Web,
    engine: &E,
    picked: Option<&corpus::FromDatabase>,
) -> Result<TableRun> {
    let folder = args.work.join("syzygy");
    println!("tablebase files: {}", folder.display());
    Downloader::new()?
        .download(&folder, &AtomicBool::new(false), &|_| {})
        .await?;
    let (fens, replayed) = table_positions(args, picked).await?;
    let answers = ask_all(web, &fens).await?;
    let (small, large): (Vec<Answer>, Vec<Answer>) = answers
        .iter()
        .cloned()
        .partition(|a| corpus::men(&a.fen) <= coach_adapters::syzygy::MAX_PIECES);
    let full = SyzygyTables::new(&folder);
    let exact = tablebase_check(&full, &small).await?;
    let mut estimates = Vec::new();
    for answer in &large {
        let found = engine
            .analyse(
                &answer.fen,
                Limits {
                    depth: REVIEW_DEPTH,
                    multipv: 1,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await?;
        let eval: Eval = found.lines.first().context("no engine line")?.eval;
        estimates.push((answer.clone(), eval));
    }
    Ok(TableRun {
        checks: vec![exact, estimate_check(&estimates)],
        replay: small.into_iter().take(replayed).collect(),
        live: answers,
    })
}

fn intro(engine: &str, recorded: bool) -> String {
    format!(
        "Every kind of chess number Rookshetra shows, compared with a reference that nobody on this project wrote. Made by `make oracle` on {} ({}). Engine: {engine}, 1 thread; the hint and Show threats at depth {HINT_DEPTH}, game reviews at depth {REVIEW_DEPTH}.

References:

- Lichess puzzle database (CC0, database.lichess.org).
- Lichess's computer analysis of public games of the accounts maia1, maia5 and DrNykterstein, from its games export; its formulas from lila `ba1e02f6`, scalachess `176d2f70` and scalalib `68c51f9e`.
- The Lichess tablebase API (tablebase.lichess.ovh): exact results of endgames.
- Published move-path counts (chessprogramming.org, Perft Results).
- Plain Stockfish asked directly, and two second implementations written for these checks (a square-by-square board for trades and Square control).

\"met\" means the bar was reached; every miss is listed under its check with its reason. \"reported\" numbers have no bar.",
        today(),
        if recorded {
            "the run that picked and recorded the corpus"
        } else {
            "a run on the recorded corpus"
        }
    )
}

async fn go(args: &Args) -> Result<Vec<Check>> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let program = PathBuf::from(&config.stockfish_path);
    let web = Web::new()?;
    let database = args.work.join("lichess_db_puzzle.csv.zst");
    web.download(PUZZLE_DB, &database).await?;

    let mut checks = Vec::new();
    let picked = if args.record {
        println!("picking puzzles from the database");
        let db = corpus::from_database(&database)?;
        println!("{} puzzles read, {} picked", db.rows, db.puzzles.len());
        Some(db)
    } else {
        None
    };
    let (puzzles, games) = match &picked {
        Some(db) => (db.puzzles.clone(), corpus::games(&web).await?),
        None => {
            let puzzles = parse_puzzles(&read(&args.fixtures.join("puzzles.tsv"))?)
                .map_err(anyhow::Error::msg)?;
            let games = parse_games(&read(&args.fixtures.join("games.tsv"))?)
                .map_err(anyhow::Error::msg)?;
            println!("checking the recorded corpus against the sources");
            checks.push(puzzle_rows_check(&database, &puzzles)?);
            if !args.puzzles_only {
                checks.push(games_check(&web, &games).await?);
            }
            (puzzles, games)
        }
    };

    println!("perft");
    let perft =
        parse_perft(&read(&args.fixtures.join("perft.tsv"))?).map_err(anyhow::Error::msg)?;
    checks.push(perft_check(&perft, 200_000_000));
    let list = positions(&games, POSITIONS, POSITION_SEED);
    println!("trades and Square control on {} positions", list.len());
    let (exchange, order) = exchange_checks(&list);
    let (walk, captures) = control_checks(&list);
    checks.extend([exchange, order, walk, captures]);
    for check in &checks {
        said(check);
    }

    let mut cfg = StockfishConfig::new(&program);
    cfg.pool_size = POOL;
    // a target of 0 gives the games' own positions only
    let score_list = corpus::score_positions(&positions(&games, 0, POSITION_SEED), &puzzles);
    println!("scores on {} positions", score_list.len());
    let (score_check, score_cases, engine_name) =
        scores(&StockfishEngine::new(cfg.clone()), &program, &score_list).await?;
    said(&score_check);
    checks.push(score_check);

    println!("hint, threats and puzzle answers");
    let asked = Recorder::new(StockfishEngine::new(cfg.clone()));
    let options = Options::from_config(&config, HINT_DEPTH);
    checks.push(hint_check(&asked, &puzzles, Some(SECOND_LOOK)).await?);
    checks.push(threat_check(&asked, &puzzles, Some(SECOND_LOOK)).await?);
    checks.push(checker_check(&asked, &puzzles, &options).await?);
    checks.push(keeps_win_check(&asked, &puzzles, &options).await?);
    // Step 10ap: the looks of every puzzle: same perft, legal lines, and the engine accepts them
    checks.extend(looks_offline_checks(&puzzles));
    checks.push(looks_check(&asked, &puzzles, Some(SECOND_LOOK)).await?);
    if args.puzzles_only {
        // only the puzzle answers are searched again: the answers file gains what it lacks
        let path = args.fixtures.join("answers_puzzles.tsv");
        let recorded = parse_answers(&read(&path)?).map_err(anyhow::Error::msg)?;
        let live: Answers = asked
            .answers()
            .into_iter()
            .filter(|((_, d, m), _)| (*d == HINT_DEPTH || *d == SECOND_LOOK) && *m == 1)
            .collect();
        let before = recorded.len();
        let filled = fill_answers(recorded, live);
        println!("answers_puzzles.tsv: {} new answers", filled.len() - before);
        write(&path, &write_answers(&filled))?;
        for check in &checks {
            said(check);
        }
        return Ok(checks);
    }
    // Step 10o: the puzzle themes against Lichess's tags (no engine)
    println!("puzzle themes");
    for check in coach_core::testing::oracle::themes::themes_checks(&puzzles) {
        said(&check);
        checks.push(check);
    }

    println!("analysing {} games at depth {REVIEW_DEPTH}", games.len());
    let reviewer = Recorder::new(StockfishEngine::new(cfg.clone()));
    let analysed = analyse_all(&reviewer, &games).await?;
    // Step 10ai: every reason a card or a hover gives, checked again on these games
    let why = coach_core::testing::oracle::why::why_check(&analysed);
    said(&why);
    checks.push(why);
    // Step 10av: the sentence rules of every card of these games
    let plain = coach_core::testing::oracle::plain::plain_check(&analysed, &games);
    said(&plain);
    checks.push(plain);
    // Step 10an: the move facts of these games, and its only moves against plain Stockfish
    let reasons = facts::facts_check(&analysed);
    said(&reasons);
    checks.push(reasons);
    let only_file = args.fixtures.join("only_moves.tsv");
    // a new corpus or --fill picks the positions again, from the answers `cargo test` replays
    let positions: Vec<Fen> = if args.record || args.fill {
        let answers = if args.record {
            reviewer.answers()
        } else {
            parse_answers(&read(&args.fixtures.join("answers_games.tsv"))?)
                .map_err(anyhow::Error::msg)?
        };
        let replayed = analyse_all(&Recorded::new(answers), &games).await?;
        facts::only_move_positions(&replayed)
    } else {
        parse_scores(&read(&only_file)?)
            .map_err(anyhow::Error::msg)?
            .into_iter()
            .map(|c| c.fen)
            .collect()
    };
    println!(
        "only moves: {} positions to plain Stockfish",
        positions.len()
    );
    let only_cases = only_moves(&program, &positions)?;
    let only = facts::only_move_check(&analysed, &only_cases);
    said(&only);
    checks.push(only);
    if args.record || args.fill {
        write(&only_file, &write_scores(&only_cases))?;
    }
    let mut compared = lichess_checks(&games, &analysed);
    // where the two engines disagree, ours is asked again, deeper
    let third = StockfishEngine::new(cfg.clone());
    for check in compared.iter_mut().filter(|c| c.id == "grades-app") {
        lichess::second_opinion(&third, check, &games, DEEP_REVIEW).await?;
    }
    checks.extend(compared);

    // Step 10aj: the human levels, on the positions the shipped profile came from, searched again
    // now with the real engine
    println!("human levels");
    let recorded = args.fixtures.join("human.tsv");
    let recording = coach_core::testing::oracle::human::Recording::parse(&read(&recorded)?)
        .map_err(anyhow::Error::msg)?;
    let fens = recording.fens();
    let found = human_searches(&StockfishEngine::new(cfg.clone()), &fens).await?;
    let mut found = found.into_iter();
    let live = coach_core::testing::oracle::human::Recording {
        start: found.next().unwrap_or_default(),
        positions: fens.into_iter().skip(1).zip(found).collect(),
    };
    let profile = coach_core::human::default_profile().map_err(anyhow::Error::msg)?;
    let human = coach_core::testing::oracle::human::human_check(profile, &live);
    said(&human);
    checks.push(human);

    // Step 10as: the second human engine, on the player's own games and profile
    println!("human levels v2");
    let second = human_second(args, &cfg).await?;
    said(&second);
    checks.push(second);

    println!("endgame tablebases");
    let table_engine = StockfishEngine::new(cfg);
    let tables_run = table_checks(args, &web, &table_engine, picked.as_ref()).await?;
    checks.extend(tables_run.checks);

    if args.record {
        let only = |answers: Answers, depth: u8, multipv: u8| -> Answers {
            answers
                .into_iter()
                .filter(|((_, d, m), _)| *d == depth && *m == multipv)
                .collect()
        };
        let at = |name: &str| args.fixtures.join(name);
        write(&at("puzzles.tsv"), &write_puzzles(&puzzles))?;
        write(&at("games.tsv"), &write_games(&games))?;
        write(
            &at("answers_puzzles.tsv"),
            &write_answers(&only(asked.answers(), HINT_DEPTH, 1)),
        )?;
        write(
            &at("answers_games.tsv"),
            &write_answers(&only(reviewer.answers(), REVIEW_DEPTH, 2)),
        )?;
        write(&at("scores.tsv"), &write_scores(&score_cases))?;
        write(
            &at("tablebase.tsv"),
            &tables::write_answers(&tables_run.replay),
        )?;
        write(
            &at("tablebase_live.tsv"),
            &tables::write_answers(&tables_run.live),
        )?;
        println!("fixtures written to {}", args.fixtures.display());
    } else if args.fill {
        // the corpus stays as it is; each answers file gains only the searches it lacks
        for (name, live, depth, multipv) in [
            ("answers_puzzles.tsv", asked.answers(), HINT_DEPTH, 1),
            ("answers_games.tsv", reviewer.answers(), REVIEW_DEPTH, 2),
        ] {
            let path = args.fixtures.join(name);
            let recorded = parse_answers(&read(&path)?).map_err(anyhow::Error::msg)?;
            let live: Answers = live
                .into_iter()
                .filter(|((_, d, m), _)| *d == depth && *m == multipv)
                .collect();
            let before = recorded.len();
            let filled = fill_answers(recorded, live);
            println!("{name}: {} new answers", filled.len() - before);
            write(&path, &write_answers(&filled))?;
        }
    }
    write(
        &args.report,
        &markdown(&intro(&engine_name, args.record), &checks),
    )?;
    println!();
    for check in &checks {
        said(check);
    }
    println!("report: {}", args.report.display());
    Ok(checks)
}

pub fn run(args: &Args) -> ExitCode {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let result = runtime
        .map_err(anyhow::Error::from)
        .and_then(|r| r.block_on(go(args)));
    match result {
        Ok(checks) if checks.iter().all(Check::met) => ExitCode::SUCCESS,
        Ok(_) => {
            eprintln!("coach oracle: a pass bar was missed, see the report");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("coach oracle: {e:#}");
            ExitCode::FAILURE
        }
    }
}
