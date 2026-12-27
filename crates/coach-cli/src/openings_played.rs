//! `coach openings-played`: count in Lichess's public games (CC0) how common each opening is and what
//! players answer, ask Stockfish for the best move at each of those positions, and write
//! `crates/coach-core/data/openings-played.tsv` (Step 10br). It is run one time and the file is
//! committed; the Openings screen and "Learn it" read it. The games come on standard input:
//! `zstdcat lichess_db_standard_rated_2026-11.pgn.zst | coach openings-played`. The engine's
//! answers are kept in `<out>.part`, so a run that stops asks only for the rest.
//!
//! Every count is over all the games that reach a position, by whatever order of moves: a count along
//! one line only would tell a page what 87 games did where 703 are known (B-352).

use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::book_eval::{BookLine, lines, replay};
use coach_core::model::{Fen, Limits, Strength};
use coach_core::openings_count::{Answers, Counts, Games};
use coach_core::openings_played::{Answer, Played, Spot, Who, format};
use coach_core::ports::Engine;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;
use tokio::task::JoinSet;

/// So many games must go on from a position before its answers are shown as "47 of 100".
const ENOUGH: u32 = 30;
/// The most answers kept for a position, and how many of 100 players the rarest of them is made by.
const SHOWN: usize = 5;
const RAREST: u32 = 3;
/// How much of the file one counter gets at a time.
const BLOCK: usize = 8 << 20;

pub struct Args {
    pub out: PathBuf,
    pub depth: u8,
    pub jobs: usize,
    pub config: PathBuf,
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach openings-played: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Each line of the book with the position it ends in, a position once: the lines that carry an
/// opening's own name first, so they are the ones kept.
fn ends() -> Vec<(BookLine, Fen)> {
    let mut book: Vec<BookLine> = lines().collect();
    book.sort_by_key(|l| l.variation().is_some());
    let mut seen = HashSet::new();
    book.into_iter()
        .filter_map(|l| {
            let fen = replay(l.moves)?.pop()?.fen;
            seen.insert(fen.epd()?).then_some((l, fen))
        })
        .collect()
}

/// Reads a whole PGN file with `jobs` readers at once.
fn read(input: impl Read, jobs: usize) -> Result<Games> {
    let mut all = Games::default();
    std::thread::scope(|scope| {
        // a channel hands the blocks out, and each thread keeps its own games until the end
        let (send, receive) = mpsc::sync_channel::<Vec<u8>>(jobs);
        let receive = Arc::new(Mutex::new(receive));
        let threads: Vec<_> = (0..jobs)
            .map(|_| {
                let receive = Arc::clone(&receive);
                scope.spawn(move || {
                    let mut games = Games::default();
                    loop {
                        let block = receive.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        let Ok(block) = block else { return games };
                        for line in block.split(|b| *b == b'\n') {
                            games.line(line);
                        }
                    }
                })
            })
            .collect();
        let sent = blocks(input, |block| send.send(block).is_ok());
        drop(send);
        for t in threads {
            match t.join() {
                Ok(games) => all.merge(games),
                Err(_) => bail!("a reading thread stopped"),
            }
        }
        sent
    })?;
    Ok(all)
}

/// Counts what follows each of `positions` in all the games, with `jobs` threads.
fn follow(games: &Games, positions: &[Fen], jobs: usize) -> Result<Counts> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..jobs)
            .map(|part| scope.spawn(move || games.follow(positions, part, jobs)))
            .collect();
        let mut all = Counts::default();
        for t in threads {
            match t.join() {
                Ok(counts) => all.merge(counts),
                Err(_) => bail!("a counting thread stopped"),
            }
        }
        Ok(all)
    })
}

/// Cuts the input into blocks that each start with a game, so no game is split between two.
fn blocks(mut input: impl Read, mut give: impl FnMut(Vec<u8>) -> bool) -> Result<()> {
    const GAME: &[u8] = b"\n[Event ";
    let mut held: Vec<u8> = Vec::new();
    loop {
        let read = (&mut input).take(BLOCK as u64).read_to_end(&mut held)?;
        if read == 0 {
            if !held.is_empty() {
                give(held);
            }
            return Ok(());
        }
        if let Some(cut) = held.windows(GAME.len()).rposition(|w| w == GAME) {
            let rest = held.split_off(cut + 1);
            if !give(std::mem::replace(&mut held, rest)) {
                bail!("the reading threads stopped");
            }
        }
    }
}

