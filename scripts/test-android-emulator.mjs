#!/usr/bin/env node
/**
 * Opt-in Android Emulator E2E smoke test for en-croissant-web.
 *
 * Drives real Android Chrome inside an AVD via ADB + Chrome DevTools Protocol
 * (zero extra npm dependencies; requires Node >= 22, adb, and an Android AVD).
 *
 * Usage:
 *   npm run test:android
 *   node ./scripts/test-android-emulator.mjs [--avd <name>] [--port 18782] [--screenshots <dir>]
 */

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");

function parseArgs(argv) {
  const opts = {
    avd: process.env.ANDROID_AVD || "",
    port: Number(process.env.EC_TEST_PORT || 18782),
    cdpPort: Number(process.env.ANDROID_CDP_PORT || 19222),
    url: process.env.EC_TEST_URL || "",
    screenshotsDir: process.env.ANDROID_SCREENSHOTS_DIR || "",
    headless: process.env.ANDROID_HEADLESS !== "0",
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--avd" && argv[i + 1]) opts.avd = argv[++i];
    else if (a === "--port" && argv[i + 1]) opts.port = Number(argv[++i]);
    else if (a === "--cdp-port" && argv[i + 1]) opts.cdpPort = Number(argv[++i]);
    else if (a === "--url" && argv[i + 1]) opts.url = argv[++i];
    else if (a === "--screenshots" && argv[i + 1]) opts.screenshotsDir = argv[++i];
    else if (a === "--gui") opts.headless = false;
    else if (a === "-h" || a === "--help") {
      console.log(
        "Usage: node scripts/test-android-emulator.mjs [--avd <name>] [--port 18782] [--cdp-port 19222] [--url <url>] [--screenshots <dir>] [--gui]",
      );
      process.exit(0);
    }
  }
  return opts;
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function findAdb() {
  const candidates = [
    process.env.ADB_BIN,
    path.join(process.env.ANDROID_HOME || "", "platform-tools", "adb"),
    path.join(process.env.ANDROID_SDK_ROOT || "", "platform-tools", "adb"),
    path.join(os.homedir(), "Android", "Sdk", "platform-tools", "adb"),
    "adb",
  ].filter(Boolean);
  for (const bin of candidates) {
    try {
      execFileSync(bin, ["version"], { stdio: "ignore" });
      return bin;
    } catch {
      // try next
    }
  }
  throw new Error("adb not found. Install Android platform-tools or set ADB_BIN.");
}

function findEmulatorBin() {
  const candidates = [
    process.env.ANDROID_EMULATOR_BIN,
    path.join(process.env.ANDROID_HOME || "", "emulator", "emulator"),
    path.join(process.env.ANDROID_SDK_ROOT || "", "emulator", "emulator"),
    path.join(os.homedir(), "Android", "Sdk", "emulator", "emulator"),
    "emulator",
  ].filter(Boolean);
  for (const bin of candidates) {
    try {
      if (bin === "emulator" || fs.existsSync(bin)) {
        execFileSync(bin, ["-version"], { stdio: "ignore" });
        return bin;
      }
    } catch {
      // try next
    }
  }
  throw new Error("Android emulator binary not found. Set ANDROID_HOME or ANDROID_EMULATOR_BIN.");
}

function adb(adbBin, args, opts = {}) {
  return execFileSync(adbBin, args, {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    ...opts,
  }).trim();
}

function listOnlineDevices(adbBin) {
  const out = adb(adbBin, ["devices"]);
  return out
    .split("\n")
    .slice(1)
    .map((l) => l.trim().split(/\s+/))
    .filter((parts) => parts.length >= 2 && parts[1] === "device")
    .map((parts) => parts[0]);
}

async function waitForBoot(adbBin, serial, timeoutMs = 120_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const val = adb(adbBin, ["-s", serial, "shell", "getprop", "sys.boot_completed"]);
      if (val === "1") return;
    } catch {
      // device still booting
    }
    await sleep(1000);
  }
  throw new Error(`Timed out waiting for Android device ${serial} to boot`);
}

