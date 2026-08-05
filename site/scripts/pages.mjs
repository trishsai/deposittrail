// Writes pages/*.html from the captures, release.json and the repository's docs.
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { marked } from 'marked';

const at = (p) => fileURLToPath(new URL(`../${p}`, import.meta.url));
const json = async (p) => JSON.parse(await readFile(at(p), 'utf8'));
const { shots } = await json('src/shots.json');
const release = await json('src/release.json');
const mark = (await readFile(at('../brand/mark.svg'), 'utf8'))
  .replace(/fill="#1c1c1d"/g, 'fill="currentColor"')
  .replace('role="img" aria-label="DepositTrail"', 'aria-hidden="true" class="mark"');

const REPO = 'https://github.com/trishsai/deposittrail';
const SITE = (process.env.SITE_URL || '').replace(/\/?$/, process.env.SITE_URL ? '/' : '');
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');

/** A captured image, in both themes and both formats. `lazy: false` loads it with the page. */
function picture(name, alt, sizes, { base = '', eager = false, narrow, cls = '', deferred = false } = {}) {
  const shot = (n) => {
    if (!shots[n]) throw new Error(`No capture called ${n}. Run npm run capture.`);
    return shots[n];
  };
  const set = (n, theme, type) => shot(n).widths.map((w) => `${base}shots/${n}-${theme}-${w}.${type} ${w}w`).join(', ');
  const d = deferred ? 'data-' : '';
  const source = (n, theme, type, media) =>
    `<source ${media ? `media="${media}" ` : ''}type="image/${type}" ${d}srcset="${set(n, theme, type)}" sizes="${sizes}" width="${shot(n).width}" height="${shot(n).height}">`;
  const group = (n, media) => {
    const and = (m) => [m, media].filter(Boolean).join(' and ');
    return (
      ['avif', 'webp'].map((t) => source(n, 'dark', t, and('(prefers-color-scheme: dark)'))).join('') +
      ['avif', 'webp'].map((t) => source(n, 'light', t, media)).join('')
    );
  };
  const s = shot(name);
  const w = s.widths[0];
  return `<picture${cls ? ` class="${cls}"` : ''}>${narrow ? group(narrow, '(max-width: 600px)') : ''}${group(name)}<img ${d}src="${base}shots/${name}-light-${w}.webp" alt="${esc(alt)}" width="${s.width}" height="${s.height}" loading="${eager ? 'eager' : 'lazy'}" decoding="async"></picture>`;
}

