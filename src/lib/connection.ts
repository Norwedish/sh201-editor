// The connection to the SH-201: the backend's commands and events, and what
// the UI says about each status.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface ConnectionOption {
  id: string;
  label: string;
}

export type Problem =
  | "portNotFound"
  | "usbNotFound"
  | "needsSetup"
  | "otherDriver"
  | "busy"
  | "noReply"
  | "notAnSh201"
  | "lost"
  | "other";

export type Status =
  | { state: "disconnected" }
  | { state: "connecting"; connection: string }
  | { state: "connected"; connection: string; deviceId: number; revision: number[] }
  | { state: "failed"; problem: Problem; detail: string };

/**
 * A status and its number. Each change gets the next number; a command's
 * answer and the event for the same change can arrive in either order.
 */
export interface StatusUpdate {
  seq: number;
  status: Status;
}

/** The id of the emulator option, offered in development builds. */
export const EMULATOR = "emulator";
/** The id of the USB option, offered on Windows. */
export const USB = "usb";
/** How the ids of MIDI ports start, as the backend names them (src-tauri/src/commands.rs). */
export const MIDI_PREFIX = "midi:";

/** How the WinUSB setup went (Windows). */
export type UsbSetup =
  | "done"
  | "needsRestart"
  | "notFound"
  | "otherDriver"
  | "needsAdmin"
  | "declined"
  | "helperMissing"
  | "failed"
  | "notWindows";

export const connectionOptions = () => invoke<ConnectionOption[]>("connection_options");
export const connect = (id: string) => invoke<StatusUpdate>("connect", { id });
export const disconnect = () => invoke<StatusUpdate>("disconnect");
export const connectionStatus = () => invoke<StatusUpdate>("connection_status");
export const unplugEmulator = () => invoke<void>("unplug_emulator");
/** Runs the WinUSB setup, which shows Windows' UAC prompt. */
export const setUpUsb = () => invoke<UsbSetup>("set_up_usb");
/** Opens the setup guide of this platform in the browser, at the section about `problem`. */
export const openGuide = (problem: Problem) => invoke<void>("open_guide", { problem });

/** Calls `handler` with every status change the backend publishes. */
export const onStatus = (handler: (update: StatusUpdate) => void): Promise<UnlistenFn> =>
  listen<StatusUpdate>("connection-status", (event) => handler(event.payload));

/** What the connection panel is busy with, if anything. */
export type Task = "connect" | "setup" | null;

/** The connect button's text: it says "Connecting…" only while a connection is being made. */
export function connectButtonLabel(status: Status, task: Task): string {
  if (status.state === "connected") return "Disconnect";
  if (task === "connect" || status.state === "connecting") return "Connecting…";
  return "Connect";
}

/** The later of two updates: an update that arrives late must not win. */
export function newest(current: StatusUpdate, update: StatusUpdate): StatusUpdate {
  return update.seq > current.seq ? update : current;
}

export interface Description {
  headline: string;
  /** What the user can do about it, when something is wrong. */
  advice?: string;
  /** Technical detail, for a bug report. */
  detail?: string;
}

const FAILURES: Record<Problem, Description> = {
  portNotFound: {
    headline: "The MIDI port is not there",
    advice: "Refresh the list and choose the port again. Check that the SH-201 is connected and switched on.",
  },
  usbNotFound: {
    headline: "No SH-201 found on USB",
    advice: "Connect the SH-201 by USB, switch it on, and connect again.",
  },
  needsSetup: {
    headline: "The SH-201 has no USB driver yet",
    advice:
      "Windows has no driver for the SH-201 on this USB port. The editor can let Windows use its own USB " +
      "driver for it (WinUSB, part of Windows). Windows asks for administrator permission once for every " +
      "USB port you use. Secure Boot and your other security settings stay on. You can undo it later in Settings.",
  },
  otherDriver: {
    headline: "The SH-201 uses another driver",
    advice:
      "Windows runs another driver for the SH-201, so the editor cannot reach it over USB. The editor " +
      "leaves that driver alone. If the SH-201 shows up as a MIDI port, choose that port instead.",
  },
  busy: {
    headline: "Another program is using the SH-201",
    advice: "Close the other program and connect again.",
  },
  noReply: {
    headline: "The SH-201 did not answer",
    advice:
      "Check that the right connection is chosen and that the SH-201 is switched on. With MIDI cables, " +
      "both cables are needed: one to the SH-201's MIDI IN and one from its MIDI OUT.",
  },
  notAnSh201: {
    headline: "This is not an SH-201",
    advice: "Choose another connection.",
  },
  lost: {
    headline: "The connection was lost",
    advice: "The SH-201 was unplugged or switched off. Connect it again.",
  },
  other: {
    headline: "Something went wrong",
    advice: "Try to connect again. If it keeps failing, please report the detail below.",
  },
};

export function describe(status: Status): Description {
  switch (status.state) {
    case "disconnected":
      return { headline: "Not connected" };
    case "connecting":
      return { headline: `Connecting to ${status.connection}…` };
    case "connected":
      // Roland counts device IDs from 17 (0x10).
      return {
        headline: `Connected to ${status.connection}`,
        detail: `Device ID ${status.deviceId + 1}, software revision ${hex(status.revision)}`,
      };
    case "failed":
      return { ...FAILURES[status.problem], detail: status.detail };
  }
}

const SETUP_RESULTS: Record<UsbSetup, string> = {
  done: "USB access is set up.",
  needsRestart: "USB access is set up, but Windows needs a restart to finish. Restart Windows, then connect again.",
  notFound: "The setup found no SH-201. Check that it is plugged in and switched on, then try again.",
  otherDriver: "The SH-201 has another driver now, so the setup left it alone.",
  needsAdmin:
    "The setup did not get administrator rights. Someone with administrator rights on this PC can set it up; " +
    "the setup guide explains how. A MIDI interface also works.",
  declined: "Nothing was changed: the setup needs your permission in Windows' prompt.",
  helperMissing:
    "The setup helper, sh201-usb-setup.exe, is missing from the editor's folder. Reinstalling the editor brings it back.",
  failed: "The setup did not work. The setup guide describes the manual route; a MIDI interface also works.",
  notWindows: "Only Windows needs this setup.",
};

export function describeSetup(result: UsbSetup): string {
  return SETUP_RESULTS[result];
}

/** The first MIDI port in the list, for "Use a MIDI interface instead". */
export function firstMidiPort(options: ConnectionOption[]): ConnectionOption | undefined {
  return options.find((option) => option.id.startsWith(MIDI_PREFIX));
}

/**
 * What "Use a MIDI interface instead" says: the MIDI port it chose, or how to
 * connect an interface when the list has none. The user connects.
 */
export function describeMidiChoice(port: ConnectionOption | undefined): string {
  if (port) {
    return (
      `Chosen: ${port.label}. Choose Connect, or another port in the list if the SH-201 is on that one. ` +
      "The editor needs both MIDI cables: from the interface's MIDI OUT to the SH-201's MIDI IN, " +
      "and from the SH-201's MIDI OUT to the interface's MIDI IN."
    );
  }
  return (
    "No MIDI port found. Connect a MIDI interface with both MIDI cables: from its MIDI OUT to the SH-201's " +
    "MIDI IN, and from the SH-201's MIDI OUT to its MIDI IN. Then choose Refresh, and the interface's port in the list."
  );
}

function hex(bytes: number[]): string {
  return bytes.map((byte) => byte.toString(16).toUpperCase().padStart(2, "0")).join(" ");
}
