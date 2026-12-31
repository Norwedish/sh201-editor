// WebdriverIO configuration for the smoke test (Task 19). It builds the app
// in debug mode, which offers the emulator, and drives it through
// tauri-driver. Based on Tauri's WebdriverIO example.
//
// Needs `cargo install tauri-driver` and the platform's WebDriver: on Linux
// WebKitWebDriver (Debian/Ubuntu package webkitgtk-webdriver). Run with
// `npm run e2e`; on a machine without a display, `xvfb-run -a npm run e2e`.

import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
// The specs save their screenshots here; the folder is git-ignored.
const screenshots = path.join(root, "e2e", "screenshots");
const targetDir = process.env.CARGO_TARGET_DIR ?? path.join(root, "target");
const executable = process.platform === "win32" ? "sh201-editor.exe" : "sh201-editor";

let tauriDriver;
let exiting = false;

export const config = {
  host: "127.0.0.1",
  port: 4444,
  logLevel: "warn",
  specs: ["./specs/**/*.e2e.js"],
  maxInstances: 1,
  capabilities: [
    {
      maxInstances: 1,
      "tauri:options": { application: path.join(targetDir, "debug", executable) },
    },
  ],
  reporters: ["spec"],
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 60000 },

  onPrepare: () => {
    // saveScreenshot does not create missing folders, and a fresh checkout has none.
    mkdirSync(screenshots, { recursive: true });
    const build = spawnSync("npm", ["run", "tauri", "build", "--", "--debug", "--no-bundle"], {
      cwd: root,
      stdio: "inherit",
      shell: true,
    });
    if (build.status !== 0) throw new Error("building the app failed");
  },

  beforeSession: () => {
    // Backups, recordings and the library of the smoke test go to fresh
    // folders, not to the documents, the music and the app data.
    process.env.SH201_BACKUPS_DIR = mkdtempSync(path.join(os.tmpdir(), "sh201-backups-"));
    process.env.SH201_LIBRARY_DIR = mkdtempSync(path.join(os.tmpdir(), "sh201-library-"));
    process.env.SH201_RECORDINGS_DIR = mkdtempSync(path.join(os.tmpdir(), "sh201-recordings-"));
    tauriDriver = spawn(path.join(os.homedir(), ".cargo", "bin", "tauri-driver"), [], {
      stdio: [null, process.stdout, process.stderr],
    });
    tauriDriver.on("error", (error) => {
      console.error("tauri-driver error:", error);
      process.exit(1);
    });
    tauriDriver.on("exit", (code) => {
      if (!exiting) {
        console.error("tauri-driver exited with code:", code);
        process.exit(1);
      }
    });
  },

  // A failed test leaves a screenshot and the state of the page behind, for
  // failures that only happen now and then.
  afterTest: async (test, _context, { passed }) => {
    if (passed) return;
    const name = `${test.parent} ${test.title}`.replace(/[^a-z0-9]+/gi, "-").toLowerCase();
    await browser.saveScreenshot(path.join(screenshots, `failed-${name}.png`)).catch(() => {});
    const state = await browser
      .execute(() => ({
        zoom: document.documentElement.style.zoom,
        frontends: document.querySelectorAll("#app > header").length,
        selected: document.querySelector("#connection-select")?.value,
        status: document.querySelector("#connection-status")?.textContent?.trim().slice(0, 80),
        actions: document.querySelector(".connection .actions")?.textContent?.trim(),
        focused: document.activeElement?.outerHTML.slice(0, 120),
        scroll: [window.scrollX, window.scrollY],
      }))
      .catch((error) => String(error));
    console.log("state of the page after the failure:", JSON.stringify(state));
  },

  afterSession: () => {
    closeTauriDriver();
    rmSync(process.env.SH201_BACKUPS_DIR, { recursive: true, force: true });
    rmSync(process.env.SH201_LIBRARY_DIR, { recursive: true, force: true });
    rmSync(process.env.SH201_RECORDINGS_DIR, { recursive: true, force: true });
  },
};

function closeTauriDriver() {
  exiting = true;
  tauriDriver?.kill();
}

for (const signal of ["exit", "SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(signal, closeTauriDriver);
}
