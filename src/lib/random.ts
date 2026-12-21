// The randomizer (V2, spec/SPEC-randomizer.md): the backend's commands, and
// the locks of the RANDOM window.

import { invoke } from "@tauri-apps/api/core";
import type { PatchUpdate } from "./params";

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
