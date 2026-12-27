use coach_core::human::{self, KEPT_PV, Tier, search_limits};
use coach_core::human2::pick1::{self, Before, Picker};
use coach_core::human2;
use coach_core::model::{Fen, MapLine, Eval};
use coach_core::movemap::{grade_map, lines_for_map};
use coach_core::uci::{Collector, parse_bestmove, parse_info};
use coach_core::winchance::GradeThresholds;
use shakmaty::san::San;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Move, Position};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
#[allow(dead_code)]
mod habits;
mod mat;
struct Sf {
    child: Child,
    inp: ChildStdin,
    out: BufReader<std::process::ChildStdout>,
}

impl Sf {
    fn new() -> Sf {
        let mut child = Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../vendor/stockfish"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("stockfish");
        let inp = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut s = Sf { child, inp, out };
        s.send("uci\nisready");
        s.wait("readyok");
        s
    }

    fn send(&mut self, t: &str) {
        writeln!(self.inp, "{t}").unwrap();
        self.inp.flush().unwrap();
    }

    fn line(&mut self) -> String {
        let mut l = String::new();
        assert!(self.out.read_line(&mut l).unwrap() > 0, "stockfish is gone");
        l
    }

    fn wait(&mut self, want: &str) {
        while self.line().trim() != want {}
    }

    /// The app's search (stockfish.rs, human::search): every legal move, depth 12, at most 2,000,000 nodes.
    fn search(&mut self, positions: &[Fen], moves: &[String]) -> Vec<MapLine> {
        let fen = positions.last().unwrap();
        let mut limits = search_limits(fen).unwrap();
        // the quick mode, for choosing between designs only: SF_QUICK=<depth>,<nodes>
        if let Ok(q) = std::env::var("SF_QUICK") {
            let (d, n) = q.split_once(',').unwrap();
            limits.depth = d.parse().unwrap();
            limits.nodes = Some(n.parse().unwrap());
        }
        self.send(&format!(
            "setoption name MultiPV value {}\nsetoption name UCI_LimitStrength value false\nucinewgame\nisready",
            limits.multipv.max(1)
        ));
        self.wait("readyok");
        let repeated = coach_core::history::first_repeat(positions).is_some();
        let place = if repeated {
            format!("position fen {} moves {}", positions[0].0, moves.join(" "))
        } else {
            format!("position fen {}", fen.0)
        };
        self.send(&format!("{place}\ngo depth {} nodes {}", limits.depth, limits.nodes.unwrap()));
        let mut c = Collector::every_move(limits.multipv.max(1));
        loop {
            let l = self.line();
            if let Some(best) = parse_bestmove(&l) {
                let mut lines = lines_for_map(fen, &c.finish(&best).unwrap());
                lines.iter_mut().for_each(|l| l.pv.truncate(KEPT_PV));
                return lines;
            }
            if let Some(i) = parse_info(&l) {
                c.push(i);
            }
        }
    }
}

impl Drop for Sf {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}


fn position(fen: &str) -> Chess {
    fen.parse::<shakmaty::fen::Fen>().unwrap().into_position(CastlingMode::Standard).unwrap()
}

fn uci(m: Move) -> String {
    UciMove::from_move(m, CastlingMode::Standard).to_string()
}

struct Game {
    pos: Chess,
    fens: Vec<Fen>,
    moves: Vec<String>,
    weak: [bool; 2],
}

impl Game {
    fn new(fen: &str) -> Game {
        Game { pos: position(fen), fens: vec![Fen(fen.to_owned())], moves: vec![], weak: [false; 2] }
    }

    fn go(&mut self, m: Move) {
        self.pos.play_unchecked(m);
        self.moves.push(uci(m));
        self.fens.push(Fen(shakmaty::fen::Fen::from_position(&self.pos, EnPassantMode::Legal).to_string()));
    }

    fn side(&self) -> usize {
        usize::from(self.pos.turn() == shakmaty::Color::Black)
    }

    fn before(&self) -> Before {
        let k = self.moves.len();
        Before {
            prev: k.checked_sub(1).map(|i| (self.fens[i].clone(), self.moves[i].clone())),
            own: k.checked_sub(2).map(|i| self.moves[i].clone()),
            own_weak: self.weak[self.side()],
        }
    }

    fn mates(&self) -> Vec<String> {
        self.pos
            .legal_moves()
            .into_iter()
            .filter(|m| {
                let mut after = self.pos.clone();
                after.play_unchecked(*m);
                after.is_checkmate()
            })
            .map(uci)
            .collect()
    }
}


