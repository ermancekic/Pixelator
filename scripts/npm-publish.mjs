// Publishes the npm packages in dist/npm. Versions npm already has are skipped, so a run that broke off can be
// repeated; pixelator-mcp comes last, because it needs the others. "--dry-run" uploads nothing.
// Usage: node scripts/npm-publish.mjs [--dry-run]
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const out = join(import.meta.dirname, '..', 'dist', 'npm');
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const shell = process.platform === 'win32';
const folders = readdirSync(out, { withFileTypes: true }).filter(entry => entry.isDirectory()).map(entry => entry.name);
folders.sort((a, b) => (a === 'pixelator-mcp') - (b === 'pixelator-mcp') || a.localeCompare(b));

for (const folder of folders) {
  const { name, version } = JSON.parse(readFileSync(join(out, folder, 'package.json'), 'utf8'));
  const known = spawnSync(npm, ['view', `${name}@${version}`, 'version'], { encoding: 'utf8', shell });
  if (known.status === 0 && known.stdout.trim() === version) {
    console.log(`${name} ${version} is already on npm.`);
    continue;
  }
  if (known.status !== 0 && !known.stderr.includes('E404')) throw new Error(known.stderr);
  execFileSync(npm, ['publish', '--access', 'public', ...process.argv.slice(2)], { cwd: join(out, folder), stdio: 'inherit', shell });
}
