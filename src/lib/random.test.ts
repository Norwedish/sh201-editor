import { describe, expect, it } from "vitest";
import { applyUpdate, keyOf, type ParamValue } from "./params";
import { byArea, clearsHistory, defaultLocks, lockedIds, type SectionInfo } from "./random";

const section = (id: string, area: SectionInfo["area"], locked = false): SectionInfo => ({
  id,
  title: id.split(".")[1],
  area,
  locked,
});

const SECTIONS = [
  section("patch.keyboard", "patch", true),
  section("settings.delay", "settings"),
  section("settings.arpeggio", "settings", true),
  section("upper.filter", "upper"),
  section("lower.filter", "lower"),
];

describe("byArea", () => {
  it("groups the sections by the panel's areas, in their order", () => {
    const groups = byArea(SECTIONS);
    expect(groups.map((group) => group.title)).toEqual(["Patch", "Patch settings", "Upper", "Lower"]);
    expect(groups[1].sections.map((one) => one.id)).toEqual(["settings.delay", "settings.arpeggio"]);
  });

  it("leaves out an area without sections", () => {
    expect(byArea([SECTIONS[3]]).map((group) => group.area)).toEqual(["upper"]);
  });
});

describe("locks", () => {
  it("starts with the sections that are locked by default", () => {
    expect([...defaultLocks(SECTIONS)]).toEqual(["patch.keyboard", "settings.arpeggio"]);
  });

  it("lists the locked ids in the panel's order", () => {
    const locks = new Set(["lower.filter", "patch.keyboard"]);
    expect(lockedIds(SECTIONS, locks)).toEqual(["patch.keyboard", "lower.filter"]);
  });
});

describe("a step's read-back", () => {
  const cutoff: ParamValue = { block: "upper", param: "filter_cutoff", value: 90 };

  it("replaces every value, as a read does", () => {
    const after = applyUpdate(new Map([["upper.filter_resonance", 5]]), { kind: "stepped", values: [cutoff] });
    expect([...after]).toEqual([[keyOf(cutoff), 90]]);
  });

  it("keeps the history, which another read or a lost patch clears", () => {
    expect(clearsHistory({ kind: "stepped", values: [cutoff] })).toBe(false);
    expect(clearsHistory({ kind: "changed", values: [cutoff] })).toBe(false);
    expect(clearsHistory({ kind: "loaded", values: [cutoff] })).toBe(true);
    expect(clearsHistory({ kind: "unreadable" })).toBe(true);
  });
});