fn main() {
    // stdin: name <tab> start fen <tab> sans (may be empty) <tab> 1 when the mover's own last move was a mistake
    let profile = human2::default_profile().unwrap();
    let mut sf = Sf::new();
    let mut all = vec![];
    for line in std::io::stdin().lines() {
        let line = line.unwrap();
        let c: Vec<&str> = line.split('\t').collect();
        let mut g = Game::new(c[1]);
        for san in c[2].split_whitespace() { let m = san.parse::<San>().unwrap().to_move(&g.pos).unwrap(); g.go(m); }
        let s = g.side(); g.weak[s] = c.get(3) == Some(&"1");
        let fen = g.fens.last().unwrap().clone();
        let before = g.before();
        let lines = sf.search(&g.fens, &g.moves);
        let turn = human2::turn(&fen, &lines).unwrap();
        let judged = human::judge(&fen, &lines).unwrap();
        let graded = grade_map(&fen, &lines, None, false, &GradeThresholds::default());
        let book = coach_core::book::book_moves(&fen, &[], &[]);
        let (_, band_name) = pick1::habit_weights(profile, Tier::Mid).unwrap();
        let band = coach_core::human2::habits::cached(band_name).unwrap();
        let copy = habits::Band::load(band_name).unwrap();
        let (phase, parts) = copy.parts(&fen, &before).unwrap();
        let plain = band.scores(&fen, &before).unwrap();
        let fin = band.finishing_scores(&fen, &before).unwrap();
        // the copy's parts add up to the app's own numbers
        let raw: Vec<f64> = parts.iter().map(|p| p.1.iter().map(|x| x.1 * x.2).sum()).collect();
        let top = raw.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for (i, p) in parts.iter().enumerate() {
            assert!((raw[i] - top - plain[i].1).abs() < 1e-9 && plain[i].0 == p.0);
            let add: f64 = p.2.iter().flatten().map(|x| x.1 * x.2).sum();
            assert!((plain[i].1 + add - fin[i].1).abs() < 1e-9);
        }
        let mut chances = serde_json::Map::new();
        for (picker, bot) in [(Picker::Habits, "natural"), (Picker::HabitsPlain, "unpredictable")] {
            let rows = pick1::habit_tags(picker, &fen, &turn, &before, band).unwrap();
            for tier in Tier::ALL {
                let w = pick1::habit_weights(profile, tier).unwrap().0;
                chances.insert(format!("{bot}-{}", tier.name()), json!(pick1::chances(&turn, &rows, w.of(picker))));
            }
        }
        let rows = pick1::habit_tags(Picker::Habits, &fen, &turn, &before, band).unwrap();
        let moves: Vec<_> = turn.moves.iter().enumerate().map(|(i, m)| {
            let line = lines.iter().find(|l| l.uci == m.uci).unwrap();
            let gr = graded.iter().find(|x| x.uci == m.uci).unwrap();
            let k = parts.iter().position(|p| p.0 == m.uci).unwrap();
            let mv = m.uci.parse::<UciMove>().unwrap().to_move(&g.pos).unwrap();
            let (cp, mate) = match line.eval { Eval::Cp(v) => (Some(v), None), Eval::Mate(v) => (None, Some(v)) };
            json!({"uci": m.uci, "san": San::from_move(&g.pos, mv).to_string(), "cp_white": cp, "mate_white": mate,
                "before": gr.before, "after": gr.after, "grade": m.grade.name(), "kind": m.option.map(|o| o.kind.name()),
                "piece": m.piece.name(), "why": judged.moves[i].kind.map(|k| k.name()), "pv": line.pv,
                "tags": pick1::tag_names().zip(&rows[i]).filter(|(_, v)| **v != 0.0).map(|(n, v)| json!([n, v])).collect::<Vec<_>>(),
                "habit": plain[k].1, "habit_finish": fin[k].1, "book": book.contains(&m.uci),
                "parts": parts[k].1, "finish": parts[k].2, "counts": copy.counts(&fen, &before, &m.uci)})
        }).collect();
        all.push(json!({"name": c[0], "fen": fen.0, "number": turn.number, "phase": phase, "book": book, "moves": moves, "chances": chances,
            "book_chance": Tier::ALL.map(|t| profile.level(t).habits.book_chance(turn.number))}));
    }
    let weights: serde_json::Map<_, _> = Tier::ALL.iter().map(|t| (t.name().to_owned(), json!(pick1::tag_names().zip(&pick1::habit_weights(profile, *t).unwrap().0.habits).collect::<Vec<_>>()))).collect();
    println!("{}", json!({"weights": weights, "positions": all}));
}
