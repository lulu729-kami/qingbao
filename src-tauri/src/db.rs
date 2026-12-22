use crate::{feeds::FeedEntry, models::*};
use rusqlite::{params, types::Value, Connection, OptionalExtension};
use std::{path::Path, sync::mpsc};

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

const REFRESH_INTERVAL_SECONDS: i64 = 1800;
const BACKOFF_JITTER_SECONDS: i64 = 600;

#[derive(Clone)]
pub struct Database {
    sender: mpsc::SyncSender<Job>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut connection = Connection::open(path).map_err(sql_error)?;
        initialize(&mut connection)?;
        let (sender, receiver) = mpsc::sync_channel::<Job>(128);
        std::thread::Builder::new()
            .name("mudu-database".into())
            .spawn(move || {
                for job in receiver {
                    job(&mut connection);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { sender })
    }

    pub async fn call<T, F>(&self, operation: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    {
        let sender = self.sender.clone();
        let (reply, result) = tokio::sync::oneshot::channel();
        tokio::task::spawn_blocking(move || {
            sender
                .send(Box::new(move |connection| {
                    let _ = reply.send(operation(connection));
                }))
                .map_err(|_| "数据库服务已停止".to_owned())
        })
        .await
        .map_err(|e| e.to_string())??;
        result.await.map_err(|_| "数据库操作未完成".to_owned())?
    }
}

pub fn sql_error(error: rusqlite::Error) -> String {
    format!("数据库操作失败 · {error}")
}

pub fn has_linuxdo_boards(connection: &Connection) -> Result<bool, String> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM subscriptions WHERE kind='linuxdo' OR url LIKE 'https://linux.do/c/%'",
        [], |row| row.get(0),
    ).map_err(sql_error)?;
    Ok(count >= 5)
}

fn initialize(connection: &mut Connection) -> Result<(), String> {
    connection.busy_timeout(std::time::Duration::from_secs(5)).map_err(sql_error)?;
    connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
        .map_err(sql_error)?;
    let initial_version: i64 = connection.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(sql_error)?;
    if initial_version > 6 {
        return Err("此数据库来自更新版本的暮读，请升级应用后再打开".into());
    }
    if initial_version > 0 {
        let mut version = initial_version;
        while version < 6 {
            version = match version {
                1 => {
                    let mut sql = String::from("BEGIN;");
                    if !column_exists(connection, "subscriptions", "link_only")? {
                        sql.push_str("ALTER TABLE subscriptions ADD COLUMN link_only INTEGER NOT NULL DEFAULT 0;");
                    }
                    sql.push_str("PRAGMA user_version=2; COMMIT;");
                    connection.execute_batch(&sql).map_err(sql_error)?;
                    2
                }
                2 => {
                    let mut sql = String::from("BEGIN;");
                    if !column_exists(connection, "entries", "source_rank")? {
                        sql.push_str("ALTER TABLE entries ADD COLUMN source_rank INTEGER;");
                    }
                    sql.push_str("PRAGMA user_version=3; COMMIT;");
                    connection.execute_batch(&sql).map_err(sql_error)?;
                    3
                }
                3 => {
                    let mut sql = String::from("BEGIN;");
                    if !column_exists(connection, "subscriptions", "sort_order")? {
                        sql.push_str("ALTER TABLE subscriptions ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;");
                    }
                    if !column_exists(connection, "subscriptions", "last_successful_at")? {
                        sql.push_str("ALTER TABLE subscriptions ADD COLUMN last_successful_at INTEGER;");
                    }
                    sql.push_str("PRAGMA user_version=4; COMMIT;");
                    connection.execute_batch(&sql).map_err(sql_error)?;
                    4
                }
                4 => {
                    let mut sql = String::from("BEGIN;");
                    if !column_exists(connection, "subscriptions", "flaresolverr_url")? {
                        sql.push_str("ALTER TABLE subscriptions ADD COLUMN flaresolverr_url TEXT;");
                    }
                    sql.push_str("PRAGMA user_version=5; COMMIT;");
                    connection.execute_batch(&sql).map_err(sql_error)?;
                    5
                }
                5 => {
                    connection.execute_batch(
                        "BEGIN;
                        CREATE TABLE IF NOT EXISTS entry_parents (
                            id INTEGER PRIMARY KEY,
                            entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
                            parent_index INTEGER NOT NULL,
                            content TEXT NOT NULL,
                            UNIQUE(entry_id, parent_index)
                        );
                        CREATE INDEX IF NOT EXISTS entry_parents_entry ON entry_parents(entry_id);
                        CREATE TABLE IF NOT EXISTS entry_chunks (
                            id INTEGER PRIMARY KEY,
                            entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
                            parent_id INTEGER NOT NULL REFERENCES entry_parents(id) ON DELETE CASCADE,
                            chunk_index INTEGER NOT NULL,
                            content TEXT NOT NULL,
                            embedding BLOB NOT NULL,
                            UNIQUE(entry_id, chunk_index)
                        );
                        CREATE INDEX IF NOT EXISTS entry_chunks_entry ON entry_chunks(entry_id);
                        CREATE VIRTUAL TABLE IF NOT EXISTS entry_chunks_fts USING fts5(content, tokenize='trigram');
                        CREATE TRIGGER IF NOT EXISTS entry_chunks_delete AFTER DELETE ON entry_chunks BEGIN
                            DELETE FROM entry_chunks_fts WHERE rowid = old.id;
                        END;
                        CREATE TABLE IF NOT EXISTS rag_entry_state (
                            entry_id INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
                            content_hash TEXT NOT NULL,
                            indexed_at INTEGER NOT NULL
                        );
                        PRAGMA user_version=6;
                        COMMIT;"
                    ).map_err(sql_error)?;
                    6
                }
                _ => break,
            };
        }
        let _ = connection.execute(
            "CREATE TABLE IF NOT EXISTS app_kv (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at INTEGER NOT NULL DEFAULT 0
            );",
            [],
        );
        let _ = connection.execute(
            "UPDATE subscriptions SET etag=NULL, last_modified=NULL, next_fetch_at=0
             WHERE (lower(url) LIKE '%githubtrendingrss%' OR lower(url) LIKE '%/github/trending%')
               AND (etag IS NOT NULL OR last_modified IS NOT NULL)
               AND NOT EXISTS (SELECT 1 FROM entries e WHERE e.subscription_id=subscriptions.id AND e.source_rank IS NOT NULL)",
            [],
        );
        return Ok(());
    }
    connection.execute_batch(
        "BEGIN;
        CREATE TABLE subscriptions (
            id INTEGER PRIMARY KEY,
            title TEXT NOT NULL,
            url TEXT NOT NULL UNIQUE,
            site_url TEXT,
            kind TEXT NOT NULL DEFAULT 'rss',
            folder TEXT NOT NULL DEFAULT '',
            allow_private INTEGER NOT NULL DEFAULT 0,
            link_only INTEGER NOT NULL DEFAULT 0,
            etag TEXT,
            last_modified TEXT,
            last_fetched_at INTEGER,
            next_fetch_at INTEGER NOT NULL DEFAULT 0,
            last_error TEXT,
            failures INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            last_successful_at INTEGER,
            flaresolverr_url TEXT
        );
        CREATE TABLE entries (
            id INTEGER PRIMARY KEY,
            subscription_id INTEGER NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
            external_id TEXT NOT NULL,
            title TEXT NOT NULL,
            url TEXT NOT NULL,
            author TEXT NOT NULL,
            summary TEXT NOT NULL,
            content_html TEXT NOT NULL,
            cover_url TEXT,
            kind TEXT NOT NULL,
            published_at INTEGER NOT NULL,
            source_rank INTEGER,
            bvid TEXT,
            media_url TEXT,
            media_mime TEXT,
            UNIQUE(subscription_id, external_id)
        );
        CREATE INDEX entries_order ON entries(published_at DESC, id DESC);
        CREATE INDEX entries_source_order ON entries(subscription_id, published_at DESC, id DESC);
        CREATE TABLE IF NOT EXISTS app_kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE entry_state (
            entry_id INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
            read INTEGER NOT NULL DEFAULT 0,
            starred INTEGER NOT NULL DEFAULT 0,
            later INTEGER NOT NULL DEFAULT 0,
            position REAL NOT NULL DEFAULT 0,
            duration REAL NOT NULL DEFAULT 0
        );
        CREATE VIRTUAL TABLE entries_fts USING fts5(title, author, body, tokenize='trigram');
        CREATE TRIGGER entries_delete AFTER DELETE ON entries BEGIN
            DELETE FROM entries_fts WHERE rowid = old.id;
        END;
        CREATE TABLE entry_parents (
            id INTEGER PRIMARY KEY,
            entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
            parent_index INTEGER NOT NULL,
            content TEXT NOT NULL,
            UNIQUE(entry_id, parent_index)
        );
        CREATE INDEX entry_parents_entry ON entry_parents(entry_id);
        CREATE TABLE entry_chunks (
            id INTEGER PRIMARY KEY,
            entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
            parent_id INTEGER NOT NULL REFERENCES entry_parents(id) ON DELETE CASCADE,
            chunk_index INTEGER NOT NULL,
            content TEXT NOT NULL,
            embedding BLOB NOT NULL,
            UNIQUE(entry_id, chunk_index)
        );
        CREATE INDEX entry_chunks_entry ON entry_chunks(entry_id);
        CREATE VIRTUAL TABLE entry_chunks_fts USING fts5(content, tokenize='trigram');
        CREATE TRIGGER entry_chunks_delete AFTER DELETE ON entry_chunks BEGIN
            DELETE FROM entry_chunks_fts WHERE rowid = old.id;
        END;
        CREATE TABLE rag_entry_state (
            entry_id INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
            content_hash TEXT NOT NULL,
            indexed_at INTEGER NOT NULL
        );
        PRAGMA user_version=6;
        COMMIT;"
    ).map_err(sql_error)
}

