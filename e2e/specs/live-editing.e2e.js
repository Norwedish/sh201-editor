// Smoke test of live editing (Task 20), against the emulator that the debug
// build offers: a knob sends its value to the synth, and what changes on the
// emulated panel reaches the knobs.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** The knob or slider of a parameter, by its key, such as "upper.filter_cutoff". */
function knob(key) {
  return $(`[data-param="${key}"] [role="slider"]`);
}

async function waitForKnob(key, value) {
  const element = await knob(key);
  await browser.waitUntil(async () => (await element.getAttribute("aria-valuenow")) === String(value), {
    timeout: 5000,
    timeoutMsg: `${key} never showed ${value}`,
  });
}

describe("Live editing against the emulator", () => {
  before(async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    await browser.waitUntil(async () => (await select.getValue()) !== "", {
      timeout: 5000,
      timeoutMsg: "no connection options appeared",
    });
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    // The knobs work once the patch has been read.
    const cutoff = await knob("upper.filter_cutoff");
    await browser.waitUntil(async () => (await cutoff.getAttribute("aria-disabled")) === "false", {
      timeout: 5000,
      timeoutMsg: "the knobs never became ready",
    });
  });

  it("sends a knob's value to the synth", async () => {
    const cutoff = await knob("upper.filter_cutoff");
    await cutoff.click();
    // One key at a time: WebdriverIO presses the keys of an array together.
    for (const value of [1, 2, 3]) {
      await browser.keys("ArrowUp");
      await waitForKnob("upper.filter_cutoff", value);
    }
    await browser.waitUntil(
      async () => (await invoke("emulator_value", { block: "upper", param: "filter_cutoff" })) === 3,
      { timeout: 5000, timeoutMsg: "the emulator never got the value" },
    );
  });

  it("shows a control moved on the synth, which sends a CC", async () => {
    await invoke("emulator_panel_change", { block: "upper", param: "filter_resonance", value: 100 });
    await waitForKnob("upper.filter_resonance", 100);
  });

  it("shows a parameter changed on the synth, which sends a DT1", async () => {
    await invoke("emulator_panel_change", { block: "upper", param: "amp_overdrive_drive", value: 33 });
    await waitForKnob("upper.amp_overdrive_drive", 33);
    await browser.pause(500);
    await browser.saveScreenshot("e2e/screenshots/live-editing.png");
  });

  it("reads the patch again when another patch is chosen on the synth", async () => {
    await invoke("emulator_choose_patch", { number: 2 });
    await waitForKnob("upper.filter_resonance", 0);
    await waitForKnob("upper.amp_overdrive_drive", 0);
    await waitForKnob("upper.filter_cutoff", 0);
  });
});
