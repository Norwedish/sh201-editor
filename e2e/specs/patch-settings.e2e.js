// Smoke test of the PATCH and PATCH SETTINGS areas (Task 22), against the
// emulator: the controls they are the first to use change the emulator's
// temporary patch.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** The control of a parameter, by its key, such as "common.keyboard_mode". */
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

describe("The patch areas against the emulator", () => {
  before(async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    await browser.waitUntil(async () => (await select.getValue()) !== "", {
      timeout: 5000,
      timeoutMsg: "no connection options appeared",
    });
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    const level = await $('[data-param="common.level"] [role="slider"]');
    await browser.waitUntil(async () => (await level.getAttribute("aria-disabled")) === "false", {
      timeout: 5000,
      timeoutMsg: "the controls never became ready",
    });
  });

  it("steps the keyboard mode with its button, and chooses a part with LOWER", async () => {
    await (await (await control("common.keyboard_mode")).$("button.step")).click();
    await waitForEmulator("common.keyboard_mode", 1);
    await (await (await control("common.keyboard_part")).$('button[aria-label="LOWER"]')).click();
    await waitForEmulator("common.keyboard_part", 1);
  });

  it("turns the delay on with FX ON", async () => {
    await (await (await control("common.delay_switch")).$('button[role="switch"]')).click();
    await waitForEmulator("common.delay_switch", 1);
  });

  it("chooses the arpeggio's grid in a dropdown", async () => {
    await (await (await control("arpeggioCommon.grid")).$("select")).selectByVisibleText("1/16");
    await waitForEmulator("arpeggioCommon.grid", 5);
  });

  it("chooses a controller's destination in the matrix", async () => {
    await (await (await control("common.modulation_destination")).$('button[aria-label="Modulation: BOTH"]')).click();
    await waitForEmulator("common.modulation_destination", 2);
    await browser.saveScreenshot("e2e/screenshots/patch-settings.png");
  });
});
