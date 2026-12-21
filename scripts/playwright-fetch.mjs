import { chromium } from "playwright-core";

function parseArgs(argv) {
  const args = { mode: "hn", url: "", selector: "", limit: 30 };
  for (let i = 0; i < argv.length; i++) {
    const key = argv[i];
    const next = argv[i + 1];
    if (key === "--mode" && next) args.mode = argv[++i];
    else if (key === "--url" && next) args.url = argv[++i];
    else if (key === "--selector" && next) args.selector = argv[++i];
    else if (key === "--limit" && next) args.limit = Math.max(1, Number(argv[++i]) || 30);
  }
  return args;
}

async function launchBrowser() {
  const launchOpts = {
    headless: true,
    args: ["--disable-blink-features=AutomationControlled", "--no-sandbox"],
  };
  for (const channel of ["chrome", "msedge"]) {
    try {
      return await chromium.launch({ ...launchOpts, channel });
    } catch {
      // Try next installed browser channel.
    }
  }
  return await chromium.launch(launchOpts);
}

async function main() {
  const { mode, url, selector, limit } = parseArgs(process.argv.slice(2));
  if (!url || !/^https?:\/\//i.test(url)) {
    throw new Error("Invalid or missing --url");
  }

  const browser = await launchBrowser();
  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 900 },
      locale: "zh-CN",
      timezoneId: "Asia/Shanghai",
    });
    await context.addInitScript(() => {
      Object.defineProperty(navigator, "webdriver", { get: () => undefined });
    });

    const page = await context.newPage();
    page.setDefaultTimeout(25000);

    await page.goto(url, { waitUntil: "domcontentloaded", timeout: 25000 });

    if (mode === "hn") {
      await page.waitForSelector("tr.athing", { state: "visible", timeout: 15000 });
      const items = await page.evaluate((maxItems) => {
        const rows = Array.from(document.querySelectorAll("tr.athing")).slice(0, maxItems);
        return rows.map((row, idx) => {
          const id = Number(row.getAttribute("id") || "0");
          const link = row.querySelector(".titleline > a");
          const rankEl = row.querySelector(".rank");
          const title = (link?.innerText || link?.textContent || "").replace(/\s+/g, " ").trim();
          const href = link?.getAttribute("href") || "";
          const resolvedUrl = link?.href || href;
          const rankNum = Number((rankEl?.innerText || "").replace(/\D+/g, "")) || idx + 1;

          let sub = row.nextElementSibling;
          while (sub && sub.tagName !== "TR") sub = sub.nextElementSibling;

          const score = (sub?.querySelector(".score")?.textContent || "").trim();
          const author = (sub?.querySelector(".hnuser")?.textContent || "").trim();
          const ageTitle = sub?.querySelector(".age")?.getAttribute("title") || "";
          let comments = "";
          for (const a of Array.from(sub?.querySelectorAll('a[href^="item?id="]') || [])) {
            const txt = (a.textContent || "").replace(/\u00a0/g, " ").trim();
            if (txt.includes("comment") || txt === "discuss") {
              comments = txt;
            }
          }

          return {
            id,
            rank: rankNum,
            title,
            url: resolvedUrl,
            author,
            score,
            comments,
            ageTitle,
          };
        }).filter((item) => item.id > 0 && item.title);
      }, limit);

      process.stdout.write(JSON.stringify({ ok: true, items }));
      return;
    }

    if (selector) {
      await page.waitForSelector(selector, { state: "visible", timeout: 15000 });
    }
    const html = await page.content();
    const title = await page.title();
    process.stdout.write(JSON.stringify({ ok: true, url: page.url(), title, html }));
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  process.stderr.write(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
