// Run with: node --conditions=browser --test scripts/source-dialog.test.mjs
// TRANSLATION_TEST_DEPS may point at an external jsdom installation prefix.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { compile } from "svelte/compiler";

const require = createRequire(
  process.env.TRANSLATION_TEST_DEPS
    ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json")
    : import.meta.url,
);
const { JSDOM } = require("jsdom");
const apiUrl = new URL("../src/lib/api.js", import.meta.url).href;

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "lucide-svelte") return { url: "mock:icons", shortCircuit: true };
    if (specifier === "@tauri-apps/api/event") return { url: "mock:events", shortCircuit: true };
    // Source-form tests do not depend on the separately developed overview.
    // Resolve before touching disk so its component need not exist yet.
    if (specifier.endsWith("/Overview.svelte")) return { url: "mock:overview", shortCircuit: true };
    const result = nextResolve(specifier, context);
    return result.url === apiUrl ? { url: "mock:api", shortCircuit: true } : result;
  },
  load(url, context, nextLoad) {
    if (url === "mock:icons") return {
      format: "module", shortCircuit: true,
      source: `const Icon = () => {};
        export { Icon as AlertCircle, Icon as ArrowLeft, Icon as ArrowRight, Icon as ArrowUpRight, Icon as Layers3, Icon as Rows3, Icon as Grid2X2, Icon as CircleCheck, Icon as RotateCcw, Icon as SlidersHorizontal,
          Icon as BookOpen, Icon as Check, Icon as CheckCheck, Icon as ChevronDown,
          Icon as Clock3, Icon as Compass, Icon as Database, Icon as Download,
          Icon as ExternalLink, Icon as Flame, Icon as Github, Icon as Headphones,
          Icon as Inbox, Icon as Languages, Icon as LayoutGrid, Icon as LoaderCircle, Icon as Monitor,
          Icon as Moon, Icon as Newspaper, Icon as PanelLeft, Icon as Play, Icon as Plus,
          Icon as RefreshCw, Icon as Rss, Icon as Search, Icon as Settings2,
          Icon as Star, Icon as Sun, Icon as Trash2, Icon as Upload,
          Icon as Video, Icon as X };`,
    };
    if (url === "mock:api") return {
      format: "module", shortCircuit: true,
      source: `export const desktop = true;
        export const command = (...args) => globalThis.sourceNative.command(...args);
        export const errorMessage = error => error.message;
        export async function subscribeToLibrary() { return () => {}; }`,
    };
    if (url === "mock:events") return {
      format: "module", shortCircuit: true,
      source: "export async function listen() { return () => {}; }",
    };
    if (url === "mock:overview") return {
      format: "module", shortCircuit: true,
      source: "export default function Overview() {}",
    };
    if (url.endsWith(".svelte")) {
      const filename = fileURLToPath(url);
      return {
        format: "module", shortCircuit: true,
        source: compile(readFileSync(filename, "utf8"), { filename, generate: "client" }).js.code,
      };
    }
    return nextLoad(url, context);
  },
});

const dom = new JSDOM("<!doctype html><html><body></body></html>", { url: "https://app.test/" });
for (const name of [
  "window", "document", "navigator", "localStorage", "Node", "Element", "HTMLElement",
  "HTMLInputElement", "HTMLSelectElement", "HTMLMediaElement", "Text", "Comment", "MutationObserver",
]) {
  Object.defineProperty(globalThis, name, { value: dom.window[name], configurable: true });
}
globalThis.requestAnimationFrame = callback => setTimeout(callback, 0);
globalThis.cancelAnimationFrame = clearTimeout;
globalThis.ResizeObserver = class { observe() {} disconnect() {} };

const { createClassComponent } = await import("svelte/legacy");
const { flushSync } = await import("svelte");
const { default: AddSubscriptionDialog } = await import("../src/lib/components/AddSubscriptionDialog.svelte");
const { default: App } = await import("../src/App.svelte");

async function settle() {
  for (let count = 0; count < 6; count++) {
    flushSync();
    await new Promise(setImmediate);
  }
}

