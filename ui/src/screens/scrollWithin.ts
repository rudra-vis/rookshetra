/** Scrolls `panel` (never the page) so that `chip` is in view; with no chip, back to the top. */
export function scrollWithin(panel: HTMLElement | null, chip: HTMLElement | null | undefined): void {
  if (!panel) {
    return;
  }
  if (!chip) {
    panel.scrollTop = 0;
    return;
  }
  const p = panel.getBoundingClientRect();
  const c = chip.getBoundingClientRect();
  if (c.top < p.top) {
    panel.scrollTop -= p.top - c.top;
  } else if (c.bottom > p.bottom) {
    panel.scrollTop += c.bottom - p.bottom;
  }
}
