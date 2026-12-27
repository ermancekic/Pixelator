# Verified state · 17 October 2026

The first version is implemented locally and runs on a shared raster engine for the browser and MCP. This verification covers the state as of 17 October 2026; it is not a general guarantee for every subject or agent model.

## Addendum: Review of the additions of 27 December

A separate agent reviewed the six commits below on the same day; its nine findings are fixed. **285 Rust tests and 885 editor tests**, Clippy, the formatting and type checks passed.

- **Tags in Aseprite files:** a ping-pong tag that does not loop is now written to play there and back; before, Aseprite would have played it one way. The import reads the same count and notes a repeat count or a start at the last frame that a tag cannot keep.
- **Speed of `pose`:** only the drawn part of a layer is turned. Eight small parts in twelve frames, applied by the engine in a release build: 256×256 from 839 to 44 ms, 512×512 from 3.2 to 0.17 s, 1024×1024 from 13 to 0.7 s, with the same pixels. The service answers nothing else during that time.
- **Twin engines:** a pivot at a negative position exactly between two sixteenths of a pixel was rounded differently in Rust and TypeScript. The review found it with 6,000 random operations; it is a shared case now.
- **Smaller ones:** two messages, a misplaced comment and two pieces of duplicated or needless code.

The review also changed about 1.7 million bytes of an Aseprite file with a tilemap at random, without a crash, and compared the order of tile flips with Aseprite's source.

## Addendum: Aseprite files, free rotation and poses

On 27 December 2026, **282 Rust tests and 884 editor tests**, Clippy, the formatting and type checks passed. Newly tested: reading and writing Aseprite files, also cut off at every length and with every byte changed; `rotate_free` in both engines; `pose`.

**Aseprite import**, visible pixels compared with images made by others:

