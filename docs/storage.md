# Storage

All projects, assets, revisions and runs live in `pixelator.sqlite` in the data folder; exports go to `exports/` beside it. For a backup, stop the app and copy the folder.

| Pixelator | Data folder |
| --- | --- |
| From source | `data/` in the repository |
| Release on Windows | `%LOCALAPPDATA%\Pixelator` |
| Release on macOS | `~/Library/Application Support/Pixelator` |
| Release on Linux | `$XDG_DATA_HOME/Pixelator`, by default `~/.local/share/Pixelator` |

The app prints the folder when it starts. Set `PIXELATOR_DATA_DIR` to use another one, for example to open the projects of a repository in a release.

Only one Pixelator process can open a database at a time. The app keeps it open while it runs; [headless agents](mcp.md#headless-over-stdio) open it for one message at a time and go through the app while that runs. The adjacent `pixelator.sqlite.lock` file can stay in place after shutdown. The operating system releases the lock when the process exits. `pixelator.sqlite.port` tells headless agents the port of the running app; the next process to open the database removes a leftover one.

## Revisions

Every revision keeps the complete document, so any earlier state can be shown or restored. Rasters repeat heavily across frames and layers, which is why revisions are stored gzip-compressed. Revisions written by earlier versions are plain JSON text; they stay readable and are left as they are.

## Shrinking an older database

```powershell
npm run compact
```

Stop the app first and keep a copy of the data folder. The command packs every plain-text revision and returns the freed space to the file system; the content of each revision stays the same. On the database behind the README banners (26 revisions, the largest a 320×96 animation with 48 frames and 17 layers) it reduced the file from 579 MB to 3.3 MB.

Earlier versions of Pixelator cannot read packed revisions. A project file from the export window (`.pixelator.json`) stays plain JSON and can be imported anywhere.