/// Who knows the best moves: Stockfish, or a stand-in in the tests.
trait Best {
    /// Finds the best move of each position that has a move and was not asked before.
    fn ask(&mut self, what: &str, positions: &[Fen]) -> Result<()>;
    /// The best move in UCI, once [`Best::ask`] was called for the position.
    fn best(&self, fen: &Fen) -> Option<&str>;

    /// The position after the best move.
    fn after_best(&self, fen: &Fen) -> Option<Fen> {
        fen.after_uci(self.best(fen)?)
    }
}

/// Asks Stockfish for the best move of many positions and keeps the answers in a file.
struct Asker {
    engine: Arc<StockfishEngine>,
    runtime: tokio::runtime::Runtime,
    depth: u8,
    jobs: usize,
    /// EPD -> the best move in UCI.
    best: HashMap<String, String>,
    file: Arc<Mutex<std::fs::File>>,
}

impl Asker {
    fn new(args: &Args, part: &Path) -> Result<Self> {
        let config = crate::doctor::load_config(&args.config)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .with_context(|| format!("cannot use config {}", args.config.display()))?
            .0;
        let mut sf = StockfishConfig::new(&config.stockfish_path);
        sf.pool_size = args.jobs;
        Ok(Self {
            engine: Arc::new(StockfishEngine::new(sf)),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(args.jobs)
                .enable_all()
                .build()?,
            depth: args.depth,
            jobs: args.jobs,
            best: std::fs::read_to_string(part)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(epd, uci)| (epd.to_owned(), uci.to_owned()))
                .collect(),
            file: Arc::new(Mutex::new(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(part)
                    .with_context(|| format!("cannot write {}", part.display()))?,
            )),
        })
    }
}

impl Best for Asker {
    fn best(&self, fen: &Fen) -> Option<&str> {
        self.best.get(&fen.epd()?).map(String::as_str)
    }

    fn ask(&mut self, what: &str, positions: &[Fen]) -> Result<()> {
        let mut seen = HashSet::new();
        let todo: Vec<(String, Fen)> = positions
            .iter()
            .filter(|f| !f.legal_ucis().is_empty())
            .filter_map(|f| Some((f.epd()?, f.clone())))
            .filter(|(epd, _)| !self.best.contains_key(epd) && seen.insert(epd.clone()))
            .collect();
        println!("{what}: {} positions to look at", todo.len());
        let started = Instant::now();
        let (todo, next) = (Arc::new(todo), Arc::new(AtomicUsize::new(0)));
        let depth = self.depth;
        let found = self.runtime.block_on(async {
            let mut set = JoinSet::new();
            for _ in 0..self.jobs {
                let (engine, todo, next, file) = (
                    Arc::clone(&self.engine),
                    Arc::clone(&todo),
                    Arc::clone(&next),
                    Arc::clone(&self.file),
                );
                set.spawn(async move {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some((epd, fen)) = todo.get(i) else {
                            return anyhow::Ok(mine);
                        };
                        let limits = Limits {
                            depth,
                            multipv: 1,
                            strength: Strength::Full,
                            nodes: None,
                        };
                        let analysis = engine
                            .analyse(fen, limits)
                            .await
                            .map_err(|e| anyhow::anyhow!("{e} at {}", fen.0))?;
                        let uci = analysis
                            .lines
                            .first()
                            .and_then(|l| l.pv.first())
                            .with_context(|| format!("no move for {}", fen.0))?;
                        writeln!(
                            file.lock().unwrap_or_else(|e| e.into_inner()),
                            "{epd}\t{uci}"
                        )?;
                        mine.push((epd.clone(), uci.clone()));
                    }
                });
            }
            let mut all = Vec::new();
            while let Some(done) = set.join_next().await {
                all.extend(done.map_err(|e| anyhow::anyhow!("{e}"))??);
            }
            anyhow::Ok(all)
        })?;
        println!("{what}: {} s", started.elapsed().as_secs());
        self.best.extend(found);
        Ok(())
    }
}

/// The answers to show at `fen`, in SAN: the first few, without the rare ones.
fn shown(fen: &Fen, found: &Answers) -> Spot {
    let mut spot = Spot {
        best: None,
        who: found.who,
        games: found.games,
        answers: found
            .moves
            .iter()
            .take(SHOWN)
            .filter_map(|(uci, games)| {
                Some(Answer {
                    san: fen.san_of(uci)?,
                    games: *games,
                })
            })
            .collect(),
    };
    let common: Vec<Answer> = spot
        .answers
        .iter()
        .filter(|a| spot.of_100(a) >= RAREST)
        .cloned()
        .collect();
    spot.answers = common;
    spot
}

