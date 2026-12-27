//! The corpus files of the correctness check: how they are written and read (plain tab-separated
//! text), the positions derived from the games, and an engine that answers from a recording. The
//! files and their sources are described in `tests/fixtures/oracle/README.md`.

use crate::error::EngineError;
use crate::levels::SplitMix64;
use crate::model::{Analysis, EngineLine, Eval, Fen, Limits, Ply, START_FEN};
use crate::ports::Engine;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, PoisonError};

/// How many positions the exchange and Square control checks read.
pub const POSITIONS: usize = 20_000;
/// The seed of the positions one move away from the games.
pub const POSITION_SEED: u64 = 0x10A1;

/// How many moves of an engine line a recording keeps (the grades read 8).
pub const RECORDED_PV: usize = 10;

/// A puzzle of the Lichess puzzle database. `fen` is the position before the opponent's move,
/// `moves[0]` is that move and `moves[1]` the solver's winning move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Puzzle {
    /// Why it is in the corpus: `sample` (the rating bands), `extra` (tops up the threat check)
    /// or `mate` (more than one mating move at the end).
    pub set: String,
    pub id: String,
    pub rating: u32,
    pub fen: Fen,
    pub moves: Vec<String>,
    pub themes: Vec<String>,
}

impl Puzzle {
    /// The position the solver sees: after the opponent's first move.
    pub fn position(&self) -> Option<Fen> {
        self.fen.after_uci(self.moves.first()?)
    }

    /// The position before the solver's last move, and that move.
    pub fn last_move(&self) -> Option<(Fen, String)> {
        let (last, before) = self.moves.split_last()?;
        let mut fen = self.fen.clone();
        for uci in before {
            fen = fen.after_uci(uci)?;
        }
        Some((fen, last.clone()))
    }
}

pub fn write_puzzles(puzzles: &[Puzzle]) -> String {
    let mut out = String::from("set\tid\trating\tfen\tmoves\tthemes\n");
    for p in puzzles {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            p.set,
            p.id,
            p.rating,
            p.fen.0,
            p.moves.join(" "),
            p.themes.join(" ")
        ));
    }
    out
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// The data lines of a file: no header, no empty lines.
fn rows(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .skip(1)
        .filter(|(_, l)| !l.is_empty())
        .map(|(i, l)| (i + 1, l))
}

pub fn parse_puzzles(text: &str) -> Result<Vec<Puzzle>, String> {
    rows(text)
        .map(|(n, line)| {
            let f: Vec<&str> = line.split('\t').collect();
            let [set, id, rating, fen, moves, themes] = f[..] else {
                return Err(format!("puzzle line {n}: expected 6 fields"));
            };
            Ok(Puzzle {
                set: set.to_owned(),
                id: id.to_owned(),
                rating: rating
                    .parse()
                    .map_err(|e| format!("puzzle line {n}: rating: {e}"))?,
                fen: Fen(fen.to_owned()),
                moves: words(moves),
                themes: words(themes),
            })
        })
        .collect()
}

/// Lichess's word for a move in its computer analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgment {
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Judgment {
    fn letter(self) -> char {
        match self {
            Judgment::Inaccuracy => 'I',
            Judgment::Mistake => 'M',
            Judgment::Blunder => 'B',
        }
    }

    pub fn from_name(name: &str) -> Option<Judgment> {
        match name {
            "Inaccuracy" => Some(Judgment::Inaccuracy),
            "Mistake" => Some(Judgment::Mistake),
            "Blunder" => Some(Judgment::Blunder),
            _ => None,
        }
    }
}

/// What Lichess's analysis says about the position after one move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LichessPly {
    /// From White's view; `Mate(0)` is a checkmate on the board.
    pub eval: Option<Eval>,
    /// Lichess gave a better line, which it does only where it judged the move.
    pub variation: bool,
    pub judgment: Option<Judgment>,
}

/// A public game with Lichess's own computer analysis. Player names are never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LichessGame {
    pub id: String,
    pub speed: String,
    pub white_rating: u16,
    pub black_rating: u16,
    /// Lichess's accuracy of White and Black, the whole number it exports.
    pub accuracy: (u8, u8),
    pub sans: Vec<String>,
    /// One entry per move it analysed, in order.
    pub analysis: Vec<LichessPly>,
}

impl LichessGame {
    /// The moves replayed from the normal start; `None` when one is not legal.
    pub fn plies(&self) -> Option<Vec<Ply>> {
        let mut fen = Fen(START_FEN.to_owned());
        let mut plies = Vec::with_capacity(self.sans.len());
        for san in &self.sans {
            let uci = fen.uci_of_san(san)?;
            let next = fen.after_uci(&uci)?;
            plies.push(Ply {
                san: san.clone(),
                uci,
                fen_before: fen,
                clock_ms: None,
            });
            fen = next;
        }
        Some(plies)
    }
}

