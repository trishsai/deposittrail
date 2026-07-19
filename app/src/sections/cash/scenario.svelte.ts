import { call } from '../../lib/api/client';
import type { Adjustment, Avail, ScenarioResult } from '../../lib/api/types';
import { problem } from '../../lib/state/toast.svelte';

/** The what-if being tried. It lives outside the workspace so leaving and returning keeps it. */
export const what = $state<{
  business: number;
  id: number | null;
  name: string;
  changes: Adjustment[];
  result: ScenarioResult | null;
}>({ business: 0, id: null, name: '', changes: [], result: null });

export const HORIZON = 42;
/** One change per subject: a new value replaces the old one. */
export const subject = (a: Adjustment) =>
  a.kind === 'add_one_off'
    ? `one:${a.label}:${a.date}`
    : `${a.kind}:${'customer_id' in a ? a.customer_id : 'category_id' in a ? a.category_id : 'bill_id' in a ? a.bill_id : ''}`;

let running = false,
  again = false;
/** Recalculate. While one answer is pending only the latest request is kept, so dragging stays live. */
export async function run() {
  if (running) return void (again = true);
  running = true;
  do {
    again = false;
    const business_id = what.business,
      adjustments = $state.snapshot(what.changes) as Adjustment[];
    try {
      const r: Avail<ScenarioResult> | null = adjustments.length
        ? await call('cash_scenario_apply', { business_id, horizon_days: HORIZON, adjustments })
        : null;
      if (business_id === what.business && what.changes.length) what.result = r?.state === 'ok' ? r.data : null;
      else what.result = null;
    } catch (e) {
      problem(e);
    }
  } while (again);
  running = false;
}
export function set(key: string, change: Adjustment | null) {
  const at = what.changes.findIndex((c) => subject(c) === key);
  if (change) {
    if (at < 0) what.changes.push(change);
    else what.changes[at] = change;
  } else if (at >= 0) what.changes.splice(at, 1);
  else return;
  void run();
}
export function reset() {
  what.changes = [];
  what.result = null;
  what.id = null;
  what.name = '';
}
