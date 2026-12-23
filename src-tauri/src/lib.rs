mod db;
mod dom_agent;
mod bilibili_rank;
mod browser_agent;
mod daily_briefing;
mod newshub;
mod ai;
mod cctv;
mod feeds;
mod hotlists;
mod linuxdo;
mod models;
mod network;
mod openalex;
mod opml;
mod platforms;
mod rag;
mod translate;
#[cfg(test)]
mod adapter_tests;

use crate::{
    db::Database,
    feeds::FetchResult,
    models::*,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tauri::{
    webview::{Color, NewWindowFeatures, NewWindowResponse, PageLoadEvent, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindowBuilder,
};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};
use std::process::Command;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

const SCHEDULER_TICK: Duration = Duration::from_secs(60);
const MAX_REFRESH_CONCURRENCY: usize = 8;
const EMBEDDED_TRANSLATION_SCRIPT: &str = include_str!("embedded_translation.js");

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum EmbeddedTranslationStatus {
    Off,
    Loading,
    On,
}

#[derive(Clone, serde::Serialize)]
struct EmbeddedTranslationEvent {
    state: EmbeddedTranslationStatus,
    message: Option<String>,
}

fn emit_embedded_translation(
    app: &AppHandle,
    state: EmbeddedTranslationStatus,
    message: Option<String>,
) -> Result<(), String> {
    app.emit_to("main", "site-translation-state", EmbeddedTranslationEvent { state, message })
        .map_err(|_| "无法更新网页翻译状态".to_owned())
}

fn flaresolverr_executable(local: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut roots = vec![local.to_path_buf()];
    if let Some(parent) = local.parent() {
        roots.push(parent.to_path_buf());
    }
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
        roots.push(local_appdata.join("mudu"));
        roots.push(local_appdata.join("mudu").join("flaresolverr"));
    }
    for root in roots {
        let candidates = [
            root.join("flaresolverr").join("flaresolverr.exe"),
            root.join("flaresolverr.exe"),
        ];
        if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
            return Some(path);
        }
    }
    None
}

fn start_bundled_flaresolverr(local: &std::path::Path) {
    let Some(executable) = flaresolverr_executable(local) else { return };
    let host = "127.0.0.1:8191";
    if std::net::TcpStream::connect(host).is_ok() {
        return;
    }
    let working_dir = executable.parent().unwrap_or_else(|| std::path::Path::new("."));
    #[cfg(target_os = "windows")]
    let result = Command::new(&executable)
        .current_dir(working_dir)
        .creation_flags(0x08000000)
        .spawn();
    #[cfg(not(target_os = "windows"))]
    let result = Command::new(&executable).current_dir(working_dir).spawn();
    if let Err(error) = result {
        eprintln!("无法启动内置 FlareSolverr：{error}");
    }
}

#[derive(Clone)]
struct AppState {
    db: Database,
    locks: RefreshLocks,
    limiter: Arc<Semaphore>,
    rag: rag::RagEngine,
}

/// Remember visibility even before the native child webview exists, so a
/// pending creation cannot show over a dialog that has just opened.
#[derive(Default)]
struct EmbeddedSiteVisibility(Mutex<bool>);

/// One background refresh task per subscription: manual refreshes and the
/// scheduler share these locks so a source is never fetched twice at once.
/// Clones share the same underlying locks through `Arc`.
#[derive(Default)]
struct RefreshLocks(Mutex<HashMap<i64, Arc<AsyncMutex<()>>>>);

impl Clone for RefreshLocks {
    fn clone(&self) -> Self {
        Self(Mutex::new(
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        ))
    }
}

impl RefreshLocks {
    fn lock_for(&self, id: i64) -> Arc<AsyncMutex<()>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id)
            .or_default()
            .clone()
    }

    fn try_lock_for(&self, id: i64) -> Option<OwnedMutexGuard<()>> {
        self.lock_for(id).try_lock_owned().ok()
    }
}

async fn acquire_permit(state: &AppState) -> Result<OwnedSemaphorePermit, String> {
    state
        .limiter
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "刷新服务已停止".to_owned())
}

/// Fetch one subscription and record the outcome. Returns whether new or
/// changed content was stored. Failures are always persisted so the sidebar
/// can show the reason, and the next attempt follows the backoff schedule.
async fn run_refresh(state: &AppState, app: &AppHandle, source: Source) -> Result<bool, String> {
    let _permit = acquire_permit(state).await?;
    let _ = app.emit("refresh-progress", serde_json::json!({
        "id": source.id,
        "state": "refreshing",
    }));
    let result = fetch_source(&source, Some(app)).await;
    drop(_permit);
    let id = source.id;
    let emit_outcome = |app: &AppHandle, ok: bool, error: Option<&str>| {
        let mut value = serde_json::json!({ "id": id, "state": if ok { "success" } else { "failed" } });
        if let Some(error) = error {
            value["error"] = serde_json::Value::String(error.to_owned());
        }
        let _ = app.emit("refresh-progress", value);
    };
    match result {
        Ok(FetchResult::NotModified { etag, last_modified }) => {
            state
                .db
                .call(move |connection| {
                    db::mark_refreshed(connection, id, etag.as_deref(), last_modified.as_deref())
                })
                .await?;
            emit_outcome(app, true, None);
            Ok(false)
        }
        Ok(FetchResult::Updated {
            url,
            title,
            site_url,
            entries,
            etag,
            last_modified,
        }) => {
            let previous_url = source.url;
            let store = state.db.call(move |connection| {
                db::store_entries(
                    connection,
                    id,
                    &title,
                    site_url.as_deref(),
                    &entries,
                    etag.as_deref(),
                    last_modified.as_deref(),
                )?;
                if url != previous_url {
                    db::retarget_source(connection, id, &url)?;
                }
                Ok(())
            });
            match store.await {
                Ok(()) => {
                    let _ = app.emit("library-updated", ());
                    emit_outcome(app, true, None);
                    Ok(true)
                }
                Err(error) => {
                    let failures = source.failures;
                    let brief = error.clone();
                    state
                        .db
                        .call(move |connection| db::mark_failure(connection, id, &brief, failures))
                        .await?;
                    emit_outcome(app, false, Some(&error));
                    Err(error)
                }
            }
        }
        Err(error) => {
            let failures = source.failures;
            let brief = error.clone();
            state
                .db
                .call(move |connection| db::mark_failure(connection, id, &brief, failures))
                .await?;
            emit_outcome(app, false, Some(&error));
            Err(error)
        }
    }
}

async fn fetch_source(source: &Source, app: Option<&AppHandle>) -> Result<FetchResult, String> {
    let etag = source.etag.as_deref();
    let modified = source.last_modified.as_deref();
    match source.kind.as_str() {
        "github" | "hackernews" => platforms::fetch_source(
            &source.kind, &source.url, etag, modified, source.allow_private_network,
        ).await,
        "newsnow" => hotlists::fetch_source(
            &source.url, etag, modified, source.allow_private_network,
        ).await,
        "linuxdo" => linuxdo::fetch_source(
            &source.url, source.flaresolverr_url.as_deref(), etag, modified, source.allow_private_network, app,
        ).await,
        "cctv" => cctv::fetch_source(
            &source.url, etag, modified, source.allow_private_network,
        ).await,
        "openalex" => openalex::fetch_source(
            &source.url, etag, modified, source.allow_private_network,
        ).await,
        "rss" | "bilibili" => feeds::fetch_feed(
            &source.url, etag, modified, source.allow_private_network,
        ).await,
        _ => Err("未知的订阅类型，请检查来源设置".into()),
    }
}

async fn refresh_locked(state: &AppState, app: &AppHandle, source: Source) -> Result<bool, String> {
    let lock = state.locks.lock_for(source.id);
    let _guard = lock.lock().await;
    run_refresh(state, app, source).await
}

/// Refresh sources whose scheduled time has come. The first tick fires
/// immediately, so overdue sources are caught up right after launch.
async fn scheduler(state: AppState, app: AppHandle) {
    let mut ticker = tokio::time::interval(SCHEDULER_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        let due = match state.db.call(|connection| db::sources(connection, true)).await {
            Ok(list) => list,
            Err(_) => continue,
        };
        for source in due {
            let Some(guard) = state.locks.try_lock_for(source.id) else {
                continue;
            };
            let task_state = state.clone();
            let task_app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _guard = guard;
                let _ = run_refresh(&task_state, &task_app, source).await;
            });
        }
    }
}