fn column_exists(connection: &Connection, table: &str, column: &str) -> Result<bool, String> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?) WHERE name=?)",
        [table, column], |row| row.get(0),
    ).map_err(sql_error)
}

const SUBSCRIPTIONS_SQL: &str = "SELECT s.id,s.title,s.url,s.site_url,s.kind,s.folder,
    s.last_fetched_at,s.next_fetch_at,s.last_error,s.link_only,
    (SELECT COUNT(*) FROM entries e WHERE e.subscription_id=s.id),
    (SELECT COUNT(*) FROM entries e JOIN entry_state st ON st.entry_id=e.id
        WHERE e.subscription_id=s.id AND st.read=0),
    s.sort_order,s.last_successful_at
    FROM subscriptions s";

fn map_subscription(row: &rusqlite::Row<'_>) -> rusqlite::Result<Subscription> {
    Ok(Subscription {
        id: row.get(0)?, title: row.get(1)?, url: row.get(2)?, site_url: row.get(3)?,
        kind: row.get(4)?, folder: row.get(5)?, last_fetched_at: row.get(6)?,
        next_fetch_at: row.get(7)?, last_error: row.get(8)?, link_only: row.get(9)?,
        unread_count: row.get(11)?, total_count: row.get(10)?, sort_order: row.get(12)?,
        last_successful_at: row.get(13)?,
    })
}

pub fn library(connection: &Connection) -> Result<Library, String> {
    let mut statement = connection.prepare(&format!("{SUBSCRIPTIONS_SQL} ORDER BY s.sort_order,s.folder,s.title COLLATE NOCASE"))
        .map_err(sql_error)?;
    let subscriptions = statement.query_map([], map_subscription).map_err(sql_error)?
        .collect::<Result<Vec<_>, _>>().map_err(sql_error)?;
    let counts = connection.query_row(
        "SELECT COUNT(*),COALESCE(SUM(read=0),0),COALESCE(SUM(starred),0),COALESCE(SUM(later),0) FROM entry_state",
        [], |row| Ok(Counts { all: row.get(0)?, unread: row.get(1)?, starred: row.get(2)?, later: row.get(3)? })
    ).map_err(sql_error)?;
    Ok(Library { subscriptions, counts })
}

pub fn subscription(connection: &Connection, id: i64) -> Result<Subscription, String> {
    connection.query_row(&format!("{SUBSCRIPTIONS_SQL} WHERE s.id=?"), [id], map_subscription)
        .optional().map_err(sql_error)?.ok_or_else(|| "订阅已不存在".into())
}

