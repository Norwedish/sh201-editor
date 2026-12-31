// Smoke test of the AUDIO area and its strip (Task 50), against the
// emulator, whose test tone goes to emulated devices that play nothing: the
// sound goes on, the meter moves, and a recording leaves a file.

import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";

function waitFor(check, message, timeout = 10000) {
  return browser.waitUntil(check, { timeout, timeoutMsg: message });
}

const text = (selector) => browser.execute((selector) => document.querySelector(selector)?.textContent.trim() ?? null, selector);
const loudness = (root) =>
  browser.execute((root) => Number(document.querySelector(`${root} [role="meter"]`)?.getAttribute("aria-valuenow")), root);
const recordings = () => readdirSync(process.env.SH201_RECORDINGS_DIR);

async function connect() {
  const select = await $("#connection-select");
  await select.waitForExist();
  await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
  await select.selectByAttribute("value", "emulator");
  await $("#connect-button").click();
  await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the patch was never read");
}

describe("The AUDIO area against the emulator", () => {
  before(async () => {
    // As the first time, whatever an earlier run left behind.
    await browser.execute(() => {
      localStorage.removeItem("sh201-editor.audio");
      location.reload();
    });
    await browser.pause(1000);
    await connect();
  });

  // The other smoke tests share the editor's storage.
  after(() => browser.execute(() => localStorage.removeItem("sh201-editor.audio")));

  it("is off at first, and plays once it is turned on", async () => {
    await $("#audio").waitForExist();
    await waitFor(async () => (await text("#audio-status")) === "Off", "the sound was not off");
    expect(await loudness("#audio")).toBe(-60);
    await (await $('#audio [aria-label="Sound to the PC"]')).click();
    await waitFor(async () => /^Playing, \d+ ms$/.test(await text("#audio-status")), "it never played");
    // The test tone's peak.
    await waitFor(async () => Math.abs((await loudness("#audio")) + 20) <= 1, "the meter never moved");
  });

  it("plays on the chosen device", async () => {
    const list = await $('#audio [aria-label="Play on"]');
    await waitFor(async () => (await $$('#audio [aria-label="Play on"] option')).length === 3, "no devices in the list");
    await list.selectByVisibleText("Emulated headphones");
    await waitFor(async () => /^Playing/.test(await text("#audio-status")), "it never played there");
    const stored = await browser.execute(() => JSON.parse(localStorage.getItem("sh201-editor.audio")));
    expect(stored).toMatchObject({ on: true, device: { name: "Emulated headphones" }, level: 0 });
    await browser.saveScreenshot("e2e/screenshots/audio-area.png");
  });

  it("records to a WAV file", async () => {
    await (await $('#audio [aria-label="Record"]')).click();
    await waitFor(async () => (await text('#audio [aria-label="Length of the recording"]')) === "00:01", "no recording ran");
    await (await $('#audio [aria-label="Record"]')).click();
    await waitFor(async () => (await text("#recording-status")).startsWith("Saved as SH-201 "), "it was never saved");
    const [file, ...others] = recordings();
    expect(others).toEqual([]);
    expect(await text("#recording-status")).toBe(`Saved as ${file}`);
    const wav = readFileSync(path.join(process.env.SH201_RECORDINGS_DIR, file));
    expect(wav.toString("latin1", 0, 4)).toBe("RIFF");
    // 24-bit stereo at 44.1 kHz, at least a second of it.
    expect(wav.readUInt32LE(40)).toBe(wav.length - 44);
    expect(wav.length).toBeGreaterThan(44_100 * 6);
  });

  it("shows the strip only while the area is out of view", async () => {
    const strip = () => browser.execute(() => document.querySelector("#audio-strip") !== null);
    expect(await strip()).toBe(false);
    const height = await browser.execute(() => document.documentElement.scrollHeight);
    await browser.execute(() => document.querySelector('.jump a[href="#lower"]').click());
    await waitFor(strip, "the strip never came");
    expect(await browser.execute(() => document.documentElement.scrollHeight)).toBe(height);
    // The heading that the link leads to is not under the strip.
    const [heading, bottom] = await browser.execute(() => [
      document.querySelector("#lower-title").getBoundingClientRect().top,
      document.querySelector("#audio-strip").getBoundingClientRect().bottom,
    ]);
    expect(heading).toBeGreaterThanOrEqual(bottom);
    await waitFor(async () => (await loudness("#audio-strip")) > -30, "the strip's meter does not move");
    await browser.saveScreenshot("e2e/screenshots/audio-strip.png");
    // The keyboard goes back up to controls that are covered now.
    await browser.execute(() => document.querySelector("#lower button:enabled").focus());
    for (let presses = 0; presses < 12; presses++) await browser.keys(["Shift", "Tab"]);
    const focus = () =>
      browser.execute(() => ({
        inUpper: document.querySelector("#upper").contains(document.activeElement),
        top: document.activeElement.getBoundingClientRect().top,
        covered: document.querySelector("#audio-strip").getBoundingClientRect().bottom,
      }));
    const { inUpper, top, covered } = await focus();
    expect(inUpper).toBe(true);
    expect(top).toBeGreaterThanOrEqual(covered);
    // Both control the same sound.
    await (await $('#audio-strip [aria-label="Sound to the PC"]')).click();
    await waitFor(async () => (await text("#audio-status")) === "Off", "the strip did not turn it off");
    await (await $('#audio-strip [aria-label="Sound to the PC"]')).click();
    await browser.execute(() => document.querySelector('.jump a[href="#audio"]').click());
    await waitFor(async () => !(await strip()), "the strip never went");
  });

  it("stops with the connection, and starts again with the next one", async () => {
    await (await $('#audio [aria-label="Record"]')).click();
    await waitFor(async () => (await text('#audio [aria-label="Length of the recording"]')) === "00:01", "no recording ran");
    await $("#unplug-button").click();
    await waitFor(async () => (await text("#connection-status .headline")) === "The connection was lost", "nothing noticed");
    await waitFor(() => recordings().length === 2, "the recording is gone");
    await connect();
    await waitFor(async () => /^Playing/.test(await text("#audio-status")), "it did not start again");
  });
});
