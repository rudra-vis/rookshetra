//! Types gate: the TypeScript the UI uses is generated from the Rust types in `coach-api`, and
//! the checked-in file must equal what generating it now produces.

use std::path::Path;

/// Where the generated TypeScript lives, relative to the repo root.
pub const TARGET: &str = "ui/src/api/types.gen.ts";

/// Writes the generated TypeScript to `TARGET`, creating its folder.
pub fn generate(root: &Path) -> Result<(), String> {
    let file = root.join(TARGET);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    std::fs::write(&file, coach_api::typescript())
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// Problems when `TARGET` is missing or differs from a fresh generation.
pub fn check(root: &Path) -> Vec<String> {
    let want = coach_api::typescript();
    match std::fs::read_to_string(root.join(TARGET)) {
        Err(e) => vec![format!(
            "{TARGET}: cannot read ({e}); run `cargo xtask types` and commit the file"
        )],
        Ok(have) if have == want => Vec::new(),
        Ok(_) => vec![format!(
            "{TARGET}: differs from the Rust types; run `cargo xtask types` and commit the result"
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s7_23_a_missing_file_is_a_problem_that_says_how_to_fix_it() {
        let dir = tempfile::tempdir().unwrap();
        let problems = check(dir.path());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("cargo xtask types"), "{problems:?}");
    }

    #[test]
    fn s7_23_generate_then_check_is_clean_and_an_edit_is_caught() {
        let dir = tempfile::tempdir().unwrap();
        generate(dir.path()).unwrap();
        assert!(check(dir.path()).is_empty());
        let file = dir.path().join(TARGET);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("export type GameSummary"));
        std::fs::write(&file, text.replace("plies: number", "plies: string")).unwrap();
        let problems = check(dir.path());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("differs"), "{problems:?}");
    }
}
