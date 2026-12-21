function normalizeTitle(title) {
  return typeof title === 'string' ? title.replace(/\s+/g, ' ').trim().toLowerCase() : '';
}

function normalizeUrl(url) {
  if (typeof url !== 'string' || !url.trim()) return '';
  try {
    const parsed = new URL(url.trim());
    parsed.hash = '';
    return parsed.toString().replace(/\/+$/, '');
  } catch {
    return url.trim();
  }
}

/** Filter the complete loaded library, with stable ordering and cross-source deduplication. */
export function filterNews(entries, subscriptions, { topic = '', sourceId = null, days = 0, order = 'latest', now = Date.now(), dedupe = true } = {}) {
  const sources = new Map(subscriptions.map(source => [source.id, source]));
  const cutoff = days ? now / 1000 - days * 86400 : 0;
  const sorted = entries.filter(entry => (!topic || (sources.get(entry.subscriptionId)?.folder || '我的订阅') === topic)
    && (!sourceId || entry.subscriptionId === sourceId) && (!cutoff || entry.publishedAt >= cutoff))
    .sort((a, b) => order === 'oldest' ? a.publishedAt - b.publishedAt || a.id - b.id
      : order === 'source' ? a.sourceTitle.localeCompare(b.sourceTitle, 'zh-CN') || b.publishedAt - a.publishedAt || a.id - b.id
      : b.publishedAt - a.publishedAt || a.id - b.id);
  if (!dedupe) return sorted;
  const seenTitles = new Set();
  const seenUrls = new Set();
  return sorted.filter((entry) => {
    const titleKey = normalizeTitle(entry.title);
    const urlKey = normalizeUrl(entry.url);
    if ((titleKey && seenTitles.has(titleKey)) || (urlKey && seenUrls.has(urlKey))) {
      return false;
    }
    if (titleKey) seenTitles.add(titleKey);
    if (urlKey) seenUrls.add(urlKey);
    return true;
  });
}

export function groupNews(entries) {
  const groups = new Map();
  for (const entry of entries) {
    const date = entry.publishedAt ? new Date(entry.publishedAt * 1000) : null;
    const key = date ? `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}` : 'undated';
    if (!groups.has(key)) groups.set(key, {key, label: date ? date.toLocaleDateString('zh-CN', {year:'numeric',month:'long',day:'numeric'}) : '暂无发布日期', entries:[]});
    groups.get(key).entries.push(entry);
  }
  return [...groups.values()];
}
