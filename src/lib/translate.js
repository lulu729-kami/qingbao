// Paragraph-level bilingual translation, mirroring Read Frog's free Google
// pipeline: collect leaf block nodes, batch them (≤4 items / ≤1000 characters
// per request), stitch each batch into one HTML fragment separated by marker
// line breaks, translate through the desktop command, then insert the
// translated paragraph right below its original. The original text stays
// visible — only the translation is added in a distinct color.
import { command } from "./api.js";

const BATCH_MAX_ITEMS = 4;
const BATCH_MAX_CHARACTERS = 1000;
const CONCURRENCY = 3;
const MIN_TEXT_LENGTH = 2;
const insertedTranslations = new WeakMap();

const BLOCK_SELECTOR =
  "p, li, h1, h2, h3, h4, h5, h6, blockquote, td, th, figcaption, dd, dt, summary";
// Code blocks and their inline siblings stay untranslated; .tf-translation
// keeps earlier results out of a re-run.
const SKIP_SELECTOR =
  "script, style, code, pre, kbd, samp, textarea, noscript, svg, iframe, .tf-translation";

/// Leaf block elements with real prose worth translating.
function collectParagraphs(root) {
  if (!root) return [];
  const nodes = [];
  const candidates = [...root.querySelectorAll(BLOCK_SELECTOR)];
  if (root.matches(BLOCK_SELECTOR)) candidates.unshift(root);
  else if (!candidates.length && !root.querySelector(SKIP_SELECTOR)) candidates.push(root);
  for (const element of candidates) {
    if (element.closest(SKIP_SELECTOR)) continue;
    // Containers like <li><p>…</p></li> would duplicate text if both the
    // wrapper and its child were collected — take the innermost block only.
    if (element.querySelector(BLOCK_SELECTOR)) continue;
    if (element.querySelector(".tf-translation")) continue;
    if (element.nextElementSibling?.classList.contains("tf-translation")) continue;
    const text = element.textContent.replace(/\s+/g, " ").trim();
    if (text.length < MIN_TEXT_LENGTH) continue;
    // Product names are long in Latin letters but are not English prose.
    // Classify each paragraph, not the entire article that triggered a run.
    if (isChineseParagraph(text)) continue;
    nodes.push(element);
  }
  return nodes;
}

function cjkRatio(text) {
  let cjk = 0;
  let letters = 0;
  for (const char of text) {
    if (/[\u4e00-\u9fff]/.test(char)) cjk += 1;
    if (/\p{L}/u.test(char)) letters += 1;
  }
  return letters === 0 ? 0 : cjk / letters;
}

