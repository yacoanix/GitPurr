// Visual review harness: serves the UI in a plain browser with a mocked Tauri backend
// (src/lib/dev/mock) and captures the main screens with Playwright.
//
//   pnpm screenshots                       every scene, dark + light, Spanish (+ English for a few)
//   pnpm screenshots --scene=wip,settings  only scenes whose name starts with one of the prefixes
//   pnpm screenshots --out=screenshots/x   other output folder
//   pnpm screenshots --url=http://127.0.0.1:1420   reuse a server already started with
//                                          VITE_GITPURR_MOCK=1 (otherwise one is started)
//
// Uses the system Edge / Chrome (no browser download). Set GITPURR_BROWSER to an executable
// path to use another Chromium.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = Object.fromEntries(
  process.argv
    .slice(2)
    .filter((a) => a.startsWith("--"))
    .map((a) => {
      const [k, v] = a.slice(2).split("=");
      return [k, v ?? "1"];
    }),
);
const outDir = path.resolve(root, args.out ?? "screenshots");
const filter = args.scene ? args.scene.split(",") : null;
const PORT = Number(args.port ?? 1431);
const THEMES = args.theme ? args.theme.split(",") : ["dark", "light"];

const i18n = {
  en: JSON.parse(readFileSync(path.join(root, "src/lib/i18n/en.json"), "utf8")),
  es: JSON.parse(readFileSync(path.join(root, "src/lib/i18n/es.json"), "utf8")),
};
const tr = (lang, key) => i18n[lang][key] ?? key;

// ---------------------------------------------------------------------------
// Dev server
// ---------------------------------------------------------------------------

async function waitForServer(url, ms = 60_000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      /* not up yet */
    }
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`dev server did not answer at ${url}`);
}

