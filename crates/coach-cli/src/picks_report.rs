//! `coach profile picks report`: the report of the three pickers, written from the result files
//! and the saved searches alone, so it exists for as much of a run as finished. A report, never a
//! gate: no row and no match fails anything.

use crate::picks::{self, Game, PICKERS, picker_label};
use crate::twin_report::{self, Answers};
use anyhow::{Context, Result};
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::Whose;
use coach_core::human::{Counted, Tier};
use coach_core::human2::twin::{GameRead, Section, SideRead, TagRead, TwinRow, Verdict};
use coach_core::human2::{self, matches, twin};
use coach_core::model::Color;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The sample games printed of each match, and of each set, for each picker.
const SHOWN: usize = 3;
/// His opponents against the 900-1000 bot: more than this score of the Lichess bot is as
/// expected. The two rating scales differ, so only the direction is expected.
const WINS: f64 = 50.0;
/// His opponents against the 1650-1750 bot: "should win clearly".
const CLEARLY: f64 = 80.0;
/// 900-1000 against 1650-1750: the formula says about 98%, so 9 points of 10 at least.
const BY_ELO: f64 = 90.0;

/// What a match is expected to show of its second player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Expect {
    Wins,
    Clearly,
    ByElo,
}

impl Expect {
    /// Whether a score (percent) of the expected side is as expected.
    pub fn met(self, score: f64) -> bool {
        match self {
            Expect::Wins => score > WINS,
            Expect::Clearly => score >= CLEARLY,
            Expect::ByElo => score >= BY_ELO,
        }
    }

    fn words(self) -> String {
        match self {
            Expect::Wins => format!("wins: over {WINS:.0}%"),
            Expect::Clearly => format!("wins clearly: {CLEARLY:.0}% or more"),
            Expect::ByElo => format!("about 98%: {BY_ELO:.0}% or more"),
        }
    }
}

/// One credibility match: its files' name, the two bots, and what the second should show.
#[derive(Debug, Clone, Copy)]
pub struct Fixture {
    pub name: &'static str,
    pub first: &'static str,
    pub second: &'static str,
    pub expect: Expect,
}

/// The seven matches. `low` and `high` stand for the 900-1000 and 1650-1750 sets.
pub const FIXTURES: [Fixture; 7] = [
    fixture("opp-easy-vs-950", "opp:easy", "low", Expect::Wins),
    fixture("opp-mid-vs-950", "opp:mid", "low", Expect::Wins),
    fixture("opp-best-vs-950", "opp:best", "low", Expect::Wins),
    fixture("opp-easy-vs-1700", "opp:easy", "high", Expect::Clearly),
    fixture("opp-mid-vs-1700", "opp:mid", "high", Expect::Clearly),
    fixture("opp-best-vs-1700", "opp:best", "high", Expect::Clearly),
    fixture("950-vs-1700", "low", "high", Expect::ByElo),
];

const fn fixture(
    name: &'static str,
    first: &'static str,
    second: &'static str,
    expect: Expect,
) -> Fixture {
    Fixture {
        name,
        first,
        second,
        expect,
    }
}

fn bot_label(bot: &str) -> &str {
    match bot {
        "low" => "900-1000 bot",
        "high" => "1650-1750 bot",
        "opp:easy" => "his opponents, Easy",
        "opp:mid" => "his opponents, Mid",
        "opp:best" => "his opponents, Best",
        other => other,
    }
}

/// The set names in the result files.
pub const HIGH: &str = "lichess1700";
pub const LOW: &str = "lichess950";

#[derive(Debug, Clone)]
pub struct Options {
    /// The folder of `results/`, `times.tsv` and `n.md`.
    pub dir: PathBuf,
    /// The 1650-1750 set and the 900-1000 set.
    pub high: PathBuf,
    pub low: PathBuf,
    pub report: PathBuf,
    pub clock: String,
    pub day: String,
}

/// A set of games as the rows read them: the whole games, and each side's moves.
#[derive(Debug, Clone, Default)]
struct Reads {
    games: Vec<GameRead>,
    sides: [Vec<SideRead>; 2],
    tags: [Vec<TagRead>; 2],
}

impl Reads {
    /// A game of his, both sides judged, read from your side.
    fn push_own(&mut self, read: GameRead, tags: [TagRead; 2]) {
        self.sides[0].push(read.you.clone());
        self.sides[1].push(read.opponent.clone());
        let [you, them] = tags;
        self.tags[0].push(you);
        self.tags[1].push(them);
        self.games.push(read);
    }
}

