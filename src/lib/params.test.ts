import { describe, expect, it } from "vitest";
import { KNOBS, applyUpdate, keyOf, type ParamValue } from "./params";

const cutoff: ParamValue = { block: "upper", param: "filter_cutoff", value: 10 };
const resonance: ParamValue = { block: "upper", param: "filter_resonance", value: 20 };

describe("applyUpdate", () => {
  it("replaces every value when a patch is loaded", () => {
    const before = new Map([[keyOf(resonance), 99]]);
    const after = applyUpdate(before, { kind: "loaded", values: [cutoff] });
    expect([...after]).toEqual([[keyOf(cutoff), 10]]);
  });

  it("changes only the reported values", () => {
    const before = new Map([
      [keyOf(cutoff), 10],
      [keyOf(resonance), 20],
    ]);
    const after = applyUpdate(before, { kind: "changed", values: [{ ...resonance, value: 100 }] });
    expect(after.get(keyOf(cutoff))).toBe(10);
    expect(after.get(keyOf(resonance))).toBe(100);
  });

  it("forgets every value when the patch cannot be read", () => {
    const after = applyUpdate(new Map([[keyOf(cutoff), 10]]), { kind: "unreadable" });
    expect(after.size).toBe(0);
  });

  it("leaves the map it was given alone", () => {
    const before = new Map([[keyOf(cutoff), 10]]);
    applyUpdate(before, { kind: "changed", values: [{ ...cutoff, value: 11 }] });
    expect(before.get(keyOf(cutoff))).toBe(10);
  });
});

describe("KNOBS", () => {
  it("are the five knobs of the vertical slice, all on the upper tone", () => {
    expect(KNOBS.map((knob) => knob.param)).toEqual([
      "filter_cutoff",
      "filter_resonance",
      "filter_env_depth",
      "amp_level",
      "amp_overdrive_drive",
    ]);
    expect(KNOBS.every((knob) => knob.block === "upper")).toBe(true);
  });
});
