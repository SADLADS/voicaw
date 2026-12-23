// Builds the Rust core (client/core) into client/core/pkg, which the client imports through
// src/core/index.js. Run by the client's dev, build and test scripts (`npm run build:core`), so
// it's never stale; cargo only rebuilds what changed. Needs the toolchain in rust-toolchain.toml
// (rustup installs it) and wasm-bindgen's CLI at the version in Cargo.lock (see Rust core in
// docs/client.md).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.dirname(fileURLToPath(import.meta.url));
const release = !process.argv.includes('--dev');

const lock = fs.readFileSync(path.join(dir, 'Cargo.lock'), 'utf8');
const wanted = /\[\[package\]\]\nname = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
let have = null;
try {
  have = /wasm-bindgen (\S+)/.exec(execFileSync('wasm-bindgen', ['--version'], { encoding: 'utf8' }))?.[1];
} catch {
  // Not installed.
}
if (have !== wanted) {
  console.error(`The client's Rust core needs wasm-bindgen ${wanted}${have ? ` (found ${have})` : ''}:\n  cargo install wasm-bindgen-cli --version ${wanted} --locked`);
  process.exit(1);
}

const run = (command, args) => execFileSync(command, args, { cwd: dir, stdio: 'inherit' });
run('cargo', ['build', '--target', 'wasm32-unknown-unknown', ...(release ? ['--release'] : [])]);
const wasm = path.join(dir, 'target', 'wasm32-unknown-unknown', release ? 'release' : 'debug', 'voicaw_core.wasm');
// `--weak-refs`: Rust objects handed to JavaScript (LinkRules...) are freed when collected.
run('wasm-bindgen', ['--target', 'web', '--weak-refs', '--out-dir', 'pkg', '--out-name', 'voicaw_core', wasm]);
