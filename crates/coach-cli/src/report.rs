//! `coach report`: your worst moves across the analysed games, or with a game id both players'
//! accuracy and grade counts for that game.

use crate::db;
use anyhow::{Context, Result};
use coach_core::clock::clk_text;
use coach_core::error::StoreError;
use coach_core::grades::{Grade, accuracies, grade_counts, grade_game_with};
use coach_core::labels::first_mover;
use coach_core::model::{Color, Eval, GameId, LOCAL_USER, PlyEval, StoredGame, UserId};
use coach_core::ports::Store;
use coach_core::report::{WorstMove, worst_moves};
use coach_core::winchance::GradeThresholds;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// How many moves the report shows.
pub const TOP: usize = 10;

pub struct Args {
    /// A game id: print that game's accuracy and grades instead of the worst-moves list.
    pub game: Option<i64>,
    /// With a game id: also print the card of every move (Step 10z).
    pub explain: bool,
    /// Without a game id: how many weak moves get a reason for the better move (Step 10ai).
    pub why: bool,
    /// Without a game id: check every card against the sentence rules (Step 10av).
    pub plain: bool,
    /// Without a game id: write this many random weak cards, old text beside the new (Step 10av).
    pub sample: Option<usize>,
    /// The seed of the random pick for `sample`.
    pub seed: u64,
    /// Where `sample` writes; defaults to docs/evidence/step-10av-cards-sample.md.
    pub out: Option<PathBuf>,
    /// The old cards (a TSV saved from the code before Step 10av); defaults to
    /// docs/evidence/step-10av-old-cards.tsv.
    pub old: Option<PathBuf>,
    pub config: PathBuf,
    pub db: Option<PathBuf>,
}

/// Where `--sample` writes by default.
pub const SAMPLE_OUT: &str = "docs/evidence/step-10av-cards-sample.md";
/// Where `--sample` reads the old cards by default.
pub const SAMPLE_OLD: &str = "docs/evidence/step-10av-old-cards.tsv";

fn date(m: &WorstMove) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        m.played_at.year(),
        u8::from(m.played_at.month()),
        m.played_at.day()
    )
}

fn label(m: &WorstMove) -> &'static str {
    use coach_core::model::MoveLabel::*;
    match m.label {
        Inaccuracy => "inaccuracy",
        Mistake => "mistake",
        Blunder => "blunder",
    }
}

/// The report text. `analysed` is how many games have evals, `rows` the worst moves.
pub fn render(rows: &[(WorstMove, u32)], analysed: usize) -> String {
    if analysed == 0 {
        return "no analysed games yet. Run: coach analyze --all\n".to_owned();
    }
    if rows.is_empty() {
        return format!(
            "{analysed} analysed games, and none of your moves lost enough to be labelled\n"
        );
    }
    let mut out = format!(
        "{:>3}  {:>5}  {:<10}  {:<8}  {:<8}  {:<8}  {:>5}  {:<10}  {}\n",
        "#", "game", "date", "move", "played", "best", "drop", "label", "opponent"
    );
    for (i, (m, _)) in rows.iter().enumerate() {
        out += &format!(
            "{:>3}  {:>5}  {:<10}  {:<8}  {:<8}  {:<8}  {:>5.1}  {:<10}  {}\n",
            i + 1,
            m.game.0,
            date(m),
            m.move_text(),
            m.played_san,
            m.best_san.as_deref().unwrap_or("-"),
            m.drop,
            label(m),
            m.opponent
        );
    }
    out += &format!(
        "worst {} of {analysed} analysed games; drop = win-chance points your move gave up\n",
        rows.len()
    );
    out
}

