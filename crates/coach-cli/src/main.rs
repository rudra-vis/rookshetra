use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

mod analyse;
mod analyze_games;
mod book_eval;
mod card_counts;
mod db;
mod doctor;
mod facts;
mod games;
mod import;
mod levels;
mod lichess_compare;
mod openings;
mod openings_played;
mod oracle;
mod parse;
mod pick_check;
mod picks;
mod picks_report;
mod profile;
mod profile2;
mod puzzle_set;
mod report;
mod speeds_report;
mod training;
mod twin_report;
mod weaknesses;

#[derive(Parser)]
#[command(name = "coach", version, about = "Find and train your chess mistakes")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// What `coach profile` does. Every one needs `--db`: a profile is built from, and kept in, one
/// database, and the default one is the player's own.
#[derive(Subcommand)]
pub enum ProfileAction {
    /// Count the profile from the last analysed games (100; 10aj: 50), searching only positions not
    /// saved yet
    Build {
        /// Database file (required)
        #[arg(long)]
        db: PathBuf,
        /// Which human levels: new (Step 10as) or 10aj
        #[arg(long, default_value = "new", value_parser = ["new", "10aj"])]
        engine: String,
        /// Which bot of the new levels: one speed's, or the one from games of every speed
        #[arg(long, default_value = "mixed", value_parser = ["bullet", "blitz", "rapid", "classical", "mixed"])]
        speed: String,
        /// A file of saved searches to load first (lines of position, tab, scores, tab, a dot)
        #[arg(long)]
        searches: Option<PathBuf>,
        /// Also write the profile file here (the one that ships is crates/coach-core/data/human-profile.tsv)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Also write the searches of the profile's positions here, for the oracle's replay
        #[arg(long)]
        record: Option<PathBuf>,
        /// Searches at once
        #[arg(long, default_value_t = 4)]
        jobs: usize,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// Print the profile in the database (or the one that ships): every count and share
    Show {
        /// Database file (required)
        #[arg(long)]
        db: PathBuf,
        /// Which human levels: new (Step 10as) or 10aj
        #[arg(long, default_value = "new", value_parser = ["new", "10aj"])]
        engine: String,
        /// Which bot of the new levels: one speed's, or the one from games of every speed
        #[arg(long, default_value = "mixed", value_parser = ["bullet", "blitz", "rapid", "classical", "mixed"])]
        speed: String,
    },
    /// The checks: new levels, every row of the checks table with self-play and Stockfish games;
    /// 10aj, first moves as White and the share of weak moves on the saved positions
    Check {
        /// Database file (required)
        #[arg(long)]
        db: PathBuf,
        /// Which human levels: new (Step 10as) or 10aj
        #[arg(long, default_value = "new", value_parser = ["new", "10aj"])]
        engine: String,
        /// Which bot of the new levels: one speed's, or the one from games of every speed
        #[arg(long, default_value = "mixed", value_parser = ["bullet", "blitz", "rapid", "classical", "mixed"])]
        speed: String,
        /// Use the positions of this file of saved searches instead of the profile's own
        #[arg(long)]
        searches: Option<PathBuf>,
        /// Seeded starts for each tier
        #[arg(long, default_value_t = 1000)]
        seeds: u64,
        /// Games of each new level against itself
        #[arg(long, default_value_t = 10)]
        games: u64,
        /// Games of each new level cut to a real game's length, for the spread report
        #[arg(long, default_value_t = 40)]
        spread: u64,
        /// Games of each new level against Stockfish 1320
        #[arg(long, default_value_t = 30)]
        versus: u64,
        /// Games at once, and engines
        #[arg(long, default_value_t = 8)]
        jobs: usize,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// The bots for each time control: the games of each speed, which bot plays which clock, and how
    /// long each level thinks beside the opponents' real thinks
    Speeds {
        /// Database file (required)
        #[arg(long)]
        db: PathBuf,
        /// Thinks drawn for each level and clock
        #[arg(long, default_value_t = 20_000)]
        draws: u64,
    },
    /// Twin games: each level of the opponents' bot against a bot made from your own moves, every
    /// move judged like your real games; writes a report, PGN and TSV. Never a gate
    Twin {
        /// Database file (required): use a copy, searches are saved in it
        #[arg(long)]
        db: PathBuf,
        /// Twin games of each level
        #[arg(long, default_value_t = 60)]
        games: u64,
        /// Only search your own positions in the last 100 games and say how many and how long
        #[arg(long)]
        search_only: bool,
        /// The folder of the PGN and TSV files
        #[arg(long, default_value = "target/twin")]
        out: PathBuf,
        /// The report to write
        #[arg(long, default_value = "docs/evidence/step-10as-twin.md")]
        report: PathBuf,
        /// Games at once, and engines
        #[arg(long, default_value_t = 8)]
        jobs: usize,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// The test of the three pickers: judge a set of outside games, play matches and twin games,
    /// write the report. A report, never a gate
    Picks {
        #[command(subcommand)]
        action: picks::PicksAction,
    },
    /// The port check of One pick and One pick + control: every tag of every legal move of the
    /// studied turns, the weights fitted on them and the held-out score, for
    /// scripts/pick_check.py to compare with the Python
    PickCheck {
        /// Database file (required): use a copy
        #[arg(long)]
        db: PathBuf,
        /// The folder of the files
        #[arg(long, default_value = "target/pick")]
        out: PathBuf,
    },
    /// Play one game of a tier as Black against Stockfish 1320 and print it with its think times
    Play {
        /// Database file (required)
        #[arg(long)]
        db: PathBuf,
        /// Which human levels: new (Step 10as) or 10aj
        #[arg(long, default_value = "new", value_parser = ["new", "10aj"])]
        engine: String,
        /// easy, mid or best
        #[arg(long)]
        tier: String,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// The time control to take thinks from, `600+0`
        #[arg(long, default_value = "600+0")]
        clock: String,
        /// The new level plays both sides; the game is printed as SAN
        #[arg(long)]
        selfplay: bool,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
}

#[derive(Subcommand)]
enum Command {
    /// Check config, data directory and Stockfish, and say how to fix what is missing
    Doctor {
        /// Config file (TOML); defaults are used when it does not exist
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// Fetch your games from Lichess and Chess.com and save the new ones
    Import {
        /// Lichess username
        #[arg(long)]
        lichess: Option<String>,
        /// Chess.com username
        #[arg(long)]
        chesscom: Option<String>,
        /// At most this many games per site (the oldest after --since)
        #[arg(long)]
        max: Option<u32>,
        /// Only games after this: `now`, unix seconds, or YYYY-MM-DD
        #[arg(long)]
        since: Option<String>,
        /// Config file (TOML) with contact_email; COACH_CONTACT_EMAIL in the environment also works
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
        /// Also print the fetched games as PGN on stdout
        #[arg(long)]
        pgn: bool,
        /// Import a PGN file as study games instead of fetching from a site; study games never
        /// count in your numbers
        #[arg(long, conflicts_with_all = ["lichess", "chesscom", "max", "since", "pgn"])]
        file: Option<PathBuf>,
    },
    /// List your latest 20 imported games, newest first, or the games a search finds
    Games {
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
        /// Search words, for example "lost black sicilian last month" (see docs/search.md);
        /// words that are not understood are listed, never dropped
        #[arg(long)]
        search: Option<String>,
        /// Find your moves, not your games: for example "where I lost huge due to wrong castle".
        /// Prints the words it read, the ones it skipped and the unknown ones, then the moves
        #[arg(long, conflicts_with = "search")]
        moments: Option<String>,
        /// Your time zone in minutes east of UTC (330 for India), for words like "today"
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        utc_offset: i32,
    },
    /// Ask Stockfish about one position: eval, best move and the line it expects
    AnalyseFen {
        /// The position as a FEN (put it in quotes)
        fen: String,
        /// Search this many plies deep
        #[arg(long, default_value_t = 18)]
        depth: u8,
        /// Also show this many best lines (2 shows the runner-up)
        #[arg(long, default_value_t = 1)]
        multipv: u8,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// Look once at every line of the opening book with Stockfish and write the scores to
    /// `crates/coach-core/data/openings-eval.tsv` (Step 10ax). Run it once, under a memory cap, then
    /// commit the file
    BookEval {
        /// The file to write
        #[arg(long, default_value = "crates/coach-core/data/openings-eval.tsv")]
        out: PathBuf,
        /// Search this many plies deep
        #[arg(long, default_value_t = 12)]
        depth: u8,
        /// Engines at once
        #[arg(long, default_value_t = 4)]
        jobs: usize,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// Count in Lichess's public games (a PGN file on standard input) how common each opening is and
    /// what players answer, ask Stockfish for the replies, and write
    /// `crates/coach-core/data/openings-played.tsv` (Step 10br). Run it once, under a memory cap,
    /// then commit the file
    OpeningsPlayed {
        /// The file to write
        #[arg(long, default_value = "crates/coach-core/data/openings-played.tsv")]
        out: PathBuf,
        /// Search this many plies deep
        #[arg(long, default_value_t = 16)]
        depth: u8,
        /// Engines at once, and as many threads that count
        #[arg(long, default_value_t = 4)]
        jobs: usize,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// The levels a new game can have: Easy, Mid, Best and Stockfish's eight
    Levels,
    /// The human levels' profile: build it from your last games, show it, check it, or play a game
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Check every chess number against outside references and write the report (`make oracle`;
    /// needs the network for public data and takes about half an hour)
    Oracle {
        /// Pick a new corpus from the sources and save it, with the engine's answers, as the
        /// fixtures the tests replay
        #[arg(long)]
        record: bool,
        /// Keep the recorded corpus and its answers, and add the engine answers it lacks (new
        /// searches after a rule change, Step 10ak)
        #[arg(long, conflicts_with = "record")]
        fill: bool,
        /// Run only the puzzle checks (hint, threats, puzzle answers, looks) and add their missing
        /// engine answers; no games, tablebases or Lichess sources beyond the puzzle file (Step
        /// 10ap)
        #[arg(long, conflicts_with = "record")]
        puzzles_only: bool,
        /// The folder of the recorded corpus
        #[arg(long, default_value = "crates/coach-core/tests/fixtures/oracle")]
        fixtures: PathBuf,
        /// Where large public downloads are kept
        #[arg(long, default_value = "target/oracle")]
        work: PathBuf,
        /// The report to write
        #[arg(long, default_value = "docs/evidence/oracle-report.md")]
        report: PathBuf,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// A database with the player's analysed games and their profile of the new human levels
        /// (a copy: games it plays save their searches there); without it "Human levels v2" is
        /// reported as not run
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Pick the Lichess puzzles that ship with the app from the puzzle file `make oracle` keeps in
    /// target/oracle (Step 10aq); with --check, ask Stockfish once about each first move
    PuzzleSet {
        /// The Lichess puzzle database, lichess_db_puzzle.csv.zst (not downloaded here)
        #[arg(long, default_value = "target/oracle/lichess_db_puzzle.csv.zst")]
        from: PathBuf,
        /// The set to write (a TSV, embedded in coach-core)
        #[arg(long, default_value = "crates/coach-core/data/lichess-puzzles.tsv")]
        out: PathBuf,
        /// Check every first move with Stockfish and drop the ones that fail
        #[arg(long)]
        check: bool,
        /// Where the check records the engine's answers, for `cargo test` to replay
        #[arg(
            long,
            default_value = "crates/coach-core/tests/fixtures/oracle/answers_outside.tsv"
        )]
        answers: PathBuf,
        /// Where the check lists the puzzles it dropped
        #[arg(long, default_value = "docs/evidence/step-10aq-dropped.txt")]
        dropped: PathBuf,
        /// Config file (TOML); stockfish_path defaults to vendor/stockfish
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
    },
    /// Write the page a stronger player marks (`make review-pack`): public positions only,
    /// built offline from the recorded corpus; it is sent nowhere
    ReviewPack {
        /// The folder of the recorded corpus
        #[arg(long, default_value = "crates/coach-core/tests/fixtures/oracle")]
        fixtures: PathBuf,
        /// The page to write
        #[arg(long, default_value = "target/review-pack/index.html")]
        out: PathBuf,
    },
    /// Evaluate and label your imported games with Stockfish (resumes where it stopped)
    Analyze {
        /// Analyse every imported game
        #[arg(long, conflicts_with = "game")]
        all: bool,
        /// Analyse one game, by the id `coach report` shows
        #[arg(long)]
        game: Option<i64>,
        /// Search depth; defaults to analysis_depth in the config (16)
        #[arg(long)]
        depth: Option<u8>,
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// What the cards of your analysed games say, counted (to compare before and after a change)
    #[command(hide = true)]
    CardCounts {
        /// Write one line per decided game (its id and the move it turned on) to this file
        #[arg(long)]
        turns: Option<PathBuf>,
        /// Write this many weak cards, picked by --seed, with their positions, to --out
        #[arg(long, requires = "out")]
        sample: Option<usize>,
        #[arg(long, default_value_t = 7)]
        seed: u64,
        #[arg(long)]
        out: Option<PathBuf>,
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Your 10 worst moves over the analysed games, with the better move; with a game id, both
    /// players' accuracy and the count of each move grade in that game
    Report {
        /// Game id (the first column of the worst-moves list)
        game: Option<i64>,
        /// With a game id: also print the card of every move, as the review shows it
        #[arg(long, requires = "game")]
        explain: bool,
        /// Without a game id: how many weak moves of your own games get a reason for the better move
        #[arg(long, conflicts_with = "game")]
        why: bool,
        /// Without a game id: check every card against the sentence rules (Step 10av)
        #[arg(long, conflicts_with_all = ["game", "why", "sample"])]
        plain: bool,
        /// Without a game id: write this many random weak cards, the old text beside the new,
        /// with a good/bad box each (Step 10av)
        #[arg(long, conflicts_with_all = ["game", "why"])]
        sample: Option<usize>,
        /// The seed of the random pick for --sample
        #[arg(long, default_value_t = 7, requires = "sample")]
        seed: u64,
        /// Where --sample writes (default docs/evidence/step-10av-cards-sample.md)
        #[arg(long, requires = "sample")]
        out: Option<PathBuf>,
        /// The old cards for --sample (default docs/evidence/step-10av-old-cards.tsv)
        #[arg(long, requires = "sample")]
        old: Option<PathBuf>,
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// What is known about every move: with a game id one line per move; with --summary, why
    /// your own weak moves went wrong
    #[command(group(clap::ArgGroup::new("what").required(true)))]
    Facts {
        /// Game id (the first column of the worst-moves list of `coach report`)
        #[arg(group = "what")]
        game: Option<i64>,
        /// Your reasons over your own games, your side only
        #[arg(long, group = "what")]
        summary: bool,
        /// Make the facts of every analysed game again without saving them, and say how long it took
        #[arg(long, group = "what")]
        time: bool,
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Your biggest weaknesses over your own analysed games: why moves went wrong, what you
    /// missed, by phase, clock, piece, castling, converting and saving games, and the accuracy
    /// by week (Step 10r)
    Weaknesses {
        /// Read every analysed game, not the newest 100
        #[arg(long)]
        all: bool,
        /// Also say how far the phase of your moves agrees with Lichess's divider
        #[arg(long)]
        phases: bool,
        /// Also run every group's moment-search words and compare with the group's count
        #[arg(long)]
        check_words: bool,
        /// Also print your newest 20 games against the 20 before, each group with the range chance gives
        #[arg(long)]
        compare: bool,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Check our blunders against Lichess's own computer analysis in your imported games
    CompareLichess {
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
    },
    /// Your mistakes as puzzles
    Puzzles {
        #[command(subcommand)]
        action: PuzzleAction,
    },
    /// Your openings by name, with games, score and average loss
    Openings {
        /// Config file (TOML)
        #[arg(long, default_value = "coach.toml")]
        config: PathBuf,
        /// Database file; defaults to coach.db in your OS data directory
        #[arg(long)]
        db: Option<PathBuf>,
        /// Print the tree of your moves in one opening family ("Scandinavian Defense")
        #[arg(long, value_name = "FAMILY")]
        tree: Option<String>,
        /// The colour of the tree: white or black
        #[arg(long, value_name = "SIDE", requires = "tree")]
        side: Option<String>,
        /// List the drill lines of your habits: where you slip and the better move
        #[arg(long, conflicts_with = "tree")]
        drills: bool,
    },
    /// What your spaced-repetition schedule says to review today
    Due {
        #[command(flatten)]
        common: Common,
    },
    /// Today's plan: what is due, five new puzzles from a weakness, one game to look at
    Today {
        #[command(flatten)]
        common: Common,
    },
    /// Print one line per game in a PGN file, and why any game was skipped
    Parse {
        /// PGN file from Lichess or Chess.com
        file: PathBuf,
    },
}

/// Options shared by the training commands.
#[derive(clap::Args)]
struct Common {
    /// Config file (TOML)
    #[arg(long, default_value = "coach.toml")]
    config: PathBuf,
    /// Database file; defaults to coach.db in your OS data directory
    #[arg(long)]
    db: Option<PathBuf>,
    /// Pretend today is this date (YYYY-MM-DD); the default is today in UTC
    #[arg(long)]
    today: Option<String>,
}

impl From<Common> for training::Args {
    fn from(c: Common) -> Self {
        training::Args {
            config: c.config,
            db: c.db,
            today: c.today,
        }
    }
}

#[derive(Subcommand)]
enum PuzzleAction {
    /// Turn new mistakes into puzzles, then show the most overdue one
    Next {
        #[command(flatten)]
        common: Common,
    },
    /// Build the colour-swapped and mirrored looks of your puzzles and the Punish it puzzles, each
    /// checked once by the engine (slow the first time: use --db with a copy)
    Looks {
        #[command(flatten)]
        common: Common,
    },
    /// The hub's sections with their counts, the next puzzles and the streak
    List {
        /// Only puzzles with this theme: fork, pin, hanging_piece, back_rank_mate, mate_in_1,
        /// mate_in_2, mate_in_3 or mate_in_4_plus
        #[arg(long)]
        theme: Option<String>,
        #[command(flatten)]
        common: Common,
    },
    /// Answer a puzzle: your moves in UCI notation, like e2e4 (e7e8q to promote). A puzzle can take
    /// up to 3 moves; give them in order and the app plays the replies
    Solve {
        /// The puzzle number `coach puzzles next` showed
        id: i64,
        /// Your answer, like e2e4, then your next moves if the puzzle takes more
        #[arg(required = true)]
        moves: Vec<String>,
        #[command(flatten)]
        common: Common,
    },
}

fn main() -> ExitCode {
    coach_adapters::telemetry::init_tracing();
    match Cli::parse().command {
        Command::Doctor { config } => doctor::run(&config),
        Command::Parse { file } => parse::run(&file),
        Command::Import {
            lichess,
            chesscom,
            max,
            since,
            config,
            db,
            pgn,
            file,
        } => import::run(&import::Args {
            lichess,
            chesscom,
            max,
            since,
            config,
            db,
            pgn,
            file,
        }),
        Command::AnalyseFen {
            fen,
            depth,
            multipv,
            config,
        } => analyse::run(&analyse::Args {
            fen,
            depth,
            multipv,
            config,
        }),
        Command::BookEval {
            out,
            depth,
            jobs,
            config,
        } => book_eval::run(&book_eval::Args {
            out,
            depth,
            jobs,
            config,
        }),
        Command::OpeningsPlayed {
            out,
            depth,
            jobs,
            config,
        } => openings_played::run(&openings_played::Args {
            out,
            depth,
            jobs,
            config,
        }),
        Command::Levels => levels::run(),
        Command::Profile { action } => profile::run(action),
        Command::Oracle {
            record,
            fill,
            puzzles_only,
            fixtures,
            work,
            report,
            config,
            db,
        } => oracle::run(&oracle::Args {
            record,
            fill,
            puzzles_only,
            fixtures,
            work,
            report,
            config,
            db,
        }),
        Command::PuzzleSet {
            from,
            out,
            check,
            answers,
            dropped,
            config,
        } => puzzle_set::run(&puzzle_set::Args {
            from,
            out,
            check,
            answers,
            dropped,
            config,
        }),
        Command::ReviewPack { fixtures, out } => {
            oracle::pack::run(&oracle::pack::Args { fixtures, out })
        }
        Command::Analyze {
            all,
            game,
            depth,
            config,
            db,
        } => analyze_games::run(&analyze_games::Args {
            all,
            game,
            depth,
            config,
            db,
        }),
        Command::CardCounts {
            turns,
            sample,
            seed,
            out,
            config,
            db,
        } => card_counts::run(&card_counts::Args {
            db,
            config,
            turns,
            sample: sample.zip(out).map(|(n, out)| (n, seed, out)),
        }),
        Command::Report {
            game,
            explain,
            why,
            plain,
            sample,
            seed,
            out,
            old,
            config,
            db,
        } => report::run(&report::Args {
            game,
            explain,
            why,
            plain,
            sample,
            seed,
            out,
            old,
            config,
            db,
        }),
        Command::Facts {
            game,
            summary,
            time,
            config,
            db,
        } => facts::run(&facts::Args {
            action: match game {
                Some(id) => facts::Action::Game(id),
                None if time => facts::Action::Time,
                // clap requires one of the three, so what is left is --summary
                None => {
                    debug_assert!(summary);
                    facts::Action::Summary
                }
            },
            config,
            db,
        }),
        Command::Weaknesses {
            all,
            phases,
            check_words,
            compare,
            db,
        } => weaknesses::run(&weaknesses::Args {
            all,
            phases,
            check_words,
            compare,
            db,
        }),
        Command::CompareLichess { config, db } => {
            lichess_compare::run(&lichess_compare::Args { config, db })
        }
        Command::Puzzles { action } => match action {
            PuzzleAction::Next { common } => training::next(&common.into()),
            PuzzleAction::Looks { common } => training::looks(&common.into()),
            PuzzleAction::List { theme, common } => {
                training::list(&common.into(), theme.as_deref())
            }
            PuzzleAction::Solve { id, moves, common } => training::solve(&training::SolveArgs {
                id,
                moves,
                common: common.into(),
            }),
        },
        Command::Openings {
            config,
            db,
            tree,
            side,
            drills,
        } => openings::run(&openings::Args {
            config,
            db,
            tree,
            side,
            drills,
        }),
        Command::Due { common } => training::due(&common.into()),
        Command::Today { common } => training::today(&common.into()),
        Command::Games {
            db,
            search,
            moments,
            utc_offset,
        } => match moments {
            Some(text) => games::run_moments(db.as_deref(), &text),
            None => games::run(db.as_deref(), search.as_deref(), utc_offset),
        },
    }
}
