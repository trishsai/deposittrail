// Rough handling: what happens when things are stopped, killed, hurried or made strange.
import { closeSync, openSync, readdirSync, statSync, writeFileSync, writeSync } from 'node:fs';
import { join } from 'node:path';
import { addFile, expect, ownBusiness, preview, sample, test, type App } from './support/test';

const SECTIONS = [
  'Money in',
  'Money out',
  'Cash calendar',
  'Fee X-ray',
  'Receivables',
  'Subscriptions',
  'Disputes',
  'Records and imports',
  'Settings',
  'Overview',
];

/** A bank file of `rows` lines, written beside the database the test is using. */
function bankFile(dir: string, rows: number, pad = ''): string {
  const path = join(dir, `bank-${rows}.csv`);
  const out = openSync(path, 'w');
  writeSync(out, 'Post Date,Description,Debit,Credit\n');
  let block = '';
  for (let i = 0; i < rows; i++) {
    block += `12/${String(1 + (i % 17)).padStart(2, '0')}/2026,CARD PURCHASE ${i}${pad},${1 + (i % 900)}.00,\n`;
    if (i % 2000 === 1999) {
      writeSync(out, block);
      block = '';
    }
  }
  writeSync(out, block);
  closeSync(out);
  return path;
}

const transactions = async (bridge: any) => {
  const business = (await bridge.call('business_list'))[0];
  const detail = await bridge.call('business_get', { business_id: business.id });
  return detail.counts.find((c: any) => c.label === 'Bank transactions')?.count ?? 0;
};

/** Every section opens, states something, and nothing runs off the side. */
async function walk(app: App) {
  for (const name of SECTIONS) {
    await app.rail(name).click();
    await expect(app.rail(name)).toHaveAttribute('aria-current', 'page');
    await app.settled();
    await expect(app.heading, name).toHaveText(/\S/);
    const wide = await app.page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    expect(wide, `${name} is wider than the window`).toBeLessThanOrEqual(0);
  }
}

test.describe('an import that does not finish', () => {
  test.use({ data: 'empty' });
  const ROWS = 150_000;

  test('stopped by the owner: nothing is kept, and it can be run again', async ({ app, bridge, page }) => {
    test.setTimeout(400_000);
    await ownBusiness(app, 'Stopped');
    await addFile(app, bankFile(bridge.dir, ROWS));
    const go = await preview(app);
    await expect(go).toBeEnabled({ timeout: 180_000 });
    // Stop is on screen before the engine has answered with the job it started.
    await page.route('**/call', async (route) => {
      if (route.request().postData()?.includes('"import_commit"')) await new Promise((r) => setTimeout(r, 1500));
      await route.continue();
    });
    await go.click();
    await app.button('Stop', app.sheet).click();
    await expect(app.sheet.getByRole('alert')).toBeVisible({ timeout: 90_000 });
    expect(await transactions(bridge)).toBe(0);
    await app.button(/^Import [\d,]+ rows$/, app.sheet).click();
    await expect.poll(() => transactions(bridge), { timeout: 300_000 }).toBe(ROWS);
    await expect(page.getByRole('dialog')).toHaveCount(1);
  });

  test('the engine killed half way: nothing is half imported', async ({ app, bridge, page }) => {
    test.setTimeout(400_000);
    await ownBusiness(app, 'Killed');
    const file = bankFile(bridge.dir, ROWS);
    await addFile(app, file);
    const go = await preview(app);
    await expect(go).toBeEnabled({ timeout: 180_000 });
    await go.click();
    await expect(app.sheet.getByRole('status').filter({ hasText: /of [\d,]+/ })).toBeVisible({ timeout: 90_000 });
    await bridge.kill();
    await expect(app.sheet.getByRole('alert')).toBeVisible({ timeout: 60_000 });
    await bridge.start();
    expect(await transactions(bridge)).toBe(0);
    await page.reload();
    await app.settled();
    await addFile(app, file);
    const again = await preview(app);
    await expect(again).toBeEnabled({ timeout: 180_000 });
    await again.click();
    await expect.poll(() => transactions(bridge), { timeout: 300_000 }).toBe(ROWS);
    // The refused calls while it was down are the point of the test.
    app.faults.length = 0;
  });
});

test('a sheet closed while it is still opening can be opened again', async ({ app, page }) => {
  await app.open();
  const opener = app.button('Follow the money');
  for (let i = 0; i < 8; i++) {
    await opener.click();
    await expect(app.sheet).toBeVisible();
    // Escape while it is still unfolding.
    await page.keyboard.press('Escape');
  }
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await opener.click();
  await expect(app.sheet.getByRole('heading', { level: 1 })).toContainText('has no record of it');
  await app.closeSheets();
  await expect(opener).toBeFocused();
});

