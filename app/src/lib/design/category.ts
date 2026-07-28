import type { CategoryTag } from '../api/types';
/** The colour keys that stay readable in both themes. */
export const palette = [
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
];
/** Category colour, following the light or dark theme unless the owner chose their own. */
export const catColor = (c: Pick<CategoryTag, 'colour_key' | 'custom_colour'>) =>
  c.custom_colour ?? `var(--c-${palette.includes(c.colour_key) ? c.colour_key : 'other'})`;