#[tauri::command]
async fn has_linuxdo_boards(state: State<'_, AppState>) -> Result<bool, String> {
    state.db.call(|connection| db::has_linuxdo_boards(connection)).await
}

#[tauri::command]
async fn get_source_health(state: State<'_, AppState>) -> Result<Vec<SourceHealth>, String> {
    state.db.call(|conn| db::source_health(conn)).await
}

#[tauri::command]
async fn get_library(state: State<'_, AppState>) -> Result<Library, String> {
    state.db.call(|connection| db::library(connection)).await
}

#[tauri::command]
async fn list_entries(state: State<'_, AppState>, query: EntryQuery) -> Result<EntryPage, String> {
    state.db.call(move |connection| db::list_entries(connection, query)).await
}

/// Small, privacy-filtered digest for the in-app AI assistant. It intentionally
/// excludes URLs, full article bodies, API keys, and local file paths.
#[tauri::command]
async fn ai_recent_entries(state: State<'_, AppState>) -> Result<Vec<AiEntryDigest>, String> {
    state.db.call(|connection| {
        let page = db::list_entries(
            connection,
            EntryQuery {
                view: "all".into(),
                ..EntryQuery::default()
            },
        )?;
        Ok(page
            .items
            .into_iter()
            .take(30)
            .filter_map(|entry| {
                match db::entry(connection, entry.id) {
                    Ok(full) => {
                        let content_excerpt = crate::ai::plain_text_excerpt(
                            full.content_html.as_deref().unwrap_or(""),
                            600,
                        );
                        Some(AiEntryDigest {
                            id: full.id,
                            source_title: full.source_title,
                            author: full.author,
                            title: full.title,
                            published_at: full.published_at,
                            read: full.read,
                            summary: full.summary,
                            content_excerpt,
                        })
                    }
                    Err(_) => None,
                }
            })
            .collect())
    }).await
}

#[tauri::command]
async fn get_entry(state: State<'_, AppState>, id: i64) -> Result<Entry, String> {
    let (mut entry, needs_body) = state.db.call(move |connection| {
        let entry = db::entry(connection, id)?;
        let needs_body = !entry.link_only && db::cctv_article_needs_body(connection, id)?;
        Ok((entry, needs_body))
    }).await?;
    if needs_body {
        if let Some(html) = cctv::fetch_article(&entry.url).await {
            return state.db.call(move |connection| {
                db::store_cctv_article_body(connection, id, &entry.url, &html)
            }).await;
        }
        let preview = feeds::escape_html(&entry.summary);
        entry.content_html = Some(format!(
            "<p>{preview}</p><p>暂未获取到正文，可打开原文查看。</p>"
        ));
    }
    Ok(entry)
}

#[tauri::command]
async fn update_entry_state(
    state: State<'_, AppState>,
    id: i64,
    patch: StatePatch,
) -> Result<(), String> {
    state.db.call(move |connection| db::update_state(connection, id, patch)).await
}

#[tauri::command]
async fn save_progress(
    state: State<'_, AppState>,
    id: i64,
    position: f64,
    duration: f64,
) -> Result<(), String> {
    if !position.is_finite() || !duration.is_finite() || position < 0.0 || duration < 0.0 {
        return Err("播放进度数值无效".into());
    }
    state
        .db
        .call(move |connection| db::save_progress(connection, id, position, duration))
        .await
}

#[tauri::command]
async fn delete_subscription(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.call(move |connection| db::delete_source(connection, id)).await
}

fn parse_uploader_uid(input: &str) -> Option<String> {
    let value = input.trim();
    if !value.is_empty() && value.chars().all(|byte| byte.is_ascii_digit()) {
        return Some(value.to_owned());
    }
    let with_scheme = if value.contains("://") {
        value.to_owned()
    } else {
        format!("https://{value}")
    };
    let url = url::Url::parse(&with_scheme).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if host != "space.bilibili.com" && !host.ends_with(".bilibili.com") {
        return None;
    }
    let segment = url.path_segments()?.next()?.to_owned();
    if !segment.is_empty() && segment.chars().all(|byte| byte.is_ascii_digit()) {
        Some(segment)
    } else {
        None
    }
}

fn resolve_rsshub_url(instance: &str, route: &str) -> Result<String, String> {
    if instance.trim().contains('#') {
        return Err("RSSHub 实例地址不能包含查询参数或片段，请填写实例根地址".into());
    }
    let base = network::validated_url(instance)?;
    if base.query().is_some() {
        return Err("RSSHub 实例地址不能包含查询参数或片段，请填写实例根地址".into());
    }
    let route = route.trim();
    let path = route.split('?').next().unwrap_or_default();
    if !route.starts_with('/')
        || route.starts_with("//")
        || route.contains('\\')
        || route.contains('#')
        || route.chars().any(|character| character.is_whitespace() || character.is_control())
        || path.trim_matches('/').is_empty()
        || path.split('/').any(|segment| {
            matches!(segment.to_ascii_lowercase().replace("%2e", ".").as_str(), "." | "..")
        })
    {
        return Err("请填写以 / 开头的 RSSHub 路由，例如 /github/trending/daily/any".into());
    }
    let url = format!("{}{route}", base.as_str().trim_end_matches('/'));
    Ok(network::validated_url(&url)?.to_string())
}

fn resolve_new_source(input: &AddSubscription) -> Result<(String, String), String> {
    let given_title = input
        .title
        .as_ref()
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty());
    match input.kind.as_str() {
        "github" | "hackernews" => {
            let (url, title) = platforms::resolve_source(&input.kind, &input.url)?;
            Ok((url, given_title.unwrap_or(title)))
        }
        "newsnow" => {
            let (url, title) = hotlists::resolve_source(
                &input.url, input.api_base_url.as_deref().unwrap_or(hotlists::DEFAULT_INSTANCE),
            )?;
            Ok((url, given_title.unwrap_or(title)))
        }
        "linuxdo" => {
            let (url, title) = linuxdo::resolve_source(&input.url, input.title.as_deref())?;
            Ok((url, given_title.unwrap_or(title)))
        }
        "cctv" => {
            let (url, title) = cctv::resolve_source(&input.url, input.title.as_deref())?;
            Ok((url, given_title.unwrap_or(title)))
        }
        "openalex" => {
            let (url, title) = openalex::resolve_source(&input.url, input.title.as_deref())?;
            Ok((url, given_title.unwrap_or(title)))
        }
        "rss" => {
            let mut url = feeds::resolve_source_url(&input.url)?;
            if linuxdo::is_linuxdo(url.as_str()) {
                url = url::Url::parse(&linuxdo::rss_url(input.url.trim())?)
                    .map_err(|_| "LINUX DO 订阅地址无效".to_owned())?;
            }
            let title = given_title
                .unwrap_or_else(|| {
                    if url.as_str() == feeds::JUYA_FEED_URL {
                        "橘鸦 AI 早报".to_owned()
                    } else if linuxdo::is_linuxdo(url.as_str()) {
                        "LINUX DO".to_owned()
                    } else if let Some(title) = newshub::feed_title(&url) {
                        title
                    } else {
                        url.host_str().unwrap_or("未命名订阅").to_owned()
                    }
                });
            Ok((url.to_string(), title))
        }
        "rsshub" => {
            let url = resolve_rsshub_url(
                input.rsshub_url.as_deref().unwrap_or("https://rsshub.app"),
                &input.url,
            )?;
            let title = given_title.unwrap_or_else(|| format!("RSSHub {}", input.url.trim()));
            Ok((url, title))
        }
        "bilibili" => {
            let uid =
                parse_uploader_uid(&input.url).ok_or("请粘贴有效的 UP 主主页链接或纯数字 UID")?;
            let base = network::validated_url(
                input.rsshub_url.as_deref().unwrap_or("https://rsshub.app"),
            )?;
            let url = format!(
                "{}/bilibili/user/video/{uid}",
                base.as_str().trim_end_matches('/')
            );
            let url = network::validated_url(&url)?;
            let title =
                given_title.unwrap_or_else(|| format!("B 站 UP 主 {uid}"));
            Ok((url.to_string(), title))
        }
        _ => Err("未知的订阅类型".into()),
    }
}

