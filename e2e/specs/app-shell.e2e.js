// Smoke test of the editor behaving as an app rather than a web page, as the
// owner asked on 2026-12-15: its text cannot be selected, and a right click
// opens no browser menu. Windows' browser shortcut keys, such as F5 and
// Ctrl+F, are turned off in tauri.conf.json, which this test on Linux cannot
// reach.

/** The text that is selected on the page. */
function selection() {
  return browser.execute(() => window.getSelection()?.toString() ?? "");
}

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

describe("The editor as an app", () => {
  before(async () => {
    // In view, not only there: the window opens maximized and can still be
    // growing, and a double click goes through actions, which do not scroll.
    await $("#settings-title").waitForDisplayed({ withinViewport: true });
  });

  it("selects no text when a title is double-clicked", async () => {
    await (await $("#settings-title")).doubleClick();
    expect(await selection()).toBe("");
  });

  it("selects no text with Ctrl+A", async () => {
    await (await $("#settings-title")).click();
    await browser.keys(["Control", "a"]);
    expect(await selection()).toBe("");
  });

  it("opens no menu on a right click", async () => {
    const notCancelled = await browser.execute(() => {
      const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
      return document.getElementById("settings-title")?.dispatchEvent(event);
    });
    expect(notCancelled).toBe(false);
  });

  // Task 26a: the settings hold only the USB setup, which only Windows has.
  it("shows no editor settings on Linux, where the SH-201 needs no USB setup", async () => {
    expect(await invoke("usb_access")).toEqual({ state: "notWindows" });
    expect(await $("#editor-settings-button").isExisting()).toBe(false);
    expect(await $("#backup-button").isExisting()).toBe(true);
  });
});
