// The panel's layout as data (docs/design/panel.md): areas of rows of
// sections, holding the controls of the parameters by key.

/** A value by the parameter's key ("upper.filter_cutoff"), if it is known. */
export type Getter = (key: string) => number | undefined;
export type Setter = (key: string, value: number) => void;
/** True when the control has no effect in the current settings: it is dimmed. */
export type Dim = (get: Getter) => boolean;

interface Common {
  /** The parameter's block and id, as `keyOf` joins them. */
  key: string;
  /** What the panel prints above the control, if anything. */
  label?: string;
  /** A parameter that the synth reaches only through button combinations, or not at all. */
  small?: boolean;
  dim?: Dim;
  /** More about the control, shown on hover. */
  tip?: string;
}

export type Control =
  | (Common & { kind: "knob"; ends?: [string, string] })
  | (Common & { kind: "slider" })
  /** On and off. A press button lights a stripe; a lit one its whole face. */
  | (Common & { kind: "toggle"; press?: boolean })
  /** White dots in a black capsule, with a button that steps to the next option. */
  | (Common & { kind: "choice"; order?: number[]; rows?: number; step?: "lit" | "press" | "none" })
  /** One press button per option, such as LOWER and UPPER. */
  | (Common & { kind: "keys"; order?: number[] })
  /** The rotary selector of WAVE and SHAPE. */
  | (Common & { kind: "selector"; marks: "wave" | "shape"; name: string })
  | (Common & { kind: "stepper"; press?: boolean })
  | (Common & { kind: "dropdown" });

/** A button that does something once, such as -OCT. */
export interface Action {
  kind: "action";
  label: string;
  tip?: string;
  run: (get: Getter, set: Setter) => void;
  /** Shown but not usable yet, such as the pattern editor of V2. */
  disabled?: boolean;
}

/** One choice per row, for several parameters with the same options: the controllers' destinations. */
export interface Matrix {
  kind: "matrix";
  label: string;
  rows: { key: string; label: string }[];
}

/** The patch's name, the current patch with GROUP, BANK and NUMBER, and WRITE. */
export interface PatchBar {
  kind: "patchBar";
}

export interface Group {
  kind: "group";
  title?: string;
  items: Item[];
}

export interface Column {
  kind: "col";
  items: Item[];
}

export interface Line {
  kind: "row";
  items: Item[];
}

export type Item = Control | Action | Matrix | PatchBar | Group | Column | Line;

export type Look = "white" | "dark" | "black" | "maroon";

export interface Section {
  title: string;
  look: Look;
  items: Item[];
  /** Items one under the other instead of side by side. */
  stack?: boolean;
  /** A part below it in another look, such as FILTER ENV under FILTER. */
  under?: Section;
}

export interface Row {
  sections: Section[];
  /** The panel's signal-flow arrows between the sections. */
  arrows?: boolean;
}

export interface Area {
  id: string;
  title: string;
  sub?: string;
  /** A red light before the title, as for the tones. */
  lamp?: boolean;
  rows: Row[];
}

type Leaf = Control | Action | Matrix | PatchBar;

function* walk(items: Item[]): Generator<Leaf> {
  for (const item of items) {
    if (item.kind === "group" || item.kind === "col" || item.kind === "row") yield* walk(item.items);
    else yield item;
  }
}

function* parts(area: Area): Generator<Section> {
  for (const row of area.rows) {
    for (const section of row.sections) {
      yield section;
      if (section.under) yield section.under;
    }
  }
}

function leaves(area: Area): Leaf[] {
  return [...parts(area)].flatMap((section) => [...walk(section.items)]);
}

/** Every control of an area, in order. A matrix's rows are not among them. */
export function controls(area: Area): Control[] {
  return leaves(area).filter(
    (item): item is Control => item.kind !== "action" && item.kind !== "matrix" && item.kind !== "patchBar",
  );
}

/** Every one-off button of an area. */
export function actions(area: Area): Action[] {
  return leaves(area).filter((item): item is Action => item.kind === "action");
}

/** The keys of every parameter an area controls, in order, a matrix's rows included. */
export function controlKeys(area: Area): string[] {
  return leaves(area).flatMap((item) => {
    if (item.kind === "action" || item.kind === "patchBar") return [];
    if (item.kind === "matrix") return item.rows.map((row) => row.key);
    return [item.key];
  });
}

// Builders, so that a layout reads like the panel.
type Options<K extends Control["kind"]> = Omit<Extract<Control, { kind: K }>, "kind" | "key" | "label">;

export const knob = (key: string, label?: string, options: Options<"knob"> = {}): Control => ({ kind: "knob", key, label, ...options });
export const slider = (key: string, label?: string, options: Options<"slider"> = {}): Control => ({ kind: "slider", key, label, ...options });
export const toggle = (key: string, label?: string, options: Options<"toggle"> = {}): Control => ({ kind: "toggle", key, label, ...options });
export const choice = (key: string, label?: string, options: Options<"choice"> = {}): Control => ({ kind: "choice", key, label, ...options });
export const keys = (key: string, label?: string, options: Options<"keys"> = {}): Control => ({ kind: "keys", key, label, ...options });
export const stepper = (key: string, label?: string, options: Options<"stepper"> = {}): Control => ({ kind: "stepper", key, label, ...options });
export const dropdown = (key: string, label?: string, options: Options<"dropdown"> = {}): Control => ({ kind: "dropdown", key, label, ...options });
export const selector = (key: string, marks: "wave" | "shape", name: string): Control => ({ kind: "selector", key, marks, name });
export const action = (label: string, run: Action["run"], tip?: string, disabled = false): Action => ({ kind: "action", label, run, tip, disabled });
export const matrix = (label: string, ...rows: [key: string, label: string][]): Matrix => ({
  kind: "matrix",
  label,
  rows: rows.map(([key, rowLabel]) => ({ key, label: rowLabel })),
});
export const patchBar = (): PatchBar => ({ kind: "patchBar" });
export const group = (title: string | undefined, ...items: Item[]): Group => ({ kind: "group", title, items });
export const col = (...items: Item[]): Column => ({ kind: "col", items });
export const row = (...items: Item[]): Line => ({ kind: "row", items });
export const section = (title: string, look: Look, items: Item[], options: Partial<Pick<Section, "stack" | "under">> = {}): Section => ({ title, look, items, ...options });
