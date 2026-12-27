//! `coach levels`: the levels a new game can have, with the line the picker shows for each
//! (Step 10ac, Step 10aj). Easy, Mid and Best have no number to measure: they play like the
//! opponents of a profile (`coach profile show`).

use coach_core::levels::{HumanEngine, OFFERED, about, label, plan};

/// One row for each level a new game can have.
pub fn table(own: bool, engine: HumanEngine) -> String {
    let mut out = String::from("Level  Name            What it is\n");
    for level in OFFERED {
        if plan(level).is_some() {
            out.push_str(&format!(
                "{level:>5}  {:<14}  {}\n",
                label(level),
                about(level, own, engine)
            ));
        }
    }
    out
}

pub fn run() -> std::process::ExitCode {
    print!("{}", table(false, HumanEngine::New));
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10aj_22_the_table_has_a_row_for_every_offered_level() {
        let text = table(true, HumanEngine::Aj);
        assert_eq!(text.lines().count(), 12, "a header and 11 rows: {text}");
        for part in [
            "Easy",
            "Plays like your weaker opponents from your last 50 games.",
            "Stockfish 1320",
            "Stockfish 3190",
            "The engine held to about rating 2100.",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        assert!(!text.contains("Level 3"), "own levels are gone: {text}");
    }

    #[test]
    fn s10as_13_the_table_names_the_games_the_new_engine_counts() {
        assert!(
            table(false, HumanEngine::New)
                .contains("Plays like the weaker opponents from the 100 games the app ships with.")
        );
    }
}