async function ensureEmulator(adbBin, opts) {
  const existing = listOnlineDevices(adbBin);
  if (existing.length > 0) {
    const serial = existing[0];
    await waitForBoot(adbBin, serial);
    console.log(`[android-test] Reusing connected device ${serial}`);
    return { serial, child: null };
  }

  const emuBin = findEmulatorBin();
  let avd = opts.avd;
  if (!avd) {
    const avds = execFileSync(emuBin, ["-list-avds"], { encoding: "utf8" })
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean);
    if (avds.length === 0) {
      throw new Error("No Android Virtual Devices configured. Create an AVD first.");
    }
    avd = avds[0];
  }

  console.log(`[android-test] Booting AVD ${avd} (${opts.headless ? "headless" : "gui"})...`);
  const args = ["-avd", avd, "-no-boot-anim", "-no-snapshot-save"];
  if (opts.headless) args.push("-no-window", "-no-audio");
  const env = { ...process.env };
  if (!opts.headless && !env.QT_QPA_PLATFORM) env.QT_QPA_PLATFORM = "xcb";
  const child = spawn(emuBin, args, { stdio: "ignore", env });

  const deadline = Date.now() + 120_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`Emulator exited prematurely with code ${child.exitCode}`);
    }
    const devs = listOnlineDevices(adbBin);
    if (devs.length > 0) {
      const serial = devs[0];
      await waitForBoot(adbBin, serial);
      console.log(`[android-test] AVD ${avd} booted on ${serial}`);
      return { serial, child };
    }
    await sleep(1000);
  }
  child.kill("SIGTERM");
  throw new Error(`Timed out waiting for AVD ${avd} to appear in adb devices`);
}

function findServerBinary() {
  const candidates = [
    process.env.EC_WEB_BIN,
    path.join(REPO_ROOT, "src-tauri", "target", "release", "en-croissant-web"),
    path.join(REPO_ROOT, "src-tauri", "target", "debug", "en-croissant-web"),
  ].filter(Boolean);
  for (const bin of candidates) {
    if (fs.existsSync(bin)) return bin;
  }
  throw new Error(
    "en-croissant-web binary not found. Build it first with: cargo build --manifest-path src-tauri/Cargo.toml --no-default-features --bin en-croissant-web",
  );
}

async function startWebServer(port) {
  const staticDir = path.join(REPO_ROOT, "dist-web");
  if (!fs.existsSync(path.join(staticDir, "index.html"))) {
    throw new Error("dist-web/index.html not found. Build frontend first with: npm run build-web");
  }
  const bin = findServerBinary();
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "ec-android-test-"));
  const child = spawn(
    bin,
    [
      "--host",
      "127.0.0.1",
      "--port",
      String(port),
      "--data-dir",
      dataDir,
      "--resource-dir",
      REPO_ROOT,
      "--static-dir",
      staticDir,
    ],
    { stdio: ["ignore", "pipe", "pipe"] },
  );

  const healthUrl = `http://127.0.0.1:${port}/api/health`;
  const deadline = Date.now() + 20_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      throw new Error(`en-croissant-web exited prematurely with code ${child.exitCode}`);
    }
    try {
      const res = await fetch(healthUrl);
      if (res.ok) {
        return { child, dataDir };
      }
    } catch {
      // wait for listen
    }
    await sleep(200);
  }
  child.kill("SIGTERM");
  throw new Error(`Timed out waiting for en-croissant-web on ${healthUrl}`);
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.nextId = 1;
    this.pending = new Map();
    this.ws = null;
  }

  async connect() {
    await new Promise((resolve, reject) => {
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      ws.addEventListener("open", () => resolve());
      ws.addEventListener("error", (err) => reject(err));
      ws.addEventListener("message", (ev) => {
        const msg = JSON.parse(String(ev.data));
        if (msg.id && this.pending.has(msg.id)) {
          const { resolve: res, reject: rej } = this.pending.get(msg.id);
          this.pending.delete(msg.id);
          if (msg.error) rej(new Error(`CDP error: ${JSON.stringify(msg.error)}`));
          else res(msg.result);
        }
      });
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (res.exceptionDetails) {
      throw new Error(
        `Page exception: ${res.exceptionDetails.exception?.description || res.exceptionDetails.text}`,
      );
    }
    return res.result?.value;
  }

  close() {
    try {
      this.ws?.close();
    } catch {
      // ignore
    }
  }
}

async function waitForCondition(fn, description, timeoutMs = 15_000, pollMs = 200) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = null;
  while (Date.now() < deadline) {
    try {
      const val = await fn();
      if (val) return val;
    } catch (err) {
      lastErr = err;
    }
    await sleep(pollMs);
  }
  throw new Error(
    `Timed out waiting for: ${description}${lastErr ? ` (${lastErr.message})` : ""}`,
  );
}

