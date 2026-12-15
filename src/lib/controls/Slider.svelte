<script lang="ts">
  import { dragValue, keyStep } from "./drag";
  import type { ParamInfo } from "../params";
  import { SLIDER_BOTTOM, SLIDER_TOP, centreOf, sliderGeometry } from "./scale";

  let {
    info,
    name,
    value,
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  // Scale marks beside the track, every tenth; the ends and the middle are longer.
  const marks = Array.from({ length: 11 }, (_, index) => ({
    y: SLIDER_TOP + ((SLIDER_BOTTOM - SLIDER_TOP) * index) / 10,
    long: index % 5 === 0,
  }));

  const centre = $derived(centreOf(info.labels, info.min));
  const geometry = $derived(sliderGeometry(value, info.min, info.max, centre));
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
    // The cap follows the pointer along the track.
    if (drag) set(dragValue(drag.value, drag.y, event.clientY, info.min, info.max, SLIDER_BOTTOM - SLIDER_TOP));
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

  function centred() {
    if (!disabled && centre !== null) set(centre);
  }
</script>

<svg
  viewBox="0 0 28 120"
  class="fader"
  role="slider"
  aria-label={name}
  aria-orientation="vertical"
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
  {#each marks as mark (mark.y)}
    <line class="mark" x1={mark.long ? 0 : 2} x2="7" y1={mark.y} y2={mark.y} />
    <line class="mark" x1="21" x2={mark.long ? 28 : 26} y1={mark.y} y2={mark.y} />
  {/each}
  <rect class="track" x="8.5" y="2" width="11" height="116" rx="2" />
  <rect class="slot" x="13" y="8" width="2" height="104" />
  <rect class="fill" x="13" width="2" y={geometry.fillY} height={geometry.fillHeight} />
  <g class="cap" transform="translate(0 {geometry.y})">
    <rect x="3" y="-7.5" width="22" height="15" rx="2" />
    <line class="shine" x1="5" x2="23" y1="-5.4" y2="-5.4" />
    <line class="groove" x1="4" x2="24" y1="0" y2="0" />
  </g>
</svg>
<output class="readout">{text}</output>

<style>
  .fader {
    display: block;
    width: 28px;
    height: 120px;
    cursor: ns-resize;
    touch-action: none;
  }

  .fader[aria-disabled="true"] {
    cursor: default;
  }

  .mark {
    stroke: var(--tick);
    stroke-width: 1;
    opacity: 0.7;
  }

  .track {
    fill: #121212;
    stroke: #000;
  }

  .slot {
    fill: #000;
  }

  .fill {
    fill: var(--red-glow);
  }

  .cap rect {
    fill: url(#slider-cap);
    stroke: #000;
    stroke-width: 1;
  }

  .shine {
    stroke: #fff;
    stroke-width: 1;
    opacity: 0.7;
  }

  .groove {
    stroke: #1a1a1a;
    stroke-width: 1.6;
  }
</style>