fn compare(names: [&str; 2], real: &Reads, bots: &Reads) -> Vec<Section> {
    let sides = twin::Sides {
        names,
        real: [&real.sides[0], &real.sides[1]],
        twin: [&bots.sides[0], &bots.sides[1]],
    };
    let mut found = twin::sections_of(&sides, &real.games, &bots.games);
    for (i, name) in names.iter().enumerate() {
        let (Some(r), Some(t)) = (real.tags.get(i), bots.tags.get(i)) else {
            continue;
        };
        found.push(Section {
            title: format!("{name}: part 4 rows"),
            rows: twin::tag_rows(r, t),
        });
    }
    found
}

/// One compared set: its name, the two sides, how many real games, and each picker's rows and games.
struct Compared {
    name: String,
    sides: [&'static str; 2],
    real_games: String,
    pickers: Vec<Option<(Vec<Section>, Vec<Game>)>>,
}

/// His real games of a level, judged, and each picker's twin games against them.
async fn his(
    store: &SqliteStore,
    counted: &[Counted],
    tier: Tier,
    results: &BTreeMap<String, Vec<Game>>,
    answers: &mut Answers,
) -> Result<Compared> {
    let ranked: Vec<_> = counted
        .iter()
        .filter_map(|c| c.profile(Whose::Opponents))
        .collect();
    let places = human2::tiers_of(&ranked)
        .into_iter()
        .nth(tier.index())
        .unwrap_or_default();
    let mut real = Reads::default();
    for c in places.iter().filter_map(|at| counted.get(*at)) {
        let plies = &c.game.plies;
        twin_report::saved(store, plies, answers).await?;
        let judged = twin::judge_game(plies, answers).map_err(|e| anyhow::anyhow!("{e}"))?;
        let all = plies.len();
        real.push_own(
            twin::read(
                plies,
                &judged,
                c.me,
                all,
                twin::score_of_result(c.game.result, c.me),
            ),
            [
                twin::tag_read(plies, &judged, c.me, all),
                twin::tag_read(plies, &judged, picks::other(c.me), all),
            ],
        );
    }
    let mut pickers = Vec::new();
    for picker in PICKERS {
        let Some(games) = results.get(&format!("his-{}-{picker}", tier.name())) else {
            pickers.push(None);
            continue;
        };
        let mut bots = Reads::default();
        for g in games {
            let plies = twin::plies_of(&g.moves).context("a twin move is not legal")?;
            twin_report::saved(store, &plies, answers).await?;
            let judged = twin::judge_game(&plies, answers).map_err(|e| anyhow::anyhow!("{e}"))?;
            bots.push_own(
                twin::read(
                    &plies,
                    &judged,
                    g.color,
                    g.window,
                    twin::score_of_end(g.end, g.last, g.color),
                ),
                [
                    twin::tag_read(&plies, &judged, g.color, g.window),
                    twin::tag_read(&plies, &judged, picks::other(g.color), g.window),
                ],
            );
        }
        pickers.push(Some((
            compare(["you", "opponent"], &real, &bots),
            games.clone(),
        )));
    }
    Ok(Compared {
        name: format!("His games, {}", tier.label()),
        sides: ["you", "opponent"],
        real_games: format!("{} of his games", real.games.len()),
        pickers,
    })
}

/// A set's real games, each studied side judged, and each picker's White bot against Black bot.
async fn outside(
    store: &SqliteStore,
    dir: &Path,
    (title, name): (&str, &str),
    results: &BTreeMap<String, Vec<Game>>,
    answers: &mut Answers,
) -> Result<Compared> {
    let set = picks::load_set(store, dir).await?;
    let mut real = Reads::default();
    for g in &set.games {
        let plies = &g.plies;
        let all = plies.len();
        let mut whole = None;
        for (i, color) in [Color::White, Color::Black].into_iter().enumerate() {
            if !g.studies(color) {
                continue;
            }
            let judged =
                twin::judge_side(plies, &set.answers, color).map_err(|e| anyhow::anyhow!("{e}"))?;
            let read = twin::read(
                plies,
                &judged,
                Color::White,
                all,
                twin::score_of_result(g.result, Color::White),
            );
            if let Some(side) = real.sides.get_mut(i) {
                side.push(if i == 0 {
                    read.you.clone()
                } else {
                    read.opponent.clone()
                });
            }
            if let Some(tags) = real.tags.get_mut(i) {
                tags.push(twin::tag_read(plies, &judged, color, all));
            }
            whole = Some(read);
        }
        // the whole-game rows read only the result and the positions
        real.games.extend(whole);
    }
    let mut pickers = Vec::new();
    for picker in PICKERS {
        let Some(games) = results.get(&format!("set-{name}-{picker}")) else {
            pickers.push(None);
            continue;
        };
        let mut bots = Reads::default();
        for g in games {
            let plies = twin::plies_of(&g.moves).context("a twin move is not legal")?;
            twin_report::saved(store, &plies, answers).await?;
            let judged = twin::judge_game(&plies, answers).map_err(|e| anyhow::anyhow!("{e}"))?;
            bots.push_own(
                twin::read(
                    &plies,
                    &judged,
                    Color::White,
                    g.window,
                    twin::score_of_end(g.end, g.last, Color::White),
                ),
                [
                    twin::tag_read(&plies, &judged, Color::White, g.window),
                    twin::tag_read(&plies, &judged, Color::Black, g.window),
                ],
            );
        }
        pickers.push(Some((
            compare(["White", "Black"], &real, &bots),
            games.clone(),
        )));
    }
    Ok(Compared {
        name: title.to_owned(),
        sides: ["White", "Black"],
        real_games: format!(
            "{} games ({} with White studied, {} with Black)",
            real.games.len(),
            real.sides[0].len(),
            real.sides[1].len()
        ),
        pickers,
    })
}

fn value(v: Option<f64>) -> String {
    match v {
        Some(v) if v.is_infinite() => "inf".to_owned(),
        Some(v) => format!("{v:.2}"),
        None => "-".to_owned(),
    }
}

fn cell(row: Option<&TwinRow>) -> String {
    let Some(row) = row else {
        return "-".to_owned();
    };
    let verdict = match row.verdict {
        Verdict::Inside => "inside",
        Verdict::Out => "**OUT**",
        Verdict::NoCase => "no case",
    };
    match row.ratio {
        Some(ratio) => format!("{} (×{}) {verdict}", value(row.twin), value(Some(ratio))),
        None => format!("{} {verdict}", value(row.twin)),
    }
}

/// The row of a section and name in a picker's rows.
fn find<'a>(sections: &'a [Section], title: &str, name: &str) -> Option<&'a TwinRow> {
    sections
        .iter()
        .find(|s| s.title == title)
        .and_then(|s| s.rows.iter().find(|r| r.name == name))
}

