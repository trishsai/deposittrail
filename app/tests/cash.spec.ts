import { expect, facts, money, test } from './support/test';

const due = facts.forecast.obligations_through_jan_28.filter(
  (o: any) => o.date >= '2026-12-28' && o.date <= '2027-01-03',
);
const week = due.reduce((n: number, o: any) => n + o.amount_minor, 0);

test('each control moves the path and Reset puts it back exactly', async ({ app, page }) => {
  await app.open();
  await app.go('Cash calendar');
  await expect(app.heading).toHaveText('The week of Dec 28 is tight');
  await expect(app.main).toContainText(`${money(week)} out`);
  await page.getByRole('radio', { name: 'Table' }).click();
  const path = page.getByRole('list', { name: 'Balance by day' });
  await expect(path).toContainText(money(facts.balances.checking_minor));
  const before = await path.innerText();
  const reset = app.button('Reset');
  const kind = (name: string) => page.getByRole('radio', { name }).click();
  const push = async () => {
    const slider = app.main.getByRole('complementary').or(app.main).getByRole('slider').last();
    await slider.focus();
    for (let i = 0; i < 14; i++) await page.keyboard.press('ArrowRight');
  };
  const changes: [string, () => Promise<unknown>][] = [
    ['Paid later', push],
    ['Cost rises', push],
    [
      'One-off',
      async () => {
        await page.getByRole('textbox', { name: 'Name of the one-off' }).fill('Oven repair');
        await page.getByRole('textbox', { name: 'Amount', exact: true }).fill('900');
        await app.button('Add').click();
      },
    ],
    ['Move bill', push],
  ];
  for (const [name, change] of changes) {
    await test.step(name, async () => {
      await kind(name);
      await change();
      await expect(reset).toBeEnabled();
      await expect.poll(() => path.innerText()).not.toBe(before);
      await reset.click();
      await expect(reset).toBeDisabled();
      await expect.poll(() => path.innerText()).toBe(before);
    });
  }
});

test('can we pay this', async ({ app, page }) => {
  await app.open();
  await app.go('Cash calendar');
  await page.getByRole('textbox', { name: 'Amount to pay' }).fill('100');
  await app.button('Check').click();
  await expect(app.main).toContainText(/Lowest balance\s+\$[\d,]+\.\d\d\s+on/);
  await page.getByRole('textbox', { name: 'Amount to pay' }).fill('90000');
  await app.button('Check').click();
  await expect(app.main).toContainText(/Lowest balance\s+−\$[\d,]+\.\d\d\s+on/);
});

test('the bridge adds up from one balance to the other', async ({ app }) => {
  await app.open();
  await app.go('Cash calendar');
  await app.button('Why it moved').click();
  const rows = app.sheet.getByRole('listitem');
  await expect(rows.last()).toContainText(money(facts.balances.cash_available_minor));
  const amount = /([+−]?)\$([\d,]+\.\d\d)/g;
  // The rows arrive one after another; wait until each shows its amount.
  await expect.poll(async () => (await rows.allInnerTexts()).every((t) => t.match(amount))).toBe(true);
  const amounts = (await rows.allInnerTexts()).map((t) => {
    const found = [...t.matchAll(amount)].at(-1)!;
    return (found[1] === '−' ? -1 : 1) * Math.round(Number(found[2]!.replaceAll(',', '')) * 100);
  });
  const [start, ...steps] = amounts;
  const end = steps.pop();
  expect(steps.reduce((n, s) => n + s, start!)).toBe(end);
});