/// A card for the terminal. On the screen the engine's moves stand under "Best play goes on like
/// this:"; here nothing follows, so the sentence is left out or ends in a full stop.
fn printed(card: &coach_core::explain::MoveExplanation) -> Vec<String> {
    coach_core::explain::lines(card)
        .into_iter()
        .map(|line| {
            let line = line
                .strip_suffix(" Best play goes on like this:")
                .unwrap_or(&line);
            line.strip_suffix(':')
                .map_or_else(|| line.to_owned(), |l| format!("{l}."))
        })
        .collect()
}

/// `coach report <game> --explain`: the card of every move, as the review shows it.
pub fn render_cards(game: &StoredGame, evals: &[PlyEval], thresholds: &GradeThresholds) -> String {
    if game.plies.is_empty() || evals.len() != game.plies.len() + 1 {
        return String::new();
    }
    let first = first_mover(&game.plies);
    let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
    let graded = grade_game_with(evals, &game.plies, first, &seconds, thresholds);
    let facts = coach_core::movefacts::facts_graded(evals, game, &graded).unwrap_or_default();
    let cards =
        coach_core::explain::explain_game(evals, &game.plies, &graded, &facts, game.my_color);
    let mut out = String::from("\ncards (one per move)\n");
    for (ply, card) in game.plies.iter().zip(cards) {
        let Some(card) = card else { continue };
        let number = ply.fen_before.0.split_whitespace().nth(5).unwrap_or("?");
        let dots = if ply.fen_before.white_to_move() {
            "."
        } else {
            "..."
        };
        out += &format!("\n{number}{dots} {}\n", ply.san);
        for line in printed(&card) {
            out += &format!("  {line}\n");
        }
    }
    out
}

/// `n` distinct positions out of `len`, in a fixed random order for `seed` (splitmix64 and a
/// Fisher-Yates shuffle, so a sample is the same on every machine).
pub fn sample_indices(len: usize, n: usize, seed: u64) -> Vec<usize> {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut all: Vec<usize> = (0..len).collect();
    for i in (1..all.len()).rev() {
        let j = usize::try_from(next() % (i as u64 + 1)).unwrap_or(0);
        all.swap(i, j);
    }
    all.truncate(n);
    all
}

/// The old cards by game id and move heading ("19... gxf4"): the lines of the TSV that
/// `docs/evidence/step-10av-old-cards.tsv` holds (game, date, heading, grade, lines joined by " ¶ ").
pub fn parse_old_cards(tsv: &str) -> std::collections::HashMap<(i64, String), String> {
    tsv.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let game = cols.next()?.parse::<i64>().ok()?;
            let (_date, head, _grade) = (cols.next()?, cols.next()?, cols.next()?);
            let text = cols.next()?;
            Some(((game, head.to_owned()), text.to_owned()))
        })
        .collect()
}