/// The positions after some answers.
fn after_each<'a>(fen: &'a Fen, answers: impl Iterator<Item = &'a Answer>) -> Vec<Fen> {
    answers
        .filter_map(|a| fen.after_uci(&fen.uci_of_san(&a.san)?))
        .collect()
}

/// The positions of the file as they come together.
#[derive(Default)]
struct Table(HashMap<String, Spot>);

impl Table {
    fn at(&mut self, fen: &Fen) -> Option<&mut Spot> {
        Some(self.0.entry(fen.epd()?).or_insert(Spot {
            best: None,
            who: Who::Everyone,
            games: 0,
            answers: Vec::new(),
        }))
    }

    /// Keeps what players answer at a position; `false` when it was known already.
    fn answers(&mut self, fen: &Fen, found: Spot) -> bool {
        let Some(spot) = self.at(fen).filter(|s| s.answers.is_empty()) else {
            return false;
        };
        *spot = Spot {
            best: spot.best.take(),
            ..found
        };
        true
    }

    fn best(&mut self, fen: &Fen, engine: &impl Best) {
        let san = engine.best(fen).and_then(|uci| fen.san_of(uci));
        if let Some(spot) = self.at(fen) {
            spot.best = san;
        }
    }
}

/// Fills the file from the games and the engine: what players answer wherever a page or a lesson
/// shows it, and the best move there. Tells how many lines got answers, too.
fn fill(
    ends: &[(BookLine, Fen)],
    games: &Games,
    engine: &mut impl Best,
    jobs: usize,
) -> Result<(Played, usize)> {
    // the best move at the end of every line of the book: what to play against it, also when it is rare
    let last: Vec<Fen> = ends.iter().map(|(_, end)| end.clone()).collect();
    engine.ask("the ends of the lines", &last)?;
    let mut table = Table::default();
    for end in &last {
        table.best(end, engine);
    }

    // a page shows what players answer at the end of a line or after the best move there: one of the
    // two is where the other side answers, whichever colour the user has
    let both = |end: &Fen| [Some(end.clone()), engine.after_best(end)];
    let pages: Vec<Fen> = last.iter().flat_map(both).flatten().collect();
    let counts = follow(games, &pages, jobs)?;
    // for every opening's own line, and for every variation that players under 1000 really reach
    let own: HashSet<&str> = coach_core::opening_pages::own_lines()
        .map(|l| l.moves)
        .collect();
    let mut kept = 0;
    let mut answered: Vec<(Fen, Spot)> = Vec::new();
    for (line, end) in ends {
        let here = counts.answers(end, ENOUGH);
        if !own.contains(line.moves) && here.is_none_or(|a| a.who != Who::Under1000) {
            continue;
        }
        kept += 1;
        for fen in both(end).into_iter().flatten() {
            let Some(found) = counts.answers(&fen, ENOUGH) else {
                continue;
            };
            let spot = shown(&fen, &found);
            if table.answers(&fen, spot.clone()) {
                answered.push((fen, spot));
            }
        }
    }

    // the reply to each of those answers
    let first: Vec<Fen> = answered
        .iter()
        .flat_map(|(fen, spot)| after_each(fen, spot.answers.iter()))
        .collect();
    engine.ask("the replies", &first)?;
    for fen in &first {
        table.best(fen, engine);
    }

    // a lesson goes one answer further: what they usually play after the reply, and the reply to that
    let further: Vec<Fen> = answered
        .iter()
        .flat_map(|(fen, spot)| after_each(fen, spot.usual()))
        .filter_map(|fen| engine.after_best(&fen))
        .collect();
    let counts = follow(games, &further, jobs)?;
    let on_a_page: HashSet<String> = pages.iter().filter_map(Fen::epd).collect();
    let mut second: Vec<Fen> = Vec::new();
    for fen in &further {
        let Some(mut found) = counts.answers(fen, ENOUGH) else {
            continue;
        };
        // a lesson goes on with the most usual answer; a page shows them all
        if !fen.epd().is_some_and(|epd| on_a_page.contains(&epd)) {
            found.moves.truncate(1);
        }
        let spot = shown(fen, &found);
        let next = after_each(fen, spot.answers.iter());
        if table.answers(fen, spot) {
            second.extend(next);
        }
    }
    engine.ask("the second replies", &second)?;
    for fen in &second {
        table.best(fen, engine);
    }

    let families = lines().map(|l| l.family().to_owned());
    let openings = families
        .map(|f| {
            let n = games.families().get(&f).copied().unwrap_or_default();
            (f, n)
        })
        .collect();
    let played = Played {
        total: games.total(),
        openings,
        spots: table.0,
    };
    Ok((played, kept))
}

