// Runs docs-screenshots.js on Windows, so the pictures show the editor as it
// looks there. Run with `npm run screenshots:windows -- <sh201-editor.exe>`,
// without another editor open. A window of the editor shows meanwhile.
//
// It needs no WebDriver: WebView2 opens Chromium's DevTools protocol when
// asked, and Node speaks to it with its own WebSocket. This file gives the
// script the few parts of WebdriverIO and Mocha that it uses. The editor gets
// the emulator, and fresh folders for its settings, backups and library.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const PORT = 9333;
const TIMEOUT = 10000;

const executable = process.argv[2];
if (process.platform !== "win32" || !executable || !existsSync(executable)) {
  console.error("On Windows: npm run screenshots:windows -- <path of sh201-editor.exe>");
  process.exit(2);
}

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitUntil(check, { timeout = TIMEOUT, timeoutMsg = "a condition was never met" } = {}) {
  const end = Date.now() + timeout;
  for (;;) {
    if (await check()) return;
    if (Date.now() > end) throw new Error(timeoutMsg);
    await pause(100);
  }
}

/** A connection to the page through the DevTools protocol. */
async function attach() {
  let page;
  await waitUntil(
    async () => {
      const pages = await fetch(`http://127.0.0.1:${PORT}/json/list`)
        .then((answer) => answer.json())
        .catch(() => []);
      page = pages.find((target) => target.type === "page" && target.url.startsWith("http"));
      return page !== undefined;
    },
    { timeout: 30000, timeoutMsg: "the editor's page never came up" },
  );
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error("no connection to the editor's page"));
  });
  const waiting = new Map();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    const call = waiting.get(id);
    if (!call) return;
    waiting.delete(id);
    if (error) call.reject(new Error(error.message));
    else call.resolve(result);
  };
  return (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++last;
      waiting.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
}

let send;

async function execute(run, ...args) {
  const { result, exceptionDetails } = await send("Runtime.evaluate", {
    expression: `(${run})(...${JSON.stringify(args)})`,
    awaitPromise: true,
    returnByValue: true,
  });
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
}

/** Runs `run(element, ...args)` in the page, for the element at the end of `selectors`; null without one. */
function inElement(selectors, run, ...args) {
  const source = `(selectors, args) => {
    const element = selectors.reduce((root, selector) => {
      const text = /^(\\w+)=(.+)$/.exec(selector);
      if (!root || !text) return root && root.querySelector(selector);
      return [...root.querySelectorAll(text[1])].find((found) => found.textContent.trim() === text[2]);
    }, document);
    return element ? (${run})(element, ...args) : null;
  }`;
  return execute(source, selectors, args);
}

/** The part of WebdriverIO's element that the script uses. */
function find(...selectors) {
  const name = selectors.join(" ");
  const inside = (run, ...args) => inElement(selectors, run, ...args);
  const wait = (check, what, { timeout, reverse = false } = {}) =>
    waitUntil(async () => Boolean(await inside(check)) !== reverse, {
      timeout,
      timeoutMsg: `${name}: ${reverse ? "still" : "never"} ${what}`,
    });
  const element = {
    $: (selector) => find(...selectors, selector),
    waitForExist: (options) => wait(() => true, "there", options),
    waitForDisplayed: (options) => wait((found) => found.checkVisibility(), "displayed", options),
    waitForEnabled: (options) => wait((found) => !found.disabled, "enabled", options),
    getText: async () => (await inside((found) => found.innerText)) ?? "",
    getValue: () => inside((found) => found.value),
    click: async () => {
      await element.waitForEnabled();
      await inside((found) => {
        found.focus();
        found.click();
      });
    },
    setValue: async (value) => {
      await element.waitForEnabled();
      await inside((found) => {
        found.focus();
        found.select();
      });
      await send("Input.insertText", { text: value });
    },
    selectByAttribute: async (attribute, value) => {
      await waitUntil(
        () =>
          inside(
            (found, attribute, value) => {
              const option = [...found.options].find((option) => option.getAttribute(attribute) === value);
              if (!option || found.disabled) return false;
              found.value = option.value;
              found.dispatchEvent(new Event("input", { bubbles: true }));
              found.dispatchEvent(new Event("change", { bubbles: true }));
              return true;
            },
            attribute,
            value,
          ),
        { timeoutMsg: `${name}: no option with ${attribute} ${value}` },
      );
    },
  };
  return element;
}

globalThis.$ = (selector) => find(selector);
globalThis.browser = {
  execute,
  pause,
  waitUntil,
  keys: async (key) => {
    if (key !== "Tab") throw new Error(`the key ${key} is not known here`);
    for (const type of ["rawKeyDown", "keyUp"]) {
      await send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: 9 });
    }
  },
  takeScreenshot: async () => (await send("Page.captureScreenshot", { format: "png" })).data,
  // The page gets this size at 100 %, whatever the screen and its scaling.
  setWindowSize: (width, height) =>
    send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }),
};

const steps = [];
const it = (name, run) => steps.push({ name, run });
it.skip = () => {};
globalThis.it = it;
globalThis.before = (run) => steps.unshift({ name: "getting ready", run });
globalThis.describe = (_name, define) => define();

const folder = mkdtempSync(path.join(os.tmpdir(), "sh201-pictures-"));
const settings = path.join(folder, "webview");
const editor = spawn(executable, [], {
  stdio: "ignore",
  env: {
    ...process.env,
    SH201_EMULATOR: "1",
    SH201_BACKUPS_DIR: path.join(folder, "backups"),
    SH201_LIBRARY_DIR: path.join(folder, "library"),
    SH201_RECORDINGS_DIR: path.join(folder, "recordings"),
    WEBVIEW2_USER_DATA_FOLDER: settings,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
  },
});

try {
  send = await attach();
  // Otherwise the editor would run with the settings of the person at the PC.
  if (!existsSync(settings) || readdirSync(settings).length === 0) {
    throw new Error("the editor does not use the fresh settings folder");
  }
  await send("Emulation.setFocusEmulationEnabled", { enabled: true });
  // Windows' scroll bars take room from the page, which the script does not count on.
  await send("Emulation.setScrollbarsHidden", { hidden: true });
  await import("./docs-screenshots.js");
  for (const { name, run } of steps) {
    await run();
    console.log(`✓ ${name}`);
  }
} catch (error) {
  console.error("✖", error);
  process.exitCode = 1;
} finally {
  editor.kill();
  await pause(1500);
  try {
    rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  } catch {
    console.error(`${folder} is still in use; it can be deleted later.`);
  }
}
process.exit();
