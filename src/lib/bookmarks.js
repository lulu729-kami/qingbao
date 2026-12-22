export const BOOKMARKS_STORAGE_KEY = "mudu-web-bookmarks-v1";

/**
 * Compute the current ISO week URL for Hugging Face Papers (e.g. .../week/2026-W52).
 * @param {Date} [now]
 */
export function getCurrentHfPapersWeekUrl(now = new Date()) {
  const date = new Date(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()));
  const dayNum = date.getUTCDay() || 7;
  date.setUTCDate(date.getUTCDate() + 4 - dayNum);
  const yearStart = new Date(Date.UTC(date.getUTCFullYear(), 0, 1));
  const weekNo = Math.ceil((((date.getTime() - yearStart.getTime()) / 86400000) + 1) / 7);
  return `https://huggingface.co/papers/week/${date.getUTCFullYear()}-W${String(weekNo).padStart(2, "0")}`;
}

/**
 * @typedef {{
 *   id: string,
 *   title: string,
 *   url: string,
 *   imageUrl?: string,
 *   videoUrl?: string,
 *   summary?: string,
 *   createdAt: number
 * }} WebBookmark
 */

/** @type {WebBookmark[]} */
const DEFAULT_BOOKMARKS = [
  {
    id: "hf-papers-current",
    title: "Hugging Face Papers",
    url: getCurrentHfPapersWeekUrl(),
    imageUrl: "",
    videoUrl: "",
    summary: "",
    createdAt: 1797840000000,
  },
  {
    id: "linuxdo-home",
    title: "LINUX DO",
    url: "https://linux.do/",
    imageUrl: "",
    videoUrl: "",
    summary: "",
    createdAt: 1797840000001,
  },
];

/** @param {string} rawUrl */
export function normalizeBookmarkUrl(rawUrl) {
  const trimmed = String(rawUrl || "").trim();
  if (!trimmed) return "";
  const withProto = /^https?:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  try {
    const parsed = new URL(withProto);
    if (parsed.pathname === "/") return `${parsed.origin}/`;
    return parsed.toString();
  } catch {
    return withProto;
  }
}

/** @returns {WebBookmark[]} */
export function loadBookmarks() {
  if (typeof localStorage === "undefined") return [...DEFAULT_BOOKMARKS];
  try {
    const raw = localStorage.getItem(BOOKMARKS_STORAGE_KEY);
    if (!raw) {
      saveBookmarks(DEFAULT_BOOKMARKS);
      return [...DEFAULT_BOOKMARKS];
    }
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [...DEFAULT_BOOKMARKS];
    return parsed
      .filter((item) => item && typeof item.url === "string" && item.url.trim())
      .map((item) => ({
        id: String(item.id || `bm-${Math.random().toString(36).slice(2, 9)}`),
        title: String(item.title || item.url).trim(),
        url: normalizeBookmarkUrl(item.url),
        imageUrl: typeof item.imageUrl === "string" ? item.imageUrl : "",
        videoUrl: typeof item.videoUrl === "string" ? item.videoUrl : "",
        summary: typeof item.summary === "string" ? item.summary : "",
        createdAt: Number(item.createdAt) || Date.now(),
      }));
  } catch {
    return [...DEFAULT_BOOKMARKS];
  }
}

/** @param {WebBookmark[]} list */
export function saveBookmarks(list) {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(BOOKMARKS_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // ignore storage quota errors
  }
}

/**
 * @param {WebBookmark[]} list
 * @param {string} url
 */
export function isBookmarked(list, url) {
  const norm = normalizeBookmarkUrl(url);
  if (!norm) return false;
  return list.some((item) => normalizeBookmarkUrl(item.url) === norm);
}

/**
 * @param {WebBookmark[]} list
 * @param {{ title?: string, url: string }} entry
 * @returns {{ list: WebBookmark[], added: boolean }}
 */
export function toggleBookmark(list, { title, url }) {
  const norm = normalizeBookmarkUrl(url);
  if (!norm) return { list, added: false };
  const existing = list.find((item) => normalizeBookmarkUrl(item.url) === norm);
  if (existing) {
    const next = list.filter((item) => item.id !== existing.id);
    saveBookmarks(next);
    return { list: next, added: false };
  }
  let displayTitle = String(title || "").trim();
  if (!displayTitle) {
    try {
      const u = new URL(norm);
      displayTitle = u.hostname + (u.pathname !== "/" ? u.pathname : "");
    } catch {
      displayTitle = norm;
    }
  }
  const item = {
    id: `bm-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    title: displayTitle.slice(0, 120),
    url: norm,
    imageUrl: "",
    videoUrl: "",
    summary: "",
    createdAt: Date.now(),
  };
  const next = [item, ...list];
  saveBookmarks(next);
  return { list: next, added: true };
}

/**
 * @param {WebBookmark[]} list
 * @param {string} url
 * @param {{ title?: string, imageUrl?: string, videoUrl?: string, summary?: string }} meta
 */
export function updateBookmarkMeta(list, url, meta) {
  const norm = normalizeBookmarkUrl(url);
  if (!norm || !meta) return list;
  let changed = false;
  const next = list.map((item) => {
    if (normalizeBookmarkUrl(item.url) !== norm) return item;
    const nextTitle = meta.title?.trim() ? meta.title.trim().slice(0, 120) : item.title;
    const nextImg = meta.imageUrl?.trim() || item.imageUrl || "";
    const nextVid = meta.videoUrl?.trim() || item.videoUrl || "";
    const nextSum = meta.summary?.trim() || item.summary || "";
    if (
      nextTitle === item.title &&
      nextImg === (item.imageUrl || "") &&
      nextVid === (item.videoUrl || "") &&
      nextSum === (item.summary || "")
    ) {
      return item;
    }
    changed = true;
    return {
      ...item,
      title: nextTitle,
      imageUrl: nextImg,
      videoUrl: nextVid,
      summary: nextSum,
    };
  });
  if (changed) saveBookmarks(next);
  return next;
}

/**
 * @param {WebBookmark[]} list
 * @param {string} id
 */
export function removeBookmarkById(list, id) {
  const next = list.filter((item) => item.id !== id);
  saveBookmarks(next);
  return next;
}
