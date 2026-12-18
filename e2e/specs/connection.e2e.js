// Smoke test of the connection flow (Task 19), against the emulator that
// the debug build offers. The screenshots land in e2e/screenshots/.

const CONNECTED = "Connected to Emulator";
const LOST = "The connection was lost";

async function waitForStatus(text) {
  const status = await $("#connection-status");
  await browser.waitUntil(async () => (await status.getText()).includes(text), {
    timeout: 5000,
    timeoutMsg: `the status never said "${text}"`,
  });
  return status;
}

/** Calls a command of the app, as its frontend does. */
function invoke(command, args) {
  return browser.execute(
    (command, args) => window.__TAURI_INTERNALS__.invoke(command, args),
    command,
    args,
  );
}

/** WebKitGTK can hand out the previous frame right after a change. */
async function screenshot(name) {
  await browser.pause(500);
  await browser.saveScreenshot(`e2e/screenshots/${name}.png`);
}

describe("Connecting to the emulator", () => {
  it("connects and shows the identity", async () => {
    const select = await $("#connection-select");
    await select.waitForExist();
    await browser.waitUntil(async () => (await select.getValue()) !== "", {
      timeout: 5000,
      timeoutMsg: "no connection options appeared",
    });
    await screenshot("start");
    await select.selectByAttribute("value", "emulator");
    await $("#connect-button").click();
    const status = await waitForStatus(CONNECTED);
    expect(await status.getText()).toContain("Device ID 17, software revision 00 03 00 00");
    expect(await $("#connect-button").getText()).toBe("Disconnect");
    expect(await $("#guide-button").isExisting()).toBe(false);
    await screenshot("connected");
  });

  // Task 26a: the undo of the USB setup ends only a connection over USB.
  // Linux has no setup, but the command still runs that far.
  it("keeps a connection that is not over USB when the USB setup is undone", async () => {
    expect(await invoke("undo_usb_setup")).toBe("notWindows");
    const update = await invoke("connection_status");
    expect(update.status.state).toBe("connected");
    expect(await $("#connect-button").getText()).toBe("Disconnect");
  });

  it("reports a lost connection without crashing", async () => {
    await $("#unplug-button").click();
    await waitForStatus(LOST);
    expect(await $("#connect-button").getText()).toBe("Connect");
    await screenshot("lost");
  });

  // Task 27: every problem offers the setup guide's section about it. The
  // smoke test does not press it, as that would open a browser.
  it("offers the setup guide with a problem", async () => {
    expect(await $("#guide-button").getText()).toBe("More about this");
  });

  it("connects again, and no longer offers the guide", async () => {
    await $("#connect-button").click();
    await waitForStatus(CONNECTED);
    expect(await $("#guide-button").isExisting()).toBe(false);
  });
});
