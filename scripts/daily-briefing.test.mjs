import assert from "node:assert/strict";
import test from "node:test";
import {
  briefingSlots, dailySlotToRun, finishDailyBriefing, formatBeijingTime,
  loadDailyBriefing, selectDailyCandidates,
} from "../src/lib/daily-briefing.js";

const ms = Date.parse;
const now = ms("2026-12-23T10:00:00Z");
const entry = (id, title, url, signal = "") => ({ id, title, url, signal, publishedAt: now / 1000 });

test("runs at 08:00 and 18:00 Beijing time, catching up only the latest slot", () => {
  const state = loadDailyBriefing(null);
  assert.equal(formatBeijingTime(now), "2026-12-23 18:00");
  assert.equal(dailySlotToRun(state, ms("2026-12-23T00:00:00Z")), ms("2026-12-23T00:00:00Z"));
  assert.equal(dailySlotToRun(state, now - 1), ms("2026-12-23T00:00:00Z"));
  assert.equal(dailySlotToRun(state, now + 14 * 3600000), ms("2026-12-24T00:00:00Z"));
  assert.equal(dailySlotToRun({ ...state, lastSlot: now }, now + 1), 0);
  assert.equal(briefingSlots(now).next, ms("2026-12-24T00:00:00Z"));
});

test("failed runs are paced and the next slot starts independently", () => {
  const state = { ...loadDailyBriefing(null), attemptSlot: now, attempts: 1, lastAttemptAt: now };
  assert.equal(dailySlotToRun(state, now + 60_000), 0);
  assert.equal(dailySlotToRun(state, now + 300_000), now);
  assert.equal(dailySlotToRun({ ...state, attempts: 3 }, now + 3600_000), 0);
  assert.equal(dailySlotToRun({ ...state, attempts: 3 }, now + 14 * 3600_000), now + 14 * 3600_000);
});

test("combines HF/arXiv and GitHub/HN duplicates, excludes already published and old items", () => {
  const sources = [
    { id: "cctv", entries: Array.from({ length: 8 }, (_, i) =>
      entry(`cctv-${i}`, `央视要闻 ${i}`, `https://news.cctv.com/2026/12/23/story-${i}.shtml`)) },
    { id: "hf", entries: [entry("hf", "A notable paper", "https://huggingface.co/papers/2612.12345")] },
    { id: "github", entries: [entry("repo", "example/project", "https://github.com/Example/Project", "今日新增 95 Star")] },
    { id: "linuxdo", entries: [
      { ...entry("old", "An old forum post", "https://linux.do/t/topic/123"), publishedAt: now / 1000 - 8 * 86400 },
      entry("new", "A new forum post", "https://linux.do/t/topic/456"),
    ] },
    { id: "hn", entries: [
      entry("hn1", "Paper thread", "https://arxiv.org/abs/2612.12345v2"),
      entry("hn2", "Show HN", "https://github.com/example/project/?utm_source=hn"),
      entry("hn3", "A new discussion", "https://news.ycombinator.com/item?id=123"),
    ] },
  ];
  const candidates = selectDailyCandidates(sources, [], now);
  assert.deepEqual(candidates.slice(8).map((c) => c.source), ["hf", "github", "linuxdo", "hn"]);
  assert.deepEqual([...candidates[8].sources], ["hf", "hn"]);
  const result = finishDailyBriefing(JSON.stringify({ items: [
    ...candidates.slice(0, 8).map((c) => ({ id: c.ref, summary: "中文要闻摘要" })),
    { id: 10, title: "项目", summary: "简短说明", url: "https://untrusted.invalid/" },
    { id: 10, summary: "重复行" },
    { id: 30, summary: "不存在的候选" },
  ] }), candidates, now, ["一个来源使用缓存"]);
  assert.equal(result.briefing.sections[0].name, "央视新闻 · 要闻");
  assert.equal(result.briefing.sections[0].items.length, 6);
  assert.equal(result.briefing.sections[1].items.length, 1);
  assert.equal(result.briefing.sections[1].items[0].url, "https://github.com/Example/Project");
  assert.match(result.briefing.sections[1].items[0].summary, /95 Star/);
  assert.match(result.briefing.overview, /使用缓存/);
  assert.deepEqual(selectDailyCandidates(sources, result.publishedKeys, now).map((c) => c.source), ["cctv", "cctv", "hf", "linuxdo", "hn"]);
  assert.throws(() => finishDailyBriefing('{"items":[{"id":999,"summary":"无来源"}]}', candidates, now, []));
});