async function mount(component, props = {}) {
  const target = document.createElement("div");
  document.body.append(target);
  const view = createClassComponent({ component, target, props });
  await settle();
  return {
    target,
    tab(label) {
      const button = [...target.querySelectorAll('[role="tab"]')]
        .find(item => item.textContent.trim() === label);
      assert.ok(button, `Missing tab: ${label}`);
      button.click();
    },
    change(selector, value) {
      const field = target.querySelector(selector);
      assert.ok(field, `Missing field: ${selector}`);
      field.value = value;
      field.dispatchEvent(new dom.window.Event(field.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
    },
    submit() {
      target.querySelector("form").dispatchEvent(new dom.window.Event("submit", { bubbles: true, cancelable: true }));
    },
    async update(next) { view.$set(next); await settle(); },
    close() { view.$destroy(); target.remove(); },
  };
}

async function appFixture({ failAdd = false, delayAdd = false } = {}) {
  const native = {
    calls: [],
    async command(name, args = {}) {
      this.calls.push({ name, args });
      if (name === "get_library") return { subscriptions: [], counts: { all: 0, unread: 0, starred: 0, later: 0 } };
      if (name === "list_entries") return { items: [], cursor: null, hasMore: false };
      if (name === "add_subscription") {
        if (delayAdd) await new Promise(resolve => { this.finishAdd = resolve; });
        if (failAdd) throw new Error("测试来源暂时不可用");
        return { id: 1, ...args.input };
      }
      return undefined;
    },
    latestInput() { return this.calls.filter(call => call.name === "add_subscription").at(-1)?.args.input; },
  };
  globalThis.sourceNative = native;
  localStorage.setItem("mudu-overview-v1", JSON.stringify({
    version: 1, mode: "sidebar", initialized: true, cards: [],
  }));
  const view = await mount(App);
  return {
    ...view,
    native,
    async openManual() {
      view.target.querySelector(".sidebar .add-source").click();
      await settle();
      view.tab("手动添加");
      await settle();
    },
  };
}

test("recommended GitHub discovery separates the search prefix and submits the correct provider", async () => {
  localStorage.clear();
  const view = await appFixture({ failAdd: true });
  try {
    view.target.querySelector(".sidebar .add-source").click();
    await settle();
    view.target.querySelector('button[aria-label="选择 GitHub · 项目发现"]').click();
    await settle();
    assert.equal(view.target.querySelector("#github-mode").value, "search");
    assert.equal(view.target.querySelector("#source-url").value, "is:public");
    assert.match(view.target.textContent, /不是 Trending/);
    assert.equal(view.target.querySelector('.kind-tabs [aria-selected="true"]').textContent.trim(), "GitHub 项目");
    view.submit();
    await settle();
    assert.deepEqual(view.native.latestInput(), {
      url: "search:is:public", kind: "github", title: "GitHub · 项目发现",
      folder: "项目更新", rsshubUrl: null, apiBaseUrl: null,
      allowPrivateNetwork: false, linkOnly: true,
    });
  } finally { view.close(); }
});

test("Juya daily preset submits its display page through the existing RSS form for full-text reading", async () => {
  localStorage.clear();
  const view = await appFixture({ failAdd: true });
  try {
    view.target.querySelector(".sidebar .add-source").click();
    await settle();
    view.target.querySelector('button[aria-label="选择 橘鸦 AI 早报"]').click();
    await settle();
    assert.equal(view.target.querySelector('.kind-tabs [aria-selected="true"]').textContent.trim(), "网站 / RSS");
    assert.equal(view.target.querySelector("#source-url").value, "https://www.bilibili.com/toy/juya-ai-daily/index.html");
    assert.equal(view.target.querySelector("#rsshub-url"), null);
    assert.equal(view.target.querySelector("#newsnow-url"), null);
    assert.equal(view.target.querySelectorAll('.check-row input[type="checkbox"]')[1].checked, false);
    assert.match(view.target.querySelector(".source-note").textContent, /全文 RSS/);
    view.submit();
    await settle();
    assert.deepEqual(view.native.latestInput(), {
      url: "https://www.bilibili.com/toy/juya-ai-daily/index.html", kind: "rss", title: "橘鸦 AI 早报",
      folder: "AI 与研究", rsshubUrl: null, apiBaseUrl: null,
      allowPrivateNetwork: false, linkOnly: false,
    });
  } finally { view.close(); }
});

test("NewsHub presets submit the right topic and distinguish full daily pages from summaries", async () => {
  for (const daily of [true, false]) {
    localStorage.clear();
    const view = await appFixture({ failAdd: true });
    try {
      view.target.querySelector(".sidebar .add-source").click();
      await settle();
      const title = `NewsHub · 开发依赖${daily ? "日报" : "精选"}`;
      view.target.querySelector(`button[aria-label="选择 ${title}"]`).click();
      await settle();
      assert.equal(view.target.querySelector('.kind-tabs [aria-selected="true"]').textContent.trim(), "网站 / RSS");
      assert.equal(view.target.querySelector("#rsshub-url"), null);
      assert.equal(view.target.querySelectorAll('.check-row input[type="checkbox"]')[1].checked, daily);
      if (daily) assert.match(view.target.querySelector(".source-note").textContent, /只含导语/);
      view.submit();
      await settle();
      assert.deepEqual(view.native.latestInput(), {
        url: daily ? "https://wqu.guru/feed/daily.xml?topic=ship" : "https://wqu.guru/feed.xml?topic=ship",
        kind: "rss", title, folder: "开发依赖", rsshubUrl: null, apiBaseUrl: null,
        allowPrivateNetwork: false, linkOnly: daily,
      });
    } finally { view.close(); }
  }
});

test("six source types expose the correct controls, boards, defaults and GitHub modes", async () => {
  const view = await mount(AddSubscriptionDialog, { open: true, desktop: true, mode: "manual" });
  try {
    assert.equal(view.target.querySelectorAll('.kind-tabs [role="tab"]').length, 6);
    view.tab("RSSHub"); await settle();
    assert.ok(view.target.querySelector("#rsshub-url"));
    assert.equal(view.target.querySelector("#newsnow-url"), null);
    view.tab("B 站 UP 主"); await settle();
    assert.match(view.target.querySelector("#source-url").placeholder, /UID/);
    assert.ok(view.target.querySelector("#rsshub-url"));
    view.tab("GitHub 项目"); await settle();
    assert.equal(view.target.querySelector("#github-mode").value, "releases");
    assert.equal(view.target.querySelector("#rsshub-url"), null);
    view.change("#source-url", "tauri-apps/tauri");
    view.change("#source-title", "旧名称");
    view.change("#github-mode", "search"); await settle();
    assert.equal(view.target.querySelector("#source-url").value, "is:public");
    assert.equal(view.target.querySelector("#source-title").value, "");
    assert.match(view.target.querySelector("#source-url").placeholder, /is:public/);
    view.change("#github-mode", "releases"); await settle();
    assert.match(view.target.querySelector("#source-url").placeholder, /tauri-apps/);
    await view.update({ busy: true });
    assert.ok(view.target.querySelector("#github-mode").matches(":disabled"));
    await view.update({ busy: false });
    view.tab("Hacker News"); await settle();
    assert.deepEqual([...view.target.querySelectorAll("#source-url option")].map(option => option.value), ["top", "new", "best", "ask", "show", "job"]);
    assert.equal(view.target.querySelector("#source-url").value, "top");
    view.change("#source-url", "show"); await settle();
    assert.equal(view.target.querySelector("#source-url").value, "show");
    assert.equal(view.target.querySelectorAll('.check-row input[type="checkbox"]')[1].checked, true);
    view.tab("热榜聚合"); await settle();
    assert.deepEqual([...view.target.querySelectorAll("#source-url option")].map(option => option.value), ["zhihu", "weibo", "baidu", "bilibili-hot-search"]);
    assert.equal(view.target.querySelector("#source-url").value, "zhihu");
    assert.ok(view.target.querySelector("#newsnow-url"));
    view.tab("网站 / RSS"); await settle();
    assert.equal(view.target.querySelector("#source-url").value, "");
    assert.equal(view.target.querySelector("#newsnow-url"), null);
    assert.equal(view.target.querySelectorAll('.check-row input[type="checkbox"]')[1].checked, false);
  } finally { view.close(); }
});

test("NewsNow and RSSHub instances stay separate in the submitted payload and saved preferences", async () => {
  localStorage.clear();
  localStorage.setItem("mudu-rsshub-url", "https://feeds.example/rsshub");
  localStorage.setItem("mudu-newsnow-url", "https://news.example/reader");
  const view = await appFixture();
  try {
    await view.openManual();
    view.tab("热榜聚合"); await settle();
    assert.equal(view.target.querySelector("#newsnow-url").value, "https://news.example/reader");
    view.change("#source-url", "weibo");
    view.change("#newsnow-url", "https://other-news.example/subpath");
    await settle(); view.submit(); await settle();
    assert.equal(view.native.latestInput().kind, "newsnow");
    assert.equal(view.native.latestInput().url, "weibo");
    assert.equal(view.native.latestInput().rsshubUrl, null);
    assert.equal(view.native.latestInput().apiBaseUrl, "https://other-news.example/subpath");
    assert.equal(localStorage.getItem("mudu-rsshub-url"), "https://feeds.example/rsshub");
    assert.equal(localStorage.getItem("mudu-newsnow-url"), "https://other-news.example/subpath");
    await view.openManual();
    view.tab("RSSHub"); await settle();
    assert.equal(view.target.querySelector("#rsshub-url").value, "https://feeds.example/rsshub");
    view.change("#source-url", "/v2ex/topics/hot");
    await settle(); view.submit(); await settle();
    assert.equal(view.native.latestInput().kind, "rsshub");
    assert.equal(view.native.latestInput().rsshubUrl, "https://feeds.example/rsshub");
    assert.equal(view.native.latestInput().apiBaseUrl, null);
    assert.equal(localStorage.getItem("mudu-newsnow-url"), "https://other-news.example/subpath");
  } finally { view.close(); }
});

test("pending submission disables native selects and provider switching, then restores them on failure", async () => {
  localStorage.clear();
  const view = await appFixture({ delayAdd: true, failAdd: true });
  try {
    await view.openManual();
    view.tab("热榜聚合"); await settle();
    view.submit(); await settle();
    assert.equal(typeof view.native.finishAdd, "function");
    assert.ok(view.target.querySelector("#source-url").matches(":disabled"));
    assert.ok(view.target.querySelector("#newsnow-url").matches(":disabled"));
    assert.ok([...view.target.querySelectorAll('.kind-tabs [role="tab"]')].every(button => button.matches(":disabled")));
    view.native.finishAdd(); await settle();
    assert.equal(view.target.querySelector("#source-url").matches(":disabled"), false);
    assert.match(view.target.querySelector(".alert").textContent, /测试来源暂时不可用/);
    view.tab("GitHub 项目"); await settle();
    assert.equal(view.target.querySelector(".alert"), null);
  } finally {
    view.native.finishAdd?.();
    view.close();
  }
});
