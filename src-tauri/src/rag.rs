use crate::db::{sql_error, Database};
use crate::network;
use fastembed::{
    InitOptionsUserDefined, Pooling, TextEmbedding, TokenizerFiles, UserDefinedEmbeddingModel,
};
use rusqlite::{params, types::Value, Connection};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[cfg(test)]
pub const BGE_DIM: usize = 512;
const BGE_QUERY_PREFIX: &str = "为这个句子生成表示以用于检索相关文章：";
const PARENT_MAX_CHARS: usize = 900;
const PARENT_OVERLAP_CHARS: usize = 120;
const CHILD_MAX_CHARS: usize = 280;
const CHILD_OVERLAP_CHARS: usize = 60;
const RRF_K: f64 = 60.0;
const CANDIDATE_POOL_SIZE: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentChunk {
    pub index: usize,
    pub content: String,
    pub children: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RagStatus {
    pub total_entries: i64,
    pub indexed_entries: i64,
    pub total_parents: i64,
    pub total_chunks: i64,
    pub model_name: String,
    pub model_ready: bool,
    pub indexing: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RagSearchHit {
    pub entry_id: i64,
    pub subscription_id: i64,
    pub source_title: String,
    pub title: String,
    pub url: String,
    pub published_at: i64,
    pub parent_id: i64,
    pub parent_content: String,
    pub matched_chunk: String,
    pub rrf_score: f64,
    pub vector_score: Option<f32>,
    pub vector_rank: Option<usize>,
    pub bm25_rank: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RagSearchResult {
    pub query: String,
    pub hits: Vec<RagSearchHit>,
    pub vector_candidates: usize,
    pub bm25_candidates: usize,
}

#[derive(Clone)]
pub struct CachedChunkVec {
    pub chunk_id: i64,
    pub subscription_id: i64,
    pub folder_lower: String,
    pub embedding: Vec<f32>,
}

#[derive(Clone)]
pub struct RagEngine {
    cache_dir: PathBuf,
    model: Arc<Mutex<Option<TextEmbedding>>>,
    indexing: Arc<Mutex<bool>>,
    last_error: Arc<Mutex<Option<String>>>,
    query_cache: Arc<Mutex<Vec<(String, Vec<f32>)>>>,
    vector_cache: Arc<Mutex<Option<Vec<CachedChunkVec>>>>,
}

impl RagEngine {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            cache_dir: app_data_dir.join("rag-models"),
            model: Arc::new(Mutex::new(None)),
            indexing: Arc::new(Mutex::new(false)),
            last_error: Arc::new(Mutex::new(None)),
            query_cache: Arc::new(Mutex::new(Vec::new())),
            vector_cache: Arc::new(Mutex::new(None)),
        }
    }

    pub fn invalidate_vector_cache(&self) {
        if let Ok(mut g) = self.vector_cache.lock() {
            *g = None;
        }
    }

    /// Release loaded ONNX session and in-memory vector cache when idle.
    pub fn unload_idle_resources(&self) {
        if self.is_indexing() {
            return;
        }
        if let Ok(mut g) = self.model.lock() {
            *g = None;
        }
        self.invalidate_vector_cache();
    }

    pub fn is_model_loaded(&self) -> bool {
        self.model.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn is_indexing(&self) -> bool {
        self.indexing.lock().map(|g| *g).unwrap_or(false)
    }

    pub fn set_indexing(&self, value: bool) {
        if let Ok(mut g) = self.indexing.lock() {
            *g = value;
        }
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_error(&self, err: Option<String>) {
        if let Ok(mut g) = self.last_error.lock() {
            *g = err;
        }
    }

    pub async fn prepare_model(&self) -> Result<(), String> {
        if self.is_model_loaded() {
            return Ok(());
        }
        let model_dir = self.cache_dir.join("bge-small-zh-v1.5");
        ensure_bge_model_files(&model_dir).await.map_err(|e| {
            self.set_error(Some(e.clone()));
            e
        })?;

        let engine = self.clone();
        tokio::task::spawn_blocking(move || engine.load_model_from_dir(&model_dir))
            .await
            .map_err(|e| format!("加载 BGE 模型线程异常：{e}"))?
    }

    fn load_model_from_dir(&self, model_dir: &Path) -> Result<(), String> {
        let mut guard = self.model.lock().map_err(|_| "模型锁异常".to_owned())?;
        if guard.is_some() {
            return Ok(());
        }

        let read_file = |name: &str| -> Result<Vec<u8>, String> {
            std::fs::read(model_dir.join(name))
                .map_err(|e| format!("读取本地 BGE 模型文件 {name} 失败：{e}"))
        };

        let onnx_file = read_file("model.onnx")?;
        let tokenizer_files = TokenizerFiles {
            tokenizer_file: read_file("tokenizer.json")?,
            config_file: read_file("config.json")?,
            special_tokens_map_file: read_file("special_tokens_map.json")?,
            tokenizer_config_file: read_file("tokenizer_config.json")?,
        };

        let user_model =
            UserDefinedEmbeddingModel::new(onnx_file, tokenizer_files).with_pooling(Pooling::Cls);
        let max_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let capped_threads = (max_threads / 2).clamp(2, 4);
        let mut init_opts = InitOptionsUserDefined::default();
        init_opts.intra_threads = Some(capped_threads);
        init_opts.session_config = vec![
            ("session.intra_op.allow_spinning".to_owned(), "0".to_owned()),
            ("session.inter_op.allow_spinning".to_owned(), "0".to_owned()),
        ];
        let embedding = TextEmbedding::try_new_from_user_defined(user_model, init_opts)
            .map_err(|e| {
                    let msg = format!("初始化本地 BGE 模型（bge-small-zh-v1.5）失败：{e}");
                    self.set_error(Some(msg.clone()));
                    msg
                })?;
        self.set_error(None);
        *guard = Some(embedding);
        Ok(())
    }

    pub fn embed_passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        if !self.is_model_loaded() {
            self.load_model_from_dir(&self.cache_dir.join("bge-small-zh-v1.5"))?;
        }
        let mut guard = self.model.lock().map_err(|_| "模型锁异常".to_owned())?;
        let model = guard.as_mut().ok_or_else(|| "BGE 模型未初始化".to_owned())?;
        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
        model
            .embed(refs, Some(16))
            .map_err(|e| format!("BGE 文本向量化失败：{e}"))
    }

    pub fn embed_query(&self, query: &str) -> Result<Vec<f32>, String> {
        let key = query.trim().to_owned();
        if let Ok(mut qc) = self.query_cache.lock() {
            if let Some(pos) = qc.iter().position(|(k, _)| k == &key) {
                let entry = qc.remove(pos);
                let vec = entry.1.clone();
                qc.push(entry);
                return Ok(vec);
            }
        }
        if !self.is_model_loaded() {
            self.load_model_from_dir(&self.cache_dir.join("bge-small-zh-v1.5"))?;
        }
        let mut guard = self.model.lock().map_err(|_| "模型锁异常".to_owned())?;
        let model = guard.as_mut().ok_or_else(|| "BGE 模型未初始化".to_owned())?;
        let prefixed = format!("{BGE_QUERY_PREFIX}{key}");
        let mut out = model
            .embed(vec![prefixed.as_str()], None)
            .map_err(|e| format!("BGE 查询向量化失败：{e}"))?;
        let vec = out.pop().ok_or_else(|| "BGE 未返回查询向量".to_owned())?;
        if let Ok(mut qc) = self.query_cache.lock() {
            if qc.len() >= 64 {
                qc.remove(0);
            }
            qc.push((key, vec.clone()));
        }
        Ok(vec)
    }
}

async fn ensure_bge_model_files(model_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(model_dir)
        .map_err(|e| format!("创建 BGE 模型缓存目录失败：{e}"))?;

    let files = [
        ("model.onnx", "onnx/model.onnx"),
        ("tokenizer.json", "tokenizer.json"),
        ("config.json", "config.json"),
        ("special_tokens_map.json", "special_tokens_map.json"),
        ("tokenizer_config.json", "tokenizer_config.json"),
    ];

    let missing: Vec<(&str, &str)> = files
        .into_iter()
        .filter(|(local_name, _)| {
            let p = model_dir.join(local_name);
            !p.is_file() || std::fs::metadata(&p).map(|m| m.len() == 0).unwrap_or(true)
        })
        .collect();

    if missing.is_empty() {
        return Ok(());
    }

    let client = network::ai_api_client(false)?;
    let bases = [
        "https://huggingface.co/Xenova/bge-small-zh-v1.5/resolve/main",
        "https://hf-mirror.com/Xenova/bge-small-zh-v1.5/resolve/main",
    ];

    for (local_name, remote_path) in missing {
        let mut last_err = String::new();
        let mut downloaded = None;
        for base in bases {
            let url = format!("{base}/{remote_path}");
            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) if !bytes.is_empty() => {
                        downloaded = Some(bytes);
                        break;
                    }
                    Ok(_) => last_err = format!("{url} 返回空文件"),
                    Err(e) => last_err = format!("读取 {url} 失败：{e}"),
                },
                Ok(resp) => last_err = format!("{url} 返回 HTTP {}", resp.status().as_u16()),
                Err(e) => last_err = format!("连接 {url} 失败：{e}"),
            }
        }
        let bytes = downloaded.ok_or_else(|| {
            format!("下载 BGE 模型文件 {remote_path} 失败（已尝试官方源与镜像，若使用代理请确认系统代理已开启）：{last_err}")
        })?;
        let target = model_dir.join(local_name);
        let tmp = model_dir.join(format!("{local_name}.part"));
        std::fs::write(&tmp, &bytes)
            .map_err(|e| format!("写入模型缓存 {local_name} 失败：{e}"))?;
        std::fs::rename(&tmp, &target)
            .map_err(|e| format!("保存模型缓存 {local_name} 失败：{e}"))?;
    }

    Ok(())
}

