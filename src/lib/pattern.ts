// The PATTERN window's logic (V2, spec/SPEC-arp-seq-editor.md): the grid of
// the patch's 16 arpeggio pattern rows, what a click, a Shift-click, a drag
// and the keys do to a cell, and the backend's commands.
//
// The raw values mean what `crates/sh201-core/src/params/pattern.rs` says;
// the same examples are tested there. HW-UNVERIFIED: that 128 is Tie.

import { invoke } from "@tauri-apps/api/core";
import type { Getter } from "./layout/types";
import type { HistoryView } from "./random";

/** A step that plays nothing. */
export const REST = 0;
/** A step that holds the note before it. HW-UNVERIFIED. */
export const TIE = 128;
/** An Original Note that is OFF: the row is not used. */
export const OFF = 128;
/** The velocity of a cell turned on with a click. */
export const CLICK_VELOCITY = 100;
export const ROWS = 16;
export const STEPS = 32;
/** The note of the lowest row in use when no row below it has one: C4. */
const FIRST_NOTE = 60;
const TOP_NOTE = 127;
/** How many pixels of a drag make one step of velocity. */
const PIXELS_PER_VELOCITY = 2;

/** One row: its Original Note (0–127, or OFF) and its 32 raw steps. */
export interface Row {
  note: number;
  cells: number[];
}

/** The patch's arpeggio style: Note 1 first, and End Step (1–32). */
export interface Grid {
  rows: Row[];
  endStep: number;
}

/** A cell's place: row 0 is Note 1, step 0 is Step 1. */
export interface Place {
  row: number;
  step: number;
}

/** One value to set: pattern `note` (1–16), `index` 0 for its Original Note or 1–32 for a step. */
export interface Edit {
  note: number;
  index: number;
  value: number;
}

export type CellKind = "rest" | "on" | "tie";

export function kindOf(raw: number): CellKind {
  if (raw === REST) return "rest";
  if (raw === TIE) return "tie";
  return "on";
}

/** The key of a pattern value in the panel's map of values. */
export function patternKey(note: number, index: number): string {
  const param = index === 0 ? "original_note" : `step_${String(index).padStart(2, "0")}`;
  return `pattern${note}.${param}`;
}

export const keyOfEdit = (edit: Edit) => patternKey(edit.note, edit.index);

/** The grid of the values the panel knows, or null before the patterns have been read. */
export function gridOf(get: Getter): Grid | null {
  if (get(patternKey(1, 0)) === undefined) return null;
  const rows = Array.from({ length: ROWS }, (_, row) => ({
    note: get(patternKey(row + 1, 0)) ?? OFF,
    cells: Array.from({ length: STEPS }, (_, step) => get(patternKey(row + 1, step + 1)) ?? REST),
  }));
  return { rows, endStep: get("arpeggioCommon.end_step") ?? STEPS };
}

/** A MIDI note's name, where 60 is C4, or OFF. */
export function noteName(note: number): string {
  if (note === OFF) return "OFF";
  const names = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
  return `${names[note % 12]}${Math.floor(note / 12) - 1}`;
}

const inUse = (row: Row) => row.note !== OFF;

/** The notes row `row`'s Original Note may have, between the rows in use below and above it; null if there is no room. */
export function room(grid: Grid, row: number): [number, number] | null {
  const below = grid.rows.slice(0, row).reverse().find(inUse);
  const above = grid.rows.slice(row + 1).find(inUse);
  const low = below ? below.note + 1 : 0;
  const high = above ? above.note - 1 : TOP_NOTE;
  return low <= high ? [low, high] : null;
}

/** The note an OFF row gets when a cell in it is turned on: a semitone above the row in use below it, or C4. */
export function firstNote(grid: Grid, row: number): number | null {
  const range = room(grid, row);
  if (!range) return null;
  const below = grid.rows.slice(0, row).reverse().find(inUse);
  const wanted = below ? below.note + 1 : FIRST_NOTE;
  return Math.min(Math.max(wanted, range[0]), range[1]);
}

/** The Original Notes a row's list offers: OFF, the notes within its room, and its own note even if the synth sent one out of order. */
export function noteChoices(grid: Grid, row: number): number[] {
  const range = room(grid, row);
  const notes = range ? Array.from({ length: range[1] - range[0] + 1 }, (_, index) => range[0] + index) : [];
  const own = grid.rows[row].note;
  if (own !== OFF && !notes.includes(own)) notes.push(own);
  return [OFF, ...notes.sort((a, b) => a - b)];
}

/** Whether a cell may become a Tie: it follows an On or a Tie in its row. Step 1 may not. */
export function mayTie(grid: Grid, { row, step }: Place): boolean {
  return step > 0 && kindOf(grid.rows[row].cells[step - 1]) !== "rest";
}

/** A click: Rest becomes On at 100, giving an OFF row its note first; On or Tie becomes Rest. */
export function click(grid: Grid, { row, step }: Place): Edit[] {
  const note = row + 1;
  if (kindOf(grid.rows[row].cells[step]) !== "rest") return [{ note, index: step + 1, value: REST }];
  const edits: Edit[] = [];
  if (!inUse(grid.rows[row])) {
    const first = firstNote(grid, row);
    if (first === null) return [];
    edits.push({ note, index: 0, value: first });
  }
  edits.push({ note, index: step + 1, value: CLICK_VELOCITY });
  return edits;
}

