//! The `Tablebase` port over local Syzygy win/draw/loss files (3 to 5 pieces), read with
//! `shakmaty-syzygy`, and the download of those files from the public Lichess mirror.
//!
//! The files are listed in `data/syzygy-wdl-345.tsv` with their sizes and SHA-256 sums, so a
//! download is checked byte for byte before it is used. A file is written beside its name with
//! `.part` and renamed only after the check, so a half file is never read.

use coach_core::error::TablebaseError;
use coach_core::model::{Fen, TbResult};
use coach_core::ports::Tablebase;
use sha2::{Digest, Sha256};
use shakmaty::{CastlingMode, Chess, Position};
use shakmaty_syzygy::{SyzygyError, Wdl};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

use crate::http::PoliteClient;

/// Where the files come from.
pub const BASE_URL: &str = "https://tablebase.lichess.ovh/tables/standard/3-4-5-wdl";
/// Pieces on the board, kings and pawns included, that these files cover.
pub const MAX_PIECES: usize = 5;
const MANIFEST: &str = include_str!("../data/syzygy-wdl-345.tsv");

/// One table file as published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Every file of the 3 to 5 piece win/draw/loss set.
pub fn table_files() -> Vec<TableFile> {
    MANIFEST
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let mut f = line.split('\t');
            Some(TableFile {
                name: f.next()?.to_owned(),
                bytes: f.next()?.parse().ok()?,
                sha256: f.next()?.to_owned(),
            })
        })
        .collect()
}

/// How much of a set of files is in a folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Present {
    pub files: usize,
    pub total_files: usize,
    pub bytes: u64,
    pub total_bytes: u64,
}

impl Present {
    pub fn complete(&self) -> bool {
        self.total_files > 0 && self.files == self.total_files
    }
}

fn has_size(path: &Path, bytes: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == bytes)
}

/// The files of `files` that are in `dir` at their published size.
pub fn present(dir: &Path, files: &[TableFile]) -> Present {
    files.iter().fold(
        Present {
            total_files: files.len(),
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            ..Present::default()
        },
        |mut so_far, file| {
            if has_size(&dir.join(&file.name), file.bytes) {
                so_far.files += 1;
                so_far.bytes += file.bytes;
            }
            so_far
        },
    )
}

/// Removes the listed files (and their unfinished `.part` files) from `dir`, then the folder if
/// nothing else is in it. Anything the list does not name is left alone.
pub fn remove(dir: &Path, files: &[TableFile]) -> Result<(), TablebaseError> {
    for file in files {
        for path in [dir.join(&file.name), part_path(dir, &file.name)] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(TablebaseError::Failed(format!(
                        "cannot remove {}: {e}",
                        path.display()
                    )));
                }
            }
        }
    }
    // fails, and should, when the folder still holds something
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

fn part_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.part"))
}

type Tables = shakmaty_syzygy::Tablebase<Chess>;

/// The tables of one folder. The folder may be missing or partly filled: positions whose files
/// are not there are simply not covered.
pub struct SyzygyTables {
    dir: PathBuf,
    loaded: Mutex<Option<Arc<Tables>>>,
}

impl SyzygyTables {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            loaded: Mutex::new(None),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Forgets which files were found, after a download or a removal.
    pub fn reload(&self) {
        *self.loaded.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The files found in the folder, listed once until `reload`. The lock is held while the
    /// folder is read, so a reload cannot be undone by a listing that started before it.
    fn tables(&self) -> Arc<Tables> {
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tables) = loaded.as_ref() {
            return Arc::clone(tables);
        }
        let mut tables = Tables::new();
        let names = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "rtbw"));
        for path in names {
            if let Err(e) = tables.add_file(&path) {
                tracing::warn!(path = %path.display(), error = %e, "table file left out");
            }
        }
        let tables = Arc::new(tables);
        *loaded = Some(Arc::clone(&tables));
        tables
    }
}

impl Tablebase for SyzygyTables {
    async fn probe(&self, fen: &Fen) -> Result<Option<TbResult>, TablebaseError> {
        let bad = || TablebaseError::BadFen(fen.0.clone());
        let pos: Chess = fen
            .0
            .parse::<shakmaty::fen::Fen>()
            .map_err(|_| bad())?
            .into_position(CastlingMode::Standard)
            .map_err(|_| bad())?;
        if pos.board().occupied().count() > MAX_PIECES
            || !pos.castles().castling_rights().is_empty()
        {
            return Ok(None);
        }
        // two kings: no file exists for it, and nobody can win it
        if pos.board().occupied().count() == 2 {
            return Ok(Some(TbResult::Draw));
        }
        let tables = self.tables();
        // the files are read with ordinary blocking calls, so on a thread made for that
        let found = tokio::task::spawn_blocking(move || tables.probe_wdl_after_zeroing(&pos))
            .await
            .map_err(|e| TablebaseError::Failed(e.to_string()))?;
        match found {
            Ok(wdl) => Ok(Some(match wdl {
                Wdl::Win => TbResult::Win,
                Wdl::CursedWin => TbResult::CursedWin,
                Wdl::Draw => TbResult::Draw,
                Wdl::BlessedLoss => TbResult::BlessedLoss,
                Wdl::Loss => TbResult::Loss,
            })),
            Err(
                SyzygyError::MissingTable { .. }
                | SyzygyError::TooManyPieces
                | SyzygyError::Castling,
            ) => Ok(None),
            Err(e) => Err(TablebaseError::Failed(e.to_string())),
        }
    }
}

