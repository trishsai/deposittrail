# Security

DepositTrail holds a business's money records on one computer. This page says what it protects
against, how, and what it does not protect against. What data is kept and where is in
[docs/PRIVACY.md](docs/PRIVACY.md).

Please report a suspected security problem privately, not in a public issue: use "Report a
vulnerability" on the [Security page](https://github.com/trishsai/deposittrail/security). If
that button is not there, open an issue that asks for a private contact and gives no details.
Do not send real financial records.

## What is protected

**Other users of the same computer.** On macOS the data folder can be opened only by your
account (folder mode 700). On Windows it sits in your user profile, and the app also asks
Windows to limit it to your account and the system account. An administrator can still get in.

**Imported files that are hostile.** Text from a statement, bill or PDF is treated as data. It
is never run, and it cannot tell the app or the local model to do anything. Stored file names are
checked so that a record cannot point outside the data folder. Spreadsheet exports mark text
that a spreadsheet would otherwise run as a formula.

**The window.** The interface is loaded from the app itself and cannot load code or connect to
anything else. It can read or write only files you picked in a file dialog or dropped on the
window, apart from the app's own data folder.

**The local model.** It runs on this computer, and the app talks to it only at a loopback
address. It can read a fixed list of views through a separate read-only connection and can
change nothing. Every amount, date, rate and reference number it writes is looked up in your
records, and a sentence with one that is not there is removed. A change it or the built-in rules
suggest happens only when you approve it.

**Backups.** An encrypted backup uses XChaCha20-Poly1305 with a key made from your passphrase
by Argon2id (64 MiB, three passes). A wrong passphrase, a changed byte or a missing end makes
the restore fail before your data is touched. A restore also refuses a database whose layout is
not the app's own, such as one with added triggers, and saves a copy of the current data first.

**Records in the activity log.** Long account and card numbers and email addresses are masked
before they are written. The app writes no other log files.

## What is not protected

- **The working database is not encrypted.** Anyone who can read your account's files, or takes
  an unencrypted disk, can read it. Turn on FileVault (macOS) or BitLocker (Windows).
- **Software running as you** can read or change the data, watch what you type and read the
  app's memory. So can an administrator.
- **Unencrypted backups and all exports** are readable by anyone who has the file. A safety copy
  made while restoring an unencrypted backup is unencrypted too.
- **A weak passphrase** can be guessed. A forgotten one cannot be recovered. The app does not
  wipe passphrases from memory.
- **Deleting a business** removes it from the app's data folder and rewrites the database. It
  does not remove files you saved elsewhere, the original files you imported from, system
  backups such as Time Machine, or traces a solid-state drive keeps until it reuses the space.
- **The local model can still be wrong.** The check proves that a figure exists in your records,
  not that the sentence uses it correctly. Text in an imported file can influence its wording.
  Compare with the findings, which the app computes itself, and their source rows.
- **Another program on the loopback address.** If something else is listening where the app
  expects Ollama, it receives your question and the records used to answer it.
- **Ollama itself** is a separate program. The app starts it with cloud features off and never
  picks a cloud model. An Ollama server you started yourself follows your own settings. If the
  app is force-quit, a server it started may keep running.
- **Installers are not signed or notarized** yet, so the system cannot confirm who built them.

`dt-bridge` is a development tool that serves the data over HTTP on this computer. It is not
part of the desktop app; do not run it against real records.
