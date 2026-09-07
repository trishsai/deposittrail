import type { FigureValue, Money } from './api/types';

/** Display only. Amounts are computed in Rust and arrive as integer minor units. */
const MINUS = '\u2212';

/** Building an Intl formatter is slow in WebKit, so each one is made once. */
function once<T>(make: (key: string) => T) {
  const made = new Map<string, T>();
  return (key: string): T => {
    let v = made.get(key);
    if (v === undefined) made.set(key, (v = make(key)));
    return v;
  };
}
const exponent = once(
  (currency) =>
    new Intl.NumberFormat('en-US', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits ?? 2,
);
const amounts = once((key) => {
  const [currency, digits] = key.split(':') as [string, string];
  return new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency,
    minimumFractionDigits: +digits,
    maximumFractionDigits: +digits,
  });
});
const dates = once((key) => new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', ...JSON.parse(key) }));
const stamps = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' });

/** `$2,119.12`. With `whole`, cents are dropped only for display in small tiles. */
export function money(m: Money, o: { whole?: boolean; sign?: boolean } = {}): string {
  const digits = exponent(m.currency);
  const text = amounts(`${m.currency}:${o.whole ? 0 : digits}`).format(Math.abs(m.minor) / 10 ** digits);
  return (m.minor < 0 ? MINUS : o.sign && m.minor > 0 ? '+' : '') + text;
}
/** Axis label in thousands: `45k`, `2.5k`, `0`. */
export function axis(minor: number, currency = 'USD'): string {
  const v = minor / 10 ** exponent(currency);
  if (Math.abs(v) < 1000) return String(Math.round(v));
  const k = v / 1000;
  return (Math.abs(k) >= 10 ? Math.round(k) : +k.toFixed(1)) + 'k';
}
/** Parts per million as a percentage: 30800 is `3.08%`. */
export const percent = (ppm: number, digits = 2) => (ppm / 1e4).toFixed(digits).replace(/^-/, MINUS) + '%';
const whole = new Intl.NumberFormat('en-US');
export const count = (n: number) => whole.format(n);
export const plural = (n: number, one: string, many = one + 's') => `${count(n)} ${n === 1 ? one : many}`;

/** A moment is shown on the viewer's own calendar: 7:04 UTC on the 26th is still the 25th in Los Angeles. */
const local = (iso: string) => {
  if (iso.length <= 10) return iso;
  const t = new Date(iso);
  return new Date(t.getTime() - t.getTimezoneOffset() * 6e4).toISOString();
};
const parse = (iso: string) => new Date(iso.slice(0, 10) + 'T00:00:00Z');
/** A month and its day stay on one line: `Dec 14` never breaks before the 14. */
export const together = (text: string) =>
  text.replace(/\b(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) (?=\d)/g, '$1\u00a0');
const dateParts = (key: string) => (iso: string) => together(dates(key).format(parse(iso)));
const short = dateParts('{"month":"short","day":"numeric"}'),
  long = dateParts('{"month":"short","day":"numeric","year":"numeric"}');
/** `Dec 14`, or `Dec 14, 2025` when the year differs from the reference date. */
export const day = (at: string, asOf?: string) => {
  const iso = local(at);
  return asOf && asOf.slice(0, 4) !== iso.slice(0, 4) ? long(iso) : short(iso);
};
export const weekday = dateParts('{"weekday":"long"}');
export const monthName = dateParts('{"month":"long"}');
export const days = (from: string, to: string) => Math.round((parse(to).getTime() - parse(from).getTime()) / 864e5);
/** `Dec 28 – Jan 3`, `Dec 14 – 20`. */
export const span = (a: string, b: string) =>
  a.slice(0, 7) === b.slice(0, 7) ? `${day(a)} – ${+b.slice(8, 10)}` : `${day(a)} – ${day(b)}`;
/** A UTC timestamp in the viewer's own time zone. */
export const stamp = (utc: string) => together(stamps.format(new Date(utc)));

/** Keeps names like `INV-1055` on one line: a plain hyphen lets the browser break them. */
export const unbroken = (s: string) => together(s.replaceAll('-', '\u2011'));

export function figure(v: FigureValue): string {
  switch (v.type) {
    case 'money':
      return money(v.money, { whole: v.money.minor % 100 === 0 || Math.abs(v.money.minor) >= 100_000 });
    case 'text':
      return v.text;
    case 'ppm':
      return percent(v.ppm);
    case 'count':
      return count(v.count);
    case 'date':
      return day(v.date);
  }
}

/** Calendar steps on ISO dates. Money is never computed here. */
export const addDays = (iso: string, n: number) =>
  new Date(parse(iso).getTime() + n * 864e5).toISOString().slice(0, 10);
export const mondayOf = (iso: string) => addDays(iso, -((parse(iso).getUTCDay() + 6) % 7));
/** A unit price in millionths of a major unit: 647727 is `$0.6477`. `digits` keeps prices that are compared alike. */
export const unitPrice = (micro: number, currency = 'USD', digits = 2) =>
  new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency,
    minimumFractionDigits: digits,
    maximumFractionDigits: 4,
  }).format(micro / 1e6);
export const quantity = (micro: number) => (micro / 1e6).toLocaleString('en-US', { maximumFractionDigits: 2 });
/** A minor-unit amount as plain digits, for putting back into an input. */
export const amountText = (minor: number, currency: string) => {
  const digits = exponent(currency);
  return (minor / 10 ** digits).toFixed(digits);
};

/** What the owner typed, in minor units, or `null` when it is not an amount. */
export const parseAmount = (text: string, currency = 'USD') => {
  const digits = exponent(currency);
  const m = text.replace(/[\s,$]/g, '').match(/^(\d{1,12})(?:\.(\d*))?$/);
  if (!m || (m[2]?.length ?? 0) > digits) return null;
  return Number(m[1] + (m[2] ?? '').padEnd(digits, '0'));
};

/** What to change about an amount or a date as typed; nothing while the field is blank or fine. */
export const amountFault = (text: string, currency = 'USD', zero = false) => {
  if (!text.trim()) return '';
  const minor = parseAmount(text, currency);
  if (minor == null) return `Type an amount such as ${exponent(currency) ? '450.00' : '450'}.`;
  return minor || zero ? '' : 'Type an amount above zero.';
};
export const dateFault = (iso: string, from: string, to = '', asOf = from) =>
  iso && iso < from
    ? `Choose ${day(from, asOf)} or later.`
    : iso && to && iso > to
      ? `Choose ${day(to, asOf)} or earlier.`
      : '';

/** Engine sentences carry ISO dates; on screen a date is written in words. */
export const words = (text: string, asOf?: string) =>
  text.replace(/\b\d{4}-\d{2}-\d{2}\b/g, (d) => day(d, asOf)).replace(/(^|[\s(])-(?=\p{Sc}\d)/gu, '$1−');
