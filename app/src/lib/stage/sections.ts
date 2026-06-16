import type { Component } from 'svelte';
export interface SectionDef {
  id: string;
  label: string;
  icon: string;
  load: () => Promise<{ default: Component<any> }>;
}
/** Every workspace is its own chunk. Hovering or focusing its rail button starts the download. */
export const sections: SectionDef[] = [
  { id: 'home', label: 'Overview', icon: 'home', load: () => import('../../sections/home/Home.svelte') },
  { id: 'in', label: 'Money in', icon: 'moneyin', load: () => import('../../sections/moneyin/MoneyIn.svelte') },
  { id: 'out', label: 'Money out', icon: 'moneyout', load: () => import('../../sections/moneyout/MoneyOut.svelte') },
  { id: 'cash', label: 'Cash calendar', icon: 'calendar', load: () => import('../../sections/cash/Cash.svelte') },
  { id: 'fees', label: 'Fee X-ray', icon: 'fees', load: () => import('../../sections/fees/Fees.svelte') },
  {
    id: 'recv',
    label: 'Receivables',
    icon: 'invoice',
    load: () => import('../../sections/receivables/Receivables.svelte'),
  },
  {
    id: 'subs',
    label: 'Subscriptions',
    icon: 'repeat',
    load: () => import('../../sections/subscriptions/Subscriptions.svelte'),
  },
  { id: 'disp', label: 'Disputes', icon: 'dispute', load: () => import('../../sections/disputes/Disputes.svelte') },
  {
    id: 'records',
    label: 'Records and imports',
    icon: 'records',
    load: () => import('../../sections/records/Records.svelte'),
  },
  { id: 'settings', label: 'Settings', icon: 'gear', load: () => import('../../sections/settings/Settings.svelte') },
];