fn try_run(args: &Args) -> Result<String> {
    if args.depth == 0 || args.jobs == 0 {
        bail!("--depth and --jobs must be at least 1");
    }
    let started = Instant::now();
    let part = args.out.with_extension("tsv.part");
    let mut asker = Asker::new(args, &part)?;

    println!("reading the games");
    let games = read(std::io::stdin().lock(), args.jobs)?;
    println!(
        "{} games, {} of them by players under 1000, {} s",
        games.games(),
        games.total(),
        started.elapsed().as_secs()
    );
    if games.total() == 0 {
        bail!("no game of players under 1000 came in; pipe a Lichess PGN file into this command");
    }

    let ends = ends();
    let (played, kept) = fill(&ends, &games, &mut asker, args.jobs)?;
    let named: u32 = played.openings.values().sum();
    std::fs::write(&args.out, format(&played))
        .with_context(|| format!("cannot write {}", args.out.display()))?;
    Ok(format!(
        "wrote {}: {} openings, {} lines, {kept} of them with answers, {} positions, {} games ({} without an opening of the book), {} s",
        args.out.display(),
        played.openings.len(),
        ends.len(),
        played.spots.len(),
        played.total,
        played.total - named,
        started.elapsed().as_secs()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::START_FEN;

    #[test]
    fn s10br_12_every_position_of_the_book_is_asked_for_once_with_its_opening_named_line_first() {
        let ends = ends();
        let epds: HashSet<String> = ends.iter().filter_map(|(_, f)| f.epd()).collect();
        assert_eq!(epds.len(), ends.len());
        assert!(ends.len() > 3000, "{}", ends.len());
        let first_variation = ends.iter().position(|(l, _)| l.variation().is_some());
        assert!(
            ends.iter()
                .skip(first_variation.unwrap())
                .all(|(l, _)| l.variation().is_some())
        );
    }

    #[test]
    fn s10br_12_a_file_is_cut_between_games_and_counted_by_several_threads() {
        let game = "[Event \"Rated Blitz game\"]\n[Result \"1-0\"]\n[WhiteElo \"900\"]\n[BlackElo \"900\"]\n[Opening \"King's Pawn Game\"]\n\n1. e4 e5 2. Nf3 1-0\n\n";
        let file = game.repeat(500);
        let mut got = Vec::new();
        blocks(file.as_bytes(), |b| {
            got.push(b);
            true
        })
        .unwrap();
        assert_eq!(got.concat(), file.as_bytes());
        assert!(got.iter().all(|b| b.starts_with(b"[Event ")));
        let after = Fen(START_FEN.to_owned()).after_uci("e2e4").unwrap();
        let games = read(file.as_bytes(), 3).unwrap();
        assert_eq!((games.total(), games.games()), (500, 500));
        let counts = follow(&games, std::slice::from_ref(&after), 3).unwrap();
        let answers = counts.answers(&after, 1).unwrap();
        assert_eq!(answers.moves, [("e7e5".to_owned(), 500)]);
    }

    /// Tells the best moves it was given, and else the first legal one.
    struct StandIn(HashMap<String, String>);

    impl Best for StandIn {
        fn ask(&mut self, _: &str, positions: &[Fen]) -> Result<()> {
            for fen in positions {
                if let Some((epd, first)) = fen.epd().zip(fen.legal_ucis().into_iter().next()) {
                    self.0.entry(epd).or_insert(first);
                }
            }
            Ok(())
        }

        fn best(&self, fen: &Fen) -> Option<&str> {
            self.0.get(&fen.epd()?).map(String::as_str)
        }
    }

    fn after(moves: &str) -> Fen {
        moves
            .split_whitespace()
            .fold(Fen(START_FEN.to_owned()), |fen, san| {
                fen.after_uci(&fen.uci_of_san(san).unwrap()).unwrap()
            })
    }

    #[test]
    fn s10br_12_a_position_is_counted_over_every_order_of_moves_also_where_a_line_passes_through() {
        // the Petrov with 3. Nc3, and the same position from the Vienna: 40 games and 60 games
        let game = |moves: &str| {
            format!(
                "[Event \"Rated Blitz game\"]\n[Result \"1-0\"]\n[WhiteElo \"900\"]\n[BlackElo \"900\"]\n[Opening \"Petrov's Defense\"]\n\n{moves} 1-0\n\n"
            )
        };
        let petrov = game("1. e4 e5 2. Nf3 Nf6 3. Nc3 Nc6 4. d4 exd4");
        let vienna = game("1. e4 e5 2. Nc3 Nf6 3. Nf3 d6 4. d4 Nc6");
        let file = petrov.repeat(40) + &vienna.repeat(60);
        let games = read(file.as_bytes(), 2).unwrap();
        // the engine likes 3. Nc3 at the end of the Petrov's own line, so its page passes through there,
        // and 4. d4 after either answer
        let three_knights = after("e4 e5 Nf3 Nf6 Nc3");
        let mut engine = StandIn(HashMap::new());
        for (moves, best) in [
            ("e4 e5 Nf3 Nf6", "b1c3"),
            ("e4 e5 Nf3 Nf6 Nc3 Nc6", "d2d4"),
            ("e4 e5 Nf3 Nf6 Nc3 d6", "d2d4"),
        ] {
            let epd = after(moves).epd().unwrap();
            engine.0.insert(epd, best.to_owned());
        }
        let (played, kept) = fill(&ends(), &games, &mut engine, 2).unwrap();
        assert!(kept >= 149, "every opening's own line: {kept}");
        let known = |fen: &Fen| played.spots[&fen.epd().unwrap()].clone();
        let told = |s: &Spot| {
            let each: Vec<String> = s
                .answers
                .iter()
                .map(|a| format!("{} {}", a.san, a.games))
                .collect();
            (s.games, each.join(", "))
        };
        // 40 and 60, not the 40 that came along the Petrov
        assert_eq!(
            told(&known(&three_knights)),
            (100, "d6 60, Nc6 40".to_owned())
        );
        // where only a lesson goes, its most usual answer, again over every game that stood there
        let further = known(&after("e4 e5 Nf3 Nf6 Nc3 Nc6 d4"));
        assert_eq!(told(&further), (40, "exd4 40".to_owned()));
        let reply = known(&after("e4 e5 Nf3 Nf6 Nc3 Nc6 d4 exd4"));
        assert!(reply.best.is_some(), "and the reply to it");
    }

    #[test]
    fn s10br_12_shows_five_answers_at_most_and_none_that_is_rare() {
        let fen = Fen(START_FEN.to_owned());
        let moves = [
            ("e2e4", 500),
            ("d2d4", 300),
            ("g1f3", 100),
            ("c2c4", 40),
            ("b2b3", 25),
            ("g2g3", 35),
        ];
        let found = |moves: &[(&str, u32)]| Answers {
            who: Who::Under1000,
            games: 1000,
            moves: moves.iter().map(|(m, n)| ((*m).to_owned(), *n)).collect(),
        };
        let sans = |s: &Spot| s.answers.iter().map(|a| a.san.clone()).collect::<Vec<_>>();
        assert_eq!(
            sans(&shown(&fen, &found(&moves[..5]))),
            ["e4", "d4", "Nf3", "c4", "b3"]
        );
        assert_eq!(
            sans(&shown(&fen, &found(&[("e2e4", 900), ("d2d4", 24)]))),
            ["e4"]
        );
    }

    #[test]
    fn s10br_12_a_position_keeps_its_answers_and_its_best_move_whichever_comes_first() {
        let fen = Fen(START_FEN.to_owned());
        let spot = |san: &str| Spot {
            best: None,
            who: Who::Under1000,
            games: 50,
            answers: vec![Answer {
                san: san.into(),
                games: 50,
            }],
        };
        let mut table = Table::default();
        table.at(&fen).unwrap().best = Some("e4".into());
        assert!(table.answers(&fen, spot("d4")));
        assert!(!table.answers(&fen, spot("c4")), "known already");
        let kept = table.at(&fen).unwrap();
        assert_eq!(kept.best.as_deref(), Some("e4"));
        assert_eq!(kept.answers[0].san, "d4");
    }

    #[test]
    fn s10br_12_a_run_checks_its_numbers_first() {
        let args = |depth: u8, jobs: usize| Args {
            out: std::env::temp_dir().join("openings-played-never-written.tsv"),
            depth,
            jobs,
            config: std::env::temp_dir().join("openings-played-no-such-config.toml"),
        };
        for bad in [args(0, 1), args(16, 0)] {
            let e = try_run(&bad).unwrap_err().to_string();
            assert!(e.contains("at least 1"), "{e}");
            assert_eq!(
                format!("{:?}", run(&bad)),
                format!("{:?}", ExitCode::FAILURE)
            );
        }
    }
}
