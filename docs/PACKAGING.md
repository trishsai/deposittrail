# Packaging

Settings are in `app/src-tauri/tauri.conf.json`, with Windows window settings in
`tauri.windows.conf.json`. [The installer workflow](../.github/workflows/build.yml) runs when
started by hand or when a tag beginning with `v` is pushed.

## How each installer is built

| | macOS | Windows |
|---|---|---|
| File | disk image (`.dmg`) | NSIS setup program (`.exe`) |
| Command, from `app/` | `npm run tauri -- build --target universal-apple-darwin --bundles dmg` | `npm run tauri -- build --bundles nsis` |
| Built on | `macos-15`, or `macos-15-intel` when chosen | `windows-2025` |
| Processors | Apple silicon and Intel, in one app | 64-bit x86 |
| Oldest system set | macOS 13.0 | not set by the project |
| Web view | the system's WebKit | Microsoft Edge WebView2; if it is missing, the setup program downloads it |
| Installs | by dragging into Applications | for the current user, under `%LOCALAPPDATA%\DepositTrail` |

Building needs stable Rust (1.90 or later) and Node with npm. A universal Mac build also needs
`rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

On a Mac, the disk image is arranged by Finder, which needs an unlocked screen. To build without
one, put `CI=true` before the command; the image then has the same contents in a plain window.

The workflow writes a SHA-256 file beside each installer. It then installs the app on the build
machine and uses it, with the scripts in [`app/tests/installed`](../app/tests/installed):

- **Windows** (`windows.mjs`): loads the sample business, opens every section in light and dark,
  asks the investigator a question, measures frame times, closes the app, opens it again and
  checks that the records are still there.
- **macOS** (`mac.swift`): takes the same steps through the accessibility interface, without the
  frame times, when the build machine allows it. When it does not, the workflow only opens the
  app, checks that its data file appears and says so in its log.

Both leave screen pictures with the workflow's results.

## What is in an installer

The app itself (the Rust engine with SQLite, and the sample generator), the built interface with
its two fonts and background pictures, and the icons. It does not contain the development
bridge, the command line tool, a language model or Ollama. See
[third-party software](../THIRD_PARTY.md). The installers carry the license texts
as `THIRD_PARTY_LICENSES.txt`, written by the same script.

## Where data lives, and uninstalling

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/app.deposittrail.desktop` |
| Windows | `%APPDATA%\app.deposittrail.desktop` |

The system web view keeps its own cache elsewhere in your user folder.

Removing the app leaves your data. On a Mac, dragging the app to the Trash removes only the
app; delete the folder above to remove the records. On Windows, the uninstaller has a
"Delete the application data" box that is not ticked; tick it, or delete the folder, to remove
the records. Exports and backups you saved elsewhere are never removed.

## Signing

Neither installer is signed with a publisher's certificate, and the Mac app is not notarized. It
is signed "ad hoc", which lets it run on Apple silicon but does not say who built it. Both
systems warn on first open; the steps are in the [README](../README.md#get-it).

## What was built and where it ran

Version 0.1.0. "Someone's own computer" is not a build machine. "GitHub's machine" means the installed
app was used there by the scripts described above. The second does not replace the first.

| Platform | Installer built | On someone's own computer | On GitHub's machine |
|---|---|---|---|
| macOS, Apple silicon | Yes | One MacBook Air (M2, macOS 15.6), by script; see below | Yes, macOS 15 |
| macOS, Intel | Yes, in the same file | Not tried | Yes, macOS 15 |
| Windows, 64-bit x86 | Yes | Not tried | Yes, Windows Server 2025 |

On the MacBook Air, a script pressed the controls of a build made on that computer: it loaded the
sample, opened every section in light and dark, opened and canceled file dialogs, used the
menus, resized the window down to its smallest size, quit, and found the records after opening
again. The released disk image was then opened there, checked, and seen to start and close.

Nobody has yet tried these by hand on any computer: dropping files from Finder or File Explorer,
printing, moving the window by its top edge, or the warnings the system shows for an app
that is not signed. Windows 10 and 11 were not tried; Windows Server 2025 shares its base with
Windows 11.