pub fn sources(connection: &Connection, due_only: bool) -> Result<Vec<Source>, String> {
    let sql = if due_only {
        "SELECT id,url,etag,last_modified,allow_private,failures,kind,flaresolverr_url FROM subscriptions WHERE next_fetch_at <= unixepoch()"
    } else {
        "SELECT id,url,etag,last_modified,allow_private,failures,kind,flaresolverr_url FROM subscriptions"
    };
    let mut statement = connection.prepare(sql).map_err(sql_error)?;
    let result = statement.query_map([], |row| Ok(Source {
        id: row.get(0)?, url: row.get(1)?, etag: row.get(2)?, last_modified: row.get(3)?,
        allow_private_network: row.get(4)?, failures: row.get(5)?, kind: row.get(6)?,
        flaresolverr_url: row.get(7)?,
    })).map_err(sql_error)?.collect::<Result<Vec<_>, _>>().map_err(sql_error)?;
    Ok(result)
}

const ENTRY_SQL: &str = "SELECT e.id,e.subscription_id,s.title,e.title,e.url,e.author,e.summary,
    e.cover_url,e.kind,e.published_at,st.read,st.starred,st.later,
    e.bvid,e.media_url,e.media_mime,st.position,st.duration,s.link_only,e.source_rank";
const ENTRY_JOINS: &str = " FROM entries e JOIN subscriptions s ON s.id=e.subscription_id
    JOIN entry_state st ON st.entry_id=e.id";

fn map_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?, subscription_id: row.get(1)?, source_title: row.get(2)?,
        title: row.get(3)?, url: row.get(4)?, author: row.get(5)?, summary: row.get(6)?,
        cover_url: row.get(7)?, kind: row.get(8)?, published_at: row.get(9)?,
        read: row.get(10)?, starred: row.get(11)?, later: row.get(12)?,
        bvid: row.get(13)?, media_url: row.get(14)?, media_mime: row.get(15)?,
        position: row.get(16)?, duration: row.get(17)?, link_only: row.get(18)?,
        source_rank: row.get(19)?,
        content_html: None,
    })
}

pub fn list_entries(connection: &Connection, query: EntryQuery) -> Result<EntryPage, String> {
    // A selected live leaderboard follows its current API order. The combined
    // inbox remains chronological; departed items are kept after the live list.
    let ranked = if let Some(id) = query.subscription_id {
        connection.query_row(
            "SELECT kind IN ('hackernews','newsnow') OR
                (kind='github' AND url LIKE 'https://api.github.com/search/repositories?%')
             FROM subscriptions WHERE id=?", [id], |row| row.get::<_, bool>(0),
        ).optional().map_err(sql_error)?.unwrap_or(false)
    } else { false };
    let mut sql = format!("{ENTRY_SQL}{ENTRY_JOINS} WHERE 1=1");
    let mut values: Vec<Value> = Vec::new();
    match query.view.as_str() {
        "unread" => sql.push_str(" AND st.read=0"),
        "starred" => sql.push_str(" AND st.starred=1"),
        "later" => sql.push_str(" AND st.later=1"),
        "all" | "" => (),
        _ => return Err("未知的列表筛选".into()),
    }
    if let Some(id) = query.subscription_id {
        sql.push_str(" AND e.subscription_id=?");
        values.push(id.into());
    }
    if let Some(kind) = query.media_type {
        if !["video", "audio", "article"].contains(&kind.as_str()) {
            return Err("未知的媒体类型".into());
        }
        sql.push_str(" AND e.kind=?");
        values.push(kind.into());
    }
    let search = query.search.trim();
    if search.chars().count() > 200 {
        return Err("搜索词请控制在 200 字以内".into());
    }
    if search.chars().count() >= 3 {
        sql.push_str(" AND e.id IN (SELECT rowid FROM entries_fts WHERE entries_fts MATCH ?)");
        values.push(format!("\"{}\"", search.replace('"', "\"\"")).into());
    } else if !search.is_empty() {
        sql.push_str(" AND (instr(lower(e.title),lower(?))>0 OR instr(lower(e.author),lower(?))>0)");
        values.push(search.to_string().into());
        values.push(search.to_string().into());
    }
    if let Some(cursor) = query.cursor {
        // Same-timestamp items keep feed order (id ASC), so feeds without
        // per-entry dates — like leaderboards — are not shown reversed.
        if ranked {
            sql.push_str(" AND (COALESCE(e.source_rank,9223372036854775807)>? OR
                (COALESCE(e.source_rank,9223372036854775807)=? AND
                (e.published_at < ? OR (e.published_at = ? AND e.id > ?))))");
            let rank = cursor.source_rank.unwrap_or(i64::MAX);
            values.push(rank.into());
            values.push(rank.into());
        } else {
            sql.push_str(" AND (e.published_at < ? OR (e.published_at = ? AND e.id > ?))");
        }
        values.push(cursor.published_at.into());
        values.push(cursor.published_at.into());
        values.push(cursor.id.into());
    }
    if ranked {
        sql.push_str(" ORDER BY COALESCE(e.source_rank,9223372036854775807) ASC,e.published_at DESC,e.id ASC LIMIT 61");
    } else {
        sql.push_str(" ORDER BY e.published_at DESC,e.id ASC LIMIT 61");
    }
    let mut statement = connection.prepare(&sql).map_err(sql_error)?;
    let mut items = statement.query_map(rusqlite::params_from_iter(values), map_entry).map_err(sql_error)?
        .collect::<Result<Vec<_>, _>>().map_err(sql_error)?;
    let has_more = items.len() > 60;
    items.truncate(60);
    let cursor = items.last().map(|item| Cursor {
        published_at: item.published_at, id: item.id, source_rank: item.source_rank,
    });
    Ok(EntryPage { items, cursor, has_more })
}

pub fn entry(connection: &Connection, id: i64) -> Result<Entry, String> {
    connection.query_row(&format!("{ENTRY_SQL},e.content_html{ENTRY_JOINS} WHERE e.id=?"), [id], |row| {
        let mut item = map_entry(row)?;
        item.content_html = Some(row.get(20)?);
        Ok(item)
    }).optional().map_err(sql_error)?.ok_or_else(|| "这条内容已不存在".into())
}

pub(crate) fn cctv_article_needs_body(connection: &Connection, id: i64) -> Result<bool, String> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM entries e JOIN subscriptions s ON s.id=e.subscription_id
        WHERE e.id=? AND s.kind='cctv' AND (e.content_html='' OR e.content_html='<p>'||e.summary||'</p>'))",
        [id], |row| row.get(0),
    ).map_err(sql_error)
}

