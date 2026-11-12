# DepositTrail website

Static site for https://github.com/trishsai/deposittrail. It builds into `dist/` with relative
paths, loads nothing from anywhere else and has no analytics.

```sh
npm ci
npm run build      # pages from the captures, release.json and ../docs
npm run preview
npm run check      # size budgets, both browser engines, four widths, keyboard, frames
```

Set `SITE_URL=https://…/` when building for publication, so that the social image, canonical
links and the 404 page use full addresses.

## Publishing

The site is at https://deposittrail.vercel.app. Deploy the contents of `dist/`, which include
`vercel.json` with the headers.

## Release step

Fill `src/release.json` and build again. While it is empty the site says "Not published yet".

```json
{
  "version": "0.1.0",
  "date": "YYYY-MM-DD",
  "mac": { "file": "name.dmg", "bytes": 0, "sha256": "…" },
  "windows": { "file": "name-setup.exe", "bytes": 0, "sha256": "…" }
}
```

Files are linked at `releases/download/v<version>/<file>`.

## Retaking the pictures

Run the bridge on a throwaway copy of the sample business and the interface against it, then:

```sh
npm run capture -- http://127.0.0.1:1436 http://127.0.0.1:7886
```

It replaces `public/shots/`, `public/og.jpg`, `src/shots.json` and `src/shots.css`. The camera
aims at elements it finds on screen, and the script stops if something the text relies on (the
broken route, a tight week, the sample business) is not there.
