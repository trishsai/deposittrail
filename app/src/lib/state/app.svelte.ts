import { ApiError, call } from '../api/client';
import type { Business, BusinessDetail } from '../api/types';

type Phase = 'loading' | 'welcome' | 'ready' | 'error';

/** The open business. `version` goes up after any change, and every query on screen re-reads. */
export const app = $state<{
  phase: Phase;
  business: Business | null;
  detail: BusinessDetail | null;
  version: number;
  error: string;
}>({
  phase: 'loading',
  business: null,
  detail: null,
  version: 0,
  error: '',
});

export async function boot() {
  try {
    const all = await call('business_list', {});
    const last = Number(localStorage.getItem('dt-business'));
    const pick = all.find((b) => b.id === last) ?? all[0];
    if (pick) await openBusiness(pick.id);
    else app.phase = 'welcome';
  } catch (e) {
    app.error = e instanceof ApiError ? e.message : String(e);
    app.phase = 'error';
  }
}
export async function openBusiness(id: number) {
  const detail = await call('business_get', { business_id: id });
  localStorage.setItem('dt-business', String(id));
  app.detail = detail;
  app.business = detail.business;
  app.version++;
  app.phase = 'ready';
}
/** Call after an import, a decision, an undo or an edit. */
export function changed() {
  app.version++;
  const id = app.business?.id;
  if (id)
    void call('business_get', { business_id: id })
      .then((d) => {
        if (app.business?.id === id) app.detail = d;
      })
      .catch(() => {});
}
