<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme-header.png"><img src="docs/assets/readme-header.gif" alt="Pixelator, pixel art editor and MCP server for AI agents: an eraser monster rubs the banner grey, a small robot paints it back" width="100%"></picture></a>
</p>

<h1 align="center">Pixelator</h1>

<p align="center">
  Open-source pixel art editor with a built-in MCP server.<br>
  Draw sprites, tilesets and animations yourself, or let your AI agents draw them.
</p>

<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/assets/play-demo-dark.svg"><img alt="Play the demo" src="docs/assets/play-demo.svg"></picture></a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-e0638d"></a>
  <a href="https://github.com/ermancekic/Pixelator/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/ermancekic/Pixelator?label=version&color=b0683f"></a>
  <a href="https://github.com/ermancekic/Pixelator/actions/workflows/tests.yml"><img alt="Tests" src="https://img.shields.io/github/actions/workflow/status/ermancekic/Pixelator/tests.yml?branch=main&label=tests"></a>
  <a href="https://github.com/ermancekic/Pixelator/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/ermancekic/Pixelator/total?label=downloads&color=2a5ea8"></a>
  <a href="docs/mcp.md"><img alt="MCP server" src="https://img.shields.io/badge/MCP-server-2a5ea8"></a>
  <a href="https://www.rust-lang.org/tools/install"><img alt="Rust 1.89 or newer" src="https://img.shields.io/badge/Rust-1.89%2B-2f9a5c"></a>
  <a href="https://nodejs.org"><img alt="Node.js 24.13 or newer" src="https://img.shields.io/badge/Node.js-24.13%2B-2f9a5c"></a>
</p>

<p align="center">
  <a href="#connect-mcp"><img alt="Claude Code" src="https://img.shields.io/badge/Claude%20Code-7a4398"></a>
  <a href="#connect-mcp"><img alt="Codex" src="https://img.shields.io/badge/Codex-7a4398"></a>
  <a href="#connect-mcp"><img alt="Antigravity" src="https://img.shields.io/badge/Antigravity-7a4398"></a>
  <a href="docs/editor.md#export"><img alt="Aseprite" src="https://img.shields.io/badge/Aseprite-b0683f"></a>
  <a href="docs/tiles.md#export"><img alt="Tiled" src="https://img.shields.io/badge/Tiled-b0683f"></a>
  <a href="docs/tiles.md#export"><img alt="Godot" src="https://img.shields.io/badge/Godot-b0683f"></a>
  <a href="docs/editor.md#export"><img alt="Unity" src="https://img.shields.io/badge/Unity-b0683f"></a>
</p>

Pixelator gives Claude Code, Codex, Antigravity and other MCP clients a real pixel art editor to draw in. The agent places pixels with drawing tools, looks at the result and corrects it, and you edit the same project by hand. It is no image generator, runs on your computer and needs no Aseprite, account or API key.

<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/#studio"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/draw-tree.png"><img src="docs/assets/draw-tree.gif" alt="An agent draws a blossom tree in 22 drawing operations, from the trunk to the falling petals; beside it the steps and the MCP call of each stroke" width="100%"></picture></a>
</p>

An agent draws a tree, one MCP drawing operation after the other. [Watch any sprite being drawn](https://ermancekic.github.io/Pixelator/#studio)

## Features

**Draw**

- Layers, selections (rectangle, lasso, magic wand), clipboard between assets and programs
- Pencil, eraser, lines, shapes, polygon, fill, dither patterns, shading, symmetry, seamless drawing
- Flip, rotate, outline, replace colors, resize and crop the canvas
- Palettes with import and export (GPL, PAL, HEX), reference image for tracing
- Project styles, asset variants, revisions with undo and redo

**Animate and build tilesets**

- Frames with their own duration, tags, onion skin and playback
- Tilesets with collision and terrain, autotiles (blob, edges, corners) from five key tiles

**Import and export**

- Import PNG, sprite sheets, Aseprite files and projects
- Export PNG, GIF, Aseprite files, sprite sheets with Aseprite JSON, animations for Godot and Unity, tilesets for Tiled, Godot and Unity, palettes; 1–16×

**For AI agents**

- 25 MCP tools over HTTP, or headless over stdio without editor or Node.js
- Drawing: character rows, Bézier curves, gradients, ramp-shaded outlines, mirroring, free rotation, stamps from other assets
- Animation frames from one drawing with posed limbs
- Looking: PNG views with zoom, coordinate grid, silhouette, brightness and before/after comparison
- Artist Guide, runs with reviews and quality levels, named palette colors with shading ramps

The interface is available in English and German.

## Start

Download it for [Windows](https://github.com/ermancekic/Pixelator/releases/latest/download/pixelator-windows-x64.zip), macOS ([Apple silicon](https://github.com/ermancekic/Pixelator/releases/latest/download/pixelator-macos-arm64.tar.gz), [Intel](https://github.com/ermancekic/Pixelator/releases/latest/download/pixelator-macos-x64.tar.gz)) or Linux ([x64](https://github.com/ermancekic/Pixelator/releases/latest/download/pixelator-linux-x64.tar.gz), [ARM](https://github.com/ermancekic/Pixelator/releases/latest/download/pixelator-linux-arm64.tar.gz)). Unpack it, run `pixelator` and [open the editor](http://127.0.0.1:4317). Keep the window open while you work. Nothing else needs to be installed.

macOS blocks the unsigned program at first; `xattr -dr com.apple.quarantine .` in its folder allows it.

**From source:** requires Node.js **24.13 or newer** for the editor and Rust **1.89 or newer** with a C compiler for the service (it builds SQLite in).

```powershell
git clone https://github.com/ermancekic/Pixelator
cd Pixelator
npm install
npm run build
npm start
```

## Connect MCP

With the app running and the MCP server switched on:

```powershell
# Claude Code
claude mcp add --transport http pixelator http://127.0.0.1:4317/mcp --scope user

# Codex
codex mcp add pixelator --url http://127.0.0.1:4317/mcp
```

**Antigravity:** add this under **MCP Servers → Manage MCP Servers → View raw config** and keep your existing servers:

```json
{ "mcpServers": { "pixelator": { "serverUrl": "http://127.0.0.1:4317/mcp" } } }
```

**Headless:** for agents only, without the app. The client starts Pixelator itself:

```powershell
claude mcp add --scope user pixelator -- C:\path\to\pixelator-windows-x64\pixelator.exe stdio
```

Then reload the MCP connection in the client and ask for art, for example: *Use Pixelator to draw a 32×32 fox knight with a four-frame idle animation.*

## Documentation

[MCP](docs/mcp.md) · [Editor](docs/editor.md) · [Tiles](docs/tiles.md) · [Storage and backups](docs/storage.md) · [Tests](docs/testing.md) · [Quality comparison](docs/benchmark.md)

## License and credit

[MIT License](LICENSE). The art you make with Pixelator is yours. A credit is optional but appreciated; agents add this line to your existing credits file unless you tell them not to:

```text
Pixel art made with Pixelator (https://github.com/ermancekic/Pixelator)
```

<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme-footer.png"><img src="docs/assets/readme-footer.gif" alt="Made with Pixelator: the robot, the slimes and the sleeping eraser monster around a campfire" width="100%"></picture></a>
</p>
