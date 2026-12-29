// Smoke test of the arpeggio pattern editor (V2, Task 39), against the
// emulator: PATTERN opens the piano roll; a click, the keyboard, a
// Shift-click, a drag and a new pitch each reach the emulator's temporary
// patch, and the tools work.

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
/** A cell of the piano roll, by its MIDI note, such as 60 for C4. */
const cell = (pitch, step) => $(`#pattern-grid [data-pitch="${pitch}"][data-step="${step}"]`);
const label = async (pitch, step) => (await cell(pitch, step)).getAttribute("aria-label");
const emulatorNote = (note) => invoke("emulator_value", { block: `pattern${note}`, param: "original_note" });
const stepParam = (step) => `step_${String(step).padStart(2, "0")}`;
const emulatorStep = (note, step) => invoke("emulator_value", { block: `pattern${note}`, param: stepParam(step) });

async function waitForEmulator(note, step, wanted, message) {
  await waitFor(async () => (await emulatorStep(note, step)) === wanted, message);
}

/** Clicks a tool once the window has finished the one before: while a tool runs, the others wait. */
async function clickTool(id) {
  await waitFor(() => $(id).isEnabled(), `${id} never became usable`);
  await (await $(id)).click();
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

  it("opens a piano of 128 keys, scrolled to middle C", async () => {
    await waitFor(() => $(PATTERN_BUTTON).isEnabled(), "PATTERN never became usable");
    await (await $(PATTERN_BUTTON)).click();
    await waitFor(() => $("#pattern-dialog").isDisplayed(), "the PATTERN window never opened");
    await waitFor(async () => (await $$('#pattern-grid [role="gridcell"]')).length === 128 * 32, "the piano never showed");
    // The emulator's first patch has every value at its lowest: every step
    // Rest, and End Step 1, so step 5 is not played.
    expect(await label(60, 5)).toBe("C4, step 5, Rest, after End Step");
    expect(await (await $("#pattern-used")).getText()).toBe("0 of 16 notes used");
    const inSight = () =>
      browser.execute(() => {
        const box = document.querySelector("#pattern-grid").getBoundingClientRect();
        const row = document.querySelector('#pattern-grid [data-row="60"]').getBoundingClientRect();
        return row.top >= box.top && row.bottom <= box.bottom;
      });
    await waitFor(inSight, "middle C never came in sight");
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
    await waitFor(async () => (await label(60, 5)) === "C4, step 5, Rest", "the grid never followed End Step");
  });

  it("adds a note with a click next to its key, and the emulator holds it", async () => {
    await (await cell(60, 5)).click();
    await waitForEmulator(1, 5, 100, "the emulator never got the note");
    // The rows of the blank patch without notes become OFF, one block at a time.
    await waitFor(async () => (await emulatorNote(16)) === 128, "the rows without notes were never OFF");
    expect([await emulatorNote(1), await emulatorNote(2)]).toEqual([60, 128]);
    expect(await label(60, 5)).toBe("C4, step 5, On, velocity 100");
    expect(await (await $("#pattern-result")).getText()).toBe("");
  });

  it("edits with the keyboard alone", async () => {
    // The clicked cell has the focus; the next step to the right.
    await browser.keys(["ArrowRight", " "]);
    await waitForEmulator(1, 6, 100, "Space never turned the cell on");
    await browser.keys(["PageUp"]);
    await waitForEmulator(1, 6, 110, "Page Up never raised the velocity");
    await browser.keys(["ArrowRight", "t"]);
    await waitForEmulator(1, 7, 128, "T never made a Tie");
    expect(await (await $("#pattern-focused")).getText()).toBe("C4, step 7, Tie");
  });

  it("holds a note with a Shift-click, and only after a note", async () => {
    await browser.performActions([
      { type: "key", id: "keyboard", actions: [{ type: "keyDown", value: "\uE008" }] },
    ]);
    await (await cell(60, 8)).click();
    await (await cell(60, 12)).click();
    await browser.releaseActions();
    await waitForEmulator(1, 8, 128, "Shift-click never made a Tie");
    expect(await emulatorStep(1, 12)).toBe(0);
  });

  it("changes a note's velocity with a drag", async () => {
    const target = await cell(60, 5);
    await browser
      .action("pointer")
      .move({ origin: target })
      .down()
      .move({ origin: "pointer", x: 0, y: -20 })
      .up()
      .perform();
    await waitForEmulator(1, 5, 110, "the drag never changed the velocity");
  });

  it("keeps the pitches in order when one comes between others, and when it goes", async () => {
    // Two clicks in a row: the second waits for the first.
    await (await cell(64, 1)).click();
    await (await cell(62, 2)).click();
    await waitFor(async () => (await emulatorNote(3)) === 64, "E4 never moved up for D4");
    expect([await emulatorNote(1), await emulatorNote(2)]).toEqual([60, 62]);
    expect([await emulatorStep(1, 5), await emulatorStep(2, 2), await emulatorStep(3, 1)]).toEqual([110, 100, 100]);
    expect(await (await $("#pattern-used")).getText()).toBe("3 of 16 notes used");
    await browser.saveScreenshot("e2e/screenshots/pattern.png");

    await (await cell(62, 2)).click();
    await waitFor(async () => (await emulatorNote(3)) === 128, "D4's row was never freed");
    expect([await emulatorNote(2), await emulatorStep(2, 1)]).toEqual([64, 100]);
    expect(await label(62, 2)).toBe("D4, step 2, Rest");
  });

  it("applies a starting pattern as one step, which Undo and Redo step through", async () => {
    await (await $("#pattern-start")).selectByAttribute("value", "upAndDown");
    await clickTool("#pattern-start-apply");
    await waitFor(async () => (await emulatorNote(4)) === 72, "the emulator never got the starting pattern");
    await waitFor(
      async () => (await label(60, 1)) === "C4, step 1, On, velocity 120",
      "the piano never showed the starting pattern",
    );
    expect(await invoke("emulator_value", { block: "arpeggioCommon", param: "end_step" })).toBe(6);
    // Notes 1, 2, 3, 4, 3, 2: G4 again on step 5, the second beat.
    expect(await label(67, 5)).toBe("G4, step 5, On, velocity 120");
    expect(await label(72, 7)).toBe("C5, step 7, Rest, after End Step");
    await browser.saveScreenshot("e2e/screenshots/pattern-start.png");

    await clickTool("#pattern-undo");
    await waitForEmulator(1, 5, 110, "Undo never brought the cells back");
    expect(await invoke("emulator_value", { block: "arpeggioCommon", param: "end_step" })).toBe(16);
    await waitFor(
      async () => (await label(60, 5)) === "C4, step 5, On, velocity 110",
      "the grid never showed the cells again",
    );
    await clickTool("#pattern-redo");
    await waitForEmulator(3, 5, 120, "Redo never made the starting pattern again");
    expect(await invoke("emulator_value", { block: "arpeggioCommon", param: "end_step" })).toBe(6);
  });

  it("clears, shifts and makes a random pattern, each a step", async () => {
    const count = async () => Number((await (await $("#pattern-steps")).getText()).split(" ")[0]);
    const before = await count();
    await clickTool("#pattern-shift-right");
    // Up and down's Note 1 moves from step 1 to step 2.
    await waitForEmulator(1, 2, 120, "the shift never reached the emulator");
    await clickTool("#pattern-clear");
    await waitForEmulator(1, 2, 0, "Clear never reached the emulator");
    await waitFor(async () => (await count()) === before + 2, "Clear and the shift were not two steps");
    await clickTool("#pattern-random");
    await waitFor(async () => (await count()) === before + 3, "the random pattern made no step");
    expect(await (await $("#pattern-result")).getText()).toBe("");
  });

  it("makes a random pattern in the chosen scale, and keeps its notes when asked", async () => {
    const used = async () => (await $("#pattern-used")).getText();
    const notes = () => Promise.all([1, 2, 3, 4, 5, 6].map(emulatorNote));
    const count = async () => (await $("#pattern-steps")).getText();
    // The tool before may still be running, and then the lists are disabled.
    await waitFor(() => $("#pattern-root").isEnabled(), "the root never became usable");
    await (await $("#pattern-root")).selectByVisibleText("D");
    expect(await (await $("#pattern-root")).getValue()).toBe("2");
    await (await $("#pattern-scale")).selectByAttribute("value", "major");
    await browser.execute(() => {
      const input = document.querySelector("#pattern-pitches");
      input.value = "6";
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await clickTool("#pattern-random");
    await waitFor(async () => (await used()) === "6 of 16 notes used", "the six notes never came");
    const chosen = await notes();
    // The lowest is the root, D3, and all are in D major: D E F# G A B C#.
    expect(chosen[0]).toBe(50);
    expect(chosen.filter((note) => ![2, 4, 6, 7, 9, 11, 1].includes(note % 12))).toEqual([]);
    await browser.saveScreenshot("e2e/screenshots/pattern-random.png");

    const steps = await count();
    await (await $("#pattern-keep")).click();
    await clickTool("#pattern-random");
    await waitFor(async () => (await count()) !== steps, "the second random pattern made no step");
    expect(await notes()).toEqual(chosen);
  });

  it("forgets its steps when another patch is chosen", async () => {
    await invoke("emulator_choose_patch", { number: 2 });
    await waitFor(
      async () => (await (await $("#pattern-steps")).getText()) === "0 steps to undo",
      "the steps were never forgotten",
    );
    expect(await (await $("#pattern-undo")).isEnabled()).toBe(false);
    expect(await invoke("pattern_history")).toEqual({ undo: 0, redo: 0 });
  });
});
