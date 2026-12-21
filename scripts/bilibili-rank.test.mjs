// Run: node --conditions=browser --test scripts/bilibili-rank.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { compile } from "svelte/compiler";

const require = createRequire(resolve(process.env.TRANSLATION_TEST_DEPS || "E:/codex-temp/mybook-tests", "package.json"));
const { JSDOM } = require("jsdom");
const appUrl = new URL("../src/App.svelte", import.meta.url).href;
const apiUrl = new URL("../src/lib/api.js", import.meta.url).href;
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "lucide-svelte") return { url: "fixture:icons", shortCircuit: true };
    if (specifier.endsWith(".svelte") && context.parentURL === appUrl && !/Sidebar|BilibiliRank/.test(specifier)) {
      return { url: `fixture:child:${specifier.split("/").at(-1)}`, shortCircuit: true };
    }
    const result = nextResolve(specifier, context);
    return result.url === apiUrl ? { url: "fixture:api", shortCircuit: true } : result;
  },
  load(url, context, nextLoad) {
    if (url === "fixture:icons") return { format: "module", shortCircuit: true, source: `const Icon = () => {}; export { Icon as BookOpen, Icon as Clock3, Icon as Inbox, Icon as LayoutGrid, Icon as Moon, Icon as PanelLeft, Icon as Settings2, Icon as Star, Icon as Sun, Icon as Video, Icon as Plus, Icon as RefreshCw, Icon as ArrowUpRight, Icon as Search };` };
    if (url === "fixture:api") return { format: "module", shortCircuit: true, source: `export const desktop = true; export const command = (...args) => globalThis.rankFixture.command(...args); export const errorMessage = error => error.message || String(error); export async function subscribeToLibrary(callback) { globalThis.rankFixture.updated = callback; return () => {}; }` };
    if (url.startsWith("fixture:child:")) return { format: "module", shortCircuit: true, source: `export default function Stub(anchor, props) { globalThis.rankFixture.surfaces[${JSON.stringify(url)}] = props; }` };
    if (url.endsWith(".svelte")) {
      const filename = fileURLToPath(url);
      return { format: "module", shortCircuit: true, source: compile(readFileSync(filename, "utf8"), { filename, generate: "client" }).js.code };
    }
    return nextLoad(url, context);
  },
});
const dom = new JSDOM("<!doctype html><body></body>", { url: "https://app.test" });
for (const name of ["window", "document", "navigator", "localStorage", "Node", "Element", "HTMLElement", "HTMLMediaElement", "HTMLImageElement", "Text", "Comment", "MutationObserver"]) {
  Object.defineProperty(globalThis, name, { value: dom.window[name], configurable: true });
}
const { createClassComponent } = await import("svelte/legacy");
const { flushSync } = await import("svelte");
const { default: App } = await import("../src/App.svelte");
async function settle() { for (let i = 0; i < 8; i++) { flushSync(); await new Promise(setImmediate); } }
function result(period) { return { period, fetchedAt: 1796210000, items: [
  { mid: "3546879304403742", name: period === 1 ? "日榜作者" : "周榜作者", fans: 100000, delta: 10000, face: "https://i0.hdslb.com/bfs/face/test.jpg" },
  { mid: "946974", name: "影视飓风", fans: 19229169, delta: 5074 },
] }; }
async function fixture() {
  localStorage.clear();
  localStorage.setItem("mudu-overview-v1", JSON.stringify({ version: 1, mode: "sidebar", initialized: true, cards: [] }));
  const backend = { calls: [], surfaces: {}, fail: false, delay: false, pending: [], updated: null,
    async command(name, args) {
      this.calls.push({ name, args });
      if (name === "get_library") return { subscriptions: [{ id: 1, folder: "AI 与研究", title: "来源" }], counts: {} };
      if (name === "list_entries") { assert.notEqual(args.query.view, "bilibili-rank"); return { items: [], hasMore: false, cursor: null }; }
      if (name === "get_bilibili_rank") {
        if (this.fail) throw new Error("测试网络失败");
        if (this.delay) return new Promise(resolve => this.pending.push(() => resolve(result(args.period))));
        return result(args.period);
      }
      if (name === "open_external") return;
      throw new Error(`Unexpected ${name}`);
    },
  };
  globalThis.rankFixture = backend;
  const target = document.createElement("div"); document.body.append(target);
  const app = createClassComponent({ component: App, target });
  await settle();
  function click(label) { const button = [...target.querySelectorAll("button")].find(b => b.textContent.trim() === label || b.getAttribute("aria-label") === label || b.title === label); assert.ok(button, label); button.click(); }
  return { backend, target, click, close() { app.$destroy(); target.remove(); } };
}

