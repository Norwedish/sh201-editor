// Smoke test of the patch library (Task 25), against the emulator: saving
// the current patch, renaming and tagging it, reading a user slot, filters
// and search, listening through the temporary patch (with the question when
// the patch has changes), sending a patch to a user slot, and deleting one.
// Import and export go through native dialogs, which are not driven here;
// the backend's tests cover them.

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

/** The names of the library's patches, sorted as the window lists them. */
async function names() {
  const listing = await invoke("library_list");
  return listing.entries.map((entry) => entry.name.trim());
}

/** Chooses a patch in the window's list by its name. */
async function choose(name) {
  const listing = await invoke("library_list");
  const entry = listing.entries.find((candidate) => candidate.name.trim() === name);
  await (await $("#library-list")).selectByAttribute("value", entry.id);
  // WebKit's getText() leaves out text cut off with an ellipsis, though it
  // shows, so the heading is read as its text content.
  await waitFor(
    async () => (await $("#library-selected").getProperty("textContent")) === name,
    `${name} was never chosen`,
  );
}

const result = () => $("#library-result").getText();
const listed = async () => (await $$("#library-list option")).length;

describe("The patch library against the emulator", () => {
  before(async () => {
    await invoke("emulator_name_user_patch", { number: 2, name: "Second" });
    const select = await $("#connection-select");
    await select.waitForExist();
    await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the patch was never read");
  });

  it("saves the current patch, read fresh from the synth", async () => {
    await (await $("#library-button")).click();
    await waitFor(() => $("#library-dialog").isDisplayed(), "the LIBRARY window never opened");
    expect(await $("#library-count").getText()).toBe("The library is empty.");
    await (await $("#library-save-current")).click();
    await waitFor(async () => (await result()).startsWith("Saved"), "the patch was never saved");
    expect(await listed()).toBe(1);
    expect(await $("#library-source").getText()).toBe("SH-201, USER A-1");
  });

  it("renames and tags a patch", async () => {
    await (await $("#library-name")).setValue("Saved Lead");
    await (await $("#library-rename")).click();
    await waitFor(async () => (await result()) === "Renamed to “Saved Lead”.", "the patch was never renamed");
    await (await $("#library-tag-input")).setValue("warm, Lead");
    await (await $("#library-tag-add")).click();
    await waitFor(async () => (await $$("#library-tags .chip")).length === 2, "the tags never showed");
    expect(await names()).toEqual(["Saved Lead"]);
    const [entry] = (await invoke("library_list")).entries;
    expect(entry.tags).toEqual(["warm", "Lead"]);
  });

  it("reads a chosen user slot from the synth", async () => {
    await (await $("#library-read-slots")).click();
    await waitFor(() => $("#library-read-dialog").isDisplayed(), "the slots never showed");
    await (await $('#library-read-grid input[aria-label="USER A-2"]')).click();
    expect(await (await $("#library-read-start")).getText()).toBe("READ 1 PATCH");
    await (await $("#library-read-start")).click();
    await waitFor(async () => (await result()) === "Added 1 patch.", "the slot was never read", 20000);
    expect(await $("#library-read-dialog").isDisplayed()).toBe(false);
    expect(await names()).toEqual(["Saved Lead", "Second"]);
    const second = (await invoke("library_list")).entries.find((entry) => entry.name.trim() === "Second");
    expect(second.source).toBe("SH-201, USER A-2");
  });

  it("filters on a tag and searches", async () => {
    await waitFor(async () => (await listed()) === 2, "the list never showed both patches");
    const chips = await $$("#library-filters .chip");
    const tags = [];
    for (const chip of chips) tags.push(await chip.getText());
    expect(tags).toEqual(["Lead", "warm"]);
    const warm = chips[tags.indexOf("warm")];
    await warm.click();
    await waitFor(async () => (await listed()) === 1, "the tag did not filter the list");
    expect(await $("#library-count").getText()).toBe("1 of 2 patches");
    await browser.saveScreenshot("e2e/screenshots/library-dialog.png");
    await warm.click();
    await waitFor(async () => (await listed()) === 2, "the filter was never lifted");
    await (await $("#library-search")).setValue("sec");
    await waitFor(async () => (await listed()) === 1, "the search did not narrow the list");
    // Element Clear sends no input event, so the search is emptied as typing would.
    await browser.execute(() => {
      const search = document.querySelector("#library-search");
      search.value = "";
      search.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await waitFor(async () => (await listed()) === 2, "the search was never emptied");
  });

  it("plays a patch through the temporary patch, which the panel shows", async () => {
    await choose("Second");
    await (await $("#library-listen")).click();
    await waitFor(async () => (await result()).includes("plays “Second” now"), "the patch never played", 20000);
    await waitFor(async () => (await $("#patch-name").getValue()) === "Second", "the panel never showed the patch");
    // No user slot changed.
    expect(await invoke("emulator_user_patch_name", { number: 1 })).not.toBe("Second");
  });

  it("asks before listening replaces changes to the patch", async () => {
    await invoke("set_param", { block: "upper", param: "filter_cutoff", value: 10 });
    await choose("Saved Lead");
    await (await $("#library-listen")).click();
    await waitFor(() => $("#library-listen-dialog").isDisplayed(), "no question came");
    expect(await $("#library-listen-text").getText()).toContain("changed since the editor read it");
    await (await $("#library-listen-confirm")).click();
    await waitFor(async () => (await result()).includes("plays “Saved Lead” now"), "the patch never played", 20000);
    await waitFor(async () => (await $("#patch-name").getValue()) === "Saved Lead", "the panel never showed the patch");
  });

  it("sends a patch to a user slot after a confirmation", async () => {
    await choose("Second");
    await (await $("#library-send")).click();
    await waitFor(() => $("#library-send-dialog").isDisplayed(), "the send dialog never opened");
    await (await $("#library-send-bank")).selectByAttribute("value", "3");
    await (await $("#library-send-number")).selectByAttribute("value", "8");
    await waitFor(
      async () => (await $("#library-send-replaces").getText()).endsWith("in USER D-8"),
      "the name of the patch in USER D-8 was never read",
    );
    await (await $("#library-send-confirm")).click();
    await waitFor(async () => (await result()).startsWith("Sent “Second” to USER D-8"), "the patch was never sent", 20000);
    expect(await invoke("emulator_user_patch_name", { number: 32 })).toBe("Second");
  });

  it("moves a deleted patch out of the list after a confirmation", async () => {
    await (await $("#library-delete")).click();
    await waitFor(() => $("#library-delete-dialog").isDisplayed(), "no confirmation came");
    await (await $("#library-delete-confirm")).click();
    await waitFor(async () => (await result()).startsWith("Moved “Second”"), "the patch was never deleted");
    expect(await names()).toEqual(["Saved Lead"]);
    expect(await listed()).toBe(1);
    await browser.saveScreenshot("e2e/screenshots/library.png");
  });
});
