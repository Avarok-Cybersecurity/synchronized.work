#!/usr/bin/env node
/**
 * The app's module for run.mjs: this checkout's sources, trusting the published test issuer
 * (fixtures/sign-in-kat.json) as a node under test does, by the one pin both read: wrangler.toml's
 * SW_SIGN_IN_ISSUER_PK. The sources are copied, so the checkout keeps its own key.
 *
 *   node tools/app-live/build.mjs <citadel-workspace checkout>
 *
 * Prints the module's path.
 */
import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
if (process.argv[2] === undefined) throw new Error('usage: build.mjs <citadel-workspace>');
const sdk = join(resolve(process.argv[2]), 'citadel-internal-service');
const work = join(ROOT, 'target/app-live');
const copy = join(work, 'synchronized.work');

const run = (command, args, options) => {
  const r = spawnSync(command, args, { encoding: 'utf8', ...options });
  if (r.status !== 0) throw new Error(`${command} ${args.join(' ')}: ${r.stderr ?? r.status}`);
  return r.stdout;
};

rmSync(copy, { recursive: true, force: true });
for (const file of run('git', ['ls-files', '-co', '--exclude-standard', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'wrangler.toml', 'crates', 'tools', 'fixtures'], { cwd: ROOT }).trim().split('\n')) {
  cpSync(join(ROOT, file), join(copy, file), { preserveTimestamps: true });
}
const key = JSON.parse(readFileSync(join(ROOT, 'fixtures/sign-in-kat.json'), 'utf8')).issuer.key.pk_b64url;
const wrangler = readFileSync(join(ROOT, 'wrangler.toml'), 'utf8');
const pinned = wrangler.replace(/^SW_SIGN_IN_ISSUER_PK = "[^"]*"$/m, `SW_SIGN_IN_ISSUER_PK = "${key}"`);
if (pinned === wrangler) throw new Error('wrangler.toml pins no issuer key to replace');
writeFileSync(join(copy, 'wrangler.toml'), pinned);

const app = join(work, 'module');
mkdirSync(join(app, 'src'), { recursive: true });
writeFileSync(join(app, 'src/lib.rs'), 'citadel_app_sdk::export_app!(sw_app::SwApp);\n');
writeFileSync(join(app, 'Cargo.toml'), `[package]
name = "app-live"
version = "0.0.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
citadel-app-sdk = { path = "${sdk}/citadel-app-sdk" }
sw-app = { path = "${copy}/crates/sw-app" }

# One SDK, the host's, as the published module is linked with.
[patch."https://github.com/Avarok-Cybersecurity/citadel-workspace"]
citadel-app-sdk = { path = "${sdk}/citadel-app-sdk" }
citadel-app-sdk-types = { path = "${sdk}/citadel-app-sdk-types" }
citadel-app-data = { path = "${sdk}/citadel-app-data" }

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
`);
cpSync(join(ROOT, 'rust-toolchain.toml'), join(app, 'rust-toolchain.toml'));
// How the published module is linked: it imports the host's memory.
cpSync(join(sdk, '../apps/first-party/synchronized-work/.cargo/config.toml'), join(app, '.cargo/config.toml'));
run('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown'], { cwd: app, stdio: ['ignore', 'inherit', 'inherit'], env: { ...process.env, CARGO_TARGET_DIR: join(app, 'target') } });
console.log(join(app, 'target/wasm32-unknown-unknown/release/app_live.wasm'));
