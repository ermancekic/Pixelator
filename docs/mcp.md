# Connect MCP

There are two ways: over HTTP to the running app, or [headless over stdio](#headless-over-stdio), where the client starts Pixelator itself.

Over HTTP, Pixelator must be running (`pixelator` from a [release](https://github.com/ermancekic/Pixelator/releases/latest), `npm start` from source) and the MCP server must be switched on.

## Codex and Claude Code

```powershell
# Codex
codex mcp add pixelator --url http://127.0.0.1:4317/mcp

# Claude Code
claude mcp add --transport http pixelator http://127.0.0.1:4317/mcp --scope user
```

## Antigravity

This repository includes the [workspace configuration](../.agents/mcp_config.json). For other workspaces, add this entry to the existing `mcpServers` under **MCP Servers → Manage MCP Servers → View raw config**:

```json
{
  "mcpServers": {
    "pixelator": {
      "serverUrl": "http://127.0.0.1:4317/mcp"
    }
  }
}
```

Keep existing servers and run **Refresh**. See the [Antigravity MCP documentation](https://antigravity.google/docs/mcp).

## Headless over stdio

For agents only: no editor, no running service, no open port and no Node.js. The client starts and stops Pixelator itself. Use the program from a [release](https://github.com/ermancekic/Pixelator/releases/latest), or build it with `cargo build --release -p pixelator` (`target/release/pixelator`).

```powershell
# Claude Code
claude mcp add --scope user pixelator -- C:\path\to\pixelator-windows-x64\pixelator.exe stdio

# Codex
codex mcp add pixelator -- C:\path\to\pixelator-windows-x64\pixelator.exe stdio
```

Other clients take the same as `"command"` and `"args": ["stdio"]`. With Node.js installed, `npm --prefix C:\path\to\Pixelator run -s mcp:stdio` builds and starts it in one step (behind `cmd /c` on Windows).

- All tools work as over HTTP. `export_asset` returns file paths without download links.
- Projects live in the same [data folder](storage.md) the app uses; `PIXELATOR_DATA_DIR` selects another.
- Several agents can work at the same time. Each takes the database for one message; the others wait their turn, up to 30 seconds.
- The app can start and stop at any time. While it runs, messages go through it, so the editor shows the agent and its changes live, and its MCP switch applies. As with every start of the app, active runs become interrupted; `resume_run` continues them.
- A run whose client was closed stays active and continues with its `runId`.
- `PIXELATOR_URL` connects to one particular service instead (local addresses only) and never opens the database itself.

## Tools for agents

- Every answer is one JSON text, after the images if there are any. It is not repeated as `structuredContent`, because some clients hand both copies to the model.
- `rows` (operation) and `read_pixels`: write and read rasters compactly as character rows (`.` transparent, `1`–`9`, `a`–`w` = palette index 1–32). The legend shows each color with its role name.
- `inspect_asset` with `scales: [1, 8]`: native and enlarged view in one call; without `scale`/`scales` the zoom aims at about 1024 px. Animations show as one sprite sheet, optionally with `onion`. Transparent pixels show on a checkerboard; `background: "#RRGGBB"` paints the game background instead and `"none"` keeps real transparency, which clients show as white or black.
- Inspection aids: `rect` zooms into a region, `layerIds` isolates layers, `grid` adds a coordinate grid with numbered rulers, `mode: "silhouette" | "values"` shows shape or brightness only, `compareRevision` fades what stayed the same since an earlier revision and marks erased pixels. The response notes images that many vision clients shrink: above about 1568 px on the long edge or about 1.2 megapixels (1092×1092).
- Colors: an asset keeps the color budget it was created with (the preset's palette size). Set `maxColors` (up to 255) in `create_asset` or the project style, or raise it later with the `palette` operation's `maxColors`. Palettes above 32 colors write and read rows with `encoding: "hex"`: two characters per pixel, `..` transparent, `01`-`ff` for indices 1-255.
- `import_png` brings an existing PNG, sprite sheet or Aseprite file (`.aseprite`, `.ase`) in as an asset, from a local `path` or, for a PNG, `pngBase64`. An Aseprite file keeps layers, frames, tags and color names; `notes` names what it lost ([details](editor.md#import)); `update_asset` renames and retags; `list_runs` finds interrupted runs for `resume_run`.
- When `get_asset` selects `frameIds`, it returns them in timeline order with fully included tags renumbered to that selection. The stdio bridge accepts responses up to 128 MiB. For larger assets, select fewer frames or use `read_pixels` for a region.
- `inspect_assets`: several assets side by side in one image (`assetIds`, or `projectId` with `q`/`type`), numbered and on a shared background. The same sheet for a whole project: `GET /api/projects/<id>/contact-sheet?scale=4&background=%23808080`.
- `apply_operations` responds compactly (new `revisionId`, diff, validation, `warnings`); `response: "full"` returns the full summary. A rejected batch names the failing entry (`operations[i]`, `operationIndex`) with the offending row or coordinate. The validation lists the positions of isolated and stray pixels. The tool schema describes every operation.
- Drawing aids: `curve` draws a pixel-perfect quadratic or cubic Bézier curve. `gradient` fills a box through up to 16 colors, dithered (default) or in even bands, optionally only over opaque pixels (`preserveTransparency`). `rect`, `ellipse`, `polygon` and `fill` take a dither `pattern` (`checker`, `bayer-12`, `bayer-25`, `bayer-75`, `lines-h`, `lines-v`, `diagonal`) with an optional `secondary` color. `outline` with `darken` shades each outline pixel from the palette ramp of the color it touches.
- `mirror` copies one half (`from`: `left`, `right`, `top`, `bottom`) of the layer or `rect` onto the opposite half, mirrored.
- `rotate_free` turns the layer or `rect` by any angle (`degrees`, clockwise) around `pivot`, without new colors.
- `pose` makes frames from one drawing: `parts` names the layers that move, each with its `joint` and optionally its `parent`; every entry of `poses` gives a `frameId`, `moves` (`degrees`, `dx`, `dy` per layer) and optionally the `ground` row to stand on. The frames must exist; layers that are no part stay. For figures below about 24 px, moving limbs reads better than turning them.
- `apply_operations` with `view` returns an image with the answer and saves an `inspect_asset` call: `changes` shows the changed area with four pixels around it in the changed frames, `full` every frame. Frames shown in full are recorded for the `runId`.
- `validate_asset` counts under `motion` the pixels that change from frame to frame, per tag; a loop also has the step from its last frame to its first.
- Opaque pixels beyond the canvas reject a batch. With `clip: true`, geometry may reach one canvas size beyond each edge. The operation drops out-of-bounds pixels and counts each clipped opaque position once per frame in `warnings`.
- Tool annotations mark reads and repeatable writes (`apply_operations` and `restore_revision` with their `requestId`, `update_*`, `inspect_asset`, `export_asset`) as idempotent. Reapplying unchanged asset metadata or inspecting the same frames of the same revision leaves timestamps and list order intact.
- Animation: `create_asset` with `frames`/`animationTags`; operations `add_frame`, `duplicate_frame`, `remove_frame`, `reorder_frames`, `frame_duration`, `set_tags`, `stamp`; `editScope.frameIds` and `allowFrameChanges`. A drawing operation reaches several frames with `frameIds: [...]` or all frames in scope with `frameIds: "all"`.
- Editing: `editScope.mask` (rows of `#`/`.` within the `rect`) limits writes to a freeform shape; `merge_layers`, `resize_canvas` (with `offsetX`/`offsetY`, negative values crop), `outline` with `rect`/`reference`/`corners`, `polygon` with `filled`, `palette` with `remap: "nearest"`.
- Reuse: `stamp` with `sourceAssetId` copies a region from another asset; colors are matched by value (`colorMatch: "nearest"` approximates missing ones).
- Palette roles: `palette_names` names colors and defines shading ramps without changing pixels; `palette` accepts `names`/`ramps`. Project styles carry `paletteNames` and `ramps` as defaults for new assets; the presets include them.
- Project style: `perspective` is `front`, `side`, `top-down`, `three-quarter` or `isometric`.
- `start_run` sets the review and batch budgets by quality. `draft`, `standard` and `polished` allow 2, 4 and 8 reviews and 40, 120 and 400 batches respectively. `get_run` shows usage. Full inspections of one revision add up. A terrain sample only shows selected tiles. Use `preview: "tiles"` or a full frame for review. `record_review` accepts `reviewer: "independent"`.
- `export_asset`: `png` (one frame), `json`, `unity` (PNG or sheet PNG plus manifest), `sheet` (PNG plus Aseprite-compatible JSON), `godot` (sheet PNG plus a `.tres` with SpriteFrames, one animation per tag), `gif` (optional `tag`), `aseprite` (one file with layers, frames and tags); `scale` enlarges PNG, sheet and GIF. `outputDir` (absolute path) writes stable file names straight into the game folder, optionally named by `fileName`; `pixelsPerUnit` sets the Unity value, ideally one value (the tile size) for all assets.
- Export links pin the revision. After renaming an asset, export again to get matching file names. If writing a set of files fails, Pixelator restores the originals. If the operating system blocks restoration, check the service log for the backup folder.
- Tiles: `create_asset` with `type: "tileset"`, `tileWidth`, `tileHeight`; operations `tileset`, `tile_properties`, `autotile`, `shift`, `remove_tileset`; `inspect_asset` with `preview: "tiles" | "wrap" | "terrain"` (`wrap` with `rect` repeats one tile); `export_asset` with `tiled`, `godot`, `unity` and `extrude`/`spacing`. Details: [Tiles](tiles.md).

After setup, reload the MCP connection in the client. Call `get_workflow` before drawing tasks; it returns the [Pixel Artist skill](../skills/pixel-artist/SKILL.md) and the Artist Guide. To check whether a change makes agents draw better, see [Comparing asset quality](benchmark.md).
