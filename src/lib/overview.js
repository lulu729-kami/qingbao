/**
 * @typedef {"unread" | "all" | "starred" | "later"} OverviewView
 * @typedef {"" | "article" | "video" | "audio"} OverviewMediaType
 * @typedef {{
 *   id: string,
 *   type: "subscription" | "view",
 *   subscriptionId: number | null,
 *   view: OverviewView,
 *   mediaType: OverviewMediaType
 * }} OverviewCardConfig
 * @typedef {{
 *   version: 1,
 *   mode: "overview" | "sidebar" | "ai" | "automation",
 *   initialized: boolean,
 *   cards: OverviewCardConfig[]
 * }} OverviewLayout
 * @typedef {{
 *   getItem: (key: string) => string | null,
 *   setItem: (key: string, value: string) => void
 * }} OverviewStorage
 */

export const OVERVIEW_STORAGE_KEY = "mudu-overview-v1";
const views = new Set(["unread", "all", "starred", "later"]);
const mediaTypes = new Set(["", "article", "video", "audio"]);
let fallbackSequence = 0;

/** @returns {OverviewLayout} */
function emptyLayout() {
  return { version: 1, mode: "sidebar", initialized: false, cards: [] };
}

/** @param {unknown} value @returns {value is Record<string, unknown>} */
function isRecord(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

/** @param {unknown} value @returns {value is number} */
function isSubscriptionId(value) {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

function cardId() {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }
  fallbackSequence += 1;
  return `card-${Date.now().toString(36)}-${fallbackSequence.toString(36)}-${Math.random().toString(36).slice(2)}`;
}

/**
 * @param {{subscriptionId?: number | null, view?: OverviewView, mediaType?: OverviewMediaType}} [options]
 * @returns {OverviewCardConfig}
 */
export function createCard({ subscriptionId = null, view = "all", mediaType = "" } = {}) {
  const sourceId = isSubscriptionId(subscriptionId) ? subscriptionId : null;
  return {
    id: cardId(),
    type: sourceId === null ? "view" : "subscription",
    subscriptionId: sourceId,
    view: views.has(view) ? view : "all",
    mediaType: mediaTypes.has(mediaType) ? mediaType : "",
  };
}

/** @param {unknown} value @returns {OverviewLayout} */
function normalizeLayout(value) {
  if (!isRecord(value) || value.version !== 1) return emptyLayout();
  /** @type {OverviewCardConfig[]} */
  const cards = [];
  const ids = new Set();
  if (Array.isArray(value.cards)) {
    for (const candidate of value.cards) {
      if (!isRecord(candidate)) continue;
      if (candidate.type !== "subscription" && candidate.type !== "view") continue;
      if (candidate.type === "subscription" && !isSubscriptionId(candidate.subscriptionId)) continue;
      if (typeof candidate.id !== "string" || !candidate.id.trim() || ids.has(candidate.id)) continue;
      ids.add(candidate.id);
      cards.push({
        id: candidate.id,
        type: candidate.type,
        subscriptionId: candidate.type === "subscription" ? /** @type {number} */ (candidate.subscriptionId) : null,
        view: views.has(/** @type {string} */ (candidate.view)) ? /** @type {OverviewView} */ (candidate.view) : "all",
        mediaType: mediaTypes.has(/** @type {string} */ (candidate.mediaType)) ? /** @type {OverviewMediaType} */ (candidate.mediaType) : "",
      });
    }
  }
  return {
    version: 1,
    mode:
      value.mode === "sidebar"
        ? "sidebar"
        : value.mode === "ai"
          ? "ai"
          : value.mode === "automation"
            ? "automation"
            : "overview",
    initialized: value.initialized === true,
    cards,
  };
}

/**
 * Storage access is inside the guard because localStorage itself can throw
 * when the browser profile is unavailable. Each call returns a fresh layout.
 * @param {OverviewStorage} [storage]
 * @returns {OverviewLayout}
 */
export function loadOverview(storage) {
  try {
    const serialized = (storage ?? globalThis.localStorage)?.getItem(OVERVIEW_STORAGE_KEY);
    return serialized ? normalizeLayout(JSON.parse(serialized)) : emptyLayout();
  } catch {
    return emptyLayout();
  }
}

/**
 * Returns false if the profile is read-only or its storage quota is full.
 * The caller can retain the in-memory layout and display a useful message.
 * @param {OverviewLayout} layout
 * @param {OverviewStorage} [storage]
 * @returns {boolean}
 */
export function saveOverview(layout, storage) {
  try {
    const target = storage ?? globalThis.localStorage;
    if (!target) return false;
    target.setItem(OVERVIEW_STORAGE_KEY, JSON.stringify(normalizeLayout(layout)));
    return true;
  } catch {
    return false;
  }
}

/**
 * Reorder by stable IDs instead of screen coordinates so responsive column
 * changes preserve the user's reading order. The original array is unchanged.
 * @param {OverviewCardConfig[]} cards
 * @param {string} draggedId
 * @param {string} targetId
 * @param {"before" | "after"} [placement]
 * @returns {OverviewCardConfig[]}
 */
export function moveCard(cards, draggedId, targetId, placement = "before") {
  if (draggedId === targetId) return cards;
  const from = cards.findIndex(card => card.id === draggedId);
  const target = cards.findIndex(card => card.id === targetId);
  if (from === -1 || target === -1) return cards;
  const result = cards.slice();
  const [dragged] = result.splice(from, 1);
  const destination = result.findIndex(card => card.id === targetId);
  result.splice(destination + (placement === "after" ? 1 : 0), 0, dragged);
  return result.every((card, index) => card === cards[index]) ? cards : result;
}