let server = null;
let base = args.url ?? process.env.GITPURR_URL ?? null;
if (!base) {
  base = `http://127.0.0.1:${PORT}`;
  const viteBin = path.join(root, "node_modules", "vite", "bin", "vite.js");
  server = spawn(
    process.execPath,
    [viteBin, "dev", "--port", String(PORT), "--host", "127.0.0.1"],
    {
      cwd: root,
      env: { ...process.env, VITE_GITPURR_MOCK: "1" },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  server.stderr.on("data", (d) => process.stderr.write(`[vite] ${d}`));
  await waitForServer(base);
}
const stopServer = () => server?.kill();
process.on("exit", stopServer);

// ---------------------------------------------------------------------------
// Browser
// ---------------------------------------------------------------------------

async function launch() {
  if (process.env.GITPURR_BROWSER)
    return chromium.launch({ executablePath: process.env.GITPURR_BROWSER });
  const channels = process.platform === "win32" ? ["msedge", "chrome"] : ["chrome", "msedge"];
  let last;
  for (const channel of channels) {
    try {
      return await chromium.launch({ channel });
    } catch (e) {
      last = e;
    }
  }
  throw new Error(`no system Chrome/Edge found (set GITPURR_BROWSER): ${last?.message}`);
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const REPO = "/mock/gitpurr";
/** AI commit message preferences with the feature on for the mock repository. */
const aiPrefs = ({ provider = null, ollamaModel = "", confirmed = false }) => ({
  enabled: true,
  provider,
  ollamaModel,
  repos: { [REPO]: { disabled: false, provider: null, confirmed: confirmed ? [provider] : [] } },
});
const settle = async (page, ms = 250) => {
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
  );
  await page.waitForTimeout(ms);
};
const rows = (page) => page.locator('[data-testid="graph-row"]');
const row = (page, index) => page.locator(`[data-testid="graph-row"][data-index="${index}"]`);
const files = (page) => page.locator('[data-testid="file-item"]');
const waitGraph = async (page) => {
  await page
    .locator('[data-testid="graph-row"]:not(.placeholder)')
    .first()
    .waitFor({ timeout: 15_000 });
  await settle(page);
};
/** Clicks the commit row at a display index (0 is the WIP row when there are changes). */
const selectRow = async (page, index) => {
  await row(page, index).click();
  await page.locator(".detail .summary, .detail .staging").first().waitFor({ timeout: 10_000 });
  await settle(page);
};
const openWip = async (page) => {
  await page.locator('[data-testid="wip-row"]').click();
  await page.locator(".staging").waitFor();
  await settle(page);
};
/** File list of the unstaged (0) or staged (1) section of the staging panel. */
const stagingFiles = (page, section) =>
  page.locator(".staging section").nth(section).locator('[data-testid="file-item"]');
const openDiffOf = async (page, locator) => {
  await locator.click();
  await page.locator("section.diff .viewport").waitFor({ timeout: 10_000 });
  await settle(page);
};
const modeButton = (page, lang, key) =>
  page.locator("section.diff header .modes button", {
    hasText: new RegExp(`^\\s*${tr(lang, key)}\\s*$`),
  });

/** Steps through the history with the keyboard until a commit has a file with `selector`. */
async function findCommitWith(page, selector) {
  await row(page, 1).click();
  for (let i = 0; i < 60; i++) {
    await page.locator(".detail .summary").first().waitFor();
    await settle(page, 80);
    if ((await page.locator(selector).count()) > 0) return;
    await page.keyboard.press("ArrowDown");
  }
  throw new Error(`no commit with ${selector} found`);
}

// ---------------------------------------------------------------------------
// Scenes
// ---------------------------------------------------------------------------
// { name, tabs, query, en (also capture in English), run(page, ctx) }
// `tabs` are the repositories open at startup (the last one is active).

const settingsSections = ["general", "appearance", "theme", "git", "integrations", "ai", "about"];
const openSettings = async (page, section) => {
  await page.getByRole("button", { name: /./ }).first().waitFor();
  await page.keyboard.press("Control+,");
  await page.locator('[data-testid="settings-nav-general"]').waitFor();
  if (section !== "general") await page.locator(`[data-testid="settings-nav-${section}"]`).click();
  await settle(page, 350);
};

/** @type {{name:string, tabs?:string[], query?:string, en?:boolean, prefs?:object, run:(page:any, ctx:{lang:string}) => Promise<void>}[]} */
const scenes = [
  {
    name: "welcome",
    en: true,
    tabs: [],
    run: async (page) => {
      await page.locator('[data-testid="recent-repo"]').first().waitFor();
      await settle(page);
    },
  },
  {
    // Real flow: open a repository from the recent list of the welcome screen.
    name: "graph-default",
    en: true,
    tabs: [],
    run: async (page) => {
      await page.locator('[data-testid="recent-repo"]').first().click();
      await waitGraph(page);
    },
  },
  {
    name: "graph-selected",
    en: true,
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await selectRow(page, 4);
    },
  },
  {
    name: "tabs-multiple",
    en: true,
    tabs: ["/mock/solo", "/mock/blog", "/mock/dotfiles", REPO],
    run: async (page) => {
      await waitGraph(page);
      await selectRow(page, 4);
    },
  },
  {
    name: "graph-single-branch",
    tabs: ["/mock/solo"],
    run: async (page) => {
      await waitGraph(page);
      await selectRow(page, 3);
    },
  },
  {
    name: "graph-huge-top",
    tabs: ["/mock/huge"],
    run: async (page) => {
      await waitGraph(page);
    },
  },
  {
    name: "graph-huge-middle",
    tabs: ["/mock/huge"],
    run: async (page, ctx) => scrollHuge(page, ctx, 0.5),
  },
  {
    name: "graph-huge-end",
    tabs: ["/mock/huge"],
    run: async (page, ctx) => scrollHuge(page, ctx, 1),
  },
  {
    name: "commit-diff-unified",
    en: true,
    tabs: [REPO],
    prefs: { diffMode: "unified" },
    run: async (page) => {
      await waitGraph(page);
      await selectRow(page, 3);
      await openDiffOf(page, files(page).first());
    },
  },
  {
    name: "commit-diff-split",
    tabs: [REPO],
    prefs: { diffMode: "unified" },
    run: async (page, { lang }) => {
      await waitGraph(page);
      await selectRow(page, 3);
      await openDiffOf(page, files(page).first());
      await modeButton(page, lang, "diff.split").click();
      await settle(page);
    },
  },
  {
    name: "commit-diff-file",
    tabs: [REPO],
    prefs: { diffMode: "unified" },
    run: async (page, { lang }) => {
      await waitGraph(page);
      await selectRow(page, 3);
      await openDiffOf(page, files(page).first());
      await modeButton(page, lang, "diff.file").click();
      await page.locator("section.diff .row.f").first().waitFor();
      await settle(page);
    },
  },
  {
    name: "commit-diff-added",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await findCommitWith(page, '[data-testid="file-item"] .badge.added');
      await openDiffOf(page, page.locator('[data-testid="file-item"]:has(.badge.added)').first());
    },
  },
  {
    name: "commit-diff-deleted",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await findCommitWith(page, '[data-testid="file-item"] .badge.deleted');
      await openDiffOf(page, page.locator('[data-testid="file-item"]:has(.badge.deleted)').first());
    },
  },
  {
    name: "wip-panel",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
    },
  },
  {
    name: "wip-unstaged-diff",
    en: true,
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
    },
  },
  {
    name: "wip-line-hover",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      const gutters = page.locator("section.diff .row.u.add .g.pick");
      await gutters.nth(1).hover();
      await settle(page, 200);
    },
  },
  {
    name: "wip-line-drag",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      const gutters = page.locator("section.diff .row.u .g.pick");
      const a = await gutters.nth(2).boundingBox();
      const b = await gutters.nth(7).boundingBox();
      if (!a || !b) throw new Error("no selectable gutters in the diff");
      await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
      await page.mouse.down();
      await page.mouse.move(b.x + b.width / 2, (a.y + b.y) / 2, { steps: 4 });
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 4 });
      await settle(page, 200);
      // Captured while the button is still held down; released by the scene teardown.
    },
    after: async (page) => {
      await page.mouse.up();
    },
  },
  {
    name: "wip-line-selected",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      const gutters = page.locator("section.diff .row.u .g.pick");
      await gutters.nth(2).click();
      await gutters.nth(6).click({ modifiers: ["Shift"] });
      await settle(page, 250);
    },
  },
  {
    name: "wip-staged-diff",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 1).first());
    },
  },
  {
    name: "wip-hunk-buttons",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      await page.locator("section.diff .row.hunk").nth(1).hover();
      await settle(page, 200);
    },
  },
  {
    name: "wip-hunk-discard-confirm",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      await page.locator("section.diff .row.hunk").nth(1).hover();
      await page.locator("section.diff .hbtns button.danger").nth(1).click();
      await page.locator('[role="alertdialog"]').waitFor();
      await settle(page);
    },
  },
  {
    name: "wip-file-discard",
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await openWip(page);
      const item = stagingFiles(page, 0).first();
      await item.hover();
      await settle(page, 200);
      await page.screenshot({ path: path.join(outDir, `wip-file-actions-${ctxTag(lang)}.png`) });
      await page
        .locator(".staging section")
        .nth(0)
        .locator(`button[title="${tr(lang, "staging.discard")}"]`)
        .first()
        .click();
      await page.locator('[role="alertdialog"]').waitFor();
      await settle(page);
    },
  },
  {
    // Stage all with a slow backend: optimistic move, button spinner and status bar indicator.
    name: "wip-stage-all-busy",
    tabs: [REPO],
    query: "&delay=600000",
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".staging section").nth(0).locator("button.all").click();
      await page.locator('[data-testid="busy-indicator"]').waitFor({ timeout: 5000 });
      await settle(page, 200);
    },
  },
  {
    // Repeated clicks must not stack work; after 10 s the indicator says it is still running.
    name: "busy-still-working",
    tabs: [REPO],
    query: "&delay=600000",
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      const all = page.locator(".staging section button.all");
      for (let i = 0; i < 6; i++) {
        await all.nth(i % 2).click({ force: true });
        await page.waitForTimeout(40);
      }
      await page.waitForTimeout(10_500);
      await settle(page, 200);
    },
  },
  // "Discard all changes" in the staging panel and its two-step dialog.
  {
    name: "discard-all-button",
    en: true,
    enLight: true,
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      // Resting state: keep the pointer away from the button.
      await page.mouse.move(5, 5);
      await settle(page, 200);
    },
  },
  ...[
    // [name, query, untracked checkbox ticked, step to reach]
    ["step1", "", false, 1],
    ["step1-untracked", "", true, 1],
    ["step1-merge", "&op=merge", false, 1],
    ["step1-only-untracked", "&wip=untracked", false, 1],
    ["step1-only-untracked-ticked", "&wip=untracked", true, 1],
    ["countdown", "", false, 2],
    ["ready", "", false, 3],
    ["ready-untracked", "", true, 3],
  ].map(([name, query, untracked, step]) => ({
    name: `discard-all-${name}`,
    en: true,
    enLight: true,
    tabs: [REPO],
    query,
    run: async (page) => {
      await waitGraph(page);
      if (query.includes("op=")) {
        // The operation state is only read when something refreshes it (F5).
        await page.keyboard.press("F5");
        await page.locator(".banner").waitFor({ timeout: 5000 });
      }
      await openWip(page);
      await page.locator(".staging button.discard-all").click();
      const dialog = page.locator('[role="alertdialog"]');
      await dialog.waitFor();
      if (untracked) await dialog.locator('input[type="checkbox"]').check();
      if (step >= 2) {
        await dialog.locator(".actions .btn.danger").click();
        await dialog.locator("button.confirm").waitFor();
        // 2 s lock: catch it mid-way, or wait until it opens.
        if (step === 2) await page.waitForTimeout(700);
        else await page.waitForTimeout(2500);
      }
      await settle(page, 250);
    },
  })),
  {
    // While an operation runs the button is disabled (the staging panel closes once the tree is
    // clean, so "no changes" itself cannot be shown: this is the reachable disabled state).
    name: "discard-all-disabled-busy",
    en: true,
    enLight: true,
    tabs: [REPO],
    query: "&delay=600000",
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      // A slow fetch keeps the repository operation busy (staging does not).
      await page.locator("header.toolbar .split .main").first().click();
      await page.locator('[data-testid="busy-indicator"]').waitFor({ timeout: 5000 });
      await settle(page, 250);
    },
  },
  {
    // Everything discarded (untracked files included): the toast shows and the panel closes.
    name: "discard-all-done",
    en: true,
    enLight: true,
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".staging button.discard-all").click();
      const dialog = page.locator('[role="alertdialog"]');
      await dialog.locator('input[type="checkbox"]').check();
      await dialog.locator(".actions .btn.danger").click();
      await page.waitForTimeout(2500);
      await dialog.locator("button.confirm").click();
      await page.locator(".toast").waitFor({ timeout: 5000 });
      await settle(page, 400);
    },
  },
  // Text encoding: settings rows and the diff header select (`enc=1` adds a Windows-1252 file).
  {
    name: "encoding-settings",
    en: true,
    enLight: true,
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "git");
      await page.locator("select").nth(1).scrollIntoViewIfNeeded();
      await settle(page, 250);
    },
  },
  {
    name: "encoding-settings-repo",
    en: true,
    enLight: true,
    tabs: [REPO],
    prefs: { textEncoding: "utf-8", repoEncodings: { [REPO]: "windows-1252" } },
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "git");
      await page.locator("select").nth(1).scrollIntoViewIfNeeded();
      await settle(page, 250);
    },
  },
  ...[
    // [name, global encoding, encoding picked in the diff header]
    ["default", "auto", null],
    ["wrong", "utf-8", null],
    ["override", "utf-8", "windows-1252"],
  ].map(([name, textEncoding, pick]) => ({
    name: `encoding-diff-${name}`,
    en: true,
    enLight: true,
    tabs: [REPO],
    query: "&enc=1",
    prefs: { textEncoding },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await openDiffOf(page, stagingFiles(page, 0).first());
      if (pick) {
        await page.locator("section.diff header select.enc").selectOption(pick);
        await settle(page, 400);
      }
    },
  })),

  // Network operations that stay pending until cancelled (`net=hang`): the status bar shows the
  // busy indicator with its Cancel button, and cancelling leaves a "<op> cancelled" toast.
  ...[
    ["fetch", 0],
    ["pull", 1],
    ["push", 2],
  ].flatMap(([op, button]) => [
    {
      name: `net-${op}-busy`,
      en: true,
      enLight: true,
      tabs: [REPO],
      query: "&net=hang",
      run: async (page) => {
        await waitGraph(page);
        await page.locator("header.toolbar .split .main").nth(button).click();
        await page
          .locator('[data-testid="busy-indicator"] .busy-cancel')
          .waitFor({ timeout: 5000 });
        await settle(page, 250);
      },
    },
    {
      name: `net-${op}-cancelled`,
      en: true,
      enLight: true,
      tabs: [REPO],
      query: "&net=hang",
      run: async (page) => {
        await waitGraph(page);
        await page.locator("header.toolbar .split .main").nth(button).click();
        await page.locator('[data-testid="busy-indicator"] .busy-cancel').click();
        await page.locator(".toast").waitFor({ timeout: 5000 });
        await settle(page, 250);
      },
    },
  ]),
  {
    // A fetch that needed a stored sign-in while the system keychain was locked.
    name: "net-keychain-error",
    en: true,
    enLight: true,
    tabs: [REPO],
    query: "&net=keychain",
    run: async (page) => {
      await waitGraph(page);
      await page.locator("header.toolbar .split .main").first().click();
      await page.locator('[role="alertdialog"]').waitFor();
      await settle(page, 250);
    },
  },
  {
    name: "index-locked-confirm",
    tabs: [REPO],
    query: "&lock=1",
    run: async (page, { lang }) => {
      await waitGraph(page);
      await openWip(page);
      await stagingFiles(page, 0).first().hover();
      await page
        .locator(".staging section")
        .nth(0)
        .locator(`button[title="${tr(lang, "staging.stage")}"]`)
        .first()
        .click();
      await page.locator('[role="alertdialog"]').waitFor();
      await settle(page);
    },
  },
  {
    name: "remotes-browser",
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await page.locator(`button[aria-label="${tr(lang, "toolbar.remote")}"]`).click();
      await page.locator("nav.side .entry").first().waitFor();
      await settle(page, 400);
    },
  },
  {
    name: "history-picker",
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await page.locator(`button[aria-label="${tr(lang, "toolbar.history")}"]`).click();
      const input = page.locator(".picker input");
      await input.waitFor();
      await input.fill("GraphView");
      await settle(page, 350);
    },
  },
  {
    name: "history-view",
    en: true,
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await page.locator(`button[aria-label="${tr(lang, "toolbar.history")}"]`).click();
      const input = page.locator(".picker input");
      await input.waitFor();
      await input.fill("GraphView");
      await settle(page, 300);
      await page.keyboard.press("Enter");
      await page.locator(".history .item").first().waitFor();
      await page.locator(".history .item .entry").nth(1).click();
      await page.locator(".history section.diff .viewport, .history .viewport").first().waitFor();
      await settle(page, 400);
    },
  },
  ...settingsSections.map((section) => ({
    name: `settings-${section}`,
    en: section === "about",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, section);
    },
  })),
  {
    // About section after pressing "Copy diagnostics" (clipboard stubbed: headless denies it).
    name: "settings-about-diagnostics",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await page.evaluate(() => {
        Object.defineProperty(navigator, "clipboard", {
          value: { writeText: () => Promise.resolve() },
          configurable: true,
        });
      });
      await openSettings(page, "about");
      await page.locator('[data-testid="copy-diagnostics"]').click();
      await page.locator('.diagnostics [role="status"]').waitFor();
      await page.locator('[data-testid="copy-diagnostics"]').scrollIntoViewIfNeeded();
      await settle(page, 300);
    },
  },
  {
    name: "settings-ai-configured",
    en: true,
    tabs: [REPO],
    prefs: { ai: aiPrefs({ provider: "ollama", ollamaModel: "qwen3:8b" }) },
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "ai");
      await page.locator(".providers .provider").first().waitFor();
      await settle(page, 300);
    },
  },
  {
    name: "settings-ai-none",
    tabs: [REPO],
    query: "&ai=none",
    prefs: { ai: aiPrefs({}) },
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "ai");
      await page.locator(".providers .provider").first().waitFor();
      await settle(page, 300);
    },
  },
  {
    name: "commit-ai-off",
    tabs: [REPO],
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").waitFor();
      await settle(page);
    },
  },
  {
    name: "commit-ai-button",
    en: true,
    tabs: [REPO],
    prefs: { ai: aiPrefs({ provider: "claude", confirmed: true }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").hover();
      await settle(page, 200);
    },
  },
  {
    name: "commit-ai-generating",
    tabs: [REPO],
    query: "&aidelay=600000",
    prefs: { ai: aiPrefs({ provider: "ollama", confirmed: true }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").click();
      await page.locator(".ai .spinner").waitFor();
      await settle(page, 200);
    },
  },
  {
    name: "commit-ai-result",
    en: true,
    tabs: [REPO],
    prefs: { ai: aiPrefs({ provider: "claude", confirmed: true }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").click();
      await page.waitForFunction(() => document.querySelector("input.summary")?.value);
      await settle(page, 200);
    },
  },
  {
    name: "commit-ai-replace-confirm",
    tabs: [REPO],
    prefs: { ai: aiPrefs({ provider: "claude", confirmed: true }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator("input.summary").fill("wip: arreglar el scroll del grafo");
      await page.locator(".ai .generate").click();
      await page.locator(".ai .notice").waitFor();
      await settle(page, 200);
    },
  },
  {
    name: "commit-ai-cloud-confirm",
    tabs: [REPO],
    prefs: { ai: aiPrefs({ provider: "claude", confirmed: false }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").click();
      await page.locator(".ai .notice").waitFor();
      await settle(page, 200);
    },
  },
  {
    name: "commit-ai-error",
    en: true,
    tabs: [REPO],
    query: "&ai=error",
    prefs: { ai: aiPrefs({ provider: "claude", confirmed: true }) },
    run: async (page) => {
      await waitGraph(page);
      await openWip(page);
      await page.locator(".ai .generate").click();
      await page.locator(".ai .error").waitFor();
      await settle(page, 200);
    },
  },
  ...[
    // [name, query typed in the palette]
    ["empty", ""],
    ["search", "ma"],
    ["none", "zzzz"],
  ].map(([name, text]) => ({
    name: `palette-${name}`,
    en: true,
    tabs: ["/mock/blog", REPO],
    prefs: { paletteRecent: ["shortcut:fetch", "settings:appearance"] },
    run: async (page) => {
      await waitGraph(page);
      await page.keyboard.press("Control+k");
      const input = page.locator('[data-testid="command-palette"] input');
      await input.waitFor();
      await input.fill(text);
      await page.keyboard.press("ArrowDown");
      await settle(page, 300);
    },
  })),
  {
    name: "shortcuts-dialog",
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await page.locator(`button[aria-label="${tr(lang, "toolbar.shortcuts")}"]`).click();
      await page.locator('[role="dialog"]').waitFor();
      await settle(page, 300);
    },
  },
  {
    name: "git-missing",
    en: true,
    tabs: [],
    query: "&git=missing",
    run: async (page) => {
      await page.locator('[role="dialog"], .missing, main').first().waitFor();
      await settle(page, 400);
    },
  },
  {
    name: "git-outdated-banner",
    tabs: [REPO],
    query: "&git=old",
    run: async (page) => {
      await waitGraph(page);
      await page.locator('[role="status"]').first().waitFor();
      await settle(page, 300);
    },
  },
  {
    // Manual update check from Settings > About, then back to the app with the banner showing.
    name: "update-banner",
    tabs: [REPO],
    query: "&update=1",
    run: async (page, { lang }) => {
      await waitGraph(page);
      await openSettings(page, "about");
      await page.locator('[data-testid="check-updates"]').click();
      await settle(page, 400);
      await page.screenshot({ path: path.join(outDir, `update-about-${ctxTag(lang)}.png`) });
      await page.getByRole("button", { name: tr(lang, "settings.close") }).click();
      await page.locator('[role="status"]').first().waitFor();
      await settle(page, 300);
    },
  },
  {
    // The repository belongs to a work account but commits with the global personal e-mail.
    name: "identity-banner",
    en: true,
    tabs: [REPO],
    query: "&identity=1",
    run: async (page) => {
      await waitGraph(page);
      await page.locator('[data-testid="identity-banner"]').waitFor();
      await openWip(page);
      await page.locator('[data-testid="identity-mismatch"]').waitFor();
      await settle(page, 300);
    },
  },
  {
    // Two accounts on github.com and nothing says which one owns the repository.
    name: "identity-ambiguous",
    en: true,
    tabs: [REPO],
    query: "&identity=ambiguous",
    run: async (page) => {
      await waitGraph(page);
      await page.locator('[data-testid="identity-ambiguous"]').waitFor();
      await settle(page, 300);
    },
  },
  {
    // Settings > Git: account of the repository, account identity picker and the hidden-warnings line.
    name: "identity-git-settings",
    en: true,
    tabs: [REPO],
    query: "&identity=1",
    prefs: { identityIgnored: [REPO] },
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "git");
      await page.locator('[data-testid="identity-ignored"]').scrollIntoViewIfNeeded();
      await settle(page, 300);
    },
  },
  {
    // Account row with its commit identity and the inline editor open.
    name: "identity-integrations",
    en: true,
    tabs: [REPO],
    query: "&identity=1",
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "integrations");
      await page.locator('[data-testid="account-identity"] .link').nth(1).click();
      await page.locator(".editor .chip").first().waitFor();
      await settle(page, 300);
    },
  },
  {
    // Another GitPurr install exists on the machine (Windows warning banner).
    name: "duplicate-install-banner",
    en: true,
    enLight: true,
    tabs: [REPO],
    query: "&dup=1",
    run: async (page) => {
      await waitGraph(page);
      await page.locator('[data-testid="duplicate-install-banner"]').waitFor();
      await settle(page, 300);
    },
  },
  // "Clean up branches": header menu, list, force confirmation, result and empty state.
  ...[
    ["menu", 0],
    ["list", 1],
    ["confirm", 2],
    ["result", 3],
    ["empty", 4],
  ].map(([name, step]) => ({
    name: `branch-cleanup-${name}`,
    en: true,
    enLight: true,
    tabs: [REPO],
    run: async (page, { lang }) => {
      await waitGraph(page);
      await page
        .locator(".sidebar .head", { hasText: tr(lang, "sidebar.local") })
        .first()
        .click({ button: "right" });
      const entry = page.getByRole("menuitem", { name: tr(lang, "menu.cleanupBranches") });
      await entry.waitFor();
      if (step > 0) {
        await entry.click();
        const dialog = page.locator('[role="dialog"][aria-labelledby="cleanup-title"]');
        await dialog.locator('[data-testid="cleanup-row"]').first().waitFor();
        if (step === 2 || step === 3) {
          await dialog
            .locator('[data-testid="cleanup-row"]', { hasText: "experiment/webgl-renderer" })
            .locator("input")
            .check();
          await dialog.locator(".actions .btn.danger").click();
          const confirm = page.locator('[role="alertdialog"]');
          await confirm.waitFor();
          if (step === 3) {
            await confirm.locator(".btn.danger").click();
            await dialog.locator('[data-testid="cleanup-results"]').waitFor();
          }
        }
        if (step === 4) await dialog.locator("select").selectOption("upstream/main");
      }
      await settle(page, 300);
    },
  })),
  ...["comfortable", "compact"].map((density) => ({
    // The native popup of a <select> is not captured in headless mode: the select is turned
    // into a list box so every option (with its effective row height) is visible.
    name: `settings-rowheight-${density}`,
    en: true,
    enLight: true,
    tabs: [REPO],
    prefs: { density },
    run: async (page) => {
      await waitGraph(page);
      await openSettings(page, "appearance");
      await page.locator('select:has(option[value="28"])').evaluate((el) => {
        el.size = el.options.length;
        el.focus();
      });
      await settle(page, 250);
    },
  })),
];

