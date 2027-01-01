// What the AUDIO area and the strip share: the state of the sound, the
// settings, which the webview's local storage remembers, and the meter.

import {
  MIN_DB,
  NO_AUDIO,
  audioDevices,
  audioLevel,
  audioRecord,
  audioStatus,
  audioStopRecording,
  audioWay,
  fallen,
  onAudioUpdate,
  openRecordingsFolder,
  parseSettings,
  recordingName,
  toDb,
  type AudioDevice,
  type AudioSettings,
  type AudioUpdate,
  type DeviceList,
  type Way,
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

const WAYS: Way[] = ["toPc", "toSynth"];

export const audio = $state<{
  update: AudioUpdate;
  settings: AudioSettings;
  list: DeviceList;
  /** What the meters show, in dB, left and right. */
  meters: Record<Way, [number, number]>;
  /** Whether the AUDIO area is out of view, so that the strip shows. */
  outOfView: boolean;
  /** Why a command did not work, until the next one. */
  error: string;
}>({
  update: NO_AUDIO,
  settings: load(),
  list: { outputs: [], defaultId: null, inputs: [] },
  meters: { toPc: [MIN_DB, MIN_DB], toSynth: [MIN_DB, MIN_DB] },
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

function send(way: Way) {
  const { on, device, spareMs } = audio.settings[way];
  return run(() => audioWay(way, on, $state.snapshot(device), spareMs));
}

export function turnOn(way: Way, on: boolean) {
  audio.settings[way].on = on;
  save();
  send(way);
}

export function chooseDevice(way: Way, device: AudioDevice | null) {
  audio.settings[way].device = device && { id: device.id, name: device.name };
  save();
  send(way);
}

export function setLevel(way: Way, level: number) {
  audio.settings[way].level = level;
  save();
  audioLevel(way, level).catch(() => {
    // Only while the editor starts or closes.
  });
}

export const record = (on: boolean) => run(() => (on ? audioRecord(recordingName(new Date())) : audioStopRecording()));

export const showRecordings = () => run(openRecordingsFolder);

export async function refreshDevices() {
  try {
    audio.list = await audioDevices();
  } catch (error) {
    audio.error = String(error);
  }
}

let frame = 0;
let drawn = 0;

const aboveBottom = () => WAYS.some((way) => audio.meters[way].some((db) => db > MIN_DB));

/** Lets the meters fall until they are at their bottom. */
function fall(now: number) {
  const passed = now - drawn;
  drawn = now;
  for (const way of WAYS) {
    const [left, right] = audio.meters[way];
    audio.meters[way] = [fallen(left, passed), fallen(right, passed)];
  }
  frame = aboveBottom() ? requestAnimationFrame(fall) : 0;
}

function follow(update: AudioUpdate) {
  const before = audio.update;
  audio.update = update;
  const ways = { toPc: update, toSynth: update.input };
  for (const way of WAYS) {
    const [left, right] = ways[way].peaks.map(toDb);
    const [wasLeft, wasRight] = audio.meters[way];
    audio.meters[way] = [Math.max(wasLeft, left), Math.max(wasRight, right)];
  }
  if (frame === 0 && aboveBottom()) {
    drawn = performance.now();
    frame = requestAnimationFrame(fall);
  }
  // The list, once there is one, and when a device comes or goes.
  const changed =
    before.support !== "ready" ||
    before.playback.state !== update.playback.state ||
    before.input.sending.state !== update.input.sending.state;
  if (update.support === "ready" && changed) refreshDevices();
  const runs = { toPc: update.playback.state === "playing", toSynth: update.input.sending.state === "sending" };
  for (const way of WAYS) {
    const { spareMs } = ways[way];
    if (runs[way] && spareMs !== audio.settings[way].spareMs) {
      audio.settings[way].spareMs = spareMs;
      save();
    }
  }
}

/** Gives the backend the remembered settings, and follows it. Returns how to stop. */
export function startAudio(): () => void {
  for (const way of WAYS) {
    setLevel(way, audio.settings[way].level);
    send(way);
  }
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
