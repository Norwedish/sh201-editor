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
    await screenshot("connected");
  });

  it("reports a lost connection without crashing", async () => {
    await $("#unplug-button").click();
    await waitForStatus(LOST);
    expect(await $("#connect-button").getText()).toBe("Connect");
    await screenshot("lost");
  });

  it("connects again", async () => {
    await $("#connect-button").click();
    await waitForStatus(CONNECTED);
  });
});
