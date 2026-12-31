// What the AUDIO area and the strip share: the state of the sound, the
// settings, which the webview's local storage remembers, and the meter.

import {
  MIN_DB,
  NO_AUDIO,
  audioDevices,
  audioLevel,
  audioOutput,
  audioRecord,
  audioStatus,
  audioStopRecording,
  fallen,
  onAudioUpdate,
  openRecordingsFolder,
  parseSettings,
  recordingName,
  toDb,
  type AudioDevice,
  type AudioSettings,
  type AudioUpdate,
} from "./audio";

const STORAGE_KEY = "sh201-editor.audio";

function load(): AudioSettings {
  try {
    return parseSettings(localStorage.getItem(STORAGE_KEY));
  } catch {
    return parseSettings(null);
  }
}

function save() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(audio.settings));
  } catch {
    // Without storage the settings last until the editor closes.
  }
}

export const audio = $state<{
  update: AudioUpdate;
  settings: AudioSettings;
  devices: AudioDevice[];
  /** What the meter shows, in dB, left and right. */
  meter: [number, number];
  /** Whether the AUDIO area is out of view, so that the strip shows. */
  outOfView: boolean;
  /** Why a command did not work, until the next one. */
  error: string;
}>({
  update: NO_AUDIO,
  settings: load(),
  devices: [],
  meter: [MIN_DB, MIN_DB],
  outOfView: false,
  error: "",
});

/** Runs a command, and shows why if it does not work. */
async function run(command: () => Promise<void>) {
  audio.error = "";
  try {
    await command();
  } catch (error) {
    audio.error = String(error);
  }
}

function sendOutput() {
  const { on, device, spareMs } = audio.settings;
  return run(() => audioOutput(on, $state.snapshot(device), spareMs));
}

export function turnOn(on: boolean) {
  audio.settings.on = on;
  save();
  sendOutput();
}

export function chooseDevice(device: AudioDevice | null) {
  audio.settings.device = device;
  save();
  sendOutput();
}

export function setLevel(level: number) {
  audio.settings.level = level;
  save();
  audioLevel(level).catch(() => {
    // Only while the editor starts or closes.
  });
}

export const record = (on: boolean) => run(() => (on ? audioRecord(recordingName(new Date())) : audioStopRecording()));

export const showRecordings = () => run(openRecordingsFolder);

export async function refreshDevices() {
  try {
    audio.devices = await audioDevices();
  } catch (error) {
    audio.error = String(error);
  }
}

let frame = 0;
let drawn = 0;

/** Lets the meter fall until it is at its bottom. */
function fall(now: number) {
  const [left, right] = audio.meter;
  const passed = now - drawn;
  drawn = now;
  audio.meter = [fallen(left, passed), fallen(right, passed)];
  frame = audio.meter.some((db) => db > MIN_DB) ? requestAnimationFrame(fall) : 0;
}

function follow(update: AudioUpdate) {
  const before = audio.update;
  audio.update = update;
  const [left, right] = update.peaks.map(toDb);
  audio.meter = [Math.max(audio.meter[0], left), Math.max(audio.meter[1], right)];
  if (frame === 0 && audio.meter.some((db) => db > MIN_DB)) {
    drawn = performance.now();
    frame = requestAnimationFrame(fall);
  }
  // The list, once there is one, and when a device comes or goes.
  if (update.support === "ready" && (before.support !== "ready" || before.playback.state !== update.playback.state)) {
    refreshDevices();
  }
  if (update.playback.state === "playing" && update.spareMs !== audio.settings.spareMs) {
    audio.settings.spareMs = update.spareMs;
    save();
  }
}

/** Gives the backend the remembered settings, and follows it. Returns how to stop. */
export function startAudio(): () => void {
  setLevel(audio.settings.level);
  sendOutput();
  const stop = onAudioUpdate(follow);
  audioStatus().then(follow, () => {
    // The first event brings it as well.
  });
  return () => {
    cancelAnimationFrame(frame);
    frame = 0;
    stop.then((end) => end());
  };
}
