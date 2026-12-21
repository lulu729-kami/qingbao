// Run with: node --conditions=browser --test scripts/overview-integration.test.mjs
// TRANSLATION_TEST_DEPS may point at an external jsdom installation prefix.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { compile } from "svelte/compiler";
import { createCard, loadOverview, OVERVIEW_STORAGE_KEY, saveOverview } from "../src/lib/overview.js";

const require = createRequire(
  process.env.TRANSLATION_TEST_DEPS
    ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json")
    : import.meta.url,
);
const { JSDOM } = require("jsdom");
const appUrl = new URL("../src/App.svelte", import.meta.url).href;
const apiUrl = new URL("../src/lib/api.js", import.meta.url).href;

// Keep App and its real persistence module intact. Child surfaces expose their
// received props so these tests can exercise their public callbacks without
// duplicating card rendering or starting native browser windows.
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "lucide-svelte") return { url: "fixture:icons", shortCircuit: true };
    if (specifier.endsWith(".svelte") && context.parentURL === appUrl) {
      return { url: `fixture:component:${specifier.split("/").at(-1)}`, shortCircuit: true };
    }
    const result = nextResolve(specifier, context);
    return result.url === apiUrl ? { url: "fixture:api", shortCircuit: true } : result;
  },
  load(url, context, nextLoad) {
    if (url === "fixture:icons") {
      return {
        format: "module", shortCircuit: true,
        source: `const Icon = () => {};
          export { Icon as BookOpen, Icon as Clock3, Icon as Inbox, Icon as LayoutGrid,
            Icon as Moon, Icon as PanelLeft, Icon as Settings2, Icon as Star, Icon as Sun, Icon as Video };`,
      };
    }
    if (url === "fixture:api") {
      return {
        format: "module", shortCircuit: true,
        source: `export const desktop = true;
          export const command = (...args) => globalThis.overviewFixture.command(...args);
          export const errorMessage = error => error.message || String(error);
          export async function subscribeToLibrary(callback) {
            const fixture = globalThis.overviewFixture;
            fixture.libraryUpdated = callback;
            return () => { fixture.libraryUpdated = null; };
          }`,
      };
    }
    if (url.startsWith("fixture:component:")) {
      const name = url.slice("fixture:component:".length);
      return {
        format: "module", shortCircuit: true,
        source: `export default function ChildSurface(anchor, props) {
          globalThis.overviewFixture.surfaces[${JSON.stringify(name)}] = props;
        }`,
      };
    }
    if (url === appUrl) {
      const filename = fileURLToPath(url);
      return {
        format: "module", shortCircuit: true,
        source: compile(readFileSync(filename, "utf8"), { filename, generate: "client" }).js.code,
      };
    }
    return nextLoad(url, context);
  },
});

const dom = new JSDOM("<!doctype html><html><body></body></html>", { url: "http://app.local/" });
for (const name of ["window", "document", "navigator", "Node", "Element", "HTMLElement", "Text", "Comment", "localStorage"]) {
  Object.defineProperty(globalThis, name, { value: dom.window[name], configurable: true });
}
const { createClassComponent } = await import("svelte/legacy");
const { flushSync } = await import("svelte");
const { default: App } = await import("../src/App.svelte");

async function settle() {
  for (let count = 0; count < 8; count++) {
    flushSync();
    await new Promise(setImmediate);
  }
}

function subscription(id, title = `订阅 ${id}`) {
  return { id, title, kind: "rss", folder: "测试", unreadCount: 1, linkOnly: false };
}

async function fixture({ saved = null, subscriptions = [subscription(11), subscription(22)], delayEntry = false } = {}) {
  localStorage.clear();
  document.documentElement.className = "dark";
  if (saved) saveOverview(saved, localStorage);
  else saveOverview({ version: 1, mode: "overview", initialized: false, cards: [] }, localStorage);
  const backend = {
    surfaces: {}, calls: [], libraryUpdated: null,
    library: { subscriptions, counts: { all: 12, unread: 6, starred: 2, later: 1 } },
    async command(name, args) {
      this.calls.push({ name, args });
      if (name === "get_library") return structuredClone(this.library);
      if (name === "list_entries") return { items: [], cursor: null, hasMore: false };
      if (name === "get_entry") {
        const full = {
          id: args.id, subscriptionId: 22, title: "测试文章", contentHtml: "<p>正文</p>", read: true,
        };
        if (delayEntry) return new Promise(resolve => { this.finishEntry = () => resolve(full); });
        return full;
      }
      if (name === "add_subscription") {
        const source = subscription(33, "新添加的消息源");
        this.library.subscriptions.push(source);
        return source;
      }
      if (name === "refresh_subscription" || name === "update_entry_state") return;
      if (name === "refresh_all") return { updated: 1, failed: 0 };
      throw new Error(`Unexpected command: ${name}`);
    },
  };
  globalThis.overviewFixture = backend;
  const target = document.createElement("div");
  document.body.append(target);
  let app;
  function mount() {
    app = createClassComponent({ component: App, target, props: {} });
  }
  mount();
  await settle();
  return {
    backend, target,
    surface(name) { return backend.surfaces[`${name}.svelte`]; },
    async mode(label) {
      const button = [...target.querySelectorAll(".display-modes button")].find(node => node.textContent.trim() === label);
      assert.ok(button, `Mode button ${label} exists`);
      button.click();
      await settle();
    },
    async remount() { app.$destroy(); mount(); await settle(); },
    close() { app.$destroy(); target.remove(); },
  };
}

