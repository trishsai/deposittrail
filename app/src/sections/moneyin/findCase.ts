// The review item about a record, if there is one. The list does not say which record an item is
// about, so the few money-in items are opened until one matches.
import { call } from '../../lib/api/client';
import type { ExceptionSummary, RecordRef } from '../../lib/api/types';
import { moneyInKinds } from './cases';

export async function findCase(business_id: number, refs: RecordRef[]): Promise<ExceptionSummary | null> {
  for (const status of ['open', 'snoozed'] as const) {
    const list = await call('exceptions_list', { business_id, status, page: { limit: 500 } });
    for (const e of list.rows.filter((r) => moneyInKinds.includes(r.kind))) {
      const d = await call('exception_get', { business_id, id: e.id });
      if (refs.some((r) => r.kind === d.subject.kind && r.id === d.subject.id)) return d.summary;
    }
  }
  return null;
}
