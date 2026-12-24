// Turns the packages of a release into the npm packages in dist/npm: one with the program for each platform, and
// pixelator-mcp, which starts the one npm picked. Also writes server.json, the entry for the MCP registry.
// Usage: node scripts/npm-packages.mjs <folder with the packages of the release and SHA256SUMS.txt>
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = join(import.meta.dirname, '..');
const files = resolve(process.argv[2]);
const out = join(root, 'dist', 'npm');
const version = /^version = "([^"]+)"$/m.exec(readFileSync(join(root, 'Cargo.toml'), 'utf8'))[1];
const platforms = [
  { release: 'windows-x64', os: 'win32', cpu: 'x64', archive: 'zip' },
  { release: 'macos-arm64', os: 'darwin', cpu: 'arm64', archive: 'tar.gz' },
  { release: 'macos-x64', os: 'darwin', cpu: 'x64', archive: 'tar.gz' },
  { release: 'linux-x64', os: 'linux', cpu: 'x64', archive: 'tar.gz' },
  { release: 'linux-arm64', os: 'linux', cpu: 'arm64', archive: 'tar.gz' },
];
const shared = {
  version,
  license: 'SEE LICENSE IN LICENSE',
  author: 'Erman Cekic',
  homepage: 'https://ermancekic.github.io/Pixelator/',
  repository: { type: 'git', url: 'git+https://github.com/ermancekic/Pixelator.git' },
};
const writeJson = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + '\n');
const sums = new Map(readFileSync(join(files, 'SHA256SUMS.txt'), 'utf8').trim().split('\n').map(line => line.split(/\s+\*?/).reverse()));

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const names = platforms.map(({ release, os, cpu, archive }) => {
  const file = join(files, `pixelator-${release}.${archive}`);
  assert.equal(createHash('sha256').update(readFileSync(file)).digest('hex'), sums.get(`pixelator-${release}.${archive}`), `${file} does not match SHA256SUMS.txt`);
  if (archive === 'zip') execFileSync('unzip', ['-q', file, '-d', out]);
  else execFileSync('tar', ['-xzf', file, '-C', out]);
  const folder = join(out, `pixelator-${os}-${cpu}`);
  if (os !== release.split('-')[0]) renameSync(join(out, `pixelator-${release}`), folder);
  const name = `@ermanckc/pixelator-${os}-${cpu}`;
  writeJson(join(folder, 'package.json'), { name, description: `Pixelator for ${os} ${cpu}. Install pixelator-mcp instead.`, ...shared, os: [os], cpu: [cpu], preferUnplugged: true });
  writeFileSync(join(folder, 'README.md'), `# ${name}\n\nThe Pixelator program for ${os} ${cpu}. Install [pixelator-mcp](https://www.npmjs.com/package/pixelator-mcp) instead, which picks the right one.\n`);
  return name;
});

const main = join(out, 'pixelator-mcp');
const mcpName = 'io.github.ermancekic/pixelator';
cpSync(join(root, 'packaging', 'npm'), main, { recursive: true });
cpSync(join(root, 'LICENSE'), join(main, 'LICENSE'));
writeJson(join(main, 'package.json'), {
  name: 'pixelator-mcp',
  description: 'Pixel art editor and MCP server: AI agents such as Claude Code and Codex draw sprites, tilesets and animations. Local, no API key.',
  ...shared,
  mcpName,
  keywords: ['mcp', 'mcp-server', 'model-context-protocol', 'pixel-art', 'pixel-art-editor', 'sprite', 'spritesheet', 'tileset', 'animation', 'gamedev', 'ai-agents', 'claude-code', 'codex', 'godot', 'unity', 'aseprite'],
  type: 'module',
  bin: { 'pixelator-mcp': 'cli.mjs' },
  engines: { node: '>=18' },
  optionalDependencies: Object.fromEntries(names.map(name => [name, version])),
});

const description = 'Pixel art editor AI agents draw in: sprites, tilesets and animations. Local, no API key.';
assert.ok(description.length <= 100, 'The MCP registry takes at most 100 characters.');
writeJson(join(out, 'server.json'), {
  $schema: 'https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json',
  name: mcpName,
  title: 'Pixelator',
  description,
  websiteUrl: shared.homepage,
  repository: { url: 'https://github.com/ermancekic/Pixelator', source: 'github' },
  version,
  packages: [{ registryType: 'npm', identifier: 'pixelator-mcp', version, transport: { type: 'stdio' } }],
});
console.log(`${names.length + 1} npm packages of version ${version} in ${out}`);