function isChineseParagraph(text) {
  if (cjkRatio(text) >= 0.6) return true;
  const chinese = (text.match(/[\u4e00-\u9fff]/g) || []).length;
  const words = text.match(/[A-Za-z]+(?:['’-][A-Za-z]+)*/g) || [];
  // Counting words rather than Latin characters keeps Chinese news headings
  // Chinese even when they contain names such as Artificial Analysis.
  return chinese >= 2 && words.length > 0 && chinese >= words.length;
}

function comparableText(text) {
  return text.normalize("NFKC").replace(/[\s\u200B\uFEFF]+/g, "").toLowerCase();
}

/** Detect English prose without mistaking Chinese articles with product names for English. */
export function hasEnglishParagraphs(root) {
  return collectParagraphs(root).some(node => {
    const text = node.textContent || "";
    const words = text.match(/[A-Za-z]+(?:['’-][A-Za-z]+)*/g) || [];
    const latin = (text.match(/[A-Za-z]/g) || []).length;
    const chinese = (text.match(/[\u4e00-\u9fff]/g) || []).length;
    return words.length >= 3 && latin >= 12 && chinese < latin / 5;
  });
}

/// The translation output is inserted as HTML; Google echoes the input markup
/// back, but strip anything executable as a defence in depth.
function sanitizeFragment(html) {
  const parsed = new DOMParser().parseFromString(html, "text/html");
  for (const element of parsed.body.querySelectorAll(
    "script, style, iframe, object, embed, link, meta, form",
  )) {
    element.remove();
  }
  for (const element of parsed.body.querySelectorAll("*")) {
    for (const attribute of [...element.attributes]) {
      if (/^on/i.test(attribute.name)) element.removeAttribute(attribute.name);
    }
  }
  return parsed.body.innerHTML;
}

function insertTranslation(root, node, fragment) {
  if (node.nextElementSibling?.classList.contains("tf-translation")) return false;
  const translated = document.createElement("p");
  translated.className = "tf-translation";
  translated.innerHTML = sanitizeFragment(fragment);
  const text = comparableText(translated.textContent || "");
  // The service may simply echo Chinese or a product name with new spacing.
  // Such a response is not a second paragraph or a successful translation.
  if (!text || text === comparableText(node.textContent || "")) return false;
  node.after(translated);
  let inserted = insertedTranslations.get(root);
  if (!inserted) {
    inserted = new Set();
    insertedTranslations.set(root, inserted);
  }
  inserted.add(translated);
  return true;
}

/// Read Frog's batching: fewer, larger requests than one-per-paragraph, but
/// never a batch the endpoint would choke on.
function buildBatches(nodes) {
  const batches = [];
  let current = [];
  let characters = 0;
  for (const node of nodes) {
    const cost = node.innerHTML.length;
    if (
      current.length > 0 &&
      (current.length >= BATCH_MAX_ITEMS ||
        characters + cost > BATCH_MAX_CHARACTERS)
    ) {
      batches.push(current);
      current = [];
      characters = 0;
    }
    current.push(node);
    characters += cost;
  }
  if (current.length > 0) batches.push(current);
  return batches;
}

async function translateBatch(root, batch, signal) {
  const fragments = batch.map((node) => node.innerHTML);
  let parts = await command("translate_html", { texts: fragments });
  if (signal?.aborted) return 0;
  if (!Array.isArray(parts)) throw new Error("翻译服务返回格式异常");
  if (parts.length !== fragments.length) {
    // Google merged or dropped the separator markers: fall back to one
    // fragment per request, which never needs splitting.
    parts = [];
    for (const fragment of fragments) {
      if (signal?.aborted) return 0;
      const single = await command("translate_html", { texts: [fragment] });
      if (signal?.aborted) return 0;
      if (!Array.isArray(single) || single.length !== 1)
        throw new Error("翻译结果无法对齐");
      parts.push(single[0]);
    }
  }
  if (parts.some((part) => typeof part !== "string" || !part.trim()))
    throw new Error("翻译服务返回了空白结果，请重试");
  let inserted = 0;
  batch.forEach((node, position) => {
    if (insertTranslation(root, node, parts[position])) inserted += 1;
  });
  return inserted;
}

/// Fixed worker pool over the batch queue: results are inserted as they
/// arrive, so translations appear progressively down the article.
async function runBatches(root, batches, signal) {
  let index = 0;
  let failures = 0;
  let translated = 0;
  let error = null;
  const workers = Array.from(
    { length: Math.min(CONCURRENCY, batches.length) },
    async () => {
      while (index < batches.length && !signal?.aborted) {
        const batch = batches[index++];
        try {
          translated += await translateBatch(root, batch, signal);
        } catch (cause) {
          if (signal?.aborted) return;
          failures += batch.length;
          error ??= cause;
        }
      }
    },
  );
  await Promise.all(workers);
  return { translated, failed: failures, error };
}

/// Translate every eligible paragraph under `root` and insert each result
/// below its original. Returns counts so the caller can report partial or
/// empty runs instead of flipping into a "translated" state blindly.
export async function translateElement(root, { signal = undefined } = {}) {
  if (signal?.aborted)
    return { total: 0, translated: 0, failed: 0, error: null };
  const nodes = collectParagraphs(root);
  const result = await runBatches(root, buildBatches(nodes), signal);
  return { total: nodes.length, ...result };
}

/// Remove all inserted translations under `root` (toggle off, entry switch).
export function restoreTranslations(root) {
  if (!root) return;
  for (const element of insertedTranslations.get(root) || []) element.remove();
  insertedTranslations.delete(root);
  for (const element of root.querySelectorAll(".tf-translation")) {
    element.remove();
  }
}
