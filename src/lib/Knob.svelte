<script lang="ts">
  import { angle, arcPath, dragValue, keyStep } from "./knob";

  let {
    label,
    value,
    min,
    max,
    valueText,
    disabled = false,
    onchange,
  }: {
    label: string;
    value: number;
    min: number;
    max: number;
    /** The value as the panel shows it. */
    valueText: string;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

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
    if (drag) set(dragValue(drag.value, drag.y, event.clientY, min, max));
  }

  function up() {
    drag = undefined;
  }

  function key(event: KeyboardEvent) {
    if (disabled) return;
    const next = keyStep(event.key, value, min, max);
    if (next === null) return;
    event.preventDefault();
    set(next);
  }
</script>

<div class="knob" class:disabled>
  <svg
    viewBox="0 0 48 48"
    role="slider"
    aria-label={label}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={value}
    aria-valuetext={valueText}
    aria-disabled={disabled}
    tabindex={disabled ? -1 : 0}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    onkeydown={key}
  >
    <circle class="body" cx="24" cy="24" r="14" />
    <path class="arc" d={arcPath(value, min, max)} />
    <line class="pointer" x1="24" y1="24" x2="24" y2="13" transform="rotate({angle(value, min, max)} 24 24)" />
  </svg>
  <span class="label">{label}</span>
  <span class="value">{valueText}</span>
</div>

<style>
  .knob {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.15rem;
    width: 6.5rem;
    font-size: 0.8rem;
    user-select: none;
  }

  svg {
    width: 56px;
    height: 56px;
    touch-action: none;
    cursor: ns-resize;
    border-radius: 50%;
  }

  .disabled {
    opacity: 0.45;
  }

  .disabled svg {
    cursor: default;
  }

  .body {
    fill: #33373d;
    stroke: #55595f;
    stroke-width: 1.5;
  }

  .arc {
    fill: none;
    stroke: #f08c2e;
    stroke-width: 3;
    stroke-linecap: round;
  }

  .pointer {
    stroke: #f2f2f2;
    stroke-width: 2.5;
    stroke-linecap: round;
  }

  .label {
    text-align: center;
  }

  .value {
    font-variant-numeric: tabular-nums;
    color: #b8bcc2;
  }
</style>