pub(crate) fn store_cctv_article_body(connection: &mut Connection, id: i64,
    url: &str, html: &str) -> Result<Entry, String> {
    let transaction = connection.transaction().map_err(sql_error)?;
    let changed = transaction.execute(
        "UPDATE entries SET content_html=?3 WHERE id=?1 AND url=?2
        AND (content_html='' OR content_html='<p>'||summary||'</p>')
        AND subscription_id IN (SELECT id FROM subscriptions WHERE kind='cctv')",
        params![id, url, html],
    ).map_err(sql_error)?;
    let current = entry(&transaction, id)?;
    if changed != 0 {
        index_entry(&transaction, id, &current.title, &current.author, html, "")?;
    }
    transaction.commit().map_err(sql_error)?;
    Ok(current)
}

pub fn update_state(connection: &Connection, id: i64, patch: StatePatch) -> Result<(), String> {
    let changed = connection.execute("UPDATE entry_state SET read=COALESCE(?1,read),
        starred=COALESCE(?2,starred),later=COALESCE(?3,later) WHERE entry_id=?4",
        params![patch.read, patch.starred, patch.later, id]).map_err(sql_error)?;
    if changed == 0 { return Err("这条内容已不存在".into()); }
    Ok(())
}

pub fn save_progress(connection: &Connection, id: i64, position: f64, duration: f64) -> Result<(), String> {
    let changed = connection.execute("UPDATE entry_state SET position=?2,duration=?3 WHERE entry_id=?1",
        params![id, position, duration]).map_err(sql_error)?;
    if changed == 0 { return Err("这条内容已不存在".into()); }
    Ok(())
}

pub fn delete_source(connection: &Connection, id: i64) -> Result<(), String> {
    let changed = connection.execute("DELETE FROM subscriptions WHERE id=?", [id]).map_err(sql_error)?;
    if changed == 0 { return Err("订阅已不存在".into()); }
    Ok(())
}

pub fn source_by_id(connection: &Connection, id: i64) -> Result<Source, String> {
    connection.query_row("SELECT id,url,etag,last_modified,allow_private,failures,kind,flaresolverr_url FROM subscriptions WHERE id=?",
        [id], |row| Ok(Source {
            id: row.get(0)?, url: row.get(1)?, etag: row.get(2)?, last_modified: row.get(3)?,
            allow_private_network: row.get(4)?, failures: row.get(5)?, kind: row.get(6)?,
            flaresolverr_url: row.get(7)?,
        })).optional().map_err(sql_error)?.ok_or_else(|| "订阅已不存在".into())
}

pub fn subscription_title(connection: &Connection, id: i64) -> Result<String, String> {
    connection.query_row("SELECT title FROM subscriptions WHERE id=?", [id], |row| row.get(0))
        .optional().map_err(sql_error)?.ok_or_else(|| "订阅已不存在".into())
}

/// Keep the fetch validators echoed by a 304 response and reschedule normally.
pub fn mark_refreshed(connection: &Connection, id: i64, etag: Option<&str>,
    last_modified: Option<&str>) -> Result<(), String> {
    connection.execute("UPDATE subscriptions SET etag=COALESCE(?2,etag),last_modified=COALESCE(?3,last_modified),
        last_fetched_at=unixepoch(),last_successful_at=unixepoch(),next_fetch_at=unixepoch()+?4,failures=0,last_error=NULL WHERE id=?1",
        params![id, etag, last_modified, REFRESH_INTERVAL_SECONDS]).map_err(sql_error)?;
    Ok(())
}

/// Exponential backoff with jitter: 30m, 1h, 2h … capped at 16h plus jitter.
pub fn mark_failure(connection: &Connection, id: i64, error: &str, failures: u32) -> Result<(), String> {
    let delay = backoff_seconds(failures);
    let brief: String = error.chars().take(300).collect();
    connection.execute("UPDATE subscriptions SET failures=?2,last_error=?3,
        last_fetched_at=unixepoch(),next_fetch_at=unixepoch()+?4 WHERE id=?1",
        params![id, failures + 1, brief, delay]).map_err(sql_error)?;
    Ok(())
}

fn backoff_seconds(failures: u32) -> i64 {
    let base = REFRESH_INTERVAL_SECONDS << failures.min(5);
    let jitter = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| (since.subsec_nanos() % (BACKOFF_JITTER_SECONDS as u32)) as i64)
        .unwrap_or(0);
    base.min(86_400) + jitter
}

/// Point the subscription at the final feed URL found through discovery or
/// redirects, unless another subscription already occupies that address.
pub fn retarget_source(connection: &Connection, id: i64, url: &str) -> Result<(), String> {
    connection.execute("UPDATE subscriptions SET url=?2 WHERE id=?1
        AND NOT EXISTS (SELECT 1 FROM subscriptions WHERE url=?2 AND id<>?1)",
        params![id, url]).map_err(sql_error)?;
    Ok(())
}

pub fn insert_source(connection: &Connection, title: &str, url: &str, kind: &str,
    folder: &str, private: bool, link_only: bool, flaresolverr_url: Option<&str>) -> Result<(i64, bool), String> {
    let inserted = connection.execute(
        "INSERT OR IGNORE INTO subscriptions(title,url,kind,folder,allow_private,link_only,flaresolverr_url) VALUES (?,?,?,?,?,?,?)",
        params![title, url, kind, folder, private, link_only, flaresolverr_url]).map_err(sql_error)? > 0;
    let id = connection.query_row("SELECT id FROM subscriptions WHERE url=?", [url], |row| row.get(0))
        .map_err(sql_error)?;
    Ok((id, inserted))
}

/// Toggle whether opening an entry jumps straight to its original page.
pub fn set_link_only(connection: &Connection, id: i64, link_only: bool) -> Result<(), String> {
    let changed = connection.execute("UPDATE subscriptions SET link_only=?2 WHERE id=?1",
        params![id, link_only]).map_err(sql_error)?;
    if changed == 0 { return Err("订阅已不存在".into()); }
    Ok(())
}

