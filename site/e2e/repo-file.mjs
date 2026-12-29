// A file of this repository, for a test that holds the page to it. Plain JavaScript, as
// scripts/brand/png.mjs is: the site has no node types.
import { readFileSync } from 'node:fs';

/** @param {string} path from the repository's root */
export const repoFile = (path) => readFileSync(new URL(`../../${path}`, import.meta.url), 'utf8');
