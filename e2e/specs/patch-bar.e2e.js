// Smoke test of the patch bar (Task 22b), against the emulator: the name and
// the current patch, choosing a patch, the confirmation before unsaved
// changes are discarded, and WRITE with its own target slot.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** The control of a parameter, by its key. */
function control(key) {
  return $(`[data-param="${key}"]`);
}

/** A key of the patch bar, such as "NUMBER 3". */
function patchKey(name) {
  return $(`#patch-keys button[aria-label="${name}"]`);
}

function waitFor(check, message) {
  return browser.waitUntil(check, { timeout: 8000, timeoutMsg: message });
}

describe("The patch bar against the emulator", () => {
  before(async () => {
    // A user patch to choose, and one that a WRITE replaces.
    await invoke("emulator_name_user_patch", { number: 3, name: "Third" });
    await invoke("emulator_name_user_patch", { number: 10, name: "Old Ten" });
    const select = await $("#connection-select");
    await select.waitForExist();
    await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the current patch never showed");
  });

  it("disables the patch keys while the synth ignores patch changes", async () => {
    // The emulator starts with Receive Program Change and Bank Select off.
    expect(await (await patchKey("NUMBER 3")).isEnabled()).toBe(false);
    expect(await $("#patch-choice-warning").isDisplayed()).toBe(true);
  });

  it("chooses a patch once the receive switches are on, and reads it", async () => {
    await (await (await control("system.rx_program_change")).$('button[role="switch"]')).click();
    await (await (await control("system.rx_bank_select")).$('button[role="switch"]')).click();
    const third = await patchKey("NUMBER 3");
    await waitFor(() => third.isEnabled(), "NUMBER 3 never became usable");
    await third.click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-3", "USER A-3 never became current");
    await waitFor(async () => (await $("#patch-name").getValue()) === "Third", "the name never showed");
    expect(await $("#edited").isDisplayed()).toBe(false);
  });

  it("asks before it discards unsaved changes", async () => {
    const level = await $('[data-param="common.level"] [role="slider"]');
    await level.click();
    await browser.keys("ArrowUp");
    await waitFor(() => $("#edited").isDisplayed(), "EDITED never showed");
    await (await patchKey("NUMBER 4")).click();
    await waitFor(() => $("#discard-dialog").isDisplayed(), "no confirmation came");
    await (await $("#discard-cancel")).click();
    await waitFor(async () => !(await $("#discard-dialog").isDisplayed()), "the confirmation stayed");
    expect(await $("#current-patch").getText()).toBe("USER A-3");
  });

  it("writes the edited patch to a USER slot of its own choice, naming the patch it replaces", async () => {
    await (await $("#patch-name")).setValue("Mine");
    await (await $("#write-button")).click();
    await waitFor(() => $("#write-dialog").isDisplayed(), "the WRITE dialog never opened");
    // USER B-2 is user patch 10.
    await (await $('#write-dialog button[aria-label="BANK B"]')).click();
    await (await $('#write-dialog button[aria-label="NUMBER 2"]')).click();
    await waitFor(async () => (await $("#write-replaces").getText()).includes("Old Ten"), "the replaced name never showed");
    await browser.saveScreenshot("e2e/screenshots/write-dialog.png");
    await (await $("#write-confirm")).click();
    await waitFor(
      async () => (await invoke("emulator_user_patch_name", { number: 10 })) === "Mine",
      "USER B-2 never held the patch",
    );
    await waitFor(async () => !(await $("#write-dialog").isDisplayed()), "the WRITE dialog stayed open");
    expect(await $("#edited").isDisplayed()).toBe(false);
    await browser.saveScreenshot("e2e/screenshots/patch-bar.png");
  });
});