pub fn html_to_clean_text(html: &str, summary: &str) -> String {
    let raw = if html.trim().is_empty() { summary } else { html };
    if raw.trim().is_empty() {
        return String::new();
    }
    let document = scraper::Html::parse_fragment(raw);
    let mut out = String::new();
    for text in document.root_element().text() {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(trimmed);
    }
    if out.is_empty() {
        summary.trim().to_owned()
    } else {
        out
    }
}

pub fn compute_content_hash(title: &str, author: &str, body: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(title.as_bytes());
    hasher.update(b"\x00");
    hasher.update(author.as_bytes());
    hasher.update(b"\x00");
    hasher.update(body.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Splits text into overlapping Parent chunks (along paragraph boundaries where
/// possible) and each Parent chunk into smaller overlapping Child chunks.
pub fn build_parent_child_chunks(
    title: &str,
    source_title: &str,
    body_text: &str,
) -> Vec<ParentChunk> {
    let clean_title = title.trim();
    let clean_source = source_title.trim();
    let clean_body = body_text.trim();
    let full_text = if clean_body.is_empty() {
        format!("{clean_title}\n来源：{clean_source}")
    } else {
        clean_body.to_owned()
    };

    let parent_spans = split_with_overlap(&full_text, PARENT_MAX_CHARS, PARENT_OVERLAP_CHARS, true);
    let mut result = Vec::with_capacity(parent_spans.len());

    for (idx, p_text) in parent_spans.into_iter().enumerate() {
        let parent_content = if idx == 0 || !p_text.contains(clean_title) {
            format!("《{clean_title}》（来源：{clean_source}）\n{p_text}")
        } else {
            p_text.clone()
        };

        let raw_children = split_with_overlap(&p_text, CHILD_MAX_CHARS, CHILD_OVERLAP_CHARS, false);
        let children = raw_children
            .into_iter()
            .filter(|c| !c.trim().is_empty())
            .map(|c| format!("《{clean_title}》：{c}"))
            .collect::<Vec<_>>();

        if !children.is_empty() {
            result.push(ParentChunk {
                index: idx,
                content: parent_content,
                children,
            });
        }
    }
    result
}

fn split_with_overlap(
    text: &str,
    max_chars: usize,
    overlap_chars: usize,
    prefer_paragraph: bool,
) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    if chars.len() <= max_chars {
        return vec![text.trim().to_owned()];
    }

    let mut chunks = Vec::new();
    let mut start = 0usize;
    let total = chars.len();

    while start < total {
        let hard_end = (start + max_chars).min(total);
        let mut end = hard_end;

        if hard_end < total {
            let search_floor = start + max_chars / 2;
            let mut found = None;
            for i in (search_floor..hard_end).rev() {
                let ch = chars[i];
                let is_boundary = if prefer_paragraph {
                    ch == '\n'
                } else {
                    matches!(ch, '\n' | '。' | '！' | '？' | '.' | '!' | '?' | '；' | ';')
                };
                if is_boundary {
                    found = Some(i + 1);
                    break;
                }
            }
            if found.is_none() && prefer_paragraph {
                for i in (search_floor..hard_end).rev() {
                    if matches!(chars[i], '。' | '！' | '？' | '.' | '!' | '?') {
                        found = Some(i + 1);
                        break;
                    }
                }
            }
            if let Some(pos) = found {
                end = pos;
            }
        }

        let slice: String = chars[start..end].iter().collect();
        let trimmed = slice.trim();
        if !trimmed.is_empty() {
            chunks.push(trimmed.to_owned());
        }

        if end >= total {
            break;
        }
        let next_start = end.saturating_sub(overlap_chars);
        start = if next_start <= start { end } else { next_start };
    }

    chunks
}

pub fn encode_f32_vec(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

pub fn decode_f32_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;
    for i in 0..a.len() {
        dot += a[i] * b[i];
        norm_a += a[i] * a[i];
        norm_b += b[i] * b[i];
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        dot / denom
    }
}

#[derive(Clone)]
pub struct EntryForRag {
    pub id: i64,
    pub source_title: String,
    pub title: String,
    pub summary: String,
    pub content_html: String,
    pub content_hash: String,
}

pub fn list_pending_entries(connection: &Connection, limit: usize) -> Result<Vec<EntryForRag>, String> {
    let mut stmt = connection
        .prepare(
            "SELECT e.id, s.title, e.title, e.author, e.summary, e.content_html
             FROM entries e
             JOIN subscriptions s ON s.id = e.subscription_id
             LEFT JOIN rag_entry_state r ON r.entry_id = e.id
             WHERE r.entry_id IS NULL
             ORDER BY e.published_at DESC, e.id DESC
             LIMIT ?",
        )
        .map_err(sql_error)?;

    let rows = stmt
        .query_map([limit as i64], |row| {
            let title: String = row.get(2)?;
            let author: String = row.get(3)?;
            let summary: String = row.get(4)?;
            let content_html: String = row.get(5)?;
            let body = html_to_clean_text(&content_html, &summary);
            let content_hash = compute_content_hash(&title, &author, &body);
            Ok(EntryForRag {
                id: row.get(0)?,
                source_title: row.get(1)?,
                title,
                summary,
                content_html,
                content_hash,
            })
        })
        .map_err(sql_error)?;

    rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
}

pub fn save_entry_chunks(
    connection: &mut Connection,
    entry_id: i64,
    content_hash: &str,
    parents: &[ParentChunk],
    chunk_embeddings: &[Vec<f32>],
) -> Result<(), String> {
    let tx = connection.transaction().map_err(sql_error)?;
    tx.execute("DELETE FROM entry_chunks WHERE entry_id=?", [entry_id])
        .map_err(sql_error)?;
    tx.execute("DELETE FROM entry_parents WHERE entry_id=?", [entry_id])
        .map_err(sql_error)?;

    let mut flat_idx = 0usize;
    let mut chunk_seq = 0i64;
    for parent in parents {
        tx.execute(
            "INSERT INTO entry_parents(entry_id, parent_index, content) VALUES (?, ?, ?)",
            params![entry_id, parent.index as i64, parent.content],
        )
        .map_err(sql_error)?;
        let parent_id = tx.last_insert_rowid();

        for child in &parent.children {
            let emb = chunk_embeddings
                .get(flat_idx)
                .ok_or_else(|| "向量数量与分块数量不一致".to_owned())?;
            let blob = encode_f32_vec(emb);
            tx.execute(
                "INSERT INTO entry_chunks(entry_id, parent_id, chunk_index, content, embedding)
                 VALUES (?, ?, ?, ?, ?)",
                params![entry_id, parent_id, chunk_seq, child, blob],
            )
            .map_err(sql_error)?;
            let chunk_id = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO entry_chunks_fts(rowid, content) VALUES (?, ?)",
                params![chunk_id, child],
            )
            .map_err(sql_error)?;
            flat_idx += 1;
            chunk_seq += 1;
        }
    }

    tx.execute(
        "INSERT INTO rag_entry_state(entry_id, content_hash, indexed_at)
         VALUES (?, ?, unixepoch())
         ON CONFLICT(entry_id) DO UPDATE SET content_hash=excluded.content_hash, indexed_at=excluded.indexed_at",
        params![entry_id, content_hash],
    )
    .map_err(sql_error)?;
    tx.commit().map_err(sql_error)
}

pub fn clear_all_rag_index(connection: &mut Connection) -> Result<(), String> {
    connection
        .execute_batch(
            "BEGIN;
            DELETE FROM entry_chunks;
            DELETE FROM entry_parents;
            DELETE FROM entry_chunks_fts;
            DELETE FROM rag_entry_state;
            COMMIT;",
        )
        .map_err(sql_error)
}

pub fn get_rag_status(connection: &Connection, engine: &RagEngine) -> Result<RagStatus, String> {
    let total_entries: i64 = connection
        .query_row("SELECT COUNT(*) FROM entries", [], |r| r.get(0))
        .map_err(sql_error)?;
    let indexed_entries: i64 = connection
        .query_row("SELECT COUNT(*) FROM rag_entry_state", [], |r| r.get(0))
        .map_err(sql_error)?;
    let total_parents: i64 = connection
        .query_row("SELECT COUNT(*) FROM entry_parents", [], |r| r.get(0))
        .map_err(sql_error)?;
    let total_chunks: i64 = connection
        .query_row("SELECT COUNT(*) FROM entry_chunks", [], |r| r.get(0))
        .map_err(sql_error)?;

    Ok(RagStatus {
        total_entries,
        indexed_entries,
        total_parents,
        total_chunks,
        model_name: "BAAI/bge-small-zh-v1.5 (512d)".to_owned(),
        model_ready: engine.is_model_loaded(),
        indexing: engine.is_indexing(),
        last_error: engine.last_error(),
    })
}

pub async fn sync_pending_entries(
    db: &Database,
    engine: &RagEngine,
    max_entries: usize,
) -> Result<usize, String> {
    if engine.is_indexing() {
        return Ok(0);
    }
    engine.set_indexing(true);
    let result = sync_pending_inner(db, engine, max_entries).await;
    engine.set_indexing(false);
    if let Err(ref err) = result {
        engine.set_error(Some(err.clone()));
    }
    result
}

async fn sync_pending_inner(
    db: &Database,
    engine: &RagEngine,
    max_entries: usize,
) -> Result<usize, String> {
    let pending = db
        .call(move |conn| list_pending_entries(conn, max_entries))
        .await?;
    if pending.is_empty() {
        return Ok(0);
    }
    engine.prepare_model().await?;

    struct PreparedEntry {
        id: i64,
        content_hash: String,
        parents: Vec<ParentChunk>,
        embeddings: Vec<Vec<f32>>,
    }

    const MICRO_BATCH: usize = 10;
    let mut total_indexed = 0usize;

    for (batch_idx, batch) in pending.chunks(MICRO_BATCH).enumerate() {
        if batch_idx > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        }
        let batch_vec = batch.to_vec();
        let engine_clone = engine.clone();
        let prepared = tokio::task::spawn_blocking(move || -> Result<Vec<PreparedEntry>, String> {
            let mut all_texts: Vec<String> = Vec::new();
            let mut drafts: Vec<(i64, String, Vec<ParentChunk>, usize)> =
                Vec::with_capacity(batch_vec.len());

            for entry in batch_vec {
                let body = html_to_clean_text(&entry.content_html, &entry.summary);
                let parents = build_parent_child_chunks(&entry.title, &entry.source_title, &body);
                let count: usize = parents.iter().map(|p| p.children.len()).sum();
                for p in &parents {
                    all_texts.extend(p.children.iter().cloned());
                }
                drafts.push((entry.id, entry.content_hash, parents, count));
            }

            let all_embeddings = engine_clone.embed_passages(&all_texts)?;
            let mut offset = 0usize;
            let mut out = Vec::with_capacity(drafts.len());
            for (id, content_hash, parents, count) in drafts {
                let end = offset + count;
                let embs = all_embeddings
                    .get(offset..end)
                    .ok_or_else(|| "批量向量切片越界".to_owned())?
                    .to_vec();
                offset = end;
                out.push(PreparedEntry {
                    id,
                    content_hash,
                    parents,
                    embeddings: embs,
                });
            }
            Ok(out)
        })
        .await
        .map_err(|e| format!("向量化任务失败：{e}"))??;

        let count = prepared.len();
        db.call(move |conn| {
            for item in prepared {
                save_entry_chunks(
                    conn,
                    item.id,
                    &item.content_hash,
                    &item.parents,
                    &item.embeddings,
                )?;
            }
            Ok(())
        })
        .await?;
        engine.invalidate_vector_cache();
        total_indexed += count;
    }

    Ok(total_indexed)
}

