// Loads the React app's own modules (client/src) in Node, as Vite would.
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

/** `load(['editor/messageDoc'])` -> everything those files export, in one object. */
export async function load(files) {
  const vite = await createServer({
    root: fileURLToPath(new URL('../../client/', import.meta.url)), configFile: false, appType: 'custom', logLevel: 'error',
    optimizeDeps: { noDiscovery: true }, server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  });
  try {
    return Object.assign({}, ...await Promise.all(files.map((file) => vite.ssrLoadModule(`/src/${file}.js`))));
  } finally {
    await vite.close();
  }
}
