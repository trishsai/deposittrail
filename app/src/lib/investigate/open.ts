import type { Component } from 'svelte';
import { openLayer } from '../stage/layers.svelte';
import { problem } from '../state/toast.svelte';

/** Ask about the whole business. With a question, the answer starts at once. */
export async function openAsk(from: HTMLElement | null, question = '') {
  try {
    const sheet = (await import('./InvestigateSheet.svelte')).default as Component<any>;
    openLayer(from, sheet, { question }, 'Ask about your records');
  } catch (e) {
    problem(e);
  }
}
