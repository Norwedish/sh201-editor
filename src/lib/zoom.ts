// The page's zoom (docs/design/panel.md). Auto enlarges the page until the
// panel fills the window. The owner can also choose a fixed level, with the
// top bar's buttons or with Ctrl +, Ctrl - and Ctrl 0 (back to Auto), as in
// a browser; the editor remembers the choice (the owner, 2026-12-15).

/** The fixed levels, as a browser has them, from 50 % to 300 %. */
export const ZOOM_LEVELS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];

export type ZoomSetting = "auto" | number;
export type ZoomCommand = "larger" | "smaller" | "auto";

const EPSILON = 0.001;

/** The next level above (by 1) or below (by -1) a zoom. The ends stay. */
export function stepZoom(current: number, by: 1 | -1): number {
  if (by > 0) return ZOOM_LEVELS.find((level) => level > current + EPSILON) ?? ZOOM_LEVELS[ZOOM_LEVELS.length - 1];
  return [...ZOOM_LEVELS].reverse().find((level) => level < current - EPSILON) ?? ZOOM_LEVELS[0];
}

/** The zoom command of a key press, as in a browser, if it is one. */
export function zoomCommand(event: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "metaKey">): ZoomCommand | null {
  if (!event.ctrlKey && !event.metaKey) return null;
  if (event.key === "+" || event.key === "=" || event.code === "NumpadAdd") return "larger";
  if (event.key === "-" || event.key === "_" || event.code === "NumpadSubtract") return "smaller";
  if (event.key === "0" || event.code === "Numpad0") return "auto";
  return null;
}

/** A stored setting: one of the levels, or Auto for anything else. */
export function parseZoom(stored: string | null): ZoomSetting {
  if (stored === null) return "auto";
  const level = Number(stored);
  return ZOOM_LEVELS.includes(level) ? level : "auto";
}
