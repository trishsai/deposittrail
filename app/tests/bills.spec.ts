import { expect, facts, money, test } from './support/test';

const copies = facts.scenarios.S07a.files.length;

test('approve a bill and take the approval back', async ({ app, bridge }) => {
  await app.open();
  await app.go('Money out');
  const status = async () =>
    (await bridge.call('bills_list', { business_id: 1, page: { limit: 500 } })).rows.find(
      (b: any) => b.number === 'OL-4188',
    ).status;
  const before = await status();
  await app.button(/^Orchard Lane Produce OL-4188/).click();
  await app.button('Approve for payment', app.sheet).click();
  await expect.poll(status).toBe('approved');
  await app.button('Withdraw approval', app.sheet).click();
  await expect.poll(status).toBe(before);
});

test('keep one of the three copies and undo', async ({ app, page }) => {
  await app.open();
  await app.go('Money out');
  const unpaid = app.button(/^Unpaid bills/);
  const before = await unpaid.innerText();
  await app.button(/billed more than once/).click();
  await expect(app.sheet).toContainText(`${copies} bills that look like one`);
  const amount = facts.scenarios.S07a.bill.amount_minor;
  await expect(app.sheet).toContainText(money(amount * (copies - 1)));
  await app.button('Keep bill 2', app.sheet).click();
  await expect(app.sheet).toContainText('One bill kept, 2 copies set aside');
  await app.button('Undo', page).first().click();
  await expect(app.sheet).toContainText(`${copies} bills that look like one`);
  await app.closeSheets();
  await expect(unpaid).toHaveText(before, { useInnerText: true });
});

test('a category colours the chart, the panel, the rail marker and the rows, then gives the light back', async ({
  app,
  page,
}) => {
  await app.open();
  await app.go('Money out');
  const paint = () =>
    page.evaluate(() => {
      const of = (selector: string) => {
        const e = document.querySelector(selector);
        if (!e) return '';
        const s = getComputedStyle(e);
        return `${s.backgroundImage} ${s.backgroundColor}`;
      };
      const row = document.querySelector('.rows .row');
      // A row takes the category's satin under the pointer; this is the colour it would take.
      const rows = row ? getComputedStyle(row).getPropertyValue('--row-2') : '';
      const bars = getComputedStyle(document.querySelector('.win')!).getPropertyValue('--bar-on');
      return { rail: of('.rail .ind'), rows, bars };
    });
  const window = page.locator('.win');
  await expect(window).not.toHaveAttribute('data-lit');
  const plain = await paint();
  const card = (name: string) => app.button(new RegExp(`^${name}: `));
  await card('Inventory').press('Enter');
  await expect(window).toHaveAttribute('data-lit', '');
  await expect(app.main).toContainText(money(facts.category_spend_minor['2026-12'].inventory, true));
  await expect.poll(async () => (await paint()).rail).not.toBe(plain.rail);
  const inventory = await paint();
  expect(inventory.rows).not.toBe(plain.rows);
  expect(inventory.bars).not.toBe(plain.bars);
  await card('Rent').press('Enter');
  await expect.poll(async () => (await paint()).rail).not.toBe(inventory.rail);
  await app.button('Show all').click();
  await expect(window).not.toHaveAttribute('data-lit');
  await expect.poll(async () => (await paint()).rail).toBe(plain.rail);
});