const HEAD: &str = "| real | range of real games (ratio) | New | One pick | One pick + control |\n| --- | --- | --- | --- | --- | --- |\n";

/// One line of the side by side table.
fn line(out: &mut String, found: &Compared, title: &str, name: &str, label: &str) {
    let rows: Vec<Option<&TwinRow>> = found
        .pickers
        .iter()
        .map(|p| p.as_ref().and_then(|(s, _)| find(s, title, name)))
        .collect();
    let real = rows.iter().flatten().next().and_then(|r| r.real);
    let range = rows.iter().flatten().find_map(|r| r.range);
    let range = range.map_or_else(
        || "-".to_owned(),
        |(low, high)| format!("{}-{}", value(Some(low)), value(Some(high))),
    );
    let _ = write!(out, "| {label} | {} | {range} |", value(real));
    for (picker, row) in found.pickers.iter().zip(&rows) {
        let words = if picker.is_none() {
            "not run".to_owned()
        } else {
            cell(*row)
        };
        let _ = write!(out, " {words} |");
    }
    out.push('\n');
}

/// The titles of a compared set's sections, and the names of the rows of each, over every picker.
fn layout(found: &Compared) -> Vec<(String, Vec<String>)> {
    let mut titles: Vec<(String, Vec<String>)> = Vec::new();
    for (sections, _) in found.pickers.iter().flatten() {
        for section in sections {
            let at = match titles.iter().position(|(t, _)| *t == section.title) {
                Some(at) => at,
                None => {
                    titles.push((section.title.clone(), Vec::new()));
                    titles.len() - 1
                }
            };
            let Some((_, names)) = titles.get_mut(at) else {
                continue;
            };
            for row in &section.rows {
                if !names.contains(&row.name) {
                    names.push(row.name.clone());
                }
            }
        }
    }
    titles
}

