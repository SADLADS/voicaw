// What's found out about files before they're sent, beside what today's code finds in Chrome of the same files:
// node native/compare/attaching.mjs <folder for the pictures>
// (after: cargo build -p voicaw-decoder -p voicaw-app --bins --example attaching)
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';
import { launchChrome } from '../../e2e/helpers.mjs';
import { load } from '../vectors/app.mjs';

const [out] = process.argv.slice(2);
if (!out) throw new Error('Which folder?');
const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const [given, ours, todays] = ['given', 'ours', 'todays'].map((name) => {
  const folder = join(out, name);
  mkdirSync(folder, { recursive: true });
  return folder;
});
const convert = (...args) => execFileSync('convert', args, { cwd: given });
// Its pixels aren't square: Chrome makes it wider, our decoder lower. The proportions are the same.
const NARROW = 'narrow.mp4';
const problems = [];
const check = (is, what) => { if (!is) problems.push(what); };

// ---- the files
convert('-seed', '7', '-size', '4000x3000', 'plasma:tomato-steelblue', '-swirl', '90', '-quality', '92', 'photo.jpg');
convert('photo.jpg', '-resize', '50%', 'opaque.png');
convert('photo.jpg', '-resize', '1500x', '-type', 'Grayscale', 'grey.jpg');
convert('photo.jpg', '-resize', '1500x', '-colorspace', 'CMYK', 'ink.jpg');
convert('photo.jpg', '-resize', '1200x', '-fill', 'white', '-pointsize', '80', '-annotate', '+80+200', 'Some words', 'bitmap.bmp');
convert('photo.jpg', '-resize', '1600x', '(', '-size', '1600x1200', 'radial-gradient:white-black', ')', '-alpha', 'off', '-compose', 'CopyOpacity', '-composite', 'holes.png');
convert('holes.png', '-quality', '90', 'holes.webp');
convert('photo.jpg', '-resize', '1600x', 'still.webp');
convert('photo.jpg', '-resize', '300x', 'little.png');
convert('photo.jpg', '-resize', '1000x', 'one.gif');
convert('-delay', '10', 'one.gif', '(', 'one.gif', '-negate', ')', 'moves.gif');
convert('-delay', '10', 'one.gif', '(', 'one.gif', '-negate', ')', 'moves.webp');
convert('-size', '3000x30', 'plasma:red-blue', 'wide.png');
// As a phone held upright writes it: lying, with "turn me".
const photo = readFileSync(join(given, 'photo.jpg'));
const about = Buffer.from('45786966000049492a0008000000010012010300010000000600000000000000', 'hex');
writeFileSync(join(given, 'upright.jpg'), Buffer.concat([photo.subarray(0, 2), Buffer.from([0xff, 0xe1, 0, about.length + 2]), about, photo.subarray(2)]));
writeFileSync(join(given, 'broken.png'), readFileSync(join(given, 'opaque.png')).subarray(0, 9000));
writeFileSync(join(given, 'broken.pdf'), 'not a PDF');
// Sounds of 7 seconds, one of each kind.
for (const [name, ...codec] of [['wav'], ['mp3', 'libmp3lame'], ['ogg', 'libvorbis'], ['opus', 'libopus'], ['m4a', 'aac'], ['flac', 'flac'], ['weba', 'libopus', '-f', 'webm'], ['aiff']]) {
  execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'sine=frequency=330:duration=7:sample_rate=48000', ...(codec.length ? ['-c:a', ...codec] : []), join(given, `sound.${name}`)]);
}
writeFileSync(join(given, 'broken.wav'), Buffer.alloc(5000, 7));
// Books: today's tests make them.
const { epub, xhtml } = await load(['test/epubFixture']);
const cover = (name) => readFileSync(join(given, name));
const writeBook = async (name, book) => writeFileSync(join(given, name), Buffer.from(await (await epub(book)).arrayBuffer()));
await writeBook('says.epub', { files: { 'one.xhtml': xhtml('<p>1</p>'), 'c.jpg': cover('upright.jpg') }, properties: { 'c.jpg': 'cover-image' }, spine: ['a'] });
await writeBook('page.epub', { files: { 'cover.xhtml': '<html><p><br><img src=c.png>', 'c.png': cover('holes.png') }, spine: ['a'] });
await writeBook('none.epub', { files: { 'one.xhtml': xhtml('<p>1</p>'), 'c.png': '<svg xmlns="http://www.w3.org/2000/svg"/>' }, properties: { 'c.png': 'cover-image' }, spine: ['a'] });
const samples = at('../decoder/tests/samples/');
const films = readdirSync(samples).filter((name) => /^(h264|big-h264|left|vp9|av1|narrow|fragmented|still|turned)\.(mp4|mov|webm|avif)$/.test(name));

// Only their names say what these are.
const names = `png jpg jpeg jfif pjpeg pjp gif webp avif bmp svg ico tif heic mp4 m4v mov qt webm mkv avi ogv ogm mpg mpeg 3gp mp3 m4a aac ogg oga
  opus wav aif aiff wma flac weba mid midi epub pdf zip gz tgz 7z tar rar txt text log csv json html js css xml exe docx`.split(/\s+/).map((ending) => `it.${ending}`);
names.push('nothing', 'LOUD.PNG');

