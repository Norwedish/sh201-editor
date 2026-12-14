<script lang="ts">
  import { onMount } from "svelte";
  import Knob from "./Knob.svelte";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import {
    KNOBS,
    applyUpdate,
    keyOf,
    onPatchUpdate,
    paramInfo,
    patchValues,
    setParam,
    type ParamInfo,
  } from "./params";

  // Raw state: all three are only ever replaced as a whole.
  let infos: ParamInfo[] = $state.raw([]);
  let values: Map<string, number> = $state.raw(new Map());
  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  let unreadable = $state(false);

  const connected = $derived(latest.status.state === "connected");
  /** The knobs work once the temporary patch has been read. */
  const ready = $derived(connected && values.size > 0);

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
    // A new connection reads the patch again; until then nothing is known.
    if (latest.status.state === "connecting") values = new Map();
  }

  function change(info: ParamInfo, value: number) {
    values = new Map(values).set(keyOf(info), value);
    setParam(info, value).catch(() => {
      // Refused, for example while the connection changes. The next update
      // of the patch corrects the knob.
    });
  }

  onMount(() => {
    paramInfo(KNOBS).then((result) => (infos = result));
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

<section class="panel" aria-labelledby="panel-title">
  <h2 id="panel-title">Upper tone</h2>
  {#if !connected}
    <p class="hint">Connect to the SH-201 to edit its current patch.</p>
  {:else if unreadable}
    <p class="hint">The current patch could not be read from the SH-201.</p>
  {/if}
  <div class="knobs">
    {#each infos as info (keyOf(info))}
      {@const value = values.get(keyOf(info)) ?? info.min}
      <Knob
        label={info.name}
        {value}
        min={info.min}
        max={info.max}
        valueText={info.labels[value - info.min] ?? String(value)}
        disabled={!ready}
        onchange={(next) => change(info, next)}
      />
    {/each}
  </div>
</section>

<style>
  .panel {
    margin-top: 1.5rem;
    max-width: 52rem;
  }

  h2 {
    font-size: 1rem;
    margin: 0 0 0.5rem;
  }

  .hint {
    color: #a8adb4;
    margin: 0 0 0.75rem;
  }

  .knobs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    padding: 0.75rem;
    background: #26292d;
    border-radius: 6px;
  }
</style>
