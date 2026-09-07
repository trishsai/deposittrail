/** File sizes, in the units a person sees in their file manager. */
export const gigabytes = (bytes: number) =>
  bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`;

const said: Record<string, string> = {
  'action.approve': 'AI suggestion accepted',
  'action.propose': 'AI suggestion made',
  'action.reject': 'AI suggestion turned down',
  'assumption.delete': 'Cash assumption removed',
  'assumption.save': 'Cash assumption changed',
  'backup.create': 'Backup made',
  'backup.restore': 'Backup restored',
  'bill.approve': 'Bill approved',
  'bill.unapprove': 'Bill approval undone',
  'bill.mark_duplicate': 'Bill marked as a copy',
  'bill.unmark_duplicate': 'Bill no longer marked as a copy',
  'business.create': 'Business created',
  'business.delete': 'Business deleted',
  'business.export': 'Everything exported',
  'business.update': 'Business details changed',
  'category.assign': 'Category changed',
  'category.create': 'Category added',
  'category.rule_delete': 'Category rule removed',
  'category.rule_save': 'Category rule saved',
  'category.update': 'Category edited',
  'chargeback.evidence_attach': 'Evidence attached to a dispute',
  'chargeback.evidence_detach': 'Evidence removed from a dispute',
  'chargeback.packet_export': 'Dispute packet exported',
  'exception.dismiss': 'Review item dismissed',
  'exception.note': 'Note kept on a review item',
  'exception.reopen': 'Review item reopened',
  'exception.resolve': 'Review item resolved',
  'exception.snooze': 'Review item snoozed',
  'fees.contract_set': 'Contract rates saved',
  'fees.offer_delete': 'Processor quote removed',
  'fees.offer_save': 'Processor quote saved',
  'import.commit': 'File imported',
  'import.row_decide': 'Decision on a row of a file',
  'import.row_undo': 'Decision on a row undone',
  'import.undo': 'Import undone',
  'match.approve': 'Match confirmed',
  'match.correct': 'Records linked by hand',
  'match.reject': 'Match rejected',
  'match.split': 'Match split',
  'match.undo': 'Match decision undone',
  'pdf.confirm_field': 'Value on a document checked',
  'promise.record': 'Payment promise recorded',
  'promise.update': 'Payment promise updated',
  'recurring.classify': 'Repeating charge reviewed',
  'recurring.contract_date': 'Renewal date saved',
  'reminder.export': 'Reminder draft exported',
  'reminder.save': 'Reminder draft saved',
  'rule.disable': 'Matching rule turned off',
  'rule.enable': 'Matching rule turned on',
  'rule.update': 'Matching rule edited',
  'scenario.delete': 'What-if deleted',
  'scenario.save': 'What-if saved',
  'settings.set': 'Setting changed',
};
/** What was done, in plain words. A new kind of entry reads "Fees: contract set" until it has its own. */
export const actionWords = (action: string) => {
  if (said[action]) return said[action];
  const [area = '', ...rest] = action.replaceAll('_', ' ').split('.');
  const text = rest.length ? `${area}: ${rest.join(' ')}` : area;
  return (text.charAt(0).toUpperCase() + text.slice(1)).replace(/^Pdf\b/, 'PDF').replace(/^Ai\b/, 'AI');
};
