import { expect, facts, money, sample, test } from './support/test';

test.use({ data: 'empty' });

test('a new business, a bank file, a corrected column, the rows, the rejected one and undo', async ({ app, page }) => {
  const rows = facts.records.checking_transactions;
  const bad = facts.scenarios.S16.checking_malformed_rows;
  const repeated = facts.scenarios.S16.checking_repeated_rows;
  const read = (rows + bad + repeated).toLocaleString('en-US');
  const n = rows.toLocaleString('en-US');

  await page.goto('/');
  await app.button('Start with your own files').click();
  await page.getByLabel('Business name').fill('Corner Shop');
  await app.button('Create business').click();
  await expect(app.heading).toHaveText('Start with your bank statement');

  await app.go('Records and imports');
  await page.getByRole('textbox', { name: 'Path of a file on this computer' }).fill(sample('bank/checking-4417.csv'));
  await app.button('Add').click();
  await expect(app.sheet).toContainText(`Bank statement, ${read} rows.`);
  await app.button('Check the columns', app.sheet).click();

  // Correct the guess: leave the check numbers out.
  const check = app.sheet.getByRole('combobox', { name: 'Column for Check number' });
  await expect(check).not.toHaveValue('');
  await check.selectOption({ label: 'Not in this file' });
  await app.button('See what will happen', app.sheet).click();
  await expect(app.sheet).toContainText('Repeats an earlier line exactly');
  await expect(app.sheet).toContainText('This line has 4 values but the header has 8 columns.');
  await app.button(`Import ${n} rows`, app.sheet).click();
  await expect(app.sheet).toContainText(new RegExp(`Bank transactions\\s*0 → ${n}`));
  await app.button('Done', app.sheet).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  // The figures are those of the checking account alone.
  await app.go('Overview');
  await expect(app.main).toContainText(money(facts.balances.checking_minor, true));

  // The rows, and the one that was rejected with its reason.
  await app.go('Records and imports');
  await app.button('Rejected 1').click();
  await app.button('checking-4417.csv: open the rows').click();
  await expect(app.sheet.getByRole('radio', { name: /^Rejected/ })).toBeChecked();
  await expect(app.sheet).toContainText('This line has 4 values but the header has 8 columns.');
  await app.closeSheets();
  await app.main
    .getByRole('list', { name: 'Imported files' })
    .getByRole('button', { name: /checking-4417/ })
    .click();
  await expect(app.sheet).toContainText(new RegExp(`All\\s*${read}`));
  await expect(app.sheet).toContainText(new RegExp(`Accepted\\s*${n}`));
  await app.sheet.getByRole('radio', { name: /^All/ }).click();
  await expect(app.sheet).toContainText('DOCKSIDE PIER LEASE ACH');

  await app.button(/^Undo/, app.sheet).click();
  await expect(app.sheet.getByRole('button', { name: 'Keep it' })).toBeVisible();
  await app.button('Undo this import', app.sheet).click();
  await app.closeSheets();
  await expect(app.button('Accepted rows 0')).toBeVisible();
  await expect(app.heading).toHaveText('No records yet');
});
