/**
 * Tab order that works the same everywhere. WebKit on macOS skips buttons when Tab is pressed
 * unless a system setting is on, which would make most of this window unreachable. This walks
 * the page in document order, and stays inside the top sheet while one is open. Rows marked
 * `data-rest` are passed over: their list is one stop, and the arrows reach them.
 */
const TABBABLE = 'a[href],button,input,select,textarea,summary,[tabindex]';

const reachable = (el: HTMLElement) =>
  el.tabIndex >= 0 &&
  !el.hasAttribute('disabled') &&
  !el.closest('[inert],[hidden],[aria-hidden="true"],[data-rest]') &&
  el.getClientRects().length > 0 &&
  getComputedStyle(el).visibility !== 'hidden';

export function installTabOrder() {
  addEventListener('keydown', (e) => {
    if (e.key !== 'Tab' || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    const sheets = document.querySelectorAll<HTMLElement>('[role="dialog"]');
    const scope: ParentNode = sheets.item(sheets.length - 1) ?? document;
    const stops = [...scope.querySelectorAll<HTMLElement>(TABBABLE)].filter(reachable);
    if (!stops.length) return;
    e.preventDefault();
    const step = e.shiftKey ? -1 : 1;
    let at = stops.indexOf(document.activeElement as HTMLElement);
    if (at < 0 && e.shiftKey) at = stops.length;
    // What sits inside a closed disclosure still has a box but refuses focus: go on past it,
    // or Tab would stop there for good.
    for (let i = 1; i <= stops.length; i++) {
      const el = stops[(at + i * step + stops.length * 2) % stops.length]!;
      el.focus();
      if (document.activeElement !== el) continue;
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      return;
    }
  });
}
