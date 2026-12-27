/**
 * F11 fills the screen with the window and goes back (Step 10bs). A browser does this by itself, the
 * app's web view does not. A key held down counts once: the window would flicker.
 */
export function fullScreenKey(page: Window, toggle: () => void): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== 'F11' || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) {
      return;
    }
    e.preventDefault();
    if (!e.repeat) {
      toggle();
    }
  };
  page.addEventListener('keydown', onKey);
  return () => page.removeEventListener('keydown', onKey);
}
