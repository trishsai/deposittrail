// A long list is one stop for Tab: one row takes it, and the arrows move between rows.

/** The row Tab stops at: the one last used while it is drawn, else the first one in view. */
export function tabRow(active: number, from: number, to: number, top: number, height: number) {
  return active >= from && active < to ? active : Math.min(to - 1, Math.ceil(top / height));
}

/** The row a key leads to, scrolled into view; null when the key does not move. */
export function rowFor(e: KeyboardEvent, box: HTMLElement, height: number, count: number): number | null {
  const at = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
  if (!at || !count) return null;
  const view = box.clientHeight,
    page = Math.max(1, Math.floor(view / height) - 1);
  const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page };
  const to =
    e.key in steps ? Number(at.dataset.i) + steps[e.key]! : e.key === 'Home' ? 0 : e.key === 'End' ? count - 1 : null;
  if (to === null) return null;
  e.preventDefault();
  const next = Math.max(0, Math.min(count - 1, to));
  if (next * height < box.scrollTop) box.scrollTop = next * height;
  else if ((next + 1) * height > box.scrollTop + view) box.scrollTop = (next + 1) * height - view;
  return next;
}
