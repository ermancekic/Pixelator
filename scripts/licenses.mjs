// Prints the licenses of everything a release contains: the Rust crates linked into the executable and the packages in
// the editor. Usage: node scripts/licenses.mjs <rust target>
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';

const root = join(import.meta.dirname, '..');
const LICENSE_FILE = /^(un)?licen[sc]e|^copying|^notice|^copyright/i;
const texts = folder => readdirSync(folder, { withFileTypes: true }).filter(entry => entry.isFile() && LICENSE_FILE.test(entry.name)).map(entry => readFileSync(join(folder, entry.name), 'utf8').replace(/\r\n/g, '\n').trim());

function crates(target) {
  const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 }));
  const packages = new Map(metadata.packages.map(item => [item.id, item])); const nodes = new Map(metadata.resolve.nodes.map(node => [node.id, node]));
  const found = new Set(); const queue = [metadata.packages.find(item => item.name === 'pixelator').id];
  while (queue.length) {
    const id = queue.pop(); if (found.has(id)) continue; found.add(id);
    // Tests and build scripts are not part of the executable.
    queue.push(...nodes.get(id).deps.filter(dependency => dependency.dep_kinds.some(({ kind }) => kind === null)).map(dependency => dependency.pkg));
  }
  return [...found].map(id => packages.get(id)).filter(item => item.source).map(item => ({ name: item.name, version: item.version, license: item.license, link: item.repository, texts: texts(dirname(item.manifest_path)) }));
}

function modules() {
  const found = new Map(); const queue = Object.keys(JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).dependencies);
  while (queue.length) {
    const name = queue.pop(); const folder = join(root, 'node_modules', name); if (found.has(name) || !existsSync(folder)) continue;
    const item = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
    found.set(name, { name, version: item.version, license: item.license, link: typeof item.repository === 'string' ? item.repository : item.repository?.url, texts: texts(folder) });
    queue.push(...Object.keys(item.dependencies ?? {}));
  }
  return [...found.values()];
}

const parts = [...crates(process.argv[2]), ...modules()].sort((a, b) => a.name.localeCompare(b.name));
const shared = new Map(); for (const part of parts) for (const text of part.texts) shared.set(text, [...(shared.get(text) ?? []), `${part.name} ${part.version}`]);
const line = '-'.repeat(80);
console.log(`Pixelator contains the following software. SQLite, bundled by libsqlite3-sys, is in the public domain. The executable also contains the Rust standard library (MIT or Apache-2.0) and, on Linux, the musl C library (MIT).\n\n${parts.map(part => `${part.name} ${part.version} (${part.license ?? 'see below'}) ${part.link ?? ''}`.trim()).join('\n')}`);
for (const [text, users] of shared) console.log(`\n${line}\n${users.join(', ')}\n${line}\n\n${text}`);
