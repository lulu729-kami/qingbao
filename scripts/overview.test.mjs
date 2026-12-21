// Run with: node --test scripts/overview.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import {
  OVERVIEW_STORAGE_KEY,
  createCard,
  loadOverview,
  moveCard,
  saveOverview,
} from "../src/lib/overview.js";

function memoryStorage(initial = null) {
  const entries = new Map(initial === null ? [] : [[OVERVIEW_STORAGE_KEY, initial]]);
  return {
    getItem: key => entries.get(key) ?? null,
    setItem: (key, value) => entries.set(key, value),
  };
}

test("a new profile starts in overview mode and its defaults are not shared", () => {
  const storage = memoryStorage();
  const layout = loadOverview(storage);
  assert.deepEqual(layout, { version: 1, mode: "overview", initialized: false, cards: [] });
  layout.cards.push(createCard());
  assert.equal(loadOverview(storage).cards.length, 0);
});

test("subscription and message-view cards get independent stable IDs", () => {
  const source = createCard({ subscriptionId: 25, mediaType: "video" });
  const view = createCard({ view: "starred" });
  assert.deepEqual({ ...source, id: "id" }, {
    id: "id", type: "subscription", subscriptionId: 25, view: "all", mediaType: "video",
  });
  assert.deepEqual({ ...view, id: "id" }, {
    id: "id", type: "view", subscriptionId: null, view: "starred", mediaType: "",
  });
  assert.notEqual(source.id, view.id);
});

test("reordering persists across a fresh load with selected mode and all filters", () => {
  const storage = memoryStorage();
  const first = createCard({ subscriptionId: 1 });
  const second = createCard({ subscriptionId: 2, mediaType: "audio" });
  const third = createCard({ view: "later", mediaType: "article" });
  const original = [first, second, third];
  const reordered = moveCard(original, third.id, first.id);
  assert.deepEqual(original, [first, second, third]);
  assert.deepEqual(reordered, [third, first, second]);
  const layout = { version: 1, mode: "sidebar", initialized: true, cards: reordered };
  assert.equal(saveOverview(layout, storage), true);
  assert.deepEqual(loadOverview(storage), layout);
});

test("moving before or after a target works in both directions and ignores stale IDs", () => {
  const cards = Array.from({ length: 4 }, () => createCard());
  const [a, b, c, d] = cards;
  assert.deepEqual(moveCard(cards, a.id, c.id), [b, a, c, d]);
  assert.deepEqual(moveCard(cards, a.id, c.id, "after"), [b, c, a, d]);
  assert.deepEqual(moveCard(cards, d.id, b.id), [a, d, b, c]);
  assert.deepEqual(moveCard(cards, d.id, b.id, "after"), [a, b, d, c]);
  assert.equal(moveCard(cards, a.id, a.id), cards);
  assert.equal(moveCard(cards, "deleted", b.id), cards);
  assert.equal(moveCard(cards, a.id, "deleted"), cards);
  assert.equal(moveCard(cards, a.id, b.id), cards);
});

test("an intentionally empty home stays empty instead of being seeded again", () => {
  const storage = memoryStorage();
  assert.equal(saveOverview({ version: 1, mode: "overview", initialized: true, cards: [] }, storage), true);
  assert.deepEqual(loadOverview(storage), { version: 1, mode: "overview", initialized: true, cards: [] });
});

test("corrupt and unsupported layouts safely return an uninitialized home", () => {
  for (const data of ["broken json", "null", "[]", '"text"', '{"version":2,"cards":[]}']) {
    assert.deepEqual(loadOverview(memoryStorage(data)), {
      version: 1, mode: "overview", initialized: false, cards: [],
    });
  }
});

test("malformed cards are isolated while valid cards and their order survive", () => {
  const card = createCard({ subscriptionId: 9 });
  const another = createCard({ view: "unread" });
  const storage = memoryStorage(JSON.stringify({
    version: 1,
    mode: "unknown",
    initialized: true,
    cards: [null, card, { ...card }, { ...card, id: "negative", subscriptionId: -1 },
      { ...card, id: "fraction", subscriptionId: 1.5 },
      { ...card, id: "unsafe", subscriptionId: Number.MAX_SAFE_INTEGER + 1 },
      { ...card, id: "wrong", type: "webpage" },
      { ...card, id: " " },
      { ...another, view: "bad", mediaType: "bad", subscriptionId: 42 }],
  }));
  assert.deepEqual(loadOverview(storage), {
    version: 1,
    mode: "overview",
    initialized: true,
    cards: [card, { ...another, view: "all", mediaType: "" }],
  });
});

test("large layouts save without truncating cards or altering IDs", () => {
  const storage = memoryStorage();
  const cards = Array.from({ length: 2500 }, (_, index) => createCard({ subscriptionId: index + 1 }));
  const layout = { version: 1, mode: "overview", initialized: true, cards };
  assert.equal(new Set(cards.map(card => card.id)).size, cards.length);
  assert.equal(saveOverview(layout, storage), true);
  assert.deepEqual(loadOverview(storage).cards, cards);
});

test("unavailable or full storage does not crash the app and reports failed saves", () => {
  const denied = {
    getItem() { throw new Error("access denied"); },
    setItem() { throw new Error("quota exceeded"); },
  };
  assert.equal(loadOverview(denied).initialized, false);
  assert.equal(saveOverview({ version: 1, mode: "overview", initialized: true, cards: [] }, denied), false);
});
