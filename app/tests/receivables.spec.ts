import { expect, facts, money, test } from './support/test';

const late = facts.scenarios.S06.invoices[0];

test('the reminder in three tones, copied', async ({ app, page, context, browserName }) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await app.open();
  await app.go('Receivables');
  await app.button('Draft reminder').click();
  const message = app.sheet.getByRole('textbox', { name: 'Message' });
  await expect(message).toHaveValue(new RegExp(`${late.number}[\\s\\S]*\\${money(late.amount_minor)}`));
  const said = new Set<string>([await message.inputValue()]);
  for (const tone of ['Second, direct', 'Later, firm']) {
    await app.sheet.getByRole('radio', { name: tone }).click();
    await expect.poll(async () => said.has(await message.inputValue())).toBe(false);
    said.add(await message.inputValue());
    await expect(message).toHaveValue(new RegExp(`\\${money(late.amount_minor)}`));
  }
  await app.button('Copy text', app.sheet).click();
  await expect(page.getByRole('status').filter({ hasText: /Copied|Copying was blocked/ })).toBeVisible();
  if (browserName === 'chromium') {
    // Windows keeps its own line endings on the clipboard.
    const copied = (await page.evaluate(() => navigator.clipboard.readText())).replaceAll('\r\n', '\n');
    expect(copied).toContain(await message.inputValue());
  }
});

test('record a promise, mark it missed, open it again', async ({ app }) => {
  await app.open();
  await app.go('Receivables');
  await app
    .button(new RegExp(`^${facts.scenarios.S06.invoices[1].customer} INV-1044`))
    .first()
    .click();
  const box = app.sheet;
  await box.getByRole('textbox', { name: 'Promised by' }).fill('2026-12-28');
  await box.getByRole('textbox', { name: 'Amount, optional' }).fill('580');
  await app.button('Record promise', box).click();
  const promise = box.getByRole('listitem').filter({ hasText: '$580.00 by Dec 28' });
  await expect(promise).toBeVisible();
  await app.button('Missed', promise).click();
  await expect(promise).toContainText('Missed');
  await app.button('Reopen', promise).click();
  await expect(app.button('Kept', promise)).toBeVisible();
});
