// Smoke test of the randomizer (V2, Task 31), against the emulator: RANDOM
// makes a random patch, which the panel shows; Undo brings the patch back
// and Redo the random one; a locked section keeps its values.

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

/** What the panel's knob or slider of a parameter shows, by its key, such as "upper.filter_cutoff". */
async function shown(key) {
  return Number(await $(`[data-param="${key}"] [role="slider"]`).getAttribute("aria-valuenow"));
}

async function waitForShown(key, wanted, message) {
  await waitFor(async () => wanted(await shown(key)), message);
}

describe("The randomizer against the emulator", () => {
  before(async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    // RANDOM needs a connection.
    expect(await (await $("#random-button")).isEnabled()).toBe(false);
    await waitFor(async () => (await select.getValue()) !== "", "no connection options appeared");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    await waitFor(async () => (await $("#current-patch").getText()) === "USER A-1", "the patch was never read");
  });

  it("opens with Keyboard, Arpeggio and Controllers locked", async () => {
    await (await $("#random-button")).click();
    await waitFor(() => $("#random-dialog").isDisplayed(), "the RANDOM window never opened");
    await waitFor(async () => (await $$("#random-locks input")).length === 27, "the 27 locks never showed");
    const checked = await $$("#random-locks input:checked");
    const locked = await Promise.all([...checked].map((input) => input.getAttribute("data-section")));
    expect(locked).toEqual(["patch.keyboard", "settings.arpeggio", "settings.controllers"]);
    expect(await (await $("#random-undo")).isEnabled()).toBe(false);
    expect(await (await $("#random-redo")).isEnabled()).toBe(false);
  });

  it("makes a random patch, which Undo and Redo step through", async () => {
    // The emulator's first patch has every value at its lowest; a random
    // cutoff stays above its floor.
    expect(await shown("upper.filter_cutoff")).toBe(0);
    await (await $("#random-patch")).click();
    await waitForShown("upper.filter_cutoff", (value) => value > 0, "the panel never showed the random patch");
    const random = await shown("upper.filter_cutoff");
    expect(await invoke("emulator_value", { block: "upper", param: "filter_cutoff" })).toBe(random);
    await waitFor(() => $("#random-undo").isEnabled(), "Undo never became possible");
    await browser.saveScreenshot("e2e/screenshots/randomizer.png");

    await (await $("#random-undo")).click();
    await waitForShown("upper.filter_cutoff", (value) => value === 0, "Undo never brought the patch back");
    await waitFor(() => $("#random-redo").isEnabled(), "Redo never became possible");
    expect(await (await $("#random-undo")).isEnabled()).toBe(false);

    await (await $("#random-redo")).click();
    await waitForShown("upper.filter_cutoff", (value) => value === random, "Redo never made the random patch again");
  });

  it("keeps the values of a locked section", async () => {
    await (await $('#random-locks input[data-section="upper.filter"]')).click();
    const cutoff = await shown("upper.filter_cutoff");
    const steps = await (await $("#random-steps")).getText();
    await (await $("#random-patch")).click();
    await waitFor(async () => (await $("#random-steps").getText()) !== steps, "the step never finished");
    expect(await shown("upper.filter_cutoff")).toBe(cutoff);
    expect(await (await $("#random-result")).getText()).toBe("");
  });

  it("forgets the steps when another patch is chosen", async () => {
    await invoke("emulator_choose_patch", { number: 2 });
    await waitFor(async () => !(await $("#random-undo").isEnabled()), "the steps were never forgotten");
    expect(await (await $("#random-steps")).getText()).toBe("0 steps to undo");
  });

  it("varies the patch by the chosen amount, as a step for Undo", async () => {
    // The second patch has every value at its lowest. Any variation lifts
    // the cutoff to its floor; the upper filter is still locked.
    expect(await shown("lower.filter_cutoff")).toBe(0);
    await browser.execute(() => {
      const amount = document.querySelector("#random-amount");
      amount.value = "5";
      amount.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await waitFor(async () => (await $("#random-amount-shown").getText()) === "5 %", "the amount never showed 5 %");
    await (await $("#random-vary")).click();
    await waitForShown("lower.filter_cutoff", (value) => value > 0, "the panel never showed the variation");
    expect(await shown("upper.filter_cutoff")).toBe(0);
    await waitFor(async () => (await $("#random-steps").getText()) === "1 step to undo", "Vary was no step");
    await (await $("#random-undo")).click();
    await waitForShown("lower.filter_cutoff", (value) => value === 0, "Undo never took the variation back");
  });

  it("morphs from the current patch to a library patch, one step when let go", async () => {
    // B: a random patch, kept in the library; then back to the current one.
    await (await $("#random-patch")).click();
    await waitForShown("lower.filter_cutoff", (value) => value > 0, "the random patch never showed");
    const target = await shown("lower.filter_cutoff");
    const saved = await invoke("library_save_current");
    const id = saved.added[0].id;
    await (await $("#random-undo")).click();
    await waitForShown("lower.filter_cutoff", (value) => value === 0, "Undo never came back");
    // The lists of A and B are filled when the window opens.
    await (await $("#random-dialog button[data-default]")).click();
    await (await $("#random-button")).click();
    await waitFor(() => $("#random-dialog").isDisplayed(), "the RANDOM window never opened again");
    expect(await (await $("#morph-position")).isEnabled()).toBe(false);
    await (await $("#morph-a")).selectByAttribute("value", "current");
    await (await $("#morph-b")).selectByAttribute("value", `library:${id}`);
    await (await $("#morph-load")).click();
    await waitFor(() => $("#morph-position").isEnabled(), "A and B were never loaded");
    const steps = await (await $("#random-steps")).getText();

    await browser.execute(() => {
      const slider = document.querySelector("#morph-position");
      for (const value of ["50", "100"]) {
        slider.value = value;
        slider.dispatchEvent(new Event("input", { bubbles: true }));
      }
      slider.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await waitForShown("lower.filter_cutoff", (value) => value === target, "the panel never followed the morph");
    await waitFor(async () => (await $("#random-steps").getText()) !== steps, "letting go made no step");
    await browser.saveScreenshot("e2e/screenshots/randomizer-morph.png");
    await (await $("#random-undo")).click();
    await waitForShown("lower.filter_cutoff", (value) => value === 0, "Undo never took the morph back");
  });
});
