import { describe, expect, it } from "vitest";
import { centreOf, litTicks, optionAngles, scaleEnds, sliderGeometry, stepOption, TICKS } from "./scale";

const numbers = (min: number, max: number, centre = 0) =>
  Array.from({ length: max - min + 1 }, (_, i) => {
    const shown = min + i - centre;
    return shown > 0 && centre > 0 ? `+${shown}` : String(shown);
  });

/** The indexes of the ticks that light. */
const lit = (ticks: boolean[]) => ticks.flatMap((on, index) => (on ? [index] : []));

describe("centreOf", () => {
  it("finds the value that shows 0 inside the range", () => {
    // Fine tune: raw 14-114 shows -50...+50.
    expect(centreOf(numbers(14, 114, 64), 14)).toBe(64);
  });

  it("finds C for a pan", () => {
    const pan = Array.from({ length: 128 }, (_, raw) => (raw < 64 ? `L${64 - raw}` : raw > 64 ? `R${raw - 64}` : "C"));
    expect(centreOf(pan, 0)).toBe(64);
  });

  it("has no centre when 0 is the lowest value or is missing", () => {
    expect(centreOf(numbers(0, 127), 0)).toBeNull();
    expect(centreOf(["SAW", "SQU"], 0)).toBeNull();
  });

  it("keeps a centre at the top of the range, as for a damp gain of -36...0", () => {
    expect(centreOf(numbers(0, 36, 36), 0)).toBe(36);
  });

  it("takes 440.00 Hz as the centre of Master Tune", () => {
    // Raw 24-2024, a tenth of a cent each; raw 1024 is A4 at 440.00 Hz.
    const tune = Array.from({ length: 2001 }, (_, index) => (index === 1000 ? "440.00 Hz" : `${index} Hz`));
    expect(centreOf(tune, 24)).toBe(1024);
    expect(scaleEnds(tune, 24)).toEqual(["-", "+"]);
  });
});

describe("scaleEnds", () => {
  it("prints - and + for a scale with a centre inside it", () => {
    expect(scaleEnds(numbers(14, 114, 64), 14)).toEqual(["-", "+"]);
  });

  it("prints MIN and MAX for a long numeric scale", () => {
    expect(scaleEnds(numbers(0, 127), 0)).toEqual(["MIN", "MAX"]);
  });

  it("prints nothing for words or short ranges", () => {
    expect(scaleEnds(["SAW", "SQU", "TRI"], 0)).toBeNull();
    expect(scaleEnds(numbers(1, 8), 1)).toBeNull();
  });
});

describe("litTicks", () => {
  it("lights nothing at the lowest value and everything at the highest", () => {
    expect(lit(litTicks(0, 0, 127, null))).toEqual([]);
    expect(lit(litTicks(127, 0, 127, null))).toHaveLength(TICKS);
  });

  it("lights the ticks up to the value", () => {
    // 64 of 0-127 is just past half: ticks 0 to 10 of 0 to 20.
    expect(lit(litTicks(64, 0, 127, null))).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    // One step above the lowest value already lights the first tick.
    expect(lit(litTicks(1, 0, 127, null))).toEqual([0]);
  });

  it("lights from the centre to the value on a scale with a centre", () => {
    expect(lit(litTicks(64, 1, 127, 64))).toEqual([]);
    expect(lit(litTicks(127, 1, 127, 64))).toEqual([10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
    expect(lit(litTicks(1, 1, 127, 64))).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    expect(lit(litTicks(65, 1, 127, 64))).toEqual([10]);
  });
});

describe("sliderGeometry", () => {
  it("puts the cap at the bottom for the lowest value and at the top for the highest", () => {
    expect(sliderGeometry(0, 0, 127, null)).toEqual({ y: 110, fillY: 110, fillHeight: 0 });
    expect(sliderGeometry(127, 0, 127, null)).toEqual({ y: 10, fillY: 10, fillHeight: 100 });
  });

  it("fills from the centre on a scale with a centre", () => {
    expect(sliderGeometry(64, 1, 127, 64)).toEqual({ y: 60, fillY: 60, fillHeight: 0 });
    expect(sliderGeometry(127, 1, 127, 64)).toEqual({ y: 10, fillY: 10, fillHeight: 50 });
    expect(sliderGeometry(1, 1, 127, 64)).toEqual({ y: 110, fillY: 60, fillHeight: 50 });
  });
});

describe("optionAngles", () => {
  it("spreads the waveforms from -135 to +135 degrees, with SINE at the top", () => {
    const angles = optionAngles(9);
    expect(angles[0]).toBe(-135);
    expect(angles[4]).toBe(0);
    expect(angles[8]).toBe(135);
  });

  it("puts the square of the seven LFO shapes at the top", () => {
    expect(optionAngles(7)).toEqual([-135, -90, -45, 0, 45, 90, 135]);
  });
});

describe("stepOption", () => {
  const lowFreq = [2, 0, 1]; // CUT, FLAT, BOOST as the panel lists them

  it("steps to the next option in the panel's order and wraps around", () => {
    expect(stepOption(lowFreq, 2, 1)).toBe(0);
    expect(stepOption(lowFreq, 1, 1)).toBe(2);
  });

  it("steps back and wraps around", () => {
    expect(stepOption(lowFreq, 2, -1)).toBe(1);
  });

  it("starts at the first option for an unknown value", () => {
    expect(stepOption(lowFreq, 7, 1)).toBe(2);
  });
});
