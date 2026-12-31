<script lang="ts">
  import { dragValue, keyStep } from "./drag";
  import type { ParamInfo } from "../params";
  import { START, SWEEP, TICKS, centreOf, fraction, litTicks, polar, scaleEnds } from "./scale";

  let {
    info,
    name,
    value,
    disabled = false,
    small = false,
    ends = undefined,
    onchange,
  }: {
    info: Pick<ParamInfo, "min" | "max" | "labels">;
    /** The accessible name. */
    name: string;
    value: number;
    disabled?: boolean;
    small?: boolean;
    /** What the scale's ends print, instead of what fits the values. */
    ends?: [string, string];
    onchange: (value: number) => void;
  } = $props();

  // The printed scale: every fifth tick is longer.
  const ticks = Array.from({ length: TICKS }, (_, index) => {
    const degrees = START + (SWEEP * index) / (TICKS - 1);
    const [x1, y1] = polar(degrees, 21.5, 30, 30);
    const [x2, y2] = polar(degrees, index % 5 === 0 ? 28 : 25.5, 30, 30);
    return { x1, y1, x2, y2 };
  });

  const centre = $derived(centreOf(info.labels, info.min));
  const printed = $derived(ends ?? scaleEnds(info.labels, info.min));
  const lit = $derived(litTicks(value, info.min, info.max, centre));
  const rotation = $derived(START + SWEEP * fraction(value, info.min, info.max));
  const text = $derived(info.labels[value - info.min] ?? String(value));

  let drag: { y: number; value: number } | undefined;

  function set(next: number) {
    if (next !== value) onchange(next);
  }

  function down(event: PointerEvent) {
    if (disabled) return;
    drag = { y: event.clientY, value };
    try {
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    } catch {
      // A synthetic pointer, as in tests, cannot be captured.
    }
  }

  function move(event: PointerEvent) {
    if (drag) set(dragValue(drag.value, drag.y, event.clientY, info.min, info.max, undefined, centre));
  }

  function up() {
    drag = undefined;
  }

  function key(event: KeyboardEvent) {
    if (disabled) return;
    const next = keyStep(event.key, value, info.min, info.max);
    if (next === null) return;
    event.preventDefault();
    set(next);
  }

  /** A double-click sets a scale with a centre to 0. */
  function centred() {
    if (!disabled && centre !== null) set(centre);
  }
</script>

<div class="dial-wrap">
  <svg
    viewBox="0 0 60 60"
    class="dial"
    class:small
    role="slider"
    aria-label={name}
    aria-valuemin={info.min}
    aria-valuemax={info.max}
    aria-valuenow={value}
    aria-valuetext={text}
    aria-disabled={disabled}
    tabindex={disabled ? -1 : 0}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    onkeydown={key}
    ondblclick={centred}
  >
    {#each ticks as tick, index (index)}
      <line class="tick" class:on={lit[index]} x1={tick.x1} y1={tick.y1} x2={tick.x2} y2={tick.y2} />
    {/each}
    <circle class="skirt" cx="30" cy="30" r="18.5" />
    <circle class="body" cx="30" cy="30" r="16.6" />
    <circle class="top" cx="30" cy="30" r="12.2" />
    <line class="pointer" x1="30" y1="30" x2="30" y2="13.8" transform="rotate({rotation} 30 30)" />
  </svg>
  {#if printed}
    <div class="ends" aria-hidden="true"><span>{printed[0]}</span><span>{printed[1]}</span></div>
  {/if}
</div>
<output class="readout">{text}</output>

<style>
  /* As wide as the control's column, so that long ends such as LOWER and
     UPPER can spread under a wide label. */
  .dial-wrap {
    position: relative;
    display: flex;
    align-self: stretch;
    justify-content: center;
  }

  .dial {
    display: block;
    width: 50px;
    height: 50px;
    cursor: ns-resize;
    touch-action: none;
  }

  .dial.small {
    width: 38px;
    height: 38px;
  }

  .dial[aria-disabled="true"] {
    cursor: default;
  }

  .tick {
    stroke: var(--tick);
    stroke-width: 1.5;
  }

  .tick.on {
    stroke: var(--red-glow);
    stroke-width: 2;
  }

  .skirt {
    fill: #080808;
  }

  .body {
    fill: url(#knob-body);
    stroke: #000;
    stroke-width: 0.7;
  }

  .top {
    fill: url(#knob-top);
    stroke: #5b5c5f;
    stroke-width: 0.6;
  }

  .pointer {
    stroke: #050505;
    stroke-width: 2.6;
    stroke-linecap: round;
  }

  .ends {
    position: absolute;
    right: -2px;
    bottom: -2px;
    left: -2px;
    display: flex;
    justify-content: space-between;
    font: 800 8px/1 var(--label);
    pointer-events: none;
  }
</style>
