import { expect, facts, money, test } from './support/test';

const lost = money(facts.scenarios.S04.net_minor);
const fernhill = facts.scenarios.S05;

test('the broken payout: follow it to its source rows, link it by hand, undo', async ({ app, page, bridge }) => {
  await app.open();
  await app.button('Follow the money').click();
  await expect(app.sheet.getByRole('heading', { level: 1 })).toContainText(`${lost}. The bank has no record of it.`);
  const transfer = facts.scenarios.S04.transfer;
  await expect(app.sheet.getByRole('row', { name: /^Processor fees/ })).toContainText(money(-transfer.fees_minor));
  await expect(app.sheet.getByRole('row', { name: /^Payout amount/ })).toContainText(lost);

  // A step of the sum opens its rows; the file named beside it opens the file at that place.
  await app.sheet.getByRole('button', { name: 'Sales', exact: true }).click();
  await expect(app.sheet).toContainText('51 records');
  await expect(app.sheet).toContainText('transactions.csv');
  await page.keyboard.press('Escape');

  const matched = async () => (await bridge.call('routes_list', { business_id: 1, page: { limit: 1 } })).counts;
  const before = await matched();

  await app.button('Link by hand', app.sheet).click();
  await app.sheet.getByRole('radio', { name: /SQUARE INC SQ261105/ }).check();
  const save = app.button('Save match', app.sheet);
  await expect(app.sheet).toContainText('More than the deposit. Name the difference to save.');
  await expect(save).toBeDisabled();
  await app.sheet.getByRole('textbox', { name: 'Name the difference' }).fill('Held back by the bank');
  await save.click();
  await app.button('Undo', page).first().click();
  await expect.poll(matched).toEqual(before);
});

test('approve a suggestion, then undo it', async ({ app, page, bridge }) => {
  await app.open();
  await app.go('Money in');
  const open = () => bridge.call('routes_list', { business_id: 1, page: { limit: 1 } });
  const before = await open();
  await page.getByRole('option', { name: /Fernhill Hotel Dec 9/ }).click();
  await app.button('Follow the money').click();
  await expect(app.sheet.getByRole('heading', { level: 1 })).toHaveText(
    `${money(fernhill.deposit_minor)} arrived. ${fernhill.invoices.length} invoices add up to it.`,
  );
  for (const i of fernhill.invoices) {
    await expect(app.sheet.getByRole('row', { name: new RegExp(i.number) })).toContainText(money(i.amount_minor));
  }
  await app.button('Confirm match', app.sheet).click();
  await expect(app.sheet).toContainText('Matched');
  await expect
    .poll(async () => (await open()).deposit_status.suggested.count)
    .toBeLessThan(before.deposit_status.suggested.count);
  await app.button('Undo', page).first().click();
  await expect.poll(async () => (await open()).counts).toEqual(before.counts);
});
