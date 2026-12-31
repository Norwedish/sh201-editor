<script lang="ts">
  // The controls of the recording, for the AUDIO area and for the strip.
  import { elapsed } from "../audio";
  import { audio, record, showRecordings } from "../audioState.svelte";
  import Toggle from "../controls/Toggle.svelte";

  let { strip = false }: { strip?: boolean } = $props();

  const running = $derived(audio.update.recording?.running ?? false);
  const disabled = $derived(audio.update.support !== "ready");
  const time = $derived(elapsed(audio.update.recording?.seconds ?? 0));
</script>

{#if strip}
  <span class="name">Rec</span>
  <Toggle press on={running} name="Record" {disabled} onchange={record} />
  <output class="readout time" aria-label="Length of the recording">{time}</output>
  <button type="button" class="topbar-button" aria-label="Open the folder of recordings" onclick={showRecordings}>
    Folder
  </button>
{:else}
  <div class="ctl">
    <span class="label">Rec</span>
    <Toggle press on={running} name="Record" {disabled} onchange={record} />
  </div>
  <div class="ctl">
    <span class="label">Time</span>
    <output class="readout time large" aria-label="Length of the recording">{time}</output>
  </div>
  <div class="ctl">
    <span class="label">Recordings</span>
    <button type="button" class="topbar-button" aria-label="Open the folder of recordings" onclick={showRecordings}>
      Open folder
    </button>
  </div>
{/if}

<style>
  .name {
    font: 800 14px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .time {
    min-width: 52px;
    padding: 5px 6px;
    font-size: 13px;
  }

  .time.large {
    min-width: 70px;
    padding: 6px 8px;
    font-size: 16px;
  }
</style>
