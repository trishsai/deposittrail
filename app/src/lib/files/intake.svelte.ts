// The one way files enter the app: a drop on the window, the file dialog or a path.
import { pickFiles } from '../api/client';
import type { ImportSource } from '../api/types';
import { openLayer, layers } from '../stage/layers.svelte';
import { goto } from '../stage/navigate.svelte';
import { problem } from '../state/toast.svelte';
import { enqueue } from './queue.svelte';

/** Show the guided import for what is queued, growing from `from`. */
export async function showImport(from: HTMLElement | null) {
  if (layers.list.some((l) => l.label === 'Import records' && !l.closing)) return;
  openLayer(from, (await import('./ImportSheet.svelte')).default, {}, 'Import records');
}

export async function take(sources: ImportSource[], from: HTMLElement | null = null) {
  if (!sources.length) return;
  try {
    await goto('records');
    enqueue(sources);
    await showImport(from);
  } catch (e) {
    problem(e);
  }
}

export async function choose(from: HTMLElement | null) {
  try {
    await take(
      (await pickFiles(true)).map((path) => ({ kind: 'path' as const, path })),
      from,
    );
  } catch (e) {
    problem(e);
  }
}
