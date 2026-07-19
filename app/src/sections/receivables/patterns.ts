import { call } from '../../lib/api/client';
import type { CustomerDetail } from '../../lib/api/types';

/** Customer details for the rows in view, asked for once per data version. */
const cache = new Map<string, Promise<CustomerDetail>>();
export function customer(business_id: number, id: number, version: number) {
  const key = `${business_id}:${version}:${id}`;
  let p = cache.get(key);
  if (!p) {
    cache.set(key, (p = call('customer_get', { business_id, id })));
    p.catch(() => cache.delete(key));
    if (cache.size > 200) cache.delete(cache.keys().next().value!);
  }
  return p;
}
