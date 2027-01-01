// The synth's sound on the PC and the PC's sound to the synth, and recording
// (Tasks 50 and 51): the backend's commands and events, and what the UI says about them.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { timestamp } from "./backup";

export interface AudioDevice {
  id: string;
  name: string;
}

/** A device that brings sound in, for TO SYNTH. */
export interface InputDevice extends AudioDevice {
  /** The output whose sound comes in here, as with a virtual cable. */
  otherEnd: string | null;
}

/** The devices to choose from, and which output is Windows' default now. */
export interface DeviceList {
  outputs: AudioDevice[];
  defaultId: string | null;
  inputs: InputDevice[];
}

/** The two ways of the sound. */
export type Way = "toPc" | "toSynth";

export type Playback =
  | { state: "off" }
  | { state: "starting" }
  | { state: "playing"; device: string }
  | { state: "missing"; device: string }
  | { state: "noDevice" }
  /** Without a device, the sound over USB failed. */
  | { state: "failed"; device: string | null; reason: string };

export type Sending =
  | { state: "off" }
  | { state: "starting" }
  | { state: "sending" }
  /** The synth plays on this device, the other end of the chosen cable, so its own sound would come back. */
  | { state: "blocked"; device: string }
  | { state: "missing"; device: string }
  | { state: "failed"; reason: string };

/** The sound to the synth. */
export interface InputUpdate {
  on: boolean;
  sending: Sending;
  latencyMs: number;
  spareMs: number;
  dropouts: number;
  peaks: [number, number];
}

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
  input: InputUpdate;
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
  input: { on: false, sending: { state: "off" }, latencyMs: 0, spareMs: 3, dropouts: 0, peaks: [0, 0] },
  recording: null,
};

export const audioStatus = () => invoke<AudioUpdate>("audio_status");
export const audioDevices = () => invoke<DeviceList>("audio_devices");
/**
 * Without a device, the synth plays on Windows' default one, and gets
 * everything except the editor's own sound.
 */
export const audioWay = (way: Way, on: boolean, device: AudioDevice | null, spareMs: number) =>
  invoke<void>(way === "toPc" ? "audio_output" : "audio_input", { on, device, spareMs });
export const audioLevel = (way: Way, db: number) =>
  invoke<void>(way === "toPc" ? "audio_level" : "audio_input_level", { db });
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

/** What the editor remembers of one way. */
export interface WaySettings {
  on: boolean;
  /** Null for Windows' default device, or for everything except the editor. */
  device: AudioDevice | null;
  level: number;
  /** How much sound waited at last, so that nothing dropped out. */
  spareMs: number;
}

/** What the editor remembers. A recording is not among it. */
export type AudioSettings = Record<Way, WaySettings>;

export const FIRST_SETTINGS: AudioSettings = {
  toPc: { on: false, device: null, level: 0, spareMs: NO_AUDIO.spareMs },
  // The PC's sound is often much louder than the synth's.
  toSynth: { on: false, device: null, level: -12, spareMs: NO_AUDIO.input.spareMs },
};

/** Stored settings, with the first ones for whatever does not fit. */
export function parseSettings(stored: string | null): AudioSettings {
  let found: Partial<Record<Way, unknown>>;
  try {
    found = Object(JSON.parse(stored ?? "{}"));
  } catch {
    found = {};
  }
  return {
    toPc: parseWay(found.toPc, FIRST_SETTINGS.toPc),
    toSynth: parseWay(found.toSynth, FIRST_SETTINGS.toSynth),
  };
}

function parseWay(stored: unknown, first: WaySettings): WaySettings {
  const found = Object(stored) as Partial<Record<keyof WaySettings, unknown>>;
  const { on, level, spareMs } = found;
  const device = Object(found.device) as Partial<Record<keyof AudioDevice, unknown>>;
  const whole = (value: unknown, min: number, max: number): value is number =>
    Number.isInteger(value) && (value as number) >= min && (value as number) <= max;
  return {
    on: on === true,
    device:
      typeof device.id === "string" && typeof device.name === "string" ? { id: device.id, name: device.name } : null,
    level: whole(level, LEVEL.min, LEVEL.max) ? level : first.level,
    spareMs: whole(spareMs, 0, 50) ? spareMs : first.spareMs,
  };
}

/** What a list starts with, for no device. */
export const WITHOUT_DEVICE: Record<Way, string> = {
  toPc: "Windows' default device",
  toSynth: "Everything except the editor",
};

