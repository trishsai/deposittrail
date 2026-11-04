// Uses the installed Windows app the way an owner does, through its own window, and photographs it.
//
//   node tests/installed/windows.mjs <output folder> [port]
//
// Start the app with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port> and
// DEPOSITTRAIL_DATA_DIR set to an empty folder. With REOPENED=1 it expects the records to be there.
import { chromium } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [out = 'out', port = '9333'] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const results = {};
const say = (name, value) => {
  results[name] = value;
  console.log(`${name}: ${typeof value === 'object' ? JSON.stringify(value) : value}`);
};
const must = (ok, what) => {
  if (!ok) throw new Error(what);
};
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

async function attach() {
  for (const end = Date.now() + 60_000; ; await pause(250)) {
    try {
      const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
      const page = browser.contexts()[0]?.pages()[0];
      if (page) return { browser, page };
      await browser.close();
    } catch (e) {
      if (Date.now() > end) throw e;
    }
  }
}

const { browser, page } = await attach();
page.setDefaultTimeout(20_000);
const faults = [];
page.on('pageerror', (e) => faults.push(e.message));
page.on('console', (m) => m.type() === 'error' && faults.push(m.text()));

const button = (name) => page.getByRole('button', { name, exact: typeof name === 'string' });
const rail = (name) => page.getByRole('navigation', { name: 'Sections' }).getByRole('button', { name, exact: true });
const heading = () => page.getByRole('main').getByRole('heading', { level: 1 }).last();
const photo = (name) => page.screenshot({ path: join(out, `${name}.png`) });

try {
  // The window can be found before its page has loaded.
  await rail('Overview').or(button('Look around the sample bakery')).first().waitFor({ timeout: 60_000 });
  say('web view', await page.evaluate(() => navigator.userAgent.match(/Edg\/[\d.]+/)?.[0] ?? navigator.userAgent));
  say('address', page.url());

  if (process.env.REOPENED) {
    await rail('Overview').waitFor();
    must(!(await button('Look around the sample bakery').count()), 'The app asked for a new start');
    say('reopened with its records', (await heading().innerText()).trim());
  } else {
    const sample = button('Look around the sample bakery');
    await sample.waitFor();
    await pause(3000);
    await photo('welcome');
    const t = Date.now();
    await sample.click();
    await rail('Overview').waitFor({ timeout: 180_000 });
    say('sample loaded, seconds', (Date.now() - t) / 1000);

    // Time between frames while moving through every section. The machine has no graphics card.
    await page.evaluate(() => {
      window.__gaps = [];
      let last = performance.now();
      const tick = (now) => (window.__gaps.push(now - last), (last = now), requestAnimationFrame(tick));
      requestAnimationFrame(tick);
    });
    const sections = await page.getByRole('navigation', { name: 'Sections' }).getByRole('button').all();
    const names = [];
    for (const s of sections) names.push(await s.getAttribute('aria-label'));
    const lamp = names.splice(names.indexOf('Switch to dark'), 1)[0];
    must(names.length >= 10, `Only ${names.length} sections`);
    for (const theme of ['light', 'dark']) {
      if (theme === 'dark') {
        await button(lamp).click();
        await pause(2000);
        must((await page.evaluate(() => document.documentElement.dataset.theme)) === 'dark', 'Dark did not come on');
      }
      for (const name of names) {
        await rail(name).click();
        await pause(1800);
        const h = (await heading().innerText()).replace(/\s+/g, ' ').trim();
        must(h, `${name} has no heading`);
        const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
        must(over <= 0, `${name} is ${over} px wider than the window`);
        await photo(`${theme}-${name.toLowerCase().replaceAll(' ', '-')}`);
        if (theme === 'light') console.log(`  ${name}: ${h}`);
      }
    }
    const gaps = (await page.evaluate(() => window.__gaps)).sort((a, b) => a - b);
    say('time between frames, ms', {
      middle: +gaps[gaps.length >> 1].toFixed(1),
      '95th of 100': +gaps[Math.floor(gaps.length * 0.95)].toFixed(1),
      frames: gaps.length,
    });

    await page.keyboard.press('Control+k');
    await page.keyboard.type('Can we pay Cascade Flour on Friday?');
    await page.keyboard.press('Enter');
    const sheet = page.getByRole('dialog').last();
    await sheet.getByText('Cascade').first().waitFor();
    await pause(2500);
    await photo('dark-question');
    await page.keyboard.press('Escape');
  }
  must(!faults.length, `Errors in the window: ${faults.join(' | ')}`);
  say('errors in the window', 0);
} catch (e) {
  await photo('failed').catch(() => {});
  throw e;
} finally {
  writeFileSync(join(out, process.env.REOPENED ? 'reopened.json' : 'results.json'), JSON.stringify(results, null, 2));
  await browser.close();
}