#[tauri::command]
async fn add_subscription(
    state: State<'_, AppState>,
    input: AddSubscription,
) -> Result<Subscription, String> {
    let (url, title) = resolve_new_source(&input)?;
    let kind = if input.kind == "rsshub" {
        "rss".to_owned()
    } else if input.kind == "rss" && linuxdo::is_linuxdo(&url) {
        "linuxdo".to_owned()
    } else {
        input.kind
    };
    let mut folder = input.folder.trim().to_owned();
    if kind == "linuxdo" && folder.is_empty() {
        folder = "LINUX DO RSS".to_owned();
    }
    let allow_private = input.allow_private_network;
    let link_only = input.link_only;
    let flaresolverr_url = input.flaresolverr_url.filter(|value| !value.trim().is_empty()).map(|value| value.trim().to_owned());
    let id = state
        .db
        .call(move |connection| {
            let (id, _) = db::insert_source(
                connection,
                &title,
                &url,
                &kind,
                &folder,
                allow_private,
                link_only,
                flaresolverr_url.as_deref(),
            )?;
            Ok(id)
        })
        .await?;
    state.db.call(move |connection| db::subscription(connection, id)).await
}

#[tauri::command]
async fn set_subscription_link_only(
    state: State<'_, AppState>,
    id: i64,
    link_only: bool,
) -> Result<(), String> {
    state
        .db
        .call(move |connection| db::set_link_only(connection, id, link_only))
        .await
}

#[tauri::command]
async fn update_subscription(
    state: State<'_, AppState>,
    id: i64,
    patch: crate::models::UpdateSubscription,
) -> Result<crate::models::Subscription, String> {
    state.db.call(move |connection| db::update_subscription(connection, id, patch)).await?;
    state.db.call(move |connection| db::subscription(connection, id)).await
}

#[tauri::command]
async fn refresh_subscription(
    state: State<'_, AppState>,
    app: AppHandle,
    id: i64,
) -> Result<crate::models::RefreshResult, String> {
    let source = state.db.call(move |connection| db::source_by_id(connection, id)).await?;
    let title = state.db.call(move |connection| db::subscription_title(connection, id)).await.unwrap_or_default();
    let result = refresh_locked(state.inner(), &app, source).await;
    Ok(crate::models::RefreshResult {
        outcomes: vec![crate::models::RefreshOutcome {
            id,
            title,
            ok: result.is_ok(),
            error: result.err(),
        }],
    })
}

#[tauri::command]
async fn refresh_all(state: State<'_, AppState>, app: AppHandle) -> Result<RefreshReport, String> {
    let sources = state.db.call(|connection| db::sources(connection, false)).await?;
    let mut tasks = tokio::task::JoinSet::new();
    for source in sources {
        let title = state.db.call(move |connection| db::subscription_title(connection, source.id)).await.unwrap_or_default();
        let task_state = state.inner().clone();
        let task_app = app.clone();
        tasks.spawn(async move { (source.id, title, refresh_locked(&task_state, &task_app, source).await) });
    }
    let mut report = RefreshReport::default();
    while let Some(outcome) = tasks.join_next().await {
        match outcome {
            Ok((id, title, Ok(_))) => {
                report.updated += 1;
                report.outcomes.push(crate::models::RefreshOutcome { id, title, ok: true, error: None });
            }
            Ok((id, title, Err(error))) => {
                report.failed += 1;
                report.outcomes.push(crate::models::RefreshOutcome { id, title, ok: false, error: Some(error) });
            }
            Err(_) => {
                report.failed += 1;
                report.outcomes.push(crate::models::RefreshOutcome {
                    id: 0, title: "刷新任务".into(), ok: false, error: Some("刷新任务异常中断".into()),
                });
            }
        }
    }
    Ok(report)
}

#[tauri::command]
async fn open_bilibili_player(app: AppHandle, bvid: String, page: u32) -> Result<(), String> {
    if !feeds::valid_bvid(&bvid) {
        return Err("B 站视频编号无效".into());
    }
    let page = page.clamp(1, 9999);
    let url = url::Url::parse(&format!(
        "https://player.bilibili.com/player.html?bvid={bvid}&page={page}&autoplay=1"
    ))
    .map_err(|_| "播放器地址无效".to_owned())?;
    let label = format!("bilibili-{bvid}");
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(url))
        .title("B 站播放器")
        .inner_size(1080.0, 680.0)
        .min_inner_size(560.0, 380.0)
        .build()
        .map_err(|error| format!("无法打开播放器窗口 · {error}"))?;
    Ok(())
}

#[tauri::command]
async fn open_external(url: String) -> Result<(), String> {
    let target = network::validated_navigation_url(&url)?;
    open::that(target.as_str()).map_err(|error| format!("无法打开系统浏览器 · {error}"))
}

fn embedded_site_bounds(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Option<tauri::Rect>, String> {
    if [x, y, width, height]
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return Err("内嵌区域坐标或尺寸无效".into());
    }
    if width == 0.0 || height == 0.0 {
        return Ok(None);
    }
    if width < 50.0 || height < 50.0 {
        return Err("内嵌区域尺寸无效".into());
    }
    Ok(Some(tauri::Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new(width, height).into(),
    }))
}

fn sync_embedded_site_visibility(app: &AppHandle, requested: Option<bool>) -> Result<(), String> {
    let state = app.state::<EmbeddedSiteVisibility>();
    let mut visible = state.inner().0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(requested) = requested {
        *visible = requested;
    }
    if let Some(webview) = app.get_webview("site-embed") {
        if *visible {
            webview
                .show()
                .map_err(|error| format!("无法显示内嵌浏览器 · {error}"))?;
        } else {
            webview
                .hide()
                .map_err(|error| format!("无法隐藏内嵌浏览器 · {error}"))?;
        }
    }
    Ok(())
}

/// Show/hide the existing page without navigating or losing its reading state.
#[tauri::command]
async fn set_embedded_site_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    sync_embedded_site_visibility(&app, Some(visible))
}

/// Embed a native browser webview over the reader panel for link-only
/// sources (leaderboards and aggregators). Its remote IPC capability allows
/// only bounded translation requests and translation status reporting.
/// Async commands are required on Windows: synchronous add_child deadlocks.
#[tauri::command]
async fn show_embedded_site(
    app: AppHandle,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let bounds = embedded_site_bounds(x, y, width, height)?
        .ok_or("内嵌区域尺寸无效")?;
    let target = network::validated_navigation_url(&url)?;
    let window = app.get_window("main").ok_or("主窗口不存在")?;
    let emitter = app.clone();
    let _ = emitter.emit("site-embed-loading", ());
    let page_load = {
        let emitter = emitter.clone();
        move |_webview: tauri::Webview<tauri::Wry>, payload: tauri::webview::PageLoadPayload| {
            if matches!(payload.event(), PageLoadEvent::Started) {
                let _ = emit_embedded_translation(&emitter, EmbeddedTranslationStatus::Off, None);
            }
            let event = match payload.event() {
                PageLoadEvent::Started => "site-embed-loading",
                PageLoadEvent::Finished => "site-embed-loaded",
            };
            let _ = emitter.emit(event, ());
        }
    };
    if let Some(existing) = app.get_webview("site-embed") {
        existing
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整内嵌浏览器区域 · {error}"))?;
        existing
            .navigate(target)
            .map_err(|error| format!("无法加载页面 · {error}"))?;
        return sync_embedded_site_visibility(&app, None);
    }
    let webview = window
        .add_child(
            WebviewBuilder::new("site-embed", WebviewUrl::External(target))
                .background_color(Color(23, 23, 23, 255))
                .focused(false)
                .zoom_hotkeys_enabled(true)
                .initialization_script(EMBEDDED_TRANSLATION_SCRIPT)
                .on_page_load(page_load)
                .on_new_window(handle_embedded_new_window),
            bounds.position,
            // Child WebviewBuilder has no initially-hidden option. Keep it
            // zero-sized until the latest visibility request is applied.
            LogicalSize::new(0.0, 0.0),
        )
        .map_err(|error| format!("无法创建内嵌浏览器 · {error}"))?;
    sync_embedded_site_visibility(&app, None)?;
    webview
        .set_bounds(bounds)
        .map_err(|error| format!("无法调整内嵌浏览器区域 · {error}"))?;
    Ok(())
}

