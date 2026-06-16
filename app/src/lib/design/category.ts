import type { CategoryTag } from '../api/types';
const known = new Set([
  'inventory',
  'payroll',
  'rent',
  'software',
  'marketing',
  'utilities',
  'fees',
  'taxes',
  'insurance',
  'equipment',
  'other',
]);
/** Category colour, following the light or dark theme unless the owner chose their own. */
export const catColor = (c: CategoryTag) =>
  c.custom_colour ?? `var(--c-${known.has(c.colour_key) ? c.colour_key : 'other'})`;
