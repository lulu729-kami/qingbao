const STORAGE_KEY = "mudu-auto-briefing-v1";
const MAX_REPORTS = 15;

export const BRIEFING_INTERVALS = [
  { minutes: 30, label: "每 30 分钟" },
  { minutes: 60, label: "每 1 小时" },
  { minutes: 120, label: "每 2 小时" },
  { minutes: 360, label: "每 6 小时" },
  { minutes: 720, label: "每 12 小时" },
  { minutes: 1440, label: "每天一次" },
];

/**
 * @typedef {{
 *   id: string,
 *   createdAt: number,
 *   folder: string,
 *   folderLabel: string,
 *   model: string,
 *   matchedCount: number,
 *   rawContent: string,
 *   briefing: import("./briefing.js").BriefingData,
 *   trigger: "auto" | "manual"
 * }} DigestReport
 *
 * @typedef {{
 *   enabled: boolean,
 *   intervalMinutes: number,
 *   folder: string,
 *   lastRunAt: number,
 *   lastError: string,
 *   reports: DigestReport[]
 * }} AutoBriefingState
 */

/** @returns {AutoBriefingState} */
export function loadAutoBriefingState() {
  const fallback = {
    enabled: true,
    intervalMinutes: 60,
    folder: "",
    lastRunAt: 0,
    lastError: "",
    reports: [],
  };
  if (typeof localStorage === "undefined") return fallback;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return fallback;
    return {
      enabled: parsed.enabled !== false,
      intervalMinutes: Number(parsed.intervalMinutes) > 0 ? Number(parsed.intervalMinutes) : 60,
      folder: typeof parsed.folder === "string" ? parsed.folder : "",
      lastRunAt: Number(parsed.lastRunAt) || 0,
      lastError: typeof parsed.lastError === "string" ? parsed.lastError : "",
      reports: Array.isArray(parsed.reports) ? parsed.reports.slice(0, MAX_REPORTS) : [],
    };
  } catch {
    return fallback;
  }
}

/** @param {AutoBriefingState} state */
export function saveAutoBriefingState(state) {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        ...state,
        reports: (state.reports || []).slice(0, MAX_REPORTS),
      }),
    );
  } catch {
    // ignore storage quota errors
  }
}