/// Sync the embedded webview with the reader panel's measured layout.
#[tauri::command]
async fn position_embedded_site(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let Some(bounds) = embedded_site_bounds(x, y, width, height)? else {
        return Ok(());
    };
    if let Some(webview) = app.get_webview("site-embed") {
        webview
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整内嵌浏览器区域 · {error}"))?;
    }
    Ok(())
}

fn handle_embedded_new_window<R: tauri::Runtime>(
    url: url::Url,
    _features: NewWindowFeatures,
) -> NewWindowResponse<R> {
    if let Ok(target) = network::validated_navigation_url(url.as_str()) {
        let _ = open::that(target.as_str());
    }
    NewWindowResponse::Deny
}

/// Persistent dedicated webview for the LINUX DO tab so switching to other
/// categories (e.g. 开发社区) and back preserves login state, open thread, and scroll.
#[tauri::command]
async fn show_linuxdo_site(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let bounds = embedded_site_bounds(x, y, width, height)?
        .ok_or("内嵌区域尺寸无效")?;
    if let Some(existing) = app.get_webview("linuxdo-embed") {
        existing
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整 LINUX DO 区域 · {error}"))?;
        existing
            .show()
            .map_err(|error| format!("无法显示 LINUX DO · {error}"))?;
        return Ok(());
    }
    let target = network::validated_navigation_url("https://linux.do/")?;
    let window = app.get_window("main").ok_or("主窗口不存在")?;
    let emitter = app.clone();
    let webview = window
        .add_child(
            WebviewBuilder::new("linuxdo-embed", WebviewUrl::External(target))
                .background_color(Color(23, 23, 23, 255))
                .focused(false)
                .zoom_hotkeys_enabled(true)
                .on_page_load(move |_webview, payload| {
                    let _ = emitter.emit("linuxdo-embed-url", payload.url().as_str());
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        let _ = emitter.emit("linuxdo-embed-loaded", ());
                    }
                })
                .on_new_window(handle_embedded_new_window),
            bounds.position,
            bounds.size,
        )
        .map_err(|error| format!("无法创建 LINUX DO 页面 · {error}"))?;
    webview
        .set_bounds(bounds)
        .map_err(|error| format!("无法调整 LINUX DO 区域 · {error}"))?;
    Ok(())
}

#[tauri::command]
async fn position_linuxdo_site(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let Some(bounds) = embedded_site_bounds(x, y, width, height)? else {
        return Ok(());
    };
    if let Some(webview) = app.get_webview("linuxdo-embed") {
        webview
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整 LINUX DO 区域 · {error}"))?;
    }
    Ok(())
}

#[tauri::command]
async fn set_linuxdo_site_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    if let Some(webview) = app.get_webview("linuxdo-embed") {
        if visible {
            webview
                .show()
                .map_err(|error| format!("无法显示 LINUX DO · {error}"))?;
        } else {
            webview
                .hide()
                .map_err(|error| format!("无法隐藏 LINUX DO · {error}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn linuxdo_nav(app: AppHandle, action: String, url: Option<String>) -> Result<(), String> {
    let webview = app.get_webview("linuxdo-embed").ok_or("LINUX DO 页面尚未打开")?;
    match action.as_str() {
        "back" => webview
            .eval("window.history.back()")
            .map_err(|e| format!("后退失败 · {e}")),
        "forward" => webview
            .eval("window.history.forward()")
            .map_err(|e| format!("前进失败 · {e}")),
        "reload" => webview
            .eval("window.location.reload()")
            .map_err(|e| format!("刷新失败 · {e}")),
        "goto" => {
            let target = network::validated_navigation_url(url.as_deref().unwrap_or("https://linux.do/"))?;
            webview
                .navigate(target)
                .map_err(|e| format!("跳转失败 · {e}"))
        }
        _ => Err("不支持的导航操作".into()),
    }
}

fn custom_site_webview_label(site_id: &str) -> Result<(&'static str, &'static str), String> {
    match site_id {
        "hf-papers" => Ok(("hf-papers-embed", "https://huggingface.co/papers")),
        "bookmarks" => Ok(("bookmarks-embed", "https://huggingface.co/papers")),
        _ => Err("不支持的内嵌站点标识".into()),
    }
}

#[tauri::command]
async fn show_custom_site(
    app: AppHandle,
    site_id: String,
    url: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let (label, default_url) = custom_site_webview_label(site_id.trim())?;
    let bounds = embedded_site_bounds(x, y, width, height)?
        .ok_or("内嵌区域尺寸无效")?;
    let target_str = url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_url);
    let target = network::validated_navigation_url(target_str)?;

    if let Some(existing) = app.get_webview(label) {
        existing
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整内嵌页面区域 · {error}"))?;
        existing
            .show()
            .map_err(|error| format!("无法显示内嵌页面 · {error}"))?;
        if let Some(requested_url) = url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let current = existing.url().map(|u| u.to_string()).unwrap_or_default();
            if current != requested_url {
                let nav_target = network::validated_navigation_url(requested_url)?;
                let _ = existing.navigate(nav_target);
            }
        }
        return Ok(());
    }

    let window = app.get_window("main").ok_or("主窗口不存在")?;
    let emitter = app.clone();
    let event_site_id = site_id.trim().to_owned();
    let webview = window
        .add_child(
            WebviewBuilder::new(label, WebviewUrl::External(target))
                .background_color(Color(23, 23, 23, 255))
                .focused(false)
                .zoom_hotkeys_enabled(true)
                .initialization_script(EMBEDDED_TRANSLATION_SCRIPT)
                .on_page_load(move |_webview, payload| {
                    let _ = emitter.emit(
                        "custom-site-embed-url",
                        serde_json::json!({
                            "siteId": event_site_id,
                            "url": payload.url().as_str(),
                        }),
                    );
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        let _ = emitter.emit(
                            "custom-site-embed-loaded",
                            serde_json::json!({ "siteId": event_site_id }),
                        );
                    }
                })
                .on_new_window(handle_embedded_new_window),
            bounds.position,
            bounds.size,
        )
        .map_err(|error| format!("无法创建内嵌页面 · {error}"))?;
    webview
        .set_bounds(bounds)
        .map_err(|error| format!("无法调整内嵌页面区域 · {error}"))?;
    Ok(())
}

#[tauri::command]
async fn position_custom_site(
    app: AppHandle,
    site_id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let (label, _) = custom_site_webview_label(site_id.trim())?;
    let Some(bounds) = embedded_site_bounds(x, y, width, height)? else {
        return Ok(());
    };
    if let Some(webview) = app.get_webview(label) {
        webview
            .set_bounds(bounds)
            .map_err(|error| format!("无法调整内嵌页面区域 · {error}"))?;
    }
    Ok(())
}

