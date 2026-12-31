<script lang="ts">
  import { METER_MARKS, MIN_DB, meterLights } from "../audio";

  let {
    name,
    levels,
    count = 22,
    scale = false,
  }: {
    /** The accessible name. */
    name: string;
    /** Left and right, in dB. */
    levels: [number, number];
    /** The lights of each row. */
    count?: number;
    /** Whether it prints its marks. */
    scale?: boolean;
  } = $props();

  const lights = $derived(Array.from({ length: count }, (_, index) => index));
  const rows = $derived(["L", "R"].map((side, index) => ({ side, on: meterLights(levels[index], count) })));
  const loudest = $derived(Math.round(Math.max(...levels)));
</script>

<div
  class="meter"
  role="meter"
  aria-label={name}
  aria-valuemin={MIN_DB}
  aria-valuemax={0}
  aria-valuenow={loudest}
  aria-valuetext="{loudest} dB"
>
  {#each rows as { side, on } (side)}
    <b>{side}</b>
    <span class="lights">
      {#each lights as light (light)}<i class:on={light < on}></i>{/each}
    </span>
  {/each}
  {#if scale}
    <span class="scale">{#each METER_MARKS as mark (mark)}<span>{mark}</span>{/each}</span>
  {/if}
</div>

<style>
  .meter {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: center;
    gap: 3px 6px;
  }

  b {
    font: 800 10px/1 var(--label);
  }

  .lights {
    display: flex;
    gap: 2px;
    padding: 3px 4px;
    border: 1px solid #000;
    border-radius: 2px;
    background: var(--lcd);
    box-shadow: inset 0 1px 3px #000;
  }

  i {
    width: 5px;
    height: 6px;
    border-radius: 1px;
    background: #3a1214;
  }

  i.on {
    background: var(--red-glow);
    box-shadow: 0 0 4px #ff2e3588;
  }

  .scale {
    display: flex;
    grid-column: 2;
    justify-content: space-between;
    color: var(--muted);
    font: 700 9px/1 var(--label);
  }
</style>