/// `coach report --sample N`: `n` random weak cards of the analysed own games, both sides' moves,
/// with the old text beside the new and a good/bad box to tick (Step 10av, S10av-13). Games are
/// named by id and date.
pub fn render_sample(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &GradeThresholds,
    old: &std::collections::HashMap<(i64, String), String>,
    n: usize,
    seed: u64,
) -> String {
    struct Pick {
        game: i64,
        date: String,
        head: String,
        by: &'static str,
        card: coach_core::explain::MoveExplanation,
    }
    let mut weak: Vec<Pick> = Vec::new();
    for (id, game, evals) in games {
        if game.plies.is_empty() || evals.len() != game.plies.len() + 1 {
            continue;
        }
        let first = first_mover(&game.plies);
        let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
        let graded = grade_game_with(evals, &game.plies, first, &seconds, thresholds);
        let facts = coach_core::movefacts::facts_graded(evals, game, &graded).unwrap_or_default();
        let cards =
            coach_core::explain::explain_game(evals, &game.plies, &graded, &facts, game.my_color);
        let date = format!(
            "{:04}-{:02}-{:02}",
            game.played_at.year(),
            u8::from(game.played_at.month()),
            game.played_at.day()
        );
        for ((ply, card), g) in game.plies.iter().zip(cards).zip(&graded) {
            let weak_grade = matches!(
                g.grade,
                Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
            );
            let Some(card) = card.filter(|_| weak_grade) else {
                continue;
            };
            let number = ply.fen_before.0.split_whitespace().nth(5).unwrap_or("?");
            let dots = if ply.fen_before.white_to_move() {
                "."
            } else {
                "..."
            };
            let mover = if ply.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            let by = match game.my_color {
                Some(c) if c == mover => "you",
                Some(_) => "your opponent",
                None => "White or Black (no side is yours)",
            };
            weak.push(Pick {
                by,
                game: id.0,
                date: date.clone(),
                head: format!("{number}{dots} {}", ply.san),
                card,
            });
        }
    }
    let picks = sample_indices(weak.len(), n, seed);
    let mut out = format!(
        "# Step 10av: {} weak cards to mark\n\nThe sample is {} of {} weak cards (both sides' moves) of your analysed games, picked with seed {seed}. Mark each new card good or bad: good means it is clear, true to the board, and says what went wrong in your words. 90 or more good passes the step; every bad one becomes a break.\n",
        picks.len(),
        picks.len(),
        weak.len()
    );
    for (i, at) in picks.iter().enumerate() {
        let Some(p) = weak.get(*at) else { continue };
        let old_text = old
            .get(&(p.game, p.head.clone()))
            .map_or_else(|| "(not saved)".to_owned(), |t| t.replace(" ¶ ", " / "));
        out += &format!(
            "\n## {}. Game {} ({}), {}\n\n- Move by: {}\n- Old: {old_text}\n- New: {}\n- Numbers: {}\n- [ ] good  - [ ] bad\n",
            i + 1,
            p.game,
            p.date,
            p.head,
            p.by,
            printed(&p.card)
                .into_iter()
                .filter(|l| !l.starts_with(&p.card.chance))
                .collect::<Vec<_>>()
                .join(" / "),
            format_args!("{}, {}", p.card.chance, p.card.score)
        );
    }
    out
}

/// `coach report --plain`: every card of every analysed own game against the sentence rules
/// (Step 10av): at most two sentences, none over 20 words, no bracket or number in a sentence, a
/// reason in every fix, the person's point of view, and only moves the stored lines hold.
pub fn render_plain(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &GradeThresholds,
) -> String {
    use coach_core::testing::oracle::plain::{Rule, Tally, scan_game};
    let mut tally = Tally::default();
    let mut no_facts: Vec<i64> = Vec::new();
    for (id, game, evals) in games {
        if game.plies.is_empty() || evals.len() != game.plies.len() + 1 {
            continue;
        }
        let first = first_mover(&game.plies);
        let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
        let graded = grade_game_with(evals, &game.plies, first, &seconds, thresholds);
        // no facts means no stored reasons, and every weak card would fall back to the generic
        // sentence: say so, never pass quietly
        let Some(facts) = coach_core::movefacts::facts_graded(evals, game, &graded) else {
            no_facts.push(id.0);
            continue;
        };
        scan_game(
            &id.0.to_string(),
            evals,
            &game.plies,
            &graded,
            &facts,
            game.my_color,
            &mut tally,
        );
    }
    let mut out = format!(
        "{} cards, {} of weak moves ({} with a fix); the longest sentence has {} words\n",
        tally.cards, tally.weak, tally.with_fix, tally.longest
    );
    for rule in Rule::ALL {
        out += &format!(
            "{}: {} cards break it\n",
            rule.name(),
            tally.broken.get(&rule).copied().unwrap_or(0)
        );
    }
    out += &format!("cards that break any rule: {}\n", tally.failing);
    out += &format!(
        "games whose move facts could not be built: {}{}\n",
        no_facts.len(),
        if no_facts.is_empty() {
            String::new()
        } else {
            format!(" (ids {no_facts:?})")
        }
    );
    for miss in tally.misses.iter().take(40) {
        out += &format!("  {miss}\n");
    }
    out
}

