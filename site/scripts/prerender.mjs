// Puts the rendered home page into dist/index.html after `vite build`, so it is whole without
// JavaScript and the browser hydrates it. src/prerender.tsx is built for node into a folder that
// is removed again; dist/app.html, the shell of every other page, stays empty.
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'vite';

const site = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const outDir = path.join(site, 'node_modules', '.prerender');
const index = path.join(site, 'dist', 'index.html');
const EMPTY = '<div id="root"></div>';

await build({
  root: site,
  configFile: false,
  logLevel: 'warn',
  build: { ssr: 'src/prerender.tsx', outDir, emptyOutDir: true, copyPublicDir: false },
});
try {
  const { home } = await import(pathToFileURL(path.join(outDir, 'prerender.js')).href);
  const markup = home();
  if (/\sstyle=|<script/.test(markup)) throw new Error('the home page holds an inline style or script, which the CSP refuses');
  const html = readFileSync(index, 'utf8');
  if (html.split(EMPTY).length !== 2) throw new Error(`${index} must hold ${EMPTY} once`);
  writeFileSync(index, html.replace(EMPTY, () => `<div id="root">${markup}</div>`));
  console.log(`prerender: ${markup.length} characters into dist/index.html`);
} finally {
  rmSync(outDir, { recursive: true, force: true });
}
