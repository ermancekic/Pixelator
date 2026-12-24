#!/usr/bin/env node
// Starts the Pixelator program that npm installed for this platform. Without arguments it is the MCP server over
// stdio, "editor" starts the app with its editor, and anything else goes to the program as it is.
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

const name = `@ermanckc/pixelator-${process.platform}-${process.arch}`;
let folder;
try {
  folder = dirname(createRequire(import.meta.url).resolve(`${name}/package.json`));
} catch {
  console.error(
    `Pixelator for ${process.platform} ${process.arch} is not installed (${name}).\n` +
      'It exists for Windows x64, macOS (arm64, x64) and Linux (x64, arm64). On one of these, install it again with optional dependencies.\n' +
      'Downloads: https://github.com/ermancekic/Pixelator/releases/latest',
  );
  process.exit(1);
}

const args = process.argv.slice(2);
const child = spawn(
  join(folder, process.platform === 'win32' ? 'pixelator.exe' : 'pixelator'),
  args.length === 0 ? ['stdio'] : args[0] === 'editor' ? args.slice(1) : args,
  { stdio: 'inherit' },
);
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => child.kill(signal));
child.on('error', error => {
  console.error(`Pixelator did not start: ${error.message}`);
  process.exit(1);
});
child.on('exit', code => process.exit(code ?? 1));