test("sidebar places rank below all, removes topic navigation and opens the API page", async () => {
  const f = await fixture();
  try {
    const nav = [...f.target.querySelectorAll('nav[aria-label="内容视图"] button')].map(b => b.textContent.trim());
    assert.equal(nav[nav.indexOf("全部内容") + 1], "B站涨粉榜");
    assert.equal(f.target.querySelector('nav[aria-label="主题导航"]'), null);
    assert.ok(!f.target.querySelector(".sidebar").textContent.includes("主题空间"));
    f.click("B站涨粉榜"); await settle();
    assert.equal(f.target.querySelector('nav [aria-current="page"]').textContent.trim(), "B站涨粉榜");
    assert.match(f.target.querySelector("tbody").textContent, /日榜作者/);
    assert.match(f.target.querySelector("tbody").textContent, /11\.11%/);
    const listCalls = f.backend.calls.filter(c => c.name === "list_entries").length;
    await f.backend.updated(); await settle();
    assert.equal(f.backend.calls.filter(c => c.name === "list_entries").length, listCalls);
    f.target.querySelector('button[aria-label="打开 日榜作者 的B站主页"]').click(); await settle();
    assert.equal(f.backend.calls.at(-1).args.url, "https://space.bilibili.com/3546879304403742");
    const input = f.target.querySelector('input[aria-label="搜索 UP 主或 UID"]');
    input.value = "946974"; input.dispatchEvent(new dom.window.Event("input", { bubbles: true })); await settle();
    assert.equal(f.target.querySelectorAll("tbody tr").length, 1);
    assert.equal(f.target.querySelector("tbody .position").textContent, "02");
    f.click("全部内容"); await settle();
    assert.equal(f.target.querySelector('[aria-label="B站涨粉榜"]'), null);
    assert.equal(typeof f.backend.surfaces["fixture:child:EntryList.svelte"].onsearch, "function");
  } finally { f.close(); }
});

test("latest period wins rapid switches and refresh failure retains matching cached rows", async () => {
  const f = await fixture();
  try {
    f.click("B站涨粉榜"); await settle();
    f.backend.delay = true;
    f.click("周涨粉榜"); await settle();
    assert.equal(f.target.querySelector("tbody"), null);
    f.click("日涨粉榜"); await settle();
    assert.equal(f.backend.pending.length, 2);
    f.backend.pending[1](); await settle();
    f.backend.pending[0](); await settle();
    assert.match(f.target.querySelector("tbody").textContent, /日榜作者/);
    assert.ok(!f.target.querySelector("tbody").textContent.includes("周榜作者"));
    f.backend.fail = true; f.click("刷新榜单"); await settle();
    assert.match(f.target.querySelector('[role="alert"]').textContent, /测试网络失败/);
    assert.match(f.target.querySelector("tbody").textContent, /日榜作者/);
  } finally { f.close(); }
});

test("avatars use CDN images without a referrer and fall back when absent or broken", async () => {
  const f = await fixture();
  try {
    f.click("B站涨粉榜"); await settle();
    const img = f.target.querySelector("tbody .avatar img");
    assert.equal(img.src, "https://i0.hdslb.com/bfs/face/test.jpg");
    assert.equal(img.getAttribute("referrerpolicy"), "no-referrer");
    assert.equal(f.target.querySelectorAll("tbody .avatar")[1].textContent.trim(), "影");
    img.dispatchEvent(new dom.window.Event("error")); await settle();
    assert.equal(f.target.querySelector("tbody .avatar img"), null);
    assert.equal(f.target.querySelector("tbody .avatar").textContent.trim(), "日");
    assert.equal(f.target.querySelectorAll("tbody tr").length, 2);
  } finally { f.close(); }
});
