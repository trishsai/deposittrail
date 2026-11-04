import { test as base, expect, type Locator, type Page } from '@playwright/test';
import { cpSync, constants, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Bridge } from './bridge';

export const repo = fileURLToPath(new URL('../../..', import.meta.url));
export const facts = JSON.parse(readFileSync(join(repo, 'sample-data/expected-facts.json'), 'utf8'));
export const sample = (path: string) => join(repo, 'sample-data', path);

/** 214842 → "$2,148.42", with the true minus sign the app writes. */
export function money(minor: number, whole = false): string {
  const digits = whole ? 0 : 2;
  const n = (Math.abs(minor) / 100).toLocaleString('en-US', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
  return `${minor < 0 ? '−' : ''}$${n}`;
}

export const test = base.extend<{ data: 'sample' | 'empty'; bridge: Bridge; app: App }>({
  data: ['sample', { option: true }],
  bridge: async ({ data }, use) => {
    const dir = mkdtempSync(join(process.env.DT_WORK!, 'db-'));
    if (data === 'sample') {
      cpSync(process.env.DT_SAMPLE_DB!, dir, { recursive: true, mode: constants.COPYFILE_FICLONE });
    }
    const bridge = new Bridge(dir);
    await bridge.start();
    await use(bridge);
    await bridge.kill();
    rmSync(dir, { recursive: true, force: true, maxRetries: 10 });
  },
  app: async ({ page, bridge: _ }, use) => {
    const faults: string[] = [];
    // Browsers report a size that changed twice in one frame this way, then deliver it in the next frame.
    page.on('pageerror', (e) => !/^ResizeObserver loop/.test(e.message) && faults.push(e.message));
    // Chromium and WebKit word a refused call without saying which; the response says.
    page.on(
      'console',
      (m) => m.type() === 'error' && !/Failed to load resource/.test(m.text()) && faults.push(m.text()),
    );
    page.on('response', async (r) => {
      if (r.status() < 400) return;
      const body = await r.text().catch(() => '');
      // A sheet can ask what a decision would do just as the decision lands; the engine says no and
      // nothing is shown.
      if (body.includes('already') && r.request().postData()?.includes('"match_preview"')) return;
      faults.push(`${r.status()} ${r.request().postData() ?? r.url()} ${body}`);
    });
    const app = new App(page, faults);
    await use(app);
    expect(faults, 'errors in the page').toEqual([]);
  },
});
export { expect };

export class App {
  constructor(
    readonly page: Page,
    readonly faults: string[],
  ) {}

  get main() {
    return this.page.getByRole('main');
  }
  /** The sheet on top. */
  get sheet() {
    return this.page.getByRole('dialog').last();
  }
  get heading() {
    return this.main.getByRole('heading', { level: 1 });
  }
  rail(name: string) {
    return this.page.getByRole('navigation', { name: 'Sections' }).getByRole('button', { name, exact: true });
  }
  button(name: string | RegExp, within: Page | Locator = this.page) {
    return within.getByRole('button', { name, exact: typeof name === 'string' });
  }

  async open() {
    await this.page.goto('/');
    await expect(this.rail('Overview')).toHaveAttribute('aria-current', 'page');
    await this.settled();
  }
  async go(name: string) {
    await this.rail(name).click();
    await expect(this.rail(name)).toHaveAttribute('aria-current', 'page');
    await this.settled();
  }
  /** The stand-in shown while figures arrive fades out under them, so wait for it to go. */
  async settled() {
    await expect
      .poll(async () => (await this.heading.allTextContents()).join('|').trim())
      .toMatch(/^(?!(Money out|Cash calendar|Receivables)$)[^|]+$/);
  }
  /** Escape until no sheet is left. */
  async closeSheets() {
    const dialogs = this.page.getByRole('dialog');
    for (let n = await dialogs.count(); n > 0; n--) {
      await this.page.keyboard.press('Escape');
      await expect(dialogs).toHaveCount(n - 1);
    }
  }
}

/** A business of the owner's own, made through the welcome screen. */
export async function ownBusiness(app: App, name: string) {
  await app.page.goto('/');
  await app.button('Start with your own files').click();
  await app.page.getByLabel('Business name').fill(name);
  await app.button('Create business').click();
  await expect(app.rail('Overview')).toHaveAttribute('aria-current', 'page');
}

/** Give the import sheet one file by its path, as the field on Records does. */
export async function addFile(app: App, path: string) {
  if ((await app.rail('Records and imports').getAttribute('aria-current')) !== 'page') {
    await app.go('Records and imports');
  }
  await app.page.getByRole('textbox', { name: 'Path of a file on this computer' }).fill(path);
  await app.button('Add').click();
  await expect(app.sheet).toBeVisible();
}

/** From the file's first screen to the button that imports it. */
export async function preview(app: App) {
  await app.button('Check the columns', app.sheet).click();
  await app.button('See what will happen', app.sheet).click();
  return app.sheet.getByRole('button', { name: /^Import [\d,]+ rows?$/ });
}