let currentTag = "";
const ctxTag = () => currentTag;

async function scrollHuge(page, ctx, fraction) {
  await waitGraph(page);
  const info = await page.evaluate((f) => {
    const vp = document.querySelector('[role="listbox"][aria-label]');
    if (!vp) throw new Error("graph viewport not found");
    vp.scrollTop = Math.floor((vp.scrollHeight - vp.clientHeight) * f);
    return { top: vp.scrollTop, height: vp.scrollHeight };
  }, fraction);
  await page.waitForFunction(
    () => document.querySelectorAll('[data-testid="graph-row"]:not(.placeholder)').length > 5,
    null,
    { timeout: 15_000 },
  );
  await settle(page, 500);
  const first = await rows(page).first().getAttribute("data-index");
  ctx.notes.push(`scrollTop=${info.top} first row index=${first}`);
}

// ---------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------

mkdirSync(outDir, { recursive: true });
const browser = await launch();
const summary = [];

/** True when the canvas of the graph has drawn pixels (lanes and nodes). */
const canvasDrawn = (page) =>
  page.evaluate(() => {
    const c = document.querySelector(".graph canvas");
    if (!c) return null;
    const ctx = c.getContext("2d");
    const data = ctx.getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 3; i < data.length; i += 4) if (data[i] !== 0) n++;
    return n;
  });

