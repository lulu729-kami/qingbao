// @ts-nocheck
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { DatabaseSync } from "node:sqlite";
import path from "node:path";
import fs from "node:fs";

function stripHtml(html, maxLen = 600) {
  const text = String(html || "")
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  return text.length > maxLen ? `${text.slice(0, maxLen)}…` : text;
}

function getMuduDbPath() {
  const appData = process.env.APPDATA || "";
  return path.join(appData, "com.mudu.reader", "mudu.db");
}

function openMuduDb(readOnly = true) {
  const dbPath = getMuduDbPath();
  if (!fs.existsSync(dbPath)) return null;
  const db = new DatabaseSync(dbPath, { readOnly });
  if (!readOnly) {
    db.exec("PRAGMA busy_timeout = 3000;");
  }
  return db;
}

async function readJsonBody(req) {
  req.setEncoding("utf8");
  let raw = "";
  for await (const chunk of req) raw += chunk;
  return JSON.parse(raw || "{}");
}

function sendJson(res, status, data) {
  res.statusCode = status;
  res.setHeader("Content-Type", "application/json");
  res.end(JSON.stringify(data));
}

function mapEntryRow(row) {
  return {
    id: row.id,
    subscriptionId: row.subscriptionId,
    sourceTitle: row.sourceTitle,
    title: row.title,
    url: row.url,
    author: row.author,
    summary: row.summary,
    coverUrl: row.coverUrl,
    kind: row.kind,
    publishedAt: row.publishedAt,
    read: Boolean(row.read),
    starred: Boolean(row.starred),
    later: Boolean(row.later),
    bvid: row.bvid,
    mediaUrl: row.mediaUrl,
    mediaMime: row.mediaMime,
    position: row.position,
    duration: row.duration,
    linkOnly: Boolean(row.linkOnly),
    sourceRank: row.sourceRank ?? null,
    ...(row.contentHtml !== undefined ? { contentHtml: row.contentHtml } : {}),
  };
}

