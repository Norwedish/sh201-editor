// The PATTERN window's logic (V2, spec/SPEC-arp-seq-editor.md): the patch's
// 16 arpeggio pattern rows shown as a piano roll, what a click, a
// Shift-click, a drag and the keys do to a cell, and the backend's commands.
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
/** The piano's keys: every MIDI note. */
export const PITCHES = 128;
/** How many pixels of a drag make one step of velocity. */
const PIXELS_PER_VELOCITY = 2;
/** The most edits sent one by one, each a DT1; more go as whole rows, in one step. */
const MAX_LIVE = 2;

/** One of the synth's 16 rows: its Original Note (0–127, or OFF) and its 32 raw steps. */
export interface Row {
  note: number;
  cells: number[];
}

/** The patch's arpeggio style: Note 1 first, and End Step (1–32). */
export interface Grid {
  rows: Row[];
  endStep: number;
}

/** A cell of the piano roll: a MIDI note, and step 0 for Step 1. */
export interface Place {
  pitch: number;
  step: number;
}

/** One value to set: pattern `note` (1–16), `index` 0 for its Original Note or 1–32 for a step. */
export interface Edit {
  note: number;
  index: number;
  value: number;
}

/** What a gesture changes; "full" when it would need a 17th pitch. */
export type Edits = Edit[] | "full";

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

/** The notes of an octave, from C. */
export const NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/** A MIDI note's name, where 60 is C4. */
export const noteName = (pitch: number) => `${NAMES[pitch % 12]}${Math.floor(pitch / 12) - 1}`;

export const isBlack = (pitch: number) => NAMES[pitch % 12].endsWith("#");

const plays = (row: Row) => row.note !== OFF && row.cells.some((raw) => raw !== REST);

/**
 * The piano roll: the 32 steps of each pitch that plays, by MIDI note. Rows that are OFF or have only Rests are left
 * out, and rows with the same pitch are one.
 */
export function rollOf(grid: Grid): Map<number, number[]> {
  const roll = new Map<number, number[]>();
  for (const row of grid.rows.filter(plays)) {
    const known = roll.get(row.note);
    roll.set(row.note, known ? known.map((raw, step) => (raw === REST ? row.cells[step] : raw)) : row.cells);
  }
  return roll;
}

/** A cell's raw value. */
export const rawAt = (grid: Grid, { pitch, step }: Place) => rollOf(grid).get(pitch)?.[step] ?? REST;

/** The edits that turn the grid's rows into `rows`. */
function differences(grid: Grid, rows: Row[]): Edit[] {
  return rows.flatMap((row, index) => {
    const values = [row.note, ...row.cells];
    const old = [grid.rows[index].note, ...grid.rows[index].cells];
    return values.flatMap((value, at) => (value === old[at] ? [] : [{ note: index + 1, index: at, value }]));
  });
}

/**
 * Sets one cell. A pitch that keeps playing changes only that cell. When a pitch comes or goes, the rows are laid out
 * again: one row per pitch that plays, the lowest first, and the rest OFF, as in the patch read from the SH-201 on
 * 2026-12-21.
 */
function setCell(grid: Grid, { pitch, step }: Place, value: number): Edits {
  const own = grid.rows.filter((row) => plays(row) && row.note === pitch);
  if (own.length === 1) {
    const edit = { note: grid.rows.indexOf(own[0]) + 1, index: step + 1, value };
    if (plays(applied(grid, [edit]).rows[edit.note - 1])) return [edit];
  }
  const roll = rollOf(grid);
  const cells = [...(roll.get(pitch) ?? Array<number>(STEPS).fill(REST))];
  cells[step] = value;
  roll.set(pitch, cells);
  const rows = [...roll]
    .map(([note, cells]) => ({ note, cells }))
    .filter(plays)
    .sort((a, b) => a.note - b.note);
  if (rows.length > ROWS) return "full";
  while (rows.length < ROWS) rows.push({ note: OFF, cells: Array<number>(STEPS).fill(REST) });
  return differences(grid, rows);
}

/** Whether edits go as whole rows, in one step, rather than one by one. */
export const sendsAsBlocks = (edits: Edit[]) => edits.length > MAX_LIVE;

/** Whether a cell may become a Tie: it follows an On or a Tie of its pitch. Step 1 may not. */
export function mayTie(grid: Grid, { pitch, step }: Place): boolean {
  return step > 0 && rawAt(grid, { pitch, step: step - 1 }) !== REST;
}

/** A click: Rest becomes On at 100, and On or Tie becomes Rest. */
export function click(grid: Grid, place: Place): Edits {
  return setCell(grid, place, rawAt(grid, place) === REST ? CLICK_VELOCITY : REST);
}

/** A Shift-click: a Tie becomes Rest, and a cell that may be a Tie becomes one. */
export function shiftClick(grid: Grid, place: Place): Edits {
  if (rawAt(grid, place) === TIE) return setCell(grid, place, REST);
  return mayTie(grid, place) ? setCell(grid, place, TIE) : [];
}

/** An On cell's new velocity, 1–127; nothing for a Rest or a Tie. */
export function velocity(grid: Grid, place: Place, wanted: number): Edits {
  const raw = rawAt(grid, place);
  if (kindOf(raw) !== "on") return [];
  const value = Math.min(Math.max(Math.round(wanted), 1), 127);
  return value === raw ? [] : setCell(grid, place, value);
}

