// The patch bar's state, which the panel keeps up to date: the temporary
// patch's name, the patch the synth has chosen, and whether the temporary
// patch was edited since it was read or written.

import type { PatchChoice } from "./params";

export const patchState = $state<{ name: string; current: PatchChoice | null; edited: boolean }>({
  name: "",
  current: null,
  edited: false,
});

/** Forgets everything, as a new connection does. */
export function resetPatchState() {
  patchState.name = "";
  patchState.current = null;
  patchState.edited = false;
}
