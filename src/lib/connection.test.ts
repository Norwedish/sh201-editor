import { describe as group, expect, it } from "vitest";
import { describe, newest, type Problem, type StatusUpdate } from "./connection";

group("describe", () => {
  it("says when nothing is connected", () => {
    expect(describe({ state: "disconnected" })).toEqual({ headline: "Not connected" });
  });

  it("says what it is connecting to", () => {
    expect(describe({ state: "connecting", connection: "SH-201 (USB)" })).toEqual({
      headline: "Connecting to SH-201 (USB)…",
    });
  });

  it("names the connection, the device ID as Roland counts it, and the revision", () => {
    expect(
      describe({ state: "connected", connection: "SH-201 (USB)", deviceId: 0x10, revision: [0, 3, 0, 0] }),
    ).toEqual({
      headline: "Connected to SH-201 (USB)",
      detail: "Device ID 17, software revision 00 03 00 00",
    });
  });

  it("gives advice for every problem and keeps the detail", () => {
    const problems: Problem[] = [
      "portNotFound",
      "usbNotFound",
      "needsSetup",
      "otherDriver",
      "busy",
      "noReply",
      "notAnSh201",
      "lost",
      "other",
    ];
    for (const problem of problems) {
      const description = describe({ state: "failed", problem, detail: "the detail" });
      expect(description.headline).not.toBe("");
      expect(description.advice).toBeTruthy();
      expect(description.detail).toBe("the detail");
    }
  });

  it("asks to plug in the SH-201 when none is on USB", () => {
    const advice = describe({ state: "failed", problem: "usbNotFound", detail: "" }).advice;
    expect(advice).toContain("Connect the SH-201 by USB");
  });

  it("points to the WinUSB setup when the SH-201 has no driver", () => {
    const advice = describe({ state: "failed", problem: "needsSetup", detail: "" }).advice;
    expect(advice).toContain("WinUSB");
    expect(advice).toContain("once for each USB port");
    expect(advice).toContain("setup guide");
  });

  it("leaves another driver alone and suggests its MIDI port", () => {
    const advice = describe({ state: "failed", problem: "otherDriver", detail: "" }).advice;
    expect(advice).toContain("leaves that driver alone");
    expect(advice).toContain("MIDI port");
  });

  it("suggests refreshing the list when a MIDI port is gone", () => {
    const advice = describe({ state: "failed", problem: "portNotFound", detail: "" }).advice;
    expect(advice).toContain("Refresh");
  });
});

group("newest", () => {
  const update = (seq: number): StatusUpdate => ({ seq, status: { state: "disconnected" } });

  it("keeps the update with the higher number", () => {
    expect(newest(update(3), update(4))).toEqual(update(4));
    expect(newest(update(4), update(3))).toEqual(update(4));
  });

  it("keeps the current update when the numbers are equal", () => {
    const current = update(2);
    expect(newest(current, update(2))).toBe(current);
  });
});
