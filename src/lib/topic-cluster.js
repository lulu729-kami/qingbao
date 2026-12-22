/**
 * Cross-lingual multi-source topic clustering, storyline tracking, and MMR reranking.
 * Deduplicates near-identical headlines across RSS / HN / GitHub / OpenAlex / NewsNow,
 * aligns Chinese & English coverage via shared entity keys (arXiv ID, GitHub repo, DOI, OpenAlex ID),
 * and provides diversity-aware MMR selection for AI briefings.
 */

function normalizeTitle(raw) {
  return String(raw || "")
    .toLowerCase()
    .replace(/[\s\p{P}\p{S}]+/gu, " ")
    .trim();
}

function hashKey(str) {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(36);
}

/**
 * Extract canonical cross-lingual entity keys from a document.
 * Matches arXiv IDs (including HF Papers URLs), GitHub owner/repo, DOIs, and OpenAlex IDs.
 * @param {Record<string, any>} doc
 * @returns {string[]}
 */
export function extractEntityKeys(doc) {
  const haystack = `${doc?.title || ""} ${doc?.url || ""} ${doc?.summary || ""} ${doc?.contentExcerpt || ""}`;
  /** @type {Set<string>} */
  const keys = new Set();

  // arXiv IDs: 2501.12345 or 2501.12345v2 (also matches huggingface.co/papers/2501.12345)
  for (const m of haystack.matchAll(/(?:arxiv\.org\/(?:abs|pdf)\/|huggingface\.co\/papers\/|\b)(\d{4}\.\d{4,5})(?:v\d+)?\b/gi)) {
    keys.add(`arxiv:${m[1]}`);
  }

  // GitHub owner/repo
  for (const m of haystack.matchAll(/github\.com\/([a-z0-9_.-]+\/[a-z0-9_.-]+)/gi)) {
    const repo = m[1].toLowerCase().replace(/\.git$/, "");
    if (!repo.startsWith("topics/") && !repo.startsWith("search/") && !repo.startsWith("settings/")) {
      keys.add(`gh:${repo}`);
    }
  }

  // DOI
  for (const m of haystack.matchAll(/\b(10\.\d{4,9}\/[-._;()/:A-Za-z0-9]+)\b/g)) {
    keys.add(`doi:${m[1].toLowerCase().replace(/[.,;)]$/, "")}`);
  }

  // OpenAlex work ID
  for (const m of haystack.matchAll(/openalex\.org\/(W\d{6,})/gi)) {
    keys.add(`openalex:${m[1].toUpperCase()}`);
  }

  return [...keys];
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

function docSimilarity(aGrams, aEntities, bGrams, bEntities) {
  if (aEntities.size > 0 && bEntities.size > 0) {
    let shared = 0;
    for (const k of aEntities) {
      if (bEntities.has(k)) shared++;
    }
    if (shared > 0) return Math.min(1, 0.7 + 0.15 * shared);
  }
  return jaccardSimilarity(aGrams, bGrams);
}

/**
 * Cluster documents using URL -> cross-lingual entity keys -> title bigram Jaccard.
 * @param {Array<Record<string, any>>} docs
 * @param {number} [threshold]
 * @returns {Array<Record<string, any> & { consensusSources: string[], consensusCount: number, consensusLabel: string, entityKeys: string[], storylineId: string }>}
 */
export function clusterAndAnnotateDocs(docs, threshold = 0.45) {
  if (!Array.isArray(docs) || docs.length === 0) return [];
  /** @type {Array<{ rep: Record<string, any>, norm: string, grams: Set<string>, entities: Set<string>, sources: Set<string>, urls: Set<string>, storylineId: string }>} */
  const groups = [];

  for (const doc of docs) {
    const norm = normalizeTitle(doc.title);
    const grams = buildBigrams(norm);
    const entities = new Set(extractEntityKeys(doc));
    const source = String(doc.sourceTitle || "订阅").trim();
    const url = String(doc.url || "").trim();

    let matched = null;
    for (const g of groups) {
      if (url && g.urls.has(url)) {
        matched = g;
        break;
      }
      let sharesEntity = false;
      for (const k of entities) {
        if (g.entities.has(k)) {
          sharesEntity = true;
          break;
        }
      }
      if (sharesEntity) {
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
      for (const k of entities) matched.entities.add(k);
    } else {
      const firstEntity = entities.values().next().value;
      const storylineId = firstEntity
        ? `sl:${firstEntity}`
        : `sl:t_${hashKey(norm.slice(0, 48) || url)}`;
      groups.push({
        rep: doc,
        norm,
        grams,
        entities,
        sources: new Set([source]),
        urls: new Set(url ? [url] : []),
        storylineId,
      });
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
        entityKeys: [...g.entities],
        storylineId: g.storylineId,
        consensusSources,
        consensusCount,
        consensusLabel,
      };
    })
    .sort((a, b) => (b.consensusCount || 1) - (a.consensusCount || 1));
}

/**
 * Maximal Marginal Relevance (MMR, Carbonell & Goldstein 1998) reranker.
 * Balances relevance (consensus + recency) against redundancy across selected items & sources.
 * @param {Array<Record<string, any>>} docs
 * @param {{ lambda?: number, limit?: number }} [options]
 * @returns {Array<Record<string, any>>}
 */
export function rerankWithMMR(docs, options = {}) {
  if (!Array.isArray(docs) || docs.length <= 1) return Array.isArray(docs) ? docs : [];
  const lambda = typeof options.lambda === "number" ? Math.max(0, Math.min(1, options.lambda)) : 0.72;
  const limit = typeof options.limit === "number" ? Math.max(1, options.limit) : docs.length;

  const now = Date.now();
  const candidates = docs.map((doc, idx) => {
    const norm = normalizeTitle(doc.title);
    const grams = buildBigrams(norm);
    const entities = new Set(Array.isArray(doc.entityKeys) ? doc.entityKeys : extractEntityKeys(doc));
    const consensusBoost = Math.min(0.6, ((doc.consensusCount || 1) - 1) * 0.25);
    const ts = typeof doc.publishedAt === "number"
      ? (doc.publishedAt > 1e12 ? doc.publishedAt : doc.publishedAt * 1000)
      : Date.parse(String(doc.publishedAt || "")) || now;
    const ageHours = Math.max(0, (now - ts) / 3600000);
    const recencyScore = 1 / (1 + ageHours / 48);
    const rankScore = 1 / (1 + idx * 0.08);
    const relevance = 0.45 * rankScore + 0.35 * recencyScore + consensusBoost;
    return {
      doc,
      source: String(doc.sourceTitle || "").trim().toLowerCase(),
      grams,
      entities,
      relevance,
    };
  });

  const selected = [];
  const remaining = [...candidates];

  while (remaining.length > 0 && selected.length < limit) {
    let bestIdx = 0;
    let bestScore = -Infinity;

    for (let i = 0; i < remaining.length; i++) {
      const cand = remaining[i];
      let maxSim = 0;
      for (const picked of selected) {
        let sim = docSimilarity(cand.grams, cand.entities, picked.grams, picked.entities);
        if (cand.source && cand.source === picked.source) {
          sim = Math.max(sim, 0.22);
        }
        if (sim > maxSim) maxSim = sim;
      }
      const mmrScore = selected.length === 0
        ? cand.relevance
        : lambda * cand.relevance - (1 - lambda) * maxSim;
      if (mmrScore > bestScore) {
        bestScore = mmrScore;
        bestIdx = i;
      }
    }

    selected.push(remaining.splice(bestIdx, 1)[0]);
  }

  return selected.map((item) => item.doc);
}