async function connectChromeTab(adbBin, serial, cdpPort, targetUrl) {
  adb(adbBin, [
    "-s",
    serial,
    "shell",
    "am",
    "start",
    "-a",
    "android.intent.action.VIEW",
    "-d",
    targetUrl,
    "com.android.chrome",
  ]);
  await sleep(1500);
  adb(adbBin, ["-s", serial, "forward", `tcp:${cdpPort}`, "localabstract:chrome_devtools_remote"]);

  const target = await waitForCondition(async () => {
    const res = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
    if (!res.ok) return null;
    const pages = await res.json();
    return (
      pages.find((p) => p.type === "page" && p.url?.startsWith(targetUrl)) ||
      pages.find((p) => p.type === "page" && p.webSocketDebuggerUrl)
    );
  }, "Android Chrome DevTools page target");

  const cdp = new CdpClient(target.webSocketDebuggerUrl);
  await cdp.connect();
  await cdp.send("Page.enable");
  await cdp.send("Runtime.enable");
  if (!target.url?.startsWith(targetUrl)) {
    await cdp.send("Page.navigate", { url: targetUrl });
  }
  return cdp;
}

function captureScreenshot(adbBin, serial, dir, name) {
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  const png = execFileSync(adbBin, ["-s", serial, "exec-out", "screencap", "-p"]);
  fs.writeFileSync(path.join(dir, `${name}.png`), png);
}

function setDisplay(adbBin, serial, { size, density, rotation }) {
  if (size) adb(adbBin, ["-s", serial, "shell", "wm", "size", size]);
  else adb(adbBin, ["-s", serial, "shell", "wm", "size", "reset"]);
  if (density) adb(adbBin, ["-s", serial, "shell", "wm", "density", String(density)]);
  else adb(adbBin, ["-s", serial, "shell", "wm", "density", "reset"]);
  adb(adbBin, ["-s", serial, "shell", "settings", "put", "system", "accelerometer_rotation", "0"]);
  adb(adbBin, ["-s", serial, "shell", "settings", "put", "system", "user_rotation", String(rotation)]);
}