pub fn update_subscription(connection: &Connection, id: i64, patch: crate::models::UpdateSubscription) -> Result<(), String> {
    let title = patch.title.map(|value| value.trim().to_owned());
    let folder = patch.folder.map(|value| value.trim().to_owned());
    if title.as_deref().is_some_and(str::is_empty) {
        return Err("订阅名称不能为空".into());
    }
    let mut assignments = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(title) = title {
        assignments.push("title=?");
        values.push(title.into());
    }
    if let Some(folder) = folder {
        assignments.push("folder=?");
        values.push(folder.into());
    }
    if let Some(sort_order) = patch.sort_order {
        assignments.push("sort_order=?");
        values.push(sort_order.into());
    }
    if let Some(flare) = patch.flaresolverr_url {
        assignments.push("flaresolverr_url=?");
        let flare = flare.trim();
        if flare.is_empty() {
            values.push(rusqlite::types::Value::Null);
        } else {
            values.push(flare.to_owned().into());
        }
    }
    if assignments.is_empty() { return Ok(()); }
    values.push(id.into());
    let sql = format!("UPDATE subscriptions SET {} WHERE id=?", assignments.join(","));
    let changed = connection.execute(&sql, rusqlite::params_from_iter(values)).map_err(sql_error)?;
    if changed == 0 { return Err("订阅已不存在".into()); }
    Ok(())
}

pub fn store_entries(connection: &mut Connection, source_id: i64, title: &str,
    site_url: Option<&str>, entries: &[FeedEntry], etag: Option<&str>,
    last_modified: Option<&str>) -> Result<(), String> {
    let transaction = connection.transaction().map_err(sql_error)?;
    let kind = transaction.query_row("SELECT kind FROM subscriptions WHERE id=?", [source_id], |r| r.get::<_, String>(0))
        .optional().map_err(sql_error)?;
    let Some(kind) = kind else { return Ok(()); };
    let is_cctv = kind == "cctv";
    transaction.execute("UPDATE entries SET source_rank=NULL WHERE subscription_id=? AND source_rank IS NOT NULL", [source_id])
        .map_err(sql_error)?;
    for item in entries {
        let published_at = if item.published_at == 0 && item.source_rank.is_some() {
            chrono::Utc::now().timestamp()
        } else { item.published_at };
        transaction.execute("INSERT INTO entries(subscription_id,external_id,title,url,author,summary,
            content_html,cover_url,kind,published_at,bvid,media_url,media_mime,source_rank) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)
            ON CONFLICT(subscription_id,external_id) DO UPDATE SET title=excluded.title,url=excluded.url,
            author=excluded.author,summary=excluded.summary,content_html=CASE
                WHEN ?15 AND entries.url=excluded.url AND entries.content_html<>'<p>'||entries.summary||'</p>'
                THEN entries.content_html ELSE excluded.content_html END,
            cover_url=excluded.cover_url,kind=excluded.kind,bvid=excluded.bvid,
            media_url=excluded.media_url,media_mime=excluded.media_mime,source_rank=excluded.source_rank,
            published_at=CASE WHEN entries.published_at=0 OR excluded.source_rank IS NOT NULL THEN excluded.published_at ELSE entries.published_at END",
            params![source_id, item.external_id, item.title, item.url, item.author, item.summary,
                item.content_html, item.cover_url, item.kind, published_at, item.bvid,
                item.media_url, item.media_mime, item.source_rank, is_cctv]).map_err(sql_error)?;
        let (id, body): (i64, String) = transaction.query_row(
            "SELECT id,content_html FROM entries WHERE subscription_id=? AND external_id=?",
            params![source_id, item.external_id], |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(sql_error)?;
        transaction.execute("INSERT OR IGNORE INTO entry_state(entry_id) VALUES (?)", [id]).map_err(sql_error)?;
        let fallback = if is_cctv { &item.summary } else { "" };
        index_entry(&transaction, id, &item.title, &item.author, &body, fallback)?;
    }
    transaction.execute("UPDATE subscriptions SET title=CASE WHEN title='' THEN ? ELSE title END,
        site_url=COALESCE(?,site_url),etag=?,last_modified=?,last_fetched_at=unixepoch(),
        last_successful_at=unixepoch(),
        next_fetch_at=unixepoch()+1800,failures=0,last_error=NULL WHERE id=?",
        params![title,site_url,etag,last_modified,source_id]).map_err(sql_error)?;
    transaction.commit().map_err(sql_error)
}

fn index_entry(connection: &Connection, id: i64, title: &str, author: &str,
    html: &str, fallback: &str) -> Result<(), String> {
    let document = scraper::Html::parse_fragment(html);
    let plain_body = document.root_element().text().collect::<Vec<_>>().join(" ");
    let body = if html.is_empty() { fallback } else { &plain_body };
    connection.execute("DELETE FROM entries_fts WHERE rowid=?", [id]).map_err(sql_error)?;
    connection.execute("INSERT INTO entries_fts(rowid,title,author,body) VALUES (?,?,?,?)",
        params![id, title, author, body]).map_err(sql_error)?;

    // Invalidate RAG chunk/embedding cache only if content hash changed.
    let clean_text = crate::rag::html_to_clean_text(html, fallback);
    let new_hash = crate::rag::compute_content_hash(title, author, &clean_text);
    let old_hash: Option<String> = connection
        .query_row("SELECT content_hash FROM rag_entry_state WHERE entry_id=?", [id], |r| r.get(0))
        .optional()
        .map_err(sql_error)?;
    if let Some(prev) = old_hash {
        if prev != new_hash {
            connection.execute("DELETE FROM rag_entry_state WHERE entry_id=?", [id]).map_err(sql_error)?;
        }
    }
    Ok(())
}

pub fn get_app_kv(connection: &Connection) -> Result<std::collections::HashMap<String, String>, String> {
    let _ = connection.execute(
        "CREATE TABLE IF NOT EXISTS app_kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at INTEGER NOT NULL DEFAULT 0
        );",
        [],
    );
    let mut stmt = connection
        .prepare("SELECT key, value FROM app_kv")
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(sql_error)?;
    let mut map = std::collections::HashMap::new();
    for item in rows {
        let (k, v) = item.map_err(sql_error)?;
        map.insert(k, v);
    }
    Ok(map)
}

pub fn set_app_kv(connection: &Connection, key: &str, value: &str) -> Result<(), String> {
    let _ = connection.execute(
        "CREATE TABLE IF NOT EXISTS app_kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL,
            updated_at INTEGER NOT NULL DEFAULT 0
        );",
        [],
    );
    connection
        .execute(
            "INSERT INTO app_kv(key, value, updated_at) VALUES (?1, ?2, unixepoch())
             ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            params![key, value],
        )
        .map_err(sql_error)?;
    Ok(())
}

