<script>
  import { Bookmark, ExternalLink, Globe, Plus, Star, Trash2 } from "lucide-svelte";
  import BilingualTitle from "./BilingualTitle.svelte";
  import { normalizeBookmarkUrl } from "../bookmarks.js";
  import { readableDate } from "../format.js";

  function cleanBookmarkTitle(raw) {
    return String(raw || "").replace(/^Paper page\s*-\s*/i, "").trim();
  }
  function cleanBookmarkSummary(raw) {
    const s = String(raw || "").trim();
    if (/^Join the discussion on this paper page$/i.test(s)) return "";
    return s;
  }

  let {
    bookmarks = [],
    starredArticles = [],
    selectedEntryId = null,
    selectedUrl = "",
    onopenbookmark,
    onopenarticle,
    onaddbookmark,
    onremovebookmark,
    onunstararticle,
  } = $props();

  let addTitle = $state("");
  let addUrl = $state("");

  function submitAdd(event) {
    event.preventDefault();
    const url = normalizeBookmarkUrl(addUrl);
    if (!url) return;
    onaddbookmark?.({ title: addTitle.trim(), url });
    addTitle = "";
    addUrl = "";
  }
</script>

<section class="starred-page" aria-label="我的收藏">
  <header class="starred-header">
    <div class="starred-title-wrap">
      <Star size={18} fill="currentColor" class="starred-title-icon" />
      <div>
        <h2>我的收藏</h2>
        <p>网页收藏（{bookmarks.length}） · 订阅文章收藏（{starredArticles.length}）</p>
      </div>
    </div>
    <form class="starred-add-form" onsubmit={submitAdd}>
      <input
        type="text"
        class="starred-input title"
        placeholder="名称（可选）"
        bind:value={addTitle}
      />
      <input
        type="text"
        class="starred-input url"
        placeholder="添加收藏网址 https://..."
        bind:value={addUrl}
      />
      <button type="submit" class="starred-add-btn" disabled={!addUrl.trim()}>
        <Plus size={14} />
        <span>添加</span>
      </button>
    </form>
  </header>

  <div class="starred-scroll">
    <div class="starred-section">
      <div class="starred-sec-head">
        <Bookmark size={14} />
        <span>网页收藏</span>
        <small>{bookmarks.length}</small>
      </div>
      {#if bookmarks.length === 0}
        <div class="starred-empty">暂无网页收藏，在 HF Papers / LINUX DO 点击 ★ 或在上方输入网址添加</div>
      {:else}
        <div class="starred-grid">
          {#each bookmarks as bm (bm.id)}
            <div
              class="starred-card"
              class:active={selectedUrl && normalizeBookmarkUrl(selectedUrl) === normalizeBookmarkUrl(bm.url)}
            >
              <button
                type="button"
                class="starred-card-main"
                onclick={() => onopenbookmark?.(bm)}
              >
                {#if bm.videoUrl}
                  <div class="starred-thumb-large">
                    <video src={bm.videoUrl} poster={bm.imageUrl || undefined} muted loop playsinline autoplay preload="metadata"></video>
                    <span class="starred-video-badge">VIDEO</span>
                  </div>
                {:else if bm.imageUrl}
                  <div class="starred-thumb-large">
                    <img src={bm.imageUrl} alt="" loading="lazy" />
                  </div>
                {/if}
                <div class="starred-card-info">
                  <div class="starred-card-top">
                    <Globe size={13} />
                    <div class="starred-card-title">
                      <BilingualTitle text={cleanBookmarkTitle(bm.title)} />
                    </div>
                  </div>
                  {#if cleanBookmarkSummary(bm.summary)}
                    <div class="starred-card-desc">
                      <BilingualTitle text={cleanBookmarkSummary(bm.summary)} />
                    </div>
                  {/if}
                  <span class="starred-card-sub">{bm.url}</span>
                </div>
              </button>
              <button
                type="button"
                class="starred-del-btn"
                title="移除网页收藏"
                aria-label="移除网页收藏"
                onclick={() => onremovebookmark?.(bm.id)}
              >
                <Trash2 size={14} />
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>

    <div class="starred-section">
      <div class="starred-sec-head">
        <Star size={14} />
        <span>订阅文章收藏</span>
        <small>{starredArticles.length}</small>
      </div>
      {#if starredArticles.length === 0}
        <div class="starred-empty">暂无收藏文章，阅读任意订阅文章或外链网页时点击 ★ 即可收藏</div>
      {:else}
        <div class="starred-list">
          {#each starredArticles as art (art.id)}
            <div class="starred-card" class:active={selectedEntryId === art.id}>
              <button
                type="button"
                class="starred-card-main"
                onclick={() => onopenarticle?.(art)}
              >
                {#if art.coverUrl}
                  <div class="starred-thumb-large">
                    <img src={art.coverUrl} alt="" loading="lazy" />
                  </div>
                {/if}
                <div class="starred-card-top">
                  {#if art.linkOnly}<ExternalLink size={13} />{/if}
                  <div class="starred-card-title">
                    <BilingualTitle text={art.title} />
                  </div>
                </div>
                <span class="starred-card-sub">
                  {art.sourceTitle || "订阅"} · {readableDate(art.publishedAt)}
                </span>
              </button>
              <button
                type="button"
                class="starred-del-btn"
                title="取消文章收藏"
                aria-label="取消文章收藏"
                onclick={() => onunstararticle?.(art.id)}
              >
                <Trash2 size={14} />
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .starred-page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    padding: 18px 22px;
    gap: 16px;
    overflow: hidden;
  }
  .starred-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }
  .starred-title-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .starred-title-wrap :global(.starred-title-icon) {
    color: #f59e0b;
    flex-shrink: 0;
  }
  .starred-title-wrap h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    color: var(--foreground);
  }
  .starred-title-wrap p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .starred-add-form {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .starred-input {
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--card);
    color: var(--foreground);
    font-size: 12.5px;
  }
  .starred-input.title {
    width: 120px;
  }
  .starred-input.url {
    width: 220px;
  }
  .starred-add-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 30px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--card);
    color: var(--foreground);
    font-size: 12.5px;
    cursor: pointer;
  }
  .starred-add-btn:hover:not(:disabled) {
    border-color: var(--foreground);
  }
  .starred-add-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .starred-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .starred-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .starred-sec-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--foreground);
  }
  .starred-sec-head small {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--muted);
    color: var(--muted-foreground);
    font-weight: 400;
  }
  .starred-grid,
  .starred-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .starred-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--card);
    transition: border-color 0.15s ease, background-color 0.15s ease;
  }
  .starred-card:hover {
    border-color: color-mix(in srgb, var(--foreground) 30%, var(--border));
  }
  .starred-card.active {
    border-color: var(--primary);
    background: var(--accent);
  }
  .starred-card-main {
    flex: 1;
    min-width: 0;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    color: var(--foreground);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .starred-thumb-large {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    max-height: 200px;
    border-radius: 8px;
    overflow: hidden;
    background: var(--muted);
    border: 1px solid var(--border);
    margin-bottom: 6px;
  }
  .starred-thumb-large img,
  .starred-thumb-large video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .starred-card-title {
    flex: 1;
    min-width: 0;
    font-size: 13.5px;
    line-height: 1.45;
  }
  .starred-video-badge {
    position: absolute;
    right: 4px;
    bottom: 4px;
    font-size: 9px;
    font-weight: 700;
    padding: 1px 4px;
    border-radius: 3px;
    background: rgba(0, 0, 0, 0.72);
    color: #fff;
  }
  .starred-card-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .starred-card-desc {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--muted-foreground);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .starred-card-top {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    min-width: 0;
  }
  .starred-card-top :global(svg) {
    flex-shrink: 0;
    margin-top: 3px;
  }
  .starred-card-sub {
    font-size: 12px;
    color: var(--muted-foreground);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .starred-del-btn {
    flex-shrink: 0;
    padding: 6px;
    border-radius: var(--radius-sm);
    background: none;
    border: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .starred-del-btn:hover {
    color: var(--destructive);
    background: color-mix(in srgb, var(--destructive) 12%, transparent);
  }
  .starred-empty {
    padding: 20px 14px;
    border-radius: var(--radius-md);
    border: 1px dashed var(--border);
    text-align: center;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
</style>
