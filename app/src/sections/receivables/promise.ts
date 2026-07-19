import type { PromiseStatus } from '../../lib/api/types';

export const promiseLook: Record<
  PromiseStatus,
  { tone: 'ok' | 'wait' | 'unsure' | 'late'; icon: string; label: string }
> = {
  open: { tone: 'wait', icon: 'clock', label: 'Waiting' },
  kept: { tone: 'ok', icon: 'check', label: 'Kept' },
  broken: { tone: 'late', icon: 'gap', label: 'Missed' },
  canceled: { tone: 'unsure', icon: 'x', label: 'Withdrawn' },
};