pub fn compact_database(connection: &mut Connection) -> Result<(usize, u64, u64), String> {
    let measure = |conn: &Connection| -> Result<u64, String> {
        let pages: i64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0)).map_err(sql_error)?;
        let size: i64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0)).map_err(sql_error)?;
        Ok((pages.max(0) as u64) * (size.max(0) as u64))
    };
    let before_bytes = measure(connection)?;
    let orphan_states = connection
        .execute("DELETE FROM entry_state WHERE entry_id NOT IN (SELECT id FROM entries)", [])
        .map_err(sql_error)?;
    let _ = connection.execute("DELETE FROM rag_entry_state WHERE entry_id NOT IN (SELECT id FROM entries)", []);
    let _ = connection.execute("DELETE FROM entry_parents WHERE entry_id NOT IN (SELECT id FROM entries)", []);
    let _ = connection.execute("DELETE FROM entry_chunks WHERE entry_id NOT IN (SELECT id FROM entries)", []);
    connection
        .execute_batch(
            "INSERT INTO entries_fts(entries_fts) VALUES('optimize');
             INSERT INTO entry_chunks_fts(entry_chunks_fts) VALUES('optimize');
             PRAGMA wal_checkpoint(TRUNCATE);
             VACUUM;",
        )
        .map_err(sql_error)?;
    let after_bytes = measure(connection)?;
    Ok((orphan_states, before_bytes, after_bytes))
}

