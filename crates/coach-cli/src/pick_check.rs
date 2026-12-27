//! `coach profile pick-check` (Step 10as, part 4; Step 10ay): the port check of the three
//! pickers (One pick, One pick with control, One pick with habits). Writes every tag of every legal move of the studied turns (the
//! opponents' rolled moves of the newest 100 games, what Remake counts), the weights fitted on
//! them, the held-out score and how well each rating band's habits fit, for `scripts/pick_check.py`
//! and `scripts/habit_check.py` to compare with the study they were ported from. Reads saved
//! searches only: no engine, nothing saved.

use anyhow::{Context, Result};
use coach_adapters::sqlite::SqliteStore;
use coach_core::human::{self, Counted, HumanError, SEARCH_DEPTH, SEARCH_NODES, Tier, Whose};
use coach_core::human2::habits::{self, Band};
use coach_core::human2::pick1::{self, Example, Picker};
use coach_core::human2::{self, Faced};
use coach_core::model::{LOCAL_USER, UserId};
use coach_core::ports::Store;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

fn text(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// `tags.tsv`: one line for every legal move of every studied turn; and the number of lines.
fn tags(games: &[Counted], faced: &[Vec<Faced>], band: &Band) -> Result<(String, usize)> {
    let names: Vec<&str> = pick1::tag_names().collect();
    let mut out = format!("game\tply\tfen\tuci\tchosen\t{}\n", names.join("\t"));
    let mut rows = 0;
    for (game, turns) in games.iter().zip(faced) {
        let mut from = 0;
        for f in turns {
            // the turns come in the order of the game's plies
            let ply = game
                .game
                .plies
                .iter()
                .enumerate()
                .skip(from)
                .find(|(_, p)| p.fen_before == f.fen)
                .map(|(i, _)| i)
                .context("a studied turn is not in its game")?;
            from = ply + 1;
            let example = Example::of(f, Some(band)).context("a turn's tags cannot be read")?;
            for (i, (m, row)) in f.turn.moves.iter().zip(&example.rows).enumerate() {
                let _ = write!(
                    out,
                    "{}\t{ply}\t{}\t{}\t{}",
                    game.id.0,
                    f.fen.0,
                    m.uci,
                    u8::from(i == f.played)
                );
                for v in row {
                    let _ = write!(out, "\t{v}");
                }
                out.push('\n');
                rows += 1;
            }
        }
    }
    Ok((out, rows))
}

fn weight_lines(out: &mut String, scope: &str, weights: &pick1::Weights) {
    for picker in Picker::FITTED {
        for (tag, w) in pick1::tag_names().zip(weights.of(picker)) {
            let _ = writeln!(out, "{scope}\t{}\t{tag}\t{w}", picker.name());
        }
    }
}

fn write(dir: &Path, name: &str, text: &str) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    let path = dir.join(name);
    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Writes `tags.tsv`, `weights.tsv` and `heldout.tsv` into `out`; what was found, for the screen.
pub async fn run(store: &SqliteStore, out: &Path, day: &str) -> Result<String> {
    let user = UserId(LOCAL_USER.into());
    let counted = human::load_counted(store, &user).await.map_err(text)?;
    if counted.len() < human2::LAST_GAMES {
        return Err(text(HumanError::TooFewNew(counted.len())));
    }
    let counted: Vec<Counted> = counted.into_iter().take(human2::LAST_GAMES).collect();
    let games: Vec<_> = counted
        .iter()
        .filter_map(|c| c.profile(Whose::Opponents))
        .collect();
    let mut answers = HashMap::new();
    for wanted in human::wanted_of(&games, human2::LAST_GAMES) {
        let key = wanted.key();
        let lines = store
            .human_search(&key, SEARCH_DEPTH, SEARCH_NODES)
            .await
            .map_err(text)?
            .ok_or_else(|| text(HumanError::Missing(key.clone())))?;
        answers.insert(key, lines);
    }
    let faced = human2::faced(&games, &answers).map_err(text)?;
    // the levels as a Remake makes them, with the band it chose
    let profile = human2::build(&games, &answers, day).map_err(text)?;
    let band_name = profile.band.as_deref().context("the profile has no band")?;
    let band = habits::cached(band_name).map_err(text)?;
    let (table, rows) = tags(&counted, &faced, band)?;
    write(out, "tags.tsv", &table)?;

    let mut weights = String::new();
    let every: Vec<&[Faced]> = faced.iter().map(Vec::as_slice).collect();
    weight_lines(
        &mut weights,
        "all",
        &pick1::level_weights(&every, Some(band)),
    );
    for tier in Tier::ALL {
        let level = profile.level(tier);
        let found = level.weights.as_ref().context("a level has no weights")?;
        weight_lines(&mut weights, &tier.name().to_lowercase(), found);
    }
    write(out, "weights.tsv", &weights)?;

    // each band's habit score alone, on every studied turn
    let turns_all: Vec<&Faced> = faced.iter().flatten().collect();
    let mut bands = String::new();
    let mut fits = String::new();
    for fit in habits::rank(&turns_all).map_err(text)? {
        let _ = writeln!(
            bands,
            "{}\t{:.2}\t{:.4}",
            fit.band,
            fit.first * 100.0,
            fit.one_in
        );
        let _ = writeln!(
            fits,
            "habits of {}: the move played 1 in {:.2}, first choice {:.1}%",
            fit.band,
            fit.one_in,
            fit.first * 100.0
        );
    }
    write(out, "bands.tsv", &bands)?;

    let examples = |places: &[usize]| -> Vec<(i64, Vec<Example>)> {
        places
            .iter()
            .filter_map(|at| counted.get(*at).zip(faced.get(*at)))
            .map(|(c, turns)| {
                let rows = turns
                    .iter()
                    .filter_map(|f| Example::of(f, Some(band)))
                    .collect();
                (c.id.0, rows)
            })
            .collect()
    };
    let everyone: Vec<usize> = (0..counted.len()).collect();
    let tiers = human2::tiers_of(&games);
    let scopes = [
        ("all", everyone),
        ("easy", tiers[0].clone()),
        ("mid", tiers[1].clone()),
        ("best", tiers[2].clone()),
    ];
    let mut held = String::new();
    let mut said = String::new();
    let mut levels = String::new();
    for (scope, places) in &scopes {
        let by_game = examples(places);
        for picker in Picker::FITTED {
            let found = pick1::held_out_full(&by_game, picker.width());
            let _ = writeln!(
                levels,
                "{scope}\t{}\t{:.2}\t{:.4}\t{}",
                picker.name(),
                found.first * 100.0,
                found.one_in,
                found.turns
            );
            if *scope == "all" {
                let _ = writeln!(
                    said,
                    "held out by halves, {}: the move played 1 in {:.2}, first choice {:.1}% ({} turns)",
                    picker.name(),
                    found.one_in,
                    found.first * 100.0,
                    found.turns
                );
                if picker != Picker::Habits {
                    let _ = writeln!(held, "{}\t{}\t{}", picker.name(), found.one_in, found.turns);
                }
            }
        }
    }
    write(out, "heldout.tsv", &held)?;
    write(out, "heldout-levels.tsv", &levels)?;
    let turns: usize = faced.iter().map(Vec::len).sum();
    Ok(format!(
        "{} games, {turns} studied turns, {rows} legal moves, {} tags a move\n{said}{fits}its band: {band_name}\nfiles in {}\n",
        counted.len(),
        pick1::tag_names().count(),
        out.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::twin_report::tests::{Flat, library};

    #[tokio::test(flavor = "multi_thread")]
    #[allow(clippy::unwrap_used)]
    async fn s10as_46_pick_check_writes_every_tag_the_weights_and_the_held_out_score() {
        let dir = tempfile::tempdir().unwrap();
        let store = library(&dir.path().join("coach.db")).await;
        let user = UserId(LOCAL_USER.into());
        // the searches a Remake saves
        let made = human2::remake(
            &store,
            &Flat,
            &user,
            human2::speeds::SpeedBot::Mixed,
            2,
            "2026-12-03",
            &|_| {},
        )
        .await
        .unwrap();
        let out = dir.path().join("pick");
        let said = run(&store, &out, "2026-12-03").await.unwrap();
        assert!(said.contains("100 games"), "{said}");
        assert!(said.contains("held out by halves, one-pick-control"));
        assert!(said.contains("held out by halves, one-pick-habits"));
        let read = |name: &str| std::fs::read_to_string(out.join(name)).unwrap();
        let tags = read("tags.tsv");
        let mut lines = tags.lines();
        assert_eq!(lines.next().unwrap().split('\t').count(), 48);
        let mut chosen = 0;
        for line in lines {
            let cells: Vec<&str> = line.split('\t').collect();
            assert_eq!(cells.len(), 48, "{line}");
            chosen += u32::from(cells[4] == "1");
        }
        let turns: u32 = Tier::ALL
            .iter()
            .map(|t| made.profile.level(*t).habits.moves)
            .sum();
        assert!(chosen > 100 && turns > 0, "{chosen}");
        // all and the three levels, both pickers; the levels' weights are the remade profile's
        let weights = read("weights.tsv");
        assert_eq!(weights.lines().count(), 4 * (31 + 40 + 43));
        let easy = made.profile.level(Tier::Easy).weights.as_ref().unwrap();
        assert!(weights.contains(&format!("easy\tone-pick\tg_exc\t{}\n", easy.one[0])));
        assert_eq!(read("heldout.tsv").lines().count(), 2);
        // the files the habit port check reads (scripts/habit_check.py): six bands, four scopes
        assert_eq!(read("bands.tsv").lines().count(), 6);
        assert_eq!(read("heldout-levels.tsv").lines().count(), 4 * 3);
        assert!(weights.contains("\nall\tone-pick-habits\thabit\t"));
    }
}