/// The rows printed side by side before the full tables, of each side and of the whole games.
const HEADLINE: [(&str, &str); 9] = [
    ("accuracy and grades", "weak moves per 100"),
    ("accuracy and grades", "accuracy per game, average"),
    ("part 4 rows", "captures per 100"),
    ("part 4 rows", "takes back, % of the turns it could"),
    ("part 4 rows", "checks per 100"),
    ("part 4 rows", "mate in one played, % of the turns with one"),
    ("part 4 rows", "lands on a square they control per 100"),
    ("part 4 rows", "brings a new piece in per 100"),
    ("part 4 rows", "keeps using a piece in the fight per 100"),
];
const HEADLINE_WHOLE: [&str; 2] = [
    "game length in moves",
    "games where one side got 3 pawns ahead for good, %",
];

fn headline(out: &mut String, found: &Compared) {
    let _ = write!(
        out,
        "\n### {} ({})\n\n| row {HEAD}",
        found.name, found.real_games
    );
    for side in found.sides {
        for (section, name) in HEADLINE {
            let title = format!("{side}: {section}");
            line(out, found, &title, name, &format!("{side}: {name}"));
        }
    }
    for name in HEADLINE_WHOLE {
        line(out, found, "the whole games", name, name);
    }
}

/// OUT rows and judged rows of a picker: of each side, and of the whole games.
fn outs(sections: &[Section], sides: [&str; 2]) -> [(usize, usize); 3] {
    let mut found = [(0, 0); 3];
    for section in sections {
        let at = if section.title.starts_with(&format!("{}:", sides[0])) {
            0
        } else if section.title.starts_with(&format!("{}:", sides[1])) {
            1
        } else {
            2
        };
        let Some(count) = found.get_mut(at) else {
            continue;
        };
        for row in &section.rows {
            count.0 += usize::from(row.verdict == Verdict::Out);
            count.1 += usize::from(row.verdict != Verdict::NoCase);
        }
    }
    found
}

/// For each picker, the rows on which its value is nearer the real one than both others'. Only
/// rows every picker has a ratio for; a tie counts for nobody.
fn closest(found: &Compared) -> ([usize; 3], usize) {
    let mut wins = [0; 3];
    let mut rows = 0;
    for (title, names) in layout(found) {
        for name in names {
            let away: Vec<f64> = found
                .pickers
                .iter()
                .filter_map(|p| find(&p.as_ref()?.0, &title, &name)?.ratio)
                .map(|r| (r - 1.0).abs())
                .collect();
            if away.len() != found.pickers.len() {
                continue;
            }
            rows += 1;
            let least = away.iter().copied().fold(f64::INFINITY, f64::min);
            let at: Vec<usize> = (0..away.len())
                .filter(|i| away.get(*i).is_some_and(|a| (a - least).abs() < 1e-9))
                .collect();
            if let [only] = at.as_slice()
                && let Some(count) = wins.get_mut(*only)
            {
                *count += 1;
            }
        }
    }
    (wins, rows)
}

/// The tally of a match from its second player's side.
fn second_tally(games: &[Game]) -> matches::Tally {
    let mut tally = matches::Tally::default();
    for g in games {
        tally.add(&g.record(), g.last, picks::other(g.color));
    }
    tally
}

/// The average rating of a set's games, both players.
fn average_elo(dir: &Path) -> Option<f64> {
    let games = picks::set_games(dir).ok()?;
    let sum: f64 = games
        .iter()
        .map(|g| f64::from(g.white_elo) + f64::from(g.black_elo))
        .sum();
    Some(sum / (2.0 * games.len() as f64))
}

