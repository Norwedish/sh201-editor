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

export type Item = Control | Action | Group | Column | Line;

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

function* walk(items: Item[]): Generator<Control | Action> {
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

/** Every control of an area, in order. */
export function controls(area: Area): Control[] {
  return [...parts(area)].flatMap((section) =>
    [...walk(section.items)].filter((item): item is Control => item.kind !== "action"),
  );
}

/** Every one-off button of an area. */
export function actions(area: Area): Action[] {
  return [...parts(area)].flatMap((section) =>
    [...walk(section.items)].filter((item): item is Action => item.kind === "action"),
  );
}

/** The keys of every control of an area, in order. */
export function controlKeys(area: Area): string[] {
  return controls(area).map((control) => control.key);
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
export const action = (label: string, run: Action["run"], tip?: string): Action => ({ kind: "action", label, run, tip });
export const group = (title: string | undefined, ...items: Item[]): Group => ({ kind: "group", title, items });
export const col = (...items: Item[]): Column => ({ kind: "col", items });
export const row = (...items: Item[]): Line => ({ kind: "row", items });
export const section = (title: string, look: Look, items: Item[], options: Partial<Pick<Section, "stack" | "under">> = {}): Section => ({ title, look, items, ...options });