/** The velocity after dragging `dy` pixels from `start`: up is louder. */
export function dragged(start: number, dy: number): number {
  return Math.min(Math.max(start - Math.round(dy / PIXELS_PER_VELOCITY), 1), 127);
}

/** Where the focus goes for a key, or null for a key that does not move it. High notes are at the top. */
export function moved({ pitch, step }: Place, key: string): Place | null {
  const within = (value: number, count: number) => Math.min(Math.max(value, 0), count - 1);
  switch (key) {
    case "ArrowUp":
      return { pitch: within(pitch + 1, PITCHES), step };
    case "ArrowDown":
      return { pitch: within(pitch - 1, PITCHES), step };
    case "ArrowLeft":
      return { pitch, step: within(step - 1, STEPS) };
    case "ArrowRight":
      return { pitch, step: within(step + 1, STEPS) };
    case "Home":
      return { pitch, step: 0 };
    case "End":
      return { pitch, step: STEPS - 1 };
    default:
      return null;
  }
}

/** What a key does to the focused cell, or null for a key that edits nothing. */
export function keyEdits(grid: Grid, place: Place, key: string): Edits | null {
  const by = (change: number) => velocity(grid, place, rawAt(grid, place) + change);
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

/** A cell's accessible name, such as "E3, step 5, On, velocity 100". */
export function cellName({ pitch, step }: Place, raw: number, endStep: number): string {
  const state = { rest: "Rest", tie: "Tie", on: `On, velocity ${raw}` }[kindOf(raw)];
  return `${noteName(pitch)}, step ${step + 1}, ${state}${step < endStep ? "" : ", after End Step"}`;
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

/** Edits waiting to go out, and the gesture they belong to. */
export interface Task {
  edits: Edit[];
  gesture: number;
}

/**
 * The queue with one more task. A drag that goes on replaces its last velocity, so only the newest goes out. All else
 * keeps its order: a row may hold another pitch after the task before it.
 */
export function enqueue(queue: Task[], next: Task): Task[] {
  const last = queue.at(-1);
  const goesOn =
    last?.gesture === next.gesture &&
    last.edits.length === 1 &&
    next.edits.length === 1 &&
    keyOfEdit(last.edits[0]) === keyOfEdit(next.edits[0]);
  return [...(goesOn ? queue.slice(0, -1) : queue), next];
}

export type StartPattern = "upAndDown" | "chordStabs" | "octaveBass" | "empty";

export type Scale = "major" | "minor" | "majorPentatonic" | "minorPentatonic" | "chromatic";

/** What a random pattern is made of. */
export interface Recipe {
  /** The share of cells On, 10–100 %. */
  density: number;
  /** How many pitches take part, 1–16. */
  pitches: number;
  scale: Scale;
  /** In semitones above C, 0–11. */
  root: number;
  /** 1–4. */
  octaves: number;
  /** Whether the pitches that play now stay. */
  keep: boolean;
}

/** A tool of the window, as the backend names it. */
export type Tool =
  | { kind: "clear" }
  | { kind: "shiftLeft" }
  | { kind: "shiftRight" }
  | { kind: "start"; pattern: StartPattern }
  | ({ kind: "random" } & Recipe)
  /** Cell edits that lay out the rows again. */
  | { kind: "edits"; edits: Edit[] };

/** The starting patterns, in the order of their list. */
export const START_PATTERNS: { value: StartPattern; label: string }[] = [
  { value: "upAndDown", label: "Up and down" },
  { value: "chordStabs", label: "Chord stabs" },
  { value: "octaveBass", label: "Octave bass" },
  { value: "empty", label: "Empty" },
];

export const startTool = (pattern: StartPattern): Tool => ({ kind: "start", pattern });

/** The random pattern's scales, in the order of their list. */
export const SCALES: { value: Scale; label: string }[] = [
  { value: "minorPentatonic", label: "minor pentatonic" },
  { value: "majorPentatonic", label: "major pentatonic" },
  { value: "minor", label: "minor" },
  { value: "major", label: "major" },
  { value: "chromatic", label: "chromatic" },
];

/** A random pattern, with its numbers kept within their ranges. */
export function randomTool(recipe: Recipe): Tool {
  // An emptied number field gives null.
  const within = (value: number | null, low: number, high: number) =>
    Math.min(Math.max(Math.round(value ?? low), low), high);
  return {
    kind: "random",
    ...recipe,
    density: within(recipe.density, 10, 100),
    pitches: within(recipe.pitches, 1, ROWS),
    octaves: within(recipe.octaves, 1, 4),
  };
}

export const stepsText = (history: HistoryView) => `${history.undo} ${history.undo === 1 ? "step" : "steps"} to undo`;

export const patternSet = (edit: Edit, gesture: number) =>
  invoke<HistoryView>("pattern_set", { ...edit, gesture });
/** A tool: it writes the changed rows as one step, and reads the patch back. */
export const patternTool = (tool: Tool) => invoke<HistoryView>("pattern_tool", { tool });
export const patternUndo = () => invoke<HistoryView>("pattern_undo");
export const patternRedo = () => invoke<HistoryView>("pattern_redo");
export const patternHistory = () => invoke<HistoryView>("pattern_history");
