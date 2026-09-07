// Takes every picture the site uses from a running interface and bridge.
//   node scripts/capture.mjs http://127.0.0.1:1436 http://127.0.0.1:7886
// Both must show the fictional sample business; the script refuses anything else.
// Point the bridge at a throwaway copy of the data: it previews an import.
// The interface is photographed as it is. Nothing is injected, hidden or retouched.
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, webkit } from 'playwright';
import sharp from 'sharp';
import { aim, visible } from '../src/camera.ts';

const [ui, bridge] = process.argv.slice(2);
if (!ui || !bridge) {
  console.error('usage: node scripts/capture.mjs <interface url> <bridge url>');
  process.exit(1);
}
const site = fileURLToPath(new URL('..', import.meta.url));
const out = join(site, 'public/shots');
const VIEW = { width: +(process.env.W || 1600), height: +(process.env.H || 1000) };
const DPR = 3;
const engine = process.env.ENGINE === 'chromium' ? chromium : webkit;

const call = async (op, args = {}) => {
  const r = await fetch(`${bridge}/call`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ op, args }),
  });
  if (!r.ok) throw new Error(`${op}: ${await r.text()}`);
  return r.json();
};
const businesses = await call('business_list');
if (businesses.length !== 1 || !businesses[0].is_sample)
  throw new Error('The bridge must hold the sample business and nothing else.');

const scratch = await mkdtemp(join(tmpdir(), 'dt-site-'));
// Three new, fictional bank lines, so the import screen has a file it has not seen.
const statement = join(scratch, 'checking-4417-december.csv');
await writeFile(
  statement,
  `Account Number,Post Date,Check,Description,Debit,Credit,Status,Balance
XXXXXX4417,12/18/2026,,SQUARE INC DEPOSIT 261218,,1210.44,Posted,29241.91
XXXXXX4417,12/18/2026,,CITY LIGHT UTILITY AUTOPAY,513.29,,Posted,28728.62
XXXXXX4417,12/18/2026,,STRIPE TRANSFER PO_1JSB20261217,,103.71,Posted,28832.33
`,
);

await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });
const shots = {};
const facts = {};
const rects = {};
let frameSize;

/** Writes AVIF and WebP at each width and records the picture's shape.
 *  The satin gradients show blocks below these qualities. */
async function write(name, theme, buffer, widths) {
  const meta = await sharp(buffer).metadata();
  const made = [...new Set(widths.map((w) => Math.min(w, meta.width)))];
  for (const w of made) {
    const img = sharp(buffer).resize({ width: w });
    await img.clone().avif({ quality: 70, effort: 6, chromaSubsampling: '4:4:4' }).toFile(`${out}/${name}-${theme}-${w}.avif`);
    await img.clone().webp({ quality: 86, effort: 5 }).toFile(`${out}/${name}-${theme}-${w}.webp`);
  }
  shots[name] = { widths: made, width: meta.width, height: meta.height };
}

const browser = await engine.launch();

