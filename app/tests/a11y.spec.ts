// Accessibility of every section and of every sheet one press away from a section.
import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';
import { expect, test, type App } from './support/test';

const SECTIONS = [
  'Overview',
  'Money in',
  'Money out',
  'Cash calendar',
  'Fee X-ray',
  'Receivables',
  'Subscriptions',
  'Disputes',
  'Records and imports',
  'Settings',
];

/**
 * What axe finds, one line each. Colour contrast is a question of looks and is reported apart, and
 * the experimental name rule also flags cards whose name starts with their title.
 */
async function audit(page: Page, where: string, scope: string) {
  // Let entrances finish: axe reads a half-faded screen as unreadable.
  await page.waitForFunction(() =>
    document.getAnimations().every((a) => a.playState !== 'running' || a.effect?.getTiming().iterations === Infinity),
  );
  const found = await new AxeBuilder({ page })
    .include(scope)
    .disableRules(['color-contrast', 'label-content-name-mismatch'])
    .analyze();
  return found.violations.map(
    (v) =>
      `${where}: ${v.id} — ${v.nodes
        .slice(0, 3)
        .map((n) => n.target.join(' '))
        .join(', ')}`,
  );
}

/** Things a mouse can press that a keyboard cannot reach. */
const mouseOnly = (page: Page) =>
  page.evaluate(() => {
    const able = 'button, a[href], input, select, textarea, summary, label, [tabindex]';
    return [...document.querySelectorAll<HTMLElement>('body *')]
      .filter((el) => {
        if (getComputedStyle(el).cursor !== 'pointer') return false;
        if (getComputedStyle(el.parentElement!).cursor === 'pointer') return false;
        if (el.closest('[inert], [aria-hidden="true"]') || !el.getClientRects().length) return false;
        return !el.closest(able) && !el.querySelector(able);
      })
      .map((el) => `${el.tagName.toLowerCase()}.${el.getAttribute('class')} "${el.textContent?.trim().slice(0, 40)}"`);
  });

/** Tabs right round the page and names the controls it never landed on. */
async function unreachable(page: Page) {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll('[data-reached]')) el.removeAttribute('data-reached');
  });
  for (let i = 0; i < 600; i++) {
    await page.keyboard.press('Tab');
    const again = await page.evaluate(() => {
      const el = document.activeElement;
      if (!el || el === document.body) return false;
      if (el.hasAttribute('data-reached')) return true;
      el.setAttribute('data-reached', '');
      return false;
    });
    if (again) break;
  }
  return page.evaluate(() => {
    const top = [...document.querySelectorAll('[role="dialog"]')].at(-1) ?? document.body;
    return [...top.querySelectorAll<HTMLElement>('button, a[href], input, select, textarea, summary')]
      .filter((el) => {
        if (el.hasAttribute('data-reached') || el.matches(':disabled')) return false;
        if (el.closest('[inert], [aria-hidden="true"]')) return false;
        if (!el.checkVisibility({ visibilityProperty: true })) return false;
        // One stop for a whole group, moved through with the arrows.
        const group = el.closest(
          '[role="radiogroup"], [role="tablist"], [role="listbox"], [role="grid"], [role="toolbar"], [role="list"], [role="group"]',
        );
        if ((el.tabIndex < 0 || el.closest('[data-rest]')) && group?.querySelector('[data-reached]')) return false;
        // Long tables draw only the rows in view, and new ones appear as Tab scrolls them.
        if (el.closest('[aria-rowindex]') && el.closest('[role="table"]')?.querySelector('[data-reached]'))
          return false;
        if (el instanceof HTMLInputElement && el.type === 'radio')
          return !document.querySelector(`input[name="${el.name}"][data-reached]`);
        // The boxes drawn on a document page repeat the list beside it, for the mouse.
        return !el.matches('.page > .box, .veil');
      })
      .map(
        (el) =>
          `${el.tagName.toLowerCase()}.${el.getAttribute('class')} "${(el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 40)}"`,
      );
  });
}

async function section(app: App, name: string) {
  await app.rail(name).click();
  await expect(app.rail(name)).toHaveAttribute('aria-current', 'page');
  await app.settled();
}

