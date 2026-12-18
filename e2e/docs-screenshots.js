// The pictures of the setup guides and the README (Task 27). Run with
// `npm run screenshots`, or `xvfb-run -a npm run screenshots` without a
// display. Like the smoke test, it drives a debug build with the emulator,
// and it saves the pictures in docs/images/.
//
// That build cannot show Windows' USB setup or the SH-201's port on Linux,
// so the script stages them: it answers a few of the frontend's commands
// itself and starts the frontend again, and the real panels then show those
// states. The answers copy the backend's: its labels, details and statuses.
// The patch on the panel is the emulator's, with a made-up name.

import { mkdirSync, writeFileSync } from "node:fs";
import { cropImage, cropPng, decodePng, encodePng, stackImages } from "./png.js";

const IMAGES = "docs/images";
/** The room around an element in its picture, in CSS pixels. */
const MARGIN = 10;
/** The window's size for the guides' pictures, as width and height. */
const GUIDES_WINDOW = [1600, 1000];
const PATCH_NAME = "Demo Lead";

const USB = { id: "usb", label: "SH-201 (USB)" };
const ALSA_PORT = "SH-201:SH-201 MIDI 1 20:0";
const ALSA = { id: `midi:${ALSA_PORT}`, label: ALSA_PORT };
/** Higher than the number of any status the backend gives in this run, so a staged status wins. */
const STAGED = 1_000_000;

const needsSetup = {
  seq: STAGED,
  status: { state: "failed", problem: "needsSetup", detail: "the SH-201 is plugged in, but has no driver" },
};
const connectedTo = (connection, seq = STAGED) => ({
  seq,
  status: { state: "connected", connection, deviceId: 0x10, revision: [0, 3, 0, 0] },
});
const windowsAccess = (setUp) => ({ state: "windows", setUp, otherTool: [] });
const SET_UP_PORT = { port: "Port_#0003.Hub_#0001", pluggedIn: true };

/**
 * Starts the frontend again, with `answers` as the answers of those
 * commands. Every other command still reaches the backend.
 *
 * Tauri does not let a page replace its `invoke`, but on Linux every call
 * goes out through `fetch` to the address `ipc://localhost/<command>`, and
 * the answer comes back as JSON with the header `Tauri-Response: ok`. So
 * the script answers those requests itself.
 */
