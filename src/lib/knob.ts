// A knob over any raw range: its SVG arc and pointer, the value during a
// drag, and the steps of the keyboard keys.

/** Pointer angle at the lowest value, in degrees from straight up. */
const START = -135;
const SWEEP = 270;
const CENTRE = 24;
const ARC_RADIUS = 20;
/** Pixels of vertical drag for the whole range: two per step for 0-127. */
const DRAG_PIXELS = 254;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)));
}

/** How far a value lies between min and max, from 0 to 1. */
function fraction(value: number, min: number, max: number): number {
  return max > min ? (value - min) / (max - min) : 0;
}

/** The pointer's rotation for a value, in degrees. */
export function angle(value: number, min: number, max: number): number {
  return START + SWEEP * fraction(value, min, max);
}

/** The SVG path of the arc from the lowest value to `value`. */
export function arcPath(value: number, min: number, max: number): string {
  const point = (degrees: number) => {
    const radians = ((degrees - 90) * Math.PI) / 180;
    const x = CENTRE + ARC_RADIUS * Math.cos(radians);
    const y = CENTRE + ARC_RADIUS * Math.sin(radians);
    return `${x.toFixed(2)} ${y.toFixed(2)}`;
  };
  const end = angle(value, min, max);
  const large = end - START > 180 ? 1 : 0;
  return `M ${point(START)} A ${ARC_RADIUS} ${ARC_RADIUS} 0 ${large} 1 ${point(end)}`;
}

/**
 * The value during a vertical drag: upwards raises it. The whole range takes
 * `pixels`: about 254 for a knob, the length of the track for a slider.
 */
export function dragValue(
  startValue: number,
  startY: number,
  y: number,
  min: number,
  max: number,
  pixels = DRAG_PIXELS,
): number {
  return clamp(startValue + ((startY - y) * (max - min)) / pixels, min, max);
}

/** The value after a key press, or null for a key the knob does not use. */
export function keyStep(key: string, value: number, min: number, max: number): number | null {
  const page = Math.max(1, Math.round((max - min) / 10));
  switch (key) {
    case "ArrowUp":
    case "ArrowRight":
      return clamp(value + 1, min, max);
    case "ArrowDown":
    case "ArrowLeft":
      return clamp(value - 1, min, max);
    case "PageUp":
      return clamp(value + page, min, max);
    case "PageDown":
      return clamp(value - page, min, max);
    case "Home":
      return min;
    case "End":
      return max;
    default:
      return null;
  }
}