#[tauri::command]
async fn set_custom_site_visible(app: AppHandle, site_id: String, visible: bool) -> Result<(), String> {
    let (label, _) = custom_site_webview_label(site_id.trim())?;
    if let Some(webview) = app.get_webview(label) {
        if visible {
            webview
                .show()
                .map_err(|error| format!("无法显示内嵌页面 · {error}"))?;
        } else {
            webview
                .hide()
                .map_err(|error| format!("无法隐藏内嵌页面 · {error}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn custom_site_nav(
    app: AppHandle,
    site_id: String,
    action: String,
    url: Option<String>,
) -> Result<(), String> {
    let (label, default_url) = custom_site_webview_label(site_id.trim())?;
    let webview = app.get_webview(label).ok_or("内嵌页面尚未打开")?;
    match action.as_str() {
        "back" => webview
            .eval("window.history.back()")
            .map_err(|e| format!("后退失败 · {e}")),
        "forward" => webview
            .eval("window.history.forward()")
            .map_err(|e| format!("前进失败 · {e}")),
        "reload" => webview
            .eval("window.location.reload()")
            .map_err(|e| format!("刷新失败 · {e}")),
        "goto" => {
            let target = network::validated_navigation_url(url.as_deref().unwrap_or(default_url))?;
            webview
                .navigate(target)
                .map_err(|e| format!("跳转失败 · {e}"))
        }
        _ => Err("不支持的导航操作".into()),
    }
}

#[tauri::command]
async fn custom_site_translate(app: AppHandle, site_id: String) -> Result<(), String> {
    let (label, _) = custom_site_webview_label(site_id.trim())?;
    let webview = app.get_webview(label).ok_or("请先打开内嵌网页")?;
    webview
        .eval(
            "if (window.__muduTranslation) { window.__muduTranslation.toggle(); } \
             else { window.__TAURI_INTERNALS__?.invoke('report_embedded_translation', \
             {state:'off',message:'网页翻译尚未就绪，请等待页面加载后重试。'}).catch(() => {}); }",
        )
        .map_err(|_| "无法启动网页翻译，请等待页面加载后重试".to_owned())
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UrlPreviewMeta {
    title: String,
    image_url: String,
    video_url: String,
    summary: String,
}

fn resolve_preview_url(base: &url::Url, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return String::new();
    }
    base.join(trimmed)
        .map(|u| u.to_string())
        .unwrap_or_default()
}

fn extract_html_preview_meta(html: &str, final_url: &str) -> UrlPreviewMeta {
    let doc = scraper::Html::parse_document(html);
    let base = url::Url::parse(final_url).ok();
    let pick_attr = |sel_str: &str, attr: &str| -> String {
        let Ok(sel) = scraper::Selector::parse(sel_str) else {
            return String::new();
        };
        doc.select(&sel)
            .find_map(|el| el.value().attr(attr).map(str::trim).filter(|s| !s.is_empty()))
            .unwrap_or("")
            .to_owned()
    };
    let pick_text = |sel_str: &str| -> String {
        let Ok(sel) = scraper::Selector::parse(sel_str) else {
            return String::new();
        };
        doc.select(&sel)
            .map(|el| el.text().collect::<Vec<_>>().join(" "))
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .find(|s| !s.is_empty())
            .unwrap_or_default()
    };

    let mut title = pick_attr(r#"meta[property="og:title"]"#, "content");
    if title.is_empty() {
        title = pick_attr(r#"meta[name="twitter:title"]"#, "content");
    }
    if title.is_empty() {
        title = pick_text("h1");
    }
    if title.is_empty() {
        title = pick_text("title");
    }
    if let Some(stripped) = title.strip_prefix("Paper page - ") {
        title = stripped.trim().to_owned();
    }

    let raw_video = [
        pick_attr(r#"meta[property="og:video:secure_url"]"#, "content"),
        pick_attr(r#"meta[property="og:video"]"#, "content"),
        pick_attr("video source[src]", "src"),
        pick_attr("video[src]", "src"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();

    let raw_image = [
        pick_attr(r#"meta[property="og:image:secure_url"]"#, "content"),
        pick_attr(r#"meta[property="og:image"]"#, "content"),
        pick_attr(r#"meta[name="twitter:image"]"#, "content"),
        pick_attr("video[poster]", "poster"),
        pick_attr("main img[src]", "src"),
        pick_attr("article img[src]", "src"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();

    let mut summary = pick_attr(r#"meta[property="og:description"]"#, "content");
    if summary.eq_ignore_ascii_case("Join the discussion on this paper page") {
        summary.clear();
    }
    if summary.is_empty() {
        summary = pick_attr(r#"meta[name="description"]"#, "content");
        if summary.eq_ignore_ascii_case("Join the discussion on this paper page") {
            summary.clear();
        }
    }
    if summary.is_empty() {
        summary = pick_text("main p");
    }
    if summary.chars().count() > 220 {
        summary = format!("{}…", summary.chars().take(220).collect::<String>());
    }

    let (image_url, video_url) = if let Some(ref base_url) = base {
        (
            resolve_preview_url(base_url, &raw_image),
            resolve_preview_url(base_url, &raw_video),
        )
    } else {
        (raw_image, raw_video)
    };

    UrlPreviewMeta {
        title,
        image_url,
        video_url,
        summary,
    }
}

#[tauri::command]
async fn fetch_url_preview(url: String) -> Result<UrlPreviewMeta, String> {
    let trimmed = url.trim().to_owned();
    if trimmed.is_empty() {
        return Err("网址不能为空".into());
    }
    let response = tokio::time::timeout(
        Duration::from_secs(6),
        network::fetch_document(&trimmed, None, None, false),
    )
    .await
    .map_err(|_| "获取网页信息超时".to_owned())??;
    let (final_url, bytes) = match response {
        network::DocumentResponse::Body { url, bytes, .. } => (url, bytes),
        network::DocumentResponse::NotModified { .. } => return Err("网页未返回内容".into()),
    };
    let html = String::from_utf8_lossy(&bytes);
    Ok(extract_html_preview_meta(&html, &final_url))
}

/// Reveal the DOM reader again; the webview stays alive for fast revisit.
#[tauri::command]
async fn hide_embedded_site(app: AppHandle) -> Result<(), String> {
    sync_embedded_site_visibility(&app, Some(false))
}

/// Invoked only by the local main interface. The embedded document owns its
/// translation lifecycle so the same toggle also works while it has focus.
#[tauri::command]
async fn toggle_embedded_translation(app: AppHandle) -> Result<(), String> {
    let webview = app.get_webview("site-embed").ok_or("请先打开内嵌网页")?;
    webview
        .eval(
            "if (window.__muduTranslation) { window.__muduTranslation.toggle(); } \
             else { window.__TAURI_INTERNALS__?.invoke('report_embedded_translation', \
             {state:'off',message:'网页翻译尚未就绪，请等待页面加载后重试。'}).catch(() => {}); }",
        )
        .map_err(|_| "无法启动网页翻译，请等待页面加载后重试".to_owned())
}

/// A deliberately narrow remote command: embedded content can report only a
/// translation state and a short user-facing message to the local interface.
#[tauri::command]
async fn report_embedded_translation(
    app: AppHandle,
    webview: tauri::Webview,
    state: EmbeddedTranslationStatus,
    message: Option<String>,
) -> Result<(), String> {
    if !matches!(webview.label(), "site-embed" | "hf-papers-embed" | "bookmarks-embed") {
        return Err("仅内嵌网页可报告翻译状态".into());
    }
    if message.as_ref().is_some_and(|text| text.chars().count() > 500) {
        return Err("翻译提示内容过长".into());
    }
    emit_embedded_translation(&app, state, message)
}

#[tauri::command]
async fn ai_dom_fetch(
    app: AppHandle,
    dom_state: State<'_, dom_agent::DomAgentState>,
    url: String,
    selector: Option<String>,
    wait_ms: Option<u64>,
    extract_mode: Option<String>,
) -> Result<dom_agent::DomPageResult, String> {
    dom_agent::fetch_webpage(
        &app,
        &dom_state,
        &url,
        selector.as_deref(),
        wait_ms,
        extract_mode.as_deref(),
    )
    .await
}

#[tauri::command]
async fn ai_dom_read_active(
    app: AppHandle,
    dom_state: State<'_, dom_agent::DomAgentState>,
    target_label: Option<String>,
    selector: Option<String>,
    extract_mode: Option<String>,
) -> Result<dom_agent::DomPageResult, String> {
    dom_agent::read_active_webview(
        &app,
        &dom_state,
        target_label.as_deref(),
        selector.as_deref(),
        extract_mode.as_deref(),
    )
    .await
}

#[tauri::command]
async fn ai_dom_interact(
    app: AppHandle,
    dom_state: State<'_, dom_agent::DomAgentState>,
    target_label: Option<String>,
    action: String,
    selector: Option<String>,
    value: Option<String>,
    extract_selector: Option<String>,
    wait_ms: Option<u64>,
) -> Result<dom_agent::DomPageResult, String> {
    dom_agent::interact_webpage(
        &app,
        &dom_state,
        target_label.as_deref(),
        &action,
        selector.as_deref(),
        value.as_deref(),
        extract_selector.as_deref(),
        wait_ms,
    )
    .await
}

#[tauri::command]
async fn set_ai_dom_worker_preview(
    app: AppHandle,
    dom_state: State<'_, dom_agent::DomAgentState>,
    visible: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    url: Option<String>,
) -> Result<(), String> {
    dom_agent::set_worker_preview(
        &app,
        &dom_state,
        visible,
        x,
        y,
        width,
        height,
        url.as_deref(),
    )
}

#[tauri::command]
async fn browser_agent_action(
    app: AppHandle,
    agent_state: State<'_, browser_agent::BrowserAgentState>,
    payload: serde_json::Value,
) -> Result<browser_agent::BrowserAgentResult, String> {
    browser_agent::run_action(&app, &agent_state, payload).await
}

#[tauri::command]
async fn toggle_ai_floating(app: AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("ai-floating") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
            return Ok(false);
        }
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(true);
    }
    let mut builder = WebviewWindowBuilder::new(&app, "ai-floating", WebviewUrl::App("index.html?dock=ai".into()))
        .title("暮读 AI 助手")
        .decorations(false)
        .resizable(true)
        .inner_size(400.0, 580.0)
        .min_inner_size(320.0, 420.0);
    #[cfg(target_os = "windows")]
    if let Some(main_win) = app.get_webview_window("main") {
        builder = builder
            .owner(&main_win)
            .map_err(|e| format!("无法绑定 AI 悬浮窗到主窗口 · {e}"))?;
    }
    builder
        .build()
        .map_err(|e| format!("无法打开 AI 悬浮卡片 · {e}"))?;
    Ok(true)
}

#[tauri::command]
async fn report_ai_dom_result(
    webview: tauri::Webview,
    dom_state: State<'_, dom_agent::DomAgentState>,
    request_id: String,
    payload: dom_agent::DomPageResult,
) -> Result<(), String> {
    if !matches!(webview.label(), "ai-dom-worker" | "linuxdo-embed" | "site-embed") {
        return Err("仅内嵌浏览视图可回传 DOM 结果".into());
    }
    dom_agent::accept_result(&dom_state, &request_id, payload)
}

#[tauri::command]
async fn import_opml(state: State<'_, AppState>, content: String) -> Result<ImportReport, String> {
    let items = opml::parse_opml(&content)?;
    let mut report = ImportReport::default();
    for item in items {
        let input = AddSubscription {
            url: item.url.clone(),
            // Exported Bilibili subscriptions already contain a resolved feed
            // URL, not the uploader UID expected by the add-source form.
            kind: if item.kind == "bilibili" { "rss".into() } else { item.kind.clone() },
            title: Some(item.title), folder: item.folder.clone(), rsshub_url: None,
            api_base_url: None, flaresolverr_url: None, allow_private_network: false, link_only: item.link_only,
        };
        match resolve_new_source(&input) {
            Ok((url, title)) => {
                let folder = item.folder;
                let kind = item.kind;
                let link_only = item.link_only;
                match state
                    .db
                    .call(move |connection| {
                        db::insert_source(connection, &title, &url, &kind, &folder, false, link_only, None)
                    })
                    .await
                {
                    Ok((_, true)) => report.imported += 1,
                    Ok((_, false)) => report.skipped += 1,
                    Err(error) => report.errors.push(error),
                }
            }
            Err(_) => report.errors.push(format!("跳过无效地址 {}", item.url)),
        }
    }
    Ok(report)
}

#[tauri::command]
async fn export_opml(state: State<'_, AppState>) -> Result<String, String> {
    state
        .db
        .call(|connection| {
            let mut statement = connection
                .prepare(
                    "SELECT folder,title,url,site_url,kind,link_only FROM subscriptions
                     ORDER BY folder COLLATE NOCASE,title COLLATE NOCASE",
                )
                .map_err(db::sql_error)?;
            let rows = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, bool>(5)?,
                    ))
                })
                .map_err(db::sql_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db::sql_error)?;
            Ok(opml::build_opml(&rows))
        })
        .await
}

#[tauri::command]
async fn backup_library(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<BackupReport, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("无法定位数据目录 · {error}"))?
        .join("backups");
    std::fs::create_dir_all(&dir).map_err(|error| format!("无法创建备份目录 · {error}"))?;
    let path = dir.join(format!(
        "mudu-backup-{}.db",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    let reported = path.display().to_string();
    state
        .db
        .call(move |connection| backup_to(connection, &path))
        .await?;
    Ok(BackupReport { path: reported })
}

#[tauri::command]
async fn get_app_settings(
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<String, String>, String> {
    state.db.call(|connection| db::get_app_kv(connection)).await
}

#[tauri::command]
async fn set_app_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    let k = key.trim().to_owned();
    if k.is_empty() || k.len() > 120 {
        return Err("无效的配置键".into());
    }
    state
        .db
        .call(move |connection| db::set_app_kv(connection, &k, &value))
        .await
}

#[tauri::command]
async fn cleanup_database(state: State<'_, AppState>) -> Result<CleanupReport, String> {
    let (orphan_states_removed, before_bytes, after_bytes) =
        state.db.call(|connection| db::compact_database(connection)).await?;
    Ok(CleanupReport {
        orphan_states_removed,
        before_bytes,
        after_bytes,
    })
}

fn backup_to(source: &rusqlite::Connection, path: &std::path::Path) -> Result<(), String> {
    let mut destination = rusqlite::Connection::open(path).map_err(db::sql_error)?;
    {
        let backup =
            rusqlite::backup::Backup::new(source, &mut destination).map_err(db::sql_error)?;
        backup
            .run_to_completion(128, Duration::from_millis(2), None)
            .map_err(db::sql_error)?;
    }
    destination
        .close()
        .map_err(|(_, error)| db::sql_error(error))?;
    Ok(())
}

#[tauri::command]
async fn get_app_info(app: AppHandle) -> Result<AppInfo, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("无法定位数据目录 · {error}"))?;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: dir.display().to_string(),
    })
}

/// Bilingual article translation: translate a batch of HTML fragments through
/// the free Google Translate endpoint. `source`/`target` default to auto →
/// Simplified Chinese ("zh" is the code the endpoint expects, same mapping
/// Read Frog applies before calling it).
#[tauri::command]
async fn translate_html(
    texts: Vec<String>,
    source: Option<String>,
    target: Option<String>,
) -> Result<Vec<String>, String> {
    let source = source.as_deref().unwrap_or("auto");
    let target = target.as_deref().unwrap_or("zh");
    validate_translation_input(&texts, source, target)?;
    translate::translate_html_batch(&texts, source, target).await
}

fn validate_translation_input(texts: &[String], source: &str, target: &str) -> Result<(), String> {
    if texts.len() > 8
        || texts.iter().any(|text| text.len() > 16 * 1024)
        || texts.iter().map(String::len).sum::<usize>() > 32 * 1024
    {
        return Err("单次翻译内容过多，请分段重试".into());
    }
    for language in [source, target] {
        if language.is_empty()
            || language.len() > 16
            || !language.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err("翻译语言代码无效".into());
        }
    }
    Ok(())
}

#[tauri::command]
async fn get_github_trending_metrics(since: Option<String>) -> Result<Vec<platforms::TrendingRepoMetric>, String> {
    platforms::fetch_github_trending_metrics(since.as_deref().unwrap_or("daily")).await
}

#[tauri::command]
async fn get_bilibili_rank(period: u8) -> Result<bilibili_rank::Ranking, String> {
    bilibili_rank::fetch(period).await
}

#[tauri::command]
async fn rag_status(state: State<'_, AppState>) -> Result<rag::RagStatus, String> {
    let engine = state.rag.clone();
    state.db.call(move |conn| rag::get_rag_status(conn, &engine)).await
}

#[tauri::command]
async fn rag_sync_index(
    state: State<'_, AppState>,
    force: Option<bool>,
    batch_size: Option<usize>,
) -> Result<rag::RagStatus, String> {
    if force.unwrap_or(false) {
        state.db.call(rag::clear_all_rag_index).await?;
        state.rag.invalidate_vector_cache();
    }
    let limit = batch_size.unwrap_or(80).clamp(1, 500);
    rag::sync_pending_entries(&state.db, &state.rag, limit).await?;
    let engine = state.rag.clone();
    state.db.call(move |conn| rag::get_rag_status(conn, &engine)).await
}

#[tauri::command]
async fn rag_unload(state: State<'_, AppState>) -> Result<(), String> {
    state.rag.unload_idle_resources();
    Ok(())
}

#[tauri::command]
async fn rag_hybrid_search(
    state: State<'_, AppState>,
    query: String,
    top_k: Option<usize>,
    subscription_id: Option<i64>,
    folder: Option<String>,
) -> Result<rag::RagSearchResult, String> {
    let clean = query.trim().to_owned();
    if clean.is_empty() {
        return Ok(rag::RagSearchResult {
            query: clean,
            hits: Vec::new(),
            vector_candidates: 0,
            bm25_candidates: 0,
        });
    }
    state.rag.prepare_model().await?;

    // Non-blocking background micro-batch sync if idle, never delaying search latency
    if !state.rag.is_indexing() {
        let bg_db = state.db.clone();
        let bg_rag = state.rag.clone();
        tokio::spawn(async move {
            let _ = rag::sync_pending_entries(&bg_db, &bg_rag, 15).await;
        });
    }

    let engine = state.rag.clone();
    let q_for_embed = clean.clone();
    let query_vec = tokio::task::spawn_blocking(move || engine.embed_query(&q_for_embed))
        .await
        .map_err(|e| format!("查询向量化失败：{e}"))??;

    let engine_for_search = state.rag.clone();
    let k = top_k.unwrap_or(8);
    state
        .db
        .call(move |conn| {
            rag::hybrid_search_cached(
                conn,
                &engine_for_search,
                &clean,
                &query_vec,
                k,
                subscription_id,
                folder.as_deref(),
            )
        })
        .await
}

fn find_last30days_script() -> Option<std::path::PathBuf> {
    if let Some(custom) = std::env::var_os("LAST30DAYS_SCRIPT") {
        let path = std::path::PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)?;
    let candidates = [
        home.join(".agents").join("skills").join("last30days").join("scripts").join("last30days.py"),
        home.join(".codex").join("skills").join("last30days").join("scripts").join("last30days.py"),
        home.join(".claude").join("skills").join("last30days").join("scripts").join("last30days.py"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn find_python_312() -> Option<(String, Vec<String>)> {
    let mut candidates: Vec<(String, Vec<String>)> = vec![
        ("python3.13".into(), vec![]),
        ("python3.12".into(), vec![]),
        ("python3".into(), vec![]),
        ("python".into(), vec![]),
    ];
    if cfg!(target_os = "windows") {
        candidates.push(("py".into(), vec!["-3.13".into()]));
        candidates.push(("py".into(), vec!["-3.12".into()]));
        if let Some(app_data) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) {
            let uv_dir = app_data.join("uv").join("python");
            if let Ok(entries) = std::fs::read_dir(&uv_dir) {
                let mut uv_exes: Vec<std::path::PathBuf> = entries
                    .flatten()
                    .map(|e| e.path().join("python.exe"))
                    .filter(|p| p.is_file())
                    .collect();
                uv_exes.sort();
                uv_exes.reverse();
                for exe in uv_exes {
                    candidates.insert(0, (exe.to_string_lossy().into_owned(), vec![]));
                }
            }
        }
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
            for ver in ["Python313", "Python312", "Python314"] {
                let exe = local_appdata.join("Programs").join("Python").join(ver).join("python.exe");
                if exe.is_file() {
                    candidates.insert(0, (exe.to_string_lossy().into_owned(), vec![]));
                }
            }
        }
    }
    for (bin, prefix_args) in candidates {
        let mut cmd = Command::new(&bin);
        cmd.args(&prefix_args)
            .args(["-c", "import sys; raise SystemExit(0 if sys.version_info >= (3, 12) else 1)"]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);
        if let Ok(status) = cmd.status() {
            if status.success() {
                return Some((bin, prefix_args));
            }
        }
    }
    None
}

#[tauri::command]
async fn run_last30days_research(
    topic: String,
    sources: Option<String>,
    quick: Option<bool>,
    days: Option<u32>,
) -> Result<serde_json::Value, String> {
    let clean_topic = topic.trim().to_owned();
    if clean_topic.is_empty() {
        return Err("请提供要调研的主题关键词".into());
    }
    if clean_topic.chars().count() > 300 {
        return Err("调研主题过长，请控制在 300 字以内".into());
    }
    let clean_sources = sources
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    if let Some(ref src) = clean_sources {
        let valid = src
            .split(',')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'));
        if !valid {
            return Err("无效的信源过滤参数".into());
        }
    }

    let script = find_last30days_script()
        .ok_or_else(|| "未找到 last30days 脚本，请确认已安装 last30days Skill 或设置 LAST30DAYS_SCRIPT 环境变量。".to_owned())?;
    let is_quick = quick.unwrap_or(true);
    let lookback_days = days.unwrap_or(30).clamp(1, 90);

    let fut = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let (py_bin, py_prefix) = find_python_312()
            .ok_or_else(|| "last30days 引擎需要 Python 3.12+，当前环境未检测到。请安装 Python 3.12+ 后重试。".to_owned())?;
        let mut cmd = Command::new(&py_bin);
        cmd.args(&py_prefix)
            .arg(&script)
            .arg(&clean_topic)
            .arg("--emit=json")
            .arg("--auto-resolve")
            .arg(format!("--days={lookback_days}"));
        if is_quick {
            cmd.arg("--quick");
        }
        if let Some(src) = clean_sources {
            cmd.arg(format!("--search={src}"));
        }
        cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);

        let output = cmd
            .output()
            .map_err(|e| format!("启动 last30days 引擎失败：{e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            let tail: String = detail.chars().rev().take(300).collect::<String>().chars().rev().collect();
            return Err(format!("last30days 执行失败：{tail}"));
        }
        serde_json::from_str(&stdout)
            .map_err(|e| format!("解析 last30days JSON 结果失败：{e}"))
    });

    tokio::time::timeout(Duration::from_secs(120), fut)
        .await
        .map_err(|_| "last30days 全网深挖超时（120 秒），请尝试缩小关键词或指定信源".to_owned())?
        .map_err(|e| format!("last30days 后台任务异常：{e}"))?
}

#[cfg(test)]
mod rank_acl_tests {
    #[test]
    fn packaged_context_grants_rank_to_main_but_not_embedded_pages() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let authority = context.runtime_authority_mut();
        for command in ["get_bilibili_rank", "get_library", "update_subscription", "ai_chat_stream", "has_linuxdo_boards", "test_flaresolverr", "fetch_briefing_sources"] {
            assert!(authority.resolve_access(command, "main", "main", &tauri::ipc::Origin::Local).is_some(), "main lost access to {command}");
            assert!(authority.resolve_access(command, "main", "site-embed", &tauri::ipc::Origin::Local).is_none(), "embedded webview gained {command}");
        }
        assert!(authority.resolve_access("get_bilibili_rank", "main", "site-embed", &tauri::ipc::Origin::Local).is_none());
        assert!(authority.resolve_access("get_bilibili_rank", "main", "site-embed", &tauri::ipc::Origin::Remote { url: url::Url::parse("https://example.com").unwrap() }).is_none());
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("local-hardening")
                .js_init_script(include_str!("local_hardening.js"))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_bilibili_rank,
            get_github_trending_metrics,
            daily_briefing::fetch_briefing_sources,
            get_library,
            get_source_health,
            has_linuxdo_boards,
            list_entries,
            ai_recent_entries,
            get_entry,
            add_subscription,
            update_entry_state,
            delete_subscription,
            set_subscription_link_only,
            update_subscription,
            refresh_subscription,
            refresh_all,
            save_progress,
            open_bilibili_player,
            open_external,
            show_embedded_site,
            position_embedded_site,
            hide_embedded_site,
            set_embedded_site_visible,
            show_linuxdo_site,
            position_linuxdo_site,
            set_linuxdo_site_visible,
            linuxdo_nav,
            toggle_embedded_translation,
            report_embedded_translation,
            import_opml,
            export_opml,
            backup_library,
            cleanup_database,
            get_app_settings,
            set_app_setting,
            get_app_info,
            translate_html,
            ai::ai_chat_stream,
            ai::ai_list_models,
            ai_dom_fetch,
            ai_dom_read_active,
            ai_dom_interact,
            set_ai_dom_worker_preview,
            browser_agent_action,
            toggle_ai_floating,
            report_ai_dom_result,
            linuxdo::test_flaresolverr,
            rag_status,
            rag_sync_index,
            rag_unload,
            rag_hybrid_search,
            run_last30days_research,
            show_custom_site,
            position_custom_site,
            set_custom_site_visible,
            custom_site_nav,
            custom_site_translate,
            fetch_url_preview,
        ])
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            start_bundled_flaresolverr(app.path().local_data_dir()?.as_path());
            let database = Database::open(&dir.join("mudu.db"))
                .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            let state = AppState {
                db: database,
                locks: RefreshLocks::default(),
                limiter: Arc::new(Semaphore::new(MAX_REFRESH_CONCURRENCY)),
                rag: rag::RagEngine::new(&dir),
            };
            app.manage(state.clone());
            app.manage(EmbeddedSiteVisibility::default());
            app.manage(dom_agent::DomAgentState::default());
            app.manage(browser_agent::BrowserAgentState::default());
            if let Some(main_win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main_win.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::Focused(true)) {
                        if let Some(floating) = handle.get_webview_window("ai-floating") {
                            if floating.is_visible().unwrap_or(false) {
                                let _ = floating.set_always_on_top(true);
                                let _ = floating.set_always_on_top(false);
                            }
                        }
                    }
                });
            }
            tauri::async_runtime::spawn(scheduler(state, app.handle().clone()));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("暮读应用启动失败");
}

#[cfg(test)]
mod embedded_site_tests {
    use super::*;

    #[test]
    fn embedded_bounds_preserve_logical_position_and_size() {
        let bounds = embedded_site_bounds(550.0, 60.0, 890.0, 860.0)
            .unwrap()
            .unwrap();
        assert_eq!(
            bounds.position.to_logical::<f64>(2.0),
            LogicalPosition::new(550.0, 60.0)
        );
        assert_eq!(
            bounds.size.to_logical::<f64>(2.0),
            LogicalSize::new(890.0, 860.0)
        );
        assert!(embedded_site_bounds(0.0, 0.0, 50.0, 50.0)
            .unwrap()
            .is_some());
    }

    #[test]
    fn embedded_bounds_reject_invalid_coordinates_and_sizes() {
        for geometry in [
            [f64::NAN, 0.0, 100.0, 100.0],
            [0.0, f64::NAN, 100.0, 100.0],
            [0.0, 0.0, f64::NAN, 100.0],
            [0.0, 0.0, 100.0, f64::NAN],
            [f64::INFINITY, 0.0, 100.0, 100.0],
            [0.0, f64::INFINITY, 100.0, 100.0],
            [0.0, 0.0, f64::INFINITY, 100.0],
            [0.0, 0.0, 100.0, f64::INFINITY],
            [-1.0, 0.0, 100.0, 100.0],
            [0.0, -1.0, 100.0, 100.0],
            [0.0, 0.0, -1.0, 100.0],
            [0.0, 0.0, 100.0, -1.0],
            [0.0, 0.0, 49.0, 100.0],
            [0.0, 0.0, 100.0, 49.0],
        ] {
            assert!(
                embedded_site_bounds(geometry[0], geometry[1], geometry[2], geometry[3]).is_err(),
                "accepted invalid geometry: {geometry:?}"
            );
        }
    }

    #[test]
    fn embedded_bounds_skip_hidden_zero_size_layouts() {
        for (width, height) in [(0.0, 0.0), (0.0, 100.0), (100.0, 0.0)] {
            assert!(embedded_site_bounds(550.0, 60.0, width, height)
                .unwrap()
                .is_none());
        }
        assert!(embedded_site_bounds(f64::NAN, 0.0, 0.0, 0.0).is_err());
        assert!(embedded_site_bounds(0.0, 0.0, 0.0, -1.0).is_err());
    }
}

#[cfg(test)]
mod translation_input_tests {
    use super::*;

    #[test]
    fn accepts_small_batches_and_supported_language_codes() {
        assert!(validate_translation_input(&[], "auto", "zh").is_ok());
        assert!(validate_translation_input(&["<b>Hello</b>".into()], "en", "zh-CN").is_ok());
        assert!(validate_translation_input(&vec!["x".repeat(4096); 8], "auto", "zh").is_ok());
    }

    #[test]
    fn rejects_oversized_remote_translation_requests() {
        assert!(validate_translation_input(&vec!["x".into(); 9], "auto", "zh").is_err());
        assert!(validate_translation_input(&["x".repeat(16 * 1024 + 1)], "auto", "zh").is_err());
        assert!(validate_translation_input(&vec!["x".repeat(12 * 1024); 3], "auto", "zh").is_err());
        // Limits measure UTF-8 bytes, including non-ASCII input.
        assert!(validate_translation_input(&["汉".repeat(6000)], "auto", "zh").is_err());
    }

    #[test]
    fn rejects_malformed_language_parameters() {
        for language in ["", "zh_CN", "../../en", "en\n", "language-code-too-long"] {
            assert!(validate_translation_input(&[], language, "zh").is_err());
            assert!(validate_translation_input(&[], "auto", language).is_err());
        }
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;

    fn source_input(kind: &str, url: &str) -> AddSubscription {
        AddSubscription {
            url: url.into(),
            kind: kind.into(),
            title: None,
            folder: String::new(),
            rsshub_url: None,
            api_base_url: None,
            flaresolverr_url: None,
            allow_private_network: false,
            link_only: false,
        }
    }

    #[test]
    fn rsshub_source_uses_default_instance_and_title() {
        let input = source_input("rsshub", " /github/trending/daily/any ");
        let (url, title) = resolve_new_source(&input).unwrap();
        assert_eq!(url, "https://rsshub.app/github/trending/daily/any");
        assert_eq!(title, "RSSHub /github/trending/daily/any");
    }

    #[test]
    fn rsshub_source_preserves_instance_subdirectory_and_route_query() {
        let mut input = source_input("rsshub", "/hackernews/best?limit=20&filter=Rust");
        input.rsshub_url = Some("https://feeds.example.com/rsshub/".into());
        input.title = Some("  技术精选  ".into());
        let (url, title) = resolve_new_source(&input).unwrap();
        assert_eq!(
            url,
            "https://feeds.example.com/rsshub/hackernews/best?limit=20&filter=Rust"
        );
        assert_eq!(title, "技术精选");
        assert_eq!(
            resolve_rsshub_url("http://127.0.0.1:1200", "/sspai/index").unwrap(),
            "http://127.0.0.1:1200/sspai/index"
        );
    }

    #[test]
    fn rsshub_source_rejects_invalid_routes() {
        for route in [
            "",
            "/",
            "/?limit=20",
            "github/trending",
            "https://example.com/feed",
            "//example.com/feed",
            "/\\example.com/feed",
            "/github/trending#fragment",
            "/github/trending\n/daily",
            "/github trending",
            "/../github/trending",
            "/%2e%2E/github/trending",
        ] {
            assert!(
                resolve_rsshub_url("https://rsshub.app", route).is_err(),
                "accepted invalid route: {route}"
            );
        }
    }

    #[test]
    fn rsshub_source_rejects_invalid_instance_configuration() {
        for instance in [
            "https://rsshub.example.com?key=secret",
            "https://rsshub.example.com/#fragment",
            "ftp://rsshub.example.com",
            "https://user:password@rsshub.example.com",
            "not-a-url",
        ] {
            assert!(
                resolve_rsshub_url(instance, "/sspai/index").is_err(),
                "accepted invalid instance: {instance}"
            );
        }
    }

    #[test]
    fn existing_rss_and_bilibili_source_resolution_is_preserved() {
        let rss = source_input("rss", "https://example.com/feed.xml");
        assert_eq!(
            resolve_new_source(&rss).unwrap(),
            ("https://example.com/feed.xml".into(), "example.com".into())
        );
        let mut bilibili = source_input("bilibili", "https://space.bilibili.com/12345");
        bilibili.rsshub_url = Some("https://feeds.example.com/rsshub/".into());
        assert_eq!(
            resolve_new_source(&bilibili).unwrap(),
            (
                "https://feeds.example.com/rsshub/bilibili/user/video/12345".into(),
                "B 站 UP 主 12345".into()
            )
        );
        bilibili.url = "not-a-uid".into();
        assert!(resolve_new_source(&bilibili).is_err());
    }
}
