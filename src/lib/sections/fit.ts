// How the panel fits the window (docs/design/panel.md).
// - Sections grow to fill their row, up to 1.6 times their natural width, so
//   that one that wraps onto a line of its own keeps its shape.
// - In a window wider than the panel's widest row, the whole panel is
//   enlarged until it fills the width, up to MOST_ZOOM times: bigger controls
//   on a big screen (the owner's choice of 2026-12-15).

const MOST_GROWTH = 1.6;
export const MOST_ZOOM = 2;

/** The zoom that makes a panel of `needed` pixels fill `available` pixels. */
export function fitScale(available: number, needed: number, most = MOST_ZOOM): number {
  if (needed <= 0) return 1;
  return Math.min(most, Math.max(1, available / needed));
}

function fit(panel: HTMLElement) {
  panel.style.zoom = "";
  const sections = [...panel.querySelectorAll<HTMLElement>(".section")];
  for (const section of sections) section.style.maxWidth = "";
  // Measured at the panel's own size, each row on one line, without growing.
  panel.classList.add("measure");
  const widths = sections.map((section) => section.getBoundingClientRect().width);
  const rows = [...panel.querySelectorAll<HTMLElement>(".row")].map((row) => row.getBoundingClientRect().width);
  panel.classList.remove("measure");
  sections.forEach((section, index) => {
    section.style.maxWidth = `${Math.ceil(widths[index] * MOST_GROWTH)}px`;
  });
  const area = panel.querySelector<HTMLElement>(".area");
  if (!area || rows.length === 0) return;
  const style = getComputedStyle(area);
  // An area's borders and padding around its rows, which are enlarged too.
  const chrome = area.offsetWidth - area.clientWidth + parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
  let scale = fitScale(panel.clientWidth, Math.max(...rows) + chrome + 2);
  if (scale === 1) return;
  panel.style.zoom = String(scale);
  // Text does not grow exactly in proportion, and a taller page may get a
  // scroll bar: step back until every row is on one line again.
  for (let tries = 0; tries < 12 && scale > 1 && wraps(panel); tries++) {
    scale = Math.max(1, scale * 0.98);
    panel.style.zoom = String(scale);
  }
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

/**
 * A Svelte action for the element that holds the panel's areas. It fits the
 * panel again when `contents` changes, such as when the controls appear, and
 * when the window is resized.
 */
export function fitPanel(panel: HTMLElement, contents: unknown) {
  let frame = 0;
  // After the browser has drawn the latest change.
  const later = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => fit(panel));
  };
  fit(panel);
  window.addEventListener("resize", later);
  let last = contents;
  return {
    update(next: unknown) {
      if (next === last) return;
      last = next;
      later();
    },
    destroy() {
      cancelAnimationFrame(frame);
      window.removeEventListener("resize", later);
    },
  };
}
