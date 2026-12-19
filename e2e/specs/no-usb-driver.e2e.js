// Smoke test of the connection panel when the SH-201 has no USB driver, as
// on Windows before the USB setup (Task 17's design, docs/design/winusb-setup.md).
// Linux never gets there, so the test stages it (e2e/stage.js): the SH-201
// on USB without a driver, and the MIDI ports that the list offers. The
// screenshots land in e2e/screenshots/.

import { STAGED, USB, needsSetup, stage } from "../stage.js";

const INTERFACE = { id: "midi:USB MIDI Interface", label: "USB MIDI Interface" };
const ANOTHER = { id: "midi:Another Interface", label: "Another Interface" };
const NO_DRIVER = "The SH-201 has no USB driver yet";

async function waitForStatus(text) {
  const status = await $("#connection-status");
  await browser.waitUntil(async () => (await status.getText()).includes(text), {
    timeout: 5000,
    timeoutMsg: `the status never said "${text}"`,
  });
}

/** WebKitGTK can hand out the previous frame right after a change. */
async function screenshot(name) {
  await browser.pause(500);
  await browser.saveScreenshot(`e2e/screenshots/${name}.png`);
}

/** The texts of the buttons under the status, in their order. */
function actions() {
  return browser.execute(() =>
    [...document.querySelectorAll(".connection .actions button")].map((button) => button.textContent.trim()),
  );
}

describe("When the SH-201 has no USB driver", () => {
  it("offers the USB setup, a MIDI interface instead, and the guide", async () => {
    await stage({ connection_options: [USB, INTERFACE, ANOTHER], connection_status: needsSetup });
    await waitForStatus(NO_DRIVER);
    expect(await actions()).toEqual(["Set up USB access", "Use a MIDI interface instead", "More about this"]);
    expect(await $("#connection-select").getValue()).toBe(USB.id);
    await screenshot("no-usb-driver");
  });

  it("chooses the first MIDI port for a MIDI interface, and says which", async () => {
    await $("#midi-button").click();
    await browser.waitUntil(async () => (await $("#connection-select").getValue()) === INTERFACE.id, {
      timeout: 5000,
      timeoutMsg: "the list never chose the MIDI port",
    });
    const message = await $("#midi-message");
    expect(await message.getText()).toContain(`Chosen: ${INTERFACE.label}.`);
    // The user connects: the status is still the one about the USB driver.
    expect(await $("#connect-button").getText()).toBe("Connect");
    await waitForStatus(NO_DRIVER);
    await screenshot("midi-port-chosen");
  });

  it("says how to connect a MIDI interface when the list has no MIDI port", async () => {
    await stage({ connection_options: [USB], connection_status: needsSetup });
    await waitForStatus(NO_DRIVER);
    await $("#midi-button").click();
    const message = await $("#midi-message");
    await message.waitForExist();
    expect(await message.getText()).toContain("No MIDI port found.");
    expect(await $("#connection-select").getValue()).toBe(USB.id);
    await screenshot("no-midi-port");
  });

  it("offers it only when the SH-201 has no USB driver", async () => {
    const otherDriver = {
      seq: STAGED,
      status: { state: "failed", problem: "otherDriver", detail: "the SH-201 runs another driver" },
    };
    await stage({ connection_options: [USB, INTERFACE], connection_status: otherDriver });
    await waitForStatus("The SH-201 uses another driver");
    expect(await actions()).toEqual(["More about this"]);
  });
});
