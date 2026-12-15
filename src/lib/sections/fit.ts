// How the editor fits the window (docs/design/panel.md).
// - Sections grow to fill their row, up to 1.6 times their natural width, so
//   that one that wraps onto a line of its own keeps its shape.
// - Auto: in a window wider than the panel's widest row, the whole page, top
//   bar included, is enlarged until the panel fills the width, up to
//   MOST_ZOOM times, for bigger controls on a big screen.
// - A fixed zoom that the owner chose replaces Auto.
// (The owner's choices of 2026-12-15.)

import type { ZoomSetting } from "../zoom";

const MOST_GROWTH = 1.6;
export const MOST_ZOOM = 2;

/** The zoom that makes a page of `needed` pixels fill `available` pixels. */
export function fitScale(available: number, needed: number, most = MOST_ZOOM): number {
  if (needed <= 0) return 1;
  return Math.min(most, Math.max(1, available / needed));
}

/** The horizontal borders and padding of an element. */
function sides(element: HTMLElement): number {
  const style = getComputedStyle(element);
  return element.offsetWidth - element.clientWidth + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
}

/** Fits the page and returns the zoom it now has. */
function fit(panel: HTMLElement, setting: ZoomSetting): number {
  const root = document.documentElement;
  root.style.zoom = "";
  const sections = [...panel.querySelectorAll<HTMLElement>(".section")];
  for (const section of sections) section.style.maxWidth = "";
  // Measured at the page's own size, each row on one line, without growing.
  panel.classList.add("measure");
  const widths = sections.map((section) => section.getBoundingClientRect().width);
  const rows = [...panel.querySelectorAll<HTMLElement>(".row")].map((row) => row.getBoundingClientRect().width);
  panel.classList.remove("measure");
  sections.forEach((section, index) => {
    section.style.maxWidth = `${Math.ceil(widths[index] * MOST_GROWTH)}px`;
  });
  if (setting !== "auto") {
    root.style.zoom = setting === 1 ? "" : String(setting);
    return setting;
  }
  const area = panel.querySelector<HTMLElement>(".area");
  if (!area || rows.length === 0) return 1;
  // The widest row, with what surrounds it: its area's and the page's
  // borders and padding, which are enlarged too, and two pixels to spare.
  const needed = Math.max(...rows) + sides(area) + sides(document.body) + 2;
  let scale = fitScale(root.clientWidth, needed);
  if (scale === 1) return 1;
  root.style.zoom = String(scale);
  // Text does not grow exactly in proportion, and a taller page may get a
  // scroll bar: step back until every row is on one line again.
  for (let tries = 0; tries < 12 && scale > 1 && wraps(panel); tries++) {
    scale = Math.max(1, scale * 0.98);
    root.style.zoom = String(scale);
  }
  return scale;
}

/** Whether a row has wrapped a section onto a line of its own. */
function wraps(panel: HTMLElement): boolean {
  return [...panel.querySelectorAll<HTMLElement>(".row")].some((row) => {
    const tops = [...row.querySelectorAll<HTMLElement>(":scope > .section")].map((section) =>
      Math.round(section.getBoundingClientRect().top),
    );
    return new Set(tops).size > 1;
  });
}

export interface FitOptions {
  /** Changes when the controls change, such as when they appear. */
  contents: unknown;
  setting: ZoomSetting;
  /** Hears the zoom the page has after each fit. */
  onzoom: (zoom: number) => void;
}

/**
 * A Svelte action for the element that holds the panel's areas. It fits the
 * page to the window again when the contents or the setting change, and
 * when the window is resized.
 */
export function fitToWindow(panel: HTMLElement, initial: FitOptions) {
  let options = initial;
  let frame = 0;
  const now = () => options.onzoom(fit(panel, options.setting));
  // After the browser has drawn the latest change.
  const later = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(now);
  };
  now();
  window.addEventListener("resize", later);
  return {
    update(next: FitOptions) {
      const setting = next.setting !== options.setting;
      const contents = next.contents !== options.contents;
      options = next;
      if (setting) now();
      else if (contents) later();
    },
    destroy() {
      cancelAnimationFrame(frame);
      window.removeEventListener("resize", later);
      document.documentElement.style.zoom = "";
    },
  };
}
