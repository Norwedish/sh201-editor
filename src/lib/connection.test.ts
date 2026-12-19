import { describe as group, expect, it } from "vitest";
import {
  EMULATOR,
  USB,
  connectButtonLabel,
  describe,
  describeMidiChoice,
  describeSetup,
  firstMidiPort,
  newest,
  type ConnectionOption,
  type Problem,
  type Status,
  type StatusUpdate,
  type UsbSetup,
} from "./connection";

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

  it("offers the WinUSB setup when the SH-201 has no driver", () => {
    const advice = describe({ state: "failed", problem: "needsSetup", detail: "" }).advice;
    expect(advice).toContain("WinUSB");
    expect(advice).toContain("once for every USB port");
    expect(advice).toContain("Secure Boot");
    expect(advice).toContain("undo it later in Settings");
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

group("describeSetup", () => {
  const results: UsbSetup[] = [
    "done",
    "needsRestart",
    "notFound",
    "otherDriver",
    "needsAdmin",
    "declined",
    "helperMissing",
    "failed",
    "notWindows",
  ];

  it("says something for every result", () => {
    for (const result of results) expect(describeSetup(result)).not.toBe("");
  });

  it("says that nothing changed when the UAC prompt was declined", () => {
    expect(describeSetup("declined")).toContain("Nothing was changed");
  });

  it("points to the manual route and the MIDI fallback when the setup cannot run", () => {
    for (const result of ["needsAdmin", "failed"] as UsbSetup[]) {
      expect(describeSetup(result)).toContain("setup guide");
      expect(describeSetup(result)).toContain("MIDI interface");
    }
  });

  // Device Manager needs administrator rights too, so the manual route is no
  // way around them (the owner's choice, 2026-12-18).
  it("sends the setup without administrator rights to someone who has them", () => {
    const advice = describeSetup("needsAdmin");
    expect(advice).toContain("Someone with administrator rights on this PC can set it up");
    expect(advice).not.toContain("Without them");
  });
});

// "Use a MIDI interface instead", next to the USB setup (Task 17's design;
// the owner's choices of 2026-12-19): it chooses the first MIDI port and
// says which, and the user connects.
group("firstMidiPort", () => {
  const usb: ConnectionOption = { id: USB, label: "SH-201 (USB)" };
  const emulator: ConnectionOption = { id: EMULATOR, label: "Emulator (no hardware)" };
  // The backend names a MIDI port's option "midi:" and the port's name.
  const port = (name: string): ConnectionOption => ({ id: `midi:${name}`, label: name });

  it("picks the first MIDI port, not the SH-201's USB or the emulator", () => {
    const options = [usb, emulator, port("USB MIDI Interface"), port("Another Interface")];
    expect(firstMidiPort(options)).toEqual(port("USB MIDI Interface"));
  });

  it("finds none when the list has no MIDI port", () => {
    expect(firstMidiPort([usb, emulator])).toBeUndefined();
    expect(firstMidiPort([])).toBeUndefined();
  });
});

group("describeMidiChoice", () => {
  it("names the chosen port, asks to connect, and names both cables", () => {
    const message = describeMidiChoice({ id: "midi:USB MIDI Interface", label: "USB MIDI Interface" });
    expect(message).toContain("Chosen: USB MIDI Interface.");
    expect(message).toContain("Choose Connect");
    expect(message).toContain("both MIDI cables");
    expect(message).toContain("MIDI OUT to the SH-201's MIDI IN");
    expect(message).toContain("from the SH-201's MIDI OUT");
  });

  it("says how to connect an interface when there is no MIDI port, and to refresh then", () => {
    const message = describeMidiChoice(undefined);
    expect(message).toContain("No MIDI port found.");
    expect(message).toContain("both MIDI cables");
    expect(message).toContain("MIDI OUT to the SH-201's MIDI IN");
    expect(message).toContain("Then choose Refresh");
  });
});

group("connectButtonLabel", () => {
  const needsSetup: Status = { state: "failed", problem: "needsSetup", detail: "" };

  it("offers to disconnect when connected", () => {
    const connected: Status = { state: "connected", connection: "SH-201 (USB)", deviceId: 0x10, revision: [0, 3, 0, 0] };
    expect(connectButtonLabel(connected, null)).toBe("Disconnect");
  });

  it("says connecting only while a connection is being made", () => {
    expect(connectButtonLabel(needsSetup, "connect")).toBe("Connecting…");
    expect(connectButtonLabel({ state: "connecting", connection: "SH-201 (USB)" }, "setup")).toBe("Connecting…");
  });

  it("keeps saying connect while the USB setup waits for Windows", () => {
    expect(connectButtonLabel(needsSetup, "setup")).toBe("Connect");
    expect(connectButtonLabel({ state: "disconnected" }, null)).toBe("Connect");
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
