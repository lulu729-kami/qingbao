/**
 * Lightweight multi-source topic clustering (inspired by last30days cluster.py).
 * Deduplicates near-identical headlines across RSS / HN / GitHub / NewsNow
 * and annotates surviving representative items with cross-source consensus labels.
 */

function normalizeTitle(raw) {
  return String(raw || "")
    .toLowerCase()
    .replace(/[\s\p{P}\p{S}]+/gu, " ")
    .trim();
}

function buildBigrams(text) {
  const clean = text.replace(/\s+/g, "");
  const set = new Set();
  if (clean.length < 2) {
    if (clean) set.add(clean);
    return set;
  }
  for (let i = 0; i < clean.length - 1; i++) {
    set.add(clean.slice(i, i + 2));
  }
  return set;
}

function jaccardSimilarity(a, b) {
  if (!a.size || !b.size) return 0;
  let intersection = 0;
  for (const token of a) {
    if (b.has(token)) intersection++;
  }
  const union = a.size + b.size - intersection;
  return union > 0 ? intersection / union : 0;
}

/**
 * @param {Array<Record<string, any>>} docs
 * @param {number} [threshold]
 * @returns {Array<Record<string, any> & { consensusSources: string[], consensusCount: number, consensusLabel: string }>}
 */
export function clusterAndAnnotateDocs(docs, threshold = 0.45) {
  if (!Array.isArray(docs) || docs.length === 0) return [];
  /** @type {Array<{ rep: Record<string, any>, norm: string, grams: Set<string>, sources: Set<string>, urls: Set<string> }>} */
  const groups = [];

  for (const doc of docs) {
    const norm = normalizeTitle(doc.title);
    const grams = buildBigrams(norm);
    const source = String(doc.sourceTitle || "订阅").trim();
    const url = String(doc.url || "").trim();

    let matched = null;
    for (const g of groups) {
      if (url && g.urls.has(url)) {
        matched = g;
        break;
      }
      if (norm && g.norm && jaccardSimilarity(grams, g.grams) >= threshold) {
        matched = g;
        break;
      }
    }
    if (matched) {
      matched.sources.add(source);
      if (url) matched.urls.add(url);
    } else {
      const sources = new Set([source]);
      const urls = new Set(url ? [url] : []);
      groups.push({ rep: doc, norm, grams, sources, urls });
    }
  }

  return groups
    .map((g) => {
      const consensusSources = [...g.sources];
      const consensusCount = consensusSources.length;
      const consensusLabel =
        consensusCount >= 2 ? `${consensusCount} 源共振` : "单源";
      return {
        ...g.rep,
        consensusSources,
        consensusCount,
        consensusLabel,
      };
    })
    .sort((a, b) => b.consensusCount - a.consensusCount);
}
