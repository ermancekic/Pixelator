Pixelator - pixel art editor and MCP server for AI agents

Start the editor
  Run "pixelator" and open http://127.0.0.1:4317 in your browser. Keep the window open while you work.
  Keep the "web" folder next to the program.
  macOS blocks the unsigned program at first. In a terminal, in this folder:  xattr -dr com.apple.quarantine .

Connect an agent while the editor runs
  claude mcp add --transport http pixelator http://127.0.0.1:4317/mcp --scope user
  codex mcp add pixelator --url http://127.0.0.1:4317/mcp

Connect an agent without the editor (the agent starts Pixelator itself)
  claude mcp add --scope user pixelator -- /full/path/to/pixelator stdio
  codex mcp add pixelator -- /full/path/to/pixelator stdio

Your projects
  Windows: %LOCALAPPDATA%\Pixelator
  macOS:   ~/Library/Application Support/Pixelator
  Linux:   ~/.local/share/Pixelator
  To update, replace this folder with a newer release. Your projects stay where they are.

Documentation: https://github.com/ermancekic/Pixelator
