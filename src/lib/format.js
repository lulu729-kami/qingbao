/** 秒级时间戳 → "今天 HH:mm" / "11月5日"；0 或空返回空串（无日期的条目不显示时间） */
export function formatTime(seconds) {
  if (!seconds) return "";
  const date = new Date(seconds * 1000);
  const now = new Date();
  if (date.toDateString() === now.toDateString()) {
    return `今天 ${date.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit" })}`;
  }
  return date.toLocaleDateString("zh-CN", { month: "short", day: "numeric" });
}

/** 秒级时间戳 → "2026年11月21日" */
export function readableDate(seconds) {
  return seconds
    ? new Date(seconds * 1000).toLocaleDateString("zh-CN", {
        year: "numeric",
        month: "long",
        day: "numeric",
      })
    : "";
}
