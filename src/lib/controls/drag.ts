// How knobs and sliders follow the pointer and the keyboard, over any raw
// range.

/** Pixels of vertical drag for a knob's whole range: two per step for 0-127. */
const DRAG_PIXELS = 254;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)));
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

/** The value after a key press, or null for a key the control does not use. */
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