async function runScene(scene, theme, lang) {
  const tag = `${theme}-${lang}`;
  currentTag = tag;
  const file = path.join(outDir, `${scene.name}-${tag}.png`);
  const entry = { file, theme, lang, scene: scene.name, issues: [], notes: [] };
  summary.push(entry);
  const context = await browser.newContext({
    viewport: { width: 1400, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: theme,
    reducedMotion: "reduce",
    locale: lang === "es" ? "es-ES" : "en-US",
  });
  const page = await context.newPage();
  const seen = new Set();
  const note = (kind, text) => {
    const line = `${kind}: ${text}`.slice(0, 300);
    if (!seen.has(line)) {
      seen.add(line);
      entry.issues.push(line);
    }
  };
  page.on("console", (m) => {
    if (m.type() === "error" || m.type() === "warning") note(m.type(), m.text());
  });
  page.on("pageerror", (e) => note("pageerror", e.message));
  page.on("requestfailed", (r) => {
    // Requests cut short when the scene ends are not problems; real network failures are.
    if (!(r.failure()?.errorText ?? "").includes("ERR_ABORTED")) note("requestfailed", r.url());
  });
  await page.addInitScript(
    ({ theme: th, lang: lg, tabs, extra }) => {
      localStorage.setItem(
        "gitpurr.prefs",
        JSON.stringify({ theme: th, locale: lg, autoCheckUpdates: false, ...extra }),
      );
      if (tabs.length > 0)
        localStorage.setItem(
          "gitpurr.tabs",
          JSON.stringify({ paths: tabs, active: tabs[tabs.length - 1] }),
        );
      localStorage.setItem("gitpurr.identitySkipped", "1");
    },
    {
      theme,
      lang,
      tabs: scene.tabs ?? [],
      extra: { ...(args.density ? { density: args.density } : {}), ...(scene.prefs ?? {}) },
    },
  );
  try {
    await page.goto(`${base}/?mock=${scene.name}${scene.query ?? ""}`, { waitUntil: "load" });
    await page.locator(".app, [role=dialog], main").first().waitFor({ timeout: 20_000 });
    await scene.run(page, { lang, notes: entry.notes });
    if (await page.locator("vite-error-overlay").count())
      throw new Error("Vite error overlay is showing");
    await page.screenshot({ path: file });
    if (await page.locator(".graph canvas").count()) {
      const pixels = await canvasDrawn(page);
      entry.notes.push(`canvas pixels=${pixels}`);
      if (!pixels) entry.issues.push("BLANK: the graph canvas has no drawn pixels");
    }
    await scene.after?.(page);
    const size = statSync(file).size;
    entry.size = size;
    if (size < 12_000) entry.issues.push(`SMALL screenshot (${size} bytes): probably blank`);
  } catch (e) {
    entry.failed = String(e.message ?? e).split("\n")[0];
    try {
      await page.screenshot({ path: file.replace(/\.png$/, "-FAILED.png") });
    } catch {
      /* page already gone */
    }
  } finally {
    await context.close();
  }
}

try {
  for (const scene of scenes) {
    if (filter && !filter.some((f) => scene.name.startsWith(f))) continue;
    for (const theme of THEMES) {
      const langs = scene.en ? ["es", "en"] : ["es"];
      for (const lang of langs) {
        if (lang === "en" && theme === "light" && !scene.enLight) {
          // English captures are only needed in one theme (unless the scene asks for both).
          continue;
        }
        await runScene(scene, theme, lang);
      }
    }
  }
} finally {
  await browser.close();
  stopServer();
}

// ---------------------------------------------------------------------------
// Summary
// ---------------------------------------------------------------------------

let problems = 0;
console.log(`\nScreenshots in ${outDir}\n`);
for (const e of summary) {
  const ok = !e.failed && existsSync(e.file);
  if (!ok) problems++;
  const name = path.relative(root, e.file);
  console.log(
    `${ok ? "OK    " : "FAILED"} ${name}${e.size ? ` (${Math.round(e.size / 1024)} KB)` : ""}`,
  );
  if (e.failed) console.log(`         ${e.failed}`);
  for (const n of e.notes) console.log(`         note: ${n}`);
  for (const i of e.issues) console.log(`         ${i}`);
}
console.log(`\n${summary.length} captures, ${problems} failed.`);
process.exitCode = problems ? 1 : 0;
