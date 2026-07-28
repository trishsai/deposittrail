/** File sizes, in the units a person sees in their file manager. */
export const gigabytes = (bytes: number) =>
  bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`;

/** "fees.contract_set" reads "Fees: contract set". */
export const actionWords = (action: string) => {
  const [area = '', ...rest] = action.replaceAll('_', ' ').split('.');
  const text = rest.length ? `${area}: ${rest.join(' ')}` : area;
  return (text.charAt(0).toUpperCase() + text.slice(1)).replace(/^Pdf\b/, 'PDF').replace(/^Ai\b/, 'AI');
};
