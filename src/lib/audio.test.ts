import { describe, expect, it } from "vitest";
import {
  FIRST_SETTINGS,
  LEVEL,
  NO_AUDIO,
  deviceOptions,
  elapsed,
  fallen,
  inputLine,
  meterLights,
  parseSettings,
  recordingLine,
  recordingName,
  shortStatus,
  statusLine,
  toDb,
  type Playback,
  type Recording,
  type Sending,
  type WaySettings,
} from "./audio";

const SPEAKERS = { id: "1", name: "Speakers" };
const CABLE = { id: "2", name: "Cable" };

describe("LEVEL", () => {
  it("has a label for every dB, from off to 0", () => {
    expect(LEVEL.labels).toHaveLength(LEVEL.max - LEVEL.min + 1);
    expect(LEVEL.labels[0]).toBe("OFF");
    expect(LEVEL.labels[54]).toBe("-6 dB");
    expect(LEVEL.labels[60]).toBe("0 dB");
  });
});

describe("parseSettings", () => {
  it("is off on Windows' default device the first time", () => {
    expect(parseSettings(null).toPc).toEqual({ on: false, device: null, level: 0, spareMs: 3 });
    expect(parseSettings(null).toSynth).toEqual({ on: false, device: null, level: -12, spareMs: 3 });
  });

  it("brings back what was stored", () => {
    const settings = {
      toPc: { on: true, device: CABLE, level: -12, spareMs: 5 },
      toSynth: { on: true, device: SPEAKERS, level: 0, spareMs: 9 },
    };
    expect(parseSettings(JSON.stringify(settings))).toEqual(settings);
  });

  it("replaces only what does not fit", () => {
    expect(parseSettings("nonsense")).toEqual(FIRST_SETTINGS);
    expect(parseSettings("null")).toEqual(FIRST_SETTINGS);
    expect(parseSettings('{"toSynth":{"on":true,"device":{"id":1},"level":7,"spareMs":900}}')).toEqual({
      ...FIRST_SETTINGS,
      toSynth: { ...FIRST_SETTINGS.toSynth, on: true },
    });
  });
});

describe("deviceOptions", () => {
  const MICROPHONE = { id: "3", name: "Microphone", otherEnd: null };
  const CABLE_END = { id: "4", name: "Cable", otherEnd: CABLE.id };
  const list = (...outputs: (typeof CABLE)[]) => ({
    outputs,
    defaultId: SPEAKERS.id,
    inputs: [MICROPHONE, CABLE_END],
  });
  const settings = (toPc: Partial<WaySettings>, toSynth: Partial<WaySettings> = {}) => ({
    toPc: { ...FIRST_SETTINGS.toPc, ...toPc },
    toSynth: { ...FIRST_SETTINGS.toSynth, ...toSynth },
  });

  it("starts with the choice without a device, and sorts the others", () => {
    const labels = (way: "toPc" | "toSynth") =>
      deviceOptions(way, list(SPEAKERS, CABLE), settings({ device: CABLE })).map((option) => option.label);
    expect(labels("toPc")).toEqual(["Windows' default device", "Cable", "Speakers"]);
    expect(labels("toSynth")).toEqual(["Everything except the editor", "Cable", "Microphone"]);
  });

  it("keeps a chosen device that is not there, and says so", () => {
    const options = deviceOptions("toPc", list(SPEAKERS), settings({ device: CABLE }));
    expect(options.at(-1)).toEqual({ device: CABLE, label: "Cable (not there)", refused: false });
  });

  it("numbers devices with the same name", () => {
    const options = deviceOptions("toPc", list(SPEAKERS, { ...SPEAKERS, id: "3" }), settings({}));
    expect(options.slice(1).map((option) => option.label)).toEqual(["Speakers", "Speakers (2)"]);
  });

  it("refuses what would bring the synth's sound back to it, and says why", () => {
    const refused = (...args: Parameters<typeof settings>) =>
      (["toPc", "toSynth"] as const).map((way) =>
        deviceOptions(way, list(SPEAKERS, CABLE), settings(...args))
          .filter((option) => option.refused)
          .map((option) => option.label),
      );
    expect(refused({}, {})).toEqual([[], []]);
    expect(refused({ on: true })).toEqual([[], []]);
    expect(refused({ on: true, device: CABLE })).toEqual([[], ["Cable (the synth plays into it)"]]);
    expect(refused({}, { on: true })).toEqual([[], []]);
    expect(refused({}, { on: true, device: MICROPHONE })).toEqual([[], []]);
    expect(refused({}, { on: true, device: CABLE_END })).toEqual([["Cable (TO SYNTH takes its sound)"], []]);
    // Windows' default device is an end of the cable too.
    const options = deviceOptions(
      "toPc",
      { ...list(SPEAKERS, CABLE), defaultId: CABLE.id },
      settings({}, { on: true, device: CABLE_END }),
    );
    expect(options.map((option) => option.refused)).toEqual([true, true, false]);
  });
});

