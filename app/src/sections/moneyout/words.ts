import type { BillFlag, BillStatus, BillSummary } from '../../lib/api/types';

type Tone = 'ok' | 'wait' | 'unsure' | 'late';
export const flagWords: Record<BillFlag, string> = {
  possible_duplicate: 'possible duplicate',
  paid_twice: 'paid twice',
  price_increase: 'price went up',
  new_surcharge: 'new surcharge',
  quantity_mismatch: 'quantity differs',
  credit_outstanding: 'credit owed to you',
  overdue: 'overdue',
  needs_confirmation: 'needs a check',
};
const status: Record<BillStatus, { tone: Tone; icon: string; label: string }> = {
  received: { tone: 'wait', icon: 'invoice', label: 'To review' },
  approved: { tone: 'ok', icon: 'check', label: 'Approved' },
  scheduled: { tone: 'wait', icon: 'clock', label: 'Scheduled' },
  partial: { tone: 'unsure', icon: 'gap', label: 'Part paid' },
  paid: { tone: 'ok', icon: 'check', label: 'Paid' },
  void: { tone: 'unsure', icon: 'x', label: 'Void' },
  disputed: { tone: 'unsure', icon: 'gap', label: 'Disputed' },
};
export const unpaid = (b: BillSummary) => !b.duplicate_of && !['paid', 'void'].includes(b.status);
export const billState = (b: BillSummary) =>
  b.duplicate_of
    ? { tone: 'wait' as Tone, icon: 'copy', label: 'Copy, not counted' }
    : unpaid(b) && b.flags.includes('overdue')
      ? { tone: 'late' as Tone, icon: 'clock', label: 'Overdue' }
      : status[b.status];
