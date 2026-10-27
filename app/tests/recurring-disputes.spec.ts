import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, facts, money, test } from './support/test';

/** File names from a zip's own directory, since Windows has no `unzip`. */
function zipNames(path: string): string[] {
  const zip = readFileSync(path);
  const end = zip.lastIndexOf(Buffer.from('PK\x05\x06'));
  let at = zip.readUInt32LE(end + 16);
  return Array.from({ length: zip.readUInt16LE(end + 10) }, () => {
    const [name, extra, comment] = [28, 30, 32].map((n) => zip.readUInt16LE(at + n)) as [number, number, number];
    const text = zip.toString('utf8', at + 46, at + 46 + name);
    at += 46 + name + extra + comment;
    return text;
  });
}

test('classify a repeating charge and undo', async ({ app, page }) => {
  await app.open();
  await app.go('Subscriptions');
  const unreviewed = page.getByRole('radio', { name: /^Not reviewed/ });
  const before = await unreviewed.innerText();
  await app.button('Review Payroll').click();
  await app.button('Needed', page.getByRole('group', { name: 'Your call on Payroll' })).click();
  await expect.poll(() => unreviewed.innerText()).not.toBe(before);
  await app.button('Undo', page).first().click();
  await expect.poll(() => unreviewed.innerText()).toBe(before);
});

test('attach a record, remove it, export the packet and open the zip', async ({ app, page, bridge }) => {
  const s = facts.scenarios.S12;
  await app.open();
  await app.go('Disputes');
  await expect(app.heading).toHaveText('One document is missing');
  await expect(app.main).toContainText(money(s.amount_minor));
  const held = app.main.getByRole('button', { name: /^Detach / });
  const before = await held.count();

  await app.button('Attach').first().click();
  await app.button('Attach', app.sheet).first().click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(held).toHaveCount(before + 1);
  await expect(app.heading).not.toHaveText('One document is missing');
  await held.first().click();
  await expect(held).toHaveCount(before);
  await expect(app.heading).toHaveText('One document is missing');

  await app.button('Export packet').click();
  const saved = await app.main.getByText(/^Saved to .*\.zip$/).innerText();
  const zip = saved.replace('Saved to ', '');
  expect(zip.startsWith(join(bridge.dir, 'exports'))).toBe(true);
  const names = zipNames(zip);
  // A cover page, the list of what is on file and the attached documents themselves.
  expect(names).toContain('index.html');
  expect(names).toContain('evidence-list.csv');
  expect(names).toContain('evidence/01-catering-receipt-C-1103.pdf');
});
