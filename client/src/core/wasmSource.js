// Where to load one of the Rust crates' WebAssembly from: `url`, but its bytes from disk
// (`file`, in client/) in tests (the client's, and the server's that import client code), as Node
// can't fetch from the dev server. The module's name is in a variable so Vite leaves it out of
// the app.
export async function wasmSource(url, file) {
  if (!globalThis.process?.versions?.node) return url;
  const fsModule = 'node:fs/promises';
  const { readFile } = await import(/* @vite-ignore */ fsModule);
  return readFile(`${import.meta.dirname}/../../${file}`);
}
