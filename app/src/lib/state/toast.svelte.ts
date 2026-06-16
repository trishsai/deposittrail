/** One quiet line at the bottom of the window. Decisions offer Undo there. */
export interface Toast {
  id: number;
  text: string;
  undo?: () => void | Promise<void>;
  tone?: 'plain' | 'problem';
}
export const toasts = $state<{ now: Toast | null }>({ now: null });
let id = 0;
let timer: ReturnType<typeof setTimeout>;
export function say(text: string, o: { undo?: Toast['undo']; tone?: Toast['tone'] } = {}) {
  clearTimeout(timer);
  toasts.now = { id: ++id, text, ...o };
  timer = setTimeout(clear, o.undo ? 9000 : 5000);
}
export function clear() {
  clearTimeout(timer);
  toasts.now = null;
}
export const problem = (e: unknown) => say(e instanceof Error ? e.message : String(e), { tone: 'problem' });
