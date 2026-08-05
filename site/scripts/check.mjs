// Checks the built site and takes frames to look at: npm run build && npm run check -- [folder]
import { mkdir, readdir, readFile, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { brotliCompressSync, gzipSync } from 'node:zlib';
import { chromium, webkit } from 'playwright';
import { preview } from 'vite';

const out = process.argv[2] || join(tmpdir(), 'dt-site-frames');
await mkdir(out, { recursive: true });
const server = await preview({ configFile: new URL('../vite.config.ts', import.meta.url).pathname });
const url = server.resolvedUrls.local[0];
let failed = 0;
const check = (ok, what) => {
  if (!ok) failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
};

// Script and style, compressed.
const dist = new URL('../dist/', import.meta.url).pathname;
const code = ['head.js', ...(await readdir(join(dist, 'assets'))).filter((f) => /\.(js|css)$/.test(f)).map((f) => `assets/${f}`)];
let gz = 0;
let br = 0;
for (const f of code) {
  const b = await readFile(join(dist, f));
  gz += gzipSync(b, { level: 9 }).length;
  br += brotliCompressSync(b).length;
}
check(gz < 60_000, `script and style: ${(gz / 1e3).toFixed(1)} kB gzip, ${(br / 1e3).toFixed(1)} kB brotli (budget 60)`);

const sizes = [
  [1440, 900],
  [1024, 768],
  [768, 1024],
  [390, 844],
];
for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  for (const [width, height] of sizes) {
    for (const theme of ['light', 'dark']) {
      const name = `${engine.name()} ${width} ${theme}`;
      const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, colorScheme: theme });
      const page = await context.newPage();
      page.setDefaultTimeout(180000);
      const problems = [];
      const loaded = [];
      page.on('pageerror', (e) => problems.push(e.message));
      // The screenshot tool adds a stylesheet of its own in WebKit, which the policy rightly refuses.
      let shooting = false;
      page.on('console', (m) => {
        if (shooting && /apply a stylesheet/.test(m.text())) return;
        if (['error', 'warning'].includes(m.type())) problems.push(m.text());
      });
      page.on('requestfinished', (r) => loaded.push(r));
      page.on('requestfailed', (r) => problems.push(`failed: ${r.url()}`));
      if (engine === chromium)
        await page.addInitScript(() => {
          window.shift = 0;
          new PerformanceObserver((l) => {
            for (const e of l.getEntries()) if (!e.hadRecentInput) window.shift += e.value;
          }).observe({ type: 'layout-shift', buffered: true });
        });
      // The first view: everything asked for before the page's load event.
      await page.goto(url, { waitUntil: 'load' });
      const early = loaded.slice();
      await page.waitForTimeout(1500);
      let bytes = 0;
      for (const r of early) {
        const file = new URL(r.url()).pathname.slice(1) || 'index.html';
        const raw = await readFile(join(dist, file));
        bytes += /\.(html|js|css|svg)$/.test(file) ? gzipSync(raw).length : raw.length;
      }
      const images = early.map((r) => r.url().split('/').pop()).filter((f) => /\.(avif|webp)$/.test(f));
      if (width >= 1024)
        check(bytes < 400_000, `${name}: first view ${(bytes / 1e3).toFixed(0)} kB (${images.join(', ')})`);
      else console.log(`    ${name}: first view ${(bytes / 1e3).toFixed(0)} kB (${images.join(', ')})`);
      const outside = loaded.filter((r) => !r.url().startsWith(url) && !r.url().startsWith('data:'));
      check(!outside.length, `${name}: no requests to anywhere else`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      check(over <= 0, `${name}: no sideways scroll (${over})`);

      const tag = `${engine.name()}-${width}-${theme}`;
      const snap = async (opts) => {
        shooting = true;
        await page.screenshot(opts);
        await page.waitForTimeout(150);
        shooting = false;
      };
      const shot = (n) => snap({ path: join(out, `${tag}-${n}.png`) });
      const camera = await page.evaluate(() => getComputedStyle(document.querySelector('.lens')).display !== 'none');
      await shot('0');
      if (camera) {
        const travel = await page.evaluate(
          () => document.querySelector('.journey').offsetHeight - document.querySelector('.stage').offsetHeight,
        );
        // Mid-move and at rest, in turn.
        for (const [n, at] of [['1a', 0.125], ['1', 0.25], ['2a', 0.375], ['2', 0.5], ['3a', 0.625], ['3', 0.75], ['4a', 0.875], ['4', 1]]) {
          await page.evaluate((y) => scrollTo(0, y), travel * at);
          await page.waitForTimeout(900);
          await shot(n);
        }
      }
      const total = await page.evaluate(() => document.documentElement.scrollHeight);
      for (let y = 0; y < total; y += height * 0.8) {
        await page.evaluate((v) => scrollTo(0, v), y);
        await page.waitForTimeout(60);
      }
      await page.waitForTimeout(800);
      const broken = await page.evaluate(() =>
        [...document.images].filter((i) => i.offsetParent && (!i.complete || !i.naturalWidth)).map((i) => i.currentSrc || i.outerHTML),
      );
      check(!broken.length, `${name}: every picture on screen loaded ${broken.join(' ')}`);
      await page.evaluate(() => scrollTo(0, 0));
      await page.waitForTimeout(700);
      await snap({ path: join(out, `${tag}-full.png`), fullPage: true });
      if (engine === chromium) {
        const shift = await page.evaluate(() => window.shift);
        check(shift < 0.02, `${name}: layout shift ${shift.toFixed(3)}`);
      }
      check(!problems.length, `${name}: no errors ${problems.join(' | ')}`);
      await context.close();
    }
  }

  // Reduced motion and no script both get the plain sequence.
  for (const [label, opts] of [
    ['reduced motion', { reducedMotion: 'reduce' }],
    ['no script', { javaScriptEnabled: false }],
  ]) {
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, ...opts });
    const page = await context.newPage();
    await page.goto(url);
    const state = await page.evaluate(() => ({
      lens: getComputedStyle(document.querySelector('.lens')).display,
      crops: [...document.querySelectorAll('.crop')].filter((c) => c.offsetHeight > 100 || getComputedStyle(c).display !== 'none').length,
    }));
    check(state.lens === 'none' && state.crops === 3, `${engine.name()} ${label}: plain sequence with three crops`);
    for (let y = 0; y < 12000; y += 700) await page.mouse.wheel(0, 700);
    await page.waitForTimeout(800);
    await page.screenshot({ path: join(out, `${engine.name()}-${label.replace(' ', '-')}.png`), fullPage: true });
    await context.close();
  }

  // Keyboard: the first stops of the tab order, and a tour stop reached and opened.
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.setDefaultTimeout(180000);
  await page.goto(url);
  await page.waitForTimeout(500);
  const tab = engine === webkit ? 'Alt+Tab' : 'Tab';
  const seen = [];
  for (let i = 0; i < 16; i++) {
    await page.keyboard.press(tab);
    seen.push(await page.evaluate(() => (document.activeElement.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 24)));
  }
  check(seen[0] === 'Skip to the content' && seen.includes('Fee X-ray'), `${engine.name()} keyboard: ${seen.join(' > ')}`);
  await page.getByRole('button', { name: 'Fee X-ray' }).focus();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(1800);
  const current = await page.evaluate(() => document.querySelector('.dots [aria-current]')?.textContent);
  check(current === 'Fee X-ray', `${engine.name()} keyboard: Enter on a stop goes there (${current})`);
  await page.screenshot({ path: join(out, `${engine.name()}-keyboard.png`) });
  await page.locator('.asks a').first().focus();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  check(await page.locator('.peek[open]').count(), `${engine.name()} keyboard: a question opens its picture`);
  await page.screenshot({ path: join(out, `${engine.name()}-peek.png`) });
  await page.keyboard.press('Escape');
  check(!(await page.locator('.peek[open]').count()), `${engine.name()} keyboard: Escape closes it`);

  for (const d of ['getting-started', 'import-formats', 'privacy', 'how-matching-works']) {
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 900 });
      const r = await page.goto(`${url}docs/${d}.html`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      check(r.ok() && over <= 0, `${engine.name()} docs/${d} at ${width}`);
      await page.screenshot({ path: join(out, `${engine.name()}-doc-${d}-${width}.png`) });
    }
  }
  await page.goto(`${url}404.html`);
  await page.screenshot({ path: join(out, `${engine.name()}-404.png`) });

  // Frame times while the camera moves.
  const fps = await browser.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });
  await fps.goto(url);
  await fps.waitForTimeout(2000);
  const times = await fps.evaluate(
    () =>
      new Promise((done) => {
        const travel = document.querySelector('.journey').offsetHeight - innerHeight;
        const gaps = [];
        let start = 0;
        let last = 0;
        const step = (t) => {
          start ||= t;
          if (last) gaps.push(t - last);
          last = t;
          const p = (t - start) / 6000;
          scrollTo(0, travel * Math.min(1, p));
          if (p < 1) requestAnimationFrame(step);
          else done(gaps.sort((a, b) => a - b));
        };
        requestAnimationFrame(step);
      }),
  );
  console.log(
    `    ${engine.name()} scroll: ${times.length} frames, median ${times[times.length >> 1].toFixed(1)} ms, 95th ${times[Math.floor(times.length * 0.95)].toFixed(1)} ms, over 25 ms ${times.filter((t) => t > 25).length} (headless)`,
  );
  await browser.close();
}
const total = async (d) => (await Promise.all((await readdir(d, { recursive: true })).map(async (f) => (await stat(join(d, f))).size))).reduce((a, b) => a + b, 0);
console.log(`    whole site on disk: ${((await total(dist)) / 1e6).toFixed(1)} MB; frames in ${out}`);
await new Promise((r) => server.httpServer.close(r));
console.log(failed ? `${failed} checks failed` : 'all checks passed');
process.exit(failed ? 1 : 0);