/// `coach report --why`: over every analysed own game (study and engine games are left out, as
/// `load` leaves them out), how many weak moves (Inaccuracy or worse, both
/// sides) get at least one reason for the better move on their card, and how often each reason
/// is said (Step 10ai).
pub fn render_why(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &GradeThresholds,
) -> String {
    let (mut weak, mut with) = (0usize, 0usize);
    let mut kinds: std::collections::BTreeMap<&'static str, usize> = Default::default();
    for (_, game, evals) in games {
        if game.plies.is_empty() || evals.len() != game.plies.len() + 1 {
            continue;
        }
        let first = first_mover(&game.plies);
        let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
        let graded = grade_game_with(evals, &game.plies, first, &seconds, thresholds);
        let reasons = coach_core::explain::why_game(evals, &game.plies, &graded);
        for (g, found) in graded.iter().zip(&reasons) {
            if !matches!(
                g.grade,
                Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
            ) {
                continue;
            }
            weak += 1;
            with += usize::from(!found.is_empty());
            for r in found {
                use coach_core::why::Reason::*;
                let kind = match r {
                    Mates { .. } => "forces mate",
                    WinsMaterial { .. } => "wins material",
                    StopsThreat { .. } => "stops a threat",
                    MakesThreat { .. } => "makes a threat",
                    KeepsLead { .. } => "keeps the score",
                };
                *kinds.entry(kind).or_insert(0) += 1;
            }
        }
    }
    let share = if weak == 0 {
        0.0
    } else {
        100.0 * with as f64 / weak as f64
    };
    let mut out = format!(
        "weak moves (Inaccuracy or worse, both sides): {weak}; with a reason for the better move: {with} ({share:.1}%)\n"
    );
    for (kind, n) in kinds {
        out += &format!("  {kind}: {n}\n");
    }
    out
}

/// `coach report <game>`: each player's accuracy and how many of their moves got each grade.
pub fn render_game(
    id: GameId,
    game: &StoredGame,
    evals: &[PlyEval],
    thresholds: &GradeThresholds,
) -> String {
    let n = id.0;
    if game.plies.is_empty() || evals.len() != game.plies.len() + 1 {
        return format!(
            "game {n} is not fully analysed yet. Run: coach analyze --game {n}\n{}",
            clock_table(game)
        );
    }
    let first = first_mover(&game.plies);
    // the runner-up each row stored, the same call the review and the analysis make, so Great
    // and Brilliant show here too
    let seconds: Vec<Option<Eval>> = evals.iter().map(|r| r.second).collect();
    let graded = grade_game_with(evals, &game.plies, first, &seconds, thresholds);
    let mine = |c: Color, name: &str| {
        if game.my_color == Some(c) {
            format!("{name} (you)")
        } else {
            name.to_owned()
        }
    };
    let mut out = format!(
        "game {n}: {} vs {}, {:04}-{:02}-{:02}\n\n",
        mine(Color::White, &game.white),
        mine(Color::Black, &game.black),
        game.played_at.year(),
        u8::from(game.played_at.month()),
        game.played_at.day()
    );
    let acc = accuracies(&graded);
    let text = |a: Option<f64>| a.map_or_else(|| "-".to_owned(), |a| format!("{a:.1}"));
    out += &format!("{:<12} {:>7} {:>7}\n", "", "White", "Black");
    out += &format!(
        "{:<12} {:>7} {:>7}\n",
        "accuracy",
        text(acc.white),
        text(acc.black)
    );
    let (white, black) = (
        grade_counts(&graded, Color::White),
        grade_counts(&graded, Color::Black),
    );
    for (i, g) in Grade::ALL.iter().enumerate() {
        out += &format!(
            "{:<12} {:>7} {:>7}\n",
            g.name(),
            white.get(i).copied().unwrap_or(0),
            black.get(i).copied().unwrap_or(0)
        );
    }
    out += "\naccuracy: Lichess's move formula, averaged as (mean + harmonic mean) / 2; not chess.com's number\n";
    if seconds.iter().all(Option::is_none) {
        out += "this game was analysed before the runner-up was stored, so great and brilliant show 0; run: coach analyze --game ";
        out += &format!("{n}\n");
    }
    out + &clock_table(game)
}

