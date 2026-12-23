import { defineConfig } from 'vite';

/** Builds the GitHub Pages demo; relative paths work under any repository name. */
export default defineConfig({
  root: import.meta.dirname, base: './',
  build: { outDir: '../dist/demo', emptyOutDir: true, target: 'es2023' },
  worker: { format: 'es' },
});