const beside = at('../target/debug/examples/voicaw-decoder');
const isOurs = !existsSync(beside);
const vite = await createServer({
  root: at('../../client/'), configFile: false, appType: 'custom', logLevel: 'error', optimizeDeps: { entries: ['src/utils/mediaDimensions.js', 'src/services/attachmentCrypto.js'] }, cacheDir: join(out, 'vite'), server: { host: '127.0.0.1', port: 0, hmr: false, watch: null },
});
let browser;
try {
  if (isOurs) symlinkSync('../voicaw-decoder', beside);
  await vite.listen();
  const web = `http://127.0.0.1:${vite.httpServer.address().port}`;
  browser = await launchChrome();
  const page = await browser.newPage();
  await page.route(`${web}/blank`, (route) => route.fulfill({ contentType: 'text/html', body: '<!doctype html><input type="file" multiple>' }));
  await page.goto(`${web}/blank`);

  // A PDF of Chrome's own, its first page and one more.
  const written = await browser.newPage();
  await written.setContent('<h1>A title</h1><p style="color:teal">Some words of a first page.</p><div style="width:300px;height:200px;background:linear-gradient(red,blue)"></div><p style="break-before:page">More</p>');
  await written.pdf({ path: join(given, 'pages.pdf'), format: 'A5', printBackground: true });
  await written.close();

  const files = [...readdirSync(given).filter((name) => !name.startsWith('it.') && !['nothing', 'LOUD.PNG'].includes(name)).map((name) => join(given, name)), ...films.map((name) => join(samples, name))];
  const empty = names.map((name) => join(given, name));
  empty.forEach((path) => writeFileSync(path, ''));

  const input = page.locator('input');
  await input.setInputFiles(files);
  const said = await page.evaluate(async () => {
    const { readMediaDimensions } = await import('/src/utils/mediaDimensions.js');
    const all = [];
    for (const file of document.querySelector('input').files) {
      const known = await readMediaDimensions(file, URL.createObjectURL(file));
      const small = known?.thumbnail ?? known?.poster;
      const url = small && await new Promise((done) => {
        const reader = new FileReader();
        reader.onload = () => done(reader.result);
        reader.readAsDataURL(small);
      });
      all.push({ name: file.name, shape: known?.width ? [known.width, known.height] : null, length: known?.duration ?? null, pages: known?.pages ?? null, small: url ?? null });
    }
    return all;
  });
  await input.setInputFiles(empty);
  const kinds = await page.evaluate(async () => {
    const { safeAttachmentType } = await import('/src/services/attachmentCrypto.js');
    const { typeFromName } = await import('/src/utils/fileTypeFromName.js');
    const { playableAudioType } = await import('/src/utils/audioFile.js');
    return [...document.querySelector('input').files].map((file) => {
      const kind = safeAttachmentType(file.type || typeFromName(file.name));
      return [file.name, kind, file.type, playableAudioType(kind, file.name) !== null];
    });
  });

  const ran = spawnSync(at('../target/debug/examples/attaching'), [ours, ...files, ...empty], { maxBuffer: 1e8 });
  if (ran.status !== 0) throw new Error(`the native one ended: ${ran.stderr}`);
  const found = new Map(ran.stdout.toString().trim().split('\n').map((line) => JSON.parse(line)).map((it) => [it.name, it]));

  for (const [name, kind, whole, isSound] of kinds) {
    check(found.get(name).kind === kind, `${name}: ${found.get(name).kind}, in Chrome ${kind} (${whole || 'none'})`);
    check(found.get(name).sound === isSound, `${name}: ${isSound ? 'not ' : ''}a sound, in Chrome ${isSound ? 'one' : 'none'}`);
  }
  for (const theirs of said) {
    const { name } = theirs;
    const it = found.get(name);
    if (name === NARROW) {
      check(it.shape[0] * theirs.shape[1] === it.shape[1] * theirs.shape[0] && it.small, `${name}: ${it.shape}, in Chrome ${theirs.shape}`);
      continue;
    }
    const [big, type] = [theirs.small && Buffer.from(theirs.small.split(',')[1], 'base64'), theirs.small?.match(/^data:([^;]+)/)[1]];
    let differs = '';
    check(JSON.stringify(it.shape) === JSON.stringify(theirs.shape), `${name}: ${it.shape}, in Chrome ${theirs.shape}`);
    check(Math.abs((it.length ?? 0) - (theirs.length ?? 0)) < 0.1, `${name}: ${it.length} s, in Chrome ${theirs.length}`);
    check(it.pages === theirs.pages, `${name}: ${it.pages} pages, in Chrome ${theirs.pages}`);
    check(Boolean(it.small) === Boolean(big), `${name}: ${it.small ? 'a' : 'no'} smaller one, in Chrome ${big ? 'one' : 'none'}`);
    if (it.small && big) {
      const [mine, other] = [join(ours, `${name}.small`), join(todays, `${name}.small`)];
      writeFileSync(other, big);
      const size = (path) => execFileSync('identify', ['-format', '%wx%h', path]).toString();
      check(size(mine) === size(other), `${name}: smaller one ${size(mine)}, in Chrome ${size(other)}`);
      const { stderr } = spawnSync('compare', ['-metric', 'RMSE', mine, other, 'null:']);
      const off = Number(stderr.toString().match(/\(([\d.e-]+)\)/)?.[1] ?? 1);
      differs = `${size(mine)}, ${(off * 100).toFixed(1)}% off, ${it.small} bytes, in Chrome ${big.length} (${type})`;
      check(off < 0.04, `${name}: the smaller ones look different`);
    }
    console.log(`${basename(name).padEnd(16)} ${String(it.shape).padEnd(10)} ${it.length?.toFixed(2) ?? ''} ${it.pages ?? ''} ${it.took} ms ${differs}`);
  }
} finally {
  await browser?.close();
  await vite.close();
  if (isOurs) rmSync(beside, { force: true });
}
for (const problem of problems) console.log(`  WRONG ${problem}`);
console.log(problems.length ? `${problems.length} wrong` : 'all good');
process.exit(problems.length ? 1 : 0);
