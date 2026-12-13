import { angle, arcPath, dragValue } from "../knob";

export function Knob(props: {
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  let drag: { y: number; value: number } | undefined;

  const down = (event: PointerEvent) => {
    drag = { y: event.clientY, value: props.value };
    try {
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    } catch {
      // The benchmark's synthetic pointer cannot be captured.
    }
  };
  const move = (event: PointerEvent) => {
    if (drag) props.onChange(dragValue(drag.value, drag.y, event.clientY));
  };
  const up = () => {
    drag = undefined;
  };

  return (
    <div class="knob">
      <svg
        viewBox="0 0 48 48"
        role="slider"
        aria-label={props.label}
        aria-valuemin={0}
        aria-valuemax={127}
        aria-valuenow={props.value}
        tabindex="0"
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
      >
        <circle class="body" cx="24" cy="24" r="14" />
        <path class="arc" d={arcPath(props.value)} />
        <line
          class="pointer"
          x1="24"
          y1="24"
          x2="24"
          y2="13"
          transform={`rotate(${angle(props.value)} 24 24)`}
        />
      </svg>
      <span class="label">{props.label}</span>
      <span class="value">{props.value}</span>
    </div>
  );
}