test('a busy computer never makes the gauge show a wrong share', async ({ app, page }) => {
  // When the page is held up, a frame can carry a time from before the animation was asked for.
  await page.addInitScript(() => {
    const seen: string[] = ((window as unknown as { shares: string[] }).shares = []);
    const frame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (draw) =>
      frame((t) => {
        draw(t - 400);
        const share = document.querySelector('main .v.num')?.textContent;
        if (share && share !== seen.at(-1)) seen.push(share);
      });
  });
  await app.open();
  const share = page.getByRole('main').locator('.v.num');
  for (let i = 0; i < 2; i++) {
    await app.go('Money in');
    await app.go('Overview');
    await expect(share).toHaveText('79%');
  }
  const shares = await page.evaluate(() => (window as unknown as { shares: string[] }).shares.map(parseFloat));
  expect(shares.length).toBeGreaterThan(5);
  expect(Math.min(...shares)).toBe(0);
  expect(Math.max(...shares)).toBeLessThanOrEqual(100);
});

test('thirty quick presses on the rail, then ten on the theme', async ({ app, page }) => {
  await app.open();
  for (let i = 0; i < 30; i++) await app.rail(SECTIONS[(i * 7) % SECTIONS.length]!).click({ delay: 0 });
  const last = SECTIONS[(29 * 7) % SECTIONS.length]!;
  await expect(app.rail(last)).toHaveAttribute('aria-current', 'page');
  await app.settled();
  await expect(app.main).toHaveCount(1);
  for (let i = 0; i < 10; i++) await app.button(/^Switch to (dark|light)$/).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect(app.button('Switch to dark')).toBeVisible();
  await app.go('Overview');
});

test.describe('unusual businesses', () => {
  test.use({ data: 'empty' });

  test('an empty business in every section', async ({ app }) => {
    await ownBusiness(app, 'Nothing Yet');
    await walk(app);
  });

  test('one row', async ({ app, bridge }) => {
    await ownBusiness(app, 'One Row');
    const path = join(bridge.dir, 'one.csv');
    writeFileSync(path, 'Post Date,Description,Amount,Balance\n12/15/2026,ONLY LINE,25.00,25.00\n');
    await addFile(app, path);
    await (await preview(app)).click();
    await app.button('Done', app.sheet).click();
    await walk(app);
    await expect(app.main).toContainText('$25');
  });

  test('very long names, millions, nothing and less than nothing', async ({ app, bridge }) => {
    const long = 'The Extraordinarily Long Named Cooperative Bakery and Provisions Company';
    await ownBusiness(app, long.slice(0, 80));
    const path = join(bridge.dir, 'large.csv');
    const vendor = 'SUPPLIER WITH A NAME THAT NEVER SEEMS TO END '.repeat(6).trim();
    writeFileSync(
      path,
      [
        'Post Date,Description,Amount,Balance',
        `12/13/2026,${vendor},123456789.12,123456789.12`,
        `12/14/2026,${'UNBROKEN'.repeat(30)},-98765432.10,24691357.02`,
        '12/15/2026,ZERO LINE,0.00,24691357.02',
        '12/16/2026,WENT UNDER,-24691400.00,-42.98',
        '',
      ].join('\n'),
    );
    await addFile(app, path);
    await (await preview(app)).click();
    await expect(app.sheet).toContainText(/Bank transactions\s*0 → [34]/);
    await app.button('Done', app.sheet).click();
    await walk(app);
    await expect(app.main).toContainText('−$4');
  });
});

test.describe('files that are wrong', () => {
  test.use({ data: 'empty' });

  for (const name of readdirSync(sample('malformed'))) {
    test(name, async ({ app, bridge }) => {
      await ownBusiness(app, 'Careful');
      await addFile(app, sample(`malformed/${name}`));
      await expect(app.sheet).not.toContainText('Reading the file');
      const said = await app.sheet.innerText();
      // Either it says why it cannot be read, or it shows what it understood before anything is saved.
      expect(said.length).toBeGreaterThan(40);
      expect(await transactions(bridge)).toBe(0);
      await app.closeSheets();
      // A refusal is an answer, not a fault in the page.
      app.faults.splice(0, app.faults.length, ...app.faults.filter((f) => !/^4\d\d /.test(f)));
    });
  }
});

test.describe('a 200 MB file', () => {
  test.use({ data: 'empty' });

  test('is read, or refused in words, without the page failing', async ({ app, bridge }) => {
    test.skip(!process.env.DT_BIG, 'set DT_BIG=1: writes 200 MB and takes minutes');
    test.setTimeout(900_000);
    await ownBusiness(app, 'Large');
    const path = bankFile(bridge.dir, 1_150_000, ` ${'X'.repeat(140)}`);
    expect(statSync(path).size).toBeGreaterThan(200_000_000);
    await addFile(app, path);
    await expect(app.sheet).toContainText('rows', { timeout: 600_000 });
    await app.button('Check the columns', app.sheet).click();
    await app.button('See what will happen', app.sheet).click();
    await expect(app.sheet).toContainText('Accepted', { timeout: 600_000 });
    await app.closeSheets();
    await app.go('Overview');
  });
});
