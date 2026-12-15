<script lang="ts">
  import { onMount } from "svelte";
  import Defs from "./controls/Defs.svelte";
  import { clamp } from "./controls/drag";
  import Area from "./sections/Area.svelte";
  import { fitToWindow } from "./sections/fit";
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
    patchValues,
    setParam,
    splitKey,
    type Block,
    type ParamInfo,
  } from "./params";

  /** The areas of the approved design that are built so far (Tasks 21, 22 and 22a). */
  const AREAS = [patchArea(), settingsArea(), toneArea("upper"), toneArea("lower"), systemArea()];
  /** The blocks whose parameters those areas show. */
  const BLOCKS: Block[] = ["common", "delay", "reverb", "arpeggioCommon", "audioFilter", "upper", "lower", "system"];

  // Raw state: all of them are only ever replaced as a whole.
  let infos: Map<string, ParamInfo> = $state.raw(new Map());
  let values: Map<string, number> = $state.raw(new Map());
  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  let unreadable = $state(false);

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
    setParam(splitKey(key), value).catch(() => {
      // Refused, for example while the connection changes. The next update
      // of the patch corrects the control.
    });
  }

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
    // A new connection reads the patch again; until then nothing is known.
    if (latest.status.state === "connecting") values = new Map();
  }

  onMount(() => {
    Promise.all(BLOCKS.map(blockInfo)).then((tables) => {
      infos = new Map(tables.flat().map((info) => [keyOf(info), info]));
    });
    const stopStatus = onStatus(status);
    connectionStatus().then(status);
    const stopPatch = onPatchUpdate((update) => {
      values = applyUpdate(values, update);
      unreadable = update.kind === "unreadable";
    });
    patchValues().then((known) => {
      if (known.length > 0) values = applyUpdate(values, { kind: "loaded", values: known });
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
  use:fitToWindow={{ contents: infos, setting: zoom.setting, onzoom: (applied) => (zoom.applied = applied) }}
>
  {#each AREAS as area (area.id)}
    <Area {area} {infos} {get} {set} {ready} />
  {/each}
</div>

<style>
  .hint {
    margin: 0 0 12px;
    color: #c9cbce;
  }
</style>
