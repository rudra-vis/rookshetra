//! The endgame tablebase files (Step 10al): where they are, the download he starts in Settings,
//! and the one question the drills ask them.

use crate::state::AppState;
use coach_adapters::syzygy::{self, DownloadEnd, Downloader, SyzygyTables, TableFile};
use coach_api::ApiError;
use coach_api::screens::TablebaseStatus;
use coach_core::model::{Fen, TbResult};
use coach_core::ports::Tablebase;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The folder of the table files inside the data folder.
pub const FOLDER: &str = "tablebases";

#[derive(Default)]
struct Run {
    running: bool,
    /// Why the last download stopped, when it failed.
    error: Option<String>,
}

/// The tables of the data folder and the one download that may be running.
pub struct Tables {
    files: Vec<TableFile>,
    base_url: Option<String>,
    probe: SyzygyTables,
    run: Mutex<Run>,
    cancel: AtomicBool,
}

impl Tables {
    pub fn new(data: &Path) -> Tables {
        Tables {
            files: syzygy::table_files(),
            base_url: None,
            probe: SyzygyTables::new(data.join(FOLDER)),
            run: Mutex::default(),
            cancel: AtomicBool::new(false),
        }
    }

    /// Downloads this list from another server (tests, the real-app test).
    pub fn from_source(mut self, base_url: &str, files: Vec<TableFile>) -> Tables {
        self.base_url = Some(base_url.to_owned());
        self.files = files;
        self
    }

    fn run_state(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn status(&self) -> TablebaseStatus {
        let present = syzygy::present(self.probe.dir(), &self.files);
        let run = self.run_state();
        TablebaseStatus {
            files: u32::try_from(present.files).unwrap_or(u32::MAX),
            total_files: u32::try_from(present.total_files).unwrap_or(u32::MAX),
            bytes: present.bytes,
            total_bytes: present.total_bytes,
            downloading: run.running,
            error: run.error.clone(),
        }
    }

    fn downloader(&self) -> Result<Downloader, ApiError> {
        let downloader =
            Downloader::new().map_err(|e| ApiError::new("tablebase_failed", e.to_string()))?;
        Ok(match &self.base_url {
            Some(url) => downloader.from_source(url, self.files.clone()),
            None => downloader,
        })
    }

    /// The exact result of a position, when the files settle it. A file that cannot be read is
    /// logged and counts as not covered, so the app falls back to the engine's estimate.
    pub(crate) async fn result(&self, fen: &Fen) -> Option<TbResult> {
        match self.probe.probe(fen).await {
            Ok(found) => found,
            Err(e) => {
                tracing::warn!(error = %e, "tablebase probe failed");
                None
            }
        }
    }
}

fn busy() -> ApiError {
    ApiError::new(
        "download_running",
        "A tablebase download is running. Cancel it first.",
    )
}

impl AppState {
    /// How much of the files is here, whether a download runs, and why the last one failed.
    pub fn tablebase_status(&self) -> TablebaseStatus {
        self.tables.status()
    }

    /// Starts downloading the missing files in the background; the status tells how far it is.
    pub fn tablebase_download(self: Arc<Self>) -> Result<TablebaseStatus, ApiError> {
        let downloader = self.tables.downloader()?;
        {
            let mut run = self.tables.run_state();
            if run.running {
                return Err(busy());
            }
            *run = Run {
                running: true,
                error: None,
            };
        }
        self.tables.cancel.store(false, Ordering::SeqCst);
        let started = self.tables.status();
        tokio::spawn(async move {
            let tables = &self.tables;
            let end = downloader
                .download(tables.probe.dir(), &tables.cancel, &|_| {})
                .await;
            tables.probe.reload();
            let mut run = tables.run_state();
            run.running = false;
            run.error = match end {
                Ok(DownloadEnd::Finished | DownloadEnd::Cancelled) => None,
                Err(e) => Some(e.to_string()),
            };
        });
        Ok(started)
    }

    /// Asks a running download to stop; the files already finished stay.
    pub fn tablebase_cancel(&self) -> TablebaseStatus {
        self.tables.cancel.store(true, Ordering::SeqCst);
        self.tables.status()
    }

    /// Deletes the downloaded table files.
    pub fn tablebase_remove(&self) -> Result<TablebaseStatus, ApiError> {
        if self.tables.run_state().running {
            return Err(busy());
        }
        syzygy::remove(self.tables.probe.dir(), &self.tables.files)
            .map_err(|e| ApiError::new("tablebase_failed", e.to_string()))?;
        self.tables.probe.reload();
        self.tables.run_state().error = None;
        Ok(self.tables.status())
    }
}
