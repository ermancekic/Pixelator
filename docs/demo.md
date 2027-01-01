# Demo: Paint It Back and Polar Harbor

[Open it](https://ermancekic.github.io/Pixelator/). The page has a game, a [town](https://ermancekic.github.io/Pixelator/#world) to walk through and a scene from [Colossus](https://ermancekic.github.io/Pixelator/#colossus), a game made with Pixelator. The art of the first two is not stored as images. `demo/art/` and `demo/pack/` hold the recorded MCP calls, and the browser replays them with `web/core`, the engine of the editor.

```powershell
npm run demo           # development server
npm run demo:build     # dist/demo
npm run demo:publish   # puts main online
```

| Folder | Contents |
| --- | --- |
| `demo/art/` | One recording per asset: the `create_asset` input, every `apply_operations` batch with its label and a checksum of the revision the service returned |
| `demo/src/art/` | Replay, workers and the sprite atlas |
| `demo/src/gl/` | WebGL 2 renderer: palette lookup, paint mask, water, light |
| `demo/src/game/` | Level, physics, enemies, boss, intro and sound |
| `demo/src/studio.ts` | The drawing replay below the game |
| `demo/src/dab.ts` | Recoloring and the strip of all frames |
| `demo/src/terrain.ts` | The scene where visitors paint ground and `web/core/tiles.ts` picks the tiles |
| `demo/pack/` | One recording per asset of the town, in the same format, with its name in English and German, the agent who drew it, and where it stands on the ground (`foot`) |
| `demo/pack.ts` | Bundles the recordings of the town, one file per agent, and writes the download `polar-harbor.zip` |
| `demo/src/world/` | The town: its plan, WebGL 2 renderer with time of day and weather, everything that moves, and the sheet of all assets |
| `demo/colossus/`, `demo/src/colossus/` | Pictures from the game Colossus, and the scene in which its beast walks through the six lands |
| `demo/src/scene.ts`, `demo/src/closing.ts` | Scenes on a 2D canvas outside the game, and the one at the end of the page |
| `demo/prerender.ts` | Writes the horse gallery, the questions and the structured data into the HTML, so search engines and agents read them without running scripts |
| `demo/public/llms.txt` | Short description of Pixelator for language models |

The horse gallery comes from the tables in [Horse Benchmark results](horse-benchmark-results.md). A new row with its picture appears on the page after the next publish.

`tests/demo-art.test.ts` and `tests/demo-pack.test.ts` replay every recording and compare the checksum. If a change to the engine breaks it, the change alters how existing drawings turn out.

To replace an asset, record the batches you send in the same format: `label`, optional `scope` and `ops`. All assets use the palette in `demo/src/art/palette.ts`. Sizes, frame ids and tag names are what the game looks them up by.

The assets belong together, so all of them follow the same rules:

- Light falls from the upper left.
- Characters, pickups and spikes have a closed ink outline. Props and tiles are outlined in the darkest shade of their own material, paint in the dark of its color, backdrops not at all.
- What stands on the ground stands on the last row of its canvas, and nothing is cut off at an edge.
- The same thing looks the same everywhere: wood is cream, tan and rust, metal slate to white, and a hit squeezes both eyes shut.

## The town

Seven agents (Claude Sonnet 5.6) drew the asset pack Polar Harbor in one go, each with its own part of the town and the same brief. An eighth (Claude Opus 5.6) reviewed everything and improved what fell short; its pieces are marked `revised`. All assets share the 32 colors in `demo/src/world/palette.ts`:

- Three-quarter view, light from the upper left. No asset has a shadow on the ground, the renderer casts it.
- `dim` and `glow` are light, never paint: glass by day, lamps and windows at night. The renderer finds them and lights the ground around them.
- Buildings and objects are outlined in the darkest shade of their own material, people and animals in ink. Snow lies on everything outdoors.
- What stands on the ground stands on the last row of its canvas; `floating` marks the rest.

`demo/src/world/plan.ts` says what stands where, in tiles of 16 pixels. The woods plant themselves where nothing else is.

## Colossus

`demo/colossus/` holds PNG files from `web/public/assets/` of [Colossus](https://github.com/ermancekic/colossus), copied without changes: `beast/`, buildings and people in `town/`, and one folder per land with the same file names in each. To update them, copy them again. They are under the license of that game, MIT with attribution: Copyright (c) 2026 Erman Cekic.

`demo/src/colossus/beast.ts` and `land.ts` follow the walk and the planes of the game (`web/src/world/beast/`, `web/src/world/land/`) in a smaller form.

`.github/workflows/pages.yml` checks every push that touches the demo or the engine. The page changes only at a release or with `npm run demo:publish`, which needs the GitHub CLI.
