// Sections grow to fill their row, but not beyond this many times their
// natural width, so that one that wraps onto a line of its own keeps its
// shape (docs/design/panel.md).
const MOST = 1.6;

function cap(area: HTMLElement) {
  const sections = [...area.querySelectorAll<HTMLElement>(".section")];
  for (const section of sections) section.style.maxWidth = "";
  // Measured on one line, without growing.
  area.classList.add("measure");
  const widths = sections.map((section) => section.getBoundingClientRect().width);
  area.classList.remove("measure");
  sections.forEach((section, index) => {
    section.style.maxWidth = `${Math.ceil(widths[index] * MOST)}px`;
  });
}

/**
 * A Svelte action for an area: caps its sections' growth, and does it again
 * whenever `contents` changes, such as when the controls appear.
 */
export function capGrowth(area: HTMLElement, contents: unknown) {
  cap(area);
  let last = contents;
  return {
    update(next: unknown) {
      if (next === last) return;
      last = next;
      // After the new controls have been drawn.
      requestAnimationFrame(() => cap(area));
    },
  };
}
