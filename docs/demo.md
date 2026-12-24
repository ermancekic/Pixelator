# Demo: Paint It Back

[Play it](https://ermancekic.github.io/Pixelator/). The game's art is not stored as images. `demo/art/` holds the recorded MCP calls, and the browser replays them with `web/core`, the engine of the editor.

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
| `demo/src/scene.ts`, `demo/src/closing.ts` | Scenes on a 2D canvas outside the game, and the one at the end of the page |
| `demo/prerender.ts` | Writes the horse gallery, the questions and the structured data into the HTML, so search engines and agents read them without running scripts |
| `demo/public/llms.txt` | Short description of Pixelator for language models |

The horse gallery comes from the tables in [Horse Benchmark results](horse-benchmark-results.md). A new row with its picture appears on the page after the next publish.

`tests/demo-art.test.ts` replays every recording and compares the checksum. If a change to the engine breaks it, the change alters how existing drawings turn out.

To replace an asset, record the batches you send in the same format: `label`, optional `scope` and `ops`. All assets use the palette in `demo/src/art/palette.ts`. Sizes, frame ids and tag names are what the game looks them up by.

The assets belong together, so all of them follow the same rules:

- Light falls from the upper left.
- Characters, pickups and spikes have a closed ink outline. Props and tiles are outlined in the darkest shade of their own material, paint in the dark of its color, backdrops not at all.
- What stands on the ground stands on the last row of its canvas, and nothing is cut off at an edge.
- The same thing looks the same everywhere: wood is cream, tan and rust, metal slate to white, and a hit squeezes both eyes shut.

`.github/workflows/pages.yml` checks every push that touches the demo or the engine. The page changes only at a release or with `npm run demo:publish`, which needs the GitHub CLI.
