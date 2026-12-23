<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/"><img src="docs/assets/readme-header.gif" alt="Pixelator – your pixel art studio" width="100%"></a>
</p>

<h1 align="center">Pixelator</h1>

<p align="center">
  A local pixel art editor with a built-in MCP server.<br>
  Draw sprites, tilesets and animations yourself, or let your AI agents draw them.
</p>

<p align="center">
  <a href="https://ermancekic.github.io/Pixelator/"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/assets/play-demo-dark.svg"><img alt="Play the demo" src="docs/assets/play-demo.svg"></picture></a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT with attribution" src="https://img.shields.io/badge/license-MIT%20with%20attribution-e0638d"></a>
  <a href="https://nodejs.org"><img alt="Node.js 24.13 or newer" src="https://img.shields.io/badge/Node.js-24.13%2B-2f9a5c"></a>
  <a href="https://www.rust-lang.org/tools/install"><img alt="Rust 1.89 or newer" src="https://img.shields.io/badge/Rust-1.89%2B-2f9a5c"></a>
  <a href="docs/mcp.md"><img alt="MCP server" src="https://img.shields.io/badge/MCP-server-2a5ea8"></a>
</p>

<p align="center">
  <a href="#connect-mcp"><img alt="Claude Code" src="https://img.shields.io/badge/Claude%20Code-7a4398"></a>
  <a href="#connect-mcp"><img alt="Codex" src="https://img.shields.io/badge/Codex-7a4398"></a>
  <a href="#connect-mcp"><img alt="Antigravity" src="https://img.shields.io/badge/Antigravity-7a4398"></a>
  <a href="docs/editor.md#export"><img alt="Aseprite" src="https://img.shields.io/badge/Aseprite-b0683f"></a>
  <a href="docs/tiles.md#export"><img alt="Tiled" src="https://img.shields.io/badge/Tiled-b0683f"></a>
  <a href="docs/tiles.md#export"><img alt="Godot" src="https://img.shields.io/badge/Godot-b0683f"></a>
  <a href="docs/editor.md#export"><img alt="Unity" src="https://img.shields.io/badge/Unity-b0683f"></a>
  <a href="https://www.rust-lang.org"><img alt="Rust" src="https://img.shields.io/badge/Rust-6e7199"></a>
  <a href="https://www.typescriptlang.org"><img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-6e7199"></a>
  <a href="https://react.dev"><img alt="React" src="https://img.shields.io/badge/React-6e7199"></a>
</p>

## Demo

<a href="https://ermancekic.github.io/Pixelator/"><img src="demo/public/preview.png" alt="Paint It Back, a browser game drawn with Pixelator" width="100%"></a>

[Play Paint It Back](https://ermancekic.github.io/Pixelator/), a browser game drawn by AI agents through Pixelator. [How it works](docs/demo.md)

## Features

- Projects and style profiles
- Layers with visibility, locking, duplicating and merging
- Pencil, eraser, eyedropper, lines, shapes and polygon
- Brush sizes, dither patterns, shading and secondary color
- Fill: contiguous or global, layer or whole image
- Rectangle, lasso and magic wand selection; move and copy
- Clipboard between assets and other programs
- Flip, rotate, outline and color replacement
- Canvas resize and crop
- Drawing symmetry and pixel-perfect pencil
- Palettes with import/export (GPL, PAL, HEX) and transparency
- Reference image for tracing
- Tilesets with tile grid, collision and terrain
- Autotiles (blob, edges, corners) from five key tiles, with a terrain test map
- Seamless drawing
- Tileset export for Tiled, Godot and Unity
- Zoom, hand tool, grids and keyboard shortcuts
- Menu bar, settings and resizable panels
- English and German interface
- Preview with fit zoom and 3×3 tiling
- Revisions, undo and redo
- Asset variants
- Animation: frames, per-frame duration, tags, onion skin and playback
- PNG, sprite sheet and project import
- Export window with live preview: PNG, sprite sheet with Aseprite JSON, GIF, tileset, Unity, palette and project file; images 1–16×
- MCP runs, image inspection, compact raster input/output and agent status
- Headless use for agents, without editor or running service
- Inspection aids for agents: region zoom, coordinate grid, silhouette, brightness view, before/after comparison and contact sheets
- Drawing aids for agents: Bézier curves, dithered gradients and fills, ramp-shaded outlines and clipping at the canvas edge
- Run quality levels, named palette colors with shading ramps and reuse of art across assets

## Horse Benchmark

Claude, OpenAI and Google models get the same prompt and each draw a 300×300 pixel art horse in side view with Pixelator over MCP.

<p align="center">
  <a href="docs/horse-benchmark-results.md"><img src="docs/assets/horse-benchmark/gpt-6.2-astra.png" alt="Horse drawn by gpt-6.2-astra" width="32%"></a>
  <a href="docs/horse-benchmark-results.md"><img src="docs/assets/horse-benchmark/claude-opus-5-6.png" alt="Horse drawn by claude-opus-5-6" width="32%"></a>
  <a href="docs/horse-benchmark-results.md"><img src="docs/assets/horse-benchmark/gemini-4-neon.png" alt="Horse drawn by gemini-4-neon" width="32%"></a>
</p>

From left to right: gpt-6.2-astra, claude-opus-5-6 and gemini-4-neon. [Prompt and rules](docs/horse-benchmark.md) · [Results](docs/horse-benchmark-results.md)

## Start

Requires Node.js **24.13 or newer** for the editor and Rust **1.89 or newer** with a C compiler for the service (it builds SQLite in).

```powershell
npm install
npm run build
npm start
```

[Open the editor](http://127.0.0.1:4317). Keep the terminal open while you work.

## Connect MCP

With the app running and the MCP server switched on:

```powershell
# Codex
codex mcp add pixelator --url http://127.0.0.1:4317/mcp

# Claude Code
claude mcp add --transport http pixelator http://127.0.0.1:4317/mcp --scope user
```

**Antigravity:** add this under **MCP Servers → Manage MCP Servers → View raw config** and keep your existing servers:

```json
{ "mcpServers": { "pixelator": { "serverUrl": "http://127.0.0.1:4317/mcp" } } }
```

**Headless:** for agents only, without the app and Node.js. The client starts Pixelator itself:

```powershell
cargo build --release -p pixelator
claude mcp add --scope user pixelator -- C:\path\to\Pixelator\target\release\pixelator.exe stdio
```

Then reload the MCP connection in the client. [More details](docs/mcp.md) · [Editor](docs/editor.md) · [Tiles](docs/tiles.md) · [Tests](docs/testing.md) · [Quality comparison](docs/benchmark.md)

Data lives in `data/`. For backups, stop the app and copy the folder. [Storage](docs/storage.md)

[MIT License with attribution](LICENSE): do anything you like with Pixelator, but you must name its author with the line `Copyright (c) 2026 Erman Cekic` in a place where people can see it.

![Pixelator panorama](docs/assets/readme-footer.gif)