/// The credibility table, and the matches that are not as expected, in words.
fn credibility(
    options: &Options,
    results: &BTreeMap<String, Vec<Game>>,
) -> (String, [Vec<String>; 3]) {
    let mut out = String::from(
        "## Credibility matches\n\nW-D-L and score are those of the second bot of each match, the one expected to be stronger. A game stopped at 300 plies is none of W, D or L; its score counts the eval where it stopped.\n\n",
    );
    if let (Some(low), Some(high)) = (average_elo(&options.low), average_elo(&options.high)) {
        let _ = writeln!(
            out,
            "- Elo formula E = 1/(1+10^(-gap/400)): 1000 against 1700 (gap 700) gives {:.1}%; the sets' average ratings, {low:.0} and {high:.0} (gap {:.0}), give {:.1}%.",
            100.0 * matches::expected(700.0),
            high - low,
            100.0 * matches::expected(high - low)
        );
    }
    out.push_str("- The player's opponents are rated on chess.com (about 130-340 in these games), the sets on Lichess; the two scales differ, so those matches have a direction only. The pass marks below were set before the run.\n\n| match (first against second) | picker | games | second: W-D-L (stopped) | second's score | expected of the second | average length, moves | result |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n");
    let mut missed: [Vec<String>; 3] = Default::default();
    for f in FIXTURES {
        for (at, picker) in PICKERS.iter().enumerate() {
            let label = format!("{} vs {}", bot_label(f.first), bot_label(f.second));
            let Some(games) = results.get(&format!("match-{}-{picker}", f.name)) else {
                let _ = writeln!(
                    out,
                    "| {label} | {} | 0 | - | - | {} | - | not run |",
                    picker_label(picker),
                    f.expect.words()
                );
                continue;
            };
            let tally = second_tally(games);
            let score = tally.score().unwrap_or(0.0);
            let met = f.expect.met(score);
            if !met && let Some(list) = missed.get_mut(at) {
                list.push(format!("{label} ({score:.0}%)"));
            }
            let _ = writeln!(
                out,
                "| {label} | {} | {} | {}-{}-{} ({}) | {score:.1}% | {} | {:.0} | {} |",
                picker_label(picker),
                tally.games(),
                tally.wins,
                tally.draws,
                tally.losses,
                tally.stopped,
                f.expect.words(),
                tally.average_moves().unwrap_or(0.0),
                if met {
                    "as expected"
                } else {
                    "**NOT as expected**"
                }
            );
        }
    }
    (out, missed)
}

fn summary(
    out: &mut String,
    sets: &[Compared],
    results: &BTreeMap<String, Vec<Game>>,
    missed: &[Vec<String>; 3],
) {
    out.push_str("\n## Summary per picker\n\nRows OUT of the rows that could be judged (the two sides, then the whole games). A picker's list of opening rows depends on the moves it played, so the totals differ a little.\n\n| set | New | One pick | One pick + control |\n| --- | --- | --- | --- |\n");
    let mut totals = [(0, 0); 3];
    for set in sets {
        let _ = write!(out, "| {} |", set.name);
        for (at, picker) in set.pickers.iter().enumerate() {
            let Some((sections, games)) = picker else {
                out.push_str(" not run |");
                continue;
            };
            let [a, b, whole] = outs(sections, set.sides);
            let (n, d) = (a.0 + b.0 + whole.0, a.1 + b.1 + whole.1);
            if let Some(total) = totals.get_mut(at) {
                total.0 += n;
                total.1 += d;
            }
            let _ = write!(
                out,
                " {n} of {d} OUT ({} {}, {} {}, whole {}); {} games |",
                set.sides[0],
                a.0,
                set.sides[1],
                b.0,
                whole.0,
                games.len()
            );
        }
        out.push('\n');
    }
    out.push_str("| all sets |");
    for (n, d) in totals {
        let _ = write!(out, " {n} of {d} OUT |");
    }
    out.push('\n');
    out.push_str("| matches NOT as expected |");
    for (at, picker) in PICKERS.iter().enumerate() {
        let run = FIXTURES
            .iter()
            .filter(|f| results.contains_key(&format!("match-{}-{picker}", f.name)))
            .count();
        let list = missed.get(at).map(Vec::as_slice).unwrap_or_default();
        let _ = write!(
            out,
            " {} of {run} run{}{} |",
            list.len(),
            if list.is_empty() { "" } else { ": " },
            list.join("; ")
        );
    }
    out.push_str("\n\nNearest to the real value: of the rows all three pickers have a ratio for, on how many each is nearer than both others; ties count for nobody.\n\n| set | rows compared | New | One pick | One pick + control |\n| --- | --- | --- | --- | --- |\n");
    for set in sets {
        let (wins, rows) = closest(set);
        let _ = writeln!(
            out,
            "| {} | {rows} | {} | {} | {} |",
            set.name, wins[0], wins[1], wins[2]
        );
    }
}

fn full_tables(out: &mut String, sets: &[Compared]) {
    out.push_str("\n## Full tables\n\nEach cell: the bot's value (× ratio to real) and whether the ratio is inside the range real games give at that number of games, or OUT.\n");
    for set in sets {
        let _ = writeln!(out, "\n### {} ({})", set.name, set.real_games);
        for (title, names) in layout(set) {
            let _ = write!(out, "\n#### {}: {title}\n\n| row {HEAD}", set.name);
            for name in names {
                line(out, set, &title, &name, &name);
            }
        }
    }
}