- The ten files of [aseprite/tests](https://github.com/aseprite/tests): nine match the rendering of LibreSprite 1.3 in every frame. In `groups3abc`, LibreSprite shows a layer of a hidden group, because it does not know groups; the import hides it like Aseprite.
- The test files of [asefile](https://github.com/alpine-alpaca/asefile) with an expected image: all that an asset can hold match, among them old palettes, backgrounds, linked cels, grayscale and tilemaps with several tilesets. One with a blend mode differs, as its note says. Files with semi-transparent pixels or more than 255 colors are refused.

**Aseprite export:** LibreSprite read the export of each of the ten files and rendered the same pixels; importing it again gave the same layers, frames, tags and palette. In the editor (Chromium), a file with groups and tags was opened through “Import image” and exported again, without console errors.

**Rotation:** the rounded sines and cosines of 72,001 angles are the same in Rust and JavaScript. Turning 512×512 pixels takes about 40 ms, the largest canvas (4096×4096) about two seconds.

**Poses:** a 48-pixel knight, drawn once on eight layers, gave a six-frame walk and a four-frame strike in one operation, with the feet on the same row in all frames. The angles of the walk are those in the Artist Guide. At 16 pixels, turned legs became hard to read while moved ones stayed clear, hence the advice there.

**Context for agents:** `tools/list` 63,239 and `get_workflow` 34,395 characters, `start_run` unchanged. Until the first pixel that is 98,295, after 93,718 before this change and 154,263 before the one below.

**Not verified:** exported files in Aseprite itself and in Unity's importer; flipped tiles of a tilemap in a file made by Aseprite; whether agents animate better with `pose`.

## Addendum: Less context, result views, mirroring and Godot animations

On 27 December 2026, **266 Rust tests and 873 editor tests**, Clippy, the formatting and type checks passed. Newly tested: tool answers that come once; the limits `tools/list` leaves out are still checked; `mirror` in both engines; `view` in `apply_operations`, also for a repeated request and an image that cannot be recorded; `motion` in `validate_asset`; the Godot export of animations.

**Context for agents** (characters over MCP, a 32×32 asset with four frames in the `16-bit` preset):

| Answer | Before | After |
| --- | --- | --- |
| `tools/list` | 65,551 | 60,074 |
| `get_workflow` | 63,324 | 32,983 |
| `start_run` | 25,388 | 661 |
| `inspect_asset`, one copy of the text | 3,868 | 2,867 |

Until the first pixel that is 154,263 before and 93,718 after. Part of it is the second copy as `structuredContent`, which only counts in clients that hand both copies to the model; Claude Code showed one. There it is about 109,000 before and 92,000 after.

**Godot 4.5** (headless, official Windows release): a four-frame knight drawn over MCP and exported with `format: "godot"` loaded as SpriteFrames. Both animations had the right frames, durations (120, 80, 120, 200 ms), ping-pong order and loop flags, and a frame's pixels matched.

**Browser** (Chromium, separate instance and data folder): the export window lists Godot for an animation, shows the sheet and downloads both files; no console errors.

**Not verified:** whether agents draw better or cheaper with `view` and `mirror`. The [comparison procedure](benchmark.md) has not been run for this change.

## Addendum: Aids for better agent-drawn assets

On 9 November 2026, on top of the 6 November changes below, **268 tests in 17 files**, the TypeScript check and the production build passed. Newly tested: batch errors that name the failing operation; drawing on several frames; `stamp` from another asset; palette role names and ramps; detail views, silhouette, brightness, backgrounds, coordinate rulers and contact sheets; inspections that add up per revision; run quality budgets; packed revision storage and its compaction.

**Through the MCP endpoint** (in-memory server, calls as an agent sends them): a 16×16 slime was drawn on two frames with one `rows` operation and `frameIds: "all"`; a batch with a short row was rejected as `operations[1] (rows): … row 1 has 2 characters, row 0 has 3`; the slime was inspected with rulers at 16× on a flat background, zoomed to a 10×6 region, as silhouette and as brightness on a checkerboard; two partial inspections were reported as complete, a detail view as not recorded; a potion was stamped into a scene with a smaller palette (exact match refused with the seven missing colors, `nearest` accepted); `inspect_assets` returned the three assets numbered in one image. The images were viewed: ruler labels and grid lines are legible at 8× and 16×.

**Storage:** `npm run compact` was run on a copy of the database behind the README banners: 26 revisions, 579 MB before and 3.3 MB after, in 1.5 seconds. All 26 revisions were identical to the originals afterwards; the 48-frame header loaded in 0.2 seconds. The original database was not changed.

**Fixed context for agents** (characters, including the text and `structuredContent` copy where a tool returns both): `tools/list` is now 58,373 and `get_workflow` 57,802; the October measurement below had 32,318 and 32,732. The growth comes from the new tools and options of both November changes, a description for every operation, the recipes and worked examples of the Artist Guide, the longer skill and the named preset palettes.

**Artist Guide 2026-11-09.1:** the three worked examples (slime, potion, hero) and the squash frame were drawn with the engine and viewed at 8× and 16× before they went into the guide. The recipes are Pixelator's own defaults, not quotations from the cited sources.

**Background:** `inspect_asset` keeps the #RRGGBB `background` of the 6 November change, including tile previews and a gutter color that avoids it, and adds `"checker"` for frame and sheet views.

**Perspective:** the built editor bundle contains the three new options, and the style update the editor sends was accepted with `three-quarter` by a separate service on port 4399 with its own data folder.

**Test hygiene:** the server tests wrote their exports into `data/exports`; they now use a temporary folder.

**Not verified:** a real Codex or Claude task that uses the new tools; whether they raise the quality of the [23-task sample](testing.md) (the [comparison procedure](benchmark.md) is new and has not been run); the new perspective options by clicking in a browser; how a given client scales the returned images.

The “Pending acceptance” section at the end predates the art that Claude agents have since drawn over MCP, such as the [demo](demo.md). A recorded run-through of the acceptance steps and of the 23-task sample with Claude is still open.

## Addendum: Agent workflow gaps

On 6 November 2026, **238 tests in 16 files**, the TypeScript check and the production build passed. Newly tested: the inspection `background` for frames, sheets and tile previews; `maxColors` on the `palette` operation; the MCP tools `import_png`, `update_asset` and `list_runs` plus `PATCH /api/assets/:id`; `export_asset` with `outputDir`, `fileName` and `pixelsPerUnit`, with Unity exports now including their texture.

A transparent test PNG like an inspection image appeared on white in Claude Code: a dark outline stayed visible, a #DEEED6 edge barely did. Rendered with a slate `background`, both edges are clearly visible. Other clients may flatten transparency to black instead. Started via `npm --prefix … run -s mcp:stdio` from another folder, the stdio bridge wrote only JSON-RPC to stdout.

**Not verified:** a real agent run with the new options, the stdio bridge commands inside Claude Code and Codex, and a Unity import with the chosen pixels per unit.

## Addendum: Export window, menu bar and language

On 17 October 2026, **229 tests in 16 files**, the TypeScript check and the production build passed. Newly tested: every interface text from `t()`/`msg()` has an English translation with the same placeholders, with no orphaned entries; static and dynamic server messages are translated for the German interface; settings from browser storage are validated; fit zoom and the shortcuts `Ctrl+,`, `Ctrl+B`, `Ctrl+J`. Server messages are now English, including for MCP clients.

**Browser** (Chromium via Playwright, separate data folder) with 21 checks, passed several times in a row:
- English menu bar and `lang="en"` on first launch; menus via mouse and keyboard.
- No German text in the English interface: editor, all tools, menus, export formats, the Tiles section and all dialogs.
- Hiding and showing the timeline, properties and library (menu, `Ctrl+J`, `Ctrl+B`), also after reload; “Reset panel layout” restores a widened library, and the canvas stays rendered.
- Export: PNG with size and frame; download with a file name closes the window; settings are kept; sheet preview and tileset preview (extrude 1, spacing 2) pixel-identical to the file; `.tsx` preview identical to the download; sheet with JSON downloads both files; unsuitable formats disabled.
- The preview fits a 512×384 image at 29%; 1× shows 512 px.
- Switching to German translates the menus, the history entry “Asset created” and the server message “A valid PNG file is required.”, and persists after reload.
- No page or console errors.

The earlier browser runs (editor basics 22, tiles 13, project overview 14 checks) still pass, now in the German interface and with export through the window. At 1024, 820 and 390 px width there is no horizontal scrolling; below 900 px the menu bar is hidden.

**README banners:** header banner with English text, animated as a GIF (shine across the logo, blinking cursor, twinkling stars); footer banner animated (water, floating coins, portal, sparks, stars, blinking slime). Both GIFs carry over the colors of the source images losslessly.

**Not verified:** Firefox and Safari, especially multiple downloads from one click; screen reader output of the menus. Raster engine messages stay English in the German interface.

## Addendum: Project overview

Project selection is a window with project cards instead of a dropdown list. A server test checks the overview (asset count, last change, order and revision of the preview assets, empty project).

**Browser** (Chromium, separate data folder, four projects with drawn assets) with 14 checks:
- Sorting by activity, four preview images, the “Open” badge, plus style, asset count and modification time.
- Search with `Enter`, switching with the arrow keys and `Enter`, a hint for an empty result, `Esc`.
- “New project” from the window and the display without assets.
- Mobile width without horizontal scrolling.
- No page or console errors.

## Addendum: Tiles

On 17 October 2026, **218 tests in 15 files**, the TypeScript check and the production build passed. Newly tested: tile grid and metadata validation, `tileset`/`tile_properties`/`remove_tileset`, remapping on `resize_canvas`, `shift`, autotile composition (47/16/15 combinations, quarter and half-offset rules), terrain matching with probability, test map rendering, tileset layout with extrude, Tiled/Godot/Unity export, a REST and MCP run, and seamless drawing.

**External tools:** A 16×16 blob tileset generated with the engine (autotile from five key tiles, name, class, collision, probability, two frames, extrude 1) was exported and checked with the original tools.
- **Godot 4.3** (headless, official Linux release) loads the `.tres` with 47 tiles, terrain set “Gras” in mode 0, collision polygon around the tile center, custom data, probability 0.5 and animation; frame 2 sits correctly at pixel (73, 109).
- For a test shape, Godot's own terrain brush (`set_cells_terrain_connect`) chose **the same tile in 48 of 48 cells** as Pixelator's test map.
- **pytiled-parser 2.2.9** read TSX and TSJ identically: 96 tiles (2 frames), margin 1, spacing 2, animation 4→52, collision object and a Wang set with 46 tiles. The single tile has no Wang ID because Tiled does not store a center.

**Browser** (Chromium via Playwright, separate data folder): creating a tileset in the dialog; key tiles marked; “Complete template” yields 47 labeled tiles and a complete test map; tile tool and saving name, class and collision; the terrain widget produces “1 of 47 combinations missing”; eight ghost tiles and a stroke across the right edge that continues on the left; ½ offset only within the selected tile; Tiled and Godot download with extrude; canvas extended by one tile column, metadata follows. No page or console errors.

**Not verified:** import into Tiled itself (only via the parser), Unity import of the manifest and a real agent task for a tileset.

## Addendum: Editor basics

On 17 October 2026, **197 tests in 13 files**, the TypeScript check and the production build passed. New tests cover selection masks in the engine scope, outline, polygon and palette options, `merge_layers`, `resize_canvas` (including asset size, restore and MCP), scaled PNG/sheet exports, palette files and the editor helpers for selection, clipboard, brush, patterns and shading.

**Browser** (Chromium via Playwright, separate service with its own data folder): a 3 px brush paints 3×3, a round eraser clears a plus; filled rectangle with checkerboard pattern; polygon via Enter; magic wand plus `Del`; lasso limits the fill bucket; moving a freeform selection; `Ctrl+A`, `Ctrl+C`, `Ctrl+Shift+V` as a pixel-identical new layer; merging; shading; secondary color via right-click and `X`; outline; replace color; canvas to 20×16 and “Crop to content”; PNG export 4×; GPL export; HEX import with “Map pixels”; reference image; an external PNG from the system clipboard (two new colors appended, centered, approximated when the palette is full). No page or console errors.

**Not verified:** clipboard in Firefox and Safari, import of the scaled sheet JSON into an engine and a real agent task with the new operations.

## Addendum: AI efficiency and animation

Implemented according to the [implementation plan](animation-plan.md). On 17 October 2026, **164 tests in 10 files**, the TypeScript check and the production build passed. Newly verified, among others: lossless `rows`/`read_pixels`, frames with scope proof, Pixelorama tag rules, old documents/replays/bundles as a single frame, sheet inspection with onion and frame coverage for `completed`, sheet/Aseprite/Unity/GIF export and sheet re-import.

**Measurement via MCP** (in-memory server, 32×32 sprite, characters including the text and `structuredContent` copy):

| Call | before | after |
| --- | ---: | ---: |
| `apply_operations` response | 3,310 | 1,334 (compact), 3,920 with `response: "full"` |
| Read whole layer | 7,590 (`get_asset` `includePixels`) | 3,394 (`read_pixels`) |
| Read 8×8 region | not possible | 1,282 |
| Write 32×32 block | 2,232 (`patch`) | 1,171 (`rows`) |
| `tools/list` (once per session) | 23,512 | 32,318 |
| `get_workflow` (once per task) | 24,475 | 32,732 |

The running cost per batch drops significantly; the fixed context grows due to frame operations and the animation part of the skill. Tokens were not measured with a real tokenizer.

**Storage:** An asset with 8 frames × 4 layers × 32×32 takes about 69 KB of JSON per revision. The replay table stored every response including the document a second time (about 141 KB of database per revision). New replay entries contain only the revision ID and diff (about 73 KB per revision); old entries stay readable. Further compaction of the cels or linked cels are not needed at this scale and remain open.

**GIF:** The custom GIF89a encoder was additionally checked with the independent decoder of Pillow 12.3 (two frames, including 10,800 random indices with a table reset): indices, duration, transparency and loop match.

**Browser** (Chromium via Playwright, separate service on port 4318 with its own database): duplicating a frame, drawing with the pencil only in frame 2 (frame 1 byte-identical), setting the duration to 250 ms, onion skin via `Shift+O`, creating the tag `bounce` (ping-pong) in the dialog, playback via `K` with changing frames in the preview and stop, frame navigation with `,`, undo of the tag, an external agent change to frame 2 with the notice “Asset updated externally”, deleting a frame, importing a PNG strip as a 3-frame animation and GIF link. No page errors; the console only reported the missing `favicon.ico`.

**Not verified:** A real Codex or Claude animation task (tasks 21–23 of the [acceptance matrix](testing.md)) and the import of Aseprite JSON and Unity metadata into a real engine. The animation sources linked in the Artist Guide (Saint11, Wikipedia) could not be retrieved from the test environment because of the network policy; their claims are backed by search results.

## Addendum: Pixelorama drawing aids

On 17 October 2026, **101 tests in 7 files** ran successfully; the TypeScript check and production build pass. New regression tests cover drawing symmetry, pixel-perfect, the fill reference across visible layers, global color areas, layer duplicates and their REST/MCP/project import behavior.

The browser check ran with a separate in-memory database on port 4318. Filling based on two visible outlines wrote exactly **84 pixels** to the separate color layer; the **56 outline pixels**, the outside area and the inner area were preserved. Duplicating created an identical layer directly above the source; undo and redo worked. A pencil click with both symmetry axes wrote exactly four corner pixels to the duplicate and left the source unchanged. The tiled preview contained nine cells; at 4×, 16×16 rasters were shown at exactly 64×64 CSS pixels, with a light background and a scroll area. This spot check assesses usability, not artistic quality.

The regular service on port 4317 was then started with the new code. All **13 projects and 48 assets** had identical metadata and head revision IDs after the restart; the test instance did not write to their database.

## Automated checks from the initial acceptance

`npm test`: **74 tests passed** (engine 24, PNG/Unity 13, storage 13, HTTP/MCP 15, stdio 1, navigation/hotkeys 8). `npm run build` including the TypeScript check passes. After the switch to npm, a clean install with `npm ci` from the `package-lock.json` was verified successfully; the versions of all 17 direct dependencies remain unchanged. The formal skill validation was checked during the initial acceptance.

Among other things, the checks cover atomic rollback including run progress, idempotency before revision conflicts, unchanged protected rasters, transparent PNGs, nearest-neighbor, project and history imports, review assignment, host/origin checks, large project imports over 16 MB, invalid JSON-RPC envelopes and shutting down the service while the editor is open.

## Real Codex run

Codex CLI **0.163.0** was connected to the running service via Streamable HTTP. The application did not start an agent; the CLI was invoked outside the app for the acceptance test.

- A 32×32 skeleton was created with separate body/equipment layers, inspected as an actual MCP PNG, corrected and exported. The run took 79 seconds.
- In the subsequent precision edit, the sword became exactly three raster pixels longer. The independent comparison found **11 changed pixels, zero outside the allowed area**. All other layers were identical. The decoded PNG matches the engine raster exactly; the Unity pivot is correctly normalized.
- Nine more real assets were created: goblin, knight, slime, robot, boss skeleton, sword, potion, key and shield. The sample covers 16–64 pixels, four style profiles and a reference inspection for sword/shield.
- All ten assets were viewed as images independently of the drawing client. Goblin, slime and potion then received targeted rework on the face or bottle shape, respectively. The palettes were preserved; the other goblin layers and the slime body remained unchanged.
- The results are recognizable, simple game assets. Detail quality and style fidelity vary; this does not prove professional artistic quality for arbitrary tasks. The original full acceptance by a human remains a separate assessment.

The local test artifacts and exact IDs are in the ignored folder `artifacts/`. After an actual service restart, all **8 projects, 11 assets and 46 revisions**, including documents, history and reviews, were identical. One of the assets belongs to the manual editor test.

## Browser

Verified in a real browser: creating a project/asset, pencil, rectangle, fill, selection, moving and copying, hex palette, creating/renaming/locking/unlocking layers, undo/redo, history preview/restore, reloading and changes by agents. The browser console was free of errors. The direct link with `?project=<id>` opens the requested project; the narrow browser viewport stays usable.

PNG/project import and variants are verified by backend tests; the corresponding browser file dialogs were not additionally checked by hand.

The navigation extension was verified in the browser with the hand tool and dragging, zoom at pointer, actual size (`1`), fit (`F`), grid (`Shift+G`), the keyboard shortcuts overview (`?`) and normal text input. Tool/zoom shortcuts stay inactive in the dialog. The revision and SHA-256 of the full document were identical afterwards. The console reported no warnings or errors. Touch pinch was not implemented.

In addition, a temporary service with an in-memory database was used for a browser regression run: after a stroke, `Ctrl+Z` and `Ctrl+Shift+Z` in the historical preview made no change to the current raster or the three revisions. Back in the current state, undo and redo worked. The test service was then shut down. After closing the help, focus returns to the button that opened it.

The [researched Artist Guide](../skills/pixel-artist/references/artist-guide.md) is delivered consistently via the workflow tool, the MCP resource and new/resumed runs; this is verified by an integration test. The newly started real service also delivers the same guide via tool and resource. The image inspection now includes the stored asset style. An additional full Codex/Claude artist run with these new rules was not performed.

## Bug check after the navigation extension

Another browser run with a separate in-memory database confirms:

- The previously reproduced crash when switching from a large historical palette to the current smaller palette is fixed. A valid color stays selected.
- In the version preview, the color count and check notes refer to the displayed revision.
- A history response delayed by 2.5 seconds does not overwrite the new asset's history after an asset switch.
- External changes that arrive during a save response delayed by five seconds are loaded afterwards. Both the local and the external pixel change are preserved; outdated undo entries are discarded.
- After the event connection drops, a revision saved during the disconnect also appears automatically after reconnecting.

New automated regression tests check fully transparent PNGs with a locked project palette and repeated/invalid search parameters. The copied agent task uses the stored asset style and the actual server address (in Vite development mode, the configured backend port 4317). File and clipboard dialogs were not fully checked in this run.

## Pending acceptance

Claude Code **2.1.302** reported the Pixelator MCP server as connected. The actual artist run was rejected by the Claude account's weekly limit before the first generation. Claude's image understanding and artistic results have therefore not yet been accepted. The ten-part Codex test does not replace this second client test.

Asset packs are part of the next expansion; tilesets, animations and sprite sheets have been available since the addenda above.