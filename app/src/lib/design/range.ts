/** WebKit has no "filled part" for a slider, so every range input carries `--fill`: how far along
 *  its value is. Set for inputs as they appear, as they move and when code changes them. */
const paint = (el: HTMLInputElement) => {
  const min = Number(el.min || 0),
    max = Number(el.max || 100);
  const at = max > min ? ((Number(el.value) - min) / (max - min)) * 100 : 0;
  el.style.setProperty('--fill', `${at}%`);
};
const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!;
const seen = new WeakSet<HTMLInputElement>();
function adopt(el: HTMLInputElement) {
  if (!seen.has(el)) {
    seen.add(el);
    Object.defineProperty(el, 'value', {
      configurable: true,
      get: () => value.get!.call(el) as string,
      set: (v: string) => {
        value.set!.call(el, v);
        paint(el);
      },
    });
  }
  paint(el);
}
const RANGE = 'input[type="range"]';

export function paintRanges(root: HTMLElement) {
  new MutationObserver((changes) => {
    for (const c of changes) {
      if (c.type === 'attributes') {
        if ((c.target as Element).matches(RANGE)) adopt(c.target as HTMLInputElement);
        continue;
      }
      for (const n of c.addedNodes) {
        if (!(n instanceof Element)) continue;
        if (n.matches(RANGE)) adopt(n as HTMLInputElement);
        else n.querySelectorAll<HTMLInputElement>(RANGE).forEach(adopt);
      }
    }
  }).observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: ['min', 'max', 'type'] });
  root.addEventListener('input', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.type === 'range') paint(e.target);
  });
}
