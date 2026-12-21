const CONTENT_ID_PREFIX = "mudu-content-";

/** @param {string} value */
function decodeFragment(value) {
  try { return decodeURIComponent(value); } catch { return null; }
}

/** @param {HTMLElement} root @param {string} fragment */
function findTarget(root, fragment) {
  const decoded = decodeFragment(fragment);
  if (decoded == null) return null;
  const candidates = new Set([decoded, `${CONTENT_ID_PREFIX}${decoded}`]);
  // Compare attribute values, never interpolate an untrusted fragment into a
  // selector, and never search outside the current article.
  return [...root.querySelectorAll("[id], a[name]")].find(element =>
    candidates.has(element.id) || candidates.has(element.getAttribute("name")),
  ) || null;
}

/** @param {HTMLElement} root @param {Element | null} target */
function scrollArticle(root, target) {
  const pane = /** @type {HTMLElement | null} */ (root.closest(".scroll"));
  if (!pane) return;
  const top = target
    ? Math.max(0, pane.scrollTop + target.getBoundingClientRect().top - pane.getBoundingClientRect().top - 12)
    : 0;
  const reduceMotion = root.ownerDocument.defaultView?.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  pane.scrollTo({ top, behavior: reduceMotion ? "auto" : "smooth" });
  if (target instanceof root.ownerDocument.defaultView.HTMLElement) {
    if (!target.hasAttribute("tabindex")) target.setAttribute("tabindex", "-1");
    target.focus({ preventScroll: true });
  }
}

/**
 * Keep article fragments in the reader's own scrolling pane. Return true only
 * when the click belongs to a link or an enhanced overview row in this article.
 * @param {MouseEvent} event
 * @param {HTMLElement | null} root
 * @param {string} articleUrl
 * @param {(url: string) => void} [onexternal]
 */
export function handleArticleLink(event, root, articleUrl, onexternal) {
  if (!root) return false;
  const eventTarget = /** @type {Node | null} */ (event.target);
  const clicked = /** @type {Element | null} */ (
    eventTarget?.nodeType === 1 ? eventTarget : eventTarget?.parentElement
  );
  const anchor = clicked?.closest("a");
  const row = clicked?.closest("li[data-mudu-article-target]");
  if ((!anchor || !root.contains(anchor)) && (!row || !root.contains(row))) return false;
  const href = anchor && root.contains(anchor)
    ? anchor.getAttribute("href")
    : `#${encodeURIComponent(row.getAttribute("data-mudu-article-target"))}`;
  if (href == null) return false;
  event.preventDefault();
  if (href.trim().startsWith("#")) {
    const fragment = href.trim().slice(1);
    if (!fragment) scrollArticle(root, null);
    else {
      const target = findTarget(root, fragment);
      if (target) scrollArticle(root, target);
    }
    return true;
  }
  let destination;
  let source;
  try { source = new URL(articleUrl); } catch { /* Some RSS entries have no permalink. */ }
  try {
    destination = new URL(href, source?.href);
  } catch { return true; }
  if (!["http:", "https:"].includes(destination.protocol) || destination.username || destination.password) return true;
  const sameDocument = source && destination.origin === source.origin &&
    destination.pathname === source.pathname && destination.search === source.search;
  if (href.includes("#") && sameDocument) {
    const fragment = destination.hash.slice(1);
    if (!fragment) {
      scrollArticle(root, null);
    } else {
      const target = findTarget(root, fragment);
      if (target) scrollArticle(root, target);
    }
    return true;
  }
  onexternal?.(destination.href);
  return true;
}

/** @param {string} articleUrl */
function isJuyaIssue(articleUrl) {
  try {
    const url = new URL(articleUrl);
    return url.protocol === "https:" && url.hostname === "daily.juya.uk" && !url.port &&
      !url.username && !url.password && /^\/issues\/\d{4}-\d{2}-\d{2}\/?$/.test(url.pathname);
  } catch { return false; }
}

/** @param {Element} node */
function itemNumber(node) {
  return [...node.querySelectorAll("code")].map(code => ({
    code,
    match: /^#([1-9]\d*)$/.exec(code.textContent.trim()),
  })).find(item => item.match);
}

/** @param {HTMLElement} root @param {HTMLElement} node @param {string} fallback */
function targetId(root, node, fallback) {
  const existing = [...root.querySelectorAll("[id]")];
  if (node.id && existing.filter(element => element.id === node.id).length === 1) return node.id;
  let id = fallback;
  for (let suffix = 2; existing.some(element => element !== node && element.id === id); suffix++) id = `${fallback}-${suffix}`;
  node.id = id;
  return id;
}

/** @param {HTMLElement} code @param {string} id @param {string} label */
function linkNumber(code, id, label) {
  const parent = code.parentElement;
  const anchor = parent?.tagName === "A" ? parent : code.ownerDocument.createElement("a");
  if (anchor !== parent) {
    code.before(anchor);
    anchor.append(code);
  }
  anchor.setAttribute("href", `#${encodeURIComponent(id)}`);
  anchor.setAttribute("aria-label", label);
  anchor.classList.add("article-jump");
}

/**
 * Juya's RSS carries the complete text but omits the Toy page's navigation JS.
 * Rebuild semantic links by its explicit #N markers, including old cached HTML
 * whose heading IDs were stripped, without touching the separate source links.
 * @param {HTMLElement | null} root
 * @param {string} articleUrl
 */
export function enhanceJuyaNavigation(root, articleUrl) {
  if (!root || !isJuyaIssue(articleUrl)) return 0;
  const details = new Map();
  let firstDetail;
  for (const heading of root.querySelectorAll("h3")) {
    const item = itemNumber(heading);
    if (!item) continue;
    const number = item.match[1];
    if (details.has(number)) continue;
    details.set(number, { heading, code: item.code });
    firstDetail ||= heading;
  }
  if (!firstDetail) return 0;
  let linked = 0;
  for (const row of root.querySelectorAll("li")) {
    // Only the overview precedes the first detailed news heading. Lists inside
    // the detailed stories must remain ordinary article content.
    if (!(row.compareDocumentPosition(firstDetail) & 4)) continue;
    const item = itemNumber(row);
    if (!item || item.code.closest("li") !== row) continue;
    const number = item.match[1];
    const detail = details.get(number);
    if (!detail) continue;
    const detailId = targetId(root, detail.heading, `${CONTENT_ID_PREFIX}juya-news-${number}`);
    const overviewId = targetId(root, row, `${CONTENT_ID_PREFIX}juya-overview-${number}`);
    row.setAttribute("data-mudu-article-target", detailId);
    const paragraph = item.code.closest("p");
    const line = paragraph && row.contains(paragraph) ? paragraph : row;
    if (!line.querySelector('[data-mudu-jump-title]')) {
      const titleNodes = [];
      for (const child of line.childNodes) {
        if (child === item.code || (child.nodeType === 1 &&
          (/** @type {Element} */ (child).matches("a, ul, ol") || /** @type {Element} */ (child).contains(item.code)))) break;
        titleNodes.push(child);
      }
      if (titleNodes.some(node => node.textContent.trim())) {
        const title = root.ownerDocument.createElement("a");
        title.setAttribute("href", `#${encodeURIComponent(detailId)}`);
        title.setAttribute("data-mudu-jump-title", "");
        title.className = "article-jump";
        titleNodes[0].before(title);
        title.append(...titleNodes);
      }
    }
    linkNumber(item.code, detailId, `跳到第 ${number} 条正文`);
    linkNumber(detail.code, overviewId, `返回第 ${number} 条概览`);
    linked++;
  }
  return linked;
}
