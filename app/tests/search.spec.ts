import { expect, facts, money, test } from './support/test';

test('search by name, amount and invoice number with the keyboard alone', async ({ app, page }) => {
  await app.open();
  const invoice = facts.scenarios.S06.invoices[0];
  const paid = facts.scenarios.S07b.bill;
  const results = page.getByRole('listbox', { name: 'Results' });
  const find = async (text: string, hit: string | RegExp) => {
    const box = page.getByRole('combobox', { name: 'Search everything' });
    // Closing a record that was opened from search comes back to the results.
    if (!(await box.isVisible())) await page.keyboard.press('ControlOrMeta+k');
    await expect(box).toBeFocused();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type(text);
    const option = results.getByRole('option', { name: hit }).first();
    await expect(option).toBeVisible();
    // Down until the one wanted is chosen, then open it.
    for (let i = 0; i < 20 && (await option.getAttribute('aria-selected')) !== 'true'; i++) {
      await page.keyboard.press('ArrowDown');
    }
    await page.keyboard.press('Enter');
    await expect(app.sheet).toBeVisible();
  };
  await find(invoice.number, new RegExp(`${invoice.number} ${invoice.customer}`));
  await expect(app.sheet).toContainText(money(invoice.amount_minor));
  await app.closeSheets();
  await find('642.80', new RegExp(`^Bill ${paid.number}`));
  await expect(app.sheet).toContainText(money(paid.amount_minor));
  await app.closeSheets();
  await find('Marigold', /Marigold Market Customer/);
  await expect(app.sheet).toContainText('Marigold Market');
  await app.closeSheets();
});
