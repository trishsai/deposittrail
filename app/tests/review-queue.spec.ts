import { expect, facts, money, test } from './support/test';

const paid = facts.scenarios.S07b;
const title = `Northbank Dairy bill ${paid.bill.number} paid twice`;

test('note, snooze, dismiss, resolve and reopen one item', async ({ app, page }) => {
  await app.open();
  await app.go('Money in');
  await app.button('Review queue').click();
  const queue = page.getByRole('dialog', { name: 'Review queue' });
  const item = queue.getByRole('button', { name: new RegExp(title) });
  const which = (name: string) => queue.getByRole('radio', { name });
  const open = async () => {
    await item.click();
    await expect(app.sheet).toContainText(`${money(paid.extra_paid_minor)} more than billed`);
  };
  const back = async () => {
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(1);
  };

  await open();
  await app.sheet.getByRole('textbox', { name: 'Your note' }).fill('Asked Northbank for a credit');
  await app.button('Save note', app.sheet).click();
  await back();
  await open();
  await expect(app.sheet).toContainText('Asked Northbank for a credit');
  await app.sheet.getByLabel('Snooze until').fill('2027-01-15');
  await app.button('Snooze', app.sheet).click();
  await back().catch(() => {});
  await expect(item).toHaveCount(0);
  await which('Snoozed').click();
  await open();
  await app.button(/^(Reopen|Wake|Bring back)/, app.sheet).click();
  await back().catch(() => {});

  for (const [act, tab] of [
    ['Dismiss', 'Dismissed'],
    ['Mark resolved', 'Resolved'],
  ] as const) {
    await which('Open').click();
    await open();
    await app.button(act, app.sheet).click();
    await expect(app.sheet.getByRole('status').filter({ hasText: tab })).toBeVisible();
    await back();
    await expect(item).toHaveCount(0);
    await which(tab).click();
    await open();
    await app.button('Reopen', app.sheet).click();
    await back();
    await which('Open').click();
    await expect(item).toBeVisible();
  }
});
