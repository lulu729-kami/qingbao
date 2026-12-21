<script>
  import {
    BookOpen,
    Clock3,
    ExternalLink,
    Headphones,
    Star,
    Video,
  } from "lucide-svelte";
  import Badge from "./ui/Badge.svelte";
  import BilingualTitle from "./BilingualTitle.svelte";
  import { formatTime } from "../format.js";

  let { entry, rank = 0, selected = false, onselect } = $props();
</script>

<button
  type="button"
  class="entry"
  class:selected
  class:read={entry.read}
  aria-current={selected ? "true" : undefined}
  onclick={() => onselect?.(entry)}
>
  <div class="meta">
    <span class="source">{entry.sourceTitle}</span>
    {#if formatTime(entry.publishedAt)}<time>{formatTime(entry.publishedAt)}</time>{/if}
  </div>
  <div class="title-row">
    {#if entry.linkOnly || entry.sourceRank != null}<span class="rank">{entry.sourceRank == null ? rank : entry.sourceRank + 1}</span>{/if}
    {#if !entry.read}<span class="dot"></span>{/if}
    <h3><BilingualTitle text={entry.title} /></h3>
  </div>
  {#if entry.coverUrl && !entry.linkOnly}
    <img
      class="cover"
      src={entry.coverUrl}
      alt=""
      loading="lazy"
      referrerpolicy="no-referrer"
    />
  {/if}
  {#if entry.summary}<p class="summary">{entry.summary}</p>{/if}
  <div class="footer">
    {#if entry.linkOnly}
      <Badge variant="outline"><ExternalLink size={11} /> 网页</Badge>
    {:else if entry.kind === "video"}
      <Badge variant="outline"><Video size={11} /> 视频</Badge>
    {:else if entry.kind === "audio"}
      <Badge variant="outline"><Headphones size={11} /> 音频</Badge>
    {:else}
      <Badge variant="outline"><BookOpen size={11} /> 文章</Badge>
    {/if}
    <span class="marks">
      {#if entry.linkOnly}<ExternalLink size={12} />{/if}
      {#if entry.starred}<Star size={12} fill="currentColor" />{/if}
      {#if entry.later}<Clock3 size={12} />{/if}
    </span>
  </div>
</button>

<style>
  .entry {
    display: block;
    width: 100%;
    padding: 16px 20px 14px;
    border-bottom: 1px solid var(--border);
    border-left: 2px solid transparent;
    text-align: left;
    transition:
      background-color 0.14s,
      border-left-color 0.14s;
  }
  .entry:not(.selected):hover {
    background: color-mix(in srgb, var(--accent) 45%, var(--background));
  }
  .entry.selected {
    background: var(--accent);
    border-left-color: var(--primary);
  }
  .entry:focus-visible {
    outline-offset: -2px;
  }
  .meta {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 8px;
    font-size: 10px;
    color: var(--muted-foreground);
  }
  .meta .source {
    overflow: hidden;
    max-width: 65%;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta time {
    white-space: nowrap;
  }
  .title-row {
    display: flex;
    align-items: flex-start;
    position: relative;
  }
  .title-row h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    line-height: 1.65;
    letter-spacing: 0.15px;
    color: var(--foreground);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .entry.read .title-row h3 {
    color: var(--muted-foreground);
    font-weight: 500;
  }
  .entry.selected .title-row h3 {
    color: var(--foreground);
    font-weight: 600;
  }
  .dot {
    position: absolute;
    left: -10px;
    top: 9px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--primary);
  }
  .rank {
    flex: none;
    min-width: 21px;
    margin-right: 9px;
    padding-top: 2px;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.6;
    text-align: right;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
  .entry:not(.read) .rank {
    color: var(--primary);
  }
  .cover {
    width: 100%;
    aspect-ratio: 1.9;
    object-fit: cover;
    margin-top: 10px;
    border-radius: var(--radius-sm);
    background: var(--muted);
  }
  .summary {
    margin: 7px 0 0;
    font-size: 11px;
    line-height: 1.75;
    color: var(--muted-foreground);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 11px;
  }
  .marks {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted-foreground);
  }
</style>
