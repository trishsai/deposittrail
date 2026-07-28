import type { Component } from 'svelte';
import { openLayer } from '../stage/layers.svelte';
import { problem } from '../state/toast.svelte';

/** The morning brief opens as a sheet from whatever asked for it. */
export async function openBrief(from: HTMLElement | null) {
  try {
    openLayer(from, (await import('./Brief.svelte')).default as Component<any>, {}, 'Morning brief');
  } catch (e) {
    problem(e);
  }
}
