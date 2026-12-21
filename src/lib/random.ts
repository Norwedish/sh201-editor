// The randomizer (V2, spec/SPEC-randomizer.md): the backend's commands, and
// the locks of the RANDOM window.

import { invoke } from "@tauri-apps/api/core";
import type { PatchUpdate } from "./params";
import { BANKS, NUMBERS, slotLabel } from "./patchBar";

export type Area = "patch" | "settings" | "upper" | "lower";

/** A section of the panel that the randomizer can lock. */
export interface SectionInfo {
  id: string;
  title: string;
  area: Area;
  /** Whether it is locked when the window first opens. */
  locked: boolean;
}

/** How many of the randomizer's steps can be undone and redone. */
export interface HistoryView {
  undo: number;
  redo: number;
}

export const NO_HISTORY: HistoryView = { undo: 0, redo: 0 };

export const randomSections = () => invoke<SectionInfo[]>("random_sections");
/** A random patch, with the sections in `locked` kept, to the temporary patch. */
export const randomPatch = (locked: string[]) => invoke<HistoryView>("random_patch", { locked });
/** A variation of the temporary patch by `amount` (1–100 %), with the sections in `locked` kept. */
export const varyPatch = (locked: string[], amount: number) => invoke<HistoryView>("vary_patch", { locked, amount });
export const randomUndo = () => invoke<HistoryView>("random_undo");
export const randomRedo = () => invoke<HistoryView>("random_redo");
export const randomHistory = () => invoke<HistoryView>("random_history");

/** Where A or B of a morph comes from: user slots have bank 0–3 for A–D, number 1–8. */
export type MorphSource =
  | { kind: "current" }
  | { kind: "library"; id: string }
  | { kind: "user"; bank: number; number: number };

export interface MorphNames {
  a: string;
  b: string;
}

/** Loads A and B; a user slot is read from the synth first. */
export const morphBegin = (a: MorphSource, b: MorphSource) => invoke<MorphNames>("morph_begin", { a, b });
/** The slider moved to `position` (0–100 %): only the changed parameters go out. */
export const morphTo = (position: number, locked: string[]) => invoke<void>("morph_to", { position, locked });
/** The slider was let go: the morph since it moved is one step. */
export const morphEnd = () => invoke<HistoryView>("morph_end");

/** A choice in the lists of A and B. */
export interface SourceChoice {
  value: string;
  label: string;
  group: "SH-201" | "Library";
}

/** The current patch, the 32 user slots, then the library's patches. */
export function sourceChoices(entries: { id: string; name: string }[]): SourceChoice[] {
  const synth: SourceChoice[] = [{ value: "current", label: "Current patch", group: "SH-201" }];
  BANKS.forEach((_, bank) => {
    for (const number of NUMBERS) {
      synth.push({ value: `user:${bank}-${number}`, label: slotLabel({ group: "user", bank, number }), group: "SH-201" });
    }
  });
  const library = entries.map(
    (entry): SourceChoice => ({ value: `library:${entry.id}`, label: entry.name.trim() || "(no name)", group: "Library" }),
  );
  return [...synth, ...library];
}

/** The source of a choice that `sourceChoices` made. */
export function sourceOf(value: string): MorphSource {
  if (value.startsWith("library:")) return { kind: "library", id: value.slice("library:".length) };
  const slot = /^user:(\d)-(\d)$/.exec(value);
  if (slot) return { kind: "user", bank: Number(slot[1]), number: Number(slot[2]) };
  return { kind: "current" };
}

export interface AreaGroup {
  area: Area;
  title: string;
  sections: SectionInfo[];
}

/** The panel's areas, as its "Go to" links name them. */
const AREAS: [Area, string][] = [
  ["patch", "Patch"],
  ["settings", "Patch settings"],
  ["upper", "Upper"],
  ["lower", "Lower"],
];

/** The sections grouped by the panel's areas, in their order. */
export function byArea(sections: SectionInfo[]): AreaGroup[] {
  return AREAS.map(([area, title]) => ({
    area,
    title,
    sections: sections.filter((section) => section.area === area),
  })).filter((group) => group.sections.length > 0);
}

/** The ids of the sections locked when the window first opens. */
export function defaultLocks(sections: SectionInfo[]): Set<string> {
  return new Set(sections.filter((section) => section.locked).map((section) => section.id));
}

/** The ids of the locked sections, in the panel's order. */
export function lockedIds(sections: SectionInfo[], locks: Set<string>): string[] {
  return sections.filter((section) => locks.has(section.id)).map((section) => section.id);
}

/**
 * Whether an update of the patch empties the backend's history: a read of
 * the patch (another patch, or Listen) or a patch that cannot be read. A
 * step's own read-back does not.
 */
export function clearsHistory(update: PatchUpdate): boolean {
  return update.kind === "loaded" || update.kind === "unreadable";
}
