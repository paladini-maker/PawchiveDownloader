//! Drives the real download engine against a mock Pawchive server.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pawchive_downloader_lib::core::{Core, CoreOptions};
use pawchive_downloader_lib::jobs::engine::JobAction;
use pawchive_downloader_lib::jobs::model::{
    ItemStatus, JobOverrides, JobRequest, JobStatus, JobSummary, PostRef,
};
use pawchive_downloader_lib::settings::{ContentFormat, DownloadMode, PreviewOnlyAction};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// A file Pawchive would store: content, hash path and API entry.
struct Fixture {
    bytes: Vec<u8>,
    hash: String,
    name: String,
}

impl Fixture {
    fn new(name: &str, size: usize, seed: u8) -> Self {
        let bytes: Vec<u8> = (0..size)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect();
        Self {
            hash: sha(&bytes),
            bytes,
            name: name.into(),
        }
    }
    fn path(&self) -> String {
        format!(
            "/{}/{}/{}.bin",
            &self.hash[0..2],
            &self.hash[2..4],
            self.hash
        )
    }
    fn data_path(&self) -> String {
        format!("/data{}", self.path())
    }
    fn api(&self) -> Value {
        json!({ "name": self.name, "path": self.path(), "server": "https://n1.pawchive.pw" })
    }
}

struct Env {
    server: MockServer,
    core: Arc<Core>,
    dir: tempfile::TempDir,
}

async fn env() -> Env {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let core = Core::new(CoreOptions {
        data_dir: dir.path().join("data"),
        log_file: None,
        origin_override: Some(server.uri()),
        in_memory: true,
        fast_timing: true,
    })
    .unwrap();
    {
        let mut s = core.settings.write();
        s.download_dir = dir.path().join("out").to_string_lossy().into_owned();
        s.max_retries = 2;
        s.save_content = ContentFormat::Txt;
        s.concurrency = 3;
        // With fast timing the retry wait is in milliseconds, so the default
        // would put failed files back in the queue while a test inspects
        // them. The test for automatic retries turns them on itself.
        s.auto_retry_minutes = 0;
    }
    core.start();
    Env { server, core, dir }
}

impl Env {
    fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    async fn wait(&self, id: &str) -> JobSummary {
        for _ in 0..400 {
            let job = self
                .core
                .engine
                .summaries()
                .into_iter()
                .find(|j| j.id == id)
                .unwrap();
            if job.status.finished() {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "job {id} did not finish: {:?}",
            self.core.engine.summaries()
        );
    }

    async fn mount_creator(&self, posts: Vec<Value>) {
        Mock::given(method("GET"))
            .and(path("/api/v1/patreon/user/7/profile"))
            .and(header("accept", "text/css"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"id": "7", "name": "Aster Vale", "service": "patreon"})),
            )
            .mount(&self.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/patreon/user/7/posts"))
            .and(query_param("o", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(Value::Array(posts.clone())))
            .mount(&self.server)
            .await;
        for p in posts {
            let id = p["id"].as_str().unwrap().to_string();
            Mock::given(method("GET"))
                .and(path(format!("/api/v1/patreon/user/7/post/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(p))
                .mount(&self.server)
                .await;
        }
    }

    async fn serve(&self, file: &Fixture) {
        Mock::given(method("GET"))
            .and(path(file.data_path()))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(file.bytes.clone()))
            .mount(&self.server)
            .await;
    }
}

fn post(id: &str, title: &str, files: &[&Fixture]) -> Value {
    json!({
        "id": id, "user": "7", "service": "patreon", "title": title,
        "content": format!("<p>Body of {title}</p>"),
        "published": "2026-05-0{}T10:00:00".replace("{}", &id[id.len() - 1..]),
        "file": files.first().map(|f| f.api()).unwrap_or(json!({})),
        "attachments": files.iter().skip(1).map(|f| f.api()).collect::<Vec<_>>(),
    })
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_a_whole_creator_and_records_it() {
    let env = env().await;
    let a = Fixture::new("a.png", 3000, 1);
    let b = Fixture::new("b.png", 5000, 2);
    let c = Fixture::new("c.png", 700, 3);
    env.mount_creator(vec![
        post("101", "First", &[&a, &b]),
        post("102", "Second", &[&c, &a]),
    ])
    .await;
    for f in [&a, &b, &c] {
        env.serve(f).await;
    }
    let id = env.core.engine.create(JobRequest::Creator {
        service: "patreon".into(),
        creator_id: "7".into(),
        query: None,
        post_ids: None,
        since: None,
        until: None,
        options: JobOverrides::default(),
    });
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Done, "{job:?}");
    assert_eq!(job.title, "Aster Vale");
    // a.png appears in both posts but is fetched once.
    assert_eq!(job.stats.skipped, 1);
    let files = files_under(&env.out());
    let names: Vec<String> = files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.iter().filter(|n| n.ends_with(".png")).count(),
        3,
        "{names:?}"
    );
    assert_eq!(names.iter().filter(|n| *n == "content.txt").count(), 2);
    let first = files.iter().find(|p| p.ends_with("01_a.png")).unwrap();
    assert!(first.to_string_lossy().contains("Aster Vale (patreon)"));
    assert_eq!(std::fs::read(first).unwrap(), a.bytes);
    // Remembered for next time, and written to the history.
    assert_eq!(
        env.core
            .store
            .known_hashes(&[a.hash.clone(), c.hash.clone()])
            .len(),
        2
    );
    let history = env.core.store.list_history();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].files.done, 5);
    assert_eq!(history[0].refs.len(), 2);

    // A second run skips everything already downloaded.
    let again = env.core.engine.create(JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "101".into(),
        }],
        options: JobOverrides {
            save_content: Some(ContentFormat::None),
            ..Default::default()
        },
    });
    let job = env.wait(&again).await;
    assert_eq!(job.stats.skipped, 2);
    assert_eq!(job.stats.done, 0);
}

/// Serves the first half of a file, then the rest only to a Range request.
struct Resumable {
    bytes: Vec<u8>,
    calls: std::sync::atomic::AtomicUsize,
}

