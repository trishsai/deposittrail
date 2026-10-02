import { expect, facts, money, test } from './support/test';

test.describe('first run', () => {
  test.use({ data: 'empty' });

  test('the sample loads and shows its own figures', async ({ app, page }) => {
    await page.goto('/');
    await app.button('Look around the sample bakery').click();
    await expect(app.rail('Overview')).toHaveAttribute('aria-current', 'page', { timeout: 90_000 });
    await expect(app.heading).toContainText(money(facts.scenarios.S04.net_minor));
    await expect(app.main).toContainText(`Available cash${money(facts.balances.cash_available_minor, true)}`, {
      ignoreCase: false,
      useInnerText: false,
    });
    await expect(app.main).toContainText('Bank records through Dec 17');
    await expect(app.button(/^Sample tour, 0 of 19 opened$/)).toBeVisible();
  });
});

const rail: Record<string, string> = {
  money_in: 'Money in',
  money_out: 'Money out',
  fees: 'Fee X-ray',
  cash: 'Cash calendar',
  receivables: 'Receivables',
  recurring: 'Subscriptions',
  chargebacks: 'Disputes',
  transactions: 'Records and imports',
  imports: 'Records and imports',
};

// What each stop must put in front of the owner, from the facts written apart from the engine.
const s = facts.scenarios;
const shows: Record<string, string[]> = {
  S01: [money(s.S01.square_transfer.amount_minor)],
  S02: [money(s.S02.netted_from.amount_minor), money(s.S02.refund_minor)],
  S03: [money(s.S03.payout.amount_minor)],
  S04: [money(s.S04.net_minor)],
  S05: [s.S05.invoices[0].number],
  S06: [s.S06.invoices[0].number],
  S07a: [money(s.S07a.bill.amount_minor)],
  S07b: [money(s.S07b.bill.amount_minor)],
  S07c: [money(s.S07c.amount_minor)],
  S08: [String(s.S08.new_pack_lb)],
  S09: [s.S09.new_fee_name],
  S10: [money(s.S10.loafly.new_minor)],
  S11: ['INV-1059'],
  S12: [money(s.S12.amount_minor)],
  S13: [money(s.S13.deposit_minor)],
  S14: [money(s.S14.amount_minor)],
  S15: ['quantity differs'],
  // The file with the semicolons, the old Windows encoding and the day written first.
  S16: [`Bank statement, ${facts.records.savings_transactions} rows`, 'Première Savings'],
  S17: [money(s.S17.bill.amount_minor)],
};

test('each of the tour’s stops opens the right place', async ({ app, bridge, page }) => {
  test.setTimeout(240_000);
  const stops = await bridge.call('sample_tour', { business_id: 1 });
  expect(stops.map((x: any) => x.id)).toEqual(Object.keys(shows));
  await app.open();
  const tour = page.getByRole('region', { name: 'Sample tour' });
  for (const [i, stop] of stops.entries()) {
    await test.step(`${stop.id} ${stop.title}`, async () => {
      await app.button(/^Sample tour, \d+ of \d+ opened$/).click();
      await tour.getByRole('listitem').filter({ hasText: stop.title }).getByRole('button', { name: 'Show me' }).click();
      await expect(app.rail(rail[stop.section]!)).toHaveAttribute('aria-current', 'page');
      // The processor stop is a screen of its own; every other stop opens a sheet.
      const where = stop.id === 'S09' ? app.main : app.sheet;
      for (const text of shows[stop.id]!) await expect(where).toContainText(text);
      if (stop.id === 'S15') {
        // The order itself is one step further, beside the delivery.
        await app.button('Order and delivery', app.sheet).click();
        await expect(app.sheet).toContainText(`Billed ${s.S15.billed} but ${s.S15.received} received.`);
        await expect(app.sheet).toContainText(money(s.S15.billed_not_received_minor));
      }
      await app.closeSheets();
      await expect(app.button(`Sample tour, ${i + 1} of ${stops.length} opened`)).toBeVisible();
    });
  }
});