function aiDevProxy() {
  return {
    name: "ai-dev-proxy",
    configureServer(server) {
      server.middlewares.use("/__db/library", (req, res) => {
        if (req.method !== "GET") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        let db;
        try {
          db = openMuduDb(true);
          if (!db) {
            sendJson(res, 200, {
              subscriptions: [],
              counts: { all: 0, unread: 0, starred: 0, later: 0 },
            });
            return;
          }
          const subscriptions = db
            .prepare(
              `SELECT s.id, s.title, s.url, s.site_url AS siteUrl, s.kind, s.folder,
                      s.last_fetched_at AS lastFetchedAt, s.next_fetch_at AS nextFetchAt,
                      s.last_error AS lastError, s.link_only AS linkOnly,
                      (SELECT COUNT(*) FROM entries e JOIN entry_state st ON st.entry_id = e.id
                       WHERE e.subscription_id = s.id AND st.read = 0) AS unreadCount,
                      (SELECT COUNT(*) FROM entries e WHERE e.subscription_id = s.id) AS totalCount,
                      s.sort_order AS sortOrder, s.last_successful_at AS lastSuccessfulAt
               FROM subscriptions s
               ORDER BY s.sort_order, s.folder, s.title COLLATE NOCASE`,
            )
            .all()
            .map((row) => ({
              ...row,
              linkOnly: Boolean(row.linkOnly),
            }));
          const countsRow = db
            .prepare(
              `SELECT COUNT(*) AS allCount,
                      COALESCE(SUM(read = 0), 0) AS unread,
                      COALESCE(SUM(starred), 0) AS starred,
                      COALESCE(SUM(later), 0) AS later
               FROM entry_state`,
            )
            .get();
          sendJson(res, 200, {
            subscriptions,
            counts: {
              all: countsRow?.allCount || 0,
              unread: countsRow?.unread || 0,
              starred: countsRow?.starred || 0,
              later: countsRow?.later || 0,
            },
          });
        } catch (err) {
          sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
        } finally {
          db?.close();
        }
      });

      server.middlewares.use("/__db/entries", async (req, res) => {
        if (req.method !== "POST") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        let db;
        try {
          const body = await readJsonBody(req);
          const query = body?.query || {};
          db = openMuduDb(true);
          if (!db) {
            sendJson(res, 200, { items: [], cursor: null, hasMore: false });
            return;
          }
          let ranked = false;
          if (query.subscriptionId != null) {
            const rankRow = db
              .prepare(
                `SELECT kind IN ('hackernews','newsnow') OR
                        (kind='github' AND url LIKE 'https://api.github.com/search/repositories?%') AS ranked
                 FROM subscriptions WHERE id = ?`,
              )
              .get(query.subscriptionId);
            ranked = Boolean(rankRow?.ranked);
          }
          let sql = `SELECT e.id, e.subscription_id AS subscriptionId, s.title AS sourceTitle,
                            e.title, e.url, e.author, e.summary, e.cover_url AS coverUrl,
                            e.kind, e.published_at AS publishedAt, st.read, st.starred, st.later,
                            e.bvid, e.media_url AS mediaUrl, e.media_mime AS mediaMime,
                            st.position, st.duration, s.link_only AS linkOnly, e.source_rank AS sourceRank
                     FROM entries e
                     JOIN subscriptions s ON s.id = e.subscription_id
                     JOIN entry_state st ON st.entry_id = e.id
                     WHERE 1=1`;
          const params = [];
          const view = String(query.view || "");
          if (view === "unread") sql += " AND st.read = 0";
          else if (view === "starred") sql += " AND st.starred = 1";
          else if (view === "later") sql += " AND st.later = 1";
          else if (view !== "all" && view !== "") {
            sendJson(res, 400, { error: "未知的列表筛选" });
            return;
          }
          if (query.subscriptionId != null) {
            sql += " AND e.subscription_id = ?";
            params.push(query.subscriptionId);
          }
          if (query.mediaType) {
            if (!["video", "audio", "article"].includes(query.mediaType)) {
              sendJson(res, 400, { error: "未知的媒体类型" });
              return;
            }
            sql += " AND e.kind = ?";
            params.push(query.mediaType);
          }
          const search = String(query.search || "").trim();
          if (search.length >= 3) {
            sql += " AND e.id IN (SELECT rowid FROM entries_fts WHERE entries_fts MATCH ?)";
            params.push(`"${search.replace(/"/g, '""')}"`);
          } else if (search) {
            sql += " AND (instr(lower(e.title), lower(?)) > 0 OR instr(lower(e.author), lower(?)) > 0)";
            params.push(search, search);
          }
          if (query.cursor) {
            if (ranked) {
              sql += ` AND (COALESCE(e.source_rank, 9223372036854775807) > ? OR
                        (COALESCE(e.source_rank, 9223372036854775807) = ? AND
                        (e.published_at < ? OR (e.published_at = ? AND e.id > ?))))`;
              const rank = query.cursor.sourceRank ?? Number.MAX_SAFE_INTEGER;
              params.push(rank, rank);
            } else {
              sql += " AND (e.published_at < ? OR (e.published_at = ? AND e.id > ?))";
            }
            params.push(query.cursor.publishedAt, query.cursor.publishedAt, query.cursor.id);
          }
          if (ranked) {
            sql += " ORDER BY COALESCE(e.source_rank, 9223372036854775807) ASC, e.published_at DESC, e.id ASC LIMIT 61";
          } else {
            sql += " ORDER BY e.published_at DESC, e.id ASC LIMIT 61";
          }
          const rows = db.prepare(sql).all(...params);
          const hasMore = rows.length > 60;
          const items = rows.slice(0, 60).map(mapEntryRow);
          const last = items[items.length - 1];
          const cursor = last
            ? { publishedAt: last.publishedAt, id: last.id, sourceRank: last.sourceRank }
            : null;
          sendJson(res, 200, { items, cursor, hasMore });
        } catch (err) {
          sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
        } finally {
          db?.close();
        }
      });

      server.middlewares.use("/__db/entry_state", async (req, res) => {
        if (req.method !== "POST") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        let db;
        try {
          const body = await readJsonBody(req);
          const id = Number(body?.id);
          const patch = body?.patch || {};
          db = openMuduDb(false);
          if (!db || !Number.isFinite(id) || id <= 0) {
            sendJson(res, 404, { error: "这条内容已不存在" });
            return;
          }
          const sets = [];
          const params = [];
          if (typeof patch.read === "boolean") {
            sets.push("read = ?");
            params.push(patch.read ? 1 : 0);
          }
          if (typeof patch.starred === "boolean") {
            sets.push("starred = ?");
            params.push(patch.starred ? 1 : 0);
          }
          if (typeof patch.later === "boolean") {
            sets.push("later = ?");
            params.push(patch.later ? 1 : 0);
          }
          if (sets.length > 0) {
            params.push(id);
            db.prepare(`UPDATE entry_state SET ${sets.join(", ")} WHERE entry_id = ?`).run(...params);
          }
          sendJson(res, 200, { ok: true });
        } catch (err) {
          sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
        } finally {
          db?.close();
        }
      });

      server.middlewares.use("/__db/progress", async (req, res) => {
        if (req.method !== "POST") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        let db;
        try {
          const body = await readJsonBody(req);
          const id = Number(body?.id);
          db = openMuduDb(false);
          if (db && Number.isFinite(id) && id > 0) {
            db.prepare("UPDATE entry_state SET position = ?, duration = ? WHERE entry_id = ?").run(
              Number(body.position || 0),
              Number(body.duration || 0),
              id,
            );
          }
          sendJson(res, 200, { ok: true });
        } catch (err) {
          sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
        } finally {
          db?.close();
        }
      });

      server.middlewares.use("/__db/entry", (req, res) => {
        if (req.method !== "GET") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        let db;
        try {
          const urlObj = new URL(req.url || "/", "http://127.0.0.1");
          const id = Number(urlObj.searchParams.get("id"));
          db = openMuduDb(true);
          if (!db || !Number.isFinite(id) || id <= 0) {
            sendJson(res, 404, { error: "这条内容已不存在" });
            return;
          }
          const row = db
            .prepare(
              `SELECT e.id, e.subscription_id AS subscriptionId, s.title AS sourceTitle,
                      e.title, e.url, e.author, e.summary, e.cover_url AS coverUrl,
                      e.kind, e.published_at AS publishedAt, st.read, st.starred, st.later,
                      e.bvid, e.media_url AS mediaUrl, e.media_mime AS mediaMime,
                      st.position, st.duration, s.link_only AS linkOnly, e.source_rank AS sourceRank,
                      e.content_html AS contentHtml
               FROM entries e
               JOIN subscriptions s ON s.id = e.subscription_id
               JOIN entry_state st ON st.entry_id = e.id
               WHERE e.id = ?`,
            )
            .get(id);
          if (!row) {
            sendJson(res, 404, { error: "这条内容已不存在" });
            return;
          }
          sendJson(res, 200, mapEntryRow(row));
        } catch (err) {
          sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
        } finally {
          db?.close();
        }
      });

      server.middlewares.use("/__recent_entries", (req, res) => {
        if (req.method !== "GET") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        try {
          const appData = process.env.APPDATA || "";
          const dbPath = path.join(appData, "com.mudu.reader", "mudu.db");
          if (!fs.existsSync(dbPath)) {
            res.setHeader("Content-Type", "application/json");
            res.end("[]");
            return;
          }
          const db = new DatabaseSync(dbPath, { readOnly: true });
          const rows = db
            .prepare(
              `SELECT e.id, COALESCE(s.title, '未分类') AS sourceTitle, e.author, e.title,
                      e.published_at AS publishedAt, e.summary, e.content_html AS contentHtml
               FROM entries e
               LEFT JOIN subscriptions s ON s.id = e.subscription_id
               ORDER BY COALESCE(e.published_at, '') DESC, e.id DESC
               LIMIT 50`,
            )
            .all();
          db.close();
          const result = rows.map((r) => ({
            id: r.id,
            sourceTitle: r.sourceTitle,
            author: r.author || "",
            title: r.title || "",
            publishedAt: r.publishedAt || "",
            summary: r.summary || "",
            contentExcerpt: stripHtml(r.contentHtml || r.summary || "", 600),
          }));
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify(result));
        } catch (err) {
          res.statusCode = 500;
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ error: err instanceof Error ? err.message : String(err) }));
        }
      });

      server.middlewares.use("/__search_articles", (req, res) => {
        try {
          const urlObj = new URL(req.url || "/", "http://127.0.0.1");
          const q = (urlObj.searchParams.get("q") || "").trim();
          const appData = process.env.APPDATA || "";
          const dbPath = path.join(appData, "com.mudu.reader", "mudu.db");
          if (!fs.existsSync(dbPath) || !q) {
            res.setHeader("Content-Type", "application/json");
            res.end("[]");
            return;
          }
          const db = new DatabaseSync(dbPath, { readOnly: true });
          const like = `%${q}%`;
          const rows = db
            .prepare(
              `SELECT e.id, COALESCE(s.title, '未分类') AS sourceTitle, e.title,
                      e.published_at AS publishedAt, e.summary
               FROM entries e
               LEFT JOIN subscriptions s ON s.id = e.subscription_id
               WHERE e.title LIKE ? OR e.summary LIKE ? OR e.content_html LIKE ?
               ORDER BY COALESCE(e.published_at, '') DESC, e.id DESC
               LIMIT 10`,
            )
            .all(like, like, like);
          db.close();
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify(rows));
        } catch (err) {
          res.statusCode = 500;
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ error: err instanceof Error ? err.message : String(err) }));
        }
      });

      server.middlewares.use("/__article", (req, res) => {
        try {
          const urlObj = new URL(req.url || "/", "http://127.0.0.1");
          const id = Number(urlObj.searchParams.get("id"));
          const appData = process.env.APPDATA || "";
          const dbPath = path.join(appData, "com.mudu.reader", "mudu.db");
          if (!fs.existsSync(dbPath) || !Number.isFinite(id) || id <= 0) {
            res.statusCode = 404;
            res.setHeader("Content-Type", "application/json");
            res.end(JSON.stringify({ error: "未找到该文章" }));
            return;
          }
          const db = new DatabaseSync(dbPath, { readOnly: true });
          const row = db
            .prepare(
              `SELECT e.id, COALESCE(s.title, '未分类') AS sourceTitle, e.author, e.title,
                      e.url, e.published_at AS publishedAt, e.summary, e.content_html AS contentHtml
               FROM entries e
               LEFT JOIN subscriptions s ON s.id = e.subscription_id
               WHERE e.id = ?`,
            )
            .get(id);
          db.close();
          if (!row) {
            res.statusCode = 404;
            res.setHeader("Content-Type", "application/json");
            res.end(JSON.stringify({ error: "未找到该文章" }));
            return;
          }
          res.setHeader("Content-Type", "application/json");
          res.end(
            JSON.stringify({
              id: row.id,
              sourceTitle: row.sourceTitle,
              author: row.author || "",
              title: row.title || "",
              url: row.url || "",
              publishedAt: row.publishedAt || "",
              summary: row.summary || "",
              content: stripHtml(row.contentHtml || row.summary || "", 3000),
            }),
          );
        } catch (err) {
          res.statusCode = 500;
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ error: err instanceof Error ? err.message : String(err) }));
        }
      });

      server.middlewares.use("/__ai_proxy", async (req, res) => {
        if (req.method !== "POST") {
          res.statusCode = 405;
          res.end("Method Not Allowed");
          return;
        }
        try {
          req.setEncoding("utf8");
          let raw = "";
          for await (const chunk of req) raw += chunk;
          const payload = JSON.parse(raw || "{}");
          const targetUrl = String(payload?.url || "");
          if (!/^https?:\/\//i.test(targetUrl)) {
            res.statusCode = 400;
            res.end(JSON.stringify({ error: "Invalid target URL" }));
            return;
          }
          const upstream = await fetch(targetUrl, {
            method: payload.method || "GET",
            headers: payload.headers || {},
            body: payload.body ? JSON.stringify(payload.body) : undefined,
          });
          res.statusCode = upstream.status;
          const contentType = upstream.headers.get("content-type");
          if (contentType) res.setHeader("Content-Type", contentType);
          if (upstream.body) {
            for await (const chunk of upstream.body) {
              res.write(chunk);
            }
            res.end();
          } else {
            res.end();
          }
        } catch (err) {
          res.statusCode = 502;
          res.setHeader("Content-Type", "application/json");
          res.end(JSON.stringify({ error: err instanceof Error ? err.message : String(err) }));
        }
      });
    },
  };
}

export default defineConfig({
  plugins: [svelte(), aiDevProxy()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  build: {
    target: "es2022",
  },
});
