// The synth's sound on the PC, and recording it (Task 50): the backend's
// commands and events, and what the UI says about them.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { timestamp } from "./backup";

export interface AudioDevice {
  id: string;
  name: string;
}

export type Playback =
  | { state: "off" }
  | { state: "starting" }
  | { state: "playing"; device: string }
  | { state: "missing"; device: string }
  | { state: "noDevice" }
  /** Without a device, the sound over USB failed. */
  | { state: "failed"; device: string | null; reason: string };

/** A recording that runs, or the last one. */
export interface Recording {
  running: boolean;
  seconds: number;
  files: string[];
  /** How much of it is silent because it never arrived. */
  missingMs: number;
  /** Why it ended, if nobody asked for it. */
  problem: string | null;
}

export interface AudioUpdate {
  /** On Linux the system has the sound itself, so it is absent there. */
  support: "ready" | "needsUsb" | "absent";
  on: boolean;
  playback: Playback;
  latencyMs: number;
  spareMs: number;
  dropouts: number;
  /** The loudest samples since the last update, from 0 to 1, left and right. */
  peaks: [number, number];
  recording: Recording | null;
}

export const NO_AUDIO: AudioUpdate = {
  support: "absent",
  on: false,
  playback: { state: "off" },
  latencyMs: 0,
  spareMs: 3,
  dropouts: 0,
  peaks: [0, 0],
  recording: null,
};

export const audioStatus = () => invoke<AudioUpdate>("audio_status");
export const audioDevices = () => invoke<AudioDevice[]>("audio_devices");
/** Without a device, the sound follows Windows' default one. */
export const audioOutput = (on: boolean, device: AudioDevice | null, spareMs: number) =>
  invoke<void>("audio_output", { on, device, spareMs });
export const audioLevel = (db: number) => invoke<void>("audio_level", { db });
export const audioRecord = (name: string) => invoke<void>("audio_record", { name });
export const audioStopRecording = () => invoke<void>("audio_stop_recording");
export const openRecordingsFolder = () => invoke<void>("open_recordings_folder");

export const onAudioUpdate = (handler: (update: AudioUpdate) => void): Promise<UnlistenFn> =>
  listen<AudioUpdate>("audio-update", (event) => handler(event.payload));

/** The lowest level and the bottom of the meter, in dB. This level is silence. */
export const MIN_DB = -60;

/** The LEVEL knob, from off to 0 dB. */
export const LEVEL = {
  min: MIN_DB,
  max: 0,
  labels: Array.from({ length: 1 - MIN_DB }, (_, index) => (index === 0 ? "OFF" : `${MIN_DB + index} dB`)),
};

/** What the editor remembers. A recording is not among it. */
export interface AudioSettings {
  on: boolean;
  /** Null for Windows' default device. */
  device: AudioDevice | null;
  level: number;
  /** How much sound waited at last, so that nothing dropped out. */
  spareMs: number;
}

export const FIRST_SETTINGS: AudioSettings = { on: false, device: null, level: 0, spareMs: NO_AUDIO.spareMs };

/** Stored settings, with the first ones for whatever does not fit. */
export function parseSettings(stored: string | null): AudioSettings {
  let found: Partial<Record<keyof AudioSettings, unknown>>;
  try {
    found = Object(JSON.parse(stored ?? "{}"));
  } catch {
    found = {};
  }
  const { on, level, spareMs } = found;
  const device = Object(found.device) as Partial<Record<keyof AudioDevice, unknown>>;
  const whole = (value: unknown, min: number, max: number): value is number =>
    Number.isInteger(value) && (value as number) >= min && (value as number) <= max;
  return {
    on: on === true,
    device:
      typeof device.id === "string" && typeof device.name === "string" ? { id: device.id, name: device.name } : null,
    level: whole(level, LEVEL.min, LEVEL.max) ? level : FIRST_SETTINGS.level,
    spareMs: whole(spareMs, 0, 50) ? spareMs : FIRST_SETTINGS.spareMs,
  };
}

export const DEFAULT_DEVICE = "Windows' default device";

