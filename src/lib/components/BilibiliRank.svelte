<script>
  import { onMount, onDestroy } from "svelte";
  import { RefreshCw, ArrowUpRight, Search, Video } from "lucide-svelte";
  import { command, errorMessage } from "../api.js";

  let { desktop = false, onnotify } = $props();
  let period = $state(1);
  let rows = $state([]);
  let fetchedAt = $state(0);
  let loading = $state(false);
  let error = $state("");
  let search = $state("");
  let failedAvatars = $state([]);
  let version = 0;
  const cache = new Map();
  const number = new Intl.NumberFormat("zh-CN");
  let visible = $derived(rows.map((item, index) => ({ ...item, rank: index + 1 }))
    .filter(item => `${item.name || ""} ${item.mid}`.toLowerCase().includes(search.trim().toLowerCase())));

  async function load(next = period) {
    period = next;
    const request = ++version;
    const previous = cache.get(next);
    rows = previous?.items || [];
    fetchedAt = previous?.fetchedAt || 0;
    error = "";
    if (!desktop) return;
    loading = true;
    try {
      const result = await command("get_bilibili_rank", { period: next });
      if (request !== version) return;
      if (result.period !== next || !Array.isArray(result.items)) throw new Error("榜单数据不匹配，请重试");
      cache.set(next, result);
      rows = result.items;
      failedAvatars = [];
      fetchedAt = result.fetchedAt;
    } catch (cause) {
      if (request === version) error = errorMessage(cause);
    } finally {
      if (request === version) loading = false;
    }
  }

  function percentage(item) {
    const base = item.fans - item.delta;
    return base > 0 ? `+${(item.delta / base * 100).toFixed(2)}%` : "—";
  }

  async function openProfile(mid) {
    try { await command("open_external", { url: `https://space.bilibili.com/${mid}` }); }
    catch (cause) { onnotify?.(errorMessage(cause)); }
  }

  onMount(() => { load(); });
  onDestroy(() => { version++; });
</script>