test("initial library seeds cards once; saved order and mode survive refresh and a new App instance", async () => {
  const view = await fixture();
  try {
    const initial = view.surface("Overview").cards;
    assert.deepEqual(initial.map(card => [card.view, card.subscriptionId]), [
      ["unread", null], ["all", 11], ["all", 22],
    ]);
    assert.equal(loadOverview(localStorage).initialized, true);
    const changed = [initial[2], initial[0]];
    view.surface("Overview").oncardschange(changed);
    await settle();
    const expectedIds = changed.map(card => card.id);
    view.backend.library.subscriptions.push(subscription(44));
    await view.backend.libraryUpdated();
    await settle();
    assert.deepEqual(view.surface("Overview").cards.map(card => card.id), expectedIds);
    await view.mode("侧边栏");
    assert.equal(loadOverview(localStorage).mode, "sidebar");
    await view.remount();
    assert.equal(view.target.querySelector('.display-modes button[aria-pressed="true"]').textContent.trim(), "侧边栏");
    await view.mode("总览");
    assert.deepEqual(view.surface("Overview").cards.map(card => card.id), expectedIds);
  } finally { view.close(); }
});

test("opening a card article selects its source and media filter; returning home hides the native reader", async () => {
  const view = await fixture();
  try {
    const card = createCard({ subscriptionId: 22, view: "all", mediaType: "article" });
    view.surface("Overview").onopen({ id: 91, subscriptionId: 22, linkOnly: false }, card);
    await settle();
    assert.equal(loadOverview(localStorage).mode, "sidebar");
    assert.equal(view.surface("Sidebar").subscriptionId, 22);
    assert.equal(view.surface("EntryList").mediaType, "article");
    assert.equal(view.surface("Reader").entry.id, 91);
    assert.equal(view.surface("Reader").overlayOpen, false);
    const query = view.backend.calls.filter(call => call.name === "list_entries").at(-1).args.query;
    assert.equal(query.subscriptionId, 22);
    assert.equal(query.mediaType, "article");
    assert.equal(query.search, "");
    await view.mode("总览");
    assert.equal(view.surface("Reader").overlayOpen, true);
    assert.equal(view.surface("Reader").entry.id, 91);
    assert.equal(view.target.querySelector(".app-shell").inert, true);
    await view.mode("侧边栏");
    assert.equal(view.surface("Reader").overlayOpen, false);
    assert.equal(view.surface("Reader").entry.id, 91);
  } finally { view.close(); }
});

test("an intentionally empty home stays empty after restart, and adding a subscription pins its card", async () => {
  const view = await fixture({
    saved: { version: 1, initialized: true, mode: "overview", cards: [] },
  });
  try {
    assert.equal(view.surface("Overview").cards.length, 0);
    await view.remount();
    assert.equal(view.surface("Overview").cards.length, 0);
    view.surface("Overview").onaddsubscription();
    await settle();
    assert.equal(view.surface("AddSubscriptionDialog").open, true);
    assert.equal(view.surface("Reader").overlayOpen, true);
    await view.surface("AddSubscriptionDialog").onsubmit({ preventDefault() {} });
    await settle();
    const saved = loadOverview(localStorage);
    assert.equal(saved.mode, "overview");
    assert.deepEqual(saved.cards.map(card => card.subscriptionId), [33]);
    assert.equal(view.surface("AddSubscriptionDialog").open, false);
    assert.equal(view.surface("Overview").cards[0].subscriptionId, 33);
    assert.ok(localStorage.getItem(OVERVIEW_STORAGE_KEY));
  } finally { view.close(); }
});

test("changing a card view cancels a pending article and clears its loading state", async () => {
  const view = await fixture({ delayEntry: true });
  try {
    view.surface("Overview").onopen(
      { id: 91, subscriptionId: 22, linkOnly: false },
      createCard({ subscriptionId: 22 }),
    );
    await settle();
    assert.equal(view.surface("Reader").detailLoading, true);
    assert.equal(typeof view.backend.finishEntry, "function");
    await view.mode("总览");
    view.surface("Overview").onopenview(createCard({ subscriptionId: 11 }));
    await settle();
    assert.equal(view.surface("Sidebar").subscriptionId, 11);
    assert.equal(view.surface("Reader").detailLoading, false);
    assert.equal(view.surface("Reader").entry, null);
    view.backend.finishEntry();
    await settle();
    assert.equal(view.surface("Reader").entry, null);
    assert.equal(view.surface("Reader").detailLoading, false);
    assert.equal(view.surface("Sidebar").subscriptionId, 11);
  } finally { view.close(); }
});

