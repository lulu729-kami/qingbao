import { command } from './api.js';

const CACHE_KEY = 'mudu-github-summary-v2';
const CACHE_LIMIT = 300;
const normalize = text => typeof text === 'string' ? text.replace(/\s+/g, ' ').trim() : '';
const comparable = text => text.normalize('NFKC').replace(/[\s\u200B\uFEFF]+/g, '').toLowerCase();

export function isGithubEntry(entry, source) {
  if (source?.kind === 'github' || source?.folder?.trim().toLowerCase() === 'github') return true;
  if (/github\s+trending/i.test(entry.sourceTitle || '')) return true;
  try { return new URL(entry.url).hostname.toLowerCase() === 'github.com'; }
  catch { return false; }
}

export function githubRepoSlug(url) {
  try {
    const parsed = new URL(url);
    if (parsed.hostname.toLowerCase() !== 'github.com') return '';
    const parts = parsed.pathname.split('/').filter(Boolean);
    if (parts.length < 2) return '';
    return `${parts[0]}/${parts[1]}`;
  } catch {
    return '';
  }
}

const LANG_TOKEN = '(?:English|简体中文|繁體中文|正體中文|中文|日本語|한국어|Español|Français|Deutsch|Русский|Português|Italiano|Tiếng Việt|Bahasa Indonesia|Українська|العربية|Türkçe)';
const LANG_SWITCHER_RE = new RegExp(
  `${LANG_TOKEN}(?:\\s*[|·/｜•]\\s*(?:${LANG_TOKEN}|简|繁|En))+`,
  'gi',
);
const SPONSOR_BLOCK_RE = /(?:^|[\s。.!?)])(?:Sponsored\s+by|Sponsors?)\b[\s\S]*$/i;

export function cleanGithubSummary(text) {
  let value = normalize(text);
  if (!value) return '';
  value = value.replace(LANG_SWITCHER_RE, ' ');
  const sponsorMatch = value.match(SPONSOR_BLOCK_RE);
  if (sponsorMatch && sponsorMatch.index > 0) {
    value = value.slice(0, sponsorMatch.index);
  }
  return normalize(value);
}

export function needsChineseSummary(text) {
  const value = cleanGithubSummary(text);
  const wordCount = (value.match(/[A-Za-z]+/g) || []).length;
  const enCount = (value.match(/[A-Za-z]/g) || []).length;
  if (wordCount < 2 || enCount < 8) return false;
  const zhCount = (value.match(/[\u3400-\u9fff]/g) || []).length;
  if (zhCount === 0) return true;
  // Treat long English descriptions with only a few Han characters
  // (e.g., trailing "English | 简" language switchers) as still needing translation.
  return zhCount <= 12 && enCount >= 80 && enCount >= zhCount * 10;
}

function validTranslation(text, translated) {
  return typeof translated === 'string' && translated.length <= 4000
    && /[\u3400-\u9fff]/.test(translated) && comparable(text) !== comparable(translated);
}

function escapeHtml(text) {
  return text.replace(/[&<>"']/g, char => ({'&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;'}[char]));
}

function plainTranslation(html) {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  for (const node of parsed.querySelectorAll('script,style,iframe,object,embed,form')) node.remove();
  return normalize(parsed.body.textContent);
}

/** Shared across rendered rows and ranks; errors are never cached. */
export function createSummaryTranslator(invoke, storage = () => globalThis.localStorage) {
  const memory = new Map();
  const pending = new Map();
  const queue = [];
  let active = 0;

  function readCached(text) {
    if (memory.has(text)) return memory.get(text);
    try {
      const saved = JSON.parse(storage()?.getItem(CACHE_KEY) || '[]');
      if (Array.isArray(saved)) {
        for (const row of saved.slice(-CACHE_LIMIT)) {
          if (Array.isArray(row) && typeof row[0] === 'string' && row[0].length <= 1000
            && validTranslation(row[0], row[1])) memory.set(row[0], row[1]);
        }
        trimCache();
      }
    } catch { /* A blocked or corrupt cache must not prevent translation. */ }
    return memory.get(text) || '';
  }

  function trimCache() {
    while (memory.size > CACHE_LIMIT) memory.delete(memory.keys().next().value);
  }

  function saveCached(text, translated) {
    memory.delete(text);
    memory.set(text, translated);
    trimCache();
    try {
      const payload = JSON.stringify([...memory]);
      storage()?.setItem(CACHE_KEY, payload);
      if (typeof globalThis !== 'undefined' && globalThis['__TAURI_INTERNALS__']) {
        Promise.resolve(invoke('set_app_setting', { key: CACHE_KEY, value: payload })).catch(() => {});
      }
    }
    catch { /* Keep the successful in-memory result when storage is full. */ }
  }

  function drain() {
    while (active < 2 && queue.length) {
      const { text, resolve, reject } = queue.shift();
      active++;
      Promise.resolve().then(async () => {
        const parts = await invoke('translate_html', { texts: [escapeHtml(text)] });
        if (!Array.isArray(parts) || parts.length !== 1 || typeof parts[0] !== 'string') {
          throw new Error('翻译服务返回格式异常');
        }
        const translated = plainTranslation(parts[0]);
        if (!validTranslation(text, translated)) throw new Error('暂未获得中文译文');
        saveCached(text, translated);
        return translated;
      }).then(value => {
        pending.delete(text);
        active--;
        drain();
        resolve(value);
      }, error => {
        pending.delete(text);
        active--;
        drain();
        reject(error);
      });
    }
  }

  return function translateSummary(rawText) {
    const text = cleanGithubSummary(rawText).slice(0, 1000);
    if (!needsChineseSummary(text)) return Promise.resolve('');
    const cached = readCached(text);
    if (cached) return Promise.resolve(cached);
    if (pending.has(text)) return pending.get(text);
    const promise = new Promise((resolve, reject) => queue.push({ text, resolve, reject }));
    pending.set(text, promise);
    drain();
    return promise;
  };
}

export const translateGithubSummary = createSummaryTranslator(command);
