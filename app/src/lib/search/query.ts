/** Reads a typed date: `2026-12-14`, `Dec 14`, `14 December` or `Dec 14 2025`. Without a year
 *  it means the latest such day on or before the business's own today. */
const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];

export function typedDate(text: string, asOf: string): string | null {
  const t = text.trim().toLowerCase();
  let y: number | undefined, m: number, d: number;
  const iso = t.match(/^(\d{4})-(\d{1,2})-(\d{1,2})$/);
  const md = t.match(/^([a-z]{3,9})\.? (\d{1,2})(?:,? (\d{4}))?$/);
  const dm = t.match(/^(\d{1,2}) ([a-z]{3,9})\.?(?:,? (\d{4}))?$/);
  if (iso) [y, m, d] = [+iso[1]!, +iso[2]!, +iso[3]!];
  else if (md || dm) {
    const word = md ? md[1]! : dm![2]!;
    m = MONTHS.indexOf(word.slice(0, 3)) + 1;
    d = +(md ? md[2]! : dm![1]!);
    const year = md ? md[3] : dm![3];
    y = year ? +year : undefined;
  } else return null;
  if (!m || d < 1 || d > 31) return null;
  const at = (year: number) => `${year}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
  if (y === undefined) y = at(+asOf.slice(0, 4)) > asOf ? +asOf.slice(0, 4) - 1 : +asOf.slice(0, 4);
  const out = at(y);
  const check = new Date(out + 'T00:00:00Z');
  return !Number.isNaN(check.getTime()) && check.toISOString().startsWith(out) ? out : null;
}

const ASKING =
  /^(who|what|when|where|why|how|which|can|could|do|does|did|is|are|am|was|were|will|would|should|has|have|if)\b/i;
/** A few words can be put to the investigator; a question is offered there before any record. */
export function asking(text: string): 'question' | 'maybe' | null {
  const q = text.trim();
  if (q.split(/\s+/).length < 3) return null;
  return q.endsWith('?') || ASKING.test(q) ? 'question' : 'maybe';
}
