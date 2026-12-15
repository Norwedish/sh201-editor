// Smoke test of the SYSTEM area (Task 22a), against the emulator: the
// editor reads System Common when it connects, writes a changed setting,
// follows one changed on the synth, and leaves the settings unusable when
// the synth does not send them.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** The control of a parameter, by its key, such as "system.local_switch". */
function control(key) {
  return $(`[data-param="${key}"]`);
}

async function waitForEmulator(key, value) {
  const [block, param] = key.split(".");
  await browser.waitUntil(async () => (await invoke("emulator_value", { block, param })) === value, {
    timeout: 5000,
    timeoutMsg: `the emulator never got ${key} = ${value}`,
  });
}

/** Waits until the patch's controls work, or until they do not. */
async function waitForReady(ready) {
  const level = await $('[data-param="common.level"] [role="slider"]');
  await browser.waitUntil(async () => (await level.getAttribute("aria-disabled")) === String(!ready), {
    timeout: 8000,
    timeoutMsg: ready ? "the controls never became ready" : "the controls never stopped",
  });
}

/** Connects to the emulator and waits until the patch's controls work. */
async function connect() {
  const select = await $("#connection-select");
  await select.waitForExist();
  await browser.waitUntil(async () => (await select.getValue()) !== "", {
    timeout: 5000,
    timeoutMsg: "no connection options appeared",
  });
  await select.selectByAttribute("value", "emulator");
  await $("#connect-button").click();
  await waitForReady(true);
}

describe("The system area against the emulator", () => {
  before(async () => {
    // A setting the editor has to read: the emulator starts at the minimum.
    await invoke("emulator_panel_change", { block: "system", param: "d_beam_sens", value: 6 });
    await connect();
  });

  it("shows the system settings it read on connecting", async () => {
    const sensitivity = await (await control("system.d_beam_sens")).$(".readout");
    await browser.waitUntil(async () => (await sensitivity.getText()) === "6", {
      timeout: 5000,
      timeoutMsg: "the D Beam sensitivity never showed 6",
    });
  });

  it("writes a setting that is switched in the editor", async () => {
    await (await (await control("system.local_switch")).$('button[role="switch"]')).click();
    await waitForEmulator("system.local_switch", 1);
  });

  it("tunes to exactly 440.00 Hz with a double-click on Master Tune", async () => {
    // The emulator starts at the lowest tuning, 415.30 Hz.
    const tune = await (await control("system.master_tune")).$('[role="slider"]');
    await tune.doubleClick();
    await waitForEmulator("system.master_tune", 1024);
    expect(await tune.getAttribute("aria-valuetext")).toBe("440.00 Hz");
  });

  it("follows a setting changed on the synth", async () => {
    await invoke("emulator_panel_change", { block: "system", param: "tx_edit_data", value: 1 });
    const button = await (await control("system.tx_edit_data")).$('button[role="switch"]');
    await browser.waitUntil(async () => (await button.getAttribute("aria-checked")) === "true", {
      timeout: 5000,
      timeoutMsg: "Edit data never showed on",
    });
    await (await $("#system")).scrollIntoView();
    await browser.saveScreenshot("e2e/screenshots/system.png");
  });

  it("leaves the settings unusable when the synth does not send them", async () => {
    // Disconnects first, so that the controls of this connection are not
    // mistaken for those of the next.
    await $("#connect-button").click();
    await waitForReady(false);
    await invoke("emulator_ignore_system", { ignore: true });
    await connect();
    const button = await (await control("system.local_switch")).$('button[role="switch"]');
    expect(await button.isEnabled()).toBe(false);
    await invoke("emulator_ignore_system", { ignore: false });
  });
});
