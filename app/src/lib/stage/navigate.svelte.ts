import type { Component } from 'svelte';
import type { Section } from '../api/types';
import { app } from '../state/app.svelte';
import { goto as shape, stage } from './geometry.svelte';
import { sections } from './sections';

/** Which workspace is showing, plus an optional record or filter it should open with. */
export const nav = $state<{ id: string; intent: unknown }>({ id: '', intent: null });
export const current = $state<{ view: Component | null }>({ view: null });
let wanted = '';

export async function goto(id: string, intent: unknown = null) {
  const def = sections.find((s) => s.id === id);
  if (!def || (nav.id === id && intent === null)) return;
  wanted = id;
  const mod = await def.load();
  if (wanted !== id) return;
  stage.tint = null;
  shape(id);
  current.view = mod.default;
  nav.id = id;
  nav.intent = intent;
}
export const warm = (id: string) => void sections.find((s) => s.id === id)?.load();

const home: Record<Section, string> = {
  home: 'home',
  money_in: 'in',
  money_out: 'out',
  fees: 'fees',
  cash: 'cash',
  receivables: 'recv',
  recurring: 'subs',
  chargebacks: 'disp',
  categories: 'out',
  transactions: 'records',
  imports: 'records',
  investigations: 'home',
  settings: 'settings',
};
export const sectionId = (s: Section) => home[s];
export const businessId = () => app.business?.id ?? 0;