/** An entry of the list of devices. */
export interface DeviceOption {
  device: AudioDevice | null;
  label: string;
  /** The synth's own sound would go back to it. */
  refused: boolean;
}

/**
 * The list of devices of one way: the choice without a device first, and a
 * chosen device that is not there last. Devices with the same name get a
 * number. What the other way uses cannot be chosen, and the list says why.
 */
export function deviceOptions(way: Way, list: DeviceList, settings: AudioSettings): DeviceOption[] {
  const { outputs, defaultId, inputs } = list;
  const devices = way === "toPc" ? outputs : inputs;
  const chosen = settings[way].device;
  const { toPc, toSynth } = settings;
  const otherEnd = (id: string | undefined) => inputs.find((input) => input.id === id)?.otherEnd;
  // The output at the other end of a cable that the other way uses.
  const taken = way === "toPc" ? toSynth.on && otherEnd(toSynth.device?.id) : toPc.on && (toPc.device?.id ?? defaultId);
  const why = way === "toPc" ? "TO SYNTH takes its sound" : "the synth plays into it";
  const option = (device: AudioDevice | null, label: string, output: string | null): DeviceOption => {
    const refused = Boolean(taken) && output === taken;
    return { device, label: refused ? `${label} (${why})` : label, refused };
  };
  const options = [option(null, WITHOUT_DEVICE[way], way === "toPc" ? defaultId : null)];
  const seen = new Map<string, number>();
  for (const device of [...devices].sort((a, b) => a.name.localeCompare(b.name))) {
    const count = (seen.get(device.name) ?? 0) + 1;
    seen.set(device.name, count);
    options.push(option(device, count === 1 ? device.name : `${device.name} (${count})`, way === "toPc" ? device.id : (otherEnd(device.id) ?? null)));
  }
  if (chosen && !devices.some((device) => device.id === chosen.id)) {
    options.push({ device: chosen, label: `${chosen.name} (not there)`, refused: false });
  }
  return options;
}

/** A line of text, and whether it tells of something wrong. */
export interface Line {
  text: string;
  problem: boolean;
}

/** What the sound does, in one line. What is wrong with TO SYNTH is in `inputLine`. */
export function statusLine(update: AudioUpdate): Line {
  if (update.support !== "ready") {
    return { text: "Connect the SH-201 over USB for sound", problem: false };
  }
  const { playback, input } = update;
  const ms = (latency: number) => `${Math.round(latency)} ms`;
  const toSynth = input.sending.state === "sending" ? `To the synth, ${ms(input.latencyMs)}` : "";
  switch (playback.state) {
    case "off":
      return { text: toSynth || "Off", problem: false };
    case "starting":
      return { text: "Starting", problem: false };
    case "playing":
      return { text: [`Playing, ${ms(update.latencyMs)}`, toSynth].filter(Boolean).join(". "), problem: false };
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

/** The latencies alone, for the strip: to the PC, to the synth or both. */
export function shortStatus(update: AudioUpdate): string {
  const ways = [
    update.playback.state === "playing" && update.latencyMs,
    update.input.sending.state === "sending" && update.input.latencyMs,
  ].filter((latency) => latency !== false);
  return ways.length > 0 ? `${ways.map(Math.round).join(" / ")} ms` : statusLine(update).text;
}

/** Devices that are a program, such as a cable or a mixer. */
const VIRTUAL = /virtual|voicemeeter|vb-audio|\bcable\b|sonar|wave link/i;

/** What is wrong with the sound to the synth, or may go wrong; null when all is well. */
export function inputLine({ playback, input }: AudioUpdate, source: AudioDevice | null): Line | null {
  const { sending } = input;
  switch (sending.state) {
    case "blocked":
      return {
        text: `The synth plays into this cable, on ${sending.device}, so its own sound would come back. Choose another source`,
        problem: true,
      };
    case "missing":
      return { text: `${sending.device} is not there: connect it, or choose another source`, problem: true };
    case "failed":
      return { text: `The PC's sound cannot be taken: ${sending.reason}. Trying again`, problem: true };
    case "sending":
      // A microphone or a line input does not hold what a program plays.
      if (playback.state === "playing" && VIRTUAL.test(playback.device) && (!source || VIRTUAL.test(source.name))) {
        return {
          text: `If ${playback.device} plays the synth on through the PC, that comes back to the synth`,
          problem: false,
        };
      }
      return null;
    default:
      return null;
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
