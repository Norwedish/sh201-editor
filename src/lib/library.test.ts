import { describe, expect, it } from "vitest";
import {
  addedLabel,
  addedReport,
  addTags,
  exportName,
  filterEntries,
  importReport,
  tagsInUse,
  type LibraryEntry,
} from "./library";

const entry = (id: string, name: string, tags: string[] = [], source = "SH-201, USER A-1"): LibraryEntry => ({
  id,
  name,
  tags,
  source,
  added: "2026-12-17T20:12:47Z",
});

const bass = entry("1", "Test Bass", ["bass", "Mono"]);
const lead = entry("2", "Test Lead", ["lead", "mono"], "SH-201 backup 2026-12-16 22-27-55.syx, USER B-2");
const pad = entry("3", "Soft Pad", ["pad"]);
const all = [bass, lead, pad];

describe("filterEntries", () => {
  it("keeps every patch without a search or tags", () => {
    expect(filterEntries(all, "", [])).toEqual(all);
    expect(filterEntries(all, "   ", [])).toEqual(all);
  });

  it("finds each word of the search in the name, the tags or the source, whatever the case", () => {
    expect(filterEntries(all, "test", [])).toEqual([bass, lead]);
    expect(filterEntries(all, "TEST mono", [])).toEqual([bass, lead]);
    expect(filterEntries(all, "test pad", [])).toEqual([]);
    expect(filterEntries(all, "backup", [])).toEqual([lead]);
  });

  it("keeps the patches that have every chosen tag, whatever its case", () => {
    expect(filterEntries(all, "", ["MONO"])).toEqual([bass, lead]);
    expect(filterEntries(all, "", ["mono", "lead"])).toEqual([lead]);
    expect(filterEntries(all, "soft", ["mono"])).toEqual([]);
  });
});

describe("tagsInUse", () => {
  it("offers each tag once, as first written, in alphabetical order", () => {
    expect(tagsInUse(all)).toEqual(["bass", "lead", "Mono", "pad"]);
    expect(tagsInUse([])).toEqual([]);
  });
});

describe("addTags", () => {
  it("adds the tags typed, separated by commas and trimmed", () => {
    expect(addTags(["bass"], " warm , dark ")).toEqual(["bass", "warm", "dark"]);
  });

  it("leaves out empty tags and tags the patch has already, whatever their case", () => {
    expect(addTags(["bass"], "BASS, , bass")).toEqual(["bass"]);
    expect(addTags([], "  ")).toEqual([]);
    expect(addTags([], "Warm, warm")).toEqual(["Warm"]);
  });
});

describe("addedReport", () => {
  it("counts the patches added and those the library had already", () => {
    expect(addedReport({ added: [bass], skipped: [] })).toBe("Added 1 patch.");
    expect(addedReport({ added: [bass, lead], skipped: ["Soft Pad"] })).toBe(
      "Added 2 patches. Skipped 1 patch that the library has already.",
    );
    expect(addedReport({ added: [], skipped: ["Soft Pad", "Test Lead"] })).toBe(
      "Added no patches. Skipped 2 patches that the library has already.",
    );
    expect(addedReport({ added: [], skipped: [] })).toBe("Added no patches.");
  });
});

describe("importReport", () => {
  it("adds the files that could not be imported", () => {
    expect(importReport({ added: [bass], skipped: [], failed: [] })).toBe("Added 1 patch.");
    expect(
      importReport({ added: [], skipped: [], failed: [{ file: "notes.txt", reason: "only .syx and .json files" }] }),
    ).toBe("Added no patches. 1 file could not be imported.");
    expect(
      importReport({
        added: [bass],
        skipped: ["Soft Pad"],
        failed: [
          { file: "a.syx", reason: "x" },
          { file: "b.json", reason: "y" },
        ],
      }),
    ).toBe("Added 1 patch. Skipped 1 patch that the library has already. 2 files could not be imported.");
  });
});

describe("addedLabel", () => {
  it("shows when a patch was added in local time", () => {
    const moment = new Date(2026, 11, 17, 21, 5, 47);
    expect(addedLabel(moment.toISOString())).toBe("2026-12-17 21:05");
  });

  it("shows nothing for a moment it cannot read", () => {
    expect(addedLabel("")).toBe("");
    expect(addedLabel("yesterday")).toBe("");
  });
});

describe("exportName", () => {
  it("names the file after the patch", () => {
    expect(exportName("Test Bass", "syx")).toBe("Test Bass.syx");
    expect(exportName("Soft Pad  ", "json")).toBe("Soft Pad.json");
  });

  it("replaces what a file name cannot hold, and names a patch without a name", () => {
    expect(exportName('A/B:C*D?"E', "syx")).toBe("A_B_C_D__E.syx");
    expect(exportName("Lead...", "syx")).toBe("Lead.syx");
    expect(exportName("   ", "syx")).toBe("patch.syx");
  });
});