fn game_facts(out: &mut String, results: &BTreeMap<String, Vec<Game>>) {
    out.push_str("\n## Games played\n\n| result file | games | average plies | stopped at 300 | seconds a game, average |\n| --- | --- | --- | --- | --- |\n");
    for (name, games) in results {
        let n = games.len().max(1) as f64;
        let _ = writeln!(
            out,
            "| {name} | {} | {:.0} | {} | {:.1} |",
            games.len(),
            games.iter().map(|g| g.moves.len() as f64).sum::<f64>() / n,
            games
                .iter()
                .filter(|g| g.end == coach_core::human2::selfplay::End::Unfinished)
                .count(),
            games.iter().map(|g| g.seconds).sum::<f64>() / n
        );
    }
}

fn shown(out: &mut String, games: &[Game], who: impl Fn(&Game) -> String) {
    for g in games.iter().take(SHOWN) {
        let stopped = match g.last {
            Some(eval) => format!(", stopped there at {eval:?} (White's view)"),
            None => String::new(),
        };
        let _ = writeln!(
            out,
            "- seed {}, {}, {} plies, {}{stopped}\n\n  {}",
            g.seed,
            who(g),
            g.moves.len(),
            picks::end_word(g.end),
            picks::san(g)
        );
    }
}

fn samples(out: &mut String, sets: &[Compared], results: &BTreeMap<String, Vec<Game>>) {
    out.push_str(
        "\n## Sample games\n\nThe first three seeds of each match and each set, per picker.\n",
    );
    for f in FIXTURES {
        for picker in PICKERS {
            let Some(games) = results.get(&format!("match-{}-{picker}", f.name)) else {
                continue;
            };
            let _ = writeln!(
                out,
                "\n### {} vs {}, {}\n",
                bot_label(f.first),
                bot_label(f.second),
                picker_label(picker)
            );
            shown(out, games, |g| {
                let (white, black) = match g.color {
                    Color::White => (f.first, f.second),
                    Color::Black => (f.second, f.first),
                };
                format!(
                    "{} (White) vs {} (Black)",
                    bot_label(white),
                    bot_label(black)
                )
            });
        }
    }
    for set in sets {
        for (picker, found) in PICKERS.iter().zip(&set.pickers) {
            let Some((_, games)) = found else { continue };
            let _ = writeln!(out, "\n### {}, {}\n", set.name, picker_label(picker));
            let own = set.sides[0] == "you";
            shown(out, games, |g| {
                if !own {
                    "White bot vs Black bot".to_owned()
                } else if g.color == Color::White {
                    "his bot White vs his opponents' bot".to_owned()
                } else {
                    "his opponents' bot White vs his bot".to_owned()
                }
            });
        }
    }
}

fn times(out: &mut String, dir: &Path) {
    out.push_str("\n## Times of the stages\n\n");
    match std::fs::read_to_string(dir.join("times.tsv")) {
        Ok(text) => {
            out.push_str(
                "| stage | start | end | seconds | exit code |\n| --- | --- | --- | --- | --- |\n",
            );
            for line in text.lines() {
                let _ = writeln!(out, "| {} |", line.replace('\t', " | "));
            }
        }
        Err(_) => out.push_str("No times were written.\n"),
    }
    out.push_str("\n## Games per set per picker (N) and why\n\n");
    match std::fs::read_to_string(dir.join("n.md")) {
        Ok(text) => out.push_str(&text),
        Err(_) => out.push_str("Not written down.\n"),
    }
}

const METHOD: &str = "
## How it is measured

- Pickers: New is the roll of part 2; One pick and One pick + control are part 4's. Every run is made once per picker, with the same seeds. 10aj is not tested. No picker, weight or tag was changed for or after this run.
- His games: the newest 100 analysed games at 1800+0 only. His bot counts his moves, his opponents' bot theirs; Easy, Mid and Best are the usual ranks by the opponent's accuracy. New is built from the same games (part 3 used all speeds).
- A Lichess set is one level: its White bot is counted from White's moves of every game that studies White, its Black bot from Black's. No clocks are read: no bot here has a time control.
- Twin games: his bot against the opponents' bot of a level (you keep the colour of the paired real game), or a set's White bot against its Black bot. Game k of N is paired with real game number (k - 1) x n / N, has seed k, and is played to mate, stalemate, a draw rule or 300 plies. No resigning.
- Matches: 10 games, the first bot White in the odd seeds. A set's bot plays White with its White bot and Black with its Black bot.
- Rows and ranges are part 3's (docs/evidence/step-10as-twin.md, How it is measured): per-move rows read a bot game over its paired real game's plies; the range is 2,000 seeded draws from the real games, as many as the bot games. A few rows of every hundred fall outside a 95% range by luck alone.
- Part 4 rows are read from the pickers' own tags of the move played: captures, checks, taking back (over the turns where a capture could take back), mate in one (over the turns with a mating move), a square they control, a new piece brought in, a piece kept in the fight. The first four were added to the three part 4 rows and mate in one.
- Result files and every game: target/picks-test/results/ (not committed).
";