/// How often a waiting download looks whether it was cancelled.
const CANCEL_CHECK: Duration = Duration::from_millis(100);

/// Waits for `work` unless `cancel` is set meanwhile, so a silent server or a long wait after a
/// 429 does not hold the Cancel button up: `None` when cancelled.
async fn unless_cancelled<T>(cancel: &AtomicBool, work: impl Future<Output = T>) -> Option<T> {
    let watch = async {
        while !cancel.load(Ordering::Relaxed) {
            tokio::time::sleep(CANCEL_CHECK).await;
        }
    };
    // select! runs both and keeps the one that ends first; the other is dropped
    tokio::select! {
        done = work => Some(done),
        () = watch => None,
    }
}

/// How a download ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadEnd {
    Finished,
    Cancelled,
}

/// Fetches the files that are missing, one at a time.
pub struct Downloader {
    client: PoliteClient,
    base_url: String,
    files: Vec<TableFile>,
}

impl Downloader {
    pub fn new() -> Result<Self, TablebaseError> {
        let client = PoliteClient::named(concat!(
            "chess-coach/",
            env!("CARGO_PKG_VERSION"),
            " (tablebase download)"
        ))
        .map_err(|e| TablebaseError::Failed(e.to_string()))?;
        Ok(Self {
            client,
            base_url: BASE_URL.to_owned(),
            files: table_files(),
        })
    }

    /// Another server and file list (tests use a local one).
    pub fn from_source(mut self, base_url: &str, files: Vec<TableFile>) -> Self {
        self.base_url = base_url.trim_end_matches('/').to_owned();
        self.files = files;
        self
    }

    pub fn files(&self) -> &[TableFile] {
        &self.files
    }

    /// Downloads every file of the list that is not in `dir` at its published size, reporting
    /// after each piece of data. Setting `cancel` stops it and removes the unfinished file; the
    /// finished ones stay, so the next run goes on from there.
    pub async fn download(
        &self,
        dir: &Path,
        cancel: &AtomicBool,
        progress: &(dyn Fn(Present) + Send + Sync),
    ) -> Result<DownloadEnd, TablebaseError> {
        let cannot = |what: &Path, e: std::io::Error| {
            TablebaseError::Failed(format!("cannot write {}: {e}", what.display()))
        };
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| cannot(dir, e))?;
        let mut done = present(dir, &self.files);
        progress(done);
        for file in &self.files {
            let target = dir.join(&file.name);
            if has_size(&target, file.bytes) {
                continue;
            }
            if cancel.load(Ordering::Relaxed) {
                return Ok(DownloadEnd::Cancelled);
            }
            let part = part_path(dir, &file.name);
            let result = self.fetch(file, &part, cancel, &done, progress).await;
            match result {
                Ok(true) => tokio::fs::rename(&part, &target)
                    .await
                    .map_err(|e| cannot(&target, e))?,
                Ok(false) => {
                    let _ = tokio::fs::remove_file(&part).await;
                    return Ok(DownloadEnd::Cancelled);
                }
                Err(e) => {
                    let _ = tokio::fs::remove_file(&part).await;
                    return Err(e);
                }
            }
            done.files += 1;
            done.bytes += file.bytes;
            progress(done);
        }
        Ok(DownloadEnd::Finished)
    }

    /// One file into `part`, checked against its size and SHA-256. `false` when cancelled.
    async fn fetch(
        &self,
        file: &TableFile,
        part: &Path,
        cancel: &AtomicBool,
        done: &Present,
        progress: &(dyn Fn(Present) + Send + Sync),
    ) -> Result<bool, TablebaseError> {
        let url = format!("{}/{}", self.base_url, file.name);
        let failed = |why: String| TablebaseError::Failed(format!("{}: {why}", file.name));
        let Some(response) = unless_cancelled(cancel, self.client.get(&url, None)).await else {
            return Ok(false);
        };
        let mut response = response.map_err(|e| failed(e.to_string()))?;
        if !response.status().is_success() {
            return Err(failed(format!("the server answered {}", response.status())));
        }
        let mut out = tokio::fs::File::create(part)
            .await
            .map_err(|e| failed(e.to_string()))?;
        let mut hash = Sha256::new();
        let mut got: u64 = 0;
        loop {
            let Some(next) = unless_cancelled(cancel, response.chunk()).await else {
                return Ok(false);
            };
            let Some(chunk) = next.map_err(|e| failed(format!("the download broke off: {e}")))?
            else {
                break;
            };
            got += chunk.len() as u64;
            if got > file.bytes {
                return Err(failed("more data than the published size".to_owned()));
            }
            hash.update(&chunk);
            out.write_all(&chunk)
                .await
                .map_err(|e| failed(format!("cannot write: {e}")))?;
            progress(Present {
                bytes: done.bytes + got,
                ..*done
            });
        }
        out.flush()
            .await
            .map_err(|e| failed(format!("cannot write: {e}")))?;
        // on disk before it gets its real name: a power cut cannot leave a half file that passes
        // the size check
        out.sync_all()
            .await
            .map_err(|e| failed(format!("cannot write: {e}")))?;
        let sum = format!("{:x}", hash.finalize());
        if got != file.bytes || sum != file.sha256 {
            return Err(failed(
                "the downloaded data does not match the published checksum".to_owned(),
            ));
        }
        Ok(true)
    }
}
