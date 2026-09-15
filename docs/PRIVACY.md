# Privacy

Your records stay on your computer. DepositTrail has no account, no server of its own, no
analytics, no crash reporting and no automatic updates, and its code sends nothing over the
internet.

## Where the data is

| System  | Folder                                                   |
| ------- | -------------------------------------------------------- |
| macOS   | `~/Library/Application Support/app.deposittrail.desktop` |
| Windows | `%APPDATA%\app.deposittrail.desktop`                     |

Setting `DEPOSITTRAIL_DATA_DIR` to a full path uses that folder instead.

| Item                  | What it holds                                                |
| --------------------- | ------------------------------------------------------------ |
| `deposittrail.sqlite` | All records, settings, investigations and the activity log. |
| `files/`              | Copies of the files you imported.                            |
| `pages/`              | Page images drawn from PDFs.                                 |
| `exports/`            | Exports and backups saved without choosing another place.    |
| `safety/`             | Copies of your data made just before a restore.              |
| `sample/`             | The made-up files of the sample business, if you loaded it.  |

The window's size and position are kept in a small separate settings file, and the system web
view keeps its own cache elsewhere in your user folder.

## The local model

Asking a question works without any model. If [Ollama](https://ollama.com) and a model are
installed, the app can use them on this computer to explain the findings. It sends the question,
the findings and the rows the model asks to see to Ollama at a loopback address, so they do not
leave the computer. When the morning brief is worded by the model, the brief's sentences are sent
the same way, and nothing is saved. Models run by a cloud service are never listed or used. You download models
yourself, with Ollama. The model is unloaded after a short idle time. The `ai.enabled` setting
turns it off.

## What leaves the computer

Only what you take out yourself:

- **Export** writes one business's records and imported files to a zip file. It is not
  encrypted.
- **Backup** writes everything to one file, encrypted with your passphrase unless you choose
  otherwise.
- **Exports from other screens**, such as dispute packets, go where you save them.

## Deleting

Deleting a business asks you to type its exact name. It removes the business's records, its
imported files and its activity log, and empties `pages/`, `exports/` and `safety/`, including
exports and safety copies of other businesses. It then rewrites the database so the deleted
text does not remain in it. Deleting the sample business also removes `sample/`, which holds only
the made-up sample files. Removing the whole data folder removes everything the app keeps.

Uninstalling the app leaves the data folder, unless you tick "Delete the application data" in
the Windows uninstaller. See [SECURITY.md](../SECURITY.md) for what deletion cannot reach.
