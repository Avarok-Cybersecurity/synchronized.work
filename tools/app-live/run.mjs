#!/usr/bin/env node
/**
 * Your machines' conversation in the Citadel App, end to end on this computer: the app's own
 * module in Citadel Workspace's own page runtime, two machines (`sw-mcp daemon`), and a
 * synchronized.work node, all built from source and none of them reaching beyond loopback.
 *
 *   node tools/app-live/run.mjs <citadel-workspace checkout> <app.wasm> <screenshot folder>
 *
 * The checkout has its npm packages; `sw-devnode` and `sw-mcp` are in target/debug. What stands
 * in for the real thing: the sign-in server (the published test key, `sw-devnode app`) and the
 * workspace server and agent sockets (page/). A local tool: no CI runs it.
 */
import { spawn, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { liveManifest } from './manifest.mjs';
import { story } from './story.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const [workspace, wasm, shots] = process.argv.slice(2).map((p) => resolve(p));
if (shots === undefined) throw new Error('usage: run.mjs <citadel-workspace> <app.wasm> <screenshots>');
const BIN = resolve(HERE, '../../target/debug');
const UI = join(workspace, 'citadel-workspaces');
// Tailwind and PostCSS read their configuration from where they run.
process.chdir(UI);
const PERSON = 'a1'.repeat(32);
const work = mkdtempSync(join(tmpdir(), 'app-live-'));
const running = [];

const log = (who, line) => process.env.APP_LIVE_LOG && console.log(`[${who}] ${Math.round(performance.now())} ${line.length} ${line.slice(0, 120)}`);

const freePort = () =>
  new Promise((done) => {
    const s = createServer().listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => done(port));
    });
  });

function start(name, args, onLine) {
  const child = spawn(join(BIN, name), args, { stdio: ['pipe', 'pipe', 'pipe'] });
  running.push(child);
  child.stderr.on('data', (d) => process.env.APP_LIVE_LOG && process.stderr.write(`[${name} ${args[0]}] ${d}`));
  createInterface({ input: child.stdout }).on('line', onLine);
  return child;
}

/** `sw-mcp` on one machine; its JSON, or its words. Tried again while the daemon is starting. */
async function machine(name, ...args) {
  for (let left = 40; ; left--) {
    const r = spawnSync(join(BIN, 'sw-mcp'), ['--home', join(work, name), ...args], { encoding: 'utf8' });
    if (r.status === 0) return r.stdout;
    if (left === 0) throw new Error(`${name}: sw-mcp ${args.join(' ')}: ${r.stderr}`);
    await new Promise((f) => setTimeout(f, 500));
  }
}

/** A coding agent on one machine, as Claude Code is one: `sw-mcp serve` over stdio. Calls its tools. */
async function codingAgent(name) {
  const answers = new Map();
  let last = 0;
  const child = start('sw-mcp', ['--home', join(work, name), 'serve'], (l) => {
    log(`agent on ${name}`, l);
    const said = JSON.parse(l);
    answers.get(said.id)?.(said);
  });
  const tell = (message) => child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`);
  const ask = (method, params) => new Promise((done) => {
    answers.set(++last, done);
    tell({ id: last, method, params });
  });
  await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'app-live', version: '1' } });
  tell({ method: 'notifications/initialized' });
  return async (tool, input) => {
    const { result, error } = await ask('tools/call', { name: tool, arguments: input });
    if (error !== undefined || result.isError) throw new Error(`${name}: ${tool}: ${JSON.stringify(error ?? result.content)}`);
    return JSON.parse(result.content[0].text);
  };
}

async function network() {
  const port = await freePort();
  await new Promise((ready) => start('sw-devnode', ['serve', String(port)], (l) => l.startsWith('ready') && ready()));
  for (const name of ['spark', 'dgx']) {
    const home = spawnSync(join(BIN, 'sw-devnode'), ['home', join(work, name), String(port), PERSON, name], { encoding: 'utf8' });
    if (home.status !== 0) throw new Error(home.stderr);
    start('sw-mcp', ['--home', join(work, name), 'daemon'], () => undefined);
  }
  return port;
}

const page = join(UI, 'scripts/lib/app-live-page');
const require = createRequire(join(UI, 'package.json'));
try {
  const port = await network();
  mkdirSync(shots, { recursive: true });
  cpSync(join(HERE, 'page'), page, { recursive: true });
  const { serveHarness } = await import(pathToFileURL(join(UI, 'scripts/lib/docs-harness/serve.mjs')));
  const harness = await serveHarness(page);
  const { chromium } = (await import(pathToFileURL(require.resolve('playwright')))).default;
  const browser = await chromium.launch();
  const module = readFileSync(wasm);
  const manifest = liveManifest(readFileSync(join(workspace, 'apps/first-party/synchronized-work/manifest.json'), 'utf8'), module);

  /** A computer with the app open, and the agent that holds its session. */
  const open = async (options) => {
    const context = await browser.newContext(options);
    const tab = await context.newPage();
    tab.on('console', (m) => log('page', m.text()));
    tab.on('pageerror', (e) => { console.error(`[page] ${e}`); process.exitCode = 1; });
    await tab.route('**/*', (r) => (r.request().url().startsWith(harness.origin) ? r.fallback() : r.abort()));
    await tab.route('**/live/app.wasm', (r) => r.fulfill({ body: module, contentType: 'application/wasm' }));
    await tab.route('**/live/manifest.json', (r) => r.fulfill({ body: manifest, contentType: 'application/json' }));
    let agent;
    const tell = (line) => tab.evaluate((l) => window.__fromAgent ? window.__fromAgent(l) : (window.__early ??= []).push(l), line).catch(() => undefined);
    const lose = async () => {
      agent.kill();
      await tell({ state: 'closed', reason: 'server_gone' });
    };
    await tab.exposeFunction('__toAgent', (line) => { log('to the agent', JSON.stringify(line)); agent.stdin.write(`${JSON.stringify(line)}\n`); });
    await tab.goto(harness.origin);
    // After the page is there: the agent's first lines are for it.
    agent = start('sw-devnode', ['app', String(port), PERSON], (l) => {
      log('from the agent', l);
      void tell(JSON.parse(l));
    });
    return { tab, lose };
  };
  try {
    await story({ open, machine, codingAgent, shots });
  } catch (e) {
    for (const [i, p] of browser.contexts().flatMap((c) => c.pages()).entries()) await p.screenshot({ path: join(shots, `failed-${i}.png`) });
    throw e;
  }
  await browser.close();
  await harness.close();
} finally {
  for (const child of running) child.kill();
  rmSync(page, { recursive: true, force: true });
  rmSync(work, { recursive: true, force: true });
}
process.exit(process.exitCode ?? 0);