#[derive(Clone)]
struct ChunkRowMeta {
    entry_id: i64,
    subscription_id: i64,
    source_title: String,
    title: String,
    url: String,
    published_at: i64,
    parent_id: i64,
    parent_content: String,
    chunk_content: String,
}

/// Performs Hybrid Search:
/// 1) Dense Vector Cosine Search over Child chunks
/// 2) Sparse BM25 Search over `entry_chunks_fts` (with short-query fallback)
/// 3) Reciprocal Rank Fusion (RRF) -> Parent-Child retrieval deduplication
pub fn hybrid_search_cached(
    connection: &Connection,
    engine: &RagEngine,
    query: &str,
    query_vec: &[f32],
    top_k: usize,
    subscription_id: Option<i64>,
    folder: Option<&str>,
) -> Result<RagSearchResult, String> {
    let clean_query = query.trim();
    if clean_query.is_empty() {
        return Ok(RagSearchResult {
            query: String::new(),
            hits: Vec::new(),
            vector_candidates: 0,
            bm25_candidates: 0,
        });
    }

    // Ensure in-memory vector cache is populated once
    let needs_load = engine
        .vector_cache
        .lock()
        .map(|g| g.is_none())
        .unwrap_or(true);
    if needs_load {
        let mut stmt = connection
            .prepare(
                "SELECT c.id, e.subscription_id, lower(COALESCE(s.folder, '')), c.embedding
                 FROM entry_chunks c
                 JOIN entries e ON e.id = c.entry_id
                 JOIN subscriptions s ON s.id = e.subscription_id",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([], |row| {
                let chunk_id: i64 = row.get(0)?;
                let sub_id: i64 = row.get(1)?;
                let folder_lower: String = row.get(2)?;
                let blob: Vec<u8> = row.get(3)?;
                Ok(CachedChunkVec {
                    chunk_id,
                    subscription_id: sub_id,
                    folder_lower,
                    embedding: decode_f32_vec(&blob),
                })
            })
            .map_err(sql_error)?;
        let mut loaded = Vec::new();
        for item in rows {
            loaded.push(item.map_err(sql_error)?);
        }
        if let Ok(mut g) = engine.vector_cache.lock() {
            *g = Some(loaded);
        }
    }

    let folder_filter = folder
        .map(|f| f.trim().to_lowercase())
        .filter(|f| !f.is_empty());

    let mut vector_scored: Vec<(i64, f32)> = Vec::new();
    if let Ok(g) = engine.vector_cache.lock() {
        if let Some(cached) = g.as_ref() {
            for item in cached {
                if let Some(sub_id) = subscription_id {
                    if item.subscription_id != sub_id {
                        continue;
                    }
                }
                if let Some(ref f_lower) = folder_filter {
                    if &item.folder_lower != f_lower {
                        continue;
                    }
                }
                let sim = cosine_similarity(query_vec, &item.embedding);
                vector_scored.push((item.chunk_id, sim));
            }
        }
    }
    vector_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    vector_scored.truncate(CANDIDATE_POOL_SIZE);

    hybrid_search_fuse_and_fetch(
        connection,
        clean_query,
        vector_scored,
        top_k,
        subscription_id,
        folder,
    )
}

