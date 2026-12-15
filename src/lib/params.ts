// The parameters of the temporary patch: the backend's commands and events,
// and the knobs of the live-editing slice (Task 20).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Block = "common" | "upper" | "lower" | "delay" | "reverb" | "arpeggioCommon";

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

export type PatchUpdate =
  | { kind: "loaded"; values: ParamValue[] }
  | { kind: "unreadable" }
  | { kind: "changed"; values: ParamValue[] };

/**
 * The five knobs of the live-editing slice. The first four are panel knobs
 * with a CC number; the synth reports AMP Overdrive Drive with a DT1 instead.
 */
export const KNOBS: ParamKey[] = [
  { block: "upper", param: "filter_cutoff" },
  { block: "upper", param: "filter_resonance" },
  { block: "upper", param: "filter_env_depth" },
  { block: "upper", param: "amp_level" },
  { block: "upper", param: "amp_overdrive_drive" },
];

export const setParam = (key: ParamKey, value: number) =>
  invoke<void>("set_param", { block: key.block, param: key.param, value });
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

/** The values after an update. The map it is given stays as it is. */
export function applyUpdate(values: Map<string, number>, update: PatchUpdate): Map<string, number> {
  switch (update.kind) {
    case "loaded":
      return new Map(update.values.map((value) => [keyOf(value), value.value]));
    case "unreadable":
      return new Map();
    case "changed": {
      const next = new Map(values);
      for (const value of update.values) next.set(keyOf(value), value.value);
      return next;
    }
  }
}