fn score_text(eval: Eval) -> String {
    match eval {
        Eval::Cp(cp) => format!("c{cp}"),
        Eval::Mate(n) => format!("m{n}"),
    }
}

fn parse_score(text: &str) -> Option<Eval> {
    if let Some(cp) = text.strip_prefix('c') {
        return cp.parse().ok().map(Eval::Cp);
    }
    text.strip_prefix('m')?.parse().ok().map(Eval::Mate)
}

fn ply_text(ply: &LichessPly) -> String {
    let mut out = ply.eval.map_or_else(|| "-".to_owned(), score_text);
    if ply.variation {
        out.push('v');
    }
    if let Some(j) = ply.judgment {
        out.push(j.letter());
    }
    out
}

fn parse_ply(text: &str) -> Option<LichessPly> {
    let (text, judgment) = match text.chars().last()? {
        'I' => (&text[..text.len() - 1], Some(Judgment::Inaccuracy)),
        'M' => (&text[..text.len() - 1], Some(Judgment::Mistake)),
        'B' => (&text[..text.len() - 1], Some(Judgment::Blunder)),
        _ => (text, None),
    };
    let (score, variation) = match text.strip_suffix('v') {
        Some(rest) => (rest, true),
        None => (text, false),
    };
    let eval = match score {
        "-" => None,
        other => Some(parse_score(other)?),
    };
    Some(LichessPly {
        eval,
        variation,
        judgment,
    })
}

pub fn write_games(games: &[LichessGame]) -> String {
    let mut out =
        String::from("id\tspeed\twhite_rating\tblack_rating\taccuracy\tmoves\tanalysis\n");
    for g in games {
        let analysis: Vec<String> = g.analysis.iter().map(ply_text).collect();
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{} {}\t{}\t{}\n",
            g.id,
            g.speed,
            g.white_rating,
            g.black_rating,
            g.accuracy.0,
            g.accuracy.1,
            g.sans.join(" "),
            analysis.join(" ")
        ));
    }
    out
}

