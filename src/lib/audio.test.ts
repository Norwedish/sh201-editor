import { describe, expect, it } from "vitest";
import {
  FIRST_SETTINGS,
  LEVEL,
  NO_AUDIO,
  deviceOptions,
  elapsed,
  fallen,
  meterLights,
  parseSettings,
  recordingLine,
  recordingName,
  statusLine,
  toDb,
  type Playback,
  type Recording,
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
    expect(parseSettings(null)).toEqual({ on: false, device: null, level: 0, spareMs: 3 });
  });

  it("brings back what was stored", () => {
    const settings = { on: true, device: CABLE, level: -12, spareMs: 5 };
    expect(parseSettings(JSON.stringify(settings))).toEqual(settings);
  });

  it("replaces only what does not fit", () => {
    expect(parseSettings("nonsense")).toEqual(FIRST_SETTINGS);
    expect(parseSettings("null")).toEqual(FIRST_SETTINGS);
    expect(parseSettings('{"on":true,"device":{"id":1},"level":7,"spareMs":900}')).toEqual({
      ...FIRST_SETTINGS,
      on: true,
    });
  });
});

describe("deviceOptions", () => {
  it("starts with Windows' default device, and sorts the others", () => {
    expect(deviceOptions([SPEAKERS, CABLE], CABLE).map((option) => option.label)).toEqual([
      "Windows' default device",
      "Cable",
      "Speakers",
    ]);
  });

  it("keeps a chosen device that is not there, and says so", () => {
    expect(deviceOptions([SPEAKERS], CABLE).at(-1)).toEqual({ device: CABLE, label: "Cable (not there)" });
  });

  it("numbers devices with the same name", () => {
    const labels = deviceOptions([SPEAKERS, { ...SPEAKERS, id: "3" }], null).map((option) => option.label);
    expect(labels.slice(1)).toEqual(["Speakers", "Speakers (2)"]);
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
