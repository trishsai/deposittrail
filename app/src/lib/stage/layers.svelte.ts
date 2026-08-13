import { getContext, setContext, type Component } from 'svelte';
/** Evidence surfaces. A layer always grows out of the element that opened it
 *  and folds back into the same element. */
export interface Layer {
  id: number;
  from: HTMLElement | null;
  /** What to focus when the sheet folds away. */
  back: HTMLElement | null;
  component: Component<any>;
  props: Record<string, any>;
  label: string;
  closing: boolean;
}
export const layers = $state<{ list: Layer[] }>({ list: [] });
let n = 0;
export function openLayer(
  from: HTMLElement | null,
  component: Component<any>,
  props: Record<string, any>,
  label: string,
) {
  if (layers.list.some((l) => l.from && l.from === from && !l.closing)) return;
  const active = document.activeElement as HTMLElement | null;
  // WebKit does not focus a clicked button, and `from` can be the panel around it.
  const back =
    active && active !== document.body
      ? active
      : from?.matches('button')
        ? from
        : (from?.querySelector('button') ?? null);
  layers.list.push({ id: ++n, from, back, component, props, label, closing: false });
}
export function closeLayer(id?: number) {
  const l = id ? layers.list.find((x) => x.id === id) : [...layers.list].reverse().find((x) => !x.closing);
  if (l) l.closing = true;
}
export function dropLayer(id: number) {
  layers.list = layers.list.filter((x) => x.id !== id);
}

/** Widths: `small` 520, `medium` 760, `large` the room beside the rail. */
export type SheetSize = 'small' | 'medium' | 'large';
export interface SheetShape {
  size: SheetSize;
  /** False while the first figures are still on their way, so the sheet can wait a moment. */
  ready: boolean;
  /** Takes the whole height (long lists, page images) instead of hugging its content. */
  fill: boolean;
}
export const defaultShape: SheetShape = { size: 'large', ready: true, fill: true };
const SHAPE = Symbol('sheet-shape');
export const hostShape = (report: (s: SheetShape) => void) => setContext(SHAPE, report);
/** A view says what shape it needs, while it initialises and again whenever that changes. */
export function sheetShape(get: () => Partial<SheetShape>) {
  const report = getContext<((s: SheetShape) => void) | undefined>(SHAPE);
  if (!report) return;
  report({ ...defaultShape, ...get() });
  $effect.pre(() => report({ ...defaultShape, ...get() }));
}
