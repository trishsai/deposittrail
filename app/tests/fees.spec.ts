import { expect, facts, money, test } from './support/test';

const processors = ['square', 'stripe', 'harborline'];
const sum = (months: string[], who: string[], field: 'total_fees_minor' | 'card_volume_minor') =>
  who.flatMap((p) => months.map((m) => facts.fees[p][m]?.[field] ?? 0)).reduce((a: number, b: number) => a + b, 0);
const rate = (months: string[], who = processors) =>
  money(Math.round((sum(months, who, 'total_fees_minor') * 10000) / sum(months, who, 'card_volume_minor')));

test('period, processor, slab, quote and the exported review', async ({ app, page }) => {
  await app.open();
  await app.go('Fee X-ray');
  await expect(app.heading).toHaveText(`You pay ${rate(['2026-12'])} of every $100`);
  await expect(app.main).toContainText(money(sum(['2026-12'], processors, 'total_fees_minor'), true));

  await page.getByRole('radio', { name: 'Quarter', exact: true }).click();
  await expect(app.heading).toHaveText(`You pay ${rate(['2026-10', '2026-11', '2026-12'])} of every $100`);
  await page.getByRole('radio', { name: 'Month', exact: true }).click();
  await page.getByRole('radio', { name: 'Square', exact: true }).click();
  await expect(app.heading).toHaveText(`You pay ${rate(['2026-12'], ['square'])} of every $100`);
  await page.getByRole('radio', { name: 'All processors', exact: true }).click();

  const slab = page.getByRole('button', { name: /^Dispute fees,/ });
  await expect(slab).toHaveAccessibleName(new RegExp(`\\${money(facts.rates.stripe.dispute_fee_minor)},`));
  await slab.click();
  await expect(slab).toHaveAttribute('aria-pressed', 'true');
  await app.button('All fees').click();

  await app.button(/^(Add a quote|Open worksheet)$/).click();
  await app.sheet.getByRole('textbox', { name: 'Name' }).fill('Flat one percent');
  await app.sheet.getByRole('textbox', { name: 'Percent of each sale' }).fill('1');
  await app.button('Add quote', app.sheet).click();
  // One percent of the month's card sales, whatever each charge rounds to.
  const onePercent = sum(['2026-12'], processors, 'card_volume_minor') / 100;
  const quote = app.sheet.getByRole('article').filter({ hasText: 'Flat one percent' });
  await expect(quote).toContainText('estimated');
  const estimate = Number((await quote.locator('.est').innerText()).replace(/[$,]/g, ''));
  expect(Math.abs(estimate * 100 - onePercent)).toBeLessThan(100);
  await expect(app.sheet).toContainText(`You paid ${money(sum(['2026-12'], processors, 'total_fees_minor'))}`);
  await app.closeSheets();

  await app.button('Export fee review').click();
  await expect(app.sheet).toContainText(`${money(sum(['2026-12'], processors, 'card_volume_minor'))}`);
  await app.button('Save review', app.sheet).click();
  await expect(app.sheet).toContainText('.html');
});