/// What each side had left after every move, when the game has clocks (Step 10ad).
fn clock_table(game: &StoredGame) -> String {
    if game.plies.iter().all(|p| p.clock_ms.is_none()) {
        return String::new();
    }
    let mut out = format!(
        "\nclocks (time control {})\n{:<7} {:<10} {:>8}\n",
        game.time_control.as_pgn(),
        "move",
        "played",
        "left"
    );
    for ply in &game.plies {
        let fields: Vec<&str> = ply.fen_before.0.split_whitespace().collect();
        let dots = if fields.get(1) == Some(&"b") {
            "..."
        } else {
            "."
        };
        let number = format!("{}{dots}", fields.get(5).copied().unwrap_or("?"));
        let left = ply
            .clock_ms
            .map_or_else(|| "-".to_owned(), |ms| clk_text(u64::from(ms)));
        out += &format!("{number:<7} {:<10} {left:>8}\n", ply.san);
    }
    out
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach report: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Every game of the local user with its saved evals (empty when never analysed).
pub async fn load(db_flag: Option<&Path>) -> Result<Vec<(GameId, StoredGame, Vec<PlyEval>)>> {
    let store = db::open(db_flag).await?;
    let user = UserId(LOCAL_USER.into());
    let mut out = Vec::new();
    for id in store
        .game_ids(&user)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?
    {
        let game = store
            .game(&user, id)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let evals = store
            .ply_evals(id)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        out.push((id, game, evals));
    }
    Ok(out)
}

/// One game of the local user with its saved evals.
async fn load_one(db_flag: Option<&Path>, id: GameId) -> Result<(StoredGame, Vec<PlyEval>)> {
    let store = db::open(db_flag).await?;
    let user = UserId(LOCAL_USER.into());
    let game = store.game(&user, id).await.map_err(|e| match e {
        StoreError::NotFound(_) => {
            anyhow::anyhow!("no game with id {}. `coach report` shows the ids", id.0)
        }
        other => anyhow::anyhow!("{other}"),
    })?;
    let evals = store
        .ply_evals(id)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok((game, evals))
}

fn try_run(args: &Args) -> Result<String> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    if let Some(n) = args.game {
        let (game, evals) = runtime.block_on(load_one(args.db.as_deref(), GameId(n)))?;
        let thresholds = GradeThresholds {
            labels: config.thresholds(),
            ..GradeThresholds::default()
        };
        let mut text = render_game(GameId(n), &game, &evals, &thresholds);
        if args.explain {
            text += &render_cards(&game, &evals, &thresholds);
        }
        return Ok(text);
    }
    let games = runtime.block_on(load(args.db.as_deref()))?;
    if let Some(n) = args.sample {
        let thresholds = GradeThresholds {
            labels: config.thresholds(),
            ..GradeThresholds::default()
        };
        let old_path = args
            .old
            .clone()
            .unwrap_or_else(|| PathBuf::from(SAMPLE_OLD));
        let old = std::fs::read_to_string(&old_path).unwrap_or_default();
        let text = render_sample(&games, &thresholds, &parse_old_cards(&old), n, args.seed);
        let out = args
            .out
            .clone()
            .unwrap_or_else(|| PathBuf::from(SAMPLE_OUT));
        std::fs::write(&out, &text).with_context(|| format!("cannot write {}", out.display()))?;
        return Ok(format!(
            "wrote {} to {}\n",
            n.min(text.matches("\n## ").count()),
            out.display()
        ));
    }
    if args.why {
        let thresholds = GradeThresholds {
            labels: config.thresholds(),
            ..GradeThresholds::default()
        };
        return Ok(render_why(&games, &thresholds));
    }
    if args.plain {
        let thresholds = GradeThresholds {
            labels: config.thresholds(),
            ..GradeThresholds::default()
        };
        return Ok(render_plain(&games, &thresholds));
    }
    let analysed = games
        .iter()
        .filter(|(_, g, e)| !g.plies.is_empty() && e.len() == g.plies.len() + 1)
        .count();
    let rows = worst_moves(&games, &config.thresholds(), TOP);
    Ok(render(&rows, analysed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::{
        Color, Eval, Fen, GameResult, MoveLabel, Ply, START_FEN, SourceName, TimeControl,
    };
    use time::OffsetDateTime;

    /// 1. a4 h5 2. a5 with the engine's best move and a far-worse runner-up stored for plies 2 and 3.
    fn stored_game() -> (StoredGame, Vec<PlyEval>) {
        let mut fen = Fen(START_FEN.into());
        let mut plies = Vec::new();
        for uci in ["a2a4", "h7h5", "a4a5"] {
            plies.push(Ply {
                san: uci.into(),
                uci: uci.into(),
                fen_before: fen.clone(),
                clock_ms: None,
            });
            fen = fen.after_uci(uci).unwrap();
        }
        let game = StoredGame {
            user: UserId("local".into()),
            source: SourceName::Lichess,
            source_id: "1".into(),
            pgn: String::new(),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: Some(Color::White),
            result: GameResult::Draw,
            time_control: TimeControl::Unknown,
            my_rating: None,
            opening_eco: None,
            details: coach_core::details::GameDetails::default(),
            plies,
        };
        let row = |ply: u32, best: Option<&str>, second: Option<Eval>| PlyEval {
            best_uci: best.map(str::to_owned),
            second,
            ..PlyEval::bare(ply, Eval::Cp(0))
        };
        let rows = vec![
            row(0, None, None),
            row(1, Some("h7h5"), Some(Eval::Cp(300))),
            row(2, Some("a4a5"), Some(Eval::Cp(-300))),
            row(3, None, None),
        ];
        (game, rows)
    }

    #[test]
    fn s10u_1_the_game_report_uses_the_stored_runner_ups_for_great() {
        let (game, rows) = stored_game();
        let text = render_game(GameId(7), &game, &rows, &GradeThresholds::default());
        let line = |name: &str| {
            text.lines()
                .find(|l| l.starts_with(name))
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            line("great").split_whitespace().collect::<Vec<_>>(),
            ["great", "1", "1"],
            "{text}"
        );
        assert_eq!(
            line("best").split_whitespace().collect::<Vec<_>>(),
            ["best", "0", "0"],
            "{text}"
        );
        assert!(!text.contains("not stored yet"), "{text}");
    }

    #[test]
    fn s10u_1_a_game_without_runner_ups_still_reports_and_says_so() {
        let (game, mut rows) = stored_game();
        for r in &mut rows {
            r.second = None;
        }
        let text = render_game(GameId(7), &game, &rows, &GradeThresholds::default());
        assert!(
            text.lines()
                .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["great", "0", "0"]),
            "{text}"
        );
        assert!(
            text.contains("analysed before the runner-up was stored"),
            "{text}"
        );
    }

    fn row(game: i64, drop: f64, color: Color) -> (WorstMove, u32) {
        (
            WorstMove {
                game: GameId(game),
                opponent: "bob".into(),
                played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
                move_number: 12,
                color,
                played_san: "Qh5".into(),
                best_san: Some("Nf3".into()),
                drop,
                label: MoveLabel::Blunder,
            },
            22,
        )
    }

    #[test]
    fn s5_10_report_has_one_line_per_move_with_all_columns() {
        let text = render(
            &[row(3, 41.26, Color::White), row(4, 30.0, Color::Black)],
            5,
        );
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].contains("played") && lines[0].contains("best") && lines[0].contains("drop")
        );
        assert!(
            lines[1].contains("2023-11-14") && lines[1].contains("12.") && lines[1].contains("Qh5")
        );
        assert!(
            lines[1].contains("Nf3") && lines[1].contains("41.3") && lines[1].contains("blunder")
        );
        assert!(lines[2].contains("12..."), "{}", lines[2]);
        assert!(lines[3].contains("worst 2 of 5 analysed games"));
    }

    /// S10z-12: `--explain` prints a card for every move after the grade table.
    #[test]
    fn s10z_12_explain_prints_a_card_for_every_move() {
        let (game, rows) = stored_game();
        let text = render_cards(&game, &rows, &GradeThresholds::default());
        assert!(text.starts_with("\ncards (one per move)\n"), "{text}");
        for san in ["a2a4", "h7h5", "a4a5"] {
            assert!(text.contains(&format!(" {san}\n")), "{san} in {text}");
        }
        // every card starts with a verdict line and says the chance to win (Step 10br: here it stays)
        let chances = text.matches("  Your chance to win: stays 50%, score 0.0\n");
        assert_eq!(chances.count(), 3, "{text}");
        // a game that is not fully analysed gets no cards
        assert_eq!(
            render_cards(&game, &rows[..2], &GradeThresholds::default()),
            ""
        );
    }

    /// His game 282 cut to the one move 26...Qxe3+ (a copy of the real data): the rows hold the
    /// stored scores and lines.
    fn game_282() -> (StoredGame, Vec<PlyEval>) {
        let (mut game, _) = stored_game();
        let fen = Fen("4k1n1/2p2pp1/2P5/3p3p/3NpP2/2P1P1PP/rP2q1B1/1rB2RK1 b - - 2 26".into());
        game.plies = vec![Ply {
            san: "Qxe3+".into(),
            uci: "e2e3".into(),
            fen_before: fen,
            clock_ms: None,
        }];
        game.my_color = Some(Color::Black);
        let line = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut before = PlyEval::bare(0, Eval::Cp(-877));
        before.pv = line("e2d3 g1h1 d3a6 f1e1 a6a4 g2f1 e8d8 f1e2 a4a8 h1g2");
        before.best_uci = Some("e2d3".into());
        let mut after = PlyEval::bare(1, Eval::Cp(60));
        after.pv = line("c1e3 b1b2 f1f2 b2f2 e3f2 g8e7 g2f1 g7g6");
        after.best_uci = Some("c1e3".into());
        (game, vec![before, after])
    }

    #[test]
    fn s10ai_12_explain_prints_why_the_better_move_was_better() {
        let (game, rows) = game_282();
        let text = render_cards(&game, &rows, &GradeThresholds::default());
        assert!(
            text.contains("26... Qxe3+\n  Blunder: a serious error"),
            "{text}"
        );
        assert!(
            text.contains(
                "Why: Qxe3+ takes the pawn on e3, but your opponent takes back with Bxe3: that costs your queen."
            ),
            "{text}"
        );
        // the card's line of moves stands under this on the screen; here nothing is left hanging
        assert!(
            text.contains("Better: Qd3. It forks their rook on f1 and knight on d4.\n"),
            "{text}"
        );
        assert!(
            text.contains("Your chance to win: 96% → 44%, score −8.8 → +0.6\n"),
            "{text}"
        );
        let why = render_why(&[(GameId(282), game, rows)], &GradeThresholds::default());
        assert_eq!(
            why,
            "weak moves (Inaccuracy or worse, both sides): 1; with a reason for the better move: 1 (100.0%)\n  keeps the score: 1\n  stops a threat: 1\n"
        );
        assert!(
            render_why(&[], &GradeThresholds::default())
                .contains(": 0; with a reason for the better move: 0 (0.0%)")
        );
    }

    /// S10av-13: the sample picks the same cards for the same seed, never twice, and names games by
    /// id and date.
    #[test]
    fn s10av_sample_is_the_same_for_a_seed_and_has_the_old_text_beside_the_new() {
        assert_eq!(sample_indices(10, 4, 7), sample_indices(10, 4, 7));
        assert_ne!(sample_indices(10, 4, 7), sample_indices(10, 4, 8));
        let picked = sample_indices(10, 10, 3);
        let mut sorted = picked.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..10).collect::<Vec<_>>());
        assert_eq!(sample_indices(3, 10, 1).len(), 3);
        assert!(sample_indices(0, 5, 1).is_empty());
        let (game, rows) = game_282();
        let old = parse_old_cards(
            "282\t2026-11-04\t26... Qxe3+\tBlunder\tBlunder: a serious error ¶ old second line\n\nnot a row\n",
        );
        assert_eq!(old.len(), 1);
        let text = render_sample(
            &[(GameId(282), game, rows)],
            &GradeThresholds::default(),
            &old,
            5,
            7,
        );
        assert!(text.contains("## 1. Game 282 ("), "{text}");
        assert!(text.contains("26... Qxe3+"), "{text}");
        assert!(
            text.contains("- Old: Blunder: a serious error / old second line"),
            "{text}"
        );
        assert!(
            text.contains(
                "- New: Blunder: a serious error / You were winning. Now you are slightly worse. / Why: "
            ),
            "{text}"
        );
        assert!(text.contains("- [ ] good  - [ ] bad"), "{text}");
        // a card with no saved old text says so
        let none = render_sample(
            &[(GameId(1), game_282().0, game_282().1)],
            &GradeThresholds::default(),
            &parse_old_cards(""),
            5,
            7,
        );
        assert!(none.contains("- Old: (not saved)"), "{none}");
    }

    /// S10av-1 to -5 and -8 on one weak move: the scan finds nothing wrong.
    #[test]
    fn s10av_plain_scan_finds_no_card_that_breaks_a_rule() {
        let (game, rows) = game_282();
        let text = render_plain(&[(GameId(282), game, rows)], &GradeThresholds::default());
        assert!(
            text.starts_with("1 cards, 1 of weak moves (1 with a fix)"),
            "{text}"
        );
        assert!(text.contains("cards that break any rule: 0"), "{text}");
        assert!(
            text.contains("games whose move facts could not be built: 0\n"),
            "{text}"
        );
    }

    #[test]
    fn s5_10_report_explains_the_empty_cases() {
        assert!(render(&[], 0).contains("coach analyze --all"));
        assert!(render(&[], 4).contains("none of your moves"));
        let mut r = row(1, 20.0, Color::White);
        r.0.best_san = None;
        assert!(render(&[r], 1).contains(" -  "));
    }

    #[test]
    fn s10ad_11_the_report_has_a_clocks_column_for_a_timed_game_and_none_otherwise() {
        let (mut game, evals) = stored_game();
        let thresholds = GradeThresholds::default();
        let plain = render_game(GameId(7), &game, &evals, &thresholds);
        assert!(!plain.contains("clocks"), "{plain}");
        game.time_control = TimeControl::Clock {
            base_secs: 600,
            increment_secs: 5,
        };
        for (i, ply) in game.plies.iter_mut().enumerate() {
            ply.clock_ms = Some(599_000 - 1_000 * i as u32);
        }
        let timed = render_game(GameId(7), &game, &evals, &thresholds);
        assert!(timed.contains("clocks (time control 600+5)"), "{timed}");
        assert!(timed.contains("1.      a2a4        0:09:59"), "{timed}");
        assert!(timed.contains("1...    h7h5        0:09:58"), "{timed}");
        // a game not analysed yet still shows its clocks
        let early = render_game(GameId(7), &game, &[], &thresholds);
        assert!(
            early.contains("not fully analysed") && early.contains("0:09:57"),
            "{early}"
        );
    }
}