#[cfg(test)]
pub fn hybrid_search_with_vector(
    connection: &Connection,
    query: &str,
    query_vec: &[f32],
    top_k: usize,
    subscription_id: Option<i64>,
    folder: Option<&str>,
) -> Result<RagSearchResult, String> {
    let clean_query = query.trim();
    if clean_query.is_empty() {
        return Ok(RagSearchResult {
            query: String::new(),
            hits: Vec::new(),
            vector_candidates: 0,
            bm25_candidates: 0,
        });
    }

    // 1. Dense Vector Search
    let mut vec_sql = String::from(
        "SELECT c.id, c.embedding
         FROM entry_chunks c
         JOIN entries e ON e.id = c.entry_id
         JOIN subscriptions s ON s.id = e.subscription_id
         WHERE 1=1",
    );
    let mut filter_params: Vec<Value> = Vec::new();
    if let Some(sub_id) = subscription_id {
        vec_sql.push_str(" AND e.subscription_id = ?");
        filter_params.push(sub_id.into());
    }
    if let Some(f) = folder.map(str::trim).filter(|f| !f.is_empty()) {
        vec_sql.push_str(" AND lower(s.folder) = lower(?)");
        filter_params.push(f.to_owned().into());
    }

    let mut vec_stmt = connection.prepare(&vec_sql).map_err(sql_error)?;
    let mut vector_scored: Vec<(i64, f32)> = Vec::new();
    let vec_rows = vec_stmt
        .query_map(rusqlite::params_from_iter(filter_params.iter()), |row| {
            let chunk_id: i64 = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((chunk_id, blob))
        })
        .map_err(sql_error)?;

    for item in vec_rows {
        let (chunk_id, blob) = item.map_err(sql_error)?;
        let emb = decode_f32_vec(&blob);
        let sim = cosine_similarity(query_vec, &emb);
        vector_scored.push((chunk_id, sim));
    }
    vector_scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    vector_scored.truncate(CANDIDATE_POOL_SIZE);

    hybrid_search_fuse_and_fetch(
        connection,
        clean_query,
        vector_scored,
        top_k,
        subscription_id,
        folder,
    )
}

