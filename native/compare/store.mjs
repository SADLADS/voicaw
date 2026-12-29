// A store for files on this computer, which today's app encrypts.
import { once } from 'node:events';
import { createServer } from 'node:http';
import { encryptChunkedAttachment } from '../../client/src/services/chunkedAttachment.js';

/** `held(url)`: what the second half of one waits for, if it does. */
export async function startStore(held = () => null) {
  const files = new Map();
  const asked = [];
  const store = createServer(async ({ url, headers }, answer) => {
    asked.push({ url, headers });
    const file = files.get(url);
    if (!file) return answer.writeHead(404).end();
    const [, from, to] = headers.range?.match(/^bytes=(\d+)-(\d+)$/) ?? [];
    if (from) {
      const part = file.subarray(Number(from), Number(to) + 1);
      await held(url);
      return answer.writeHead(206, { 'Content-Length': part.length, 'Content-Range': `bytes ${from}-${Number(from) + part.length - 1}/${file.length}` }).end(part);
    }
    answer.writeHead(200, { 'Content-Length': file.length });
    const waits = held(url);
    if (!waits) return answer.end(file);
    answer.write(file.subarray(0, file.length / 2));
    await waits;
    return answer.end(file.subarray(file.length / 2));
  }).listen(0, '127.0.0.1');
  await once(store, 'listening');
  const at = `http://127.0.0.1:${store.address().port}`;
  const encrypted = async (file, small) => {
    const { blob, poster, ...rest } = await encryptChunkedAttachment(new Blob([file]), small && new Blob([small]));
    const bytes = async (it) => it && Buffer.from(await it.arrayBuffer());
    return { ...rest, data: await bytes(blob), poster: await bytes(poster) };
  };
  /** Its address in a message. */
  const add = async (name, file, about, small) => {
    const { data, key, nonce, poster } = await encrypted(file, small);
    files.set(`/uploads/${name}.bin`, data);
    if (poster) files.set(`/uploads/${name}-small.bin`, poster);
    const parts = new URLSearchParams({ v: 2, k: key, n: nonce, s: file.length, ...about, ...(poster && { p: `${name}-small.bin` }) });
    return `${at}/uploads/${name}.bin#${parts}`;
  };
  return { at, files, asked, add, close: () => store.close() };
}
