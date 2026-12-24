import { defineConfig } from 'vite';
import { pack } from './pack';
import { prerender } from './prerender';

/** Builds the GitHub Pages demo; relative paths work under any repository name. */
export default defineConfig({
  root: import.meta.dirname,
  base: './',
  plugins: [pack(), prerender()],
  build: { outDir: '../dist/demo', emptyOutDir: true, target: 'es2023' },
  server: { fs: { allow: ['..'] } },
  worker: { format: 'es' },
});
