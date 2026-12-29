<script lang="ts">
  // One key of the PATTERN window's piano, with its 32 steps. The grid around
  // it handles the pointer and the keys. Most of the 128 rows have no notes
  // (`cells` is null), so they are drawn once and then left alone.
  import { cellName, isBlack, kindOf, noteName, PITCHES, REST, STEPS } from "./pattern";

  let {
    pitch,
    cells,
    endStep,
    focused,
  }: {
    pitch: number;
    /** The raw steps, or null for a pitch without notes. */
    cells: number[] | null;
    endStep: number;
    /** The step that has the grid's focus, or -1. */
    focused: number;
  } = $props();

  const STEP_LIST = Array.from({ length: STEPS }, (_, index) => index);
  const name = $derived(noteName(pitch));

  /** How high an On cell's bar is: its velocity's share of 127. */
  const level = (raw: number) => `${Math.round((raw / 127) * 100)}%`;
</script>

<div
  class="piano-row"
  class:black={isBlack(pitch)}
  class:octave={pitch % 12 === 0}
  class:used={cells !== null}
  role="row"
  aria-rowindex={PITCHES - pitch + 1}
  data-row={pitch}
>
  <span class="key" role="rowheader">{name}</span>
  {#each STEP_LIST as step (step)}
    {@const raw = cells?.[step] ?? REST}
    <span
      class="cell {kindOf(raw)}"
      class:beat={step % 4 === 0}
      class:unplayed={step >= endStep}
      class:focused={focused === step}
      role="gridcell"
      tabindex={focused === step ? 0 : -1}
      aria-label={cellName({ pitch, step }, raw, endStep)}
      data-pitch={pitch}
      data-step={step + 1}
    >
      {#if kindOf(raw) === "on"}<span class="level" style:height={level(raw)}></span>{/if}
    </span>
  {/each}
</div>

<style>
  /* Not "row": the panel's stylesheet has a class of that name. */
  .piano-row {
    display: grid;
    grid-template-columns: var(--pattern-columns);
    gap: 2px;
    height: 18px;
  }

  .key {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-right: 5px;
    border-bottom: 1px solid #a5a5a0;
    border-left: 5px solid transparent;
    border-radius: 0 2px 2px 0;
    background: #e8e8e4;
    background-clip: padding-box;
    color: #55565a;
    font: 600 10px/1 var(--label);
  }

  /* A black key is shorter than the white ones. */
  .black .key {
    justify-content: flex-start;
    padding-left: 5px;
    border-bottom-color: transparent;
    background: linear-gradient(90deg, #050506 64%, #e8e8e4 64%);
    background-clip: padding-box;
    color: #b4b6ba;
  }

  .octave .key {
    color: #000;
    font-weight: 800;
  }

  /* The pitches that play. */
  .used .key {
    border-left-color: var(--red);
    font-weight: 800;
  }

  .black.used .key {
    color: #fff;
  }

  .cell {
    position: relative;
    display: flex;
    align-items: flex-end;
    margin-bottom: 1px;
    border: 1px solid #303134;
    border-radius: 2px;
    background: #17181a;
    cursor: pointer;
    touch-action: none;
  }

  .black .cell {
    background: #0b0b0c;
  }

  .octave .cell {
    border-bottom-color: #6a6b6e;
  }

  .cell.beat {
    border-left-color: #6a6b6e;
  }

  .cell.unplayed {
    opacity: 0.4;
  }

  .cell.focused {
    outline: 2px solid #f5f5f5;
    outline-offset: -1px;
  }

  .cell:focus-visible {
    outline: 2px solid #ffd34d;
  }

  .level {
    width: 100%;
    min-height: 3px;
    border-radius: 1px;
    background: var(--red);
  }

  .cell.tie::before {
    position: absolute;
    top: 35%;
    right: 0;
    left: -4px;
    height: 30%;
    border-radius: 0 2px 2px 0;
    background: var(--red);
    content: "";
    opacity: 0.75;
  }
</style>