/// Pure Reciprocal Rank Fusion (RRF, Cormack et al. 2009) across two ranked ID lists.
/// Returns `(id, rrf_score, vector_score, vector_rank, bm25_rank)` sorted descending by `rrf_score`.
pub fn fuse_rrf_rankings(
    vector_scored: &[(i64, f32)],
    bm25_ids: &[i64],
    k: f64,
) -> Vec<(i64, f64, Option<f32>, Option<usize>, Option<usize>)> {
    struct Acc {
        rrf_score: f64,
        vector_score: Option<f32>,
        vector_rank: Option<usize>,
        bm25_rank: Option<usize>,
    }

    let mut fused: HashMap<i64, Acc> = HashMap::new();
    for (rank0, (chunk_id, sim)) in vector_scored.iter().enumerate() {
        let rank = rank0 + 1;
        let entry = fused.entry(*chunk_id).or_insert(Acc {
            rrf_score: 0.0,
            vector_score: None,
            vector_rank: None,
            bm25_rank: None,
        });
        entry.rrf_score += 1.0 / (k + rank as f64);
        entry.vector_score = Some(*sim);
        entry.vector_rank = Some(rank);
    }
    for (rank0, chunk_id) in bm25_ids.iter().enumerate() {
        let rank = rank0 + 1;
        let entry = fused.entry(*chunk_id).or_insert(Acc {
            rrf_score: 0.0,
            vector_score: None,
            vector_rank: None,
            bm25_rank: None,
        });
        entry.rrf_score += 1.0 / (k + rank as f64);
        entry.bm25_rank = Some(rank);
    }

    let mut out: Vec<(i64, f64, Option<f32>, Option<usize>, Option<usize>)> = fused
        .into_iter()
        .map(|(id, a)| (id, a.rrf_score, a.vector_score, a.vector_rank, a.bm25_rank))
        .collect();
    out.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    out
}

