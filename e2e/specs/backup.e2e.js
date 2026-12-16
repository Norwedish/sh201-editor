// Smoke test of backup and restore (Task 23), against the emulator: a
// backup saves the 32 user patches, and a restore of one ticked slot, after
// a confirmation, brings that slot back. The Open dialog of "Other file"
// is native and is not driven here.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

function waitFor(check, message, timeout = 10000) {
  return browser.waitUntil(check, { timeout, timeoutMsg: message });
}

describe("Backup and restore against the emulator", () => {
  before(async () => {
    await invoke("emulator_name_user_patch", { number: 2, name: "Second" });
    const select = await $("#connection-select");
    await select.waitForExist();
    await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the patch was never read");
  });

  it("backs up the 32 user patches into a new file", async () => {
    await (await $("#backup-button")).click();
    await waitFor(() => $("#backup-dialog").isDisplayed(), "the BACKUP window never opened");
    await (await $("#back-up-now")).click();
    // The emulator answers as slowly as the SH-201: about half a second a patch.
    await waitFor(
      async () => (await $("#backup-result").getText()).startsWith("Saved as"),
      "the backup never finished",
      40000,
    );
    await waitFor(async () => (await $$("#backup-list option")).length === 1, "the new backup is not in the list");
  });

  it("restores one ticked slot after a confirmation", async () => {
    await invoke("emulator_name_user_patch", { number: 2, name: "Changed" });
    // The newest backup is chosen at first, with every slot ticked.
    await waitFor(async () => (await $$("#restore-slots input:checked")).length === 32, "the slots never showed");
    await browser.saveScreenshot("e2e/screenshots/backup-dialog.png");
    await (await $("#restore-none")).click();
    // Each slot is named with the patch the backup holds for it. (WebKit's
    // getText() leaves out the name fields, though they show; the accessible
    // name carries the same text.)
    const second = await $('#restore-slots input[aria-label="USER A-2 Second"]');
    expect(await second.isExisting()).toBe(true);
    await second.click();
    expect(await (await $("#restore-start")).getText()).toBe("RESTORE 1 PATCH…");
    await (await $("#restore-start")).click();
    await waitFor(() => $("#restore-confirm-dialog").isDisplayed(), "no confirmation came");
    expect(await (await $("#restore-confirm-text")).getText()).toContain("replaces the one in USER A-2");
    await (await $("#restore-confirm")).click();
    await waitFor(
      async () => (await $("#restore-result").getText()).startsWith("Restored 1"),
      "the restore never finished",
      20000,
    );
    expect(await invoke("emulator_user_patch_name", { number: 2 })).toBe("Second");
    await browser.saveScreenshot("e2e/screenshots/backup.png");
  });
});
