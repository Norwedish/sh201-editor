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

export const connectionOptions = () => invoke<ConnectionOption[]>("connection_options");
export const connect = (id: string) => invoke<StatusUpdate>("connect", { id });
export const disconnect = () => invoke<StatusUpdate>("disconnect");
export const connectionStatus = () => invoke<StatusUpdate>("connection_status");
export const unplugEmulator = () => invoke<void>("unplug_emulator");

/** Calls `handler` with every status change the backend publishes. */
export const onStatus = (handler: (update: StatusUpdate) => void): Promise<UnlistenFn> =>
  listen<StatusUpdate>("connection-status", (event) => handler(event.payload));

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
      "Windows has no driver for the SH-201 on this USB port. The editor uses Windows' own USB driver, " +
      "WinUSB, which has to be set up once for each USB port you use. The setup guide explains how.",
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

function hex(bytes: number[]): string {
  return bytes.map((byte) => byte.toString(16).toUpperCase().padStart(2, "0")).join(" ");
}
