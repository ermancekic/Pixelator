import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

// The badge is a file, because GitHub gives up on a slow shields.io and then shows no picture. For a new version:
// curl https://img.shields.io/badge/version-v<version>-b0683f -o docs/assets/version.svg
it('shows the version of the program in the README', () => {
  const version = /^version = "(.+)"$/m.exec(read('Cargo.toml'))?.[1];
  expect(read('README.md')).toContain('src="docs/assets/version.svg"');
  expect(read('docs/assets/version.svg')).toContain(`<title>version: v${version}</title>`);
  expect(JSON.parse(read('package.json')).version).toBe(version);
});
