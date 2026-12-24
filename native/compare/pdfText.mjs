// The text, links and contents of every PDF in a folder, as PDF.js (today's app) and native/pdf read
// them: how much is the same, and the ones that differ most. For after updating hayro; compare/pdf.py
// says where to get PDFs.
//   cargo build --release -p voicaw-pdf --bins --examples
//   node compare/pdfText.mjs FOLDER [how many to list, or a file's name to see both]
// WORDS=1 also lists the words that differ where the letters are the same.
import { spawnSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Worker, isMainThread, parentPort } from 'node:worker_threads';
import { VerbosityLevel, getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';

const PAGES = 3;
const [folder, show = '25'] = process.argv.slice(2);
const files = readdirSync(folder).filter((name) => name.endsWith('.pdf') && (Number(show) || name === `${show}.pdf`));
const assets = fileURLToPath(new URL('../../node_modules/pdfjs-dist/', import.meta.url));

async function todays(name) {
  const task = getDocument({
    data: new Uint8Array(readFileSync(`${folder}/${name}`)), verbosity: VerbosityLevel.ERRORS - 1, cMapUrl: `${assets}cmaps/`,
    cMapPacked: true, standardFontDataUrl: `${assets}standard_fonts/`, wasmUrl: `${assets}wasm/`, iccUrl: `${assets}iccs/`,
  });
  try {
    const doc = await task.promise;
    const place = async (dest) => {
      const [to] = (typeof dest === 'string' ? await doc.getDestination(dest) : dest) ?? [];
      return typeof to === 'number' ? to : to ? doc.getPageIndex(to).catch(() => null) : null;
    };
    const goes = async ({ url, dest }) => url ?? (dest ? place(dest) : null);
    const outline = async (items) => Promise.all((items ?? []).map(async (item) => [item.title.trim(), await goes(item), await outline(item.items)]));
    const pages = [];
    for (let n = 1; n <= Math.min(PAGES, doc.numPages); n++) {
      const page = await doc.getPage(n);
      const { items } = await page.getTextContent();
      const links = (await page.getAnnotations()).filter((note) => note.subtype === 'Link');
      pages.push({ text: items.map((item) => item.str + (item.hasEOL ? '\n' : '')).join(''), links: (await Promise.all(links.map(goes))).filter((to) => to !== null) });
    }
    return { pages, contents: await outline(await doc.getOutline()) };
  } catch (error) {
    return { error: String(error) };
  } finally {
    await task.destroy().catch(() => {});
  }
}

if (!isMainThread) {
  parentPort.on('message', async (name) => parentPort.postMessage(await todays(name)));
  await new Promise(() => {});
}

/** PDF.js never finishes some: each gets ten seconds. */
async function allOfTodays() {
  const said = new Map();
  const left = [...files];
  await Promise.all([1, 2, 3].map(async () => {
    let worker;
    for (let name = left.shift(); name; name = left.shift()) {
      worker ??= new Worker(fileURLToPath(import.meta.url), { argv: process.argv.slice(2), stdout: true, stderr: true });
      const answer = await new Promise((resolve) => {
        const timer = setTimeout(() => resolve({ error: 'never finished' }), 10_000);
        worker.once('message', (message) => { clearTimeout(timer); resolve(message); });
        worker.postMessage(name);
      });
      said.set(name, answer);
      if (answer.error) { await worker.terminate(); worker = null; }
    }
    await worker?.terminate();
  }));
  return said;
}

const program = fileURLToPath(new URL('../target/release/examples/words', import.meta.url));
const { stdout } = spawnSync(program, files.map((name) => `${folder}/${name}`), { encoding: 'utf8', maxBuffer: 1 << 30 });
const all = stdout.trim().split('\n').map((line) => JSON.parse(line));

const plain = (text) => text.normalize('NFKC').replace(/[\s\u00ad\p{C}]/gu, '');
const words = (text) => new Set(text.normalize('NFKC').split(/\s+/));
/** 0 to 1: how many of the pairs of letters are the same, in whatever order the lines are. */
function alike(a, b) {
  const pairs = (text) => {
    const counts = new Map();
    for (let i = 0; i < text.length; i++) counts.set(text.slice(i, i + 2), (counts.get(text.slice(i, i + 2)) ?? 0) + 1);
    return counts;
  };
  if (a === b) return 1;
  const [x, y] = [pairs(a), pairs(b)];
  let same = 0;
  for (const [pair, count] of x) same += Math.min(count, y.get(pair) ?? 0);
  return (2 * same) / (a.length + b.length);
}

const today = await allOfTodays();
const rows = [];
let [links, linksSame, contents, contentsSame, compared, wordsSame, wordsAll] = [0, 0, 0, 0, 0, 0, 0];
const other = [];
for (const [i, name] of files.entries()) {
  const theirs = today.get(name);
  const ours = all[i];
  if (!Number(show)) console.log(JSON.stringify({ theirs, ours }, null, 1));
  if (theirs.error || ours.error) {
    if (!theirs.error !== !ours.error) other.push(`${name}: ${theirs.error ? `today's: ${theirs.error}` : `ours: ${ours.error}`}`);
    continue;
  }
  compared += 1;
  const [a, b] = [theirs.pages.map((page) => page.text).join('\n'), ours.pages.map((page) => page.lines.join('\n')).join('\n')];
  const [theirWords, ourWords] = [words(a), words(b)];
  wordsAll += theirWords.size;
  wordsSame += [...theirWords].filter((word) => ourWords.has(word)).length;
  const lost = [...theirWords].filter((word) => !ourWords.has(word));
  if (process.env.WORDS && lost.length > 2 && alike(plain(a), plain(b)) > 0.98) console.log(name, theirWords.size, lost.length, JSON.stringify(lost.slice(0, 6)), JSON.stringify([...ourWords].filter((word) => !theirWords.has(word)).slice(0, 6)));
  rows.push([alike(plain(a), plain(b)), name, plain(a).length, plain(b).length]);
  const wanted = theirs.pages.flatMap((page) => page.links).filter((to) => typeof to === 'number' || /^(https?|mailto):/i.test(to));
  if (wanted.length) {
    links += 1;
    const decoded = (to) => { try { return decodeURI(String(to)).replace(/[/#].*$/s, (rest) => rest.replace(/\/$/, '')); } catch { return String(to); } };
    const got = ours.pages.flatMap((page) => page.links).map(decoded);
    if (wanted.every((to) => got.includes(decoded(to)))) linksSame += 1;
    else other.push(`${name}: links ${JSON.stringify(wanted).slice(0, 150)}, ours ${JSON.stringify(got).slice(0, 150)}`);
  }
  if (theirs.contents.length) {
    contents += 1;
    const titles = (items) => JSON.stringify(items, (key, value) => (typeof value === 'string' ? value.replace(/\s+/g, ' ') : value));
    if (titles(theirs.contents) === titles(ours.contents)) contentsSame += 1;
    else other.push(`${name}: contents ${titles(theirs.contents).slice(0, 200)}, ours ${titles(ours.contents).slice(0, 200)}`);
  }
}
rows.sort((a, b) => a[0] - b[0]);
console.log(`${compared} files. Text: ${rows.filter(([same]) => same > 0.98).length} the same, ${rows.filter(([same]) => same <= 0.9).length} quite different; ${(100 * wordsSame / wordsAll).toFixed(1)}% of the words`);
console.log(`links: ${linksSame} of ${links} the same; contents: ${contentsSame} of ${contents}`);
rows.slice(0, Number(show) || 0).forEach(([same, name, theirs, ours]) => console.log(`${same.toFixed(2)} ${name} (${theirs} letters, ours ${ours})`));
console.log(other.join('\n'));
process.exit(0);
