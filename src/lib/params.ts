// The parameters of the temporary patch and of the audio filter: the
// backend's commands and events.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * A block of the temporary patch, the audio filter of EXT IN, which is not part of the patch, or System Common.
 * The 16 arpeggio pattern rows are `pattern1` to `pattern16`.
 */
export type Block =
  | "common"
  | "upper"
  | "lower"
  | "delay"
  | "reverb"
  | "arpeggioCommon"
  | `pattern${number}`
  | "audioFilter"
  | "system";

export interface ParamKey {
  block: Block;
  /** The parameter's id in its block's table, such as "filter_cutoff". */
  param: string;
}

export interface ParamValue extends ParamKey {
  value: number;
}

export interface ParamInfo extends ParamKey {
  name: string;
  min: number;
  max: number;
  /** How the panel shows each value from min to max. */
  labels: string[];
}

/** A patch the synth can choose: bank 0–3 for A–D, number 1–8. */
export interface PatchChoice {
  group: "preset" | "user";
  bank: number;
  number: number;
}

/** The temporary patch's name, and the patch the synth has chosen once System Common is read. */
export interface PatchInfo {
  name: string;
  current: PatchChoice | null;
}

export type PatchUpdate =
  | { kind: "loaded"; values: ParamValue[] }
  | ({ kind: "info" } & PatchInfo)
  | { kind: "unreadable" }
  | { kind: "changed"; values: ParamValue[] }
  /** The patch read back after a randomizer's step: every value. The patch stays edited. */
  | { kind: "stepped"; values: ParamValue[] };

export const setParam = (key: ParamKey, value: number) =>
  invoke<void>("set_param", { block: key.block, param: key.param, value });
export const setPatchName = (name: string) => invoke<void>("set_patch_name", { name });
export const choosePatch = (patch: PatchChoice) => invoke<void>("choose_patch", { patch });
/** Stores the temporary patch in a USER slot, and checks it; this takes a few seconds. */
export const writePatch = (bank: number, number: number) => invoke<void>("write_patch", { bank, number });
/** The name of the patch in a USER slot, read from the synth; null if it does not answer. */
export const userPatchName = (bank: number, number: number) =>
  invoke<string | null>("user_patch_name", { bank, number });
export const patchInfo = () => invoke<PatchInfo | null>("patch_info");
export const paramInfo = (params: ParamKey[]) => invoke<ParamInfo[]>("param_info", { params });
/** Every parameter of a block, in the order of its table. */
export const blockInfo = (block: Block) => invoke<ParamInfo[]>("block_info", { block });
export const patchValues = () => invoke<ParamValue[]>("patch_values");

/** Calls `handler` with every update of the temporary patch. */
export const onPatchUpdate = (handler: (update: PatchUpdate) => void): Promise<UnlistenFn> =>
  listen<PatchUpdate>("patch-update", (event) => handler(event.payload));

/** A parameter's key in a map of values. */
export function keyOf(param: ParamKey): string {
  return `${param.block}.${param.param}`;
}

/** The block and parameter of a key that `keyOf` made. */
export function splitKey(key: string): ParamKey {
  const dot = key.indexOf(".");
  return { block: key.slice(0, dot) as Block, param: key.slice(dot + 1) };
}

/** The values after an update. The map it is given stays as it is. */
export function applyUpdate(values: Map<string, number>, update: PatchUpdate): Map<string, number> {
  switch (update.kind) {
    case "loaded":
    case "stepped":
      return new Map(update.values.map((value) => [keyOf(value), value.value]));
    case "info":
      return values;
    case "unreadable":
      return new Map();
    case "changed": {
      const next = new Map(values);
      for (const value of update.values) next.set(keyOf(value), value.value);
      return next;
    }
  }
}
