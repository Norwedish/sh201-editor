// The patch library (Tasks 24 and 25): the backend's commands, and the
// window's logic. docs/design/library.md has the owner's choices.

import { invoke } from "@tauri-apps/api/core";
import type { UserSlot } from "./backup";

/** A patch in the library. */
export interface LibraryEntry {
  /** The file name without ".json". */
  id: string;
  name: string;
  tags: string[];
  /** Where the patch came from, in words. */
  source: string;
  /** When it entered the library, in UTC, such as "2026-12-17T20:12:47Z". */
  added: string;
}

/** A file that could not be read or imported, and why. */
export interface Unreadable {
  file: string;
  reason: string;
}

/** The library's patches by name, and the files in its folder that it cannot read. */
export interface Listing {
  entries: LibraryEntry[];
  unreadable: Unreadable[];
}

/** What adding patches did: skipped holds the names of those the library had already. */
export interface Added {
  added: LibraryEntry[];
  skipped: string[];
}

export interface Imported extends Added {
  failed: Unreadable[];
}

/** What listening did: "changed" means nothing yet, as the patch on the synth has changes it would replace. */
export type Audition = "played" | "changed";

export const listLibrary = () => invoke<Listing>("library_list");
export const importFiles = (paths: string[]) => invoke<Imported>("library_import", { paths });
/** Writes a patch to `path`: .syx for the temporary patch, or the library's JSON. */
export const exportPatch = (id: string, path: string) => invoke<void>("library_export", { id, path });
export const renamePatch = (id: string, name: string) => invoke<LibraryEntry>("library_rename", { id, name });
export const setPatchTags = (id: string, tags: string[]) => invoke<LibraryEntry>("library_set_tags", { id, tags });
/** Saves the synth's current patch, read fresh from the synth. */
export const saveCurrentPatch = () => invoke<Added>("library_save_current");
/** Reads the chosen user slots into the library; each patch read is a "transfer-step" event. */
export const readUserSlots = (slots: UserSlot[]) => invoke<Added>("library_read_user_slots", { slots });
export const audition = (id: string, replaceEdits: boolean) =>
  invoke<Audition>("library_audition", { id, replaceEdits });
/** Writes a patch to a user slot and reads it back to check it. */
export const sendToSlot = (id: string, bank: number, number: number) =>
  invoke<void>("library_send", { id, bank, number });
/** Moves a patch's file to the library's Deleted folder. */
export const deletePatch = (id: string) => invoke<void>("library_delete", { id });
export const openLibraryFolder = () => invoke<void>("open_library_folder");

const lower = (text: string) => text.toLowerCase();

/** The patches whose name, tags or source hold each word of `search`, and that have every tag of `tags`, whatever the case. */
export function filterEntries(entries: LibraryEntry[], search: string, tags: string[]): LibraryEntry[] {
  const words = lower(search).split(/\s+/).filter(Boolean);
  const wanted = tags.map(lower);
  return entries.filter((entry) => {
    const own = entry.tags.map(lower);
    const text = lower([entry.name, ...entry.tags, entry.source].join(" "));
    return words.every((word) => text.includes(word)) && wanted.every((tag) => own.includes(tag));
  });
}

/** The tags in use, each once as first written, in alphabetical order whatever the case. */
export function tagsInUse(entries: LibraryEntry[]): string[] {
  const tags = new Map<string, string>();
  for (const tag of entries.flatMap((entry) => entry.tags)) {
    if (!tags.has(lower(tag))) tags.set(lower(tag), tag);
  }
  return [...tags.entries()].sort(([first], [second]) => (first < second ? -1 : first > second ? 1 : 0)).map(([, tag]) => tag);
}

/** The tags with those typed added: separated by commas, trimmed, without empty ones or ones there already, whatever their case. */
export function addTags(tags: string[], typed: string): string[] {
  const result = [...tags];
  for (const tag of typed.split(",").map((part) => part.trim())) {
    if (tag && !result.some((known) => lower(known) === lower(tag))) result.push(tag);
  }
  return result;
}

const count = (number: number, one: string, many: string) => `${number} ${number === 1 ? one : many}`;
const patches = (number: number) => (number === 0 ? "no patches" : count(number, "patch", "patches"));

/** What adding patches did, in words. */
export function addedReport(added: Added): string {
  const parts = [`Added ${patches(added.added.length)}.`];
  if (added.skipped.length > 0) {
    parts.push(`Skipped ${patches(added.skipped.length)} that the library has already.`);
  }
  return parts.join(" ");
}

/** What importing files did, in words. The window lists the files that failed. */
export function importReport(imported: Imported): string {
  const parts = [addedReport(imported)];
  if (imported.failed.length > 0) {
    parts.push(`${count(imported.failed.length, "file", "files")} could not be imported.`);
  }
  return parts.join(" ");
}

const two = (value: number) => String(value).padStart(2, "0");

/** When a patch was added, in local time, such as "2026-12-17 21:12"; nothing if the moment cannot be read. */
export function addedLabel(added: string): string {
  const moment = new Date(added);
  if (!added || Number.isNaN(moment.getTime())) return "";
  const day = `${moment.getFullYear()}-${two(moment.getMonth() + 1)}-${two(moment.getDate())}`;
  return `${day} ${two(moment.getHours())}:${two(moment.getMinutes())}`;
}

/** A file name for exporting a patch: its name, with what Windows does not allow in a file name replaced, or "patch". */
export function exportName(name: string, extension: "syx" | "json"): string {
  const safe = name
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_")
    .replace(/[. ]+$/, "")
    .trim();
  return `${safe || "patch"}.${extension}`;
}