for (const name of SECTIONS) {
  test(`${name}: names, one heading, everything by keyboard`, async ({ app, page }) => {
    await app.open();
    await section(app, name);
    await expect(page.getByRole('main')).toHaveCount(1);
    await expect(app.heading).toHaveCount(1);
    expect.soft(await audit(page, name, 'body')).toEqual([]);
    expect.soft(await mouseOnly(page), 'pressable by mouse only').toEqual([]);
    expect.soft(await unreachable(page), 'never reached by Tab').toEqual([]);
  });

  test(`${name}: every sheet takes the focus, lets go of it and hands it back`, async ({ app, page }) => {
    test.setTimeout(900_000);
    await app.open();
    await section(app, name);
    const controls = app.main.locator('button:visible:not([disabled])');
    const names = await controls.evaluateAll((els) =>
      els.map((el) => (el.getAttribute('aria-label') ?? (el as HTMLElement).innerText).replace(/\d+/g, '0').trim()),
    );
    // Rows of one kind open the same sheet: two of each are enough.
    const tried = new Map<string, number>();
    const seen = new Set<string>();
    const faults: string[] = [];
    for (const [i, label] of names.entries()) {
      const kind = label.replace(/[^a-z ]/gi, '').slice(0, 12);
      const times = tried.get(kind) ?? 0;
      if (times >= 2) continue;
      tried.set(kind, times + 1);
      await section(app, name);
      const opener = controls.nth(i);
      if (!(await opener.isVisible())) continue;
      await opener.evaluate((el) => el.setAttribute('data-opener', ''));
      await opener.focus();
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog').last();
      const opened = await dialog.waitFor({ timeout: 1200 }).then(
        () => true,
        () => false,
      );
      const forget = () => page.evaluate(() => document.querySelector('[data-opener]')?.removeAttribute('data-opener'));
      if (!opened) {
        // Search and menus are not sheets: put them away before the next one.
        await page.keyboard.press('Escape');
        await forget();
        continue;
      }
      const where = `${name} › "${label.replace(/\s+/g, ' ').slice(0, 30)}"`;
      const what = (await dialog.getAttribute('aria-label')) ?? '';
      if (!what) faults.push(`${where}: the sheet has no name`);
      const headings = await dialog
        .locator('h1')
        .first()
        .waitFor({ timeout: 5000 })
        .then(() => dialog.locator('h1').count())
        .catch(() => 0);
      if (headings !== 1) faults.push(`${where}: ${headings} main headings in the sheet`);
      await expect(dialog.locator('.loading, [aria-busy="true"]'), where).toHaveCount(0);
      const went = await page
        .waitForFunction(
          () => [...document.querySelectorAll('[role="dialog"]')].at(-1)?.contains(document.activeElement),
          null,
          { timeout: 2000 },
        )
        .then(
          () => true,
          () => false,
        );
      if (!went) faults.push(`${where}: focus did not go into the sheet`);
      if (!seen.has(what)) {
        seen.add(what);
        faults.push(...(await audit(page, `${where} sheet`, '[role="dialog"]')));
        faults.push(...(await unreachable(page)).map((x) => `${where} sheet: Tab never reaches ${x}`));
      }
      await dialog.focus();
      await page.keyboard.press('Escape');
      await expect(page.getByRole('dialog'), `${where}: Escape closes it`).toHaveCount(0);
      const back = await page
        .waitForFunction(() => document.activeElement?.hasAttribute('data-opener'), null, {
          timeout: 1500,
        })
        .then(
          () => true,
          () => false,
        );
      if (!back && (await page.locator('[data-opener]').count())) faults.push(`${where}: focus did not come back`);
      await forget();
    }
    test.info().annotations.push({ type: 'sheets', description: [...seen].join(' | ') });
    console.log(`${name} sheets: ${[...seen].join(' | ')}`);
    expect(faults).toEqual([]);
  });
}

test.describe('before there is anything', () => {
  test.use({ data: 'empty' });

  test('the welcome screen', async ({ app, page }) => {
    await page.goto('/');
    await expect(page.locator('h1')).toHaveCount(1);
    expect.soft(await audit(page, 'welcome', 'body')).toEqual([]);
    expect.soft(await mouseOnly(page), 'pressable by mouse only').toEqual([]);
    expect.soft(await unreachable(page), 'never reached by Tab').toEqual([]);
    app.faults.length = 0;
  });
});

test.describe('reduced motion', () => {
  /** Animations that move or resize something, watched for a moment. */
  const travelling = (page: Page) =>
    page.evaluate(async () => {
      const moving: string[] = [];
      const began = performance.now();
      while (performance.now() - began < 700) {
        for (const a of document.getAnimations()) {
          const effect = a.effect as KeyframeEffect;
          if (Number(effect.getComputedTiming().duration) <= 20) continue;
          const frames = effect.getKeyframes();
          for (const prop of ['transform', 'translate', 'scale', 'width', 'height', 'top', 'left', 'clipPath']) {
            const values = new Set(frames.map((f) => f[prop]).filter((v) => v !== undefined));
            const el = effect.target as Element | null;
            if (values.size > 1) moving.push(`${el?.tagName}.${el?.getAttribute('class')} ${prop}`);
          }
        }
        await new Promise(requestAnimationFrame);
      }
      return [...new Set(moving)];
    });

  test('nothing travels', async ({ app, page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await app.open();
    for (const name of SECTIONS) {
      await app.rail(name).click();
      expect.soft(await travelling(page), `opening ${name}`).toEqual([]);
    }
    await section(app, 'Overview');
    await app.button('Follow the money').click();
    expect.soft(await travelling(page), 'a sheet opening').toEqual([]);
    await page.keyboard.press('Escape');
    expect.soft(await travelling(page), 'a sheet closing').toEqual([]);
    await app.button(/^Switch to (dark|light)$/).click();
    expect.soft(await travelling(page), 'the theme changing').toEqual([]);
  });
});

test('a long list is one Tab stop, and the arrows move between its rows', async ({ app, page }) => {
  await app.open();
  await section(app, 'Fee X-ray');
  await app.button(/ in fees$/).click();
  const table = app.sheet.getByRole('table');
  await table.getByRole('button').first().focus();
  const at = () => page.evaluate(() => document.activeElement?.closest('[data-i]')?.getAttribute('data-i') ?? null);
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await expect.poll(at).toBe('3');
  await page.keyboard.press('PageDown');
  await expect.poll(async () => Number(await at())).toBeGreaterThan(8);
  const row = await at();
  await page.keyboard.press('Tab');
  await expect(app.button('Save as CSV', app.sheet)).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  expect(await at()).toBe(row);
});
