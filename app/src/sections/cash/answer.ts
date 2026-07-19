import type { CanPayAnswer } from '../../lib/api/types';

export const answers: Record<CanPayAnswer, { tone: 'ok' | 'unsure' | 'late' | 'wait'; icon: string; label: string }> = {
  yes: { tone: 'ok', icon: 'check', label: 'Yes' },
  tight: { tone: 'unsure', icon: 'clock', label: 'Tight' },
  no: { tone: 'late', icon: 'x', label: 'No' },
  unknown: { tone: 'wait', icon: 'gap', label: 'Cannot tell' },
};
