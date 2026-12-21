// Smoke test of the arpeggio pattern editor (V2, Task 39), against the
// emulator: PATTERN opens the grid; a click, the keyboard, a Shift-click, a
// drag and an Original Note each reach the emulator's temporary patch.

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

const PATTERN_BUTTON = 'button[aria-label="Edit the arpeggio pattern"]';
const cell = (note, step) => $(`#pattern-grid [data-note="${note}"][data-step="${step}"]`);
const stepParam = (step) => `step_${String(step).padStart(2, "0")}`;
const emulatorStep = (note, step) => invoke("emulator_value", { block: `pattern${note}`, param: stepParam(step) });

async function waitForEmulator(note, step, wanted, message) {
  await waitFor(async () => (await emulatorStep(note, step)) === wanted, message);
}

describe("The arpeggio pattern editor against the emulator", () => {
  before(async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    // PATTERN needs a connection.
    expect(await (await $(PATTERN_BUTTON)).isEnabled()).toBe(false);
    await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the patch was never read");
  });

  it("opens with the patch's 16 rows of 32 steps", async () => {
    await waitFor(() => $(PATTERN_BUTTON).isEnabled(), "PATTERN never became usable");
    await (await $(PATTERN_BUTTON)).click();
    await waitFor(() => $("#pattern-dialog").isDisplayed(), "the PATTERN window never opened");
    await waitFor(async () => (await $$('#pattern-grid [role="gridcell"]')).length === 16 * 32, "the grid never showed");
    // The emulator's first patch has every value at its lowest: every step
    // Rest, and End Step 1, so step 5 is not played.
    expect(await (await cell(3, 5)).getAttribute("aria-label")).toBe("Note 3, step 5, Rest, after End Step");
  });

  it("sets End Step from the window", async () => {
    await browser.execute(() => {
      const input = document.querySelector("#pattern-end-step");
      input.value = "16";
      input.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await waitFor(
      async () => (await invoke("emulator_value", { block: "arpeggioCommon", param: "end_step" })) === 16,
      "the emulator never got End Step",
    );
    await waitFor(
      async () => (await (await cell(3, 5)).getAttribute("aria-label")) === "Note 3, step 5, Rest",
      "the grid never followed End Step",
    );
  });

  it("turns a cell on with a click, and the emulator holds it", async () => {
    await (await cell(3, 5)).click();
    await waitForEmulator(3, 5, 100, "the emulator never got the cell");
    expect(await (await cell(3, 5)).getAttribute("aria-label")).toBe("Note 3, step 5, On, velocity 100");
    expect(await (await $("#pattern-result")).getText()).toBe("");
  });

  it("edits with the keyboard alone", async () => {
    // The clicked cell has the focus; the next step to the right.
    await browser.keys(["ArrowRight", " "]);
    await waitForEmulator(3, 6, 100, "Space never turned the cell on");
    await browser.keys(["PageUp"]);
    await waitForEmulator(3, 6, 110, "Page Up never raised the velocity");
    await browser.keys(["ArrowRight", "t"]);
    await waitForEmulator(3, 7, 128, "T never made a Tie");
    expect(await (await $("#pattern-focused")).getText()).toBe("Note 3, step 7, Tie");
  });

  it("holds a note with a Shift-click, and only after a note", async () => {
    await browser.performActions([
      { type: "key", id: "keyboard", actions: [{ type: "keyDown", value: "" }] },
    ]);
    await (await cell(3, 8)).click();
    await (await cell(3, 12)).click();
    await browser.releaseActions();
    await waitForEmulator(3, 8, 128, "Shift-click never made a Tie");
    expect(await emulatorStep(3, 12)).toBe(0);
  });

  it("changes a note's velocity with a drag", async () => {
    const target = await cell(3, 5);
    await browser
      .action("pointer")
      .move({ origin: target })
      .down()
      .move({ origin: "pointer", x: 0, y: -20 })
      .up()
      .perform();
    await waitForEmulator(3, 5, 110, "the drag never changed the velocity");
    await browser.saveScreenshot("e2e/screenshots/pattern.png");
  });

  it("sets a row's Original Note", async () => {
    await (await $('#pattern-grid select[data-row="16"]')).selectByAttribute("value", "128");
    await waitFor(
      async () => (await invoke("emulator_value", { block: "pattern16", param: "original_note" })) === 128,
      "the emulator never got the Original Note",
    );
  });
});