/// General N-way Reciprocal Rank Fusion helper for multi-query or multi-source fan-out.
#[allow(dead_code)]
pub fn fuse_multi_rrf(lists: &[Vec<i64>], k: f64) -> Vec<(i64, f64)> {
    let mut scores: HashMap<i64, f64> = HashMap::new();
    for list in lists {
        for (rank0, id) in list.iter().enumerate() {
            *scores.entry(*id).or_insert(0.0) += 1.0 / (k + (rank0 + 1) as f64);
        }
    }
    let mut out: Vec<(i64, f64)> = scores.into_iter().collect();
    out.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    out
}

fn hybrid_search_fuse_and_fetch(
    connection: &Connection,
    clean_query: &str,
    vector_scored: Vec<(i64, f32)>,
    top_k: usize,
    subscription_id: Option<i64>,
    folder: Option<&str>,
) -> Result<RagSearchResult, String> {
    // 2. Sparse BM25 Search (FTS5 bm25 + short-query fallback)
    let mut bm25_ids: Vec<i64> = Vec::new();
    let tokens = tokenize_query_for_bm25(clean_query);
    if !tokens.is_empty() {
        let long_tokens: Vec<&str> = tokens
            .iter()
            .map(String::as_str)
            .filter(|t| t.chars().count() >= 3)
            .collect();

        if !long_tokens.is_empty() {
            let fts_expr = long_tokens
                .iter()
                .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" OR ");
            let mut bm25_sql = String::from(
                "SELECT f.rowid
                 FROM entry_chunks_fts f
                 JOIN entry_chunks c ON c.id = f.rowid
                 JOIN entries e ON e.id = c.entry_id
                 JOIN subscriptions s ON s.id = e.subscription_id
                 WHERE entry_chunks_fts MATCH ?",
            );
            let mut bm25_params: Vec<Value> = vec![fts_expr.into()];
            if let Some(sub_id) = subscription_id {
                bm25_sql.push_str(" AND e.subscription_id = ?");
                bm25_params.push(sub_id.into());
            }
            if let Some(f) = folder.map(str::trim).filter(|f| !f.is_empty()) {
                bm25_sql.push_str(" AND lower(s.folder) = lower(?)");
                bm25_params.push(f.to_owned().into());
            }
            bm25_sql.push_str(" ORDER BY bm25(entry_chunks_fts) ASC LIMIT ?");
            bm25_params.push((CANDIDATE_POOL_SIZE as i64).into());

            let mut stmt = connection.prepare(&bm25_sql).map_err(sql_error)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(bm25_params.iter()), |r| r.get::<_, i64>(0))
                .map_err(sql_error)?;
            for row in rows {
                bm25_ids.push(row.map_err(sql_error)?);
            }
        }

        // Fallback for short terms (<3 chars, e.g. "AI", "Go", "Rust" or short Chinese words)
        if bm25_ids.len() < CANDIDATE_POOL_SIZE {
            let short_or_all: Vec<&str> = tokens.iter().map(String::as_str).take(4).collect();
            let mut like_sql = String::from(
                "SELECT c.id
                 FROM entry_chunks c
                 JOIN entries e ON e.id = c.entry_id
                 JOIN subscriptions s ON s.id = e.subscription_id
                 WHERE (",
            );
            let mut like_params: Vec<Value> = Vec::new();
            for (idx, tok) in short_or_all.iter().enumerate() {
                if idx > 0 {
                    like_sql.push_str(" OR ");
                }
                like_sql.push_str("instr(lower(c.content), lower(?)) > 0");
                like_params.push((*tok).to_owned().into());
            }
            like_sql.push(')');
            if let Some(sub_id) = subscription_id {
                like_sql.push_str(" AND e.subscription_id = ?");
                like_params.push(sub_id.into());
            }
            if let Some(f) = folder.map(str::trim).filter(|f| !f.is_empty()) {
                like_sql.push_str(" AND lower(s.folder) = lower(?)");
                like_params.push(f.to_owned().into());
            }
            like_sql.push_str(" ORDER BY e.published_at DESC LIMIT ?");
            like_params.push((CANDIDATE_POOL_SIZE as i64).into());

            let mut stmt = connection.prepare(&like_sql).map_err(sql_error)?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(like_params.iter()), |r| r.get::<_, i64>(0))
                .map_err(sql_error)?;
            for row in rows {
                let id = row.map_err(sql_error)?;
                if !bm25_ids.contains(&id) {
                    bm25_ids.push(id);
                }
                if bm25_ids.len() >= CANDIDATE_POOL_SIZE {
                    break;
                }
            }
        }
    }

    // 3. Reciprocal Rank Fusion (RRF)
    let ranked_chunks = fuse_rrf_rankings(&vector_scored, &bm25_ids, RRF_K);

    // 4. Parent-Child Retrieval with recency & entity-grounding rerank
    let mut hits = Vec::new();
    let mut seen_parents = std::collections::HashSet::new();
    let max_hits = top_k.clamp(1, 30);
    let rerank_pool = (max_hits * 3).clamp(15, 60);
    let now_ts = chrono::Utc::now().timestamp();
    let entity_terms = extract_entity_terms(clean_query);

    for (chunk_id, rrf_score, vector_score, vector_rank, bm25_rank) in ranked_chunks {
        if hits.len() >= rerank_pool {
            break;
        }
        let Some(meta) = load_chunk_meta(connection, chunk_id)? else {
            continue;
        };
        if !seen_parents.insert(meta.parent_id) {
            continue;
        }
        let reranked_score = compute_rerank_score(
            rrf_score,
            meta.published_at,
            now_ts,
            &meta.title,
            &meta.parent_content,
            &entity_terms,
        );
        hits.push(RagSearchHit {
            entry_id: meta.entry_id,
            subscription_id: meta.subscription_id,
            source_title: meta.source_title,
            title: meta.title,
            url: meta.url,
            published_at: meta.published_at,
            parent_id: meta.parent_id,
            parent_content: meta.parent_content,
            matched_chunk: meta.chunk_content,
            rrf_score: reranked_score,
            vector_score,
            vector_rank,
            bm25_rank,
        });
    }

    hits.sort_by(|a, b| {
        b.rrf_score
            .partial_cmp(&a.rrf_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.published_at.cmp(&a.published_at))
    });
    hits.truncate(max_hits);

    Ok(RagSearchResult {
        query: clean_query.to_owned(),
        hits,
        vector_candidates: vector_scored.len(),
        bm25_candidates: bm25_ids.len(),
    })
}

