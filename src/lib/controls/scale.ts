// The logic of the panel's controls (docs/design/panel.md): a knob's printed
// scale and which of its ticks light up, a slider's positions, the angles of
// a rotary selector's options, and stepping through options.

/** A knob's scale and a selector's options run from -135 to +135 degrees. */
export const START = -135;
export const SWEEP = 270;
/** Ticks on a knob's printed scale. */
export const TICKS = 21;

/** The slider's track in its 28 x 120 drawing: the cap's centre moves between these. */
export const SLIDER_TOP = 10;
export const SLIDER_BOTTOM = 110;

/** How far a value lies between min and max, from 0 to 1. */
export function fraction(value: number, min: number, max: number): number {
  return max > min ? (value - min) / (max - min) : 0;
}

/** What a scale that goes both ways shows at its centre: 0, C for a pan, and A4 in tune for Master Tune. */
const CENTRE_LABELS = ["0", "C", "440.00 Hz"];

/**
 * The raw value that shows a centre label: the centre of a scale that goes
 * both ways. None when that is the lowest value or does not occur.
 */
export function centreOf(labels: string[], min: number): number | null {
  const index = labels.findIndex((label) => CENTRE_LABELS.includes(label));
  return index > 0 ? min + index : null;
}

const NUMBER = /^[+-]?\d+$/;

/** What is printed at the ends of a knob's scale, if anything. */
export function scaleEnds(labels: string[], min: number): [string, string] | null {
  const centre = centreOf(labels, min);
  if (centre !== null && centre < min + labels.length - 1) return ["-", "+"];
  if (labels.length >= 20 && labels.every((label) => NUMBER.test(label))) return ["MIN", "MAX"];
  return null;
}

/**
 * Which ticks of the scale light up: from the start, or from the centre, to
 * the value. Nothing lights at the lowest value, or at the centre.
 */
export function litTicks(value: number, min: number, max: number, centre: number | null, ticks = TICKS): boolean[] {
  const at = fraction(value, min, max);
  const base = centre === null ? 0 : fraction(centre, min, max);
  const low = Math.min(at, base);
  const high = Math.max(at, base);
  const epsilon = 1e-9;
  return Array.from({ length: ticks }, (_, index) => {
    if (high - low < epsilon) return false;
    const position = index / (ticks - 1);
    return position >= low - epsilon && position <= high + epsilon;
  });
}

export interface SliderGeometry {
  /** The cap's centre. */
  y: number;
  /** The red fill, from the base (bottom, or the centre) to the cap. */
  fillY: number;
  fillHeight: number;
}

export function sliderGeometry(value: number, min: number, max: number, centre: number | null): SliderGeometry {
  const span = SLIDER_BOTTOM - SLIDER_TOP;
  const y = SLIDER_BOTTOM - span * fraction(value, min, max);
  const base = centre === null ? SLIDER_BOTTOM : SLIDER_BOTTOM - span * fraction(centre, min, max);
  return { y, fillY: Math.min(y, base), fillHeight: Math.abs(base - y) };
}

/** The angle of each option around a rotary selector, evenly from -135 to +135 degrees. */
export function optionAngles(count: number): number[] {
  if (count < 2) return [0];
  return Array.from({ length: count }, (_, index) => START + (SWEEP * index) / (count - 1));
}

/** The option after (by 1) or before (by -1) `value` in `order`, wrapping around. */
export function stepOption(order: number[], value: number, by: 1 | -1): number {
  const index = order.indexOf(value);
  if (index < 0) return order[0];
  return order[(index + by + order.length) % order.length];
}

/** A point at `degrees` from straight up, `radius` from (cx, cy). */
export function polar(degrees: number, radius: number, cx: number, cy: number): [number, number] {
  const radians = ((degrees - 90) * Math.PI) / 180;
  return [cx + radius * Math.cos(radians), cy + radius * Math.sin(radians)];
}
