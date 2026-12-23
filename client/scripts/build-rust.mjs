// Builds the client's Rust (client/Cargo.toml) into core/pkg and screens/pkg, which the client
// imports through src/core/index.js and src/screens/. Run by the client's dev, build and test
// scripts (`npm run build:rust`), so it's never stale; cargo only rebuilds what changed. Needs
// the toolchain in rust-toolchain.toml (rustup installs it) and wasm-bindgen's CLI at the
// version in Cargo.lock (see Rust core in docs/client.md).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const dir = path.resolve(import.meta.dirname, '..');
// Each crate, and the cargo profile it's built with.
const CRATES = [['core', 'release'], ['screens', 'screens']];

const lock = fs.readFileSync(path.join(dir, 'Cargo.lock'), 'utf8');
const wanted = /\[\[package\]\]\nname = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
let have = null;
try {
  have = /wasm-bindgen (\S+)/.exec(execFileSync('wasm-bindgen', ['--version'], { encoding: 'utf8' }))?.[1];
} catch {
  // Not installed.
}
if (have !== wanted) {
  console.error(`The client's Rust needs wasm-bindgen ${wanted}${have ? ` (found ${have})` : ''}:\n  cargo install wasm-bindgen-cli --version ${wanted} --locked`);
  process.exit(1);
}

const run = (command, args) => execFileSync(command, args, { cwd: dir, stdio: 'inherit' });
for (const [crate, profile] of CRATES) {
  run('cargo', ['build', '--locked', '--package', `voicaw-${crate}`, '--target', 'wasm32-unknown-unknown', '--profile', profile]);
  const wasm = path.join(dir, 'target', 'wasm32-unknown-unknown', profile, `voicaw_${crate}.wasm`);
  // `--weak-refs`: Rust objects handed to JavaScript (LinkRules...) are freed when collected.
  run('wasm-bindgen', ['--target', 'web', '--weak-refs', '--out-dir', path.join(crate, 'pkg'), '--out-name', `voicaw_${crate}`, wasm]);
}