pub fn parse_games(text: &str) -> Result<Vec<LichessGame>, String> {
    rows(text)
        .map(|(n, line)| {
            let bad = |what: &str| format!("game line {n}: {what}");
            let f: Vec<&str> = line.split('\t').collect();
            let [id, speed, white, black, accuracy, sans, analysis] = f[..] else {
                return Err(bad("expected 7 fields"));
            };
            let (a, b) = accuracy.split_once(' ').ok_or_else(|| bad("accuracy"))?;
            Ok(LichessGame {
                id: id.to_owned(),
                speed: speed.to_owned(),
                white_rating: white.parse().map_err(|_| bad("rating"))?,
                black_rating: black.parse().map_err(|_| bad("rating"))?,
                accuracy: (
                    a.parse().map_err(|_| bad("accuracy"))?,
                    b.parse().map_err(|_| bad("accuracy"))?,
                ),
                sans: words(sans),
                analysis: analysis
                    .split_whitespace()
                    .map(|t| parse_ply(t).ok_or_else(|| bad("analysis")))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

/// About `target` positions from the games: every position of every game once, then positions one
/// legal move away from them, picked with a fixed seed, so the same games give the same list.
pub fn positions(games: &[LichessGame], target: usize, seed: u64) -> Vec<Fen> {
    let mut seen = HashSet::new();
    let mut out: Vec<Fen> = Vec::new();
    for plies in games.iter().filter_map(LichessGame::plies) {
        let end = plies.last().and_then(|p| p.fen_before.after_uci(&p.uci));
        for fen in plies.into_iter().map(|p| p.fen_before).chain(end) {
            if seen.insert(fen.position_key()) {
                out.push(fen);
            }
        }
    }
    let base = out.len();
    let mut random = SplitMix64::new(seed);
    // a bounded number of tries, so a small corpus cannot loop for ever
    for _ in 0..target.saturating_mul(4) {
        if out.len() >= target || base == 0 {
            break;
        }
        let Some(from) = out.get(random.below(base)) else {
            break;
        };
        let moves = from.legal_ucis();
        let Some(uci) = moves.get(random.below(moves.len())) else {
            continue;
        };
        if let Some(next) = from.after_uci(uci)
            && seen.insert(next.position_key())
        {
            out.push(next);
        }
    }
    out
}

/// One search of a recording: the position, depth and number of lines asked, and the answer.
pub type Key = (String, u8, u8);

fn key(fen: &Fen, limits: Limits) -> Key {
    (fen.0.clone(), limits.depth, limits.multipv)
}

/// The key of a search that was told its moves: they follow the start position, as in the UCI
/// `position` command, so one column holds both kinds (Step 10am).
fn history_key(start: &Fen, moves: &[String], limits: Limits) -> Key {
    if moves.is_empty() {
        return key(start, limits);
    }
    let told = format!("{} moves {}", start.0, moves.join(" "));
    (told, limits.depth, limits.multipv)
}

/// Engine answers by search, in a stable order.
pub type Answers = BTreeMap<Key, Vec<EngineLine>>;

/// The recording kept as it is, with the searches it lacks added from a live run (`coach oracle
/// --fill`, Step 10ak): a recorded answer always wins, so nothing the tests replay changes.
pub fn fill_answers(recorded: Answers, asked: Answers) -> Answers {
    let mut all = asked;
    all.extend(recorded);
    all
}

pub fn write_answers(answers: &Answers) -> String {
    let mut out = String::from("depth\tmultipv\tfen\tlines\n");
    for ((fen, depth, multipv), lines) in answers {
        out.push_str(&format!("{depth}\t{multipv}\t{fen}"));
        for line in lines {
            out.push('\t');
            out.push_str(&score_text(line.eval));
            for uci in line.pv.iter().take(RECORDED_PV) {
                out.push(' ');
                out.push_str(uci);
            }
        }
        out.push('\n');
    }
    out
}

pub fn parse_answers(text: &str) -> Result<Answers, String> {
    let mut out = Answers::new();
    for (n, line) in rows(text) {
        let bad = |what: &str| format!("answer line {n}: {what}");
        let mut f = line.split('\t');
        let depth = f
            .next()
            .and_then(|d| d.parse().ok())
            .ok_or_else(|| bad("depth"))?;
        let multipv = f
            .next()
            .and_then(|d| d.parse().ok())
            .ok_or_else(|| bad("multipv"))?;
        let fen = f.next().ok_or_else(|| bad("fen"))?.to_owned();
        let lines = f
            .map(|text| {
                let mut parts = text.split(' ');
                let eval = parts
                    .next()
                    .and_then(parse_score)
                    .ok_or_else(|| bad("score"))?;
                Ok(EngineLine {
                    eval,
                    pv: parts.map(str::to_owned).collect(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        out.insert((fen, depth, multipv), lines);
    }
    Ok(out)
}

/// An engine that answers from a recording. A search that was not recorded is an error, so a
/// change that asks the engine something new cannot pass silently.
#[derive(Default)]
pub struct Recorded {
    answers: Answers,
}

impl Recorded {
    pub fn new(answers: Answers) -> Recorded {
        Recorded { answers }
    }
}

impl Recorded {
    fn answer(&self, key: Key) -> Result<Analysis, EngineError> {
        self.answers
            .get(&key)
            .map(|lines| Analysis {
                lines: lines.clone(),
            })
            .ok_or_else(|| {
                let (position, depth, multipv) = key;
                EngineError::Failed(format!(
                    "no recorded answer for depth {depth} multipv {multipv}: {position}"
                ))
            })
    }
}

impl Engine for Recorded {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.answer(key(fen, limits))
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        self.answer(history_key(start, moves, limits))
    }
}

/// Passes every search to a real engine and keeps what it answered, its lines cut to
/// `RECORDED_PV` moves, so a replay sees exactly what this run saw.
pub struct Recorder<E> {
    engine: E,
    answers: Mutex<Answers>,
}

impl<E> Recorder<E> {
    pub fn new(engine: E) -> Recorder<E> {
        Recorder {
            engine,
            answers: Mutex::new(Answers::new()),
        }
    }

    /// Every answer given so far.
    pub fn answers(&self) -> Answers {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl<E> Recorder<E> {
    fn keep(&self, key: Key, mut analysis: Analysis) -> Analysis {
        for line in &mut analysis.lines {
            line.pv.truncate(RECORDED_PV);
        }
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, analysis.lines.clone());
        analysis
    }
}

impl<E: Engine> Engine for Recorder<E> {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        let analysis = self.engine.analyse(fen, limits).await?;
        Ok(self.keep(key(fen, limits), analysis))
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let analysis = self.engine.analyse_after(start, moves, limits).await?;
        Ok(self.keep(history_key(start, moves, limits), analysis))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10al_3_games_puzzles_and_answers_are_written_and_read_back() {
        let game = LichessGame {
            id: "abc".to_owned(),
            speed: "blitz".to_owned(),
            white_rating: 900,
            black_rating: 1100,
            accuracy: (90, 61),
            sans: words("f3 e5 g4 Qh4#"),
            analysis: vec![
                LichessPly {
                    eval: Some(Eval::Cp(-30)),
                    variation: false,
                    judgment: None,
                },
                LichessPly {
                    eval: Some(Eval::Cp(-379)),
                    variation: true,
                    judgment: Some(Judgment::Blunder),
                },
                LichessPly {
                    eval: Some(Eval::Mate(-1)),
                    variation: true,
                    judgment: Some(Judgment::Mistake),
                },
                LichessPly {
                    eval: None,
                    variation: false,
                    judgment: None,
                },
            ],
        };
        let text = write_games(std::slice::from_ref(&game));
        assert_eq!(parse_games(&text), Ok(vec![game.clone()]));
        assert_eq!(game.plies().map(|p| p.len()), Some(4));
        assert!(parse_games("h\nabc\tblitz\n").is_err());

        let puzzle = Puzzle {
            set: "sample".to_owned(),
            id: "00008".to_owned(),
            rating: 1819,
            fen: Fen("r6k/pp2r2p/4Rp1Q/3p4/8/1N1P2R1/PqP2bPP/7K b - - 0 24".to_owned()),
            moves: words("f2g3 e6e7 b2b1 b3c1 b1c1 h6c1"),
            themes: words("crushing long"),
        };
        let text = write_puzzles(std::slice::from_ref(&puzzle));
        assert_eq!(parse_puzzles(&text), Ok(vec![puzzle.clone()]));
        assert!(puzzle.position().is_some_and(|p| p.white_to_move()));
        assert_eq!(puzzle.last_move().map(|(_, m)| m), Some("h6c1".to_owned()));

        let mut answers = Answers::new();
        answers.insert(
            (START_FEN.to_owned(), 12, 2),
            vec![
                EngineLine {
                    eval: Eval::Cp(30),
                    pv: words("e2e4 e7e5"),
                },
                EngineLine {
                    eval: Eval::Mate(-2),
                    pv: Vec::new(),
                },
            ],
        );
        assert_eq!(parse_answers(&write_answers(&answers)), Ok(answers));
    }

    #[test]
    fn s10al_7_the_position_corpus_is_the_games_and_their_neighbours_and_is_repeatable() {
        let game = LichessGame {
            id: "a".to_owned(),
            speed: "blitz".to_owned(),
            white_rating: 1,
            black_rating: 1,
            accuracy: (1, 1),
            sans: words("e4 e5 Nf3 Nc6"),
            analysis: Vec::new(),
        };
        let games = [game.clone(), game];
        let list = positions(&games, 40, 1);
        assert_eq!(list.len(), 40);
        assert_eq!(list, positions(&games, 40, 1));
        // the five positions of the game come first, each once
        assert_eq!(list[0].0, START_FEN);
        assert_eq!(
            list.iter()
                .map(Fen::position_key)
                .collect::<HashSet<_>>()
                .len(),
            40
        );
        assert!(positions(&[], 10, 1).is_empty());
    }

    #[test]
    fn s10ak_32_fill_keeps_every_recorded_answer_and_adds_only_the_missing_ones() {
        let line = |cp: i32, uci: &str| EngineLine {
            eval: Eval::Cp(cp),
            pv: vec![uci.to_owned()],
        };
        let k = |fen: &str| (fen.to_owned(), 12, 1);
        let recorded: Answers = [
            (k("a"), vec![line(10, "e2e4")]),
            (k("b"), vec![line(20, "d2d4")]),
        ]
        .into_iter()
        .collect();
        // the live run answers "a" differently and also searched "c", a follow-up never recorded
        let asked: Answers = [
            (k("a"), vec![line(11, "g1f3")]),
            (k("c"), vec![line(30, "c2c4")]),
        ]
        .into_iter()
        .collect();
        let filled = fill_answers(recorded.clone(), asked);
        assert_eq!(filled.len(), 3);
        assert_eq!(
            filled.get(&k("a")),
            recorded.get(&k("a")),
            "the recording wins"
        );
        assert_eq!(filled.get(&k("c")), Some(&vec![line(30, "c2c4")]));
        // written out, every recorded row is still there, unchanged
        let before = write_answers(&recorded);
        let after = write_answers(&filled);
        assert!(before.lines().all(|row| after.lines().any(|r| r == row)));
        assert_eq!(after.lines().count(), before.lines().count() + 1);
    }
}
