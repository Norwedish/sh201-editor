import { describe, expect, it } from "vitest";
import { applyUpdate, keyOf, type ParamValue } from "./params";
import {
  byArea,
  clearsHistory,
  defaultLocks,
  lockedIds,
  sourceChoices,
  sourceOf,
  type SectionInfo,
} from "./random";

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

describe("morph sources", () => {
  const entries = [
    { id: "abc", name: "Warm Pad    " },
    { id: "def", name: "            " },
  ];

  it("offers the current patch, the 32 user slots and the library's patches", () => {
    const choices = sourceChoices(entries);
    expect(choices[0]).toEqual({ value: "current", label: "Current patch", group: "SH-201" });
    expect(choices[1]).toEqual({ value: "user:0-1", label: "USER A-1", group: "SH-201" });
    expect(choices[32]).toEqual({ value: "user:3-8", label: "USER D-8", group: "SH-201" });
    expect(choices.slice(33)).toEqual([
      { value: "library:abc", label: "Warm Pad", group: "Library" },
      { value: "library:def", label: "(no name)", group: "Library" },
    ]);
  });

  it("turns a choice into the source the backend reads", () => {
    expect(sourceOf("current")).toEqual({ kind: "current" });
    expect(sourceOf("user:2-7")).toEqual({ kind: "user", bank: 2, number: 7 });
    expect(sourceOf("library:a:b")).toEqual({ kind: "library", id: "a:b" });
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
