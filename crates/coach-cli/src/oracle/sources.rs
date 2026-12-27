//! The outside references, fetched one request at a time with a plain client name (no contact
//! address): the Lichess puzzle database (CC0), the games export of public accounts, the Lichess
//! tablebase API and plain Stockfish run as a bare process.

use anyhow::{Context, Result, bail};
use coach_adapters::http::PoliteClient;
use coach_core::model::{Eval, Fen};
use coach_core::testing::oracle::fixtures::{Judgment, LichessGame, LichessPly, Puzzle};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const PUZZLE_DB: &str = "https://database.lichess.org/lichess_db_puzzle.csv.zst";
const LICHESS: &str = "https://lichess.org";
const TABLEBASE_API: &str = "https://tablebase.lichess.ovh/standard";
/// A pause between requests to the same service, on top of one at a time.
const PAUSE: Duration = Duration::from_millis(700);

pub struct Web {
    client: PoliteClient,
}

impl Web {
    pub fn new() -> Result<Web> {
        Ok(Web {
            client: PoliteClient::named("chess-correctness-check")?,
        })
    }

    async fn text(&self, url: &str, accept: &str) -> Result<String> {
        tokio::time::sleep(PAUSE).await;
        let response = self.client.get(url, Some(accept)).await?;
        let status = response.status();
        if !status.is_success() {
            bail!("{url} answered {status}");
        }
        response
            .text()
            .await
            .with_context(|| format!("reading {url}"))
    }

    /// Downloads `url` to `path` unless it is already there; a half download is not kept.
    pub async fn download(&self, url: &str, path: &Path) -> Result<()> {
        if path.is_file() {
            return Ok(());
        }
        println!("downloading {url}");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("part");
        let mut response = self.client.get(url, None).await?;
        if !response.status().is_success() {
            bail!("{url} answered {}", response.status());
        }
        let mut file = std::fs::File::create(&part)?;
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk)?;
        }
        std::fs::rename(&part, path)?;
        Ok(())
    }

    /// Up to `max` analysed standard games of a public account that qualify for the corpus.
    pub async fn games_of(&self, user: &str, ask: usize) -> Result<Vec<LichessGame>> {
        let url = format!(
            "{LICHESS}/api/games/user/{user}?analysed=true&evals=true&accuracy=true&moves=true&max={ask}&perfType=bullet,blitz,rapid,classical"
        );
        let text = self.text(&url, "application/x-ndjson").await?;
        Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter_map(|json| game_of(&json))
            .collect())
    }

    /// One public game by its id, as it is on Lichess now.
    pub async fn game(&self, id: &str) -> Result<Option<LichessGame>> {
        let url = format!("{LICHESS}/game/export/{id}?evals=true&accuracy=true&moves=true");
        let text = self.text(&url, "application/json").await?;
        Ok(game_of(&serde_json::from_str(&text)?))
    }

    /// The tablebase API's word for a position: `win`, `draw`, ...
    pub async fn tablebase_category(&self, fen: &Fen) -> Result<String> {
        let url = format!("{TABLEBASE_API}?fen={}", fen.0.replace(' ', "_"));
        let text = self.text(&url, "application/json").await?;
        let json: Value = serde_json::from_str(&text)?;
        json.get("category")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .with_context(|| format!("no category for {}", fen.0))
    }
}

fn number(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64)
}

/// A game of the export, when it is a standard game from the normal start that Lichess analysed
/// move by move and scored for both players. Names are not read.
pub fn game_of(json: &Value) -> Option<LichessGame> {
    if json.get("variant")?.as_str()? != "standard" || json.get("initialFen").is_some() {
        return None;
    }
    let player = |side: &str| {
        let p = json.get("players")?.get(side)?;
        Some((
            u16::try_from(number(p.get("rating"))?).ok()?,
            u8::try_from(number(p.get("analysis")?.get("accuracy"))?).ok()?,
        ))
    };
    let (white_rating, white_accuracy) = player("white")?;
    let (black_rating, black_accuracy) = player("black")?;
    let sans: Vec<String> = json
        .get("moves")?
        .as_str()?
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let analysis: Vec<LichessPly> = json
        .get("analysis")?
        .as_array()?
        .iter()
        .map(|ply| {
            let eval = match (number(ply.get("eval")), number(ply.get("mate"))) {
                (Some(cp), _) => i32::try_from(cp).ok().map(Eval::Cp),
                (None, Some(n)) => i8::try_from(n).ok().map(Eval::Mate),
                (None, None) => None,
            };
            LichessPly {
                eval,
                variation: ply.get("variation").is_some(),
                judgment: ply
                    .get("judgment")
                    .and_then(|j| j.get("name"))
                    .and_then(Value::as_str)
                    .and_then(Judgment::from_name),
            }
        })
        .collect();
    if sans.len() < 10 || analysis.len() != sans.len() {
        return None;
    }
    let game = LichessGame {
        id: json.get("id")?.as_str()?.to_owned(),
        speed: json.get("speed")?.as_str()?.to_owned(),
        white_rating,
        black_rating,
        accuracy: (white_accuracy, black_accuracy),
        sans,
        analysis,
    };
    game.plies().map(|_| game)
}

/// One row of the puzzle database.
pub struct Row {
    pub puzzle: Puzzle,
    pub deviation: i32,
    pub popularity: i32,
    pub plays: u32,
}