async function runTests(opts) {
  const adbBin = findAdb();
  let server = null;
  let emu = null;
  let cdp = null;
  const failures = [];

  const runCase = async (name, fn) => {
    try {
      await fn();
      console.log(`  PASS  ${name}`);
    } catch (err) {
      console.error(`  FAIL  ${name}\n        ${err.message}`);
      failures.push({ name, err });
      if (emu && opts.screenshotsDir) {
        try {
          captureScreenshot(
            adbBin,
            emu.serial,
            opts.screenshotsDir,
            `fail-${name.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}`,
          );
        } catch {
          // ignore screenshot failure
        }
      }
    }
  };

  try {
    if (!opts.url) {
      server = await startWebServer(opts.port);
    }
    const targetUrl = opts.url || `http://127.0.0.1:${opts.port}`;
    emu = await ensureEmulator(adbBin, opts);
    const { serial } = emu;

    if (!opts.url) {
      adb(adbBin, ["-s", serial, "reverse", `tcp:${opts.port}`, `tcp:${opts.port}`]);
    }

    // Start in clean portrait phone geometry
    setDisplay(adbBin, serial, { size: null, density: null, rotation: 0 });
    await sleep(800);

    cdp = await connectChromeTab(adbBin, serial, opts.cdpPort, targetUrl);

    // Clear saved state for deterministic layout/scale assertions and reload
    await waitForCondition(
      () => cdp.eval(`document.readyState === "complete" && !!document.querySelector("#app")`),
      "En Croissant app bootstrap",
    );
    await cdp.eval(`localStorage.clear(); sessionStorage.clear();`);
    await cdp.send("Page.reload", { ignoreCache: true });
    await waitForCondition(
      () =>
        cdp.eval(
          `Boolean(document.querySelector('[data-topbar="true"]')) && [...document.querySelectorAll("button")].some((b) => b.textContent?.trim() === "Open")`,
        ),
      "En Croissant TopBar and NewTabHome render",
    );
    await sleep(300);

    console.log(`[android-test] Running en-croissant-web Android Chrome assertions (${targetUrl})`);

    await runCase("Phone portrait: viewport meta, coarse-pointer Auto (Tablet) scale & single-line TopBar", async () => {
      const m = await cdp.eval(`(() => {
        const topbar = document.querySelector('[data-topbar="true"]');
        return {
          innerWidth: window.innerWidth,
          innerHeight: window.innerHeight,
          scrollWidth: document.documentElement.scrollWidth,
          coarse: window.matchMedia("(pointer: coarse)").matches,
          uiScale: document.documentElement.dataset.uiScale,
          rootFontSize: document.documentElement.style.fontSize,
          topbarHeight: topbar ? topbar.getBoundingClientRect().height : 0,
        };
      })()`);
      assert.ok(m.innerWidth > 300 && m.innerWidth < 500, `expected phone CSS width 300..500, got ${m.innerWidth}`);
      assert.equal(m.coarse, true, "expected (pointer: coarse) on Android emulator");
      assert.equal(m.uiScale, "tablet", `expected Auto -> tablet scale, got ${m.uiScale}`);
      assert.ok(m.scrollWidth <= m.innerWidth + 2, `horizontal overflow: scrollWidth=${m.scrollWidth} > innerWidth=${m.innerWidth}`);
      assert.ok(m.topbarHeight > 20 && m.topbarHeight < 64, `unexpected TopBar height ${m.topbarHeight}`);
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "01-phone-home");
    });

    await runCase("Phone portrait: Analysis Board Auto -> Stacked with visible MoveControls (100dvh)", async () => {
      // Click "Open" on Analysis Board card
      await waitForCondition(
        () => cdp.eval(`[...document.querySelectorAll("button")].some((b) => b.textContent?.trim() === "Open")`),
        "Analysis Board Open button",
      );
      const clicked = await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Open");
        if (!btn) return false;
        btn.click();
        return true;
      })()`);
      assert.equal(clicked, true, "could not find Analysis Board Open button");

      await waitForCondition(
        () => cdp.eval(`Boolean(document.querySelector("#left") && document.querySelector("#topRight"))`),
        "Analysis Board panes mount",
      );

      // Click Moves tab
      await cdp.eval(`(() => {
        const tab = [...document.querySelectorAll('[role="tab"]')].find((t) => t.textContent?.includes("Moves"));
        tab?.click();
      })()`);
      await sleep(300);

      const m = await cdp.eval(`(() => {
        const rect = (el) => {
          const r = el?.getBoundingClientRect();
          return r ? { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height } : null;
        };
        const left = rect(document.querySelector("#left"));
        const topRight = rect(document.querySelector("#topRight"));
        const bottomRight = document.querySelector("#bottomRight");
        const firstTab = rect(document.querySelector('#topRight [role="tab"]'));
        const moveButtons = [...document.querySelectorAll('#topRight button')].filter((b) =>
          b.querySelector('svg.tabler-icon-chevrons-left, svg.tabler-icon-chevrons-right')
        );
        const moveBottom = moveButtons.length
          ? Math.max(...moveButtons.map((b) => b.getBoundingClientRect().bottom))
          : 0;
        return {
          innerHeight: window.innerHeight,
          left,
          topRight,
          hasBottomRight: Boolean(bottomRight),
          tabHeight: firstTab ? firstTab.height : 0,
          moveCount: moveButtons.length,
          moveBottom,
        };
      })()`);

      assert.equal(m.hasBottomRight, false, "expected #bottomRight absent in Stacked mode");
      assert.ok(m.left.bottom <= m.topRight.top + 8, `expected Stacked (#left above #topRight), got left.bottom=${m.left.bottom}, topRight.top=${m.topRight.top}`);
      assert.ok(m.tabHeight >= 42, `expected touch-scaled tab height >= 42px, got ${m.tabHeight}`);
      assert.ok(m.moveCount >= 2, "expected MoveControls buttons rendered");
      assert.ok(m.moveBottom <= m.innerHeight + 2, `MoveControls clipped off bottom (${m.moveBottom} > ${m.innerHeight})`);
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "02-phone-portrait-stacked");
    });

    await runCase("Phone landscape: Auto switches to 2-column Board + Tabs", async () => {
      setDisplay(adbBin, serial, { size: null, density: null, rotation: 1 });
      const m = await waitForCondition(async () => {
        const res = await cdp.eval(`(() => {
          const rect = (el) => {
            const r = el?.getBoundingClientRect();
            return r ? { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height } : null;
          };
          const left = rect(document.querySelector("#left"));
          const topRight = rect(document.querySelector("#topRight"));
          if (!left || !topRight || window.innerWidth <= window.innerHeight) return null;
          if (left.right > topRight.left + 8) return null;
          return {
            innerWidth: window.innerWidth,
            innerHeight: window.innerHeight,
            left,
            topRight,
            hasBottomRight: Boolean(document.querySelector("#bottomRight")),
          };
        })()`);
        return res;
      }, "Board + Tabs layout after rotating phone to landscape");

      assert.equal(m.hasBottomRight, false, "expected #bottomRight absent in Board + Tabs");
      assert.ok(m.left.right <= m.topRight.left + 8, "expected side-by-side 2-column layout");
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "03-phone-landscape-tabbed");
    });

    await runCase("Tablet landscape (1280x800 CSS): Board + Tabs with single-row 5 tabs & no overflow", async () => {
      setDisplay(adbBin, serial, { size: "1600x2560", density: 320, rotation: 1 });
      const m = await waitForCondition(async () => {
        const res = await cdp.eval(`(() => {
          const rect = (el) => {
            const r = el?.getBoundingClientRect();
            return r ? { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height } : null;
          };
          if (window.innerWidth < 1100) return null;
          const left = rect(document.querySelector("#left"));
          const topRight = rect(document.querySelector("#topRight"));
          const tabs = [...document.querySelectorAll('#topRight [role="tab"]')].map((t) => ({
            text: t.textContent?.trim(),
            rect: rect(t),
          }));
          if (!left || !topRight || tabs.length < 5) return null;
          return {
            innerWidth: window.innerWidth,
            innerHeight: window.innerHeight,
            scrollWidth: document.documentElement.scrollWidth,
            left,
            topRight,
            hasBottomRight: Boolean(document.querySelector("#bottomRight")),
            tabs,
          };
        })()`);
        return res;
      }, "Tablet landscape 1280x800 Board + Tabs layout");

      assert.equal(m.hasBottomRight, false, "expected Auto -> Board + Tabs on 1280x800 tablet");
      assert.ok(m.left.right <= m.topRight.left + 8, "expected #left beside #topRight");
      assert.ok(m.scrollWidth <= m.innerWidth + 2, `horizontal overflow: ${m.scrollWidth} > ${m.innerWidth}`);
      const firstTop = m.tabs[0].rect.top;
      for (const tab of m.tabs) {
        assert.ok(Math.abs(tab.rect.top - firstTop) <= 2, `tab "${tab.text}" wrapped onto a second row`);
        assert.ok(tab.rect.height >= 42, `tab "${tab.text}" height ${tab.rect.height} < 42px`);
      }
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "04-tablet-landscape-tabbed");
    });

    await runCase("Layout switcher: switching Moves -> Split (3-Pane) falls back cleanly off Moves", async () => {
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll('[data-topbar="true"] button')].find((b) => b.textContent?.includes("Layout"));
        btn?.click();
      })()`);
      const popoverText = await waitForCondition(
        () =>
          cdp.eval(`(() => {
            const t = document.body.innerText;
            return t.includes("UI Size & Touch Targets") ? t : null;
          })()`),
        "Layout popover open",
      );
      assert.ok(popoverText.includes("Auto (Tablet)"), "Layout popover missing Auto (Tablet) status");
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "05-tablet-layout-popover");

      // Switch to Split (3-Pane)
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll("button")].find((b) => b.textContent?.includes("Split (3-Pane)"));
        btn?.click();
      })()`);

      const splitState = await waitForCondition(async () => {
        return cdp.eval(`(() => {
          const bottomRight = document.querySelector("#bottomRight");
          if (!bottomRight) return null;
          const activeTab = document.querySelector('#topRight [role="tab"][aria-selected="true"]');
          return {
            hasBottomRight: true,
            activeTabText: activeTab?.textContent?.trim() || "",
            topRightTabs: [...document.querySelectorAll('#topRight [role="tab"]')].map((t) => t.textContent?.trim()),
          };
        })()`);
      }, "Split (3-Pane) mode mount");

      assert.equal(splitState.hasBottomRight, true);
      assert.ok(!splitState.topRightTabs.includes("Moves"), "Moves tab should leave #topRight in Split mode");
      assert.ok(
        splitState.activeTabText.length > 0 && splitState.activeTabText !== "Moves",
        `expected non-blank active tab after leaving Moves, got "${splitState.activeTabText}"`,
      );
      captureScreenshot(adbBin, serial, opts.screenshotsDir, "06-tablet-split-fallback");

      // Switch back to Auto
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll('[data-topbar="true"] button')].find((b) => b.textContent?.includes("Split"));
        btn?.click();
      })()`);
      await sleep(250);
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Auto") && b.textContent?.includes("Adapts"));
        btn?.click();
      })()`);
      await waitForCondition(
        () => cdp.eval(`!document.querySelector("#bottomRight")`),
        "return to Auto (Board + Tabs)",
      );
    });

    await runCase("Play Chess & Puzzles render tabbed #topRight without missing #bottomRight", async () => {
      // Open Play Chess tab via + button
      await cdp.eval(`(() => {
        const plus = document.querySelector('svg.tabler-icon-plus')?.closest('button');
        plus?.click();
      })()`);
      await waitForCondition(
        () => cdp.eval(`[...document.querySelectorAll("button")].some((b) => b.textContent?.trim() === "Play")`),
        "New Tab Home for Play Chess",
      );
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Play");
        btn?.click();
      })()`);

      const playTabs = await waitForCondition(
        () =>
          cdp.eval(`(() => {
            const tabs = [...document.querySelectorAll('#topRight [role="tab"]')].map((t) => t.textContent?.trim());
            return tabs.includes("Setup") && tabs.includes("Moves") ? tabs : null;
          })()`),
        "Play Chess Setup + Moves tabs",
      );
      assert.deepEqual(playTabs, ["Setup", "Moves"]);
      assert.equal(await cdp.eval(`Boolean(document.querySelector("#bottomRight"))`), false);

      // Open Puzzles tab via + button
      await cdp.eval(`(() => {
        const plus = document.querySelector('svg.tabler-icon-plus')?.closest('button');
        plus?.click();
      })()`);
      await waitForCondition(
        () => cdp.eval(`[...document.querySelectorAll("button")].some((b) => b.textContent?.trim() === "Train")`),
        "New Tab Home for Puzzles",
      );
      await cdp.eval(`(() => {
        const btn = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Train");
        btn?.click();
      })()`);

      const puzzleTabs = await waitForCondition(
        () =>
          cdp.eval(`(() => {
            const tabs = [...document.querySelectorAll('#topRight [role="tab"]')].map((t) => t.textContent?.trim());
            return tabs.includes("Puzzle") && tabs.includes("Moves") ? tabs : null;
          })()`),
        "Puzzles Puzzle + Moves tabs",
      );
      assert.deepEqual(puzzleTabs, ["Puzzle", "Moves"]);
      assert.equal(await cdp.eval(`Boolean(document.querySelector("#bottomRight"))`), false);
    });
  } finally {
    cdp?.close();
    if (emu) {
      try {
        setDisplay(adbBin, emu.serial, { size: null, density: null, rotation: 0 });
      } catch {
        // ignore
      }
      try {
        adb(adbBin, ["-s", emu.serial, "forward", "--remove", `tcp:${opts.cdpPort}`]);
      } catch {
        // ignore
      }
      if (!opts.url) {
        try {
          adb(adbBin, ["-s", emu.serial, "reverse", "--remove", `tcp:${opts.port}`]);
        } catch {
          // ignore
        }
      }
      if (emu.child) {
        try {
          adb(adbBin, ["-s", emu.serial, "emu", "kill"]);
        } catch {
          emu.child.kill("SIGTERM");
        }
      }
    }
    if (server) {
      server.child.kill("SIGTERM");
      fs.rmSync(server.dataDir, { recursive: true, force: true });
    }
  }

  if (failures.length > 0) {
    console.error(`\n[android-test] ${failures.length} test(s) failed.`);
    process.exit(1);
  }
  console.log("\n[android-test] All en-croissant-web Android emulator assertions passed!");
}

runTests(parseArgs(process.argv.slice(2))).catch((err) => {
  console.error("[android-test] Fatal:", err.message || err);
  process.exit(1);
});