/** A Shift-click: a Tie becomes Rest, and a cell that may be a Tie becomes one. */
export function shiftClick(grid: Grid, place: Place): Edit[] {
  const edit = (value: number) => [{ note: place.row + 1, index: place.step + 1, value }];
  if (kindOf(grid.rows[place.row].cells[place.step]) === "tie") return edit(REST);
  return mayTie(grid, place) ? edit(TIE) : [];
}

/** An On cell's new velocity, 1–127; nothing for a Rest or a Tie. */
export function velocity(grid: Grid, { row, step }: Place, wanted: number): Edit[] {
  const raw = grid.rows[row].cells[step];
  if (kindOf(raw) !== "on") return [];
  const value = Math.min(Math.max(Math.round(wanted), 1), 127);
  return value === raw ? [] : [{ note: row + 1, index: step + 1, value }];
}

/** The velocity after dragging `dy` pixels from `start`: up is louder. */
export function dragged(start: number, dy: number): number {
  return Math.min(Math.max(start - Math.round(dy / PIXELS_PER_VELOCITY), 1), 127);
}

/** Where the focus goes for a key, or null for a key that does not move it. Note 16 is the top row. */
export function moved({ row, step }: Place, key: string): Place | null {
  const within = (value: number, count: number) => Math.min(Math.max(value, 0), count - 1);
  switch (key) {
    case "ArrowUp":
      return { row: within(row + 1, ROWS), step };
    case "ArrowDown":
      return { row: within(row - 1, ROWS), step };
    case "ArrowLeft":
      return { row, step: within(step - 1, STEPS) };
    case "ArrowRight":
      return { row, step: within(step + 1, STEPS) };
    case "Home":
      return { row, step: 0 };
    case "End":
      return { row, step: STEPS - 1 };
    default:
      return null;
  }
}

/** What a key does to the focused cell, or null for a key that edits nothing. */
export function keyEdits(grid: Grid, place: Place, key: string): Edit[] | null {
  const raw = grid.rows[place.row].cells[place.step];
  const by = (change: number) => velocity(grid, place, raw + change);
  switch (key) {
    case " ":
    case "Enter":
      return click(grid, place);
    case "t":
    case "T":
      return shiftClick(grid, place);
    case "PageUp":
      return by(10);
    case "PageDown":
      return by(-10);
    case "+":
    case "=":
      return by(1);
    case "-":
      return by(-1);
    default:
      return null;
  }
}

/** A cell's accessible name, such as "Note 3, step 5, On, velocity 100". */
export function cellName(grid: Grid, { row, step }: Place): string {
  const raw = grid.rows[row].cells[step];
  const state = { rest: "Rest", tie: "Tie", on: `On, velocity ${raw}` }[kindOf(raw)];
  const played = step < grid.endStep ? "" : ", after End Step";
  return `Note ${row + 1}, step ${step + 1}, ${state}${played}`;
}

/** The grid with edits applied, as the window shows them before the backend answers. */
export function applied(grid: Grid, edits: Edit[]): Grid {
  const rows = grid.rows.map((row) => ({ note: row.note, cells: [...row.cells] }));
  for (const { note, index, value } of edits) {
    if (index === 0) rows[note - 1].note = value;
    else rows[note - 1].cells[index - 1] = value;
  }
  return { rows, endStep: grid.endStep };
}

/** A queued edit and the gesture it belongs to. */
export interface Queued {
  edit: Edit;
  gesture: number;
}

/** The queue with one more edit: an edit of the same value already waiting is replaced, so a drag sends only its newest velocity. */
export function enqueue(queue: Queued[], next: Queued): Queued[] {
  const same = (item: Queued) => item.edit.note === next.edit.note && item.edit.index === next.edit.index;
  return queue.some(same) ? queue.map((item) => (same(item) ? next : item)) : [...queue, next];
}

export type StartPattern = "upAndDown" | "chordStabs" | "octaveBass" | "empty";

/** A tool of the window, as the backend names it. */
export type Tool =
  | { kind: "clear" }
  | { kind: "shiftLeft" }
  | { kind: "shiftRight" }
  | { kind: "start"; pattern: StartPattern }
  | { kind: "random"; density: number; pitches: number };

/** The starting patterns, in the order of their list. */
export const START_PATTERNS: { value: StartPattern; label: string }[] = [
  { value: "upAndDown", label: "Up and down" },
  { value: "chordStabs", label: "Chord stabs" },
  { value: "octaveBass", label: "Octave bass" },
  { value: "empty", label: "Empty" },
];

export const startTool = (pattern: StartPattern): Tool => ({ kind: "start", pattern });

/** A random pattern: density 10–100 %, pitches 1–16. */
export function randomTool(density: number, pitches: number): Tool {
  const within = (value: number, low: number, high: number) => Math.min(Math.max(Math.round(value), low), high);
  return { kind: "random", density: within(density, 10, 100), pitches: within(pitches, 1, ROWS) };
}

export const stepsText = (history: HistoryView) => `${history.undo} ${history.undo === 1 ? "step" : "steps"} to undo`;

export const patternSet = (edit: Edit, gesture: number) =>
  invoke<HistoryView>("pattern_set", { ...edit, gesture });
/** A tool: it writes the changed rows as one step, and reads the patch back. */
export const patternTool = (tool: Tool) => invoke<HistoryView>("pattern_tool", { tool });
export const patternUndo = () => invoke<HistoryView>("pattern_undo");
export const patternRedo = () => invoke<HistoryView>("pattern_redo");
export const patternHistory = () => invoke<HistoryView>("pattern_history");
