// The client's Rust core (client/core, see Rust core in docs/client.md), ready to call: this
// module finishes loading only once the WebAssembly has, so importers can call it straight
// away.
import init, * as core from '../../core/pkg/voicaw_core.js';
import wasmUrl from '../../core/pkg/voicaw_core_bg.wasm?url';

if (typeof process !== 'undefined' && process.versions?.node) {
  // Tests (the client's, and the server's that import client code): Node can't fetch from the
  // dev server, so the file is read from disk. The name is in a variable so Vite leaves it out
  // of the app.
  const fsModule = 'node:fs/promises';
  const { readFile } = await import(/* @vite-ignore */ fsModule);
  await init({ module_or_path: await readFile(`${import.meta.dirname}/../../core/pkg/voicaw_core_bg.wasm`) });
} else {
  await init({ module_or_path: wasmUrl });
}

export default core;
