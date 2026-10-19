// Runs inside the desktop window of a build with the `perf` feature. `PERF` is set by run.py,
// which puts its line above this file. Reports are image requests: the page may load images
// from dtfile:, and the measuring build writes down what was asked for.
addEventListener('DOMContentLoaded', () => {
  const invoke = (op, args) => window.__TAURI_INTERNALS__.invoke('call', { op, args });
  const report = (line) => {
    new Image().src = `dtfile://localhost/${encodeURIComponent(`perf/${JSON.stringify(line)}`)}?${Math.random()}`;
  };
  const q = (s) => document.querySelector(s);
  const all = (s) => [...document.querySelectorAll(s)];
  const frame = () => new Promise(requestAnimationFrame);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  async function until(test, ms = 120000) {
    const end = performance.now() + ms;
    while (performance.now() < end) {
      const v = test();
      if (v) return v;
      await frame();
    }
    throw new Error(`timed out: ${test}`);
  }
  /** Nothing in `root` still says it is loading, and two frames have been drawn. */
  const settled = async (root) => {
    await until(() => !root().querySelector('.loading, [aria-busy="true"]'));
    await frame();
    await frame();
  };
  /** Frame intervals from now, while `act` runs and for `ms` after. */
  async function frames(act, ms = 700) {
    const gaps = [];
    let on = true;
    let last = performance.now();
    const tick = (t) => {
      gaps.push(t - last);
      last = t;
      if (on) requestAnimationFrame(tick);
    };
    await frame();
    last = performance.now();
    requestAnimationFrame(tick);
    await act();
    await sleep(ms);
    on = false;
    const sorted = gaps.slice().sort((a, b) => a - b);
    return {
      frames: gaps.length,
      median_ms: sorted[Math.floor(sorted.length / 2)],
      p95_ms: sorted[Math.floor(sorted.length * 0.95)],
      worst_ms: sorted.at(-1),
      over_25ms: gaps.filter((g) => g > 25).length,
    };
  }
  const rail = (name) => all('nav button').find((b) => b.getAttribute('aria-label') === name);
  const button = (name, root = document) =>
    [...root.querySelectorAll('button')].find((b) => b.textContent.trim() === name);
  const dialog = () => all('[role="dialog"]').at(-1);
  const escape = () =>
    dialog()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  const type = (input, value) => {
    input.value = value;
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const timed = async (act) => {
    const from = performance.now();
    await act();
    return Math.round((performance.now() - from) * 10) / 10;
  };

  const phases = {
    async idle() {},
    async sections() {
      const names = ['Money in', 'Money out', 'Cash calendar', 'Fee X-ray', 'Receivables',
        'Subscriptions', 'Disputes', 'Records and imports', 'Settings', 'Overview'];
      for (const name of names) {
        let ms;
        const f = await frames(async () => {
          ms = await timed(async () => {
            rail(name).click();
            await until(() => rail(name).getAttribute('aria-current') === 'page' && q('main h1'));
            await settled(() => q('main'));
          });
        });
        report({ kind: 'section', name, ms, ...f });
        await sleep(500);
      }
      for (const word of ['dairy', '120.00']) {
        q('.pill').click();
        const input = await until(() => q('[role="combobox"]'));
        await sleep(500);
        const ms = await timed(async () => {
          type(input, word);
          await until(() => q('#search-list [role="option"]'));
          await frame();
        });
        report({ kind: 'search', name: word, ms });
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        await sleep(700);
      }
      rail('Records and imports').click();
      await settled(() => q('main'));
      let open;
      const sheet = await frames(async () => {
        open = await timed(async () => {
          button('All transactions', q('main')).click();
          await until(() => dialog()?.querySelector('[data-i] button, [aria-rowindex] button'));
        });
      });
      report({ kind: 'sheet', name: 'All transactions', ms: open, ...sheet });
      // The box in the sheet with the most to scroll is the list itself.
      const room = (el) => el.scrollHeight - el.clientHeight;
      const list = [...dialog().querySelectorAll('*')]
        .filter((el) => /auto|scroll/.test(getComputedStyle(el).overflowY))
        .sort((a, b) => room(b) - room(a))[0];
      const scroll = await frames(async () => {
        for (let i = 0; i < 120; i++) {
          list.scrollTop += 40;
          await frame();
        }
      }, 100);
      report({ kind: 'scroll', name: 'ledger', ...scroll });
      // Ten further pages: go to the end and wait for the list to grow.
      const pages = [];
      for (let i = 0; i < 10; i++) {
        const height = list.scrollHeight;
        if (height <= list.clientHeight) break;
        const ms = await timed(async () => {
          list.scrollTop = list.scrollHeight;
          list.dispatchEvent(new Event('scroll'));
          await until(() => list.scrollHeight > height, 5000).catch(() => {});
        });
        // No growth means the last page was already there.
        if (list.scrollHeight === height) break;
        pages.push(ms);
      }
      report({ kind: 'paging', name: 'ledger', pages_ms: pages });
      report({ kind: 'sheet_close', name: 'ledger', ...(await frames(async () => escape())) });
      await sleep(500);
      const theme = () => all('button').find((b) => /^Switch to (dark|light)$/.test(b.getAttribute('aria-label') ?? ''));
      for (let i = 0; i < 2; i++) {
        report({ kind: 'theme', name: theme().getAttribute('aria-label'), ...(await frames(async () => theme().click())) });
        await sleep(500);
      }
      rail('Overview').click();
      await settled(() => q('main'));
      await sleep(500);
      const trail = button('Follow the money');
      if (trail) {
        report({ kind: 'sheet_open', name: 'money trail', ...(await frames(async () => trail.click(), 1200)) });
        report({ kind: 'sheet_close', name: 'money trail', ...(await frames(async () => escape())) });
      }
    },
    async import() {
      const business_id = PERF.business;
      const found = await invoke('import_inspect', { business_id, source: { kind: 'path', path: PERF.file } });
      const job = await invoke('import_commit', {
        business_id,
        inspection_id: found.inspection_id,
        source_kind: found.detected,
        mapping: found.mapping.map(({ field, column }) => ({ field, column })),
        options: found.options,
      });
      let done = false;
      let answer = 0;
      const watch = (async () => {
        while (!done) {
          answer = Math.max(answer, await timed(() => invoke('business_list', null)));
          await sleep(500);
        }
      })();
      let state;
      const started = performance.now();
      const f = await frames(async () => {
        while (true) {
          state = await invoke('job_get', { job_id: job.job_id });
          if (!['queued', 'running'].includes(state.status)) break;
          await sleep(250);
        }
      }, 0);
      done = true;
      await watch;
      report({ kind: 'import', status: state.status, ms: Math.round(performance.now() - started),
        rows: found.total_rows, slowest_answer_ms: answer, ...f });
    },
  };

  (async () => {
    try {
      // The first useful screen: a heading with the figures under it, or the offer to import.
      await until(() => q('main h1') && !q('main .loading, main [aria-busy="true"]') &&
        /\$|Import records/.test(q('main').textContent));
      await frame();
      await frame();
      report({ kind: 'ready', at: Date.now(), page_ms: Math.round(performance.now()), visible: !document.hidden });
      await sleep(1500);
      await phases[PERF.phase]?.();
      report({ kind: 'done' });
    } catch (e) {
      report({ kind: 'error', message: `${String(e?.message ?? JSON.stringify(e)).slice(0, 200)} | on screen: ${document.body.innerText.slice(0, 200)}` });
    }
  })();
});
