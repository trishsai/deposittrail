/** The light a spending category throws on the window.
 *
 *  Only hue and strength come from the category. Lightness is fixed by role in light.css, so every
 *  category keeps the same contrast and none looks louder than another. The second hue is a
 *  neighbour of the first, leaning toward the blue the shadows keep, and the third is halfway from
 *  there to that blue, so the colours always run into one another. Warm colours take the way a sunset
 *  does, through coral and mauve: straight across the wheel from blue they would turn to mud.
 *  Dark gold reads as olive, so the deep controls take a hue pulled toward bronze. */
const BLUE = 232;
const LEAN = 38;

function fromHex(hex: string): [number, number] {
  const n = parseInt(hex.length === 4 ? hex.slice(1).replace(/./g, '$&$&') : hex.slice(1, 7), 16);
  const lin = [16, 8, 0].map((s) => {
    const v = ((n >> s) & 255) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  const [r, g, b] = lin;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b),
    m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b),
    s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [Math.hypot(A, B), ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360];
}

/** Chroma and hue of a category colour, which is a `var(--c-…)` token or the owner's own hex. */
function read(color: string): [number, number] {
  const token = color.match(/^var\((--[\w-]+)\)$/)?.[1];
  const value = token ? getComputedStyle(document.documentElement).getPropertyValue(token).trim() : color;
  const ok = value.match(/^oklch\(\s*[\d.]+%?\s+([\d.]+)\s+([\d.]+)/);
  if (ok) return [Number(ok[1]), Number(ok[2])];
  return /^#([\da-f]{3}|[\da-f]{6})/i.test(value) ? fromHex(value) : [0, BLUE];
}

export function lightOf(color: string | null): string {
  if (!color) return '';
  const [chroma, h] = read(color);
  const warm = h > 15 && h < 115;
  const toward = warm ? BLUE - 360 - h : ((BLUE - h + 540) % 360) - 180;
  const second = h + Math.sign(toward) * Math.min(LEAN, Math.abs(toward));
  const third = second + (h + toward - second) / 2;
  const deep = h > 60 && h < 125 ? 60 + (h - 60) * 0.35 : h;
  const strength = Math.min(1, chroma / 0.1).toFixed(2);
  const hue = (n: number) => ((n + 360) % 360).toFixed(0);
  return `--cat:${color};--h:${hue(h)};--h2:${hue(second)};--h3:${hue(third)};--hd:${hue(deep)};--k:${strength}`;
}