describe("statusLine", () => {
  const line = (playback: Playback) => statusLine({ ...NO_AUDIO, support: "ready", latencyMs: 10.6, playback });

  it("asks for USB without it", () => {
    expect(statusLine({ ...NO_AUDIO, support: "needsUsb" }).text).toContain("over USB");
  });

  it("shows the latency while it plays", () => {
    expect(line({ state: "playing", device: "Cable" })).toEqual({ text: "Playing, 11 ms", problem: false });
  });

  it("names a missing or failing device, and the USB side without one", () => {
    expect(line({ state: "missing", device: "Cable" }).text).toContain("Cable is not there");
    expect(line({ state: "failed", device: "Cable", reason: "in use" })).toEqual({
      text: "Cable does not work: in use. Trying again",
      problem: true,
    });
    expect(line({ state: "failed", device: null, reason: "gone" }).text).toContain("The sound over USB");
  });
});

describe("the sound to the synth", () => {
  const update = (sending: Sending, playback: Playback = { state: "off" }) => ({
    ...NO_AUDIO,
    support: "ready" as const,
    latencyMs: 11,
    playback,
    input: { ...NO_AUDIO.input, sending, latencyMs: 9.4 },
  });
  const on = (device: string): Playback => ({ state: "playing", device });

  it("has its latency in the status, next to that of the sound to the PC", () => {
    expect(statusLine(update({ state: "sending" })).text).toBe("To the synth, 9 ms");
    expect(statusLine(update({ state: "sending" }, on("Speakers"))).text).toBe("Playing, 11 ms. To the synth, 9 ms");
    expect(statusLine(update({ state: "blocked", device: "Speakers" })).text).toBe("Off");
  });

  it("has only the latencies on the strip", () => {
    expect(shortStatus(update({ state: "sending" }, on("Speakers")))).toBe("11 / 9 ms");
    expect(shortStatus(update({ state: "sending" }))).toBe("9 ms");
    expect(shortStatus(update({ state: "off" }, on("Speakers")))).toBe("11 ms");
    expect(shortStatus(update({ state: "off" }))).toBe("Off");
  });

  it("says what is wrong, and what to do", () => {
    expect(inputLine(update({ state: "off" }), null)).toBeNull();
    expect(inputLine(update({ state: "blocked", device: "Speakers" }), SPEAKERS)?.text).toContain("on Speakers");
    expect(inputLine(update({ state: "missing", device: "Cable" }), CABLE)?.text).toContain("Cable is not there");
    expect(inputLine(update({ state: "failed", reason: "in use" }), null)).toEqual({
      text: "The PC's sound cannot be taken: in use. Trying again",
      problem: true,
    });
  });

  it("warns of a loop that it cannot see, through a virtual device", () => {
    const warns = (device: string, source: typeof CABLE | null) =>
      inputLine(update({ state: "sending" }, on(device)), source) !== null;
    expect(warns("Speakers", null)).toBe(false);
    expect(warns("CABLE Input (VB-Audio Virtual Cable)", null)).toBe(true);
    expect(warns("Voicemeeter Input", { id: "4", name: "Voicemeeter Out B1" })).toBe(true);
    expect(warns("Voicemeeter Input", { id: "5", name: "Microphone" })).toBe(false);
    expect(inputLine(update({ state: "sending" }), null)).toBeNull();
  });
});

describe("recordingLine", () => {
  const done: Recording = { running: false, seconds: 3, files: ["a.wav"], missingMs: 0, problem: null };

  it("says nothing while a recording runs", () => {
    expect(recordingLine(null)).toBeNull();
    expect(recordingLine({ ...done, running: true })).toBeNull();
  });

  it("names the file, and what went wrong", () => {
    expect(recordingLine(done)).toEqual({ text: "Saved as a.wav", problem: false });
    expect(recordingLine({ ...done, files: ["a.wav", "a (2).wav"], missingMs: 12, problem: "the disk is full" })).toEqual({
      text: "The recording ended: the disk is full. Saved as a.wav and 1 more, with 12 ms of silence for lost sound",
      problem: true,
    });
  });
});

describe("elapsed", () => {
  it("shows minutes and seconds, and hours when there are any", () => {
    expect([0, 84.9, 3599, 3723].map(elapsed)).toEqual(["00:00", "01:24", "59:59", "1:02:03"]);
  });
});

describe("recordingName", () => {
  it("has the local date and time", () => {
    expect(recordingName(new Date(2026, 11, 31, 18, 5, 2))).toBe("SH-201 2026-12-31 18-05-02");
  });
});

describe("the meter", () => {
  it("turns samples into dB", () => {
    expect(toDb(1)).toBe(0);
    expect(toDb(0.1)).toBeCloseTo(-20);
    expect([toDb(0), toDb(1e-9)]).toEqual([-60, -60]);
  });

  it("lights up along its printed marks", () => {
    expect([-60, -40, -20, -10, 0, 3].map((db) => meterLights(db, 20))).toEqual([0, 5, 10, 15, 20, 20]);
  });

  it("falls slowly, down to its bottom", () => {
    expect(fallen(-10, 40)).toBe(-11);
    expect(fallen(-59, 1000)).toBe(-60);
  });
});