<section class="rank-page" aria-label="B站涨粉榜" aria-busy={loading}>
  <header>
    <div><p class="eyebrow">发现正在被关注的创作者</p><h1><Video size={24} />B站涨粉榜</h1></div>
    <button class="action-icon" title="刷新榜单" aria-label="刷新榜单" disabled={!desktop || loading} onclick={() => load()}><RefreshCw size={17} class={loading ? "spin" : ""} /></button>
  </header>
  <div class="toolbar">
    <div class="periods" role="group" aria-label="涨粉统计周期">
      <button aria-pressed={period === 1} class:chosen={period === 1} onclick={() => load(1)}>日涨粉榜</button>
      <button aria-pressed={period === 7} class:chosen={period === 7} onclick={() => load(7)}>周涨粉榜</button>
    </div>
    <label class="search"><Search size={14} /><input aria-label="搜索 UP 主或 UID" placeholder="搜索 UP 主或 UID" bind:value={search} /></label>
  </div>
  <div class="meta"><span>ZeroRoku 收录账号 · 近 {period} 日涨粉 · 前 {rows.length || 50} 名</span>
    {#if fetchedAt}<span>获取于 {new Date(fetchedAt * 1000).toLocaleString("zh-CN", { hour12: false })}</span>{/if}
  </div>
  {#if !desktop}<p class="notice">请在桌面应用中查看实时涨粉榜。</p>{/if}
  {#if error}<div class="notice error" role="alert"><span>{error}{rows.length ? "，下方保留上次获取的榜单。" : ""}</span><button onclick={() => load()}>重试</button></div>{/if}
  {#if loading && !rows.length}<p class="notice" role="status">正在获取{period === 1 ? "日" : "周"}涨粉榜…</p>
  {:else if visible.length}
    <div class="table-wrap"><table>
      <thead><tr><th class="position">排名</th><th>UP 主</th><th class="numeric">当前粉丝</th><th class="numeric">近 {period} 日涨粉</th><th class="numeric">涨粉率</th><th><span class="sr-only">主页</span></th></tr></thead>
      <tbody>{#each visible as item (item.mid)}<tr>
        <td class="position"><span class:top={item.rank <= 3}>{String(item.rank).padStart(2, "0")}</span></td>
        <td><button class="creator" onclick={() => openProfile(item.mid)} disabled={!desktop}>
          <span class="avatar" aria-hidden="true">
            {#if item.face && !failedAvatars.includes(item.face)}
              <img src={item.face} alt="" width="40" height="40" loading="lazy" referrerpolicy="no-referrer" onerror={() => { failedAvatars = [...failedAvatars, item.face]; }} />
            {:else}<span>{Array.from(item.name || "UP")[0]}</span>{/if}
          </span>
          <span class="creator-copy"><strong>{item.name || `UP ${item.mid}`}</strong><small>UID {item.mid}</small></span>
        </button></td>
        <td class="numeric">{number.format(item.fans)}</td><td class="numeric growth">+{number.format(item.delta)}</td><td class="numeric">{percentage(item)}</td>
        <td><button class="profile" aria-label={`打开 ${item.name || item.mid} 的B站主页`} onclick={() => openProfile(item.mid)} disabled={!desktop}><ArrowUpRight size={17} /></button></td>
      </tr>{/each}</tbody>
    </table></div>
  {:else if desktop && !error}<p class="notice">{search ? "没有找到匹配的 UP 主，试试昵称或 UID。" : "暂无涨粉数据。"}</p>{/if}
  <footer>数据来自 ZeroRoku（06 数据观测站），覆盖其收录账号，可能有采集延迟。刷新间隔最短 1 分钟。</footer>
</section>

<style>
  .rank-page{min-width:0;min-height:0;overflow:auto;padding:36px 40px 24px;background:var(--background)}
  header{display:flex;align-items:center;justify-content:space-between;gap:20px;margin-bottom:28px}.eyebrow{font-size:11px;color:var(--muted-foreground);margin:0 0 9px}h1{display:flex;align-items:center;gap:12px;font-size:25px;letter-spacing:-.5px;margin:0;font-weight:600}
  .toolbar{display:flex;gap:18px;justify-content:space-between;align-items:center;margin-bottom:17px}.periods{display:flex;gap:4px;padding:4px;background:var(--muted);border-radius:9px}.periods button{padding:8px 18px;border-radius:6px;color:var(--muted-foreground)}.periods button.chosen{background:var(--card);color:var(--foreground);box-shadow:0 1px 3px #0001;font-weight:600}.search{display:flex;align-items:center;gap:9px;border:1px solid var(--border);padding:8px 12px;border-radius:8px;color:var(--muted-foreground)}input{border:0;background:transparent;outline:none;color:var(--foreground);width:190px;font-size:12px}.meta{display:flex;justify-content:space-between;gap:12px;font-size:11px;color:var(--muted-foreground);margin-bottom:18px;flex-wrap:wrap}.table-wrap{border:1px solid var(--border);border-radius:11px;overflow:auto}table{width:100%;border-collapse:collapse;text-align:left;white-space:nowrap;font-size:13px}th{background:var(--hub-soft);font-size:11px;font-weight:500;color:var(--muted-foreground);padding:13px 16px}td{padding:13px 16px;border-top:1px solid var(--border);font-variant-numeric:tabular-nums}tr:hover td{background:var(--hub-soft)}.position{width:65px;text-align:center;color:var(--muted-foreground)}.position span{display:inline-grid;place-items:center;width:27px;height:27px}.position .top{background:var(--hub-tint);color:var(--hub-accent);border-radius:7px;font-weight:700}.numeric{text-align:right}.growth{color:var(--hub-accent);font-weight:600}.creator{text-align:left;display:flex;flex-direction:column;gap:5px;padding:0;white-space:normal;min-width:130px}strong{font-size:13px;font-weight:500}small{font-size:10px;color:var(--muted-foreground)}.profile{padding:6px;color:var(--muted-foreground)}.notice{padding:26px;border:1px solid var(--border);border-radius:10px;color:var(--muted-foreground)}.error{display:flex;align-items:center;justify-content:space-between;gap:16px;color:var(--destructive);padding:15px;margin-bottom:16px}.error button{text-decoration:underline;white-space:nowrap}footer{margin-top:18px;color:var(--muted-foreground);font-size:10px;line-height:1.8}.sr-only{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0,0,0,0)}
  @media(max-width:1000px){.rank-page{padding:28px 22px}.toolbar{align-items:stretch;flex-wrap:wrap}.search{flex:1}input{width:100%}td,th{padding:12px 10px}}
  .creator{flex-direction:row;align-items:center;gap:11px}.creator-copy{display:flex;flex-direction:column;gap:5px;text-align:left}.avatar{width:40px;height:40px;flex-shrink:0;border-radius:50%;overflow:hidden;display:grid;place-items:center;background:var(--hub-tint);color:var(--hub-accent);font-weight:600;font-size:16px}.avatar img{display:block;width:100%;height:100%;object-fit:cover}
</style>
