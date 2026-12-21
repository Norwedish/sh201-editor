import { describe, expect, it } from "vitest";
import { isPatchKey, nextChoice, patchName, receivesPatchChoice, slotLabel } from "./patchBar";

describe("slotLabel", () => {
  it("names a patch as the panel does", () => {
    expect(slotLabel({ group: "user", bank: 0, number: 1 })).toBe("USER A-1");
    expect(slotLabel({ group: "preset", bank: 3, number: 8 })).toBe("PRESET D-8");
  });
});

describe("nextChoice", () => {
  it("changes one of group, bank and number of the current patch", () => {
    expect(nextChoice({ group: "user", bank: 1, number: 2 }, { group: "preset" })).toEqual({
      group: "preset",
      bank: 1,
      number: 2,
    });
    expect(nextChoice({ group: "user", bank: 1, number: 2 }, { number: 7 })).toEqual({
      group: "user",
      bank: 1,
      number: 7,
    });
  });

  it("starts from USER A-1 when the current patch is unknown", () => {
    expect(nextChoice(null, { bank: 2 })).toEqual({ group: "user", bank: 2, number: 1 });
  });
});

describe("patchName", () => {
  it("keeps printable ASCII, at most 12 characters", () => {
    expect(patchName("Brass Pad")).toBe("Brass Pad");
    expect(patchName("Pad ✓ 2")).toBe("Pad  2");
    expect(patchName("ABCDEFGHIJKLMN")).toBe("ABCDEFGHIJKL");
  });
});

describe("isPatchKey", () => {
  it("counts the patch's parameters, but not the audio filter or the system", () => {
    expect(isPatchKey("upper.filter_cutoff")).toBe(true);
    expect(isPatchKey("common.level")).toBe(true);
    expect(isPatchKey("arpeggioCommon.grid")).toBe(true);
    expect(isPatchKey("pattern1.original_note")).toBe(true);
    expect(isPatchKey("pattern16.step_32")).toBe(true);
    expect(isPatchKey("patterns.step_01")).toBe(false);
    expect(isPatchKey("audioFilter.cutoff")).toBe(false);
    expect(isPatchKey("system.master_tune")).toBe(false);
  });
});

describe("receivesPatchChoice", () => {
  const values = (programChange?: number, bankSelect?: number) => (key: string) =>
    ({ "system.rx_program_change": programChange, "system.rx_bank_select": bankSelect })[key];

  it("needs both of the synth's receive switches on", () => {
    expect(receivesPatchChoice(values(1, 1))).toBe(true);
    expect(receivesPatchChoice(values(1, 0))).toBe(false);
    expect(receivesPatchChoice(values(0, 1))).toBe(false);
    expect(receivesPatchChoice(values())).toBe(false);
  });
});