/** An entry of the list of devices. */
export interface DeviceOption {
  device: AudioDevice | null;
  label: string;
}

/**
 * The list of devices: Windows' default one first, and a chosen device that
 * is not there last. Devices with the same name get a number.
 */
export function deviceOptions(devices: AudioDevice[], chosen: AudioDevice | null): DeviceOption[] {
  const options: DeviceOption[] = [{ device: null, label: DEFAULT_DEVICE }];
  const seen = new Map<string, number>();
  for (const device of [...devices].sort((a, b) => a.name.localeCompare(b.name))) {
    const count = (seen.get(device.name) ?? 0) + 1;
    seen.set(device.name, count);
    options.push({ device, label: count === 1 ? device.name : `${device.name} (${count})` });
  }
  if (chosen && !devices.some((device) => device.id === chosen.id)) {
    options.push({ device: chosen, label: `${chosen.name} (not there)` });
  }
  return options;
}

/** A line of text, and whether it tells of something wrong. */
export interface Line {
  text: string;
  problem: boolean;
}

/** What the sound to the PC does, in one line. */
export function statusLine(update: AudioUpdate): Line {
  if (update.support !== "ready") {
    return { text: "Connect the SH-201 over USB for sound", problem: false };
  }
  const { playback } = update;
  switch (playback.state) {
    case "off":
      return { text: "Off", problem: false };
    case "starting":
      return { text: "Starting", problem: false };
    case "playing":
      return { text: `Playing, ${Math.round(update.latencyMs)} ms`, problem: false };
    case "missing":
      return { text: `${playback.device} is not there: connect it, or choose another device`, problem: true };
    case "noDevice":
      return { text: "Windows has no device to play on", problem: true };
    case "failed":
      return {
        text: `${playback.device ?? "The sound over USB"} does not work: ${playback.reason}. Trying again`,
        problem: true,
      };
  }
}

/** How the last recording ended; null while it runs or without one. */
export function recordingLine(recording: Recording | null): Line | null {
  if (!recording || recording.running) return null;
  const [first, ...more] = recording.files;
  const saved = `Saved as ${first}${more.length > 0 ? ` and ${more.length} more` : ""}`;
  const missing = recording.missingMs > 0 ? `, with ${recording.missingMs} ms of silence for lost sound` : "";
  const ended = recording.problem ? `The recording ended: ${recording.problem}. ` : "";
  return { text: ended + saved + missing, problem: ended !== "" || missing !== "" };
}

/** A recording's length, as 01:24 or 1:02:03. */
export function elapsed(seconds: number): string {
  const whole = Math.floor(seconds);
  const two = (value: number) => String(value).padStart(2, "0");
  const minutes = `${two(Math.floor(whole / 60) % 60)}:${two(whole % 60)}`;
  return whole < 3600 ? minutes : `${Math.floor(whole / 3600)}:${minutes}`;
}

/** The name of a recording started at `date`, local time. */
export const recordingName = (date: Date) => `SH-201 ${timestamp(date)}`;

/** A sample from 0 to 1 in dB, not below the bottom of the meter. */
export function toDb(sample: number): number {
  return sample > 0 ? Math.max(MIN_DB, 20 * Math.log10(sample)) : MIN_DB;
}

/** What the meter prints, evenly spaced: the loud part gets the most room. */
export const METER_MARKS = [-60, -40, -20, -10, 0];

/** How many of a meter's `count` lights are on at `db`. */
export function meterLights(db: number, count: number): number {
  const last = METER_MARKS.length - 1;
  const above = METER_MARKS.findIndex((mark) => db < mark);
  if (above === 0) return 0;
  if (above < 0) return count;
  const [low, high] = [METER_MARKS[above - 1], METER_MARKS[above]];
  return Math.round(((above - 1 + (db - low) / (high - low)) / last) * count);
}

/** How fast the meter falls, in dB per second. It rises at once. */
const FALL = 25;

/** The meter after `ms` milliseconds without anything louder. */
export const fallen = (db: number, ms: number) => Math.max(MIN_DB, db - (FALL * ms) / 1000);
