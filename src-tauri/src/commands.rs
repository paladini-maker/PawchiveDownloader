//! The commands the interface calls. Every one returns plain data or a short
//! error message the UI can show.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;

use crate::core::Core;
use crate::jobs::engine::{now_ms, JobAction};
use crate::jobs::model::{CreatorInfo, ItemView, JobOverrides, JobRequest, JobSummary, PostRef, SelectedPost};
use crate::logs::LogEntry;
use crate::naming::template::{
    build_archive_path, build_file_path, validate_template, NameContext,
};
use crate::net::http::{user_agent, validate_proxy_url};
use crate::pawchive::client::{interactive, ApiError, PostsPage};
use crate::pawchive::types::{Creator, Post};
use crate::pawchive::urls::{extract_links, parse_page_url, PageRef, Site};
use crate::settings::{self, Settings};
use crate::store::records::{history_to_csv, Favorite, FavoriteKind, HistoryEntry, WatchEntry};
use crate::store::Counts;
use crate::updates::{self, UpdateInfo};
use crate::watch::CheckReport;

pub type Core_ = Arc<Core>;
type R<T> = Result<T, String>;

fn api(e: ApiError) -> String {
    match e {
        ApiError::Status { status: 404, .. } => "not-found".into(),
        other => other.to_string(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    platform: String,
    arch: String,
    data_dir: String,
    log_file: Option<String>,
    user_agent: String,
    args: Vec<String>,
    /// "official" for Ko-fi builds, "source" for builds made from the code.
    channel: &'static str,
    /// A crash report from a previous run that has not been shown yet.
    last_crash: Option<String>,
    /// Data is kept next to the program (portable mode).
    portable: bool,
    /// A fresh install: the setup screen comes first.
    setup_pending: bool,
    /// Where an unreadable library was moved when the app started.
    damaged_library: Option<String>,
}

#[tauri::command(async)]
pub fn app_info(core: State<'_, Core_>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        platform: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        data_dir: core.data_dir.to_string_lossy().into_owned(),
        portable: crate::portable_dir().is_some(),
        setup_pending: core.setup_pending(),
        damaged_library: core
            .damaged_library
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        log_file: core
            .log
            .file_path()
            .map(|p| p.to_string_lossy().into_owned()),
        user_agent: user_agent(),
        // Android starts apps without arguments of their own.
        args: if cfg!(mobile) {
            Vec::new()
        } else {
            std::env::args()
                .skip(1)
                .filter(|a| !a.starts_with("--"))
                .collect()
        },
        channel: crate::updates::channel(),
        last_crash: unseen_crash(&core),
    }
}

/// The newest crash report written after the last one the user saw.
fn unseen_crash(core: &Core) -> Option<String> {
    let dir = core.log.file_path()?.parent()?.to_path_buf();
    let seen: i64 = core.store.get("crash.seen").unwrap_or(0);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("crash-") && name.ends_with(".txt")
        })
        .filter_map(|e| {
            let modified = e.metadata().ok()?.modified().ok()?;
            let ms = modified
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_millis() as i64;
            (ms > seen).then(|| (ms, e.path()))
        })
        .max_by_key(|(ms, _)| *ms)
        .map(|(_, p)| p.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn ack_crash(core: State<'_, Core_>) -> R<()> {
    core.store.set("crash.seen", &now_ms())
}

// ------------------------------------------------------------------ settings

#[tauri::command(async)]
pub fn get_settings(core: State<'_, Core_>) -> Settings {
    core.settings()
}

/// Set or clear the Patreon session cookie. The value is held in memory only.
#[tauri::command(async)]
pub fn set_patreon_cookie(core: State<'_, Core_>, cookie: Option<String>) -> R<bool> {
    core.client.set_patreon_cookie(cookie)?;
    Ok(core.client.patreon_configured())
}

#[tauri::command(async)]
pub fn patreon_status(core: State<'_, Core_>) -> bool {
    core.client.patreon_configured()
}

#[tauri::command(async)]
pub fn update_settings(app: AppHandle, core: State<'_, Core_>, patch: Value) -> R<Settings> {
    let _edit = core.settings_edit.lock();
    let previous = core.settings();
    let next = settings::merge(&previous, &patch);
    // A new download folder must take files now, not fail at the first
    // download (the pickers check too; this covers every caller).
    if next.download_dir != previous.download_dir {
        check_folder(&next.download_dir)?;
    }
    let next = core.apply_settings(next)?;
    #[cfg(desktop)]
    {
        if previous.launch_at_login != next.launch_at_login {
            crate::app::set_autostart(&app, next.launch_at_login);
        }
        if previous.language != next.language {
            crate::app::refresh_tray_menu(&app);
        }
    }
    crate::app::emit(&app, "settings", &next);
    Ok(next)
}

#[tauri::command(async)]
pub fn reset_settings(app: AppHandle, core: State<'_, Core_>) -> R<Settings> {
    let _edit = core.settings_edit.lock();
    let previous = core.settings();
    // Keep the things a reset would be annoying to lose.
    let next = Settings {
        download_dir: previous.download_dir,
        onboarded: true,
        ..Settings::default()
    };
    let next = core.apply_settings(next)?;
    crate::app::emit(&app, "settings", &next);
    Ok(next)
}

#[tauri::command(async)]
pub fn export_settings(app: AppHandle, core: State<'_, Core_>, path: String) -> R<()> {
    let text = serde_json::to_string_pretty(&core.settings()).map_err(|e| e.to_string())?;
    write_text(&app, &path, &text)
}

#[tauri::command(async)]
pub fn import_settings(app: AppHandle, core: State<'_, Core_>, path: String) -> R<Settings> {
    let text = read_text(&app, &path)?;
    let value: Value = serde_json::from_str(&text).map_err(|_| "invalid-file".to_string())?;
    let _edit = core.settings_edit.lock();
    let current = core.settings();
    let mut next = settings::merge(&current, &value);
    keep_usable_folder(&mut next, &current);
    let next = core.apply_settings(next)?;
    crate::app::emit(&app, "settings", &next);
    Ok(next)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplatePreview {
    file: String,
    archive: String,
    folder_error: Option<&'static str>,
    file_error: Option<&'static str>,
    archive_error: Option<&'static str>,
}

/// Shows what the templates produce for a sample post.
#[tauri::command(async)]
pub fn preview_templates(
    folder: String,
    file: String,
    archive: String,
    sample: Option<NameContext>,
) -> TemplatePreview {
    let ctx = sample.unwrap_or_else(|| NameContext {
        service: "patreon".into(),
        creator_id: "12345".into(),
        creator_name: "Aster Vale".into(),
        post_id: "987654".into(),
        post_title: "Spring Sketchbook".into(),
        published: Some("2026-04-12T09:30:00".into()),
        added: Some("2026-04-13T10:00:00".into()),
        index: 3,
        count: 12,
        file_name: "forest-morning.png".into(),
        ext: "png".into(),
        hash: Some("64bb0f5c2a91e4d7b3a8c6f1e2d9b7a4c5e8f3d1b6a9c2e7f4d8b1a3c6e9f2d5".into()),
        role: "attachment".into(),
        now_ms: Some(now_ms()),
    });
    TemplatePreview {
        file: build_file_path(&folder, &file, &ctx),
        archive: build_archive_path(&folder, &archive, &ctx),
        folder_error: validate_template(&folder, "folder"),
        file_error: validate_template(&file, "file"),
        archive_error: validate_template(&archive, "file"),
    }
}

#[tauri::command(async)]
pub fn check_proxy_url(url: String) -> Option<String> {
    validate_proxy_url(&url).err()
}

// ------------------------------------------------------------------- browse

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLink {
    url: String,
    #[serde(rename = "ref")]
    page: PageRef,
}

#[tauri::command(async)]
pub fn parse_links(text: String) -> Vec<ParsedLink> {
    let mut links: Vec<ParsedLink> = extract_links(&text)
        .into_iter()
        .map(|(url, page)| ParsedLink { url, page })
        .collect();
    if links.is_empty() {
        let page = parse_page_url(&text);
        if page != PageRef::Other {
            links.push(ParsedLink {
                url: text.trim().into(),
                page,
            });
        }
    }
    links
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostView {
    post: Post,
    creator: Option<Creator>,
    /// Hashes of this post's files already downloaded.
    known: Vec<String>,
    favorite: bool,
}

#[tauri::command]
pub async fn get_post(
    core: State<'_, Core_>,
    service: String,
    creator_id: String,
    post_id: String,
) -> R<PostView> {
    let cancel = CancellationToken::new();
    let (post, creator) = interactive(async {
        let post = core
            .client
            .get_post(&service, &creator_id, &post_id, &cancel)
            .await?;
        let creator = core
            .client
            .get_creator(&service, &creator_id, &cancel)
            .await
            .ok();
        Ok((post, creator))
    })
    .await
    .map_err(api)?;
    let hashes: Vec<String> = post.files.iter().filter_map(|f| f.hash.clone()).collect();
    let known = core.store.known_hashes(&hashes).into_iter().collect();
    let favorite = core
        .store
        .list_favorites()
        .iter()
        .any(|f| f.key == format!("p:{service}:{creator_id}:{post_id}"));
    let _ = core.store.mark_seen(
        &format!("{}:{}:{}", post.service, post.creator_id, post.id),
        now_ms(),
    );
    Ok(PostView {
        post,
        creator,
        known,
        favorite,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorView {
    creator: Creator,
    watched: bool,
    favorite: bool,
}

#[tauri::command]
pub async fn get_creator(
    core: State<'_, Core_>,
    service: String,
    creator_id: String,
) -> R<CreatorView> {
    let cancel = CancellationToken::new();
    let creator = interactive(core.client.get_creator(&service, &creator_id, &cancel))
        .await
        .map_err(api)?;
    let watched = core
        .store
        .list_watch()
        .iter()
        .any(|w| w.service == service && w.creator_id == creator_id);
    let favorite = core
        .store
        .list_favorites()
        .iter()
        .any(|f| f.key == format!("c:{service}:{creator_id}"));
    Ok(CreatorView {
        creator,
        watched,
        favorite,
    })
}

/// Other accounts of the same creator.
#[tauri::command]
pub async fn get_linked_accounts(
    core: State<'_, Core_>,
    service: String,
    creator_id: String,
) -> R<Vec<Creator>> {
    let cancel = CancellationToken::new();
    interactive(core.client.get_linked(&service, &creator_id, &cancel))
        .await
        .map_err(api)
}

/// Searches every creator on Pawchive by name, id or public id. The first
/// search of the day fetches the site's creator list.
#[tauri::command]
pub async fn search_creators(
    core: State<'_, Core_>,
    query: String,
    service: Option<String>,
    sort: Option<crate::pawchive::directory::Sort>,
    limit: Option<u32>,
    refresh: Option<bool>,
    site: Option<Site>,
) -> R<crate::pawchive::directory::SearchResult> {
    let cancel = CancellationToken::new();
    let directory = core.directory(site.unwrap_or_default());
    interactive(directory.ensure(&core.client, now_ms(), refresh.unwrap_or(false), &cancel))
        .await
        .map_err(api)?;
    let query: String = query.chars().take(200).collect();
    Ok(directory.search(
        &query,
        service.as_deref().filter(|s| !s.is_empty()),
        sort.unwrap_or_default(),
        limit.unwrap_or(60) as usize,
    ))
}

#[tauri::command(async)]
pub fn library_stats(core: State<'_, Core_>) -> crate::library::Stats {
    crate::library::stats(
        &core.store.list_history(),
        &core.store.list_known_files(),
        now_ms(),
    )
}

/// The Library: downloaded images and videos that are still on disk,
/// grouped by post and creator.
#[tauri::command]
pub async fn library_media(core: State<'_, Core_>) -> R<crate::gallery::Gallery> {
    let files = core.store.list_known_files_with_time();
    let history = core.store.list_history();
    let known: Vec<(String, String, String)> = core
        .store
        .list_watch()
        .into_iter()
        .map(|w| (w.service, w.creator_id, w.name))
        .collect();
    // The download folder and the folders of past downloads (an earlier
    // download folder, say) are scanned for what the library does not know.
    let mut candidates = vec![PathBuf::from(core.settings().download_dir)];
    candidates.extend(
        history
            .iter()
            .filter(|h| !h.folder.is_empty())
            .map(|h| PathBuf::from(&h.folder)),
    );
    let mut gallery = tauri::async_runtime::spawn_blocking(move || {
        let found = crate::gallery::scan(&crate::gallery::roots(candidates));
        crate::gallery::build(&files, &history, &known, &found, |p| {
            std::fs::metadata(p)
                .ok()
                .filter(|m| m.is_file())
                .map(|m| m.len())
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    *core.media_index.write() = std::mem::take(&mut gallery.found).into_iter().collect();
    // Thumbnails the page will ask for, made ahead in the background.
    let images = gallery
        .posts
        .iter()
        .flat_map(|p| &p.files)
        .filter(|f| f.kind == crate::gallery::MediaKind::Image)
        .map(|f| (f.hash.clone(), PathBuf::from(&f.path)))
        .collect();
    crate::app::warm_thumbnails(Arc::clone(&core), images);
    Ok(gallery)
}

/// Opens a downloaded image or video in the program the system uses for
/// it. Only files the library recorded, and only images and videos.
#[tauri::command]
pub async fn open_media(app: AppHandle, core: State<'_, Core_>, hash: String) -> R<()> {
    let hash = hash.to_ascii_lowercase();
    if !crate::gallery::is_hash(&hash) {
        return Err("missing".into());
    }
    let path = core.media_path(&hash).ok_or("missing")?;
    if crate::gallery::kind_of(&path).is_none() || !path.is_file() {
        return Err("missing".into());
    }
    #[cfg(target_os = "android")]
    return crate::android::open_file(&app, &path.to_string_lossy()).await;
    #[cfg(not(target_os = "android"))]
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

// ------------------------------------------------------------- organize

use crate::organize::{CreatorRef, Found, Organizer, Preview, Status as OrganizeStatus};

/// The creators the files in a folder (the download folder by default)
/// point to.
#[tauri::command]
pub async fn organize_find(core: State<'_, Core_>, source: Option<String>) -> R<Found> {
    Organizer::find(&core, source).await
}

/// Starts reading the folder and the creators' posts; the status follows it.
#[tauri::command]
pub async fn organize_scan(
    core: State<'_, Core_>,
    source: Option<String>,
    creators: Vec<CreatorRef>,
) -> R<()> {
    let work = Organizer::start_scan(&core, source, creators)?;
    tauri::async_runtime::spawn(work);
    Ok(())
}

#[tauri::command(async)]
pub fn organize_status(core: State<'_, Core_>) -> OrganizeStatus {
    core.organizer.status(&core.data_dir)
}

#[tauri::command(async)]
pub fn organize_preview(core: State<'_, Core_>) -> Option<Preview> {
    core.organizer.preview()
}

#[tauri::command(async)]
pub fn organize_cancel(core: State<'_, Core_>) {
    core.organizer.cancel();
}

/// Moves the files as the last scan planned.
#[tauri::command]
pub async fn organize_apply(core: State<'_, Core_>) -> R<()> {
    let work = Organizer::start_apply(&core)?;
    tauri::async_runtime::spawn(work);
    Ok(())
}

/// Moves the files of the last run back.
#[tauri::command]
pub async fn organize_undo(core: State<'_, Core_>) -> R<()> {
    let work = Organizer::start_undo(&core)?;
    tauri::async_runtime::spawn(work);
    Ok(())
}

/// Looks for downloaded files that were deleted or moved since.
#[tauri::command]
pub async fn check_library(core: State<'_, Core_>) -> R<crate::library::LibraryCheck> {
    let known = core.store.list_known_files();
    tauri::async_runtime::spawn_blocking(move || crate::library::check(&known))
        .await
        .map_err(|e| e.to_string())
}

/// Forgets the missing files and, when asked, downloads their posts again
/// (only the missing files are fetched; the rest are still known).
#[tauri::command(async)]
pub fn repair_library(
    core: State<'_, Core_>,
    posts: Vec<crate::library::MissingPost>,
    redownload: bool,
) -> R<Option<String>> {
    crate::library::forget(&core.store, &posts)?;
    core.log.info(format!(
        "Forgot {} missing files in {} posts",
        posts.iter().map(|p| p.hashes.len()).sum::<usize>(),
        posts.len()
    ));
    if !redownload || posts.is_empty() {
        return Ok(None);
    }
    let refs: Vec<PostRef> = posts
        .iter()
        .filter_map(|p| {
            let mut parts = p.post.splitn(3, ':');
            Some(PostRef {
                service: parts.next()?.to_string(),
                creator_id: parts.next()?.to_string(),
                post_id: parts.next()?.to_string(),
            })
        })
        .collect();
    if refs.is_empty() {
        return Ok(None);
    }
    check_folder(&core.settings().download_dir)?;
    let count = refs.len();
    let id = core.engine.create(JobRequest::Refs {
        title: Some(format!("Missing files (posts: {count})")),
        creator: None,
        refs,
        options: JobOverrides {
            skip_downloaded: Some(true),
            ..Default::default()
        },
    });
    Ok(Some(id))
}

#[tauri::command(async)]
pub fn set_watch_options(
    core: State<'_, Core_>,
    key: String,
    options: crate::store::records::WatchOptions,
) -> R<()> {
    let options = crate::store::records::WatchOptions {
        download_dir: options.download_dir.filter(|d| Path::new(d).is_absolute()),
        mode: options.mode,
        filter: options.filter.map(|f| f.cleaned()),
    };
    core.watcher.update(|entries| {
        if let Some(e) = entries.iter_mut().find(|e| e.key == key) {
            e.options = options;
        }
    })
}

/// Everything worth keeping when moving to another computer.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    app: String,
    version: String,
    created_at: i64,
    settings: Value,
    #[serde(default)]
    watch: Vec<WatchEntry>,
    #[serde(default)]
    favorites: Vec<Favorite>,
    #[serde(default)]
    history: Vec<HistoryEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    watch: u32,
    favorites: u32,
    history: u32,
}

#[tauri::command(async)]
pub fn export_backup(app: AppHandle, core: State<'_, Core_>, path: String) -> R<()> {
    let backup = Backup {
        app: "Pawchive Downloader".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        created_at: now_ms(),
        settings: serde_json::to_value(core.settings()).map_err(|e| e.to_string())?,
        watch: core.store.list_watch(),
        favorites: core.store.list_favorites(),
        history: core.store.list_history(),
    };
    let text = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
    write_text_file(app, path, text)
}

/// Restores a backup on top of what is here: settings are replaced, the
/// watchlist, favorites and history gain what they do not have yet.
#[tauri::command(async)]
pub fn import_backup(app: AppHandle, core: State<'_, Core_>, path: String) -> R<RestoreReport> {
    let text = read_text_file(app.clone(), path)?;
    let backup: Backup = serde_json::from_str(&text).map_err(|_| "not-a-backup".to_string())?;
    let next = {
        let _edit = core.settings_edit.lock();
        let current = core.settings();
        let mut next = settings::merge(&current, &backup.settings);
        keep_usable_folder(&mut next, &current);
        core.apply_settings(next)?
    };
    crate::app::emit(&app, "settings", &next);
    let mut report = RestoreReport {
        watch: 0,
        favorites: 0,
        history: 0,
    };
    core.watcher.update(|entries| {
        for mut w in backup.watch {
            if w.options
                .download_dir
                .as_deref()
                .is_some_and(|d| !settings::usable_download_dir(d))
            {
                w.options.download_dir = None;
            }
            if !entries.iter().any(|e| e.key == w.key) {
                entries.push(w);
                report.watch += 1;
            }
        }
    })?;
    let have: std::collections::HashSet<String> = core
        .store
        .list_favorites()
        .into_iter()
        .map(|f| f.key)
        .collect();
    for f in backup.favorites {
        if !have.contains(&f.key) {
            core.store.put_favorite(&f)?;
            report.favorites += 1;
        }
    }
    let have: std::collections::HashSet<String> = core
        .store
        .list_history()
        .into_iter()
        .map(|h| h.id)
        .collect();
    for h in backup.history {
        if !have.contains(&h.id) {
            core.store.add_history(&h)?;
            report.history += 1;
        }
    }
    core.log.info(format!(
        "Restored a backup: {} watched creators, {} favorites, {} downloads",
        report.watch, report.favorites, report.history
    ));
    Ok(report)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCheck {
    reachable: bool,
    host: String,
}

/// Whether the media server behind a file URL answers, with one tiny
/// request (the first byte). Asked before a download starts, so a dead
/// server can be pointed out while there is still a choice to make.
#[tauri::command]
pub async fn check_media(core: State<'_, Core_>, url: String) -> R<MediaCheck> {
    let host = crate::pawchive::client::host_key(&url);
    if let Some(down) = core.client.media_down(&url) {
        return Ok(MediaCheck {
            reachable: false,
            host: down,
        });
    }
    let request = core
        .client
        .http()
        .get(core.client.target(&url))
        .header("Range", "bytes=0-0")
        .timeout(std::time::Duration::from_secs(10));
    match request.send().await {
        Err(e) if e.is_connect() || e.is_timeout() => {
            core.client
                .mark_media_down(&url, crate::jobs::transfer::MEDIA_DOWN_FOR);
            Ok(MediaCheck {
                reachable: false,
                host,
            })
        }
        // Anything else (an answer of any kind) means the server is up.
        _ => Ok(MediaCheck {
            reachable: true,
            host,
        }),
    }
}

#[tauri::command(async)]
pub fn bridge_status(core: State<'_, Core_>) -> crate::bridge::BridgeStatus {
    core.bridge.status(&core)
}

/// Shows a pairing code for two minutes.
#[tauri::command(async)]
pub fn bridge_pair(core: State<'_, Core_>) -> crate::bridge::BridgeStatus {
    core.bridge.start_pairing();
    core.bridge.status(&core)
}

/// Hides the pairing code before it runs out.
#[tauri::command(async)]
pub fn bridge_cancel_pairing(core: State<'_, Core_>) -> crate::bridge::BridgeStatus {
    core.bridge.cancel_pairing();
    core.bridge.status(&core)
}

#[tauri::command(async)]
pub fn bridge_revoke(core: State<'_, Core_>, id: String) -> R<crate::bridge::BridgeStatus> {
    crate::bridge::Bridge::revoke(&core, &id)?;
    Ok(core.bridge.status(&core))
}

#[tauri::command(async)]
pub fn queue_status(core: State<'_, Core_>) -> crate::core::QueueStatus {
    core.queue_status()
}

/// What happens once every download has finished: nothing, quit, sleep or
/// shut down. Applies to this session only.
#[tauri::command(async)]
pub fn set_when_done(core: State<'_, Core_>, action: crate::power::WhenDone) {
    use crate::power::WhenDone;
    // Phones cannot be put to sleep or shut down by an app.
    let action = match action {
        WhenDone::Sleep | WhenDone::Shutdown if !crate::power::CAN_POWER_OFF => WhenDone::Nothing,
        other => other,
    };
    core.set_when_done(action);
}

#[tauri::command(async)]
pub fn cancel_when_done(core: State<'_, Core_>) {
    core.cancel_when_done();
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostPage {
    posts: Vec<Post>,
    /// Ids of posts already downloaded completely.
    downloaded: Vec<String>,
    /// Ids of posts opened before.
    seen: Vec<String>,
    /// The site sent a whole page: there may be more after it. Some of its
    /// posts may have been left out as unreadable, so the count of `posts`
    /// does not tell.
    full: bool,
}

fn post_page(core: &Core, page: PostsPage) -> PostPage {
    let full = page.full();
    let posts = page.posts;
    let keys: Vec<String> = posts
        .iter()
        .map(|p| format!("{}:{}:{}", p.service, p.creator_id, p.id))
        .collect();
    let known = core.store.known_posts(&keys);
    let seen_keys = core.store.seen_posts(&keys);
    let key = |p: &Post| format!("{}:{}:{}", p.service, p.creator_id, p.id);
    let downloaded = posts
        .iter()
        .filter(|p| known.contains(&key(p)))
        .map(|p| p.id.clone())
        .collect();
    let seen = posts
        .iter()
        .filter(|p| seen_keys.contains(&key(p)))
        .map(|p| p.id.clone())
        .collect();
    PostPage {
        posts,
        downloaded,
        seen,
        full,
    }
}

#[tauri::command]
pub async fn get_creator_posts(
    core: State<'_, Core_>,
    service: String,
    creator_id: String,
    offset: u32,
    query: Option<String>,
) -> R<PostPage> {
    let cancel = CancellationToken::new();
    let posts = interactive(core.client.get_creator_page(
        &service,
        &creator_id,
        offset,
        query.as_deref().filter(|q| !q.is_empty()),
        &cancel,
    ))
    .await
    .map_err(api)?;
    Ok(post_page(&core, posts))
}

#[tauri::command]
pub async fn get_recent_posts(
    core: State<'_, Core_>,
    offset: u32,
    query: Option<String>,
    site: Option<Site>,
) -> R<PostPage> {
    let cancel = CancellationToken::new();
    let posts = interactive(core.client.get_recent_posts(
        site.unwrap_or_default(),
        offset,
        query.as_deref().filter(|q| !q.is_empty()),
        &cancel,
    ))
    .await
    .map_err(api)?;
    Ok(post_page(&core, posts))
}

// --------------------------------------------------------------------- jobs

/// Makes sure a download folder exists and can be written, so a bad folder
/// fails once with a clear message instead of once per file. On Android a
/// refusal means the app has no access to shared storage yet, unless the
/// shared Download folder can be written: then only this folder is closed
/// to apps (`Android/data`, `/storage` itself).
/// Settings from a file (a backup from another computer, say) keep the
/// download folder in use when theirs cannot take files here.
fn keep_usable_folder(next: &mut Settings, current: &Settings) {
    if next.download_dir != current.download_dir && check_folder(&next.download_dir).is_err() {
        next.download_dir = current.download_dir.clone();
    }
}

fn check_folder(dir: &str) -> R<()> {
    let path = Path::new(dir);
    let fail = |e: std::io::Error| {
        if cfg!(target_os = "android")
            && e.kind() == std::io::ErrorKind::PermissionDenied
            && !shared_storage_writable()
        {
            "storage-access".to_string()
        } else {
            format!("folder-unwritable: {e}")
        }
    };
    std::fs::create_dir_all(path).map_err(fail)?;
    let probe = path.join(format!(".pawchive-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(fail)?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// Whether a file can be written in the system's download folder.
fn shared_storage_writable() -> bool {
    let Some(root) = crate::settings::download_root() else {
        return false;
    };
    let probe = root.join(format!(".pawchive-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// The folder a request will save to.
fn folder_of(core: &Core, options: &JobOverrides) -> String {
    options
        .download_dir
        .clone()
        .filter(|d| Path::new(d).is_absolute())
        .unwrap_or_else(|| core.settings().download_dir)
}

fn overrides_of(request: &JobRequest) -> &JobOverrides {
    match request {
        JobRequest::Posts { options, .. }
        | JobRequest::Refs { options, .. }
        | JobRequest::Creator { options, .. } => options,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedJob {
    job_id: String,
    /// The same download was already queued; nothing new was added.
    duplicate: bool,
}

#[tauri::command(async)]
pub fn create_job(core: State<'_, Core_>, request: JobRequest) -> R<CreatedJob> {
    check_folder(&folder_of(&core, overrides_of(&request)))?;
    let (job_id, duplicate) = core.engine.create_checked(request);
    Ok(CreatedJob { job_id, duplicate })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    url: String,
    job_id: Option<String>,
    error: Option<String>,
    /// Already in the queue; nothing new was added for this link.
    duplicate: bool,
}

/// Queues archive links and Patreon URLs through the same persistent Pawchive job engine.
#[tauri::command]
pub async fn queue_links(
    core: State<'_, Core_>,
    text: String,
    options: Option<JobOverrides>,
) -> R<Vec<BatchResult>> {
    let options = options.unwrap_or_default();
    check_folder(&folder_of(&core, &options))?;
    let mut results = Vec::new();
    let mut posts: Vec<(String, PostRef)> = Vec::new();
    let cancel = CancellationToken::new();

    for (url, page) in extract_links(&text) {
        match page {
            PageRef::Post {
                service,
                creator_id,
                post_id,
            } => posts.push((
                url,
                PostRef {
                    service,
                    creator_id,
                    post_id,
                },
            )),
            PageRef::Creator {
                service,
                creator_id,
                query,
                ..
            } => {
                let (id, duplicate) = core.engine.create_checked(JobRequest::Creator {
                    service,
                    creator_id,
                    query,
                    post_ids: None,
                    since: None,
                    until: None,
                    options: options.clone(),
                });
                results.push(BatchResult {
                    url,
                    job_id: Some(id),
                    error: None,
                    duplicate,
                });
            }
            PageRef::Patreon { url: patreon_url } => {
                match core.client.import_patreon_url(&patreon_url, &cancel).await {
                    Ok(import) if !import.posts.is_empty() => {
                        let creator = import.creator.map(|c| CreatorInfo {
                            service: "patreon".into(),
                            id: c.id,
                            name: c.name,
                        });
                        let selected = import
                            .posts
                            .into_iter()
                            .map(|post| SelectedPost {
                                post,
                                file_indexes: None,
                            })
                            .collect();
                        let (id, duplicate) = core.engine.create_checked(JobRequest::Posts {
                            title: None,
                            creator,
                            posts: selected,
                            options: options.clone(),
                        });
                        results.push(BatchResult {
                            url,
                            job_id: Some(id),
                            error: None,
                            duplicate,
                        });
                    }
                    Ok(_) => results.push(BatchResult {
                        url,
                        job_id: None,
                        error: Some("No accessible Patreon posts with downloadable media were found. Check the session and account access.".into()),
                        duplicate: false,
                    }),
                    Err(error) => results.push(BatchResult {
                        url,
                        job_id: None,
                        error: Some(error),
                        duplicate: false,
                    }),
                }
            }
            _ => results.push(BatchResult {
                url,
                job_id: None,
                error: Some("unsupported".into()),
                duplicate: false,
            }),
        }
    }

    let mut groups: Vec<(String, Vec<(String, PostRef)>)> = Vec::new();
    for (url, r) in posts {
        let key = format!("{}:{}", r.service, r.creator_id);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push((url, r)),
            None => groups.push((key, vec![(url, r)])),
        }
    }
    for (_, list) in groups {
        let refs: Vec<PostRef> = list.iter().map(|(_, r)| r.clone()).collect();
        let (id, duplicate) = core.engine.create_checked(JobRequest::Refs {
            title: None,
            creator: None,
            refs,
            options: options.clone(),
        });
        for (url, _) in list {
            results.push(BatchResult {
                url,
                job_id: Some(id.clone()),
                error: None,
                duplicate,
            });
        }
    }
    Ok(results)
}

#[tauri::command(async)]
pub fn list_jobs(core: State<'_, Core_>) -> Vec<JobSummary> {
    core.engine.summaries()
}

#[tauri::command(async)]
pub fn job_items(core: State<'_, Core_>, job_id: String) -> Vec<ItemView> {
    core.engine.items(&job_id)
}

#[tauri::command(async)]
pub fn job_action(core: State<'_, Core_>, job_id: String, action: JobAction) {
    core.engine.act(&job_id, action);
}

#[tauri::command(async)]
pub fn jobs_action_all(core: State<'_, Core_>, action: JobAction) {
    core.engine.act_all(action);
}

#[tauri::command(async)]
pub fn clear_finished(core: State<'_, Core_>) {
    core.engine.clear_finished();
}

#[tauri::command(async)]
pub fn retry_item(core: State<'_, Core_>, job_id: String, item_id: String) {
    core.engine.retry_item(&job_id, &item_id);
}

// ------------------------------------------------------------------ history

#[tauri::command(async)]
pub fn list_history(core: State<'_, Core_>) -> Vec<HistoryEntry> {
    core.store.list_history()
}

#[tauri::command(async)]
pub fn remove_history(core: State<'_, Core_>, ids: Vec<String>) -> R<()> {
    core.store.remove_history(&ids)
}

#[tauri::command(async)]
pub fn clear_history(core: State<'_, Core_>, also_known_files: bool) -> R<()> {
    core.store.clear_history(also_known_files)
}

#[tauri::command(async)]
pub fn export_history_csv(app: AppHandle, core: State<'_, Core_>, path: String) -> R<()> {
    write_text(&app, &path, &history_to_csv(&core.store.list_history()))
}

#[tauri::command(async)]
pub fn redownload(core: State<'_, Core_>, id: String) -> R<String> {
    let entry = core.store.get_history(&id).ok_or("not-found")?;
    check_folder(&core.settings().download_dir)?;
    if entry.refs.is_empty() {
        return Err("nothing-to-download".into());
    }
    Ok(core.engine.create(JobRequest::Refs {
        title: Some(entry.title),
        creator: entry.creator,
        refs: entry.refs,
        options: JobOverrides {
            mode: Some(entry.mode),
            skip_downloaded: Some(false),
            ..Default::default()
        },
    }))
}

#[tauri::command(async)]
pub fn library_counts(core: State<'_, Core_>) -> Counts {
    core.store.counts()
}

#[tauri::command(async)]
pub fn forget_known(core: State<'_, Core_>) -> R<()> {
    core.store.forget_known()
}

// ---------------------------------------------------------------- watchlist

#[tauri::command(async)]
pub fn list_watch(core: State<'_, Core_>) -> Vec<WatchEntry> {
    core.watcher.list()
}

#[tauri::command(async)]
pub fn add_watch(
    core: State<'_, Core_>,
    service: String,
    creator_id: String,
    name: String,
) -> R<bool> {
    core.watcher.add(&service, &creator_id, &name)
}

#[tauri::command(async)]
pub fn remove_watch(core: State<'_, Core_>, keys: Vec<String>) -> R<()> {
    core.watcher
        .update(|entries| entries.retain(|e| !keys.contains(&e.key)))
}

#[tauri::command(async)]
pub fn set_watch_auto(core: State<'_, Core_>, key: String, on: bool) -> R<()> {
    core.watcher.update(|entries| {
        if let Some(e) = entries.iter_mut().find(|e| e.key == key) {
            e.auto_download = on;
        }
    })
}

#[tauri::command(async)]
pub fn mark_watch_seen(
    core: State<'_, Core_>,
    key: Option<String>,
    ids: Option<Vec<String>>,
) -> R<()> {
    core.watcher.update(|entries| {
        for e in entries
            .iter_mut()
            .filter(|e| key.as_ref().is_none_or(|k| *k == e.key))
        {
            e.mark_seen(ids.as_deref());
        }
    })
}

#[tauri::command]
pub async fn check_watch(core: State<'_, Core_>, keys: Option<Vec<String>>) -> R<CheckReport> {
    let cancel = core.cancel.child_token();
    Ok(core.watcher.check(keys, &cancel).await)
}

/// Queues the new posts of one watched creator (or the given ones).
#[tauri::command(async)]
pub fn queue_watch_new(
    core: State<'_, Core_>,
    key: String,
    ids: Option<Vec<String>>,
) -> R<Option<String>> {
    check_folder(&core.settings().download_dir)?;
    // The posts are taken off the new ones in the same step they are read,
    // so two clicks, two windows or an automatic download queue them once.
    let (entry, ids) = core
        .watcher
        .update(|entries| {
            let e = entries.iter_mut().find(|e| e.key == key)?;
            let new: Vec<String> = e.new_posts.iter().map(|p| p.id.clone()).collect();
            let ids: Vec<String> = match ids {
                Some(asked) => asked.into_iter().filter(|id| new.contains(id)).collect(),
                None => new,
            };
            e.mark_seen(Some(&ids));
            Some((e.clone(), ids))
        })?
        .ok_or("not-found")?;
    Ok(core.watcher.queue(&entry, ids))
}

// ---------------------------------------------------------------- favorites

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteInput {
    service: String,
    creator_id: String,
    post_id: Option<String>,
    title: String,
    creator_name: Option<String>,
}

#[tauri::command(async)]
pub fn list_favorites(core: State<'_, Core_>) -> Vec<Favorite> {
    core.store.list_favorites()
}

#[tauri::command(async)]
pub fn add_favorite(core: State<'_, Core_>, input: FavoriteInput) -> R<Favorite> {
    let fav = match &input.post_id {
        Some(post_id) => Favorite::post(
            &input.service,
            &input.creator_id,
            post_id,
            &input.title,
            input.creator_name.as_deref(),
            now_ms(),
        ),
        None => Favorite::creator(&input.service, &input.creator_id, &input.title, now_ms()),
    };
    // Added once, also when two clicks arrive together.
    core.store.add_favorite(&fav)
}

#[tauri::command(async)]
pub fn update_favorite(core: State<'_, Core_>, key: String, title: String, note: String) -> R<()> {
    core.store
        .edit_favorite(&key, |fav| {
            fav.title = title.trim().chars().take(300).collect();
            fav.note = note.chars().take(2000).collect();
        })?
        .ok_or("not-found")?;
    Ok(())
}

#[tauri::command(async)]
pub fn remove_favorites(core: State<'_, Core_>, keys: Vec<String>) -> R<()> {
    core.store.remove_favorites(&keys)
}

#[tauri::command(async)]
pub fn queue_favorites(core: State<'_, Core_>, keys: Vec<String>) -> R<Vec<String>> {
    check_folder(&core.settings().download_dir)?;
    let favorites = core.store.list_favorites();
    let mut jobs = Vec::new();
    for fav in favorites.into_iter().filter(|f| keys.contains(&f.key)) {
        let id = match (&fav.kind, &fav.post_id) {
            (FavoriteKind::Post, Some(post_id)) => core.engine.create(JobRequest::Refs {
                title: Some(fav.title.clone()),
                creator: fav.creator_name.clone().map(|name| CreatorInfo {
                    service: fav.service.clone(),
                    id: fav.creator_id.clone(),
                    name,
                }),
                refs: vec![PostRef {
                    service: fav.service.clone(),
                    creator_id: fav.creator_id.clone(),
                    post_id: post_id.clone(),
                }],
                options: JobOverrides::default(),
            }),
            _ => core.engine.create(JobRequest::Creator {
                service: fav.service.clone(),
                creator_id: fav.creator_id.clone(),
                query: None,
                post_ids: None,
                since: None,
                until: None,
                options: JobOverrides::default(),
            }),
        };
        let at = now_ms();
        core.store
            .edit_favorite(&fav.key, |f| f.last_downloaded_at = Some(at))?;
        jobs.push(id);
    }
    Ok(jobs)
}

/// One link per line, with the title after a tab (KemonoDownloader's format).
#[tauri::command(async)]
pub fn export_favorites(app: AppHandle, core: State<'_, Core_>, path: String) -> R<u32> {
    let favorites = core.store.list_favorites();
    let text: String = favorites
        .iter()
        .map(|f| format!("{}\t{}\n", f.url(), f.title.replace(['\t', '\n'], " ")))
        .collect();
    write_text(&app, &path, &text)?;
    Ok(favorites.len() as u32)
}

#[tauri::command(async)]
pub fn import_favorites(app: AppHandle, core: State<'_, Core_>, path: String) -> R<u32> {
    let text = read_text(&app, &path)?;
    // Also the ones added from this file: a link listed twice counts once.
    let mut existing: std::collections::HashSet<String> = core
        .store
        .list_favorites()
        .into_iter()
        .map(|f| f.key)
        .collect();
    let mut added = 0;
    for line in text.lines() {
        let (link, title) = line.split_once('\t').unwrap_or((line, ""));
        let fav = match parse_page_url(link) {
            PageRef::Post {
                service,
                creator_id,
                post_id,
            } => {
                let title = if title.trim().is_empty() {
                    post_id.clone()
                } else {
                    title.trim().to_string()
                };
                Favorite::post(&service, &creator_id, &post_id, &title, None, now_ms())
            }
            PageRef::Creator {
                service,
                creator_id,
                ..
            } => {
                let title = if title.trim().is_empty() {
                    creator_id.clone()
                } else {
                    title.trim().to_string()
                };
                Favorite::creator(&service, &creator_id, &title, now_ms())
            }
            _ => continue,
        };
        if !existing.insert(fav.key.clone()) {
            continue;
        }
        core.store.put_favorite(&fav)?;
        added += 1;
    }
    Ok(added)
}

// --------------------------------------------------------------------- logs

#[tauri::command(async)]
pub fn get_logs(core: State<'_, Core_>) -> Vec<LogEntry> {
    core.log.entries()
}

#[tauri::command(async)]
pub fn clear_logs(core: State<'_, Core_>) {
    core.log.clear();
}

#[tauri::command(async)]
pub fn export_logs(app: AppHandle, core: State<'_, Core_>, path: String) -> R<()> {
    write_text(&app, &path, &core.log.export_text())
}

// -------------------------------------------------------------------- files

#[tauri::command]
pub async fn open_path(app: AppHandle, path: String) -> R<()> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err("missing".into());
    }
    // Only folders: opening a file would run it, and the interface never
    // needs that (files are shown in their folder instead).
    if !p.is_dir() {
        return Err("not-a-folder".into());
    }
    open_folder(&app, &path).await
}

/// A folder in the system's file manager.
async fn open_folder(app: &AppHandle, path: &str) -> R<()> {
    #[cfg(target_os = "android")]
    return crate::android::open_folder(app, path).await;
    #[cfg(not(target_os = "android"))]
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Shows a file in the file manager; falls back to the nearest folder that
/// still exists when it was moved or deleted. Android's file managers
/// cannot point at a file, so there its folder opens.
#[tauri::command]
pub async fn reveal_path(app: AppHandle, path: String) -> R<bool> {
    let p = PathBuf::from(&path);
    // The app's own files on Android (a crash report) are out of reach of
    // any file manager: a text file opens by itself instead.
    #[cfg(target_os = "android")]
    if p.is_file() && !crate::settings::in_shared_storage(&path) {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if !(name.starts_with("crash-") && name.ends_with(".txt")) {
            return Err("not-in-storage".into());
        }
        crate::android::open_file(&app, &path).await?;
        return Ok(true);
    }
    if p.exists() && !cfg!(target_os = "android") {
        return app
            .opener()
            .reveal_item_in_dir(&p)
            .map(|_| true)
            .map_err(|e| e.to_string());
    }
    let mut dir: Option<&Path> = if p.is_dir() {
        Some(p.as_path())
    } else {
        p.parent()
    };
    while let Some(d) = dir {
        if d.is_dir() {
            open_folder(&app, &d.to_string_lossy()).await?;
            return Ok(p.exists());
        }
        dir = d.parent();
    }
    Err("missing".into())
}

#[tauri::command(async)]
pub fn path_exists(path: String) -> bool {
    Path::new(&path).exists()
}

#[tauri::command(async)]
pub fn ensure_dir(path: String) -> R<()> {
    // Also writable: a folder typed on Android may exist and still be
    // closed to apps.
    check_folder(&path)
}

#[tauri::command(async)]
pub fn write_text_file(app: AppHandle, path: String, text: String) -> R<()> {
    // Exports only: never anything that could be run. A `content://`
    // address comes from Android's save dialog, which named the file.
    if !is_content_uri(&path) {
        has_extension(&path, &["csv", "json", "txt", "log"])?;
    }
    write_text(&app, &path, &text)
}

fn has_extension(path: &str, allowed: &[&str]) -> R<()> {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if allowed.contains(&ext.as_str()) {
        Ok(())
    } else {
        Err("file-type".into())
    }
}

#[tauri::command(async)]
pub fn read_text_file(app: AppHandle, path: String) -> R<String> {
    if !is_content_uri(&path) {
        has_extension(&path, &["txt", "csv", "md", "html", "htm", "json", "log"])?;
    }
    read_text(&app, &path)
}

/// A text file on disk, refused when bigger than MAX_TEXT_FILE (as Android's
/// reading of picked files is), so a wrong file picked cannot fill memory.
fn read_local_text(path: &str) -> R<String> {
    // Codes the window puts in words; anything else as the system says it.
    let reason = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::InvalidData => "not-text".to_string(),
        _ => e.to_string(),
    };
    let meta = std::fs::metadata(path).map_err(reason)?;
    if meta.len() > MAX_TEXT_FILE {
        return Err("too-large".into());
    }
    std::fs::read_to_string(path).map_err(reason)
}

/// Text files read for imports are at most this big.
const MAX_TEXT_FILE: u64 = 8 * 1024 * 1024;

/// A `content://` address from Android's file picker instead of a path.
fn is_content_uri(path: &str) -> bool {
    cfg!(target_os = "android") && path.starts_with("content://")
}

/// Writes an export to a path, or on Android to where the save dialog
/// pointed.
fn write_text(app: &AppHandle, path: &str, text: &str) -> R<()> {
    #[cfg(target_os = "android")]
    if is_content_uri(path) {
        return crate::android::write_uri(app, path, text);
    }
    let _ = app;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// A text file without the byte order mark Windows editors put in front
/// (Notepad saves one): JSON would not parse and the first line of a list
/// would not match.
fn read_text(app: &AppHandle, path: &str) -> R<String> {
    #[cfg(target_os = "android")]
    let text = if is_content_uri(path) {
        crate::android::read_uri(app, path)?
    } else {
        read_local_text(path)?
    };
    #[cfg(not(target_os = "android"))]
    let text = {
        let _ = app;
        read_local_text(path)?
    };
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

// ---------------------------------------------------------------- platform

/// Links shared to the app or opened with it before the interface was
/// listening; after this call they come as `open-links` events (Android).
#[tauri::command(async)]
pub fn take_opened_links(app: AppHandle) -> Vec<String> {
    #[cfg(target_os = "android")]
    if let Some(links) = tauri::Manager::try_state::<crate::android::OpenedLinks>(&app) {
        return links.take();
    }
    let _ = app;
    Vec::new()
}

/// The first-run setup screen was finished.
#[tauri::command(async)]
pub fn finish_setup(core: State<'_, Core_>) -> R<()> {
    core.finish_setup()
}

/// Whether downloads may be written to shared storage (always on desktop).
#[tauri::command]
pub async fn storage_access(app: AppHandle) -> R<bool> {
    #[cfg(target_os = "android")]
    return crate::android::storage_granted(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(true)
    }
}

/// Asks Android for access to shared storage; true once it is granted.
#[tauri::command]
pub async fn request_storage_access(app: AppHandle) -> R<bool> {
    #[cfg(target_os = "android")]
    return crate::android::request_storage(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(true)
    }
}

/// Whether links of the supported sites open the app (always on desktop,
/// where the links are not handled).
#[tauri::command]
pub async fn link_access(app: AppHandle) -> R<bool> {
    #[cfg(target_os = "android")]
    return crate::android::links_granted(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(true)
    }
}

/// Android's "Open by default" page of the app, where the site links can be
/// sent to the app.
#[tauri::command]
pub async fn open_link_settings(app: AppHandle) -> R<()> {
    #[cfg(target_os = "android")]
    return crate::android::open_link_settings(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err("not-supported".into())
    }
}

/// Android's notification settings of the app, for when the permission
/// prompt was declined too often to be shown again.
#[tauri::command]
pub async fn open_notification_settings(app: AppHandle) -> R<()> {
    #[cfg(target_os = "android")]
    return crate::android::open_notification_settings(&app).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Err("not-supported".into())
    }
}

/// The color behind Android's status and navigation bars, and whether their
/// icons should be light (on a dark theme). Nothing elsewhere.
#[tauri::command]
pub async fn set_system_bars(app: AppHandle, dark: bool, color: String) -> R<()> {
    let valid = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return Err("invalid-color".into());
    }
    #[cfg(target_os = "android")]
    return crate::android::set_system_bars(&app, dark, &color).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, dark);
        Ok(())
    }
}

// ------------------------------------------------------------------ updates

#[tauri::command]
pub async fn check_updates(core: State<'_, Core_>) -> R<UpdateInfo> {
    Ok(updates::check(&core.client.http()).await)
}
