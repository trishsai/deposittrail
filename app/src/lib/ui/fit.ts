/** Keeps a headline short on the stage: the largest size that stays within its line budget.
 *  Two lines at display sizes, three once the type is smaller. Re-runs on text or width
 *  change. */
const SIZES = [72, 64, 56, 48, 42, 36, 32, 28, 24];

export const fitLines = (_text: string) => (node: HTMLElement) => {
  let width = -1;
  // Reduced motion gives every property a tiny transition, which would make each new size
  // read back as the old one while measuring.
  node.style.transitionProperty = 'none';
  const fit = () => {
    width = node.clientWidth;
    const limit = Math.min(SIZES[0]!, Math.max(40, window.innerWidth * 0.0385));
    for (const size of SIZES) {
      if (size > limit) continue;
      node.style.fontSize = `${size}px`;
      const lines = Math.round(node.offsetHeight / parseFloat(getComputedStyle(node).lineHeight));
      if (lines <= (size > 40 ? 2 : 3) && node.scrollWidth <= node.clientWidth + 1) return;
    }
  };
  // A frame later: changing the type inside the callback would loop the observer.
  const ro = new ResizeObserver(() => node.clientWidth !== width && requestAnimationFrame(fit));
  ro.observe(node);
  fit();
  void document.fonts.ready.then(fit);
  return () => ro.disconnect();
};