const size = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
const when = (iso) =>
  new Intl.DateTimeFormat('en-US', { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(`${iso}T00:00:00Z`));
const platforms = {
  mac: { name: 'Mac', what: 'Disk image for Apple silicon and Intel', about: 'about 13 MB', check: 'shasum -a 256' },
  windows: { name: 'Windows', what: 'Installer for Windows 10 and 11, x64', about: 'about 6 MB', check: 'Get-FileHash' },
};
const published = (p) => release.version && p.file && p.sha256 && p.bytes;

function download(key) {
  const p = release[key];
  const k = platforms[key];
  const ok = published(p);
  const action = ok
    ? `<a class="button dark" href="${REPO}/releases/download/v${esc(release.version)}/${encodeURIComponent(p.file)}">Download for ${k.name}</a>`
    : `<p class="pill">Not published yet</p>`;
  const detail = ok
    ? `<dl>
<div><dt>Version</dt><dd>${esc(release.version)}${release.date ? `, ${when(release.date)}` : ''}</dd></div>
<div><dt>Size</dt><dd>${size(p.bytes)}</dd></div>
<div><dt>File</dt><dd>${esc(p.file)}</dd></div>
<div><dt>SHA-256</dt><dd><code>${esc(p.sha256)}</code></dd></div>
</dl>`
    : `<p class="quiet">Version 0.1.0, ${k.about}. The file, its date and its SHA-256 checksum appear here when the release is published.</p>`;
  return `<article class="get ${key}">
<div class="get-h"><div><h3>${k.name}</h3><p>${k.what}</p></div>${action}</div>
${detail}
</article>`;
}

const heroDownloads = () =>
  ['mac', 'windows']
    .map((k) => `<a class="button${k === 'mac' ? ' dark' : ''}" href="#download">Download for ${platforms[k].name}</a>`)
    .join('');

const csp =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'";

function shell({ title, description, base, body, script = false, cls = '', path = '' }) {
  const link = (h) => (h.startsWith('#') && cls !== 'home' ? `${base}index.html${h}` : h);
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${esc(title)}</title>
<meta name="description" content="${esc(description)}">
<meta property="og:type" content="website">
<meta property="og:title" content="${esc(title)}">
<meta property="og:description" content="${esc(description)}">
<meta property="og:image" content="${SITE || base}og.jpg">
<meta property="og:image:alt" content="The DepositTrail overview screen, showing the fictional sample business">
${SITE ? `<meta property="og:url" content="${SITE}${path}">\n<link rel="canonical" href="${SITE}${path}">` : ''}
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${base}icon.svg" type="image/svg+xml">
${script ? `<script src="${base}head.js"></script>` : ''}
<link rel="stylesheet" href="${base ? '../' : ''}../src/site.css">
</head>
<body class="${cls}">
<a class="skip" href="#main">Skip to the content</a>
<header class="top">
<a class="brand" href="${base}index.html">${mark}<span>DepositTrail</span></a>
<nav aria-label="Site">
<a href="${link('#how')}">How it works</a>
<a href="${link('#yours')}">Privacy</a>
<a href="${base}docs/getting-started.html">Docs</a>
<a href="${REPO}">GitHub</a>
<a class="button dark" href="${link('#download')}">Download</a>
</nav>
</header>
${body}
<footer class="foot">
<p>Every screen on this site shows Juniper Street Bakehouse, a fictional business.</p>
<p><a href="${base}docs/getting-started.html">Getting started</a><a href="${base}docs/import-formats.html">Import formats</a><a href="${base}docs/how-matching-works.html">How matching works</a><a href="${base}docs/privacy.html">Privacy</a><a href="${REPO}">Source, MIT licence</a></p>
</footer>
${script ? `<script type="module" src="../src/main.ts"></script>` : ''}
</body>
</html>
`;
}

/* ---- home ---- */

const full = '(min-width: 1200px) 1059px, 94vw';
const stops = [
  {
    id: 'route',
    label: 'Money route',
    title: 'The break shows where the money stopped',
    text: 'The overview lays one amount out as a route: sales, processor balance, payout, bank. Where the bank has no record, the line breaks. “Follow the money” opens the rows behind every step.',
    alt: 'The money route: four stages from sales to the bank deposit, broken before the bank, which reads “Not landed”.',
  },
  {
    id: 'fees',
    label: 'Fee X-ray',
    title: 'What card payments really cost you',
    text: 'All processor fees divided by card sales, then split by kind. New fee names and unusual rises are listed beside it, and you can export a fee review to discuss with your processor.',
    alt: 'Fee X-ray: the fee rate as a large statement beside stacked slabs for each kind of fee.',
  },
  {
    id: 'cash',
    label: 'Cash calendar',
    title: 'The week to plan for',
    text: 'The weeks ahead stand side by side with what is due in each. Move a customer’s payment later or a bill to another day and the balance path moves with it. It is an estimate, not a guaranteed balance.',
    alt: 'Cash calendar: six weeks as standing cards, the tight week notched, with a balance line across them.',
  },
];

const steps = [
  ['drop', 'You drop in your files', 'Bank, Square and Stripe exports, invoice and bill lists, and PDFs. Drop them on the window.', 'The records screen, with a place to drop a file and the files already imported.'],
  ['read', 'It reads them', 'It works out what each file is, shows how every column will be used and says how sure it is. You correct it before anything is imported.', 'The import screen, showing each column of a bank file and the field it becomes.'],
  ['follow', 'It follows each amount', 'Sales are tied to fees, payouts and deposits, with the sum written out. Only an exact and unique match confirms itself.', 'The money trail for one payout: four stages and the sum that explains the amount.'],
  ['decide', 'You decide', 'Anything less certain waits for you. Approve the suggestion, link the records by hand or dismiss it. Decisions can be undone.', 'A deposit waiting for a decision, with its evidence and a suggested match.'],
];

const questions = [
  ['cash', 'How much cash do I have?', 'The latest balances in your imported bank records, with their date.'],
  ['money', 'Where is the money from these sales?', 'Each route from sale to bank, and where it stops.'],
  ['invoices', 'Which invoices might this transfer pay?', 'Suggested matches with their source rows, for you to approve.'],
  ['fees', 'Which fees changed?', 'New fee names and unusual rises, with the arithmetic.'],
  ['weeks', 'What could hurt the next few weeks?', 'What is due each week, and which weeks run short.'],
  ['friday', 'Can we pay this bill on Friday?', 'The lowest balance that follows if you do.'],
  ['late', 'Who owes me, and who is late?', 'Open invoices by age, with each customer’s habit.'],
  ['prices', 'Are supplier prices rising?', 'Price per unit, even when the pack got smaller.'],
  ['subs', 'Which subscriptions got more expensive?', 'Recurring charges found in your records, with the old and new price.'],
  ['packet', 'What is missing for this chargeback?', 'A checklist of evidence, and the deadline when your records hold one.'],
];

const curve = `<svg class="curve" viewBox="0 0 1440 120" preserveAspectRatio="none" aria-hidden="true"><path d="M0 120V14C0 6 6 2 16 2H470C610 2 640 104 780 112H1424C1434 112 1440 115 1440 120Z"/></svg>`;

const home = shell({
  title: 'DepositTrail: know where every dollar came from',
  description:
    'A local-first desktop app for Mac and Windows that follows a small business’s money from the sale to the bank and shows where it stopped.',
  base: '',
  cls: 'home',
  script: true,
  body: `<main id="main">
<div class="journey">
<div class="stage">
<div class="hero">
<h1>Know where every dollar came from</h1>
<p>DepositTrail follows your money from the sale to the bank, on your own Mac or Windows computer.</p>
</div>
<div class="lens" aria-hidden="true">
<div class="world">
<div class="scene" data-scene="overview">${picture('overview', '', full, { eager: true })}${picture('tile-route', '', '100vw', { cls: 'tile tile-route', deferred: true })}</div>
<div class="scene" data-scene="fees">${picture('fees', '', full, { deferred: true })}${picture('tile-fees', '', '100vw', { cls: 'tile tile-fees', deferred: true })}</div>
<div class="scene" data-scene="cash">${picture('cash', '', full, { deferred: true })}${picture('tile-cash', '', '100vw', { cls: 'tile tile-cash', deferred: true })}</div>
<svg class="lip" viewBox="0 0 100 100" preserveAspectRatio="none"><path vector-effect="non-scaling-stroke"/></svg>
</div>
</div>
<figure class="still">${picture('overview', 'The DepositTrail overview screen for the sample business.', full, { eager: true })}</figure>
<div class="stops">
${stops
  .map(
    (s, i) => `<article class="stop" id="stop-${s.id}" data-stop="${i + 1}">
${picture(`crop-${s.id}`, s.alt, '(min-width: 900px) 860px, 94vw', { narrow: `close-${s.id}`, cls: 'crop' })}
<div class="cap"><h2>${esc(s.title)}</h2><p>${s.text}</p></div>
</article>`,
  )
  .join('\n')}
</div>
<div class="end"><p>One window, on your own computer.</p><div class="acts">${heroDownloads()}</div></div>
<nav class="dots" aria-label="Tour stops">
${['Overview', ...stops.map((s) => s.label), 'Download'].map((l, i) => `<button type="button" data-go="${i}">${l}</button>`).join('')}
</nav>
</div>
</div>

<div class="reading">
${curve}
<section id="how" class="how" aria-labelledby="how-h">
<h2 id="how-h">From a folder of exports to a decision</h2>
<ol class="route">
${steps
  .map(
    ([k, title, text, alt]) => `<li><div class="say"><h3>${title}</h3><p>${text}</p></div>
<figure>${picture(`step-${k}`, alt, '(min-width: 900px) 660px, 94vw')}</figure></li>`,
  )
  .join('\n')}
</ol>
</section>

<section class="asks" aria-labelledby="asks-h">
<h2 id="asks-h">Ten things an owner asks</h2>
<ul>
${questions
  .map(([k, q, a]) => {
    const s = shots[`q-${k}`];
    return `<li><a href="shots/q-${k}-light-${s.widths.at(-1)}.webp" data-shot="q-${k}" data-alt="${esc(`${q} ${a}`)}">
<span class="thumb">${picture(`q-${k}`, '', '(min-width: 600px) 190px, 120px')}</span>
<span class="q"><b>${q}</b><span>${a}</span></span></a></li>`;
  })
  .join('\n')}
</ul>
</section>

<section id="yours" class="yours" aria-labelledby="yours-h">
<h2 id="yours-h">Your records stay on your computer</h2>
<p class="lead">No account, no server of its own, no analytics, no crash reporting and no automatic updates. The app’s code sends nothing over the internet.</p>
<div class="two">
<div>
<h3>What is stored, and where</h3>
<p>The database, copies of the files you imported, page images of PDFs, exports and safety copies, all in one folder:</p>
<dl class="paths"><div><dt>Mac</dt><dd><code>~/Library/Application Support/app.deposittrail.desktop</code></dd></div><div><dt>Windows</dt><dd><code>%APPDATA%\\app.deposittrail.desktop</code></dd></div></dl>
<h3>What leaves it</h3>
<p>Only what you take out yourself: an export, a backup, or a file such as a dispute packet, saved where you choose. Exports are not encrypted. Backups are, unless you choose otherwise.</p>
<h3>The optional local model</h3>
<p>Every figure works without one. If you install <a href="https://ollama.com">Ollama</a> and download a model, the app can use it on this computer to explain its findings. It talks to it at a loopback address only, cloud models are never listed, and it can read but not change anything.</p>
</div>
<div class="not">
<h3>What is not protected</h3>
<ul>
<li><b>The working database is not encrypted.</b> Disk encryption is your operating system’s job: turn on FileVault on a Mac or BitLocker on Windows.</li>
<li>Software running as you, and an administrator of the computer, can read the data.</li>
<li>Exports and unencrypted backups can be read by anyone who has the file.</li>
<li>A forgotten backup passphrase cannot be recovered.</li>
<li>The local model can still be wrong. Compare what it writes with the source rows.</li>
<li>The installers are not signed, so your system cannot confirm who built them.</li>
</ul>
<p><a href="docs/privacy.html">The full privacy and security notes</a></p>
</div>
</div>
</section>

<section class="files" aria-labelledby="files-h">
<h2 id="files-h">Files it reads</h2>
<table>
<tbody>
<tr><th scope="row">Bank and card</th><td>Statement CSV</td></tr>
<tr><th scope="row">Square</th><td>Sales, transfers and item sales</td></tr>
<tr><th scope="row">Stripe</th><td>Balance, payouts, payments, refunds and disputes</td></tr>
<tr><th scope="row">Money owed to you</th><td>Invoice and customer payment lists</td></tr>
<tr><th scope="row">Money you owe</th><td>Vendor bills, bill lines and credits</td></tr>
<tr><th scope="row">Goods</th><td>Purchase orders, receiving records, products and inventory counts</td></tr>
<tr><th scope="row">PDF</th><td>Invoices and bills, processor statements and contracts, scanned pages read with your system’s own text recognition</td></tr>
<tr><th scope="row">Anything else in rows</th><td>Map the columns once and save it as a template</td></tr>
</tbody>
</table>
<p class="quiet">Spreadsheet files (.xlsx) are refused; save them as CSV. Square publishes no column list, so its column names come from community reports and can be remapped by hand. <a href="docs/import-formats.html">All import formats</a></p>
</section>

<section id="download" class="download" aria-labelledby="dl-h">
<h2 id="dl-h">Download</h2>
${download('mac')}
${download('windows')}
<div class="two open">
<div>
<h3>Opening it on a Mac</h3>
<p>The app is not signed or notarized, so macOS stops it the first time.</p>
<ol><li>Open the disk image and drag DepositTrail to Applications.</li><li>Open it once, and close the warning.</li><li>In System Settings, choose Privacy &amp; Security, scroll down and choose Open Anyway.</li></ol>
<p class="quiet">On macOS 14 and earlier you can instead Control-click the app and choose Open.</p>
</div>
<div>
<h3>Opening it on Windows</h3>
<p>The installer is not signed, so SmartScreen says “Windows protected your PC”.</p>
<ol><li>Choose More info.</li><li>Check that the file is the one you downloaded from the releases page.</li><li>Choose Run anyway.</li></ol>
</div>
</div>
<p class="quiet">To check a file, run <code>shasum -a 256</code> (Mac, Terminal) or <code>Get-FileHash</code> (Windows, PowerShell) on it and compare the result with the checksum above. All releases are on the <a href="${REPO}/releases">releases page</a>.</p>
</section>

<section class="source" aria-labelledby="src-h">
<h2 id="src-h">Open source</h2>
<p>DepositTrail is MIT licensed. Read the code, build it yourself or report a problem.</p>
<p><a class="button" href="${REPO}">DepositTrail on GitHub</a></p>
<p class="quiet">The pictures on this page are the running app with a sample business, Juniper Street Bakehouse, which is fictional.</p>
</section>
</div>
<dialog class="peek" aria-label="Larger picture"><form method="dialog"><button class="button">Close</button></form><div></div></dialog>
</main>`,
});

/* ---- docs ---- */

const docs = [
  ['getting-started', 'Getting started', ['content/getting-started.md']],
  ['import-formats', 'Import formats', ['../docs/IMPORT_FORMATS.md']],
  ['privacy', 'Privacy', ['../docs/PRIVACY.md', '../SECURITY.md']],
  ['how-matching-works', 'How matching works', ['content/how-matching-works.md']],
];

function render(md) {
  return (
    marked
      .parse(md, { async: false })
      .replace(/<table>/g, '<div class="scroll" tabindex="0"><table>')
      .replace(/<\/table>/g, '</table></div>')
      // Links between repository files point at the pages that carry them.
      .replace(/href="(?:\.\.\/SECURITY\.md|docs\/PRIVACY\.md)"/g, 'href="privacy.html"')
  );
}

// The app's tokens are the one source; the site follows the system for light or dark.
const tokens = await readFile(at('../app/src/lib/design/tokens.css'), 'utf8');
const dark = /:root\[data-theme='dark'\] \{([^}]*)\}/;
if (!dark.test(tokens)) throw new Error('tokens.css no longer has the dark block this build expects.');
await writeFile(at('src/tokens.gen.css'), tokens.replace(dark, '@media (prefers-color-scheme: dark) {\n:root {$1}\n}'));

await mkdir(at('pages/docs'), { recursive: true });
await writeFile(at('pages/index.html'), home);
for (const [slug, title, files] of docs) {
  const parts = await Promise.all(files.map((f) => readFile(at(f), 'utf8')));
  // A second file joins the page one heading level down.
  const md = parts.map((p, i) => (i ? p.replace(/^(#+) /gm, '#$1 ') : p)).join('\n');
  await writeFile(
    at(`pages/docs/${slug}.html`),
    shell({
      title: `${title} · DepositTrail`,
      description: `${title} for DepositTrail, the local-first money app for Mac and Windows.`,
      base: '../',
      cls: 'doc',
      path: `docs/${slug}.html`,
      body: `<main id="main" class="page">
<nav class="contents" aria-label="Documentation">${docs.map(([s, t]) => `<a href="${s}.html"${s === slug ? ' aria-current="page"' : ''}>${t}</a>`).join('')}</nav>
<article class="prose">${render(md)}</article>
</main>`,
    }),
  );
}
