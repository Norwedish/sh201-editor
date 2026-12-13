// Knob geometry shared by the Svelte and Solid prototypes, so both draw
// exactly the same SVG.

export const KNOB_COUNT = 100;
export const LABELS = Array.from(
  { length: KNOB_COUNT },
  (_, index) => `P${String(index + 1).padStart(3, "0")}`,
);

const MAX = 127;
/** Pointer angle at the lowest value, in degrees from straight up. */
const START = -135;
const SWEEP = 270;
const CENTRE = 24;
const ARC_RADIUS = 20;

export function clamp(value: number): number {
  return Math.min(MAX, Math.max(0, Math.round(value)));
}

/** The pointer's rotation for a value, in degrees. */
export function angle(value: number): number {
  return START + (SWEEP * value) / MAX;
}

/** The SVG path of the arc from the lowest value to `value`. */
export function arcPath(value: number): string {
  const point = (degrees: number) => {
    const radians = ((degrees - 90) * Math.PI) / 180;
    const x = CENTRE + ARC_RADIUS * Math.cos(radians);
    const y = CENTRE + ARC_RADIUS * Math.sin(radians);
    return `${x.toFixed(2)} ${y.toFixed(2)}`;
  };
  const end = angle(value);
  const large = end - START > 180 ? 1 : 0;
  return `M ${point(START)} A ${ARC_RADIUS} ${ARC_RADIUS} 0 ${large} 1 ${point(end)}`;
}

/** The value during a vertical drag: one step per two pixels, upwards. */
export function dragValue(startValue: number, startY: number, y: number): number {
  return clamp(startValue + (startY - y) / 2);
}
