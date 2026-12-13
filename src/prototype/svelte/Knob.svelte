<script lang="ts">
  import { angle, arcPath, dragValue } from "../knob";

  let { label, value = $bindable() }: { label: string; value: number } = $props();
  let drag: { y: number; value: number } | undefined;

  function down(event: PointerEvent) {
    drag = { y: event.clientY, value };
    try {
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    } catch {
      // The benchmark's synthetic pointer cannot be captured.
    }
  }

  function move(event: PointerEvent) {
    if (drag) value = dragValue(drag.value, drag.y, event.clientY);
  }

  function up() {
    drag = undefined;
  }
</script>

<div class="knob">
  <svg
    viewBox="0 0 48 48"
    role="slider"
    aria-label={label}
    aria-valuemin={0}
    aria-valuemax={127}
    aria-valuenow={value}
    tabindex="0"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
  >
    <circle class="body" cx="24" cy="24" r="14" />
    <path class="arc" d={arcPath(value)} />
    <line class="pointer" x1="24" y1="24" x2="24" y2="13" transform="rotate({angle(value)} 24 24)" />
  </svg>
  <span class="label">{label}</span>
  <span class="value">{value}</span>
</div>
