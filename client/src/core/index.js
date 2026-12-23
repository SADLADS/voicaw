// The client's Rust core (client/core, see Rust core in docs/client.md), ready to call: this
// module finishes loading only once the WebAssembly has, so importers can call it straight
// away.
import init, * as core from '../../core/pkg/voicaw_core.js';
import wasmUrl from '../../core/pkg/voicaw_core_bg.wasm?url';
import { wasmSource } from './wasmSource';

await init({ module_or_path: await wasmSource(wasmUrl, 'core/pkg/voicaw_core_bg.wasm') });

export default core;
