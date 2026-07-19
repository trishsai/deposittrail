import { call } from '../../lib/api/client';
import type { Cadence, Classification, RecurringSummary } from '../../lib/api/types';
import { app, changed } from '../../lib/state/app.svelte';
import { problem, say } from '../../lib/state/toast.svelte';

export const cadence: Record<Cadence, string> = {
  weekly: 'Weekly',
  biweekly: 'Every two weeks',
  monthly: 'Monthly',
  quarterly: 'Quarterly',
  annual: 'Yearly',
  irregular: 'No fixed rhythm',
};
export const marks: { id: Classification; label: string; done: string }[] = [
  { id: 'known', label: 'Known', done: 'marked as known' },
  { id: 'needed', label: 'Needed', done: 'marked as needed' },
  { id: 'canceled', label: 'Canceled', done: 'marked as canceled' },
  { id: 'investigate', label: 'Investigate', done: 'set aside to investigate' },
];
/** Record the owner's call on a charge. Picking the current mark again clears it. */
export async function classify(s: RecurringSummary, to: Classification) {
  const business_id = app.business?.id;
  if (!business_id) return;
  const next = s.classification === to ? 'unreviewed' : to,
    before = s.classification,
    series_id = s.ref.id;
  try {
    await call('recurring_classify', { business_id, series_id, classification: next });
    changed();
    say(`${s.name} ${marks.find((m) => m.id === next)?.done ?? 'is back to not reviewed'}.`, {
      undo: async () => {
        await call('recurring_classify', { business_id, series_id, classification: before }).catch(problem);
        changed();
      },
    });
  } catch (e) {
    problem(e);
  }
}