/// Extract meaningful query terms (>= 2 chars, excluding common stop words)
/// used for entity-grounding checks during reranking.
fn extract_entity_terms(query: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "最近", "什么", "怎么", "如何", "关于", "请问", "一下", "有没有", "哪些", "为什么",
        "可以", "大家", "评价", "总结", "看看", "帮我", "what", "how", "why", "about",
        "the", "for", "and", "with", "from", "this", "that", "recent", "latest",
    ];
    tokenize_query_for_bm25(query)
        .into_iter()
        .map(|t| t.to_lowercase())
        .filter(|t| t.chars().count() >= 2 && !STOP_WORDS.contains(&t.as_str()))
        .collect()
}

/// Combine RRF score with recency decay and entity-miss penalty (inspired by last30days).
fn compute_rerank_score(
    base_rrf: f64,
    published_at: i64,
    now_ts: i64,
    title: &str,
    parent_content: &str,
    entity_terms: &[String],
) -> f64 {
    let mut score = base_rrf;
    if published_at > 0 && now_ts >= published_at {
        let age_days = ((now_ts - published_at) as f64) / 86_400.0;
        let mut recency = 1.0 / (1.0 + (age_days / 14.0).sqrt());
        if age_days <= 7.0 {
            recency = (recency * 1.15).min(1.0);
        }
        score *= 0.80 + 0.35 * recency;
    }
    if !entity_terms.is_empty() {
        let title_lower = title.to_lowercase();
        let body_lower = parent_content.to_lowercase();
        let title_hit = entity_terms.iter().any(|t| title_lower.contains(t));
        let body_hit = title_hit || entity_terms.iter().any(|t| body_lower.contains(t));
        if !body_hit {
            score *= 0.65;
        } else if title_hit {
            score *= 1.10;
        }
    }
    score
}

fn load_chunk_meta(connection: &Connection, chunk_id: i64) -> Result<Option<ChunkRowMeta>, String> {
    let mut stmt = connection
        .prepare(
            "SELECT e.id, e.subscription_id, s.title, e.title, e.url, e.published_at,
                    p.id, p.content, c.content
             FROM entry_chunks c
             JOIN entry_parents p ON p.id = c.parent_id
             JOIN entries e ON e.id = c.entry_id
             JOIN subscriptions s ON s.id = e.subscription_id
             WHERE c.id = ?",
        )
        .map_err(sql_error)?;

    let mut rows = stmt
        .query_map([chunk_id], |row| {
            Ok(ChunkRowMeta {
                entry_id: row.get(0)?,
                subscription_id: row.get(1)?,
                source_title: row.get(2)?,
                title: row.get(3)?,
                url: row.get(4)?,
                published_at: row.get(5)?,
                parent_id: row.get(6)?,
                parent_content: row.get(7)?,
                chunk_content: row.get(8)?,
            })
        })
        .map_err(sql_error)?;

    match rows.next() {
        Some(res) => res.map(Some).map_err(sql_error),
        None => Ok(None),
    }
}

