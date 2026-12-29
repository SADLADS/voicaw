// What Chromium makes of the decoder's AVIF samples: node native/compare/avif.mjs
// For decoder/tests/avif.rs, which has to expect the same.
import { readFileSync, readdirSync } from 'node:fs';
import { createServer } from 'node:http';
import { launchChrome } from '../../e2e/helpers.mjs';

const folder = new URL('../decoder/tests/samples/', import.meta.url);
const server = createServer(({ url }, answer) => {
  const name = url.endsWith('.avif') && url.slice(1);
  answer.setHeader('content-type', name ? 'image/avif' : 'text/html');
  answer.end(name ? readFileSync(new URL(name, folder)) : '');
});
await new Promise((done) => { server.listen(0, '127.0.0.1', done); });
const browser = await launchChrome();
try {
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  for (const name of readdirSync(folder).filter((it) => it.endsWith('.avif'))) {
    const said = await page.evaluate(async (url) => {
      const image = new Image();
      image.src = url;
      await image.decode();
      const { naturalWidth: width, naturalHeight: height } = image;
      const canvas = Object.assign(document.createElement('canvas'), { width, height });
      const drawn = canvas.getContext('2d');
      drawn.drawImage(image, 0, 0);
      const [left, top] = [width / 4, height / 4];
      const at = [[left, top], [width - left, top], [left, height - top], [width - left, height - top]];
      const decoder = new ImageDecoder({ data: await (await fetch(url)).arrayBuffer(), type: 'image/avif' });
      await decoder.tracks.ready;
      const { frameCount, repetitionCount } = decoder.tracks.selectedTrack;
      return `${width}x${height} ${at.map(([x, y]) => drawn.getImageData(x, y, 1, 1).data.join(',')).join('  ')}  ${frameCount} shown, ${repetitionCount} times more`;
    }, name).catch((error) => error.message.split('\n')[0]);
    console.log(name.padEnd(17), said);
  }
} finally {
  await browser.close();
  server.close();
}
