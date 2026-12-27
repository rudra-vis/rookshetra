//! Step 10al: the tablebase adapter against the contract, and its download against a local
//! server. The table files in coach-core's fixtures are the published ones.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_adapters::syzygy::{
    DownloadEnd, Downloader, Present, SyzygyTables, TableFile, present, remove, table_files,
};
use coach_core::error::TablebaseError;
use coach_core::model::{Fen, TbResult};
use coach_core::ports::Tablebase;
use coach_core::testing::oracle::tables::{Answer, parse_answers, tablebase_check};
use coach_core::testing::tablebase_contract;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../coach-core/tests/fixtures/oracle/syzygy")
}

#[tokio::test]
async fn s10al_18_the_syzygy_tables_pass_the_tablebase_contract() {
    tablebase_contract(&SyzygyTables::new(fixtures())).await;
}

#[tokio::test]
async fn s10al_18_without_files_nothing_is_covered_until_they_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("tables");
    let tables = SyzygyTables::new(&folder);
    let queen = Fen("4k3/8/8/8/8/8/8/3QK3 w - - 0 1".to_owned());
    assert_eq!(tables.probe(&queen).await, Ok(None));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(fixtures().join("KQvK.rtbw"), folder.join("KQvK.rtbw")).unwrap();
    // a half file and a cut file are never read
    std::fs::write(folder.join("KRvK.rtbw.part"), b"half").unwrap();
    std::fs::write(folder.join("KBvK.rtbw"), b"cut").unwrap();
    assert_eq!(tables.probe(&queen).await, Ok(None), "not reloaded yet");
    tables.reload();
    assert_eq!(tables.probe(&queen).await, Ok(Some(TbResult::Win)));
}

#[test]
fn s10al_19_the_published_list_has_145_files_of_377_8_mib() {
    let files = table_files();
    assert_eq!(files.len(), 145);
    assert_eq!(files.iter().map(|f| f.bytes).sum::<u64>(), 396_105_616);
    assert!(
        files
            .iter()
            .all(|f| f.sha256.len() == 64 && f.name.ends_with(".rtbw"))
    );
}

/// Two real files served by a local server, and the list that names them.
async fn mirror() -> (MockServer, Vec<TableFile>) {
    let server = MockServer::start().await;
    let files: Vec<TableFile> = table_files()
        .into_iter()
        .filter(|f| f.name == "KQvK.rtbw" || f.name == "KRvK.rtbw")
        .collect();
    for file in &files {
        let body = std::fs::read(fixtures().join(&file.name)).unwrap();
        Mock::given(method("GET"))
            .and(path(format!("/{}", file.name)))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&server)
            .await;
    }
    (server, files)
}

fn downloader(server: &MockServer, files: &[TableFile]) -> Downloader {
    Downloader::new()
        .unwrap()
        .from_source(&server.uri(), files.to_vec())
}

#[tokio::test]
async fn s10al_19_download_checks_each_file_reports_progress_and_resumes() {
    let (server, files) = mirror().await;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("tables");
    assert_eq!(present(&folder, &files).files, 0);
    let seen: Mutex<Vec<Present>> = Mutex::new(Vec::new());
    let note = |p: Present| seen.lock().unwrap().push(p);
    let cancel = AtomicBool::new(false);
    let end = downloader(&server, &files)
        .download(&folder, &cancel, &note)
        .await;
    assert_eq!(end, Ok(DownloadEnd::Finished));
    assert!(present(&folder, &files).complete());
    let last = *seen.lock().unwrap().last().unwrap();
    assert_eq!((last.files, last.bytes), (2, last.total_bytes));
    // a second run has nothing to fetch
    let before = server.received_requests().await.unwrap().len();
    downloader(&server, &files)
        .download(&folder, &cancel, &|_| {})
        .await
        .unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), before);
    // remove takes the listed files only
    std::fs::write(folder.join("notes.txt"), b"mine").unwrap();
    remove(&folder, &files).unwrap();
    assert_eq!(present(&folder, &files).files, 0);
    assert!(folder.join("notes.txt").is_file());
}

#[tokio::test]
async fn s10al_19_cancelling_keeps_finished_files_and_no_half_file() {
    let (server, files) = mirror().await;
    let dir = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    // stop as soon as the first file is in
    let stop = |p: Present| {
        if p.files == 1 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let end = downloader(&server, &files)
        .download(dir.path(), &cancel, &stop)
        .await;
    assert_eq!(end, Ok(DownloadEnd::Cancelled));
    assert_eq!(present(dir.path(), &files).files, 1);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn s10al_19_cancel_is_obeyed_while_the_server_is_still_silent() {
    // a server that takes five seconds to answer
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(5)))
        .mount(&server)
        .await;
    let files: Vec<TableFile> = table_files().into_iter().take(1).collect();
    let dir = tempfile::tempdir().unwrap();
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let stop = std::sync::Arc::clone(&cancel);
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        stop.store(true, Ordering::Relaxed);
    });
    let started = std::time::Instant::now();
    let end = downloader(&server, &files)
        .download(dir.path(), &cancel, &|_| {})
        .await;
    assert_eq!(end, Ok(DownloadEnd::Cancelled));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn s10al_19_a_wrong_or_missing_file_is_refused_and_not_kept() {
    let (server, mut files) = mirror().await;
    files[0].sha256 = "0".repeat(64);
    let dir = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    let error = downloader(&server, &files)
        .download(dir.path(), &cancel, &|_| {})
        .await
        .unwrap_err();
    assert!(
        matches!(&error, TablebaseError::Failed(m) if m.contains("checksum")),
        "{error}"
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

    let server = MockServer::start().await;
    let error = downloader(&server, &files)
        .download(dir.path(), &cancel, &|_| {})
        .await
        .unwrap_err();
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

fn recorded_answers() -> Vec<Answer> {
    parse_answers(include_str!(
        "../../coach-core/tests/fixtures/oracle/tablebase.tsv"
    ))
    .unwrap()
}

#[tokio::test]
async fn s10al_20_verdicts_marked_tablebase_equal_the_lichess_tablebase() {
    let answers = recorded_answers();
    let check = tablebase_check(&SyzygyTables::new(fixtures()), &answers)
        .await
        .unwrap();
    assert_eq!(check.total, 100, "{:?}", check.excluded);
    assert!(check.met(), "{}", check.summary());
}

#[tokio::test]
async fn s10al_4_a_wrong_tablebase_answer_fails_the_suite() {
    let mut answers = recorded_answers();
    let first = &mut answers[0].category;
    *first = if first == "win" { "loss" } else { "win" }.to_owned();
    let check = tablebase_check(&SyzygyTables::new(fixtures()), &answers)
        .await
        .unwrap();
    assert!(!check.met());
    assert_eq!(check.misses.len(), 1);
}