fn tokenize_query_for_bm25(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for part in query.split(|c: char| c.is_whitespace() || matches!(c, '，' | '。' | '？' | '！' | ',' | '.' | '?' | '!' | '：' | ':' | '、')) {
        let t = part.trim();
        if !t.is_empty() && !tokens.iter().any(|x| x == t) {
            tokens.push(t.to_owned());
        }
    }
    if tokens.is_empty() && !query.trim().is_empty() {
        tokens.push(query.trim().to_owned());
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{insert_source, store_entries, Database};
    use crate::feeds::FeedEntry;

    #[test]
    fn parent_child_chunking_respects_overlap_and_bounds() {
        let para1 = "第一段关于 Rust 异步运行时的深度解析。".repeat(25);
        let para2 = "第二段介绍 SQLite FTS5 trigram 分词与 BM25 混合检索原理。".repeat(25);
        let body = format!("{para1}\n\n{para2}");
        let parents = build_parent_child_chunks("Rust 与 RAG 实践", "技术周刊", &body);
        assert!(parents.len() >= 2);
        for p in &parents {
            assert!(p.content.contains("Rust 与 RAG 实践"));
            assert!(!p.children.is_empty());
            for c in &p.children {
                assert!(c.starts_with("《Rust 与 RAG 实践》："));
            }
        }
    }

    #[test]
    fn embedding_blob_roundtrip_and_cosine() {
        let v1 = vec![0.6f32, 0.8, 0.0];
        let v2 = vec![0.6f32, 0.8, 0.0];
        let v3 = vec![0.0f32, 0.0, 1.0];
        let blob = encode_f32_vec(&v1);
        let decoded = decode_f32_vec(&blob);
        assert_eq!(v1, decoded);
        assert!((cosine_similarity(&v1, &v2) - 1.0).abs() < 1e-5);
        assert!(cosine_similarity(&v1, &v3).abs() < 1e-5);
    }

    #[test]
    fn hybrid_search_rrf_fuses_vector_and_bm25_and_returns_parent() {
        let unique = format!(
            "mudu_rag_test_{}_{}.db",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let db_path = std::env::temp_dir().join(unique);
        let _db = Database::open(&db_path).unwrap();
        let mut conn = Connection::open(&db_path).unwrap();

        let (sub_id, _) = insert_source(
            &conn,
            "AI 前沿",
            "https://example.org/ai.xml",
            "rss",
            "AI",
            false,
            false,
            None,
        )
        .unwrap();

        let e1 = FeedEntry {
            external_id: "1".into(),
            title: "混合检索与 RRF 融合算法".into(),
            url: "https://example.org/1".into(),
            author: "Alice".into(),
            summary: "结合 BM25 和稠密向量".into(),
            content_html: "<p>在检索增强生成中，BM25 擅长精确匹配专有名词，而 BGE 向量擅长语义理解，两者通过 RRF 融合效果显著。</p>".into(),
            cover_url: None,
            kind: "article".into(),
            published_at: 1000,
            bvid: None,
            media_url: None,
            media_mime: None,
            source_rank: None,
        };
        let e2 = FeedEntry {
            external_id: "2".into(),
            title: "周末咖啡冲煮指南".into(),
            url: "https://example.org/2".into(),
            author: "Bob".into(),
            summary: "手冲水温控制".into(),
            content_html: "<p>使用 92 度热水与中浅烘焙咖啡豆可以获得更明亮的酸质。</p>".into(),
            cover_url: None,
            kind: "article".into(),
            published_at: 900,
            bvid: None,
            media_url: None,
            media_mime: None,
            source_rank: None,
        };
        store_entries(&mut conn, sub_id, "AI 前沿", None, &[e1, e2], None, None).unwrap();

        let pending = list_pending_entries(&conn, 10).unwrap();
        assert_eq!(pending.len(), 2);

        for entry in pending {
            let body = html_to_clean_text(&entry.content_html, &entry.summary);
            let parents = build_parent_child_chunks(&entry.title, &entry.source_title, &body);
            let mut embs = Vec::new();
            for p in &parents {
                for _ in &p.children {
                    let mut v = vec![0.0f32; BGE_DIM];
                    if entry.title.contains("混合检索") {
                        v[0] = 0.9;
                        v[1] = 0.43589;
                    } else {
                        v[2] = 1.0;
                    }
                    embs.push(v);
                }
            }
            save_entry_chunks(&mut conn, entry.id, &entry.content_hash, &parents, &embs).unwrap();
        }

        let mut query_vec = vec![0.0f32; BGE_DIM];
        query_vec[0] = 1.0;
        let res = hybrid_search_with_vector(&conn, "BM25 RRF", &query_vec, 5, None, None).unwrap();
        assert!(!res.hits.is_empty());
        assert_eq!(res.hits[0].title, "混合检索与 RRF 融合算法");
        assert!(res.hits[0].vector_rank.is_some());
        assert!(res.hits[0].bm25_rank.is_some());
        assert!(res.hits[0].parent_content.contains("BGE 向量擅长语义理解"));
    }

    #[test]
    fn rerank_score_boosts_recent_and_penalizes_entity_miss() {
        let now = 1_760_000_000i64;
        let recent_ts = now - 2 * 86_400;
        let stale_ts = now - 180 * 86_400;
        let terms = extract_entity_terms("最近 DeepSeek 有什么进展");
        assert_eq!(terms, vec!["deepseek".to_string()]);

        let recent_hit = compute_rerank_score(
            0.03,
            recent_ts,
            now,
            "DeepSeek R2 技术解析",
            "本文分析 DeepSeek 架构",
            &terms,
        );
        let stale_hit = compute_rerank_score(
            0.03,
            stale_ts,
            now,
            "DeepSeek R1 技术解析",
            "本文分析 DeepSeek 架构",
            &terms,
        );
        let miss_hit = compute_rerank_score(
            0.03,
            recent_ts,
            now,
            "其他模型进展",
            "完全没有提到目标实体",
            &terms,
        );
        assert!(recent_hit > stale_hit);
        assert!(stale_hit > miss_hit);
    }

    #[test]
    fn fuse_rrf_rankings_rewards_overlap_and_breaks_ties_deterministically() {
        let vec_ranks = vec![(10, 0.9), (20, 0.8), (30, 0.7)];
        let bm25_ranks = vec![20, 40, 10];
        let fused = fuse_rrf_rankings(&vec_ranks, &bm25_ranks, 60.0);
        assert_eq!(fused[0].0, 20);
        assert_eq!(fused[0].3, Some(2));
        assert_eq!(fused[0].4, Some(1));
        assert_eq!(fused[1].0, 10);
        assert!(fused[0].1 > fused[1].1);

        let multi = fuse_multi_rrf(&[vec![1, 2, 3], vec![2, 3, 4], vec![2, 5]], 60.0);
        assert_eq!(multi[0].0, 2);
    }
}
