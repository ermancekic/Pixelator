# Project rules

- Keep `README.md` to the bare minimum: short description, feature bullet points, requirements, start commands, short MCP connection guide and links.
- Name each feature only as a short bullet point. No detailed feature explanations or change reports.
- Required MCP commands and connection configuration may be in the README.
- Put details in `docs/` when needed and link to them only briefly from the README.
- `web/studio.css` is the shared design system of Modelator, Pixelator and Sonator and stays byte-identical in all three repos: change it in one, copy it to the other two. App stylesheets use its tokens instead of fixed colors, radii, shadows or times.
- The service is Rust (`crates/`), the editor TypeScript (`web/`). `web/core/` is the TypeScript twin of `crates/engine` and of the export plan in `crates/render`, but only as far as the editor shows previews and the demo replays recordings; nothing else goes in there. What both sides can do, they do the same way: a change of behavior goes into both, with the same error messages. The cases in `tests/engine-cases.json` and the recordings in `demo/art/` check both; a new drawing operation gets cases there.
