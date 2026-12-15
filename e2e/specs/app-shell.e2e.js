// Smoke test of the editor behaving as an app rather than a web page, as the
// owner asked on 2026-12-15: its text cannot be selected, and a right click
// opens no browser menu. Windows' browser shortcut keys, such as F5 and
// Ctrl+F, are turned off in tauri.conf.json, which this test on Linux cannot
// reach.

/** The text that is selected on the page. */
function selection() {
  return browser.execute(() => window.getSelection()?.toString() ?? "");
}

describe("The editor as an app", () => {
  before(async () => {
    await $("#settings-title").waitForExist();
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
});
