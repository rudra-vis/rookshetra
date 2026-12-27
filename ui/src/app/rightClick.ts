/** Inputs one types in; a tick box or a slider has nothing to paste. */
const TYPED = ['text', 'search', 'url', 'email', 'number', 'password', 'tel', 'date'];

/** Is there something to cut, copy or paste where the right click fell? */
function hasText({ target, clientX, clientY }: MouseEvent): boolean {
  if (!(target instanceof Element)) {
    return false;
  }
  if (target instanceof HTMLTextAreaElement || (target instanceof HTMLInputElement && TYPED.includes(target.type))) {
    return true;
  }
  const marked = window.getSelection();
  if (marked === null || marked.isCollapsed || target.closest('a') !== null) {
    return false;
  }
  // on the marked words themselves: beside them the menu is the page's again, with "Reload"
  return [...marked.getRangeAt(0).getClientRects()].some((r) => clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom);
}

/**
 * The web engine's own right-click menu offers "Open link in new tab", "Reload" and the like, which mean nothing in a
 * program with one window (Step 10br). It stays for cut, copy and paste: in a text box, and on marked words.
 */
export function quietRightClick(page: Document): () => void {
  const onMenu = (e: MouseEvent) => {
    if (!hasText(e)) {
      e.preventDefault();
    }
  };
  page.addEventListener('contextmenu', onMenu);
  return () => page.removeEventListener('contextmenu', onMenu);
}
