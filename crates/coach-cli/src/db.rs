//! Opening the database the commands share.

use anyhow::{Context, Result};
use coach_adapters::sqlite::{SqliteStore, default_db_path};
use std::path::{Path, PathBuf};

/// `--db` if given, else `coach.db` in the OS data directory.
pub fn db_path(flag: Option<&Path>) -> Result<PathBuf> {
    match flag {
        Some(path) => Ok(path.to_path_buf()),
        None => default_db_path().map_err(|e| anyhow::anyhow!("{e}")),
    }
}

pub async fn open(flag: Option<&Path>) -> Result<SqliteStore> {
    let path = db_path(flag)?;
    SqliteStore::open(&path)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("database {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s3_10_db_flag_wins_over_the_default() {
        assert_eq!(
            db_path(Some(Path::new("x/y.db"))).unwrap(),
            PathBuf::from("x/y.db")
        );
        let default = db_path(None).unwrap();
        assert!(default.ends_with("chess-coach/coach.db"), "{default:?}");
    }
}
