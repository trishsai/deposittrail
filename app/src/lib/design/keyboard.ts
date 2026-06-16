/**
 * Tab order that works the same everywhere. WebKit on macOS skips buttons when Tab is pressed
 * unless a system setting is on, which would make most of this window unreachable. This walks
 * the page in document order, and stays inside the top sheet while one is open.
 */
const TABBABLE = 'a[href],button,input,select,textarea,[tabindex]';

const reachable = (el: HTMLElement) =>
  el.tabIndex >= 0 &&
  !el.hasAttribute('disabled') &&
  !el.closest('[inert],[hidden],[aria-hidden="true"]') &&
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
    const at = stops.indexOf(document.activeElement as HTMLElement);
    let next = at + (e.shiftKey ? -1 : 1);
    if (at < 0 && e.shiftKey) next = stops.length - 1;
    const el = stops[(next + stops.length) % stops.length]!;
    el.focus();
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
}
