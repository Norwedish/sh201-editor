<script lang="ts">
  import { onMount } from "svelte";
  import Defs from "./controls/Defs.svelte";
  import { clamp } from "./controls/drag";
  import Area from "./sections/Area.svelte";
  import AudioArea from "./sections/AudioArea.svelte";
  import { fitToWindow } from "./sections/fit";
  import { audio } from "./audioState.svelte";
  import { zoom } from "./zoomState.svelte";
  import "./sections/panel.css";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import { patchArea } from "./layout/patch";
  import { settingsArea } from "./layout/settings";
  import { systemArea } from "./layout/system";
  import { toneArea } from "./layout/tone";
  import {
    applyUpdate,
    blockInfo,
    keyOf,
    onPatchUpdate,
    patchInfo,
    patchValues,
    setParam,
    splitKey,
    type Block,
    type ParamInfo,
    type PatchUpdate,
  } from "./params";
  import { isPatchKey } from "./patchBar";
  import { patchState, resetPatchState } from "./patchState.svelte";
  import Pattern from "./Pattern.svelte";
  import { patternWindow } from "./patternWindow.svelte";

  /** The areas of the approved design that are built so far (Tasks 21, 22 and 22a). */
  const AREAS = [patchArea(), settingsArea(), toneArea("upper"), toneArea("lower"), systemArea()];
  /** The blocks whose parameters those areas show. */
  const BLOCKS: Block[] = ["common", "delay", "reverb", "arpeggioCommon", "audioFilter", "upper", "lower", "system"];

  // Raw state: all of them are only ever replaced as a whole.
  let infos: Map<string, ParamInfo> = $state.raw(new Map());
  let values: Map<string, number> = $state.raw(new Map());
  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  let unreadable = $state(false);

  const hasAudio = $derived(audio.update.support !== "absent");
  /** Another one whenever the panel gets other controls, so that it is fitted again. */
  const contents = $derived({ infos, hasAudio });

  const connected = $derived(latest.status.state === "connected");
  /** The controls work once the temporary patch has been read. */
  const ready = $derived(connected && values.size > 0);

  const get = (key: string) => values.get(key);

  function set(key: string, wanted: number) {
    const info = infos.get(key);
    // A button such as -OCT may ask for more than the range allows.
    const value = info ? clamp(wanted, info.min, info.max) : wanted;
    if (values.get(key) === value) return;
    values = new Map(values).set(key, value);
    if (isPatchKey(key)) patchState.edited = true;
    setParam(splitKey(key), value).catch(() => {
      // Refused, for example while the connection changes. The next update
      // of the patch corrects the control.
    });
  }

  /** Values another window has sent itself, such as the PATTERN window's cells. */
  function show(sent: [string, number][]) {
    const next = new Map(values);
    for (const [key, value] of sent) next.set(key, value);
    values = next;
    if (sent.some(([key]) => isPatchKey(key))) patchState.edited = true;
  }

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
    // A new connection reads the patch again; until then nothing is known.
    if (latest.status.state === "connecting") {
      values = new Map();
      resetPatchState();
    }
  }

  /** What an update of the patch means for the patch bar. */
  function follow(update: PatchUpdate) {
    switch (update.kind) {
      case "loaded":
        patchState.edited = false;
        break;
      case "info":
        patchState.name = update.name;
        patchState.current = update.current;
        break;
      case "changed":
        if (update.values.some((value) => isPatchKey(keyOf(value)))) patchState.edited = true;
        break;
      case "unreadable":
        resetPatchState();
        break;
      case "stepped":
        // A randomizer's step is a change, as a knob turned is.
        patchState.edited = true;
        break;
    }
  }

  onMount(() => {
    Promise.all(BLOCKS.map(blockInfo)).then((tables) => {
      infos = new Map(tables.flat().map((info) => [keyOf(info), info]));
    });
    const stopStatus = onStatus(status);
    connectionStatus().then(status);
    const stopPatch = onPatchUpdate((update) => {
      values = applyUpdate(values, update);
      if (update.kind !== "info") unreadable = update.kind === "unreadable";
      follow(update);
    });
    patchValues().then((known) => {
      if (known.length > 0) values = applyUpdate(values, { kind: "loaded", values: known });
    });
    patchInfo().then((info) => {
      if (info) follow({ kind: "info", ...info });
    });
    return () => {
      stopStatus.then((stop) => stop());
      stopPatch.then((stop) => stop());
    };
  });
</script>

<Defs />
{#if !connected}
  <p class="hint">Connect to the SH-201 to edit its current patch.</p>
{:else if unreadable}
  <p class="hint">The current patch could not be read from the SH-201.</p>
{/if}
<div
  class="panel"
  use:fitToWindow={{ contents, setting: zoom.setting, onzoom: (applied) => (zoom.applied = applied) }}
>
  {#each AREAS as area (area.id)}
    <Area {area} {infos} {get} {set} {ready} />
    {#if area.id === "patch" && hasAudio}<AudioArea />{/if}
  {/each}
</div>
<Pattern open={patternWindow.open} onclose={() => (patternWindow.open = false)} {get} {set} {show} {ready} />

<style>
  .hint {
    margin: 0 0 12px;
    color: #c9cbce;
  }
</style>