async function stage(answers) {
  const error = await browser.execute(async (answers) => {
    window.backendFetch ??= window.fetch.bind(window);
    window.fetch = (input, init) => {
      const url = typeof input === "string" ? input : input.url;
      const command = /^ipc:\/\/localhost\/([^?#]+)/.exec(url)?.[1];
      if (command && decodeURIComponent(command) in answers) {
        const answer = JSON.stringify(answers[decodeURIComponent(command)]);
        const headers = { "Content-Type": "application/json", "Tauri-Response": "ok" };
        return Promise.resolve(new Response(answer, { headers }));
      }
      return window.backendFetch(input, init);
    };
    const entry = document.querySelector('script[type="module"][src]');
    document.getElementById("app").replaceChildren();
    try {
      // Under a new address the module runs again and mounts a new frontend.
      await import(`${entry.src}#staged-${Date.now()}`);
      return "";
    } catch (error) {
      return String(error);
    }
  }, answers);
  if (error) throw new Error(`the frontend did not start again: ${error}`);
  await $("#connection-status").waitForExist();
}

/**
 * Saves a picture of the element, with a margin. It is cut out of a picture
 * of the window: WebKitGTK's pictures of single elements come out black for
 * some, such as the top bar's.
 */
async function picture(name, selector, margin = MARGIN) {
  // WebKitGTK can hand out the previous frame right after a change.
  await browser.pause(800);
  const shot = Buffer.from(await browser.takeScreenshot(), "base64");
  const box = await browser.execute((selector) => {
    const { x, y, width, height } = document.querySelector(selector).getBoundingClientRect();
    return { x, y, width, height, scale: window.devicePixelRatio };
  }, selector);
  const png = cropPng(shot, {
    x: (box.x - margin) * box.scale,
    y: (box.y - margin) * box.scale,
    width: (box.width + 2 * margin) * box.scale,
    height: (box.height + 2 * margin) * box.scale,
  });
  writeFileSync(`${IMAGES}/${name}.png`, png);
}

/** Whether a row of the panel has wrapped a section onto a line of its own. */
function wraps() {
  return browser.execute(() =>
    [...document.querySelectorAll(".panel .row")].some((row) => {
      const tops = [...row.querySelectorAll(":scope > .section")].map((section) =>
        Math.round(section.getBoundingClientRect().top),
      );
      return new Set(tops).size > 1;
    }),
  );
}

/**
 * Makes the window as wide as the panel's widest row, measured the way
 * src/lib/sections/fit.ts does at 100%, so that every row is on one line.
 * Auto enlarges the page only in a wider window, so it stays at 100%.
 */
async function fitWindowToPanel(height) {
  const width = await browser.execute(() => {
    const panel = document.querySelector(".panel");
    const sides = (element) => {
      const style = getComputedStyle(element);
      return element.offsetWidth - element.clientWidth + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
    };
    panel.classList.add("measure");
    const rows = [...panel.querySelectorAll(".row")].map((row) => row.getBoundingClientRect().width);
    panel.classList.remove("measure");
    return Math.ceil(Math.max(...rows) + sides(panel.querySelector(".area")) + sides(document.body));
  });
  await browser.setWindowSize(width, height);
  await browser.waitUntil(async () => (await $("#zoom-level").getText()) === "100%" && !(await wraps()), {
    timeout: 5000,
    timeoutMsg: `in a window ${width} pixels wide, a row still wraps, or Auto enlarged the page`,
  });
}

/**
 * Saves a picture of the whole page: the top bar, and below it every part
 * of the panel. WebKit pictures only what the window shows, so the script
 * scrolls the page and stacks strips of the window: first the window with
 * the top bar, then each time the rows below the sticky top bar that are
 * not in the picture yet.
 */
async function wholePage(name) {
  // A scroll bar would stand somewhere else in every strip, and the
  // footer of a debug build is not in the editor that people get.
  const page = await browser.execute(() => {
    const style = document.createElement("style");
    style.id = "whole-page";
    style.textContent =
      "html { scrollbar-width: none; } ::-webkit-scrollbar { display: none; } #app > footer { display: none; }";
    document.head.append(style);
    window.scrollTo(0, 0);
    return {
      bar: Math.ceil(document.querySelector("header.topbar").getBoundingClientRect().bottom),
      height: document.documentElement.scrollHeight,
      width: window.innerWidth,
      view: window.innerHeight,
      scale: window.devicePixelRatio,
      // What Auto set, if it enlarged the page (src/lib/sections/fit.ts).
      zoom: document.documentElement.style.zoom || "1",
    };
  });
  if (Number(page.zoom) !== 1) throw new Error(`the page has zoom ${page.zoom}, and the strips need 100%`);
  const strips = [];
  // The page's rows in the picture so far, in CSS pixels.
  let done = 0;
  while (done < page.height) {
    const top = await browser.execute(
      (y) => {
        window.scrollTo(0, y);
        return window.scrollY;
      },
      done === 0 ? 0 : done - page.bar,
    );
    // WebKitGTK can hand out the previous frame right after a change.
    await browser.pause(800);
    const shot = decodePng(Buffer.from(await browser.takeScreenshot(), "base64"));
    // The window's rows that are not in the picture yet.
    const from = done - top;
    const to = Math.min(page.view, page.height - top);
    if (done > 0 && from < page.bar) throw new Error("the top bar hides rows that are not in the picture yet");
    if (to <= from) throw new Error("the page did not scroll");
    strips.push(
      cropImage(shot, { x: 0, y: from * page.scale, width: page.width * page.scale, height: (to - from) * page.scale }),
    );
    done = top + to;
  }
  await browser.execute(() => {
    document.getElementById("whole-page").remove();
    window.scrollTo(0, 0);
  });
  writeFileSync(`${IMAGES}/${name}.png`, encodePng(stackImages(strips)));
}

/** Calls a command of the backend, as the frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

async function waitForStatus(text) {
  const status = await $("#connection-status");
  await browser.waitUntil(async () => (await status.getText()).includes(text), {
    timeout: 10000,
    timeoutMsg: `the status never said "${text}"`,
  });
}

describe("Pictures for the guides and the README", () => {
  before(async () => {
    mkdirSync(IMAGES, { recursive: true });
    await browser.setWindowSize(...GUIDES_WINDOW);
    const select = await $("#connection-select");
    await select.waitForExist();
    await browser.waitUntil(async () => (await select.getValue()) !== "", { timeout: 5000 });
  });

  it("the editor, for the README", async () => {
    const select = await $("#connection-select");
    await select.selectByAttribute("value", "emulator");
    await browser.waitUntil(async () => (await select.getValue()) === "emulator", { timeout: 5000 });
    await $("#connect-button").click();
    await waitForStatus("Connected to Emulator");
    const name = await $("#patch-name");
    await name.waitForEnabled();
    await name.setValue(PATCH_NAME);
    await browser.keys("Tab");
    // The emulator starts with both receive switches off, so the patch bar
    // would say that the synth ignores a patch chosen in the editor.
    for (const param of ["rx_program_change", "rx_bank_select"]) {
      await invoke("set_param", { block: "system", param, value: 1 });
    }
    await stage({
      connection_options: [USB],
      connection_status: connectedTo(USB.label),
      usb_access: windowsAccess([SET_UP_PORT]),
    });
    await browser.waitUntil(async () => (await $("#patch-name").getValue()) === PATCH_NAME, {
      timeout: 5000,
      timeoutMsg: "the panel never showed the patch's name",
    });
    await browser.waitUntil(
      async () => !(await $("main").getText()).includes("The synth ignores patches chosen here"),
      { timeout: 5000, timeoutMsg: "the patch bar still says that the synth ignores a chosen patch" },
    );
    await fitWindowToPanel(GUIDES_WINDOW[1]);
    await wholePage("editor");
    await browser.setWindowSize(...GUIDES_WINDOW);
  });

  it("Windows: the USB setup, from the missing driver to the connection", async () => {
    await stage({
      connection_options: [USB],
      connection_status: needsSetup,
      set_up_usb: "done",
      connect: connectedTo(USB.label, STAGED + 1),
      usb_access: windowsAccess([]),
    });
    await waitForStatus("The SH-201 has no USB driver yet");
    await picture("windows-needs-setup", "section.connection");
    await $("#setup-button").click();
    await waitForStatus(`Connected to ${USB.label}`);
    await picture("windows-connected", "section.connection");
  });

  it("Windows: the USB setup in the editor's settings", async () => {
    await stage({
      connection_options: [USB],
      connection_status: connectedTo(USB.label),
      usb_access: windowsAccess([SET_UP_PORT]),
    });
    await $("#editor-settings-button").click();
    await $("#usb-access-ports").waitForDisplayed();
    await picture("windows-usb-access", "#editor-settings-dialog", 0);
    await $("#editor-settings-dialog").$("button=Close").click();
  });

  it("Linux: connected through the SH-201's ALSA port", async () => {
    await stage({
      connection_options: [ALSA],
      connection_status: connectedTo(ALSA_PORT),
      usb_access: { state: "notWindows" },
    });
    await waitForStatus(`Connected to ${ALSA_PORT}`);
    await picture("linux-connected", "section.connection");
  });
});