/// Collection Auditing & Weeding: compute per-source 30-day health, uniqueness, and engagement metrics.
pub fn source_health(connection: &Connection) -> Result<Vec<crate::models::SourceHealth>, String> {
    let cutoff = chrono::Utc::now().timestamp() - 30 * 86_400;
    let mut stmt = connection
        .prepare(
            "SELECT
                s.id,
                s.title,
                s.kind,
                s.folder,
                COUNT(e.id) AS total_count,
                SUM(CASE WHEN e.published_at >= ?1 THEN 1 ELSE 0 END) AS recent_count,
                SUM(CASE WHEN e.published_at >= ?1 AND st.read = 1 THEN 1 ELSE 0 END) AS read_count,
                SUM(CASE WHEN e.published_at >= ?1 AND st.starred = 1 THEN 1 ELSE 0 END) AS starred_count,
                COUNT(DISTINCT CASE WHEN e.published_at >= ?1 THEN NULLIF(e.url, '') END) AS distinct_recent_urls,
                SUM(CASE WHEN e.published_at >= ?1 AND e.url != '' AND EXISTS (
                    SELECT 1 FROM entries e2
                    WHERE e2.url = e.url AND e2.subscription_id != s.id
                ) THEN 1 ELSE 0 END) AS dup_recent_count,
                s.failures,
                s.last_error,
                s.last_successful_at
             FROM subscriptions s
             LEFT JOIN entries e ON e.subscription_id = s.id
             LEFT JOIN entry_state st ON st.entry_id = e.id
             GROUP BY s.id
             ORDER BY s.failures DESC, recent_count DESC, s.title ASC",
        )
        .map_err(sql_error)?;

    let rows = stmt
        .query_map(params![cutoff], |row| {
            let total_count: i64 = row.get(4)?;
            let recent_count: i64 = row.get::<_, Option<i64>>(5)?.unwrap_or(0);
            let read_count: i64 = row.get::<_, Option<i64>>(6)?.unwrap_or(0);
            let starred_count: i64 = row.get::<_, Option<i64>>(7)?.unwrap_or(0);
            let _distinct_recent_urls: i64 = row.get::<_, Option<i64>>(8)?.unwrap_or(0);
            let dup_recent_count: i64 = row.get::<_, Option<i64>>(9)?.unwrap_or(0);
            let failures: i64 = row.get::<_, Option<i64>>(10)?.unwrap_or(0);
            let last_error: Option<String> = row.get(11)?;
            let last_successful_at: Option<i64> = row.get(12)?;

            let unique_ratio = if recent_count > 0 {
                ((recent_count - dup_recent_count).max(0) as f64) / (recent_count as f64)
            } else {
                1.0
            };
            let open_rate = if recent_count > 0 {
                (read_count as f64) / (recent_count as f64)
            } else {
                0.0
            };

            let status = if failures >= 3 || (failures > 0 && last_error.is_some()) {
                "warning"
            } else if recent_count == 0 {
                "stale"
            } else if recent_count >= 5 && unique_ratio < 0.5 {
                "noisy"
            } else {
                "healthy"
            }
            .to_owned();

            Ok(crate::models::SourceHealth {
                id: row.get(0)?,
                title: row.get(1)?,
                kind: row.get(2)?,
                folder: row.get(3)?,
                total_count,
                recent_count,
                unique_ratio,
                read_count,
                starred_count,
                open_rate,
                failures,
                last_error,
                last_successful_at,
                status,
            })
        })
        .map_err(sql_error)?;

    let mut out = Vec::new();
    for item in rows {
        out.push(item.map_err(sql_error)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(guid: &str, title: &str) -> FeedEntry {
        FeedEntry {
            external_id: guid.into(), title: title.into(), url: "https://example.org/read".into(),
            author: "作者".into(), summary: "测试摘要".into(), content_html: "<p>正文包含原子事务</p>".into(),
            cover_url: None, kind: "article".into(), published_at: 100, bvid: None, media_url: None, media_mime: None, source_rank: None,
        }
    }

    #[test]
    fn repeated_refresh_preserves_state_and_search() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "测试源", "https://example.org/feed", "rss", "", false, false, None).unwrap();
        store_entries(&mut connection, id, "测试源", None, &[sample("guid", "中文测试文章")], None, None).unwrap();
        update_state(&connection, 1, StatePatch { read: Some(true), starred: Some(true), later: None }).unwrap();
        store_entries(&mut connection, id, "测试源", None, &[sample("guid", "中文更正文章")], None, None).unwrap();
        let data = library(&connection).unwrap();
        assert_eq!(data.counts.all, 1);
        assert_eq!(data.counts.unread, 0);
        assert_eq!(data.counts.starred, 1);
        assert_eq!(list_entries(&connection, EntryQuery { search: "更正文章".into(), ..Default::default() }).unwrap().items.len(), 1);
        assert_eq!(list_entries(&connection, EntryQuery { search: "更正".into(), ..Default::default() }).unwrap().items.len(), 1);
        assert_eq!(list_entries(&connection, EntryQuery { search: "原子事务".into(), ..Default::default() }).unwrap().items.len(), 1);
        connection.execute("DELETE FROM subscriptions WHERE id=?", [id]).unwrap();
        assert_eq!(library(&connection).unwrap().counts.all, 0);
        assert_eq!(connection.query_row("SELECT COUNT(*) FROM entries_fts", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn cctv_cache_replaces_legacy_preview_and_survives_refresh() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (source_id, _) = insert_source(&connection, "央视", "https://news.cctv.com/feed",
            "cctv", "", false, false, None).unwrap();
        let mut item = sample("guid", "央视文章");
        item.content_html = format!("<p>{}</p>", item.summary);
        store_entries(&mut connection, source_id, "央视", None, &[item.clone()], None, None).unwrap();
        let id = 1;
        update_state(&connection, id, StatePatch { read: Some(true), starred: Some(true), later: None }).unwrap();
        assert!(cctv_article_needs_body(&connection, id).unwrap());
        let body = "<div><p>正文含有可检索内容</p></div>";
        assert_eq!(store_cctv_article_body(&mut connection, id, &item.url, body)
            .unwrap().content_html.as_deref(), Some(body));
        assert!(!cctv_article_needs_body(&connection, id).unwrap());

        item.summary = "刷新后的新摘要".into();
        item.content_html.clear();
        store_entries(&mut connection, source_id, "央视", None, &[item.clone()], None, None).unwrap();
        let cached = entry(&connection, id).unwrap();
        assert_eq!(cached.content_html.as_deref(), Some(body));
        assert!(cached.read && cached.starred);
        let matches = list_entries(&connection, EntryQuery { search: "可检索内容".into(), ..Default::default() }).unwrap();
        assert_eq!(matches.items.len(), 1);

        let previous_url = std::mem::replace(&mut item.url, "https://news.cctv.com/ARTInew.shtml".into());
        store_entries(&mut connection, source_id, "央视", None, &[item], None, None).unwrap();
        let moved = store_cctv_article_body(&mut connection, id, &previous_url, body).unwrap();
        assert_eq!(moved.content_html.as_deref(), Some(""));
        assert!(cctv_article_needs_body(&connection, id).unwrap());
    }

    #[test]
    fn keyset_pagination_does_not_skip_equal_timestamps() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "源", "https://example.org/feed", "rss", "", false, false, None).unwrap();
        let items = (0..65).map(|i| sample(&i.to_string(), "条目")).collect::<Vec<_>>();
        store_entries(&mut connection, id, "源", None, &items, None, None).unwrap();
        let first = list_entries(&connection, EntryQuery::default()).unwrap();
        assert_eq!(first.items.len(), 60);
        assert!(first.has_more);
        // Feed order is preserved for items sharing one timestamp.
        let ids: Vec<i64> = first.items.iter().map(|item| item.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted, "same-timestamp items must keep insertion order");
        let second = list_entries(&connection, EntryQuery { cursor: first.cursor, ..Default::default() }).unwrap();
        assert_eq!(second.items.len(), 5);
        assert!(!second.has_more);
        assert!(first.items.iter().all(|a| second.items.iter().all(|b| a.id != b.id)));
        assert!(second.items.iter().all(|item| item.id > 60));
    }

    #[test]
    fn failures_back_off_and_success_resets_validators() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "源", "https://example.org/feed", "rss", "", false, false, None).unwrap();
        mark_failure(&connection, id, "请求超时", 0).unwrap();
        let (delay, failures, error) = connection.query_row(
            "SELECT next_fetch_at-unixepoch(),failures,last_error FROM subscriptions WHERE id=?",
            [id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, Option<String>>(2)?)),
        ).unwrap();
        assert_eq!(failures, 1);
        assert!((1800..2400).contains(&delay), "delay {delay}");
        assert_eq!(error.as_deref(), Some("请求超时"));
        mark_failure(&connection, id, "仍然超时", failures as u32).unwrap();
        let delay = connection.query_row(
            "SELECT next_fetch_at-unixepoch() FROM subscriptions WHERE id=?", [id], |row| row.get::<_, i64>(0),
        ).unwrap();
        assert!((3600..4200).contains(&delay), "delay {delay}");
        mark_refreshed(&connection, id, Some("\"abc\""), Some("yesterday")).unwrap();
        let (etag, modified, failures) = connection.query_row(
            "SELECT etag,last_modified,failures FROM subscriptions WHERE id=?",
            [id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?)),
        ).unwrap();
        assert_eq!(etag, "\"abc\"");
        assert_eq!(modified, "yesterday");
        assert_eq!(failures, 0);
        let error: Option<String> = connection.query_row(
            "SELECT last_error FROM subscriptions WHERE id=?", [id], |row| row.get(0),
        ).unwrap();
        assert!(error.is_none());
    }

    #[test]
    fn progress_and_deletion_follow_the_documented_rules() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "源", "https://example.org/feed", "rss", "", false, false, None).unwrap();
        store_entries(&mut connection, id, "源", None, &[sample("guid", "条目")], None, None).unwrap();
        save_progress(&connection, 1, 42.5, 100.0).unwrap();
        let (position, duration) = connection.query_row(
            "SELECT position,duration FROM entry_state WHERE entry_id=1", [], |row| {
                Ok((row.get::<_, f64>(0)?, row.get::<_, f64>(1)?))
            }).unwrap();
        assert_eq!(position, 42.5);
        assert_eq!(duration, 100.0);
        assert!(save_progress(&connection, 999, 1.0, 2.0).is_err());
        assert!(delete_source(&connection, id).is_ok());
        assert!(delete_source(&connection, id).is_err());
        assert_eq!(connection.query_row("SELECT COUNT(*) FROM entries", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(connection.query_row("SELECT COUNT(*) FROM entry_state", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn retarget_skips_addresses_taken_by_another_source() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (first, _) = insert_source(&connection, "甲", "https://a.example/feed", "rss", "", false, false, None).unwrap();
        let (second, _) = insert_source(&connection, "乙", "https://b.example/feed", "rss", "", false, false, None).unwrap();
        retarget_source(&connection, first, "https://b.example/moved").unwrap();
        assert_eq!(
            connection.query_row("SELECT url FROM subscriptions WHERE id=?", [first], |row| row.get::<_, String>(0)).unwrap(),
            "https://b.example/moved"
        );
        retarget_source(&connection, second, "https://b.example/moved").unwrap();
        assert_eq!(
            connection.query_row("SELECT url FROM subscriptions WHERE id=?", [second], |row| row.get::<_, String>(0)).unwrap(),
            "https://b.example/feed"
        );
    }

    #[test]
    fn link_only_round_trips_and_v1_databases_migrate() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "榜单", "https://example.org/trending", "rss", "", false, true, None).unwrap();
        let link_only: i64 = connection.query_row(
            "SELECT link_only FROM subscriptions WHERE id=?", [id], |row| row.get(0)).unwrap();
        assert_eq!(link_only, 1);
        set_link_only(&connection, id, false).unwrap();
        let link_only: i64 = connection.query_row(
            "SELECT link_only FROM subscriptions WHERE id=?", [id], |row| row.get(0)).unwrap();
        assert_eq!(link_only, 0);
        assert!(set_link_only(&connection, 999, true).is_err());
    }

    #[test]
    fn ranked_refresh_updates_order_without_losing_history_or_state() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "HN", "https://hacker-news.firebaseio.com/v0/topstories.json", "hackernews", "", false, true, None).unwrap();
        let mut a = sample("a", "A");
        let mut b = sample("b", "B");
        a.source_rank = Some(1);
        b.source_rank = Some(0);
        store_entries(&mut connection, id, "HN", None, &[a.clone(), b.clone()], None, None).unwrap();
        let query = || EntryQuery { subscription_id: Some(id), ..Default::default() };
        let first = list_entries(&connection, query()).unwrap();
        assert_eq!(first.items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        let saved_id = first.items[0].id;
        update_state(&connection, saved_id, StatePatch { read: Some(true), starred: Some(true), later: Some(true) }).unwrap();
        b.source_rank = Some(1);
        b.published_at = 500;
        let mut c = sample("c", "C");
        c.source_rank = Some(0);
        c.published_at = 0;
        store_entries(&mut connection, id, "HN", None, &[c, b], None, None).unwrap();
        let second = list_entries(&connection, query()).unwrap();
        assert_eq!(second.items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["C", "B", "A"]);
        assert_eq!(second.items[2].source_rank, None);
        assert!(second.items[0].published_at > 0);
        let saved = entry(&connection, saved_id).unwrap();
        assert!(saved.read && saved.starred && saved.later);
        assert_eq!(saved.published_at, 100);
        assert_eq!(sources(&connection, false).unwrap()[0].kind, "hackernews");
        assert_eq!(source_by_id(&connection, id).unwrap().kind, "hackernews");
    }

    #[test]
    fn ranked_pages_include_live_and_archived_items_once() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "榜单", "https://news.example/api/s?id=zhihu", "newsnow", "", false, true, None).unwrap();
        let old = (0..150).map(|i| {
            let mut item = sample(&i.to_string(), &format!("条目{i}"));
            item.published_at = 100 + i % 5;
            item.source_rank = Some(i);
            item
        }).collect::<Vec<_>>();
        store_entries(&mut connection, id, "榜单", None, &old, None, None).unwrap();
        let current = old.iter().rev().take(30).enumerate().map(|(rank, item)| {
            let mut item = item.clone(); item.source_rank = Some(rank as i64); item
        }).collect::<Vec<_>>();
        store_entries(&mut connection, id, "榜单", None, &current, None, None).unwrap();
        let mut cursor = None;
        let mut all = Vec::new();
        loop {
            let page = list_entries(&connection, EntryQuery { subscription_id: Some(id), cursor, ..Default::default() }).unwrap();
            all.extend(page.items);
            if !page.has_more { break; }
            cursor = page.cursor;
        }
        assert_eq!(all.len(), 150);
        let ids = all.iter().map(|item| item.id).collect::<std::collections::HashSet<_>>();
        assert_eq!(ids.len(), 150);
        assert_eq!(all.iter().take(30).map(|item| item.source_rank.unwrap()).collect::<Vec<_>>(), (0..30).collect::<Vec<_>>());
        assert!(all.iter().skip(30).all(|item| item.source_rank.is_none()));
        assert_eq!(all[0].title, "条目149");
    }

    #[test]
    fn version_two_migration_preserves_entries_and_reading_state() {
        let mut connection = Connection::open_in_memory().unwrap();
        initialize(&mut connection).unwrap();
        let (id, _) = insert_source(&connection, "旧源", "https://example.org/feed", "rss", "技术", false, true, None).unwrap();
        store_entries(&mut connection, id, "旧源", None, &[sample("stable", "旧文章")], None, None).unwrap();
        update_state(&connection, 1, StatePatch { read: Some(true), starred: Some(true), later: None }).unwrap();
        connection.execute_batch("ALTER TABLE entries DROP COLUMN source_rank; PRAGMA user_version=2;").unwrap();
        initialize(&mut connection).unwrap();
        assert_eq!(connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).unwrap(), 5);
        let item = entry(&connection, 1).unwrap();
        assert!(item.read && item.starred && item.link_only);
        assert_eq!(item.title, "旧文章");
        assert_eq!(item.source_rank, None);
    }

    #[test]
    fn version_one_databases_gain_link_only_and_keep_data() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
            CREATE TABLE subscriptions (
                id INTEGER PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT NOT NULL UNIQUE,
                site_url TEXT,
                kind TEXT NOT NULL DEFAULT 'rss',
                folder TEXT NOT NULL DEFAULT '',
                allow_private INTEGER NOT NULL DEFAULT 0,
                etag TEXT,
                last_modified TEXT,
                last_fetched_at INTEGER,
                next_fetch_at INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                failures INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO subscriptions(title,url) VALUES ('旧订阅','https://old.example/feed');
            CREATE TABLE entries (id INTEGER PRIMARY KEY);
            PRAGMA user_version=1;"
        ).unwrap();
        initialize(&mut connection).unwrap();
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        assert_eq!(version, 5);
        let (title, link_only) = connection.query_row(
            "SELECT title,link_only FROM subscriptions WHERE url='https://old.example/feed'",
            [], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))).unwrap();
        assert_eq!(title, "旧订阅");
        assert_eq!(link_only, 0);
    }
}

