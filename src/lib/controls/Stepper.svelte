<script lang="ts">
  import type { ParamInfo } from "../params";

  let {
    info,
    name,
    value,
    press = false,
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    /** DOWN and UP as the synth's larger buttons, as for the octave. */
    press?: boolean;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const text = $derived(info.labels[value - info.min] ?? String(value));
</script>

{#if press}
  <div class="keyed">
    <div class="key-column">
      Down
      <button
        type="button"
        class="btn press narrow"
        aria-label="{name} down"
        disabled={disabled || value <= info.min}
        onclick={() => onchange(value - 1)}
      ></button>
    </div>
    <output class="readout">{text}</output>
    <div class="key-column">
      Up
      <button
        type="button"
        class="btn press narrow"
        aria-label="{name} up"
        disabled={disabled || value >= info.max}
        onclick={() => onchange(value + 1)}
      ></button>
    </div>
  </div>
{:else}
  <div class="stepper">
    <button
      type="button"
      class="btn lit sign"
      aria-label="{name} down"
      disabled={disabled || value <= info.min}
      onclick={() => onchange(value - 1)}>&minus;</button
    >
    <output class="readout">{text}</output>
    <button
      type="button"
      class="btn lit sign"
      aria-label="{name} up"
      disabled={disabled || value >= info.max}
      onclick={() => onchange(value + 1)}>+</button
    >
  </div>
{/if}

<style>
  .keyed {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }

  .key-column {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    font: 800 12px/1 var(--label);
    text-transform: uppercase;
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .sign {
    width: 22px;
    font-size: 13px;
  }

  .readout {
    min-width: 34px;
  }
</style>
