import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src-tauri/src/local_hardening.js", import.meta.url), "utf8");
const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));

function page(label) {
  const context = vm.createContext({
    window: { __TAURI_INTERNALS__: { metadata: { currentWebview: { label } } } },
  });
  vm.runInContext(script, context);
  return context;
}

test("local application keeps prototype protection", () => {
  const context = page("main");
  assert.equal(vm.runInContext("Object.isFrozen(Object.prototype)", context), true);
  assert.throws(() => vm.runInContext("'use strict'; Object.prototype.injected = true", context));
});

test("embedded websites can initialize object toString methods", () => {
  const context = page("site-embed");
  assert.equal(vm.runInContext("Object.isFrozen(Object.prototype)", context), false);
  assert.equal(vm.runInContext("'use strict'; const value = {}; value.toString = () => 'ready'; String(value)", context), "ready");
});

test("other remote webviews keep normal browser semantics", () => {
  const context = page("bilibili-example");
  assert.equal(vm.runInContext("Object.isFrozen(Object.prototype)", context), false);
});

test("prototype protection is not applied globally before scoped initialization", () => {
  assert.equal(config.app.security.freezePrototype, false);
});