for (const theme of ['light', 'dark']) {
  const context = await browser.newContext({ viewport: VIEW, deviceScaleFactor: DPR, colorScheme: theme });
  await context.addInitScript((t) => localStorage.setItem('dt-theme', t), theme);
  let page;
  // A fresh page for every screen: nothing left open, hovered or focused by the last one.
  const open = async (section) => {
    await page?.close();
    page = await context.newPage();
    page.setDefaultTimeout(15000);
    page.on('pageerror', (e) => console.warn('page error:', e.message));
    await page.goto(ui);
    await page.locator('.frame h1').first().waitFor();
    await page.waitForTimeout(600);
    if (section) await page.getByRole('button', { name: section, exact: true }).first().click();
    await settle();
  };
  const settle = async () => {
    await page.mouse.move(2, 2);
    await page.waitForTimeout(2600);
  };
  const box = async (locator) => {
    const b = await locator.first().boundingBox();
    if (!b) throw new Error(`Not on screen: ${locator}`);
    return b;
  };
  const union = async (...locators) => {
    const all = [];
    for (const l of locators) for (const el of await l.all()) all.push(await el.boundingBox());
    const boxes = all.filter(Boolean);
    if (!boxes.length) throw new Error(`Not on screen: ${locators}`);
    const x = Math.min(...boxes.map((b) => b.x));
    const y = Math.min(...boxes.map((b) => b.y));
    return {
      x,
      y,
      width: Math.max(...boxes.map((b) => b.x + b.width)) - x,
      height: Math.max(...boxes.map((b) => b.y + b.height)) - y,
    };
  };
  /** A clip held inside the viewport, with optional padding. */
  const inside = (b, pad = 0) => {
    const x = Math.max(0, b.x - pad);
    const y = Math.max(0, b.y - pad);
    return {
      x,
      y,
      width: Math.min(VIEW.width, b.x + b.width + pad) - x,
      height: Math.min(VIEW.height, b.y + b.height + pad) - y,
    };
  };
  const clip = async (name, b, widths, pad = 0) =>
    write(name, theme, await page.screenshot({ clip: inside(b, pad) }), widths);

  /** A panel clipped to what is written in it, so no crop is half empty. */
  const written = async (selector, max = Infinity) => {
    const b = await box(page.locator(selector));
    const c = await union(page.locator(`${selector} :is(h2, p, li, button, b, small)`));
    return { ...b, height: Math.min(max, b.height, c.y + c.height - b.y + 20) };
  };

  /** The whole app window, the sharp tile the camera zooms into, and a tight crop for phones. */
  const scene = async (name, target, focus, close) => {
    const frame = await box(page.locator('.frame'));
    frameSize = frame;
    await clip(name, frame, [824, 1412, 2118, 2824]);
    if (!focus) return;
    const f = await focus();
    const rect = {
      x: (f.x - frame.x) / frame.width,
      y: (f.y - frame.y) / frame.height,
      w: f.width / frame.width,
      h: f.height / frame.height,
    };
    const v = visible(aim(rect));
    const m = 0.02;
    const tile = { x: Math.max(0, v.x - m), y: Math.max(0, v.y - m) };
    tile.w = Math.min(1 - tile.x, v.w + 2 * m);
    tile.h = Math.min(1 - tile.y, v.h + 2 * m);
    const px = (r) => ({
      x: frame.x + r.x * frame.width,
      y: frame.y + r.y * frame.height,
      width: r.w * frame.width,
      height: r.h * frame.height,
    });
    await clip(`tile-${target}`, px(tile), [1400, 2600]);
    await clip(`crop-${target}`, px(v), [800, 1600]);
    await clip(`close-${target}`, close ? await close(f) : f, [720, 1200], 12);
    rects[target] = { focus: rect, tile };
  };

  // Overview and the money route.
  await open();
  facts.overview = (await page.locator('.frame h1').first().innerText()).replace(/\s+/g, ' ').trim();
  const fan = page.locator('[aria-label="Money route, from sale to bank"]');
  if (!(await fan.locator('.card.void').count()))
    throw new Error('The Overview route has no broken stage, so the site text about the break would be wrong.');
  await scene('overview', 'route', () => union(page.locator('.frame h1'), fan.locator('.card'), page.locator('.flank')).then(async (u) => {
    const f = await box(fan);
    return { ...u, height: Math.min(u.height, f.y + f.height - u.y + 24) };
  }), async (f) => {
    // A phone crop takes the whole statement too, rather than cutting it in half.
    const h = await box(page.locator('.frame h1'));
    const y = Math.min(h.y, f.y);
    const x = Math.min(h.x, f.x);
    return { x, y, width: Math.max(f.x + f.width, h.x + h.width) - x, height: f.y + f.height - y };
  });
  await clip('q-cash', await box(page.locator('.aside .panel', { hasText: 'Available cash' })), [480, 960]);
  if (theme === 'light') {
    const social = await page.screenshot({ clip: await box(page.locator('.frame')) });
    await sharp(social)
      .resize({ width: 1200, height: 630, fit: 'contain', background: '#bccacc' })
      .jpeg({ quality: 82, mozjpeg: true })
      .toFile(join(site, 'public/og.jpg'));
  }

  // Step 3: the money trail behind that route.
  await page.getByRole('button', { name: 'Follow the money' }).click();
  await settle();
  const sheet = () => page.locator('.sheet').last();
  const top = async (h) => {
    const b = await box(sheet());
    return { ...b, height: Math.min(b.height, h) };
  };
  await clip('step-follow', await top(600), [800, 1600]);

  // Step 4 and "which invoices": a deposit waiting for a decision.
  await open('Money in');
  await clip('q-money', await box(page.locator('.focal')), [480, 960]);
  await page.getByRole('button', { name: /^Deposit of \$[\d,.]+ needs a match/ }).first().click();
  await settle();
  await clip('step-decide', await top(700), [800, 1600]);
  const evidence = await union(sheet().getByRole('heading', { name: 'Evidence' }), sheet().getByRole('button', { name: /Approve suggestion/ }));
  const s = await box(sheet());
  await clip('q-invoices', { x: s.x + 24, y: evidence.y - 8, width: Math.min(s.width * 0.72, 1040), height: evidence.height + 24 }, [480, 960]);

  // Steps 1 and 2: the import screen and its column mapping. Nothing is committed.
  await open('Records and imports');
  await clip('step-drop', await box(page.locator('.frame')), [800, 1600]);
  await page.getByLabel('Path of a file on this computer').fill(statement);
  await page.getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('button', { name: 'Check the columns' }).click();
  await settle();
  await clip('step-read', await box(sheet()), [800, 1600]);

  await open('Fee X-ray');
  facts.fees = (await page.locator('.frame h1').first().innerText()).replace(/\s+/g, ' ').trim();
  await scene('fees', 'fees', () => union(page.locator('.frame h1'), page.locator('.say p'), page.locator('.stack .slab')), async (f) => {
    // The slabs stand behind the shelf, so the phone crop ends where its buttons begin.
    const band = await box(page.locator('.band'));
    return { ...f, height: Math.min(f.height, band.y - f.y - 14) };
  });
  await clip('q-fees', await written('.panel.watch'), [480, 960]);

  await open('Cash calendar');
  facts.cash = (await page.locator('.frame h1').first().innerText()).replace(/\s+/g, ' ').trim();
  const weeks = page.locator('[aria-label="Weeks ahead"]');
  if (!(await weeks.locator('.w.tight').count())) throw new Error('No tight week in the cash calendar.');
  await scene('cash', 'cash', async () => {
    const u = await union(page.locator('.frame h1'), weeks.locator('.tx'), page.locator('.focal .panel.ctl, .content .panel.ctl'));
    return u;
  });
  await clip('q-weeks', await union(weeks.locator('.tx')), [480, 960], 16);
  await page.getByLabel('Unpaid bill').selectOption({ index: 1 });
  await page.getByRole('button', { name: 'Check', exact: true }).click();
  await settle();
  await clip('q-friday', await box(page.locator('.aside .panel', { hasText: 'Can we pay this?' })), [480, 960]);

  await open('Receivables');
  await clip('q-late', await box(page.locator('.focal')), [480, 960]);
  await open('Money out');
  await clip('q-prices', await written('.aside', 420), [480, 960]);
  await open('Subscriptions');
  await clip('q-subs', await written('.panel.ups'), [480, 960]);
  await open('Disputes');
  await clip('q-packet', await box(page.locator('.panel.check')), [480, 960]);

  await context.close();
  console.log(`captured ${theme}`);
}
await browser.close();
await rm(scratch, { recursive: true, force: true });

const pct = (v) => `${(v * 100).toFixed(3)}%`;
const radius = 56;
await writeFile(
  join(site, 'src/shots.css'),
  `/* Written by scripts/capture.mjs. */
:root {
  --shot-ratio: ${(frameSize.width / frameSize.height).toFixed(5)};
  --shot-rx: ${pct(radius / frameSize.width)};
  --shot-ry: ${pct(radius / frameSize.height)};
}
${Object.entries(rects)
  .map(([n, { tile }]) => `.tile-${n} {\n  left: ${pct(tile.x)};\n  top: ${pct(tile.y)};\n  width: ${pct(tile.w)};\n  height: ${pct(tile.h)};\n}`)
  .join('\n')}
`,
);
await writeFile(join(site, 'src/shots.json'), JSON.stringify({ facts, rects, shots }, null, 1) + '\n');
console.log(facts);
