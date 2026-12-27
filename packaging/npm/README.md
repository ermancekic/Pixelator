# Pixelator

Pixel art editor with a built-in MCP server. Claude Code, Codex, Antigravity and other MCP clients draw sprites, tilesets and animations with it, pixel by pixel, and you edit the same projects by hand. It is no image generator, runs on your computer and needs no Aseprite, account or API key.

## Connect an agent

```
claude mcp add --scope user pixelator -- npx -y pixelator-mcp
codex mcp add pixelator -- npx -y pixelator-mcp
```

Other MCP clients:

```json
{ "mcpServers": { "pixelator": { "command": "npx", "args": ["-y", "pixelator-mcp"] } } }
```

Then ask for art, for example: *Use Pixelator to draw a 32×32 fox knight with a four-frame idle animation.*

## Open the editor

```
npx -y pixelator-mcp editor
```

Keep it running and open http://127.0.0.1:4317. Agents and the editor share the same projects, and you see the agents draw live.

## What it does

- 25 MCP tools for drawing, looking at the result as PNG and correcting it
- Layers, palettes, selections, animation frames, tilesets with autotiles, revisions with undo
- Import and export of Aseprite files with layers, frames and tags
- Export as PNG, GIF, sprite sheet with Aseprite JSON, animations for Godot and Unity, tilesets for Tiled, Godot and Unity

Runs on Windows x64, macOS (Apple silicon and Intel) and Linux (x64 and ARM) with Node.js 18 or newer.

[Demo](https://ermancekic.github.io/Pixelator/) · [Documentation](https://github.com/ermancekic/Pixelator#documentation) · [MIT License](https://github.com/ermancekic/Pixelator/blob/main/LICENSE)
