// How knobs and sliders follow the pointer and the keyboard, over any raw
// range.

/** Pixels of vertical drag for a knob's whole range: two per step for 0-127. */
const DRAG_PIXELS = 254;

/** Pixels of drag that a fine range holds at its centre. */
const DETENT_PIXELS = 12;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)));
}

/**
 * The value during a vertical drag: upwards raises it. The whole range takes
 * `pixels`: about 254 for a knob, the length of the track for a slider.
 *
 * A range finer than a pixel a step, such as Master Tune's 2001 values,
 * cannot show every value while it is dragged, so it holds at its `centre`
 * for a few pixels, like the centre detent of a tuning knob. Every value
 * still has its place along the drag.
 */
export function dragValue(
  startValue: number,
  startY: number,
  y: number,
  min: number,
  max: number,
  pixels = DRAG_PIXELS,
  centre: number | null = null,
): number {
  const perPixel = (max - min) / pixels;
  const moved = startY - y;
  if (centre === null || perPixel <= 1) return clamp(startValue + moved * perPixel, min, max);
  // Where a value lies along the drag, with the centre DETENT_PIXELS long.
  const centreStart = (centre - min) / perPixel;
  const along = (value: number) =>
    (value - min) / perPixel + (value > centre ? DETENT_PIXELS : value === centre ? DETENT_PIXELS / 2 : 0);
  const at = along(startValue) + moved;
  if (at < centreStart) return clamp(min + at * perPixel, min, max);
  if (at <= centreStart + DETENT_PIXELS) return centre;
  return clamp(min + (at - DETENT_PIXELS) * perPixel, min, max);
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
