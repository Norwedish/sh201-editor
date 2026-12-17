import { describe as group, expect, it } from "vitest";
import { describeUndo, portLabel, type UsbUndo } from "./usbAccess";

group("portLabel", () => {
  it("names a port as Windows numbers it", () => {
    expect(portLabel("Port_#0002.Hub_#0002")).toBe("port 2 of hub 2");
    expect(portLabel("Port_#0010.Hub_#0003")).toBe("port 10 of hub 3");
  });

  it("keeps a location it does not know", () => {
    const node = String.raw`USB\VID_0582&PID_00AD\5&2`;
    expect(portLabel(node)).toBe(node);
  });
});

group("describeUndo", () => {
  const results: UsbUndo[] = [
    "done",
    "needsRestart",
    "needsAdmin",
    "declined",
    "helperMissing",
    "failed",
    "notWindows",
  ];

  it("says something about every outcome", () => {
    for (const result of results) expect(describeUndo(result)).not.toBe("");
  });

  it("tells how to set it up again after the undo", () => {
    expect(describeUndo("done")).toContain("Set up USB access");
    expect(describeUndo("needsRestart")).toContain("restart");
  });

  it("changes nothing when Windows' prompt is declined", () => {
    expect(describeUndo("declined")).toContain("Nothing was changed");
  });

  it("points to Device Manager when the undo does not work", () => {
    for (const result of ["needsAdmin", "failed"] as UsbUndo[]) {
      expect(describeUndo(result)).toContain("Device Manager");
    }
  });
});
