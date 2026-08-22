/** Marks which ends of a scrolling box have more beyond them, so `[data-edges]` in base.css can fade
 *  exactly those. A row is never cut in half against a hard edge. */
export function edges(el: HTMLElement) {
  const set = () => {
    const up = el.scrollTop > 2,
      down = el.scrollTop + el.clientHeight < el.scrollHeight - 2;
    el.dataset.edges = up && down ? 'both' : up ? 'up' : down ? 'down' : 'none';
  };
  set();
  el.addEventListener('scroll', set, { passive: true });
  const size = new ResizeObserver(set);
  const watch = () => {
    size.disconnect();
    size.observe(el);
    for (const c of el.children) size.observe(c);
    set();
  };
  watch();
  const kids = new MutationObserver(watch);
  kids.observe(el, { childList: true });
  return () => {
    el.removeEventListener('scroll', set);
    size.disconnect();
    kids.disconnect();
  };
}
