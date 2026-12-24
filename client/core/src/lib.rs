// Voicaw's client logic in Rust (see Rust core in docs/client.md): compiled to WebAssembly and
// called from the React app (wasm.rs), and used as it is by the native desktop app (native/).
// Each module is a port of a JavaScript one, which stays as a thin wrapper so its importers don't
// change.

pub mod json;
pub mod link_cleaner;
pub mod post_quantum;
pub mod search;

#[cfg(target_arch = "wasm32")]
mod wasm;
