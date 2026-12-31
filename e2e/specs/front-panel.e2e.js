// Smoke test of the front panel's tones (Task 21), against the emulator:
// every parameter of both tones has exactly one control, and each kind of
// control changes the emulator's temporary patch.

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** The control of a parameter, by its key, such as "upper.filter_cutoff". */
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

describe("The front panel's tones against the emulator", () => {
  before(async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    await browser.waitUntil(async () => (await select.getValue()) !== "", {
      timeout: 5000,
      timeoutMsg: "no connection options appeared",
    });
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    const cutoff = await $('[data-param="upper.filter_cutoff"] [role="slider"]');
    await browser.waitUntil(async () => (await cutoff.getAttribute("aria-disabled")) === "false", {
      timeout: 5000,
      timeoutMsg: "the controls never became ready",
    });
    // The editor remembers the zoom: start from Auto, whatever a run before chose.
    await browser.keys(["Control", "0"]);
  });

  it("has exactly one control for every parameter of the patch, the audio filter and the system", async () => {
    const shown = await browser.execute(() =>
      [...document.querySelectorAll("[data-param]")].map((node) => node.getAttribute("data-param")),
    );
    const sizes = { common: 19, delay: 5, reverb: 10, arpeggioCommon: 7, audioFilter: 2, upper: 64, lower: 64, system: 25 };
    for (const [block, size] of Object.entries(sizes)) {
      const table = await invoke("block_info", { block });
      expect(table).toHaveLength(size);
      for (const info of table) {
        const key = `${block}.${info.param}`;
        expect(shown.filter((other) => other === key)).toEqual([key]);
      }
    }
    await browser.saveScreenshot("e2e/screenshots/front-panel.png");
  });

  it("switches a parameter with a button that lights up", async () => {
    const overdrive = await (await control("lower.amp_overdrive")).$('button[role="switch"]');
    await overdrive.click();
    await waitForEmulator("lower.amp_overdrive", 1);
    expect(await overdrive.getAttribute("aria-checked")).toBe("true");
  });

  it("chooses an option by name, and steps to the next one in the panel's order", async () => {
    const type = await control("upper.filter_type");
    await (await type.$('button[role="radio"][data-value="2"]')).click();
    await waitForEmulator("upper.filter_type", 2);
    // The panel lists LPF, HPF, BPF, BYPASS: after HPF comes BPF.
    await (await type.$("button.step")).click();
    await waitForEmulator("upper.filter_type", 3);
  });

  it("chooses a waveform on the rotary selector, and steps on with its button", async () => {
    const wave = await control("upper.osc1_waveform");
    await (await wave.$('[data-value="7"] .dot')).click();
    await waitForEmulator("upper.osc1_waveform", 7);
    // PW/FEEDBACK shapes SUPER-SAW, so it is not dimmed.
    expect(await (await control("upper.osc1_pulse_width")).getAttribute("class")).not.toContain("dim");
    await (await wave.$('button[aria-label$="next"]')).click();
    await waitForEmulator("upper.osc1_waveform", 8);
    expect(await (await control("upper.osc1_pulse_width")).getAttribute("class")).toContain("dim");
  });

  it("moves an envelope slider with the keyboard", async () => {
    const attack = await (await control("upper.filter_env_attack")).$('[role="slider"]');
    await attack.click();
    await browser.keys("ArrowUp");
    await waitForEmulator("upper.filter_env_attack", 1);
  });

  it("steps the octave with UP", async () => {
    // The emulator's patch starts at the lowest values: -3.
    await (await (await control("upper.octave_shift")).$('button[aria-label$=" up"]')).click();
    await waitForEmulator("upper.octave_shift", 62);
  });

  it("puts OSC 2 an octave below OSC 1 with -OCT", async () => {
    // A double-click centres OSC 1's pitch, at 0.
    await (await (await control("upper.osc1_coarse_tune")).$('[role="slider"]')).doubleClick();
    await waitForEmulator("upper.osc1_coarse_tune", 64);
    await (await $('#upper button[aria-label="OSC 2 one octave below OSC 1"]')).click();
    await waitForEmulator("upper.osc2_coarse_tune", 52);
    await browser.saveScreenshot("e2e/screenshots/front-panel-changed.png");
  });

  /** The page's zoom, and how the upper tone's first row fills its area. */
  const fit = () =>
    browser.execute(() => {
      const row = document.querySelector("#upper .row");
      const sections = [...row.querySelectorAll(":scope > .section")];
      return {
        zoom: Number(getComputedStyle(document.documentElement).zoom),
        lines: new Set(sections.map((section) => Math.round(section.getBoundingClientRect().top))).size,
        gap: row.getBoundingClientRect().right - sections[sections.length - 1].getBoundingClientRect().right,
      };
    });

  it("enlarges the whole page to fill a wide window", async () => {
    await browser.setWindowSize(2400, 1100);
    // The row stays on one line and reaches the area's right edge. The page
    // may have been enlarged for the window's first size, so that alone does
    // not tell that it was fitted to this one.
    let wide;
    await browser.waitUntil(
      async () => {
        wide = await fit();
        return wide.zoom > 1 && wide.lines === 1 && wide.gap < 3;
      },
      { timeout: 5000, timeoutMsg: "the page was not fitted to the window" },
    );
    await browser.saveScreenshot("e2e/screenshots/front-panel-wide.png");
  });

  it("keeps the page at its own size in a narrow window", async () => {
    await browser.setWindowSize(1300, 1000);
    await browser.waitUntil(async () => (await fit()).zoom === 1, {
      timeout: 5000,
      timeoutMsg: "the page stayed enlarged",
    });
  });

  it("zooms in fixed steps with the buttons and the keys, remembers it, and goes back to Auto", async () => {
    const page = () =>
      browser.execute(() => ({
        zoom: Number(getComputedStyle(document.documentElement).zoom),
        stored: localStorage.getItem("sh201-editor.zoom"),
        auto: document.getElementById("zoom-auto").getAttribute("aria-pressed"),
        shown: document.getElementById("zoom-level").textContent,
      }));
    const waitFor = (check, message) =>
      browser.waitUntil(async () => check(await page()), { timeout: 5000, timeoutMsg: message });

    // In a narrow window Auto leaves the page at 100 %; the next level is 110 %.
    await (await $('button[aria-label^="Larger"]')).click();
    await waitFor((state) => state.zoom === 1.1 && state.auto === "false", "the button did not zoom to 110 %");
    expect(await page()).toEqual({ zoom: 1.1, stored: "1.1", auto: "false", shown: "110%" });
    await browser.keys(["Control", "-"]);
    await waitFor((state) => state.zoom === 1 && state.stored === "1", "Ctrl - did not zoom to 100 %");
    await browser.keys(["Control", "0"]);
    await waitFor((state) => state.auto === "true" && state.stored === "auto", "Ctrl 0 did not go back to Auto");
  });
});