/// Writes the report from what the result folder holds.
pub async fn run(store: &SqliteStore, options: &Options) -> Result<String> {
    let results = picks::results(&options.dir.join("results"))?;
    let mut answers = Answers::new();
    let mut sets = Vec::new();
    let mut missing = Vec::new();
    match picks::his_games(store, &options.clock).await {
        Ok(counted) => {
            for tier in Tier::ALL {
                match his(store, &counted, tier, &results, &mut answers).await {
                    Ok(found) => sets.push(found),
                    Err(e) => missing.push(format!("His games, {}: {e:#}", tier.label())),
                }
            }
        }
        Err(e) => missing.push(format!("His games: {e:#}")),
    }
    for (dir, names) in [
        (&options.high, ("Lichess 1650-1750", HIGH)),
        (&options.low, ("Lichess 900-1000", LOW)),
    ] {
        match outside(store, dir, names, &results, &mut answers).await {
            Ok(found) => sets.push(found),
            Err(e) => missing.push(format!("{}: {e:#}", names.0)),
        }
    }

    let (table, missed) = credibility(options, &results);
    let mut out = format!(
        "# Step 10as: the pickers tested (New, One pick, One pick + control)\n\n{}. The test of part 4, made by `coach profile picks`. **A report, not a gate**: no row and no match fails anything, and no picker, weight or tag was changed.\n\n",
        options.day
    );
    if !missing.is_empty() {
        out.push_str("**Not in this report:**\n\n");
        for m in &missing {
            let _ = writeln!(out, "- {m}");
        }
        out.push('\n');
    }
    out.push_str(&table);
    summary(&mut out, &sets, &results, &missed);
    out.push_str("\n## Side by side: the headline rows\n");
    for set in &sets {
        headline(&mut out, set);
    }
    full_tables(&mut out, &sets);
    game_facts(&mut out, &results);
    samples(&mut out, &sets, &results);
    times(&mut out, &options.dir);
    out.push_str(METHOD);
    twin_report::write(&options.report, &out)?;
    Ok(format!("report written: {}\n", options.report.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picks::{Common, judge, play_his, play_match, play_set};
    use crate::twin_report::tests::{Flat, library};
    use coach_core::ports::Store;
    use std::sync::Arc;

    const SET: &str = "1\twb\trapid\t600+0\t960\t940\t1-0\tNf3 h6 Nc3 a6 Ne4 b6 Nh4 c6 Ng3 d6\n2\twb\trapid\t600+0\t950\t950\t0-1\ta3 Nf6 h3 Nc6 b3 Ne5 c3 Nh5\n";

    fn common(dir: &Path, picker: &str, games: u64) -> Common {
        Common {
            clock: "600+0".to_owned(),
            picker: picker.to_owned(),
            games,
            jobs: 2,
            out: dir.join("run/results"),
            day: "2026-12-04".to_owned(),
        }
    }

    #[allow(clippy::unwrap_used)]
    async fn set_folder(dir: &Path, name: &str, store: &SqliteStore) -> PathBuf {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("games.tsv"), SET).unwrap();
        judge(store, &Flat, &folder, &folder.join("judged"), 2)
            .await
            .unwrap();
        folder
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_58_a_set_is_judged_into_the_twin_reports_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(&dir.path().join("coach.db"))
            .await
            .unwrap();
        let folder = set_folder(dir.path(), "set", &store).await;
        let read = |name: &str| std::fs::read_to_string(folder.join("judged").join(name)).unwrap();
        for (set, studied_first) in [("hlw", true), ("hlb", false)] {
            let moves = read(&format!("{set}-real2.tsv"));
            assert_eq!(moves.lines().count(), 18);
            for (at, line) in moves.lines().take(10).enumerate() {
                let cells: Vec<&str> = line.split('\t').collect();
                assert_eq!(cells.len(), 6, "{line}");
                let studied = (at % 2 == 0) == studied_first;
                assert_eq!(cells[3], if studied { "opp" } else { "me" }, "{line}");
                assert_eq!(cells[2] == "-", !studied, "{line}");
            }
            assert!(read(&format!("{set}-probe.tsv")).starts_with("CAND\t"));
            assert!(!read(&format!("{set}-searches.tsv")).is_empty());
        }
        assert!(!read("searches-cache.tsv").is_empty());
        // again: nothing left to search
        let again = judge(&store, &Flat, &folder, &folder.join("judged"), 2)
            .await
            .unwrap();
        assert!(again.contains("searched now 0;"), "{again}");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_59_a_match_prints_its_score_and_games_and_is_not_played_twice() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(library(&dir.path().join("coach.db")).await);
        let folder = set_folder(dir.path(), "set", &store).await;
        let set = format!("set:{}", folder.display());
        let engine = Arc::new(Flat);
        let said = play_match(
            store.clone(),
            engine.clone(),
            ("opp:easy", &set),
            "a-b",
            &common(dir.path(), "one-pick", 2),
        )
        .await
        .unwrap();
        for wanted in [
            "opp:easy against set:",
            "One pick: 2 games",
            "wins ",
            "average length ",
            "seed 1: opp:easy (White)",
            "1. ",
        ] {
            assert!(said.contains(wanted), "{wanted}\n{said}");
        }
        let path = dir.path().join("run/results/match-a-b-one-pick.tsv");
        let games = picks::read_file(&path).unwrap().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(
            games.iter().map(|g| g.color).collect::<Vec<_>>(),
            [Color::White, Color::Black]
        );
        // the file reads back as it was written
        assert_eq!(
            picks::file_of(&games),
            std::fs::read_to_string(&path).unwrap()
        );
        let again = play_match(
            store,
            engine,
            ("opp:easy", &set),
            "a-b",
            &common(dir.path(), "one-pick", 2),
        )
        .await
        .unwrap();
        assert!(again.contains("is there already"), "{again}");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_60_the_report_is_written_from_whatever_was_saved_and_saves_no_profile() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(library(&dir.path().join("coach.db")).await);
        let high = set_folder(dir.path(), "high", &store).await;
        let low = set_folder(dir.path(), "low", &store).await;
        let engine = Arc::new(Flat);
        let one = common(dir.path(), "new", 2);
        play_his(store.clone(), engine.clone(), &one).await.unwrap();
        play_set(store.clone(), engine.clone(), &high, HIGH, &one)
            .await
            .unwrap();
        play_match(
            store.clone(),
            engine.clone(),
            (
                &format!("set:{}", low.display()),
                &format!("set:{}", high.display()),
            ),
            "950-vs-1700",
            &one,
        )
        .await
        .unwrap();
        std::fs::write(dir.path().join("run/times.tsv"), "S1\ta\tb\t12\t0\n").unwrap();
        std::fs::write(
            dir.path().join("run/n.md"),
            "N is 2 because this is a test.\n",
        )
        .unwrap();
        let options = Options {
            dir: dir.path().join("run"),
            high,
            low,
            report: dir.path().join("report.md"),
            clock: "600+0".to_owned(),
            day: "2026-12-04".to_owned(),
        };
        run(&store, &options).await.unwrap();
        let report = std::fs::read_to_string(&options.report).unwrap();
        for wanted in [
            "A report, not a gate",
            "## Credibility matches",
            "900-1000 bot vs 1650-1750 bot | New | 2 |",
            "| not run |",
            "## Summary per picker",
            "His games, Easy",
            "Lichess 1650-1750",
            "### Lichess 900-1000",
            "mate in one played",
            "## Sample games",
            "| S1 | a | b | 12 | 0 |",
            "N is 2 because this is a test.",
        ] {
            assert!(report.contains(wanted), "{wanted}\n{report}");
        }
        assert!(!report.contains("secret name"));
        assert_eq!(
            store
                .human2_profile(&picks::user(), human2::speeds::SpeedBot::Mixed)
                .await
                .unwrap(),
            None
        );
    }

    #[test]
    fn s10as_60_the_pass_marks_of_the_matches() {
        assert!(Expect::Wins.met(55.0) && !Expect::Wins.met(50.0));
        assert!(Expect::Clearly.met(80.0) && !Expect::Clearly.met(79.9));
        assert!(Expect::ByElo.met(90.0) && !Expect::ByElo.met(85.0));
        assert_eq!(FIXTURES.len(), 7);
    }
}
