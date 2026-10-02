import type { Page } from '@playwright/test';
import { expect, facts, money, test, type App } from './support/test';

const name = facts.business as string;
const passphrase = 'correct horse battery';

/** The figures the overview states, as one string. */
async function figures(app: App) {
  await app.go('Overview');
  await expect(app.main).toContainText(money(facts.balances.cash_available_minor, true));
  await expect(app.main).toContainText(money(facts.scenarios.S04.net_minor));
  const tiles = await app.main
    .getByRole('button', { name: /^(On the way|Unexplained|Card fee rate|Overdue)/ })
    .allInnerTexts();
  return [await app.heading.innerText(), ...tiles].join('|');
}
const topic = (page: Page, name: string) => page.getByRole('radio', { name, exact: true }).click();

test('theme and a category colour are kept', async ({ app, page }) => {
  await app.open();
  await app.go('Settings');
  await topic(page, 'Appearance');
  const root = page.locator('html');
  await page.getByRole('radio', { name: /^Dark/ }).click();
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await app.settled();
  await app.button('Switch to light').click();
  await expect(root).toHaveAttribute('data-theme', 'light');

  await app.go('Settings');
  await app.button(/^Edit all/).click();
  await app.button('Change colour of Inventory', app.sheet).click();
  const colours = app.sheet.getByRole('radiogroup', { name: 'Colour of Inventory' });
  await colours.getByRole('radio', { name: 'rent' }).click();
  await expect(colours.getByRole('radio', { name: 'rent' })).toBeChecked();
  await page.reload();
  await app.settled();
  await app.go('Settings');
  await app.button(/^Edit all/).click();
  await app.button('Change colour of Inventory', app.sheet).click();
  await expect(colours.getByRole('radio', { name: 'rent' })).toBeChecked();
});

test('back up, delete the business by typing its name, restore: the same figures', async ({ app, page }) => {
  test.setTimeout(240_000);
  await app.open();
  const before = await figures(app);

  await app.go('Settings');
  await app.button('Back up now').first().click();
  await app.sheet.getByRole('textbox', { name: 'Passphrase', exact: true }).fill(passphrase);
  await app.sheet.getByRole('textbox', { name: 'Type it again' }).fill(passphrase);
  await app.button('Back up', app.sheet).click();
  const written = app.sheet.getByRole('status').filter({ hasText: 'written to' });
  await expect(written).toBeVisible({ timeout: 90_000 });
  const file = (await written.innerText()).replace(/^.*written to\s+/s, '').trim();
  await app.closeSheets();

  await app.button('Export or delete').click();
  const remove = app.button('Delete this business', app.sheet);
  await app.sheet.getByRole('textbox', { name: /to confirm/ }).fill(name.toLowerCase());
  await expect(remove).toBeDisabled();
  await app.sheet.getByRole('textbox', { name: /to confirm/ }).fill(name);
  await remove.click();

  // With no business left there is only the welcome screen, and it has no way to restore, so a
  // business is made first. Restoring then replaces it.
  await app.button('Start with your own files').click();
  await page.getByLabel('Business name').fill('Stand-in');
  await app.button('Create business').click();
  await app.go('Settings');
  await app.button('Restore').click();
  await app.sheet.getByRole('textbox', { name: 'Backup file' }).fill(file);
  await app.sheet.getByRole('textbox', { name: 'Its passphrase' }).fill(passphrase);
  await app.button('Look inside', app.sheet).click();
  await expect(app.sheet).toContainText(name);
  await app.button('Replace with this backup', app.sheet).click();
  await expect(page.getByRole('navigation', { name: 'Sections' })).toContainText(name, { timeout: 90_000 });
  expect(await figures(app)).toBe(before);
});
