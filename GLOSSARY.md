# Glossary

Terms that name a concept in the code. Pixel-art terms (asset, frame, layer, palette, tileset, autotile) are explained in [docs](docs/).

- **Export plan**: the export files one export request writes for an asset revision (`planExport` in `src/export-plan.ts`). The export window, the download route and `export_asset` all read it.
- **Export file**: one file of an export plan: its export key, file name, MIME type and content (an image, GIF frames, JSON data, text or the project file).
- **Export key**: the download route's `format` value that serves one export file, such as `sheet` or `sheet-json`; it fixes the file's extension and MIME type.
- **Unity texture**: the PNG or sheet that a Unity export writes next to its manifest, always at 1×; its download link leaves out `scale`.
