// The USB setup in the editor's settings (Task 26a): where it is on this PC,
// and its undo. Only Windows has it.

import { invoke } from "@tauri-apps/api/core";

/** A USB port where Windows knows the SH-201. */
export interface UsbPort {
  /** Such as "Port_#0002.Hub_#0002", or the device node's ID when Windows knows no location. */
  port: string;
  pluggedIn: boolean;
}

/** Where the USB setup is on this PC. */
export type UsbAccess =
  | { state: "notWindows" }
  | { state: "unknown"; detail: string }
  /** `setUp`: the ports the undo removes. `otherTool`: ports where another tool, such as Zadig, bound WinUSB. */
  | { state: "windows"; setUp: UsbPort[]; otherTool: UsbPort[] };

/** How the undo went. */
export type UsbUndo =
  | "done"
  | "needsRestart"
  | "needsAdmin"
  | "declined"
  | "helperMissing"
  | "failed"
  | "notWindows";

export const usbAccess = () => invoke<UsbAccess>("usb_access");
/** Ends a connection over USB, then runs the undo, which shows Windows' UAC prompt. */
export const undoUsbSetup = () => invoke<UsbUndo>("undo_usb_setup");

/** A port as Windows numbers it, such as "port 2 of hub 2"; anything else as it is. */
export function portLabel(port: string): string {
  const match = /^Port_#(\d+)\.Hub_#(\d+)$/.exec(port);
  return match ? `port ${Number(match[1])} of hub ${Number(match[2])}` : port;
}

const BY_HAND =
  "Device Manager can undo it by hand: show hidden devices, then uninstall each SH-201 under Universal Serial Bus devices.";

const UNDO_RESULTS: Record<UsbUndo, string> = {
  done:
    "The USB setup is undone: Windows has no driver for the SH-201 on this PC now. To use it over USB again, " +
    "connect and choose Set up USB access.",
  needsRestart: "The USB setup is undone, but Windows needs a restart to finish.",
  needsAdmin: `The undo did not get administrator rights. ${BY_HAND}`,
  declined: "Nothing was changed: the undo needs your permission in Windows' prompt.",
  helperMissing:
    "The setup helper, sh201-usb-setup.exe, is missing from the editor's folder. Reinstalling the editor brings it back.",
  failed: `The undo did not work. ${BY_HAND}`,
  notWindows: "Only Windows has a USB setup.",
};

export function describeUndo(result: UsbUndo): string {
  return UNDO_RESULTS[result];
}