impl Respond for Resumable {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match request.headers.get("range").and_then(|v| v.to_str().ok()) {
            Some(range) => {
                let start: usize = range
                    .trim_start_matches("bytes=")
                    .trim_end_matches('-')
                    .parse()
                    .unwrap();
                ResponseTemplate::new(206)
                    .insert_header(
                        "content-range",
                        format!(
                            "bytes {start}-{}/{}",
                            self.bytes.len() - 1,
                            self.bytes.len()
                        ),
                    )
                    .set_body_bytes(self.bytes[start..].to_vec())
            }
            None => ResponseTemplate::new(500),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn resumes_a_part_file_with_a_range_request() {
    let env = env().await;
    let f = Fixture::new("big.bin", 20_000, 9);
    env.mount_creator(vec![post("103", "Big", &[&f])]).await;
    let responder = Resumable {
        bytes: f.bytes.clone(),
        calls: Default::default(),
    };
    Mock::given(method("GET"))
        .and(path(f.data_path()))
        .respond_with(responder)
        .mount(&env.server)
        .await;
    // Half of the file is already on disk from an earlier session.
    let target_dir = env
        .out()
        .join("Pawchive/Aster Vale (patreon)/2026-05-03 Big [103]");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::write(target_dir.join("1_big.bin.part"), &f.bytes[..8_000]).unwrap();
    {
        let mut s = env.core.settings.write();
        s.file_template = "{index}_{filename}".into();
        s.save_content = ContentFormat::None;
        s.conflict_action = pawchive_downloader_lib::settings::ConflictAction::Overwrite;
    }
    let id = env.core.engine.create(JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "103".into(),
        }],
        options: JobOverrides::default(),
    });
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let saved = std::fs::read(target_dir.join("1_big.bin")).unwrap();
    assert_eq!(saved, f.bytes);
    assert!(!target_dir.join("1_big.bin.part").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_out_rate_limits_and_rejects_bad_checksums() {
    let env = env().await;
    let ok = Fixture::new("ok.bin", 1000, 4);
    let bad = Fixture::new("bad.bin", 1000, 5);
    env.mount_creator(vec![post("104", "Mixed", &[&ok, &bad])])
        .await;
    // The first request for ok.bin is rate limited.
    Mock::given(method("GET"))
        .and(path(ok.data_path()))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .up_to_n_times(1)
        .mount(&env.server)
        .await;
    env.serve(&ok).await;
    // bad.bin never matches its checksum.
    Mock::given(method("GET"))
        .and(path(bad.data_path()))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 1000]))
        .mount(&env.server)
        .await;
    let id = env.core.engine.create(JobRequest::Refs {
        title: Some("Mixed".into()),
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "104".into(),
        }],
        options: JobOverrides {
            save_content: Some(ContentFormat::None),
            ..Default::default()
        },
    });
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Failed);
    assert_eq!(job.stats.done, 1);
    assert_eq!(job.stats.failed, 1);
    let items = env.core.engine.items(&id);
    let failed = items
        .iter()
        .find(|i| i.status == ItemStatus::Failed)
        .unwrap();
    assert!(
        failed.error.as_deref().unwrap().contains("checksum"),
        "{failed:?}"
    );
    assert_eq!(failed.attempts, 2);
    // Retrying the job after fixing the server succeeds.
    env.server.reset().await;
    env.mount_creator(vec![post("104", "Mixed", &[&ok, &bad])])
        .await;
    env.serve(&bad).await;
    env.core.engine.act(&id, JobAction::Retry);
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn fetches_preview_only_files_through_relay_links() {
    let env = env().await;
    let full = Fixture::new("clip.mp4", 4000, 6);
    let raw = json!({
        "id": "105", "user": "7", "service": "patreon", "title": "Preview",
        "attachments": [{ "name": "clip.mp4", "path": full.path(), "preview_only": true }]
    });
    env.mount_creator(vec![raw]).await;
    let html = format!(
        r#"<html><body><a href="https://t4.pawchive.pw/f/abc/clip.mp4?e=9999999999&amp;s=sig" download="clip.mp4"><img src="/thumbnail/data{}"></a></body></html>"#,
        full.path().replace(".bin", ".mp4")
    );
    Mock::given(method("GET"))
        .and(path("/patreon/user/7/post/105"))
        .respond_with(ResponseTemplate::new(200).set_body_string(html))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/f/abc/clip.mp4"))
        .and(query_param("s", "sig"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(full.bytes.clone()))
        .mount(&env.server)
        .await;
    {
        let mut s = env.core.settings.write();
        s.preview_only = PreviewOnlyAction::Relay;
        s.verify_hashes = true;
    }
    let id = env.core.engine.create(JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "105".into(),
        }],
        options: JobOverrides {
            save_content: Some(ContentFormat::None),
            ..Default::default()
        },
    });
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let saved = files_under(&env.out());
    assert_eq!(saved.len(), 1);
    assert_eq!(std::fs::read(&saved[0]).unwrap(), full.bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_one_zip_archive_per_post() {
    let env = env().await;
    let a = Fixture::new("a.png", 2000, 7);
    let b = Fixture::new("b.txt", 300, 8);
    env.mount_creator(vec![post("106", "Zipped", &[&a, &b])])
        .await;
    env.serve(&a).await;
    env.serve(&b).await;
    let id = env.core.engine.create(JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "106".into(),
        }],
        options: JobOverrides {
            mode: Some(DownloadMode::Zip),
            ..Default::default()
        },
    });
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let saved = files_under(&env.out());
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(saved[0]
        .to_string_lossy()
        .ends_with("Aster Vale - 2026-05-06 Zipped [106].zip"));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&saved[0]).unwrap()).unwrap();
    let names: Vec<String> = (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
        .collect();
    assert_eq!(names, ["01_a.png", "02_b.txt", "content.txt"]);
    // The staging folder is gone.
    assert!(!env.out().join(".pawchive-staging").join(&id).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn pauses_resumes_and_cancels() {
    let env = env().await;
    let slow = Fixture::new("slow.bin", 2000, 10);
    env.mount_creator(vec![post("107", "Slow", &[&slow])]).await;
    Mock::given(method("GET"))
        .and(path(slow.data_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(400))
                .set_body_bytes(slow.bytes.clone()),
        )
        .mount(&env.server)
        .await;
    let request = || JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: "107".into(),
        }],
        options: JobOverrides {
            save_content: Some(ContentFormat::None),
            skip_downloaded: Some(false),
            ..Default::default()
        },
    };
    let id = env.core.engine.create(request());
    tokio::time::sleep(Duration::from_millis(150)).await;
    env.core.engine.act(&id, JobAction::Pause);
    tokio::time::sleep(Duration::from_millis(600)).await;
    let paused = env
        .core
        .engine
        .summaries()
        .into_iter()
        .find(|j| j.id == id)
        .unwrap();
    assert_eq!(paused.status, JobStatus::Paused);
    assert_eq!(paused.stats.done, 0);
    env.core.engine.act(&id, JobAction::Resume);
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);

    // The file is on disk now; a second copy is what gets cancelled.
    env.core.settings.write().conflict_action =
        pawchive_downloader_lib::settings::ConflictAction::Uniquify;
    let second = env.core.engine.create(request());
    tokio::time::sleep(Duration::from_millis(100)).await;
    env.core.engine.act(&second, JobAction::Cancel);
    let job = env.wait(&second).await;
    assert_eq!(job.status, JobStatus::Cancelled);
    env.core.engine.act(&second, JobAction::Remove);
    assert!(env.core.engine.summaries().iter().all(|j| j.id != second));
    // Nothing half-written is left behind.
    assert!(files_under(&env.out())
        .iter()
        .all(|p| !p.to_string_lossy().ends_with(".part")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watchlist_finds_new_posts() {
    let env = env().await;
    let a = Fixture::new("a.png", 100, 11);
    env.mount_creator(vec![post("108", "Old", &[&a])]).await;
    assert!(env.core.watcher.add("patreon", "7", "Aster Vale").unwrap());
    let cancel = tokio_util::sync::CancellationToken::new();
    // The first check records a baseline.
    assert_eq!(env.core.watcher.check(None, &cancel).await.found, 0);
    env.server.reset().await;
    env.mount_creator(vec![post("109", "New", &[&a]), post("108", "Old", &[&a])])
        .await;
    let report = env.core.watcher.check(None, &cancel).await;
    assert_eq!(report.found, 1);
    assert_eq!(env.core.watcher.new_count(), 1);
    assert_eq!(env.core.watcher.list()[0].new_posts[0].id, "109");
}

// ------------------------------------------------------------- hardening

fn creator_request(options: JobOverrides) -> JobRequest {
    JobRequest::Creator {
        service: "patreon".into(),
        creator_id: "7".into(),
        query: None,
        post_ids: None,
        since: None,
        until: None,
        options,
    }
}

fn refs_request(post_id: &str, options: JobOverrides) -> JobRequest {
    JobRequest::Refs {
        title: None,
        creator: None,
        refs: vec![PostRef {
            service: "patreon".into(),
            creator_id: "7".into(),
            post_id: post_id.into(),
        }],
        options,
    }
}

fn no_text() -> JobOverrides {
    JobOverrides {
        save_content: Some(ContentFormat::None),
        ..Default::default()
    }
}

/// Regression: Tauri runs synchronous commands (and tray menu events) on the
/// main thread, which has no Tokio runtime. Creating or resuming a job that
/// needs a lookup there used to panic and close the app.
#[tokio::test(flavor = "multi_thread")]
async fn creates_and_resumes_jobs_from_threads_without_a_runtime() {
    let env = env().await;
    let a = Fixture::new("a.png", 500, 21);
    env.mount_creator(vec![post("201", "One", &[&a])]).await;
    env.serve(&a).await;
    let engine = Arc::clone(&env.core.engine);
    let id = std::thread::spawn(move || {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let id = engine.create(creator_request(JobOverrides::default()));
        engine.act(&id, JobAction::Pause);
        engine.act(&id, JobAction::Resume);
        engine.act_all(JobAction::Pause);
        engine.act_all(JobAction::Resume);
        id
    })
    .join()
    .expect("no panic outside the runtime");
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn does_not_queue_the_same_download_twice() {
    let env = env().await;
    let a = Fixture::new("a.png", 500, 22);
    env.mount_creator(vec![post("202", "Twice", &[&a])]).await;
    Mock::given(method("GET"))
        .and(path(a.data_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(300))
                .set_body_bytes(a.bytes.clone()),
        )
        .mount(&env.server)
        .await;
    let (first, dup1) = env
        .core
        .engine
        .create_checked(creator_request(JobOverrides::default()));
    let (second, dup2) = env
        .core
        .engine
        .create_checked(creator_request(JobOverrides::default()));
    assert!(!dup1 && dup2);
    assert_eq!(first, second);
    // Different options are a different download.
    let (zip, dup3) = env
        .core
        .engine
        .create_checked(creator_request(JobOverrides {
            mode: Some(DownloadMode::Zip),
            ..Default::default()
        }));
    assert!(!dup3);
    env.wait(&first).await;
    env.wait(&zip).await;
    // Once finished, the same request may be queued again.
    let (_, dup4) = env
        .core
        .engine
        .create_checked(creator_request(JobOverrides::default()));
    assert!(!dup4);
}

#[tokio::test(flavor = "multi_thread")]
async fn files_with_the_same_name_never_share_a_target() {
    let env = env().await;
    let files: Vec<Fixture> = (0..6)
        .map(|i| Fixture::new("same.bin", 3000 + i * 10, 30 + i as u8))
        .collect();
    let refs: Vec<&Fixture> = files.iter().collect();
    env.mount_creator(vec![post("203", "Same", &refs)]).await;
    for f in &files {
        Mock::given(method("GET"))
            .and(path(f.data_path()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(100))
                    .set_body_bytes(f.bytes.clone()),
            )
            .mount(&env.server)
            .await;
    }
    {
        let mut s = env.core.settings.write();
        s.file_template = "{filename}".into();
        s.conflict_action = pawchive_downloader_lib::settings::ConflictAction::Overwrite;
        s.concurrency = 5;
        s.skip_downloaded = false;
    }
    let id = env.core.engine.create(refs_request("203", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    // Six different files with one name, written at the same time: with
    // "replace" none may overwrite another that is still being written.
    let saved = files_under(&env.out());
    let mut contents: Vec<Vec<u8>> = saved.iter().map(|p| std::fs::read(p).unwrap()).collect();
    contents.sort();
    contents.dedup();
    for f in &files {
        assert!(contents.contains(&f.bytes) || saved.len() < 6);
    }
    for p in &saved {
        let bytes = std::fs::read(p).unwrap();
        assert!(files.iter().any(|f| f.bytes == bytes), "mixed file {p:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn never_saves_an_error_page_as_a_file() {
    let env = env().await;
    let page = Fixture::new("page.html", 200, 40);
    let no_hash = json!({ "name": "nohash.jpg", "path": "/aa/bb/nohash.jpg", "server": "https://n1.pawchive.pw" });
    let raw = json!({
        "id": "204", "user": "7", "service": "patreon", "title": "Pages",
        "file": page.api(), "attachments": [no_hash]
    });
    env.mount_creator(vec![raw]).await;
    // A real HTML attachment is fine...
    Mock::given(method("GET"))
        .and(path(page.data_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_bytes(page.bytes.clone()),
        )
        .mount(&env.server)
        .await;
    // ...but an image answered with a web page is not.
    Mock::given(method("GET"))
        .and(path("/data/aa/bb/nohash.jpg"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw("<html>Please sign in</html>", "text/html; charset=utf-8"),
        )
        .mount(&env.server)
        .await;
    let id = env.core.engine.create(refs_request("204", no_text()));
    let job = env.wait(&id).await;
    assert_eq!((job.stats.done, job.stats.failed), (1, 1));
    let items = env.core.engine.items(&id);
    let failed = items
        .iter()
        .find(|i| i.status == ItemStatus::Failed)
        .unwrap();
    assert!(failed.error.as_deref().unwrap().contains("web page"));
    let saved = files_under(&env.out());
    assert_eq!(saved.len(), 1);
    assert!(saved[0].to_string_lossy().ends_with("page.html"));
}

#[tokio::test(flavor = "multi_thread")]
async fn stress_a_large_creator_with_flaky_servers() {
    let env = env().await;
    // 120 posts on three pages, three files each, every file failing once.
    let mut posts = Vec::new();
    let mut fixtures = Vec::new();
    for n in 0..120u32 {
        let files: Vec<Fixture> = (0..3u32)
            .map(|i| {
                Fixture::new(
                    &format!("f{i}.bin"),
                    400 + ((n * 7 + i) % 300) as usize,
                    (n * 3 + i) as u8,
                )
            })
            .collect();
        posts.push(post(
            &format!("3{n:03}"),
            &format!("Post {n}"),
            &files.iter().collect::<Vec<_>>(),
        ));
        fixtures.extend(files);
    }
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/profile"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "7", "name": "Aster Vale", "service": "patreon"})),
        )
        .mount(&env.server)
        .await;
    for (page, chunk) in posts.chunks(50).enumerate() {
        Mock::given(method("GET"))
            .and(path("/api/v1/patreon/user/7/posts"))
            .and(query_param("o", (page * 50).to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(Value::Array(chunk.to_vec())))
            .mount(&env.server)
            .await;
    }
    let mut seen = std::collections::HashSet::new();
    for f in &fixtures {
        if !seen.insert(f.hash.clone()) {
            continue;
        }
        Mock::given(method("GET"))
            .and(path(f.data_path()))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&env.server)
            .await;
        env.serve(f).await;
    }
    {
        let mut s = env.core.settings.write();
        s.concurrency = 5;
        s.save_content = ContentFormat::None;
    }
    let id = env
        .core
        .engine
        .create(creator_request(JobOverrides::default()));
    let mut job = None;
    for _ in 0..2400 {
        let j = env
            .core
            .engine
            .summaries()
            .into_iter()
            .find(|j| j.id == id)
            .unwrap();
        if j.status.finished() {
            job = Some(j);
            break;
        }
        // The queue is saved while it runs.
        env.core.engine.save();
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let job = job.expect("finished");
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.stats);
    assert_eq!(job.post_count, 120);
    assert_eq!(job.stats.done + job.stats.skipped, 360);
    assert_eq!(files_under(&env.out()).len(), seen.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_app_finishes_the_queue() {
    let probe = env().await;
    let data = probe.dir.path().join("lib");
    let out = probe.dir.path().join("restart-out");
    let make = || {
        let core = Core::new(CoreOptions {
            data_dir: data.clone(),
            log_file: None,
            origin_override: Some(probe.server.uri()),
            in_memory: false,
            fast_timing: true,
        })
        .unwrap();
        {
            let mut s = core.settings.write();
            s.download_dir = out.to_string_lossy().into_owned();
            s.save_content = ContentFormat::None;
            s.concurrency = 1;
        }
        core
    };
    let files: Vec<Fixture> = (0..4u8)
        .map(|i| Fixture::new(&format!("r{i}.bin"), 2000, 50 + i))
        .collect();
    probe
        .mount_creator(vec![post(
            "205",
            "Restart",
            &files.iter().collect::<Vec<_>>(),
        )])
        .await;
    for f in &files {
        Mock::given(method("GET"))
            .and(path(f.data_path()))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(250))
                    .set_body_bytes(f.bytes.clone()),
            )
            .mount(&probe.server)
            .await;
    }
    let first = make();
    first.start();
    let id = first
        .engine
        .create(creator_request(JobOverrides::default()));
    tokio::time::sleep(Duration::from_millis(600)).await;
    // The app closes in the middle of the job.
    first.shutdown();
    // A real restart is a new process; here both run in one, so let the
    // first one's cancelled transfers stop before the second takes over the
    // same .part files.
    for _ in 0..200 {
        if first.engine.active_count() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(first.engine.active_count(), 0, "transfers stop on shutdown");
    let done_before = first
        .engine
        .items(&id)
        .iter()
        .filter(|i| i.status == ItemStatus::Done)
        .count();
    assert!(done_before < 4, "the job should still be running");
    // A new start picks the queue up and finishes it.
    let second = make();
    second.start();
    let mut finished = false;
    for _ in 0..400 {
        if let Some(j) = second.engine.summaries().into_iter().find(|j| j.id == id) {
            if j.status == JobStatus::Done {
                finished = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        finished,
        "{:?}
{:?}",
        second.engine.summaries(),
        second.engine.items(&id)
    );
    let saved = files_under(&out);
    assert_eq!(saved.len(), 4, "{saved:?}");
    assert!(saved
        .iter()
        .all(|p| !p.to_string_lossy().ends_with(".part")));
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_names_stay_inside_the_download_folder() {
    let env = env().await;
    let a = Fixture::new("../../escape.png", 100, 60);
    let b = Fixture::new("CON.txt", 100, 61);
    let c = Fixture::new("evil\u{202e}gnp.exe", 100, 62);
    let d = Fixture::new(&format!("{}.jpg", "\u{540d}".repeat(300)), 100, 63);
    let title = format!("..\\..\\{}<>:\"|?*", "\u{9577}".repeat(200));
    let raw = json!({
        "id": "206", "user": "7", "service": "patreon", "title": title,
        "file": a.api(), "attachments": [b.api(), c.api(), d.api()]
    });
    env.mount_creator(vec![raw]).await;
    for f in [&a, &b, &c, &d] {
        env.serve(f).await;
    }
    let id = env
        .core
        .engine
        .create(refs_request("206", JobOverrides::default()));
    assert_eq!(
        env.wait(&id).await.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let out = env.out();
    let saved = files_under(&out);
    assert_eq!(saved.len(), 4);
    for p in saved {
        assert!(p.starts_with(&out), "{p:?}");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.contains('\u{202e}'));
        assert!(!name.eq_ignore_ascii_case("CON.txt"));
        assert!(name.chars().count() <= 120, "{name}");
        // Linux and macOS allow 255 bytes per name.
        for part in p.strip_prefix(&out).unwrap().components() {
            assert!(part.as_os_str().len() <= 200, "{part:?}");
        }
    }
    assert!(!env.dir.path().join("escape.png").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn filters_posts_and_files_and_limits_a_scan() {
    let env = env().await;
    let a = Fixture::new("page1.png", 300, 70);
    let b = Fixture::new("source.psd", 300, 71);
    let c = Fixture::new("page2.png", 300, 72);
    let d = Fixture::new("extra.png", 300, 73);
    let e = Fixture::new("sketch.png", 300, 74);
    // Newest first, as the API lists them.
    env.mount_creator(vec![
        post("305", "Comic chapter 3", &[&a, &b]),
        post("304", "Comic chapter 2 WIP", &[&c]),
        post("303", "Comic chapter 1", &[&d]),
        post("302", "Comic chapter 0", &[&e]),
        post("301", "Sketch dump", &[&e]),
    ])
    .await;
    for f in [&a, &b, &c, &d, &e] {
        env.serve(f).await;
    }
    let filter = pawchive_downloader_lib::jobs::filter::PostFilter {
        keywords: vec!["comic".into()],
        skip_words: vec![r"/\bwip\b/".into()],
        skip_extensions: vec!["psd".into()],
        max_posts: 2,
        ..Default::default()
    };
    let id = env.core.engine.create(creator_request(JobOverrides {
        filter: Some(filter),
        ..no_text()
    }));
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!(job.post_count, 2);
    let names: Vec<String> = files_under(&env.out())
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|n| n.ends_with("page1.png")));
    assert!(names.iter().any(|n| n.ends_with("extra.png")));
}

#[tokio::test(flavor = "multi_thread")]
async fn saves_comments_announcements_and_outside_links() {
    let env = env().await;
    let a = Fixture::new("a.png", 200, 80);
    let mut with_links = post("402", "Pack", &[&a]);
    with_links["content"] = json!(
        "<p>Full set <a href=\"https://mega.nz/folder/abc#k\">here</a></p><p>Password: kitty</p>"
    );
    env.mount_creator(vec![with_links, post("401", "Quiet", &[])])
        .await;
    env.serve(&a).await;
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/post/402/comments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "1", "parent_id": null, "commenter_name": "Ann", "content": "Lovely", "published": "2026-05-02T10:00:00"},
            {"id": "2", "parent_id": "1", "commenter_name": "Bo", "content": "Agreed", "published": "2026-05-02T11:00:00"}
        ])))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/post/401/comments"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!([])))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/announcements"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"content": "New set on Friday", "added": "2026-05-01T00:00:00"}
        ])))
        .mount(&env.server)
        .await;
    let id = env.core.engine.create(creator_request(JobOverrides {
        save_comments: Some(true),
        save_announcements: Some(true),
        ..no_text()
    }));
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let items = env.core.engine.items(&id);
    let empty = items.iter().find(|i| i.id == "401:comments").unwrap();
    assert_eq!(empty.status, ItemStatus::Skipped);
    let read = |suffix: &str| {
        let file = files_under(&env.out())
            .into_iter()
            .find(|p| p.to_string_lossy().ends_with(suffix))
            .unwrap_or_else(|| panic!("no {suffix}"));
        std::fs::read_to_string(file).unwrap()
    };
    let comments = read("comments.txt");
    assert!(
        comments.contains("Ann") && comments.contains("    Agreed"),
        "{comments}"
    );
    let links = read("links.txt");
    assert!(
        links.contains("https://mega.nz/folder/abc#k") && links.contains("kitty"),
        "{links}"
    );
    assert!(read("announcements.txt").contains("New set on Friday"));
    let folder = files_under(&env.out())
        .into_iter()
        .find(|p| p.ends_with("announcements.txt"))
        .unwrap();
    assert!(folder.parent().unwrap().ends_with("Aster Vale (patreon)"));
}

#[tokio::test(flavor = "multi_thread")]
async fn searches_the_creator_list_and_keeps_it_on_disk() {
    use pawchive_downloader_lib::pawchive::directory::Sort;
    let env = env().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/creators"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "7", "name": "Aster Vale", "service": "patreon", "favorited": 40, "updated": 1794960000},
            {"id": "8", "name": "Vale Studio", "service": "fanbox", "favorited": 90, "updated": 1794000000}
        ])))
        .expect(1)
        .mount(&env.server)
        .await;
    let cancel = tokio_util::sync::CancellationToken::new();
    let dir = env
        .core
        .directory(pawchive_downloader_lib::pawchive::urls::Site::Pawchive);
    dir.ensure(&env.core.client, 1_000, false, &cancel)
        .await
        .unwrap();
    // Fresh for a day: no second request.
    dir.ensure(&env.core.client, 2_000, false, &cancel)
        .await
        .unwrap();
    let found = dir.search("vale", None, Sort::Relevance, 10);
    assert_eq!(found.total, 2);
    assert_eq!(found.creators[0].name, "Vale Studio");
    assert_eq!(found.creators[1].updated, 1_794_960_000_000);
    // A new app start reads the saved list instead of the site.
    let again =
        pawchive_downloader_lib::pawchive::directory::Directory::new(env.dir.path().join("data"));
    again
        .ensure(&env.core.client, 3_000, false, &cancel)
        .await
        .unwrap();
    assert_eq!(again.search("aster", None, Sort::Relevance, 10).total, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn holds_downloads_for_a_full_disk_and_outside_the_window() {
    use pawchive_downloader_lib::jobs::engine::Hold;
    let env = env().await;
    let a = Fixture::new("a.png", 300, 90);
    env.mount_creator(vec![post("501", "One", &[&a])]).await;
    env.serve(&a).await;
    env.core.settings.write().min_free_space_mb = u32::MAX;
    let mut held = None;
    for _ in 0..200 {
        held = env.core.engine.hold();
        if held.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(matches!(held, Some(Hold::Disk { .. })), "{held:?}");
    let id = env.core.engine.create(refs_request("501", no_text()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let job = env
        .core
        .engine
        .summaries()
        .into_iter()
        .find(|j| j.id == id)
        .unwrap();
    assert_eq!(job.stats.done, 0, "nothing starts while held");

    // A closed download window holds too.
    let now = chrono::Local::now();
    {
        let mut s = env.core.settings.write();
        s.min_free_space_mb = 0;
        s.schedule_enabled = true;
        s.schedule_start = (now + chrono::Duration::hours(2))
            .format("%H:%M")
            .to_string();
        s.schedule_end = (now + chrono::Duration::hours(3))
            .format("%H:%M")
            .to_string();
    }
    for _ in 0..200 {
        if matches!(env.core.engine.hold(), Some(Hold::Schedule { .. })) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(matches!(
        env.core.engine.hold(),
        Some(Hold::Schedule { .. })
    ));
    env.core.settings.write().schedule_enabled = false;
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    assert_eq!(env.core.engine.hold(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn runs_the_when_done_action_after_the_queue_empties() {
    use pawchive_downloader_lib::power::WhenDone;
    use std::sync::atomic::{AtomicBool, Ordering};
    let env = env().await;
    let a = Fixture::new("a.png", 300, 91);
    env.mount_creator(vec![post("502", "One", &[&a])]).await;
    env.serve(&a).await;
    let quit = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&quit);
    env.core
        .set_on_quit(Arc::new(move || flag.store(true, Ordering::SeqCst)));
    env.core.set_when_done(WhenDone::Quit);
    let id = env.core.engine.create(refs_request("502", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    for _ in 0..300 {
        if quit.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(quit.load(Ordering::SeqCst), "the app was asked to quit");
    assert_eq!(env.core.queue_status().when_done, WhenDone::Nothing);
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_with_the_when_done_action_for_downloads_queued_meanwhile() {
    use pawchive_downloader_lib::power::WhenDone;
    use std::sync::atomic::{AtomicBool, Ordering};
    let env = env().await;
    let a = Fixture::new("a.png", 300, 92);
    let b = Fixture::new("b.png", 300, 93);
    env.mount_creator(vec![post("511", "One", &[&a]), post("512", "Two", &[&b])])
        .await;
    env.serve(&a).await;
    // The second download is slow: it is still running when the countdown
    // of the first would have ended.
    Mock::given(method("GET"))
        .and(path(b.data_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(b.bytes.clone())
                .set_delay(Duration::from_millis(1200)),
        )
        .mount(&env.server)
        .await;
    let quit = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&quit);
    env.core
        .set_on_quit(Arc::new(move || flag.store(true, Ordering::SeqCst)));
    env.core.set_when_done(WhenDone::Quit);
    let first = env.core.engine.create(refs_request("511", no_text()));
    assert_eq!(env.wait(&first).await.status, JobStatus::Done);
    // The countdown runs: another download is queued, as the watchlist or
    // the browser would.
    for _ in 0..100 {
        if env.core.queue_status().action_at.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(
        env.core.queue_status().action_at.is_some(),
        "countdown started"
    );
    let second = env.core.engine.create(refs_request("512", no_text()));
    // Long past the countdown, the app is still running and downloading.
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(
        !quit.load(Ordering::SeqCst),
        "quit in the middle of a download"
    );
    assert_eq!(
        env.core.queue_status().when_done,
        WhenDone::Quit,
        "still chosen"
    );
    // Once that one is done too, the action runs.
    assert_eq!(env.wait(&second).await.status, JobStatus::Done);
    for _ in 0..300 {
        if quit.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        quit.load(Ordering::SeqCst),
        "the app was asked to quit at the end"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn finds_and_restores_deleted_files() {
    use pawchive_downloader_lib::library;
    let env = env().await;
    let a = Fixture::new("keep.png", 300, 100);
    let b = Fixture::new("lost.png", 300, 101);
    env.mount_creator(vec![post("601", "Set", &[&a, &b])]).await;
    env.serve(&a).await;
    env.serve(&b).await;
    let id = env.core.engine.create(refs_request("601", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    let lost = files_under(&env.out())
        .into_iter()
        .find(|p| p.to_string_lossy().ends_with("lost.png"))
        .unwrap();
    std::fs::remove_file(&lost).unwrap();
    let report = library::check(&env.core.store.list_known_files());
    assert_eq!((report.checked, report.missing_files), (2, 1));
    assert_eq!(report.posts[0].post, "patreon:7:601");
    library::forget(&env.core.store, &report.posts).unwrap();
    let again = env.core.engine.create(refs_request("601", no_text()));
    let job = env.wait(&again).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!(
        (job.stats.done, job.stats.skipped),
        (1, 1),
        "only the lost file again"
    );
    assert!(lost.exists());
    assert_eq!(
        library::check(&env.core.store.list_known_files()).missing_files,
        0
    );
}

/// Deleting downloaded files used to leave them "downloaded" for good: the
/// library remembered them and skipped them until it was cleared by hand.
#[tokio::test(flavor = "multi_thread")]
async fn deleted_files_download_again_by_themselves() {
    let env = env().await;
    let a = Fixture::new("kept.png", 300, 110);
    let b = Fixture::new("gone.png", 300, 111);
    env.mount_creator(vec![post("611", "Pair", &[&a, &b])])
        .await;
    env.serve(&a).await;
    env.serve(&b).await;
    let id = env.core.engine.create(refs_request("611", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    let gone = files_under(&env.out())
        .into_iter()
        .find(|p| p.to_string_lossy().ends_with("gone.png"))
        .unwrap();
    std::fs::remove_file(&gone).unwrap();

    // No repair by hand: the missing file is fetched again, the other kept.
    let again = env.core.engine.create(refs_request("611", no_text()));
    let job = env.wait(&again).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!(
        (job.stats.done, job.stats.skipped, job.stats.already),
        (1, 1, 1)
    );
    assert_eq!(std::fs::read(&gone).unwrap(), b.bytes);

    // All there: nothing is fetched and both count as already downloaded.
    let third = env.core.engine.create(refs_request("611", no_text()));
    let job = env.wait(&third).await;
    assert_eq!((job.stats.done, job.stats.already), (0, 2));

    // Download again on request replaces them instead of adding copies.
    std::fs::write(&gone, b"damaged").unwrap();
    env.core.engine.act(&third, JobAction::Redownload);
    let job = env.wait(&third).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!((job.stats.done, job.stats.already), (2, 0));
    assert_eq!(std::fs::read(&gone).unwrap(), b.bytes);
    let pngs = files_under(&env.out())
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .count();
    assert_eq!(pngs, 2, "replaced, not numbered");
}

/// Skip is the default for a name that is already taken: a file on disk the
/// library forgot is not saved a second time as "name (1)".
#[tokio::test(flavor = "multi_thread")]
async fn a_file_already_in_the_folder_is_skipped_not_copied() {
    let env = env().await;
    let a = Fixture::new("here.png", 300, 120);
    env.mount_creator(vec![post("621", "Here", &[&a])]).await;
    env.serve(&a).await;
    let id = env.core.engine.create(refs_request("621", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    env.core.store.forget_known().unwrap();
    let again = env.core.engine.create(refs_request("621", no_text()));
    let job = env.wait(&again).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!((job.stats.done, job.stats.already), (0, 1));
    assert_eq!(files_under(&env.out()).len(), 1);
    // It is the same file (same content), so the library knows it again and
    // the Library page shows it.
    let files = env.core.store.list_known_files_with_time();
    let g = pawchive_downloader_lib::gallery::build(&files, &[], &[], &[], |p| {
        std::fs::metadata(p).ok().map(|m| m.len())
    });
    assert_eq!(g.images, 1, "a file already on disk shows in the Library");
    assert!(!env
        .core
        .store
        .known_hashes(std::slice::from_ref(&a.hash))
        .is_empty());
}

/// A different file under the same name is skipped too, but never taken for
/// the one the post has.
#[tokio::test(flavor = "multi_thread")]
async fn a_different_file_with_the_same_name_is_not_recorded() {
    let env = env().await;
    let a = Fixture::new("same.png", 300, 125);
    env.mount_creator(vec![post("622", "Same", &[&a])]).await;
    env.serve(&a).await;
    let id = env.core.engine.create(refs_request("622", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    let saved = files_under(&env.out()).pop().unwrap();
    std::fs::write(&saved, b"something else entirely").unwrap();
    env.core.store.forget_known().unwrap();
    let again = env.core.engine.create(refs_request("622", no_text()));
    let job = env.wait(&again).await;
    assert_eq!((job.stats.done, job.stats.skipped), (0, 1));
    assert!(env
        .core
        .store
        .known_hashes(std::slice::from_ref(&a.hash))
        .is_empty());
}

/// Files in the download folder that the library has no record of (another
/// install, a cleared history...) still show in the Library, under the right
/// post and creator, read from the folder names.
#[tokio::test(flavor = "multi_thread")]
async fn the_library_shows_files_found_in_the_download_folder() {
    use pawchive_downloader_lib::gallery;
    let env = env().await;
    let a = Fixture::new("found.png", 300, 140);
    let b = Fixture::new("also.png", 300, 141);
    env.mount_creator(vec![post("641", "Found Set", &[&a, &b])])
        .await;
    env.serve(&a).await;
    env.serve(&b).await;
    let id = env.core.engine.create(refs_request("641", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    // Nothing recorded and no history: as on a fresh install.
    env.core.store.forget_known().unwrap();
    env.core.store.clear_history(true).unwrap();
    let found = gallery::scan(&gallery::roots(vec![env.out()]));
    assert_eq!(found.len(), 2);
    let known = vec![(
        "patreon".to_string(),
        "7".to_string(),
        "Aster Vale".to_string(),
    )];
    let g = gallery::build(&[], &[], &known, &found, |_| None);
    assert_eq!((g.images, g.posts.len(), g.found.len()), (2, 1, 2));
    let p = &g.posts[0];
    assert_eq!(p.title, "Found Set");
    assert_eq!(
        (
            p.service.as_str(),
            p.creator_id.as_str(),
            p.post_id.as_str()
        ),
        ("patreon", "7", "641")
    );
    assert_eq!(p.creator_name, "Aster Vale");
    assert_eq!(p.key, "patreon:7:641");
    // Without anything known about the creator it still groups, by folder.
    let g = gallery::build(&[], &[], &[], &found, |_| None);
    assert_eq!(g.posts[0].creator_name, "Aster Vale");
    assert_eq!(g.posts[0].creator_id, "");
    assert_eq!(g.creators.len(), 1);
}

/// What the Library shows comes straight from what was downloaded.
#[tokio::test(flavor = "multi_thread")]
async fn downloaded_images_and_videos_appear_in_the_library() {
    use pawchive_downloader_lib::gallery::{self, MediaKind};
    let env = env().await;
    let pic = Fixture::new("page.png", 400, 130);
    let clip = Fixture::new("clip.mp4", 900, 131);
    let doc = Fixture::new("notes.pdf", 300, 132);
    env.mount_creator(vec![post("631", "Ink Set", &[&pic, &clip, &doc])])
        .await;
    for f in [&pic, &clip, &doc] {
        env.serve(f).await;
    }
    let id = env.core.engine.create(refs_request("631", no_text()));
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    let files = env.core.store.list_known_files_with_time();
    let history = env.core.store.list_history();
    let g = gallery::build(&files, &history, &[], &[], |p| {
        std::fs::metadata(p).ok().map(|m| m.len())
    });
    assert_eq!((g.images, g.videos), (1, 1), "the PDF is not media");
    assert_eq!(g.posts.len(), 1);
    assert_eq!(g.posts[0].title, "Ink Set");
    assert_eq!(g.posts[0].creator_name, "Aster Vale");
    let video = g.posts[0]
        .files
        .iter()
        .find(|f| f.kind == MediaKind::Video)
        .unwrap();
    // The protocol finds the file by its hash and hands out pieces of it.
    let path = env.core.store.path_of(&video.hash).unwrap();
    let part = gallery::serve_file(std::path::Path::new(&path), Some("bytes=0-99"));
    assert_eq!(part.status, 206);
    assert_eq!(part.body, clip.bytes[..100]);
}

#[tokio::test(flavor = "multi_thread")]
async fn watchlist_downloads_can_filter_posts() {
    let env = env().await;
    let a = Fixture::new("a.png", 300, 102);
    let b = Fixture::new("b.png", 300, 103);
    env.mount_creator(vec![
        post("701", "Final art", &[&a]),
        post("702", "Rough WIP", &[&b]),
    ])
    .await;
    env.serve(&a).await;
    env.serve(&b).await;
    let filter = pawchive_downloader_lib::jobs::filter::PostFilter {
        skip_words: vec!["wip".into()],
        ..Default::default()
    };
    let id = env.core.engine.create(JobRequest::Refs {
        title: None,
        creator: None,
        refs: ["701", "702"]
            .iter()
            .map(|p| PostRef {
                service: "patreon".into(),
                creator_id: "7".into(),
                post_id: (*p).into(),
            })
            .collect(),
        options: JobOverrides {
            filter: Some(filter),
            apply_post_filter: Some(true),
            ..no_text()
        },
    });
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Done);
    assert_eq!(job.post_count, 1);
    assert_eq!(files_under(&env.out()).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_down_media_server_falls_back_to_the_thumbnail_at_once() {
    use pawchive_downloader_lib::jobs::model::SelectedPost;
    use pawchive_downloader_lib::pawchive::types::{FileCategory, FileRole, Post, PostFile};
    let env = env().await;
    // The site answers; its media server (port 1) refuses every connection.
    let dead = "https://127.0.0.1:1";
    env.core.client.note_site_ok(dead);
    Mock::given(method("GET"))
        .and(path("/thumb.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"thumbnail".to_vec()))
        .mount(&env.server)
        .await;
    let file = |i: u32| PostFile {
        index: i,
        role: FileRole::Attachment,
        name: format!("full{i}.png"),
        ext: "png".into(),
        hash: None,
        path: format!("/x/{i}.png"),
        url: Some(format!("{dead}/data/x/{i}.png")),
        thumbnail_url: Some(format!("{}/thumb.png", env.server.uri())),
        preview_only: false,
        category: FileCategory::Image,
    };
    let post = Post {
        id: "801".into(),
        service: "patreon@kemono".into(),
        creator_id: "7".into(),
        title: "Down".into(),
        content_html: String::new(),
        published: None,
        added: None,
        edited: None,
        tags: vec![],
        files: vec![file(1), file(2)],
        url: "https://kemono.cr/patreon/user/7/post/801".into(),
        next_id: None,
        prev_id: None,
        incomplete: false,
        links: vec![],
        passwords: vec![],
    };
    env.core.settings.write().thumbnail_fallback = true;
    let started = std::time::Instant::now();
    let id = env.core.engine.create(JobRequest::Posts {
        title: None,
        creator: None,
        posts: vec![SelectedPost {
            post,
            file_indexes: None,
        }],
        options: no_text(),
    });
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "no waiting for the network"
    );
    let items = env.core.engine.items(&id);
    assert!(items.iter().all(|i| i.fallback), "{items:?}");
    assert_eq!(env.core.queue_status().down_sites, ["127.0.0.1:1"]);
    let saved = files_under(&env.out());
    assert_eq!(saved.len(), 2);
    assert!(saved
        .iter()
        .all(|p| p.to_string_lossy().ends_with("_preview.png")));
    // The folder template names the site.
    assert!(saved[0].to_string_lossy().contains("Kemono"));
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_files_are_tried_again_later() {
    let env = env().await;
    let a = Fixture::new("late.png", 300, 110);
    env.mount_creator(vec![post("901", "Late", &[&a])]).await;
    // The file fails until the server is fixed.
    Mock::given(method("GET"))
        .and(path(a.data_path()))
        .respond_with(ResponseTemplate::new(404))
        .up_to_n_times(2)
        .with_priority(1)
        .mount(&env.server)
        .await;
    env.serve(&a).await;
    env.core.settings.write().auto_retry_minutes = 0;
    let id = env.core.engine.create(refs_request("901", no_text()));
    let job = env.wait(&id).await;
    assert_eq!(job.stats.failed, 1);
    // Automatic retries come back once the wait is over (milliseconds here).
    env.core.settings.write().auto_retry_minutes = 15;
    let mut done = false;
    for _ in 0..400 {
        let j = env
            .core
            .engine
            .summaries()
            .into_iter()
            .find(|j| j.id == id)
            .unwrap();
        if j.status == JobStatus::Done && j.stats.done == 1 {
            done = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(done, "{:?}", env.core.engine.items(&id));
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_outside_links_and_unpacks_them_with_the_post_password() {
    use pawchive_downloader_lib::jobs::model::SelectedPost;
    use pawchive_downloader_lib::pawchive::types::Post;
    use std::io::Write;
    let env = env().await;
    // A password-protected archive on an outside host.
    let mut zip_bytes = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_bytes));
        let opts = zip::write::SimpleFileOptions::default()
            .with_aes_encryption(zip::AesMode::Aes256, "kitty");
        w.start_file("art/page.txt", opts).unwrap();
        w.write_all(b"full resolution").unwrap();
        w.finish().unwrap();
    }
    Mock::given(method("GET"))
        .and(path("/share/pack.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(zip_bytes.clone(), "application/zip"))
        .mount(&env.server)
        .await;
    {
        let mut s = env.core.settings.write();
        s.download_outside_links = true;
        s.extract_archives = "delete".into();
    }
    let post = Post {
        id: "951".into(),
        service: "patreon".into(),
        creator_id: "7".into(),
        title: "Pack".into(),
        content_html: String::new(),
        published: None,
        added: None,
        edited: None,
        tags: vec![],
        files: vec![],
        url: "https://pawchive.pw/patreon/user/7/post/951".into(),
        next_id: None,
        prev_id: None,
        incomplete: false,
        links: vec![format!("{}/share/pack.zip", env.server.uri())],
        passwords: vec!["wrong".into(), "kitty".into()],
    };
    let id = env.core.engine.create(JobRequest::Posts {
        title: None,
        creator: None,
        posts: vec![SelectedPost {
            post,
            file_indexes: None,
        }],
        options: no_text(),
    });
    let job = env.wait(&id).await;
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let saved = files_under(&env.out());
    let page = saved
        .iter()
        .find(|p| p.ends_with("page.txt"))
        .unwrap_or_else(|| panic!("{saved:?}"));
    assert_eq!(std::fs::read(page).unwrap(), b"full resolution");
    assert!(page.to_string_lossy().contains("Links"));
    assert!(
        saved.iter().all(|p| !p.to_string_lossy().ends_with(".zip")),
        "the ZIP is removed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paired_browser_extension_can_queue_downloads() {
    let env = env().await;
    let a = Fixture::new("from-browser.png", 300, 120);
    env.mount_creator(vec![post("991", "Sent", &[&a])]).await;
    env.serve(&a).await;
    env.core.settings.write().bridge_enabled = true;
    let mut port = None;
    for _ in 0..200 {
        port = env.core.bridge.status(&env.core).port;
        if port.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let base = format!("http://127.0.0.1:{}", port.expect("the bridge listens"));
    let http = reqwest::Client::new();
    let ext = "chrome-extension://abcdefghijklmnop";

    // A web page may not use it.
    let evil = http
        .get(format!("{base}/v1/hello"))
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(evil.status(), 403);
    let hello: Value = http
        .get(format!("{base}/v1/hello"))
        .header("Origin", ext)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(hello["paired"], false);

    // Pairing needs the code shown in the app, once.
    let wrong = http
        .post(format!("{base}/v1/pair"))
        .header("Origin", ext)
        .json(&json!({"code": "000000x", "name": "Test"}))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 401);
    let (code, _) = env.core.bridge.start_pairing();
    let token = http
        .post(format!("{base}/v1/pair"))
        .header("Origin", ext)
        .json(&json!({"code": code, "name": "Chrome"}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let again = http
        .post(format!("{base}/v1/pair"))
        .header("Origin", ext)
        .json(&json!({"code": code}))
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 401, "a code works once");

    // Without the token nothing is queued; with it the job runs.
    let request = json!({"kind": "refs", "refs": [{"service": "patreon", "creatorId": "7", "postId": "991"}]});
    let anonymous = http
        .post(format!("{base}/v1/jobs"))
        .header("Origin", ext)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let created: Value = http
        .post(format!("{base}/v1/jobs"))
        .header("Origin", ext)
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = created["jobId"].as_str().unwrap().to_string();
    assert_eq!(env.wait(&id).await.status, JobStatus::Done);
    let jobs: Value = http
        .get(format!("{base}/v1/jobs"))
        .header("Origin", ext)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(jobs[0]["id"], id);
    let status = env.core.bridge.status(&env.core);
    assert_eq!(status.pairings.len(), 1);
    assert_eq!(status.pairings[0].name, "Chrome");
    assert!(
        status.pairings[0].last_used_at.is_some(),
        "the app sees when the browser last checked in"
    );

    // A code can be taken away before it runs out.
    env.core.bridge.start_pairing();
    env.core.bridge.cancel_pairing();
    assert_eq!(env.core.bridge.status(&env.core).code, None);

    // Unpairing in the extension removes the pairing in the app as well.
    let anonymous = http
        .post(format!("{base}/v1/unpair"))
        .header("Origin", ext)
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let unpaired = http
        .post(format!("{base}/v1/unpair"))
        .header("Origin", ext)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(unpaired.status(), 200);
    assert!(env.core.bridge.status(&env.core).pairings.is_empty());
    let after = http
        .post(format!("{base}/v1/jobs"))
        .header("Origin", ext)
        .bearer_auth(&token)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status(), 401, "the old token no longer works");
}

/// Issue 27, end to end through the engine against the real Mega: the
/// shared folder's file from the report (5.88 MB, named by its handle and
/// still encrypted in 2.1.1) is saved under its real name, decrypted and
/// checked. Run by hand: cargo test --test engine live_ -- --ignored
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_downloads_a_mega_file_from_a_shared_folder() {
    use pawchive_downloader_lib::jobs::model::SelectedPost;
    use pawchive_downloader_lib::pawchive::links::file_host_links;
    use pawchive_downloader_lib::pawchive::types::Post;
    let env = env().await;
    env.core.settings.write().download_outside_links = true;
    // As the post writes it; the link points at the one file of the folder.
    let html = r#"<p><a href="https://mega.nz/folder/KotgSDaY#9ELgROMHalKV81hwrtjixg/file/CxclUJwQ">mega</a></p>"#;
    let post = Post {
        id: "173259465".into(),
        service: "patreon".into(),
        creator_id: "11521197".into(),
        title: "Issue 27".into(),
        content_html: html.into(),
        published: None,
        added: None,
        edited: None,
        tags: vec![],
        files: vec![],
        url: "https://pawchive.pw/patreon/user/11521197/post/173259465".into(),
        next_id: None,
        prev_id: None,
        incomplete: false,
        links: file_host_links(html),
        passwords: vec![],
    };
    let id = env.core.engine.create(JobRequest::Posts {
        title: None,
        creator: None,
        posts: vec![SelectedPost {
            post,
            file_indexes: None,
        }],
        options: no_text(),
    });
    let mut job = None;
    for _ in 0..1200 {
        let j = env
            .core
            .engine
            .summaries()
            .into_iter()
            .find(|j| j.id == id)
            .unwrap();
        if j.status.finished() {
            job = Some(j);
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let job = job.expect("finished within five minutes");
    assert_eq!(
        job.status,
        JobStatus::Done,
        "{:?}",
        env.core.engine.items(&id)
    );
    let saved = files_under(&env.out());
    println!("{saved:#?}");
    let png = saved
        .iter()
        .find(|p| p.to_string_lossy().ends_with(".png"))
        .unwrap_or_else(|| panic!("{saved:?}"));
    assert!(png.to_string_lossy().contains("仆人服装设计"));
    let bytes = std::fs::read(png).unwrap();
    assert_eq!(bytes.len(), 6_167_985);
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    // Nothing left behind: no encrypted part, no half-decrypted file.
    assert!(saved
        .iter()
        .all(|p| !p.to_string_lossy().ends_with(".part")));
    // To look at the picture: KEEP_MEGA_FILE=<path>.
    if let Ok(keep) = std::env::var("KEEP_MEGA_FILE") {
        std::fs::copy(png, keep).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_post_listed_twice_or_a_broken_entry_does_not_break_a_creator() {
    let env = env().await;
    let a = Fixture::new("a.png", 700, 61);
    let b = Fixture::new("b.png", 800, 62);
    let one = post("301", "One", &[&a]);
    let two = post("302", "Two", &[&b]);
    env.mount_creator(vec![one.clone(), two.clone()]).await;
    // The listing itself repeats a post and carries junk.
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/posts"))
        .and(query_param("o", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            one,
            { "junk": true },
            two,
            one,
            { "id": "../../x", "user": "7", "service": "patreon" },
        ])))
        .with_priority(1)
        .mount(&env.server)
        .await;
    env.serve(&a).await;
    env.serve(&b).await;
    let id = env.core.engine.create(creator_request(no_text()));
    let job = env.wait(&id).await;
    assert_eq!(job.status, JobStatus::Done, "{job:?}");
    let saved = files_under(&env.out());
    assert_eq!(saved.len(), 2, "{saved:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_download_asked_for_at_once_from_many_places_is_queued_once() {
    let env = env().await;
    let a = Fixture::new("a.png", 500, 63);
    env.mount_creator(vec![post("303", "Race", &[&a])]).await;
    // A slow file keeps the first job running while the others arrive, so a
    // thread that starts late can't find it already finished and queue a new one.
    Mock::given(method("GET"))
        .and(path(a.data_path()))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(1500))
                .set_body_bytes(a.bytes.clone()),
        )
        .mount(&env.server)
        .await;
    let start = Arc::new(std::sync::Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let engine = Arc::clone(&env.core.engine);
            let start = Arc::clone(&start);
            std::thread::spawn(move || {
                start.wait();
                engine.create_checked(creator_request(no_text()))
            })
        })
        .collect();
    let results: Vec<(String, bool)> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(
        results.iter().filter(|(_, dup)| !dup).count(),
        1,
        "{results:?}"
    );
    assert!(results.iter().all(|(id, _)| id == &results[0].0));
    env.wait(&results[0].0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn organizes_files_from_another_downloader_and_undoes_it() {
    use pawchive_downloader_lib::organize::{CreatorRef, Organizer, Phase};
    let env = env().await;
    let a = Fixture::new("forest.png", 900, 71);
    let b = Fixture::new("sea.png", 950, 72);
    env.mount_creator(vec![
        post("401", "Forest", &[&a]),
        post("402", "Sea", &[&b]),
    ])
    .await;
    // KemonoDownloader's layout, with a description next to the image.
    let old = env.dir.path().join("old/7_Aster Vale");
    for (folder, f) in [("401_Forest", &a), ("402_Sea", &b)] {
        std::fs::create_dir_all(old.join(folder)).unwrap();
        std::fs::write(old.join(folder).join(format!("1_{}", f.name)), &f.bytes).unwrap();
    }
    std::fs::write(old.join("401_Forest/description.txt"), "hi").unwrap();
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    let core = &env.core;
    let wait = |phase: Phase| async move {
        for _ in 0..400 {
            let s = core.organizer.status(&core.data_dir);
            if s.phase == phase {
                return s;
            }
            assert!(
                !matches!(s.phase, Phase::Failed | Phase::Cancelled),
                "{s:?}"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!(
            "never {phase:?}: {:?}",
            core.organizer.status(&core.data_dir)
        );
    };

    let creators = vec![CreatorRef {
        service: "patreon".into(),
        id: "7".into(),
        name: String::new(),
    }];
    tokio::spawn(Organizer::start_scan(core, source.clone(), creators.clone()).unwrap());
    // A second scan while one runs is refused.
    assert!(Organizer::start_scan(core, source.clone(), creators.clone()).is_err());
    wait(Phase::Ready).await;
    let preview = core.organizer.preview().unwrap();
    assert_eq!(preview.moves.len(), 3, "{preview:#?}");
    assert_eq!(preview.unknown, 0);
    assert!(preview
        .moves
        .iter()
        .any(|m| m.companion && m.to.ends_with("description.txt")));

    tokio::spawn(Organizer::start_apply(core).unwrap());
    let done = wait(Phase::Done).await;
    assert_eq!(done.report.as_ref().unwrap().moved, 3);
    let moved = files_under(&env.out());
    assert_eq!(moved.len(), 3, "{moved:?}");
    assert!(moved.iter().any(|p| p.ends_with("01_forest.png")));
    // The old folders are gone, and the app knows the files now.
    assert!(!old.exists());
    assert!(core
        .store
        .path_of(&a.hash)
        .unwrap()
        .ends_with("01_forest.png"));
    assert_eq!(done.undo.as_ref().unwrap().files, 3);
    let posts = vec!["patreon:7:401".to_string(), "patreon:7:402".to_string()];
    assert_eq!(core.store.known_posts(&posts).len(), 2);

    // A second look finds everything in place.
    tokio::spawn(Organizer::start_scan(core, None, creators.clone()).unwrap());
    wait(Phase::Ready).await;
    let again = core.organizer.preview().unwrap();
    assert!(again.moves.is_empty(), "{again:#?}");
    assert_eq!(again.in_place, 2);

    tokio::spawn(Organizer::start_undo(core).unwrap());
    let undone = wait(Phase::Done).await;
    let report = undone.report.as_ref().unwrap();
    assert_eq!(report.moved, 3);
    assert!(report.undo && report.failed.is_empty());
    assert!(old.join("401_Forest/1_forest.png").exists());
    assert!(old.join("401_Forest/description.txt").exists());
    assert!(files_under(&env.out()).is_empty());
    assert!(undone.undo.is_none());
    // The app's records are as they were: it never had these files.
    assert_eq!(core.store.path_of(&a.hash), None);
    assert!(core.store.known_posts(&posts).is_empty());
}

/// Waits for the organizer to reach a phase.
async fn organizer_at(
    core: &pawchive_downloader_lib::core::Core,
    phase: pawchive_downloader_lib::organize::Phase,
) -> pawchive_downloader_lib::organize::Status {
    use pawchive_downloader_lib::organize::Phase;
    for _ in 0..400 {
        let s = core.organizer.status(&core.data_dir);
        if s.phase == phase {
            return s;
        }
        assert!(
            !matches!(s.phase, Phase::Failed | Phase::Cancelled),
            "{s:?}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!(
        "never {phase:?}: {:?}",
        core.organizer.status(&core.data_dir)
    );
}

/// Two posts' files in KemonoDownloader's layout under `old/`.
async fn old_layout(env: &Env) -> (Fixture, Fixture, PathBuf) {
    let a = Fixture::new("forest.png", 900, 71);
    let b = Fixture::new("sea.png", 950, 72);
    env.mount_creator(vec![
        post("401", "Forest", &[&a]),
        post("402", "Sea", &[&b]),
    ])
    .await;
    let old = env.dir.path().join("old/7_Aster Vale");
    for (folder, f) in [("401_Forest", &a), ("402_Sea", &b)] {
        std::fs::create_dir_all(old.join(folder)).unwrap();
        std::fs::write(old.join(folder).join(format!("1_{}", f.name)), &f.bytes).unwrap();
    }
    (a, b, old)
}

fn aster() -> Vec<pawchive_downloader_lib::organize::CreatorRef> {
    vec![pawchive_downloader_lib::organize::CreatorRef {
        service: "patreon".into(),
        id: "7".into(),
        name: String::new(),
    }]
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_leaves_changed_files_and_can_be_tried_again() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, _b, old) = old_layout(&env).await;
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    let moved = files_under(&env.out());
    let forest = moved.iter().find(|p| p.ends_with("01_forest.png")).unwrap();
    // Changed since: undo leaves it alone.
    std::fs::write(forest, b"edited").unwrap();
    // Something else is in the sea file's old place now.
    let sea_was = old.join("402_Sea/1_sea.png");
    std::fs::create_dir_all(sea_was.parent().unwrap()).unwrap();
    std::fs::write(&sea_was, b"new file").unwrap();

    tokio::spawn(Organizer::start_undo(core).unwrap());
    let first = organizer_at(core, Phase::Done).await;
    let report = first.report.unwrap();
    assert_eq!(report.moved, 0, "{report:?}");
    assert_eq!(report.failed.len(), 2);
    assert_eq!(std::fs::read(forest).unwrap(), b"edited");
    assert_eq!(std::fs::read(&sea_was).unwrap(), b"new file");
    // The sea file can still go back; the edited one is given up.
    assert_eq!(first.undo.unwrap().files, 1);

    std::fs::remove_file(&sea_was).unwrap();
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let second = organizer_at(core, Phase::Done).await;
    assert_eq!(second.report.unwrap().moved, 1);
    assert!(sea_was.exists());
    assert!(second.undo.is_none());
    assert!(Organizer::start_undo(core).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_made_before_the_names_changed_is_not_carried_out() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, _b, old) = old_layout(&env).await;
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    core.settings.write().file_template = "{filename}".into();
    assert_eq!(
        Organizer::start_apply(core).err().as_deref(),
        Some("stale-plan")
    );
    assert_eq!(core.organizer.status(&core.data_dir).phase, Phase::Idle);
    assert!(core.organizer.preview().is_none());
    assert!(old.join("401_Forest/1_forest.png").exists());
    assert!(files_under(&env.out()).is_empty());
    // Dropping a plan by hand works the same way.
    tokio::spawn(
        Organizer::start_scan(
            core,
            Some(env.dir.path().join("old").to_string_lossy().into_owned()),
            aster(),
        )
        .unwrap(),
    );
    organizer_at(core, Phase::Ready).await;
    core.organizer.cancel();
    assert!(core.organizer.preview().is_none());
    assert_eq!(
        Organizer::start_apply(core).err().as_deref(),
        Some("no-plan")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn names_holding_the_day_keep_each_files_own_day() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, _b, old) = old_layout(&env).await;
    core_template(&env.core, "{date}_{filename}");
    // Saved on 1 March 2024 (noon UTC, so that day or the next anywhere).
    let saved = std::time::UNIX_EPOCH + Duration::from_secs(1_709_294_400);
    for f in ["401_Forest/1_forest.png", "402_Sea/1_sea.png"] {
        std::fs::File::options()
            .write(true)
            .open(old.join(f))
            .unwrap()
            .set_modified(saved)
            .unwrap();
    }
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    let moved = files_under(&env.out());
    assert_eq!(moved.len(), 2);
    for p in &moved {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("2024-03-0"), "{name}");
    }
    // A copy saved another day is a copy of a file in its place, not one
    // for that day's folder.
    let copy = env.dir.path().join("old/copies/forest.png");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(
        moved
            .iter()
            .find(|p| p.to_string_lossy().ends_with("forest.png"))
            .unwrap(),
        &copy,
    )
    .unwrap();
    std::fs::File::options()
        .write(true)
        .open(&copy)
        .unwrap()
        .set_modified(saved + Duration::from_secs(9 * 86_400))
        .unwrap();
    tokio::spawn(
        Organizer::start_scan(
            core,
            Some(env.dir.path().join("old").to_string_lossy().into_owned()),
            aster(),
        )
        .unwrap(),
    );
    organizer_at(core, Phase::Ready).await;
    let copies = core.organizer.preview().unwrap();
    assert!(copies.moves.is_empty(), "{copies:#?}");
    std::fs::remove_file(&copy).unwrap();
    // The next day's look leaves them where they are.
    tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let again = core.organizer.preview().unwrap();
    assert!(again.moves.is_empty(), "{again:#?}");
    assert_eq!(again.in_place, 2);
    // A name holding another day (the download began days before the
    // file was saved) is the file's place too.
    for p in &moved {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let other = format!("2023-12-31{}", &name["2024-03-01".len()..]);
        std::fs::rename(p, p.with_file_name(other)).unwrap();
    }
    tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let shifted = core.organizer.preview().unwrap();
    assert!(shifted.moves.is_empty(), "{shifted:#?}");
    assert_eq!(shifted.in_place, 2);
    // Another name is not.
    let first = files_under(&env.out())[0].clone();
    std::fs::rename(&first, first.with_file_name("2023-12-31_moved.png")).unwrap();
    tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let renamed = core.organizer.preview().unwrap();
    assert_eq!(renamed.moves.len(), 1, "{renamed:#?}");
    assert!(renamed.moves[0].to.contains("2024-03-0"), "{renamed:#?}");
}

fn core_template(core: &pawchive_downloader_lib::core::Core, template: &str) {
    core.settings.write().file_template = template.into();
}

#[tokio::test(flavor = "multi_thread")]
async fn finds_the_creators_of_folders_by_their_names() {
    use pawchive_downloader_lib::organize::Organizer;
    let env = env().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/creators"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "7", "name": "Aster Vale", "service": "patreon", "favorited": 40, "updated": 1794960000},
            {"id": "8", "name": "Moss and Marrow", "service": "fanbox", "favorited": 90, "updated": 1794000000}
        ])))
        .mount(&env.server)
        .await;
    let root = env.dir.path().join("old");
    for rel in [
        "7_Aster Vale/401_Forest/1_a.png",
        "7_Aster Vale/402_Sea/1_b.png",
        "Pawchive/Moss and Marrow (fanbox)/2026-01-01 Hi [5]/01_c.png",
        "999_Nobody/1_x/d.png",
        "loose.txt",
    ] {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
    }
    let found = Organizer::find(&env.core, Some(root.to_string_lossy().into_owned()))
        .await
        .unwrap();
    assert_eq!(found.files, 5);
    let creators: Vec<(String, String, String, u32)> = found
        .creators
        .iter()
        .map(|c| (c.service.clone(), c.id.clone(), c.name.clone(), c.files))
        .collect();
    assert_eq!(
        creators,
        vec![
            ("patreon".into(), "7".into(), "Aster Vale".into(), 2),
            ("fanbox".into(), "8".into(), "Moss and Marrow".into(), 1),
        ]
    );
    assert_eq!(found.unmatched, vec!["999_Nobody".to_string()]);
}

/// Organizes the old layout once and returns where the forest and sea files
/// went.
async fn organized(env: &Env) -> (PathBuf, PathBuf) {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    let done = organizer_at(core, Phase::Done).await;
    assert_eq!(done.report.unwrap().moved, 2);
    let moved = files_under(&env.out());
    let at = |name: &str| moved.iter().find(|p| p.ends_with(name)).unwrap().clone();
    (at("01_forest.png"), at("01_sea.png"))
}

/// Swaps two files' contents by renaming them.
fn trade(a: &Path, b: &Path) {
    let aside = a.with_extension("trading");
    std::fs::rename(a, &aside).unwrap();
    std::fs::rename(b, a).unwrap();
    std::fs::rename(&aside, b).unwrap();
}

fn names_under(dir: &Path) -> Vec<String> {
    files_under(dir)
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

/// Organizes the traded files back into their places.
async fn untrade(env: &Env, forest: &Path, sea: &Path) {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let core = &env.core;
    trade(forest, sea);
    tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let preview = core.organizer.preview().unwrap();
    assert_eq!(preview.moves.len(), 2, "{preview:#?}");
    tokio::spawn(Organizer::start_apply(core).unwrap());
    let done = organizer_at(core, Phase::Done).await;
    let report = done.report.unwrap();
    assert_eq!(report.moved, 2, "{report:?}");
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(
        files_under(&env.out()).len(),
        2,
        "{:?}",
        names_under(&env.out())
    );
    assert_eq!(done.undo.unwrap().files, 2);
}

/// Where the last run stepped a file aside.
fn step_aside(core: &pawchive_downloader_lib::core::Core) -> PathBuf {
    let dir = core.data_dir.join("organize");
    let log = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .max()
        .unwrap();
    std::fs::read_to_string(log)
        .unwrap()
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["hop"] == true && v["back"] != true)
        .map(|v| PathBuf::from(v["to"].as_str().unwrap()))
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn files_trading_places_are_swapped_and_undone_after_a_failed_try() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (a, b, _old) = old_layout(&env).await;
    let core = &env.core;
    let (forest, sea) = organized(&env).await;
    untrade(&env, &forest, &sea).await;
    assert_eq!(std::fs::read(&forest).unwrap(), a.bytes);
    assert_eq!(std::fs::read(&sea).unwrap(), b.bytes);

    // Something has the name a file stepped aside to: nothing moves, and
    // nothing is left half way.
    let aside = step_aside(core);
    std::fs::write(&aside, b"in the way").unwrap();
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let first = organizer_at(core, Phase::Done).await;
    let report = first.report.unwrap();
    assert_eq!(report.moved, 0, "{report:?}");
    assert_eq!(report.failed.len(), 2, "{report:?}");
    assert_eq!(std::fs::read(&forest).unwrap(), a.bytes);
    assert_eq!(std::fs::read(&sea).unwrap(), b.bytes);
    assert_eq!(first.undo.unwrap().files, 2);

    // Once it is free, the whole run goes back, step aside included.
    std::fs::remove_file(&aside).unwrap();
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let second = organizer_at(core, Phase::Done).await;
    let report = second.report.unwrap();
    assert_eq!(report.moved, 2, "{report:?}");
    assert!(report.failed.is_empty(), "{report:?}");
    assert_eq!(std::fs::read(&forest).unwrap(), b.bytes);
    assert_eq!(std::fs::read(&sea).unwrap(), a.bytes);
    assert_eq!(
        files_under(&env.out()).len(),
        2,
        "{:?}",
        names_under(&env.out())
    );
    // The run before is next.
    assert_eq!(second.undo.unwrap().files, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_swap_with_a_changed_file_leaves_nothing_half_way() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, b, _old) = old_layout(&env).await;
    let core = &env.core;
    let (forest, sea) = organized(&env).await;
    untrade(&env, &forest, &sea).await;
    std::fs::write(&forest, b"edited").unwrap();
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let done = organizer_at(core, Phase::Done).await;
    let report = done.report.unwrap();
    assert_eq!(report.moved, 0, "{report:?}");
    assert_eq!(report.failed.len(), 2, "{report:?}");
    assert_eq!(std::fs::read(&forest).unwrap(), b"edited");
    assert_eq!(std::fs::read(&sea).unwrap(), b.bytes);
    assert_eq!(
        files_under(&env.out()).len(),
        2,
        "{:?}",
        names_under(&env.out())
    );
    // The edited file is given up; the other one still waits for its name.
    assert_eq!(done.undo.unwrap().files, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_stepped_aside_goes_back_when_the_swap_fails() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    // Either file changes after the look: the one stepped aside, or the
    // one meant to take its name.
    for changed_forest in [true, false] {
        let env = env().await;
        let (a, b, _old) = old_layout(&env).await;
        let core = &env.core;
        let (forest, sea) = organized(&env).await;
        let logs = || {
            std::fs::read_dir(core.data_dir.join("organize"))
                .unwrap()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
                .count()
        };
        let runs = logs();
        trade(&forest, &sea);
        tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
        organizer_at(core, Phase::Ready).await;
        let changed = if changed_forest { &forest } else { &sea };
        std::fs::write(changed, b"changed since").unwrap();
        tokio::spawn(Organizer::start_apply(core).unwrap());
        let done = organizer_at(core, Phase::Done).await;
        let report = done.report.unwrap();
        assert_eq!(report.moved, 0, "{report:?}");
        assert_eq!(report.failed.len(), 2, "{report:?}");
        // Nothing is left under a name of the app's own.
        let (at_forest, at_sea) = if changed_forest {
            (b"changed since".to_vec(), a.bytes.clone())
        } else {
            (b.bytes.clone(), b"changed since".to_vec())
        };
        assert_eq!(std::fs::read(&forest).unwrap(), at_forest);
        assert_eq!(std::fs::read(&sea).unwrap(), at_sea);
        assert_eq!(
            files_under(&env.out()).len(),
            2,
            "{:?}",
            names_under(&env.out())
        );
        // A run that changed nothing leaves no log; the one before can
        // still be undone.
        assert_eq!(logs(), runs);
        assert_eq!(done.undo.unwrap().files, 2);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_removes_only_the_folders_the_run_made() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, _b, old) = old_layout(&env).await;
    let core = &env.core;
    let keep = env.out().join("keep");
    std::fs::create_dir_all(&keep).unwrap();
    let (forest, _sea) = organized(&env).await;
    // No download may start while files move; afterwards they may again.
    assert_eq!(core.engine.hold(), None);
    let creator = env.out().join(
        forest
            .strip_prefix(env.out())
            .unwrap()
            .components()
            .next()
            .unwrap(),
    );
    let undoing = Organizer::start_undo(core).unwrap();
    assert_eq!(
        core.engine.hold(),
        Some(pawchive_downloader_lib::jobs::engine::Hold::Organizing)
    );
    // A second click meanwhile changes nothing.
    assert_eq!(Organizer::start_undo(core).err().as_deref(), Some("busy"));
    assert_eq!(Organizer::start_apply(core).err().as_deref(), Some("busy"));
    assert_eq!(
        core.engine.hold(),
        Some(pawchive_downloader_lib::jobs::engine::Hold::Organizing)
    );
    tokio::spawn(undoing);
    organizer_at(core, Phase::Done).await;
    assert_eq!(core.engine.hold(), None);
    assert!(keep.is_dir());
    assert!(!creator.exists());
    assert!(old.join("401_Forest/1_forest.png").exists());

    // A folder there before the run stays, empty or not.
    std::fs::create_dir_all(&creator).unwrap();
    organized(&env).await;
    tokio::spawn(Organizer::start_undo(core).unwrap());
    organizer_at(core, Phase::Done).await;
    assert!(creator.is_dir());
    assert_eq!(std::fs::read_dir(&creator).unwrap().count(), 0);
    assert!(keep.is_dir());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_are_not_moved_while_downloads_run() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (_a, _b, old) = old_layout(&env).await;
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    // A download comes in after the look.
    let id = core.engine.create(JobRequest::Creator {
        service: "patreon".into(),
        creator_id: "7".into(),
        query: None,
        post_ids: None,
        since: None,
        until: None,
        options: JobOverrides::default(),
    });
    core.engine.act(&id, JobAction::Pause);
    core.engine.act(&id, JobAction::Resume);
    assert_eq!(
        Organizer::start_apply(core).err().as_deref(),
        Some("downloads-running")
    );
    // Nothing held, nothing moved, and the plan is still there.
    assert_eq!(core.engine.hold(), None);
    assert!(old.join("401_Forest/1_forest.png").exists());
    assert!(core.organizer.preview().is_some());
    env.wait(&id).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    assert_eq!(core.engine.hold(), None);
}

/// Three posts' files, organized, then turned round so each is in the
/// next one's place: a circle of three for the organizer.
async fn three_in_a_circle(env: &Env) -> (Vec<Fixture>, Vec<PathBuf>) {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let files = vec![
        Fixture::new("forest.png", 900, 71),
        Fixture::new("sea.png", 950, 72),
        Fixture::new("hill.png", 990, 73),
    ];
    env.mount_creator(vec![
        post("401", "Forest", &[&files[0]]),
        post("402", "Sea", &[&files[1]]),
        post("403", "Hill", &[&files[2]]),
    ])
    .await;
    let old = env.dir.path().join("old/7_Aster Vale");
    for (n, f) in files.iter().enumerate() {
        let dir = old.join(format!("40{}_{}", n + 1, f.name));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(&f.name), &f.bytes).unwrap();
    }
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    let moved = files_under(&env.out());
    let places: Vec<PathBuf> = files
        .iter()
        .map(|f| {
            moved
                .iter()
                .find(|p| p.to_string_lossy().ends_with(&f.name))
                .unwrap()
                .clone()
        })
        .collect();
    // 0 -> 1's place, 1 -> 2's, 2 -> 0's.
    let aside: Vec<PathBuf> = places.iter().map(|p| p.with_extension("turning")).collect();
    for (p, a) in places.iter().zip(&aside) {
        std::fs::rename(p, a).unwrap();
    }
    for n in 0..3 {
        std::fs::rename(&aside[n], &places[(n + 1) % 3]).unwrap();
    }
    (files, places)
}

/// Every file under the folder: none under a name of the organizer's own,
/// and the contents there.
fn contents_under(dir: &Path) -> Vec<Vec<u8>> {
    let all = files_under(dir);
    assert!(
        all.iter()
            .all(|p| !p.to_string_lossy().contains("organize")),
        "{all:?}"
    );
    let mut out: Vec<Vec<u8>> = all.iter().map(|p| std::fs::read(p).unwrap()).collect();
    out.sort();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_circle_of_three_with_a_file_that_fails_leaves_nothing_aside() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    for victim in 0..3 {
        let env = env().await;
        let (files, places) = three_in_a_circle(&env).await;
        let core = &env.core;
        tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
        organizer_at(core, Phase::Ready).await;
        let preview = core.organizer.preview().unwrap();
        assert_eq!(preview.moves.len(), 3, "{preview:#?}");
        // One file changes after the look.
        std::fs::write(&places[(victim + 1) % 3], b"changed since").unwrap();
        tokio::spawn(Organizer::start_apply(core).unwrap());
        let done = organizer_at(core, Phase::Done).await;
        let report = done.report.unwrap();
        assert!(!report.failed.is_empty(), "{report:?}");
        let mut want: Vec<Vec<u8>> = files
            .iter()
            .enumerate()
            .filter(|(n, _)| *n != victim)
            .map(|(_, f)| f.bytes.clone())
            .collect();
        want.push(b"changed since".to_vec());
        want.sort();
        assert_eq!(
            contents_under(&env.out()),
            want,
            "victim {victim}: {report:?}"
        );
        // Whatever moved can be undone, and that too leaves nothing aside.
        if let Some(undo) = done.undo {
            assert!(undo.files > 0);
            tokio::spawn(Organizer::start_undo(core).unwrap());
            organizer_at(core, Phase::Done).await;
            assert_eq!(contents_under(&env.out()), want, "victim {victim}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_circle_of_three_with_a_changed_file_leaves_nothing_aside() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    for victim in 0..3 {
        let env = env().await;
        let (files, places) = three_in_a_circle(&env).await;
        let core = &env.core;
        tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
        organizer_at(core, Phase::Ready).await;
        tokio::spawn(Organizer::start_apply(core).unwrap());
        let done = organizer_at(core, Phase::Done).await;
        assert_eq!(done.report.unwrap().moved, 3);
        for (f, p) in files.iter().zip(&places) {
            assert_eq!(std::fs::read(p).unwrap(), f.bytes);
        }
        std::fs::write(&places[victim], b"edited").unwrap();
        let mut want: Vec<Vec<u8>> = files
            .iter()
            .enumerate()
            .filter(|(n, _)| *n != victim)
            .map(|(_, f)| f.bytes.clone())
            .collect();
        want.push(b"edited".to_vec());
        want.sort();
        // Undo, and once more if it says it can.
        for _ in 0..2 {
            let Ok(undoing) = Organizer::start_undo(core) else {
                break;
            };
            tokio::spawn(undoing);
            organizer_at(core, Phase::Done).await;
            assert_eq!(contents_under(&env.out()), want, "victim {victim}");
        }
    }
}

/// Many files at once (ORGANIZE_STRESS_FILES, 20 000 by default): how long
/// each step takes, and that everything still adds up. Not run by default.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn organizes_a_big_library() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    use std::time::Instant;
    let total: usize = std::env::var("ORGANIZE_STRESS_FILES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);
    let per_post = 5;
    let env = env().await;
    let files: Vec<Fixture> = (0..total)
        .map(|n| {
            let bytes = format!("content of file {n} {}", "x".repeat(n % 97)).into_bytes();
            Fixture {
                hash: sha(&bytes),
                bytes,
                name: format!("image_{n}.png"),
            }
        })
        .collect();
    let posts: Vec<Value> = files
        .chunks(per_post)
        .enumerate()
        .map(|(p, chunk)| {
            let refs: Vec<&Fixture> = chunk.iter().collect();
            let mut v = post(&format!("{}", 10_000 + p), &format!("Post {p}"), &refs);
            v["published"] = json!(format!("2025-{:02}-{:02}T10:00:00", p % 12 + 1, p % 28 + 1));
            v
        })
        .collect();
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/profile"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "7", "name": "Aster Vale", "service": "patreon"})),
        )
        .mount(&env.server)
        .await;
    for (page, chunk) in posts.chunks(50).enumerate() {
        Mock::given(method("GET"))
            .and(path("/api/v1/patreon/user/7/posts"))
            .and(query_param("o", (page * 50).to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_json(Value::Array(chunk.to_vec())))
            .mount(&env.server)
            .await;
    }
    // The page after the last, empty.
    Mock::given(method("GET"))
        .and(path("/api/v1/patreon/user/7/posts"))
        .and(query_param(
            "o",
            (posts.len().div_ceil(50) * 50).to_string(),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&env.server)
        .await;
    let old = env.dir.path().join("old/7_Aster Vale");
    for (p, chunk) in files.chunks(per_post).enumerate() {
        let dir = old.join(format!("{}_Post {p}", 10_000 + p));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, f) in chunk.iter().enumerate() {
            std::fs::write(dir.join(format!("{}_{}", n + 1, f.name)), &f.bytes).unwrap();
        }
        if p % 10 == 0 {
            std::fs::write(dir.join("description.txt"), format!("post {p}")).unwrap();
        }
    }
    let notes = posts.len().div_ceil(10);
    let core = &env.core;
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());

    let t = Instant::now();
    tokio::spawn(Organizer::start_scan(core, source.clone(), aster()).unwrap());
    wait_long(core, Phase::Ready).await;
    let preview = core.organizer.preview().unwrap();
    let json = serde_json::to_string(&preview).unwrap();
    eprintln!(
        "scan: {:?}, {} moves, preview {} KB",
        t.elapsed(),
        preview.moves.len(),
        json.len() / 1024
    );
    assert_eq!(preview.moves.len(), total + notes);

    let t = Instant::now();
    tokio::spawn(Organizer::start_apply(core).unwrap());
    let done = wait_long(core, Phase::Done).await;
    eprintln!("apply: {:?}", t.elapsed());
    let report = done.report.unwrap();
    assert_eq!(
        report.moved as usize,
        total + notes,
        "{:?}",
        &report.failed[..report.failed.len().min(5)]
    );
    assert_eq!(done.undo.unwrap().files as usize, total + notes);
    assert!(!old.exists());

    let t = Instant::now();
    for _ in 0..100 {
        core.organizer.status(&core.data_dir);
    }
    eprintln!("100 status polls: {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(2));

    let t = Instant::now();
    tokio::spawn(Organizer::start_scan(core, None, aster()).unwrap());
    wait_long(core, Phase::Ready).await;
    let again = core.organizer.preview().unwrap();
    eprintln!("second scan: {:?}", t.elapsed());
    assert!(again.moves.is_empty(), "{} moves", again.moves.len());
    assert_eq!(again.in_place as usize, total);

    let t = Instant::now();
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let undone = wait_long(core, Phase::Done).await;
    eprintln!("undo: {:?}", t.elapsed());
    let report = undone.report.unwrap();
    assert_eq!(report.moved as usize, total + notes);
    assert!(report.failed.is_empty());
    assert!(files_under(&env.out()).is_empty());
    assert_eq!(files_under(&old).len(), total + notes);
}

/// Waits for the organizer to reach a phase, for as long as it takes.
async fn wait_long(
    core: &pawchive_downloader_lib::core::Core,
    phase: pawchive_downloader_lib::organize::Phase,
) -> pawchive_downloader_lib::organize::Status {
    use pawchive_downloader_lib::organize::Phase;
    loop {
        let s = core.organizer.status(&core.data_dir);
        if s.phase == phase {
            return s;
        }
        assert!(
            !matches!(s.phase, Phase::Failed | Phase::Cancelled),
            "{s:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_cut_short_by_closing_the_app_can_be_undone() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    let env = env().await;
    let (a, b, _old) = old_layout(&env).await;
    let core = &env.core;
    let (forest, sea) = organized(&env).await;
    // The app closed just after it stepped a file aside to swap two: the
    // file is under the app's own name, and the log says so.
    let aside = PathBuf::from(format!("{}.organize-swap", forest.display()));
    std::fs::rename(&forest, &aside).unwrap();
    let meta = std::fs::metadata(&aside).unwrap();
    let modified = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let log = core.data_dir.join("organize").join(format!(
        "{}.jsonl",
        chrono::Utc::now().timestamp_millis() + 1000
    ));
    let lines = [
        json!({"roots": [env.out()]}),
        json!({"from": forest, "to": aside, "hop": true, "size": meta.len(), "modified": modified}),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(&log, text).unwrap();
    // A copy to another drive was cut short too.
    let part = sea.with_file_name("01_sea.png.organize.part");
    std::fs::write(&part, b"half").unwrap();

    let status = core.organizer.status(&core.data_dir);
    assert_eq!(status.undo.unwrap().files, 1);
    tokio::spawn(Organizer::start_undo(core).unwrap());
    let done = organizer_at(core, Phase::Done).await;
    assert_eq!(done.report.unwrap().moved, 1);
    assert_eq!(std::fs::read(&forest).unwrap(), a.bytes);
    assert!(!aside.exists());
    // The run before is next, and a new run clears the half copy away.
    assert_eq!(done.undo.unwrap().files, 2);
    std::fs::remove_file(&sea).unwrap();
    std::fs::create_dir_all(env.dir.path().join("old")).unwrap();
    std::fs::write(env.dir.path().join("old/sea.png"), &b.bytes).unwrap();
    let source = Some(env.dir.path().join("old").to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    assert!(!part.exists());
    assert_eq!(std::fs::read(&sea).unwrap(), b.bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_around_or_inside_the_download_folder_are_organized() {
    use pawchive_downloader_lib::organize::{Organizer, Phase};
    // Around: the folder holds the download folder (and the app's data).
    let env = env().await;
    let (a, b, _old) = old_layout(&env).await;
    let core = &env.core;
    let around = Some(env.dir.path().to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, around.clone(), aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let preview = core.organizer.preview().unwrap();
    assert_eq!(preview.moves.len(), 2, "{preview:#?}");
    assert!(preview.moves.iter().all(|m| !m.from.contains("organize")));
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    tokio::spawn(Organizer::start_scan(core, around, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    let again = core.organizer.preview().unwrap();
    assert!(again.moves.is_empty(), "{again:#?}");
    assert_eq!(again.in_place, 2);
    assert_eq!(
        contents_under(&env.out()),
        vec![a.bytes.clone(), b.bytes.clone()]
    );

    // Inside: an old folder kept within the download folder.
    let env = env_fresh().await;
    let (a, b, old) = old_layout(&env).await;
    let inside = env.out().join("from the old app");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::rename(old.parent().unwrap(), inside.join("old")).unwrap();
    let core = &env.core;
    let source = Some(inside.to_string_lossy().into_owned());
    tokio::spawn(Organizer::start_scan(core, source, aster()).unwrap());
    organizer_at(core, Phase::Ready).await;
    assert_eq!(core.organizer.preview().unwrap().moves.len(), 2);
    tokio::spawn(Organizer::start_apply(core).unwrap());
    organizer_at(core, Phase::Done).await;
    assert_eq!(contents_under(&env.out()), vec![a.bytes, b.bytes]);
    // The folder asked for stays; what it held is gone.
    assert!(inside.is_dir());
    assert_eq!(std::fs::read_dir(&inside).unwrap().count(), 0);
}

/// A new test setup, for a test whose `env` names one already.
async fn env_fresh() -> Env {
    env().await
}
