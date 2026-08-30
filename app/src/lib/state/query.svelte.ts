import { untrack } from 'svelte';
import { ApiError, call } from '../api/client';
import type { OpName, Ops } from '../api/types';
import { app } from './app.svelte';

/**
 * A live read. Re-runs when its arguments or the business data change, keeps the previous
 * result on screen meanwhile, and ignores answers that arrive out of order.
 * Return `null` from `args` to wait. Call it while a component initialises.
 */
export function query<K extends OpName>(op: K, args: () => Ops[K]['args'] | null) {
  let data = $state.raw<Ops[K]['result'] | null>(null);
  let error = $state<ApiError | null>(null);
  let loading = $state(true);
  let turn = 0;
  $effect(() => {
    const a = args();
    void app.version;
    const mine = ++turn;
    if (!a) return;
    untrack(() => (loading = true));
    call(op, a)
      .then((r) => {
        if (mine === turn) {
          data = r;
          error = null;
        }
      })
      .catch((e) => {
        if (mine === turn)
          error = e instanceof ApiError ? e : new ApiError(op, { code: 'internal', message: String(e) });
      })
      .finally(() => {
        if (mine === turn) loading = false;
      });
    return () => {
      turn++;
    };
  });
  return {
    get data() {
      return data;
    },
    get error() {
      return error;
    },
    get loading() {
      return loading;
    },
    /** There is an answer, good or bad. Panels that share a column wait for each other's, so none is pushed down. */
    get settled() {
      return data !== null || error !== null;
    },
  };
}