/// `PuzzleId,FEN,Moves,Rating,RatingDeviation,Popularity,NbPlays,Themes,...`
pub fn row_of(line: &str) -> Option<Row> {
    let mut f = line.split(',');
    let id = f.next()?;
    let fen = f.next()?;
    let moves = f.next()?;
    let rating = f.next()?.parse().ok()?;
    let deviation = f.next()?.parse().ok()?;
    let popularity = f.next()?.parse().ok()?;
    let plays = f.next()?.parse().ok()?;
    let themes = f.next()?;
    Some(Row {
        puzzle: Puzzle {
            set: String::new(),
            id: id.to_owned(),
            rating,
            fen: Fen(fen.to_owned()),
            moves: moves.split_whitespace().map(str::to_owned).collect(),
            themes: themes.split_whitespace().map(str::to_owned).collect(),
        },
        deviation,
        popularity,
        plays,
    })
}

/// Reads the compressed puzzle database row by row (through `zstd -dc`, nothing is unpacked to
/// disk).
pub fn each_puzzle(database: &Path, mut with: impl FnMut(Row)) -> Result<u64> {
    let mut child = Command::new("zstd")
        .arg("-dc")
        .arg(database)
        .stdout(Stdio::piped())
        .spawn()
        .context("cannot start zstd")?;
    let out = child.stdout.take().context("zstd has no output")?;
    let mut count = 0;
    for line in BufReader::new(out).lines().skip(1) {
        if let Some(row) = row_of(&line?) {
            count += 1;
            with(row);
        }
    }
    let status = child.wait()?;
    if !status.success() {
        bail!("zstd failed on {}", database.display());
    }
    Ok(count)
}

/// Stockfish driven by hand, with no code of the app: the independent reading of scores.
pub struct PlainEngine {
    child: std::process::Child,
    input: std::process::ChildStdin,
    output: std::io::Lines<BufReader<std::process::ChildStdout>>,
    pub name: String,
}

impl PlainEngine {
    pub fn start(program: &Path) -> Result<PlainEngine> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("cannot start {}", program.display()))?;
        let input = child.stdin.take().context("no engine input")?;
        let output = BufReader::new(child.stdout.take().context("no engine output")?).lines();
        let mut engine = PlainEngine {
            child,
            input,
            output,
            name: String::new(),
        };
        engine.send("uci")?;
        for line in engine.until("uciok")? {
            if let Some(name) = line.strip_prefix("id name ") {
                engine.name = name.to_owned();
            }
        }
        Ok(engine)
    }

    fn send(&mut self, command: &str) -> Result<()> {
        writeln!(self.input, "{command}")?;
        self.input.flush()?;
        Ok(())
    }

    /// Every line up to and including the first that starts with `end`.
    fn until(&mut self, end: &str) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        loop {
            let line = self
                .output
                .next()
                .context("the engine closed its output")??;
            let last = line.starts_with(end);
            lines.push(line);
            if last {
                return Ok(lines);
            }
        }
    }

    /// The score lines of the two deepest iterations and `bestmove`, the lines of play cut to
    /// ten moves.
    pub fn search(&mut self, fen: &Fen, depth: u8, multipv: u8) -> Result<Vec<String>> {
        self.send(&format!("setoption name MultiPV value {multipv}"))?;
        self.send("ucinewgame")?;
        self.send("isready")?;
        self.until("readyok")?;
        self.send(&format!("position fen {}", fen.0))?;
        self.send(&format!("go depth {depth}"))?;
        let lines = self.until("bestmove")?;
        let depth_of = |line: &str| {
            let mut words = line.split(' ');
            words.find(|w| *w == "depth")?;
            words.next()?.parse::<u8>().ok()
        };
        let deepest = lines.iter().filter_map(|l| depth_of(l)).max().unwrap_or(0);
        Ok(lines
            .into_iter()
            .filter(|line| {
                line.starts_with("bestmove")
                    || (line.starts_with("info ")
                        && line.contains(" score ")
                        && depth_of(line).is_some_and(|d| d + 1 >= deepest))
            })
            .map(|line| match line.split_once(" pv ") {
                Some((head, pv)) => {
                    let short: Vec<&str> = pv.split(' ').take(10).collect();
                    format!("{head} pv {}", short.join(" "))
                }
                None => line,
            })
            .collect())
    }
}

impl Drop for PlainEngine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10al_2_a_database_row_and_an_exported_game_are_read_without_names() {
        let row = row_of(
            "00008,r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2R1/PqP2bPP/7K b - - 0 24,f2g3 e6e7 b2b1 b3c1,1819,77,95,10446,crushing long,https://lichess.org/game/x#48,,",
        )
        .unwrap();
        assert_eq!(row.puzzle.id, "00008");
        assert_eq!(
            (row.popularity, row.plays, row.puzzle.rating),
            (95, 10446, 1819)
        );
        assert_eq!(row.puzzle.moves.len(), 4);
        assert!(row_of("nonsense").is_none());

        let moves = "e4 e5 Nf3 Nc6 Bc4 Bc5 O-O Nf6 d3 O-O";
        let analysis: Vec<String> = (0..9).map(|i| format!("{{\"eval\":{i}}}")).collect();
        let json = format!(
            r#"{{"id":"abc","variant":"standard","speed":"blitz","players":{{"white":{{"user":{{"name":"Someone"}},"rating":900,"analysis":{{"accuracy":80}}}},"black":{{"rating":950,"analysis":{{"accuracy":70}}}}}},"moves":"{moves}","analysis":[{},{{"mate":-3,"variation":"x","judgment":{{"name":"Blunder"}}}}]}}"#,
            analysis.join(",")
        );
        let game = game_of(&serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(game.accuracy, (80, 70));
        assert_eq!(game.analysis[9].eval, Some(Eval::Mate(-3)));
        assert_eq!(game.analysis[9].judgment, Some(Judgment::Blunder));
        assert!(!format!("{game:?}").contains("Someone"));
        let variant = json.replace("standard", "atomic");
        assert!(game_of(&serde_json::from_str(&variant).unwrap()).is_none());
    }
}
