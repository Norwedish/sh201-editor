// The patch bar's logic (Task 22b): naming the patch, choosing another one,
// and whether the temporary patch was edited.

import type { Getter } from "./layout/types";
import type { PatchChoice } from "./params";

export const BANKS = ["A", "B", "C", "D"];
export const NUMBERS = [1, 2, 3, 4, 5, 6, 7, 8];

/** The blocks of the temporary patch: a change to one of them makes the patch EDITED. */
const PATCH_BLOCKS = ["common", "upper", "lower", "delay", "reverb", "arpeggioCommon"];

/** How the panel names a patch, such as "USER A-1". */
export function slotLabel(patch: PatchChoice): string {
  return `${patch.group.toUpperCase()} ${BANKS[patch.bank] ?? "?"}-${patch.number}`;
}

/** The patch that a press of GROUP, BANK or NUMBER chooses, from the current one, or from USER A-1. */
export function nextChoice(current: PatchChoice | null, change: Partial<PatchChoice>): PatchChoice {
  return { group: "user", bank: 0, number: 1, ...current, ...change };
}

/** A typed name as the synth stores it: printable ASCII only, at most 12 characters. */
export function patchName(text: string): string {
  return [...text]
    .filter((character) => character >= " " && character <= "~")
    .join("")
    .slice(0, 12);
}

/** Whether a parameter belongs to the temporary patch, rather than to the audio filter or the system. */
export function isPatchKey(key: string): boolean {
  const block = key.slice(0, key.indexOf("."));
  return PATCH_BLOCKS.includes(block) || /^pattern\d+$/.test(block);
}

/** Whether the synth follows Bank Select and Program Change: only while both of its receive switches are on. */
export function receivesPatchChoice(get: Getter): boolean {
  return get("system.rx_program_change") === 1 && get("system.rx_bank_select") === 1;
}
