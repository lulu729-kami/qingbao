// Run with: node --test scripts/article-navigation.test.mjs
// TRANSLATION_TEST_DEPS may point at an external jsdom installation prefix.
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import test from "node:test";
import { enhanceJuyaNavigation, handleArticleLink } from "../src/lib/article-navigation.js";

const require = createRequire(process.env.TRANSLATION_TEST_DEPS
  ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json") : import.meta.url);
const { JSDOM } = require("jsdom");
const articleUrl = "https://daily.juya.uk/issues/2026-11-21/";

function fixture(html, { url = articleUrl, reducedMotion = false } = {}) {
  const dom = new JSDOM(`<!doctype html><html><body><div id="outside"></div><main class="reader"><div class="scroll"><article><div class="article-body">${html}</div></article></div></main></body></html>`, { url: "https://app.test/" });
  const root = dom.window.document.querySelector(".article-body");
  const pane = root.closest(".scroll");
  const scrolls = [];
  const external = [];
  pane.scrollTop = 50;
  pane.getBoundingClientRect = () => ({ top: 100 });
  pane.scrollTo = options => scrolls.push(options);
  dom.window.matchMedia = () => ({ matches: reducedMotion });
  dom.window.scrollTo = () => assert.fail("Must not scroll the application window");
  dom.window.HTMLElement.prototype.scrollIntoView = () => assert.fail("Must not scroll ancestors");
  for (const element of root.querySelectorAll("[id], a[name]")) element.getBoundingClientRect = () => ({ top: 600 });
  root.addEventListener("click", event => handleArticleLink(event, root, url, value => external.push(value)));
  return {
    dom, root, pane, scrolls, external,
    click(element) {
      assert.ok(element);
      const event = new dom.window.MouseEvent("click", { bubbles: true, cancelable: true });
      element.dispatchEvent(event);
      return event;
    },
    close() { dom.window.close(); },
  };
}

test("fragment navigation scrolls only the reader pane and focuses its prefixed target", () => {
  const view = fixture('<a href="#section"><span>目录</span></a><h3 id="mudu-content-section">正文</h3>');
  try {
    assert.equal(view.click(view.root.querySelector("a span")).defaultPrevented, true);
    assert.deepEqual(view.scrolls, [{ top: 538, behavior: "smooth" }]);
    assert.deepEqual(view.external, []);
    assert.equal(view.dom.window.document.activeElement.id, "mudu-content-section");
    assert.equal(view.dom.window.location.href, "https://app.test/");
  } finally { view.close(); }
});

test("same-document absolute links and encoded Unicode IDs navigate locally", () => {
  const view = fixture(`<a href="${articleUrl}#%E6%A8%A1%E5%9E%8B%E5%8F%91%E5%B8%83">模型</a><h3 id="mudu-content-模型发布">正文</h3>`, { reducedMotion: true });
  try {
    view.click(view.root.querySelector("a"));
    assert.deepEqual(view.scrolls, [{ top: 538, behavior: "auto" }]);
    assert.equal(view.external.length, 0);
  } finally { view.close(); }
});

test("empty hashes return to the article top; other documents and sources remain external", () => {
  const view = fixture(`<a href="#">顶部</a><a href="${articleUrl}#">绝对顶部</a><a href="https://daily.juya.uk/issues/2026-11-20/#s1">另一篇</a><a href="https://example.org/story#detail">出处</a><a href="?print=1#s1">不同查询</a>`);
  try {
    for (const anchor of view.root.querySelectorAll("a")) view.click(anchor);
    assert.deepEqual(view.scrolls, [{ top: 0, behavior: "smooth" }, { top: 0, behavior: "smooth" }]);
    assert.deepEqual(view.external, ["https://daily.juya.uk/issues/2026-11-20/#s1", "https://example.org/story#detail", `${articleUrl}?print=1#s1`]);
  } finally { view.close(); }
});

test("missing and malformed fragments cannot escape the article or fall back to external navigation", () => {
  const view = fixture('<a href="#outside">不存在的局部锚点</a><a href="#%E0%A4%A">坏编码</a><a href="javascript:alert(1)">危险链接</a><h3 id="safe">正文</h3>');
  try {
    for (const anchor of view.root.querySelectorAll("a")) assert.equal(view.click(anchor).defaultPrevented, true);
    assert.equal(view.scrolls.length, 0);
    assert.equal(view.external.length, 0);
    assert.equal(view.dom.window.document.getElementById("outside").hasAttribute("tabindex"), false);
  } finally { view.close(); }
});

test("fragment lookup supports named anchors and literal selector punctuation without selector interpolation", () => {
  const view = fixture('<a href="#named">旧式锚点</a><a name="named"></a><a href="#a%22%5D">特殊字符</a><h3>正文</h3>');
  try {
    const heading = view.root.querySelector("h3");
    heading.id = 'mudu-content-a"]';
    heading.getBoundingClientRect = () => ({ top: 600 });
    view.click(view.root.querySelector('a[href="#named"]'));
    view.click(view.root.querySelector('a[href="#a%22%5D"]'));
    assert.equal(view.scrolls.length, 2);
    assert.equal(view.external.length, 0);
  } finally { view.close(); }
});

test("entries without a permalink still support local fragments and absolute source links", () => {
  const view = fixture('<a href="#part">目录</a><h2 id="part">正文</h2><a href="https://example.org/source#detail">出处</a>', { url: "" });
  try {
    for (const anchor of view.root.querySelectorAll("a")) view.click(anchor);
    assert.equal(view.scrolls.length, 1);
    assert.deepEqual(view.external, ["https://example.org/source#detail"]);
  } finally { view.close(); }
});

const overviewHtml = `<h2>概览</h2><h3>产品</h3><ul>
  <li><strong>第四条新闻</strong> <a href="https://example.org/source"><span>↗</span></a> <code>#4</code></li>
  <li>没有详情 <code>#99</code></li>
  </ul><hr><h2>详情</h2><h3 id="mudu-content-unusual-id"><a href="https://example.org/source">第四条新闻</a> <code>#4</code></h3>
  <p>正文。</p><ul><li>正文中的普通列表 <code>#4</code></li></ul>`;

test("Juya overview titles, numbers and rows jump to the matching story while the source arrow stays external", () => {
  const view = fixture(overviewHtml);
  try {
    assert.equal(enhanceJuyaNavigation(view.root, articleUrl), 1);
    const row = view.root.querySelector("li");
    const title = row.querySelector("[data-mudu-jump-title]");
    assert.equal(title.textContent.trim(), "第四条新闻");
    assert.equal(title.getAttribute("href"), "#mudu-content-unusual-id");
    assert.equal(row.querySelector("code").parentElement.getAttribute("href"), "#mudu-content-unusual-id");
    const target = view.root.querySelector("#mudu-content-unusual-id");
    const returnLink = target.querySelector("code").parentElement;
    assert.equal(returnLink.getAttribute("href"), `#${row.id}`);
    view.click(title.querySelector("strong"));
    view.click(row.querySelector("code"));
    view.click(row);
    assert.equal(view.scrolls.length, 3);
    view.click(row.querySelector('a[href="https://example.org/source"] span'));
    assert.deepEqual(view.external, ["https://example.org/source"]);
    assert.equal(view.scrolls.length, 3);
    row.getBoundingClientRect = () => ({ top: 200 });
    view.click(returnLink);
    assert.deepEqual(view.scrolls.at(-1), { top: 138, behavior: "smooth" });
    assert.equal(view.root.querySelectorAll("li[data-mudu-article-target]").length, 1);
    const before = view.root.innerHTML;
    assert.equal(enhanceJuyaNavigation(view.root, articleUrl), 1);
    assert.equal(view.root.innerHTML, before, "enhancement must be idempotent");
    assert.equal(view.root.querySelector("a a"), null, "never nest anchor elements");
  } finally { view.close(); }
});

test("Juya old cached bodies without heading IDs receive stable local targets", () => {
  const view = fixture('<h2>概览</h2><ul><li>新闻 <code>#12</code></li></ul><h2>详情</h2><h3>新闻 <code>#12</code></h3><p>完整正文</p>');
  try {
    assert.equal(enhanceJuyaNavigation(view.root, articleUrl), 1);
    const heading = view.root.querySelector("h3");
    assert.equal(heading.id, "mudu-content-juya-news-12");
    heading.getBoundingClientRect = () => ({ top: 600 });
    view.click(view.root.querySelector("li code"));
    assert.equal(view.scrolls.length, 1);
    assert.equal(view.external.length, 0);
    const before = view.root.innerHTML;
    enhanceJuyaNavigation(view.root, articleUrl);
    assert.equal(view.root.innerHTML, before);
  } finally { view.close(); }
});

test("numbered-list enhancement is limited to Juya issue URLs", () => {
  for (const url of ["https://example.org/issues/2026-11-21/", "https://daily.juya.uk.evil.example/issues/2026-11-21/", "https://daily.juya.uk/", "https://daily.juya.uk:8443/issues/2026-11-21/"]) {
    const view = fixture(overviewHtml, { url });
    try {
      const before = view.root.innerHTML;
      assert.equal(enhanceJuyaNavigation(view.root, url), 0);
      assert.equal(view.root.innerHTML, before);
    } finally { view.close(); }
  }
});
