// The 404 page is self-contained, so it holds together at any depth of address.
import { createHash } from 'node:crypto';
import { writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const home = (process.env.SITE_URL || './').replace(/\/?$/, '/');
const css = `html{color-scheme:light dark;background:#c8c8cc;color:#131314}
body{margin:0;min-height:100vh;display:grid;place-content:center;justify-items:start;gap:16px;padding:24px;font:17px/1.55 system-ui,sans-serif}
h1{margin:0;font-size:clamp(32px,6vw,56px);letter-spacing:-.036em;line-height:1.04}p{margin:0}
a{display:inline-flex;align-items:center;min-height:44px;padding:0 20px;border-radius:999px;background:#414142;color:#fbfbfc;text-decoration:none;font-weight:600}
a:focus-visible{outline:2px solid #2f5fd0;outline-offset:3px}
@media(prefers-color-scheme:dark){html{background:#18181b;color:#f4f4f6}a{background:#ececef;color:#18181a}}`;
const hash = createHash('sha256').update(css).digest('base64');
await writeFile(
  fileURLToPath(new URL('../dist/404.html', import.meta.url)),
  `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'sha256-${hash}'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Page not found · DepositTrail</title>
<style>${css}</style>
</head>
<body>
<h1>This page is not here</h1>
<p>The address may have changed. The downloads and documentation start from the home page.</p>
<a href="${home}">Go to DepositTrail</a>
</body>
</html>
`,
);
